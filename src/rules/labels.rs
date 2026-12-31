//! Project vocabulary and concurrent assignments. See docs/specs/labels.md.
use super::{Context, Decision, Edit, Issue, Rule, Tracker, View, damaged, decide, refuse, work::Work};
use crate::storage::{self, Error};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Names = BTreeSet<String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelMode {
    Single,
    Multi,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelGroup {
    pub mode: LabelMode,
    pub labels: Names,
}

pub(super) const LIMIT: usize = 250;

pub(super) fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.trim().to_lowercase()
}

pub(super) fn valid(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && !name.contains([',', '\n', '\r'])
}

impl LabelGroup {
    fn choices(&self, values: &Names) -> Names {
        self.labels.intersection(values).cloned().collect()
    }
    pub(super) fn conflicts(&self, values: &Names) -> bool {
        self.mode == LabelMode::Single && self.labels.intersection(values).nth(1).is_some()
    }
}

impl Tracker {
    pub fn groups(&self) -> impl Iterator<Item = (&String, &LabelGroup)> + Clone {
        self.policy.iter().flat_map(|p| p.groups.iter())
    }

    pub(super) fn sound_groups(&self) -> bool {
        if self.policy.as_ref().is_none_or(|p| p.groups.is_empty() && p.info.is_empty()) {
            return true;
        }
        let mut assigned = BTreeSet::new();
        self.sound_names()
            && self.groups().all(|(name, g)| {
                valid(name) && (1..=LIMIT).contains(&g.labels.len()) && g.labels.iter().all(|l| valid(l) && self.labels.contains(l) && assigned.insert(l))
            })
    }

    pub(crate) fn group(&self, wanted: &str) -> Option<(&String, &LabelGroup)> {
        self.groups().find(|(name, _)| same(name, wanted) || self.label_info(name).is_some_and(|info| info.former.iter().any(|n| same(n, wanted))))
    }

    pub fn assignments<'a>(&'a self, issue: &'a Issue) -> BTreeMap<&'a str, BTreeSet<&'a str>> {
        self.groups()
            .filter(|(_, g)| !g.labels.is_disjoint(&issue.labels))
            .map(|(n, g)| (n.as_str(), g.labels.intersection(&issue.labels).map(|l| self.label_name(l)).collect()))
            .collect()
    }

    pub fn free_labels(&self) -> Names {
        let mut free = self.labels.clone();
        for (_, g) in self.groups() {
            free.retain(|l| !g.labels.contains(l));
        }
        free
    }

    pub(super) fn leaf(&self, name: &str) -> Result<(), String> {
        if let Some((n, g)) = self.group(name) {
            return Err(format!("{n} is a label group. Choose from {}", self.joined(&g.labels)));
        }
        Ok(())
    }

    fn resolve_labels(&self, values: &[String]) -> Result<Names, String> {
        values
            .iter()
            .map(|name| {
                self.leaf(name)?;
                self.label(name)
            })
            .collect()
    }

    pub fn check_labels(&self, values: &[String]) -> Result<(), String> {
        self.validate_choices(&self.resolve_labels(values)?)
    }

    pub(super) fn choice_problems<'a>(&'a self, values: &'a Names) -> impl Iterator<Item = String> + 'a {
        self.groups()
            .filter(|(_, group)| group.conflicts(values))
            .map(|(name, group)| format!("choose only one label from {name}, received {}", self.joined(&group.choices(values))))
    }

    pub(super) fn validate_choices(&self, values: &Names) -> Result<(), String> {
        self.choice_problems(values).next().map_or(Ok(()), Err)
    }

    /// Keep a typed conflict in the draft even when the proposed choice was a clear.
    pub fn merge_labels(&self, before: &str, mine: &str, theirs: &str) -> (String, Vec<String>) {
        let parse =
            |text: &str| text.split(',').map(str::trim).filter(|n| !n.is_empty()).map(|n| self.label(n).unwrap_or_else(|_| n.into())).collect::<Names>();
        let (before, mine, mut out) = (parse(before), parse(mine), parse(theirs));
        let mut problems = Vec::new();
        for (name, g) in self.groups().filter(|(_, g)| g.mode == LabelMode::Single) {
            let (old, wanted, now) = (g.choices(&before), g.choices(&mine), g.choices(&out));
            if wanted != old && now != old && now != wanted {
                problems.push(format!("Resolve {name}: stored {}, yours {}. Check labels and remove this line", self.joined(&now), self.joined(&wanted)));
                out.retain(|l| !g.labels.contains(l));
                out.extend(wanted);
            }
        }
        out.retain(|l| mine.contains(l) || !before.contains(l));
        out.extend(mine.difference(&before).cloned());
        (self.label_names(&out).into_iter().collect::<Vec<_>>().join(", "), problems)
    }
}

/// Register free labels or grow one group. No issue record changes when its values are grouped.
pub fn define_labels(view: &dyn View, context: &Context, group: Option<&str>, mode: Option<LabelMode>, names: &[String]) -> storage::Result<Decision<Tracker>> {
    decide(view, context, |work| {
        let tracker = &mut work.tracker;
        let name = group.map(|n| tracker.group(n).map_or_else(|| n.trim().to_owned(), |(k, _)| k.clone()));
        let mut existing = false;
        let mut values = Names::new();
        if let Some(n) = &name {
            if tracker.policy.is_none() {
                return refuse("label groups need format 3. Preview the conversion with trk upgrade");
            }
            if !valid(n) {
                return refuse("a label group needs a nonempty name without commas or line breaks");
            }
            if let Some(found) = tracker.labels.iter().find(|l| same(tracker.label_name(l), n)) {
                return refuse(format!("{} is a label. Give the label group another name", tracker.label_name(found)));
            }
            if tracker.group(n).is_none()
                && let Some(why) = tracker.earlier(n)
            {
                return refuse(format!("{why}. Give the label group another name"));
            }
        } else if mode.is_some() {
            return refuse("choose a label group with --group");
        }
        for wanted in names.iter().map(|n| n.trim()) {
            if !valid(wanted) {
                return refuse("a label needs a name without commas or line breaks");
            }
            tracker.leaf(wanted)?;
            if name.as_ref().is_some_and(|n| same(n, wanted)) {
                return refuse(format!("{wanted} cannot be both a label group and a label"));
            }
            if let Some(why) = tracker.earlier(wanted) {
                return refuse(format!("{why}. Choose another name"));
            }
            let label = match tracker.labels.iter().find(|l| same(tracker.label_name(l), wanted)) {
                Some(found) => {
                    existing |= !values.contains(found);
                    found.clone()
                }
                None => {
                    tracker.labels.insert(wanted.to_owned());
                    wanted.to_owned()
                }
            };
            if let Some(target) = &name
                && let Some((other, _)) = tracker.groups().find(|(k, g)| *k != target && g.labels.contains(&label))
            {
                return refuse(format!("{} already belongs to label group {other}", tracker.label_name(&label)));
            }
            values.insert(label);
        }
        if let Some(name) = name {
            let previous = tracker.group(&name).map(|(_, g)| g);
            let mode = mode.or_else(|| previous.map(|g| g.mode)).unwrap_or(if existing { LabelMode::Multi } else { LabelMode::Single });
            if let Some(g) = previous {
                values.extend(g.labels.iter().cloned())
            }
            if values.is_empty() {
                return refuse(format!("give at least one label for label group {name}"));
            }
            if values.len() > LIMIT {
                return refuse(format!("label group {name} can have at most {LIMIT} labels"));
            }
            let next = LabelGroup { mode, labels: values };
            if mode == LabelMode::Single && previous != Some(&next) && (existing || previous.is_some_and(|g| g.mode == LabelMode::Multi)) {
                if !view.identities_complete(tracker)? {
                    return refuse("cannot check every issue. Run trk doctor before changing label groups");
                }
                let mut count = 0;
                for record in view.all_issues()? {
                    let issue: Issue = serde_json::from_value(record).map_err(|_| Error::Denied(damaged("an issue")))?;
                    if next.conflicts(&issue.labels) {
                        count += 1;
                    }
                }
                if count > 0 {
                    let noun = if count == 1 { "issue has" } else { "issues have" };
                    return refuse(format!("{name}: {count} {noun} multiple labels. Keep one per issue or use --mode multi"));
                }
            }
            tracker.policy.as_mut().expect("checked above").groups.insert(name, next);
            if !tracker.sound_groups() {
                return refuse("ambiguous labels. Check names and label groups before continuing");
            }
        }
        Ok(tracker.clone())
    })
}

/// The first assignment evaluated by a command, kept across stale writes and process restarts.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelBasis {
    issues: BTreeMap<u64, (String, Names)>,
    singles: Vec<Names>,
}

impl LabelBasis {
    pub fn covers(&self, numbers: &[u64]) -> bool {
        numbers.iter().all(|n| self.issues.contains_key(n))
    }

    /// The cache can contain some but not all targets. Keep the first known assignment of each target across refreshes (LG-04).
    pub fn read(view: &dyn View, numbers: &[u64], older: bool, previous: Option<Self>) -> storage::Result<Self> {
        // LG-04. On restart, only an input read from the locked marker can establish the original choices.
        // A crash between refresh and recording the complete set can already have replaced the local copy.
        if older {
            return Ok(Self { issues: BTreeMap::new(), singles: Vec::new() });
        }
        let mut basis = match previous {
            Some(partial) => partial,
            None => {
                let tracker = super::settings(view.record("tracker")?.unwrap_or_default()).map_err(Error::Denied)?;
                let singles = tracker.groups().filter(|(_, g)| g.mode == LabelMode::Single).map(|(_, g)| g.labels.clone()).collect();
                Self { issues: BTreeMap::new(), singles }
            }
        };
        for n in numbers {
            if let std::collections::btree_map::Entry::Vacant(slot) = basis.issues.entry(*n)
                && let Some(record) = view.record(&format!("issues/{n}"))?
            {
                let issue: Issue = serde_json::from_value(record).map_err(|_| Error::Denied(damaged("an issue")))?;
                slot.insert((issue.id, issue.labels));
            }
        }
        Ok(basis)
    }
}

/// An archived label stays where it is, but does not come to another issue.
fn fresh(tracker: &Tracker, wanted: &Names, current: &Names) -> Result<(), String> {
    wanted.difference(current).try_for_each(|label| tracker.assignable(label))
}

fn conflict<T>(reason: String) -> Rule<T> {
    super::correct(reason, [super::Correction::Labels])
}

impl Edit {
    pub fn changes_labels(&self) -> bool {
        self.replace_labels.is_some() || !self.add_labels.is_empty() || !self.remove_labels.is_empty()
    }

    pub(super) fn labels_for(&self, work: &mut Work, number: u64, basis: Option<&LabelBasis>) -> Rule<Option<Names>> {
        if !self.changes_labels() {
            return Ok(None);
        }
        let name = work.name(number);
        let issue = work.issue(number)?;
        let current = issue.labels.clone();
        let original = match basis.and_then(|b| b.issues.get(&number)) {
            Some((id, _)) if *id != issue.id => return refuse(format!("{name} has a different identity. Check trk doctor")),
            Some((_, values)) => values,
            None if basis.is_some() => {
                return conflict(format!("{name}: comparison lost, now {}", work.tracker.joined(&current)));
            }
            None => self.base.as_ref().map_or(&current, |base| &base.labels),
        };
        let tracker = &work.tracker;
        if let Some(labels) = &self.replace_labels {
            if !self.add_labels.is_empty() || !self.remove_labels.is_empty() {
                return refuse("use --labels alone, without --label or --not-label");
            }
            let wanted = tracker.resolve_labels(labels)?;
            tracker.validate_choices(&wanted)?;
            fresh(tracker, &wanted, &current)?;
            if &current != original && current != wanted {
                return conflict(format!("{name} labels changed to {}", tracker.joined(&current)));
            }
            return Ok(Some(wanted));
        }
        let add = tracker.resolve_labels(&self.add_labels)?;
        let remove = tracker.resolve_labels(&self.remove_labels)?;
        if let Some(label) = add.intersection(&remove).find(|l| tracker.groups().any(|(_, g)| g.mode == LabelMode::Single && g.labels.contains(*l))) {
            return refuse(format!("cannot add and remove {} together", tracker.label_name(label)));
        }
        tracker.validate_choices(&add)?;
        fresh(tracker, &add, &current)?;
        let mut disputes = Vec::new();
        if let Some(first) = basis {
            for (group_name, group) in tracker.groups().filter(|(_, g)| g.mode == LabelMode::Multi && !g.labels.is_disjoint(&add)) {
                if first.singles.iter().any(|old| {
                    !old.is_disjoint(&add)
                        && !old.is_disjoint(&group.labels)
                        && old.iter().any(|n| (current.contains(n) || original.contains(n)) && !remove.contains(n) && !add.contains(n))
                }) {
                    disputes.push(format!("{group_name} now allows multiple choices ({})", tracker.joined(&group.choices(&current))));
                }
            }
        }
        let mut next = current.clone();
        for (group, g) in tracker.groups().filter(|(_, g)| g.mode == LabelMode::Single) {
            if g.labels.is_disjoint(&add) && g.labels.is_disjoint(&remove) {
                continue;
            }
            let old = g.choices(original);
            let now = g.choices(&current);
            let mut wanted = g.choices(&add);
            if wanted.is_empty() {
                wanted.extend(old.difference(&remove).cloned());
            } else if !now.is_empty()
                && wanted != now
                && let Some(base) = basis
                && !base.singles.iter().any(|labels| wanted.is_subset(labels) && now.is_subset(labels))
            {
                disputes.push(format!("{group} now requires a single choice ({})", tracker.joined(&now)));
                continue;
            }
            if now != old && now != wanted {
                disputes.push(format!("{group} now {}", tracker.joined(&now)));
                continue;
            }
            next.retain(|l| !g.labels.contains(l));
            next.extend(wanted);
        }
        if !disputes.is_empty() {
            return conflict(format!("{name}: {}", disputes.join(", ")));
        }
        next.extend(add);
        next.retain(|l| !remove.contains(l));
        tracker.validate_choices(&next)?;
        Ok(Some(next))
    }
}
