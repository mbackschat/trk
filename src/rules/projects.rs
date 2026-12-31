//! Projects, `docs/specs/projects.md`: goals that need several milestones.
use super::{Context, Decision, Description, Issue, Rule, Tracker, View, decide, labels::same, milestones::milestone_number, refuse, work::Work};
use crate::storage::{Error, Result};
use crate::time::Time;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Kept in the policy, so that a program that does not know projects refuses the tracker instead of losing them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Project {
    /// What issues and milestones store. It stays when the name changes and is never given to another project.
    pub key: String,
    pub name: String,
    /// They still find it.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub former: BTreeSet<String>,
    /// The goal, and how reaching it is proven.
    pub description: String,
    /// The member in charge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<Time>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed: Option<Time>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProjectEdit {
    pub rename: Option<String>,
    pub description: Option<Description>,
    /// None takes the person out of charge.
    pub lead: Option<Option<String>>,
    pub due: Option<String>,
    pub closed: Option<bool>,
    /// Comes right before this one, or last.
    pub before: Option<Option<String>>,
    /// Milestones that belong to it from now on, with their issues.
    pub milestones: Vec<String>,
    /// With where its milestones and issues go: nobody has said, to no project, or to another one.
    pub removed: Option<Option<Option<String>>>,
}

impl Tracker {
    /// In the order in which people see them, without removed ones.
    pub fn projects(&self) -> impl Iterator<Item = &Project> {
        self.policy.iter().flat_map(|policy| &policy.projects).filter(|project| project.removed.is_none())
    }

    pub fn project(&self, key: &str) -> Option<&Project> {
        self.projects().find(|project| project.key == key)
    }

    /// The one that had this name last and was removed. A repeated removal is about that one.
    pub fn removed_project(&self, name: &str) -> Option<&Project> {
        self.policy.iter().flat_map(|policy| &policy.projects).rfind(|project| project.removed.is_some() && same(&project.name, name))
    }

    /// By its name, an earlier one or its key. Names and keys never stand for two of them, so a key that a claim has stored stays right.
    pub fn find_project(&self, wanted: &str) -> std::result::Result<&Project, String> {
        let wanted = wanted.trim();
        let by = |fits: &dyn Fn(&&Project) -> bool| self.projects().find(fits);
        by(&|one| same(&one.name, wanted))
            .or_else(|| by(&|one| one.key == wanted.to_lowercase()))
            .or_else(|| by(&|one| one.former.iter().any(|name| same(name, wanted))))
            .ok_or_else(|| {
                let names: Vec<_> = self.projects().filter(|one| one.closed.is_none()).map(|one| one.name.as_str()).collect();
                let valid = if names.is_empty() { "none yet".into() } else { names.join(", ") };
                format!("unknown project \"{wanted}\". Valid: {valid}. Add one with trk project \"name\" --description \"goal\"")
            })
    }

    /// Through its milestone. Only an issue without one says it itself.
    pub fn project_of(&self, issue: &Issue) -> Option<&Project> {
        let key = match issue.milestone {
            Some(number) => self.milestone(number)?.project.as_ref(),
            None => issue.project.as_ref(),
        };
        self.project(key?)
    }

    pub(super) fn sound_projects(&self) -> bool {
        let Some(policy) = &self.policy else { return true };
        let mut keys = BTreeSet::new();
        policy.projects.iter().all(|project| !project.key.is_empty() && !project.name.trim().is_empty() && keys.insert(&project.key))
    }
}

/// Issues that are done and all that count, over all its milestones. Each issue is in one place only, so none counts twice.
pub fn project_progress(tracker: &Tracker, issues: &[Issue], key: &str) -> (usize, usize) {
    super::milestones::progress(tracker, issues.iter().filter(|issue| tracker.project_of(issue).is_some_and(|project| project.key == key)))
}

/// Creates a project or changes one. Several milestones come along in the same change.
pub fn edit_project(view: &dyn View, context: &Context, wanted: &str, edit: &ProjectEdit) -> Result<Decision<Project>> {
    decide(view, context, |work| {
        if work.tracker.policy.is_none() {
            return refuse("projects need format 3. Preview the conversion with trk upgrade");
        }
        let key = match work.tracker.find_project(wanted).map(|project| project.key.clone()) {
            Ok(key) => key,
            Err(why) => add(&mut work.tracker, wanted, edit, why)?,
        };
        if let Some(name) = edit.rename.as_deref().map(str::trim) {
            check_name(&work.tracker, name, Some(&key))?;
            let project = of(&mut work.tracker, &key);
            let old = std::mem::replace(&mut project.name, name.to_owned());
            project.former.insert(old);
            project.former.retain(|other| !same(other, name));
        }
        if let Some(Description { text, read }) = &edit.description {
            let project = of(&mut work.tracker, &key);
            if project.description != *read && project.description != *text {
                return super::correct(
                    format!(
                        "the goal of {} is not the one you have read. Take this into account and repeat the command:\n{}",
                        project.name, project.description
                    ),
                    [super::Correction::Project(key, project.description.clone())],
                );
            }
            if text.trim().is_empty() {
                return refuse("say what the goal of the project is and how reaching it is proven");
            }
            project.description.clone_from(text);
        }
        if let Some(lead) = &edit.lead {
            let known = lead.as_ref().map(|name| super::find("member", name, work.tracker.members.iter())).transpose()?;
            of(&mut work.tracker, &key).lead = known;
        }
        if let Some(due) = edit.due.as_deref().map(super::planning::date).transpose()? {
            of(&mut work.tracker, &key).due = due;
        }
        if let Some(before) = &edit.before {
            place(&mut work.tracker, &key, before.as_deref())?;
        }
        if edit.closed == Some(false) {
            of(&mut work.tracker, &key).closed = None;
        }
        for name in &edit.milestones {
            let number = milestone_number(&work.tracker, name)?;
            into(&mut work.tracker, number, Some(&key))?;
        }
        if edit.closed == Some(true) {
            close(work, &key)?;
        }
        if let Some(target) = &edit.removed {
            remove(work, &key, target.as_ref())?;
        }
        Ok(work.tracker.policy.iter().flat_map(|policy| &policy.projects).find(|project| project.key == key).expect("found above").clone())
    })
}

fn of<'a>(tracker: &'a mut Tracker, key: &str) -> &'a mut Project {
    tracker.policy.as_mut().and_then(|policy| policy.projects.iter_mut().find(|project| project.key == key)).expect("a known project")
}

/// A wrong name must not become a project, so a new one says what it is for.
fn add(tracker: &mut Tracker, name: &str, edit: &ProjectEdit, unknown: String) -> Rule<String> {
    let name = name.trim();
    let Some(goal) = edit.description.as_ref().map(|description| description.text.trim_end()).filter(|goal| !goal.trim().is_empty()) else {
        return refuse(unknown);
    };
    check_name(tracker, name, None)?;
    let word: String = name.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let word = word.split('-').filter(|part| !part.is_empty()).collect::<Vec<_>>().join("-");
    let used = |key: &str| tracker.policy.iter().flat_map(|policy| &policy.projects).any(|project| project.key == key);
    // The name of another one would lead there, also where a claim has stored this key.
    let taken = |key: &str| used(key) || tracker.find_project(key).is_ok();
    let key = std::iter::once(word.clone()).chain((2..).map(|n| format!("{word}-{n}"))).find(|key| !key.is_empty() && !taken(key)).expect("endless");
    tracker.policy.as_mut().expect("checked by the caller").projects.push(Project {
        key: key.clone(),
        name: name.into(),
        description: goal.into(),
        ..Project::default()
    });
    Ok(key)
}

fn check_name(tracker: &Tracker, name: &str, own: Option<&str>) -> Rule<()> {
    if name.is_empty() || name.contains(char::is_control) || name.contains(',') || name.eq_ignore_ascii_case("none") || !name.chars().any(char::is_alphanumeric)
    {
        return refuse(format!("{name:?} cannot be the name of a project. Use words without a comma"));
    }
    if name.chars().count() > 60 {
        return refuse("a project needs a name of at most 60 characters. What it is about goes into --description");
    }
    // An earlier name goes on meaning the project that had it.
    match tracker.find_project(name) {
        Ok(other) if Some(other.key.as_str()) != own => refuse(format!("the project {} is called that already, or was", other.name)),
        _ => Ok(()),
    }
}

fn place(tracker: &mut Tracker, key: &str, before: Option<&str>) -> Rule<()> {
    let next = before.map(|name| tracker.find_project(name).map(|project| project.key.clone())).transpose()?;
    if next.as_deref() == Some(key) {
        return refuse("a project cannot come before itself");
    }
    let projects = &mut tracker.policy.as_mut().expect("it has a project").projects;
    let from = projects.iter().position(|project| project.key == key).expect("a known project");
    let moved = projects.remove(from);
    let to = next.and_then(|next| projects.iter().position(|project| project.key == next)).unwrap_or(projects.len());
    projects.insert(to, moved);
    Ok(())
}

/// Its issues follow, because they say nothing about it themselves.
pub(super) fn into(tracker: &mut Tracker, milestone: u64, project: Option<&str>) -> Rule<()> {
    if let Some(project) = project.and_then(|key| tracker.project(key)) {
        open(project)?;
    }
    let Some(found) = tracker.milestones.iter_mut().find(|one| one.number == milestone) else { return refuse(format!("there is no milestone M{milestone}")) };
    found.project = project.map(str::to_owned);
    Ok(())
}

fn open(project: &Project) -> Rule<()> {
    if project.closed.is_some() {
        return refuse(format!("{0} is closed. Open it again with trk project \"{0}\" --reopen", project.name));
    }
    Ok(())
}

/// Puts an issue without a milestone into a project.
pub(super) fn assign(work: &mut Work, number: u64, wanted: Option<&str>) -> Rule<()> {
    let project = wanted.map(|name| work.tracker.find_project(name).cloned()).transpose()?;
    let issue = work.issue(number)?.clone();
    let now = work.tracker.project_of(&issue).map(|project| project.key.clone());
    let key = project.as_ref().map(|project| project.key.clone());
    if now == key {
        return Ok(());
    }
    if let Some(milestone) = issue.milestone {
        let name = work.name(number);
        let options = match &project {
            Some(project) => format!("Take the milestone and all its issues along with trk milestone M{milestone} --project \"{}\", or", project.name),
            None => "To take only this issue out,".into(),
        };
        return refuse(format!("{name} belongs to a project through M{milestone}. {options} add --milestone none"));
    }
    if let Some(project) = &project {
        open(project)?;
    }
    work.issue(number)?.project = key;
    Ok(())
}

/// An open issue in a closed project would be left out wherever people look for what is to be done. So whatever has brought one there, by its
/// state, its milestone, its parent or an undo, opens the project again.
pub(super) fn settle(work: &mut Work) {
    if work.tracker.projects().all(|project| project.closed.is_none()) {
        return;
    }
    let project = |issue: &Issue| work.tracker.project_of(issue).filter(|project| project.closed.is_some()).map(|project| project.key.clone());
    let again: BTreeSet<String> = work.touched().filter(|issue| issue.is_open()).filter_map(project).collect();
    for key in again {
        of(&mut work.tracker, &key).closed = None;
    }
}

fn close(work: &mut Work, key: &str) -> Rule<()> {
    let left: Vec<_> = work.open()?.values().filter(|issue| issue.is_open()).map(|issue| (*issue).clone()).collect();
    let left: Vec<_> = left.iter().filter(|issue| work.tracker.project_of(issue).is_some_and(|project| project.key == key)).map(|issue| issue.number).collect();
    let name = of(&mut work.tracker, key).name.clone();
    if !left.is_empty() {
        return refuse(format!("{name} still has open issues: {}. Finish them or move them", work.names(left)));
    }
    let now = work.context.now;
    let project = of(&mut work.tracker, key);
    project.closed = project.closed.or(Some(now));
    Ok(())
}

fn remove(work: &mut Work, key: &str, target: Option<&Option<String>>) -> Rule<()> {
    let name = of(&mut work.tracker, key).name.clone();
    let mut direct = Vec::new();
    if !work.view.identities_complete(&work.tracker)? {
        return refuse("cannot check every issue. Run trk doctor before removing a project");
    }
    for record in work.view.all_issues()? {
        let issue: Issue = serde_json::from_value(record).map_err(|_| Error::Denied(super::damaged("an issue")))?;
        // Its worker checks the selection again and again, and would have to stop.
        if let Some(run) = issue.run().filter(|_| issue.is_open())
            && super::LabelScope::of(run)?.project() == Some(key)
        {
            return refuse(format!("the run of {} has selected its work by {name}. Wait until it ends", work.name(issue.number)));
        }
        if issue.project.as_deref() == Some(key) {
            direct.push(issue.number);
        }
    }
    let inside: Vec<_> =
        work.tracker.milestones.iter().filter(|milestone| milestone.project.as_deref() == Some(key)).map(|milestone| milestone.number).collect();
    let to = match target {
        None if inside.is_empty() && direct.is_empty() => None,
        None => {
            return refuse(format!(
                "{name} has {} and {}. Say what becomes of them: --issues clear (they stay, in no project), or another project such as --issues \"name\"",
                several(inside.len(), "milestone"),
                several(direct.len(), "single issue"),
            ));
        }
        Some(None) => None,
        Some(Some(other)) => {
            let other = work.tracker.find_project(other)?;
            if other.key == key {
                return refuse(format!("{name} is the one that is removed. Name another project"));
            }
            open(other)?;
            Some(other.key.clone())
        }
    };
    for milestone in work.tracker.milestones.iter_mut().filter(|milestone| milestone.project.as_deref() == Some(key)) {
        milestone.project.clone_from(&to);
    }
    for number in direct {
        work.issue(number)?.project.clone_from(&to);
    }
    let now = work.context.now;
    of(&mut work.tracker, key).removed = Some(now);
    Ok(())
}

fn several(count: usize, what: &str) -> String {
    if count == 1 { format!("1 {what}") } else { format!("{count} {what}s") }
}
