//! What labels are called and how they are retired, `docs/specs/labels.md#change-the-vocabulary`.
//!
//! An issue holds the key of a label, which is the name it was created with. A rename therefore changes one record and no issue, and
//! neither history nor a claim that goes on at the same time can disagree with it.
use super::{
    Context, Decision, Issue, LabelGroup, LabelScope, Rule, Tracker, View, damaged, decide, find,
    labels::{same, valid},
    overview::observe,
    refuse,
    work::Work,
};
use crate::storage::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeSet<String>;

/// Of a label, by its key, or of a group, by its name. Every writer has to understand it, so it belongs to the policy.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LabelInfo {
    /// Only if it differs from the key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Earlier names. They keep leading here, and nobody else can have them.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub former: Names,
    /// Not for new assignments any more.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub archived: bool,
    /// The key of the label that has taken its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merged_into: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// Only a person accepts issues with it and takes it from them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub accepted_by_person: bool,
}

impl LabelInfo {
    fn retired(&self) -> bool {
        self.deleted || self.merged_into.is_some()
    }

    fn names<'a>(&'a self, key: &'a str) -> impl Iterator<Item = &'a str> {
        [key].into_iter().chain(self.name.as_deref()).chain(self.former.iter().map(String::as_str))
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LabelEdit {
    pub rename: Option<String>,
    pub description: Option<String>,
    pub archived: Option<bool>,
    pub accepted_by_person: Option<bool>,
}

/// What retiring a label does, before and after it is done.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Retirement {
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub into: Option<String>,
    pub issues: usize,
    pub closed: usize,
    /// Had both labels.
    pub both: usize,
    /// Have no label afterwards.
    pub unlabeled: usize,
    /// It was the last label of this group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// Why it cannot be done.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub obstacles: Vec<String>,
    /// Stands for exactly these assignments. `None` if there are obstacles.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approval: Option<String>,
}

impl Tracker {
    fn infos(&self) -> impl Iterator<Item = (&String, &LabelInfo)> {
        self.policy.iter().flat_map(|p| p.info.iter())
    }

    pub fn label_info(&self, key: &str) -> Option<&LabelInfo> {
        self.policy.as_ref()?.info.get(key)
    }

    fn called(&self, key: &str, wanted: &str) -> bool {
        self.label_info(key).map_or_else(|| same(key, wanted), |info| info.names(key).any(|name| same(name, wanted)))
    }

    /// What people see for a key.
    pub fn label_name<'a>(&'a self, key: &'a str) -> &'a str {
        self.label_info(key).and_then(|info| info.name.as_deref()).unwrap_or(key)
    }

    pub fn label_names<'a>(&'a self, keys: &'a Names) -> BTreeSet<&'a str> {
        keys.iter().map(|key| self.label_name(key)).collect()
    }

    pub(super) fn joined(&self, keys: &Names) -> String {
        if keys.is_empty() { "none".into() } else { self.label_names(keys).into_iter().collect::<Vec<_>>().join(", ") }
    }

    /// The key of a label by its name or an earlier one.
    pub fn label(&self, wanted: &str) -> std::result::Result<String, String> {
        if let Some(key) = self.labels.iter().find(|key| self.called(key, wanted)) {
            return Ok(key.clone());
        }
        if let Some(why) = self.retired(wanted) {
            return Err(why);
        }
        let names: Vec<_> = self.shown_labels().collect();
        find("label", wanted, names.iter())
    }

    pub(super) fn shown_labels(&self) -> impl Iterator<Item = String> {
        self.label_names(&self.labels).into_iter().map(str::to_owned).collect::<Vec<_>>().into_iter()
    }

    /// Taking the successor by itself could widen what somebody has selected, so it is only named.
    pub(super) fn retired(&self, wanted: &str) -> Option<String> {
        let (key, info) = self.infos().find(|(key, info)| info.retired() && self.called(key, wanted))?;
        let name = self.label_name(key);
        Some(match &info.merged_into {
            Some(target) => format!("{name} was merged into {}. Use that instead", self.label_name(target)),
            None => format!("{name} was deleted. Choose another label"),
        })
    }

    pub fn assignable(&self, key: &str) -> std::result::Result<(), String> {
        let archived = |name: &str| self.label_info(name).is_some_and(|info| info.archived);
        let group = self.groups().find(|(name, g)| g.labels.contains(key) && archived(name)).map(|(name, _)| name.as_str());
        match group.or_else(|| archived(key).then(|| self.label_name(key))) {
            Some(name) => {
                Err(format!("{} cannot be assigned, because {name} is archived. trk label {} --restore brings it back", self.label_name(key), word(name)))
            }
            None => Ok(()),
        }
    }

    /// Who has this name already, or had it.
    fn owner(&self, wanted: &str) -> Option<String> {
        if let Some((name, _)) = self.group(wanted) {
            return Some(if same(name, wanted) {
                format!("{name} is a label group")
            } else {
                format!("{wanted} is an earlier name of the label group {name}")
            });
        }
        let key = self.labels.iter().find(|key| self.called(key, wanted));
        key.map(|key| self.label_name(key))
            .map(|name| if same(name, wanted) { format!("{name} is a label") } else { format!("{wanted} is an earlier name of {name}") })
            .or_else(|| self.retired(wanted))
    }

    /// For a name that is to be defined.
    pub(super) fn earlier(&self, wanted: &str) -> Option<String> {
        let current = self.labels.iter().any(|key| same(self.label_name(key), wanted)) || self.groups().any(|(name, _)| same(name, wanted));
        if current { None } else { self.owner(wanted) }
    }

    /// No name, earlier or current, stands for two things.
    pub(super) fn sound_names(&self) -> bool {
        let mut taken = BTreeSet::new();
        let nothing = LabelInfo::default();
        let known = |key: &String| self.labels.contains(key) || self.groups().any(|(name, _)| name == key);
        let retired = self.infos().filter(|(key, _)| !known(key)).map(|(key, _)| key);
        self.infos().all(|(key, info)| info.retired() != known(key) && info.names(key).all(valid))
            && self.labels.iter().chain(self.groups().map(|(name, _)| name)).chain(retired).all(|key| {
                let names: BTreeSet<_> = self.label_info(key).unwrap_or(&nothing).names(key).map(str::to_lowercase).collect();
                names.into_iter().all(|name| taken.insert(name))
            })
    }
}

/// A name as an argument in a shell.
pub fn word(name: &str) -> String {
    let plain = name.chars().all(|c| c.is_alphanumeric() || "-_./:+".contains(c));
    if plain { name.into() } else { format!("'{}'", name.replace('\'', "'\\''")) }
}

/// Changes a label or a group by its name. Nothing of this touches an issue.
pub fn edit_label(view: &dyn View, context: &Context, wanted: &str, edit: &LabelEdit) -> Result<Decision<Tracker>> {
    decide(view, context, |work| {
        let tracker = &mut work.tracker;
        if tracker.policy.is_none() {
            return refuse("names and descriptions of labels need format 3. Preview the conversion with trk upgrade");
        }
        let group = tracker.group(wanted).map(|(name, _)| name.clone());
        let mut key = match &group {
            Some(name) => name.clone(),
            None => tracker.label(wanted)?,
        };
        let mut info = tracker.label_info(&key).cloned().unwrap_or_default();
        if let Some(name) = edit.rename.as_deref().map(str::trim) {
            if !valid(name) {
                return refuse("a label needs a name without commas or line breaks");
            }
            if !info.names(&key).any(|own| same(own, name))
                && let Some(owner) = tracker.owner(name)
            {
                return refuse(format!("{owner}. Choose another name"));
            }
            let old = tracker.label_name(&key).to_owned();
            info.former.insert(old);
            let policy = tracker.policy.as_mut().expect("checked above");
            policy.info.remove(&key);
            if group.is_some() {
                let values = policy.groups.remove(&key).expect("found above");
                policy.groups.insert(name.to_owned(), values);
                key = name.to_owned();
            } else {
                info.name = Some(name.to_owned()).filter(|name| *name != key);
            }
            info.former.retain(|other| !same(other, name) && !same(other, &key));
        }
        if let Some(text) = &edit.description {
            info.description = text.trim().into();
        }
        info.archived = edit.archived.unwrap_or(info.archived);
        if let Some(wanted) = edit.accepted_by_person.filter(|wanted| *wanted != info.accepted_by_person) {
            if group.is_some() {
                return refuse("a label group is no label of an issue. Say it for each of its labels");
            }
            if work.context.agent.is_some() {
                return refuse("only a person decides who accepts the issues with a label");
            }
            info.accepted_by_person = wanted;
        }
        put(tracker, key, info);
        if !tracker.sound_groups() {
            return refuse("ambiguous labels. Check names and label groups before continuing");
        }
        Ok(tracker.clone())
    })
}

fn put(tracker: &mut Tracker, key: String, info: LabelInfo) {
    let known = &mut tracker.policy.as_mut().expect("only with a policy").info;
    if info == LabelInfo::default() {
        known.remove(&key)
    } else {
        known.insert(key, info)
    };
}

/// What it would do. `into` is the label that takes its place, otherwise it is deleted.
pub fn label_impact(view: &dyn View, context: &Context, wanted: &str, into: Option<&str>) -> Result<Retirement> {
    observe(view, context, |work| Ok(impact(work, wanted, into)?.impact))
}

/// Does it, if the assignments are still the ones that the approval stands for.
pub fn retire_label(view: &dyn View, context: &Context, wanted: &str, into: Option<&str>, approval: &str) -> Result<Decision<Retirement>> {
    decide(view, context, |work| {
        let Plan { key, target, numbers, impact } = impact(work, wanted, into)?;
        if !impact.obstacles.is_empty() {
            return refuse(impact.obstacles.join(". "));
        }
        if impact.approval.as_deref() != Some(approval) {
            return refuse("the assignments are not those of the preview any more. Repeat the command without --apply to see what has changed");
        }
        if work.context.agent.is_some() {
            return refuse("only a person can merge or delete a label, because it cannot be undone. Show them the preview and its command");
        }
        for number in numbers {
            let labels = &mut work.issue(number)?.labels;
            labels.remove(&key);
            labels.extend(target.clone());
        }
        let tracker = &mut work.tracker;
        tracker.labels.remove(&key);
        let policy = tracker.policy.as_mut().expect("checked with the impact");
        policy.move_points(&key, target.as_ref());
        policy.groups.values_mut().for_each(|group| {
            group.labels.remove(&key);
        });
        if let Some(group) = &impact.group {
            policy.groups.remove(group);
            policy.info.remove(group);
        }
        // What was merged into this one goes where this one goes.
        for (_, info) in policy.info.iter_mut().filter(|(_, info)| info.merged_into.as_ref() == Some(&key)) {
            info.merged_into.clone_from(&target);
            info.deleted = target.is_none();
        }
        let mut info = policy.info.remove(&key).unwrap_or_default();
        (info.archived, info.deleted, info.merged_into) = (false, target.is_none(), target);
        policy.info.insert(key, info);
        Ok(impact)
    })
}

struct Plan {
    key: String,
    target: Option<String>,
    numbers: Vec<u64>,
    impact: Retirement,
}

fn impact(work: &mut Work, wanted: &str, into: Option<&str>) -> Rule<Plan> {
    let tracker = &work.tracker;
    if tracker.policy.is_none() {
        return refuse("retiring a label needs format 3. Preview the conversion with trk upgrade");
    }
    tracker.leaf(wanted)?;
    let key = tracker.label(wanted)?;
    let target = into.map(|name| tracker.leaf(name).and_then(|()| tracker.label(name))).transpose()?;
    if target.as_ref() == Some(&key) {
        return refuse(format!("{} cannot be merged into itself", tracker.label_name(&key)));
    }
    if let Some(target) = &target {
        tracker.assignable(target)?;
    }
    if !work.view.identities_complete(tracker)? {
        return refuse("cannot check every issue. Run trk doctor before retiring a label");
    }
    let last = tracker.groups().find(|(_, g)| g.labels.len() == 1 && g.labels.contains(&key)).map(|(name, _)| name.clone());
    let shown = |key: &String| tracker.label_name(key).to_owned();
    let mut found = Retirement { label: shown(&key), into: target.as_ref().map(shown), group: last, ..Retirement::default() };
    if target.is_none()
        && let Some(point) = tracker.common_points().find(|p| p.label.as_ref() == Some(&key))
    {
        // It would otherwise be asked of every issue.
        found.obstacles.push(format!("the common point {} is only for this label. Remove it first with trk points --remove {}", point.name(), point.name()));
    }
    let (mut numbers, mut before) = (Vec::new(), BTreeMap::new());
    for record in work.view.all_issues()? {
        let issue: Issue = serde_json::from_value(record).map_err(|_| Error::Denied(damaged("an issue")))?;
        let name = tracker.name(issue.number);
        // Its worker checks the selection again and again, and would have to stop.
        if let Some(run) = issue.run().filter(|_| issue.is_open())
            && LabelScope::of(run)?.names().any(|name| tracker.called(&key, name) || tracker.group(name).is_some_and(|(g, _)| Some(g) == found.group.as_ref()))
        {
            found.obstacles.push(format!("the run of {name} has selected its work by this label. Wait until it ends"));
        }
        if !issue.labels.contains(&key) {
            continue;
        }
        found.issues += 1;
        found.closed += usize::from(!issue.is_open());
        found.both += usize::from(target.as_ref().is_some_and(|t| issue.labels.contains(t)));
        let mut after = issue.labels.clone();
        after.remove(&key);
        after.extend(target.clone());
        found.unlabeled += usize::from(after.is_empty());
        let conflict =
            |(group, g): (&String, &LabelGroup)| g.conflicts(&after).then(|| format!("{name} would have several labels of {group}. Decide there first"));
        found.obstacles.extend(tracker.groups().filter_map(conflict));
        numbers.push(issue.number);
        before.insert(issue.id, issue.labels);
    }
    if found.obstacles.is_empty() {
        let digest = crate::tracker::digest(&serde_json::json!([key, target, before, tracker.policy]));
        found.approval = Some(digest[..12].to_owned());
    }
    Ok(Plan { key, target, numbers, impact: found })
}
