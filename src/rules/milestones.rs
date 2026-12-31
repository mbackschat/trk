//! Milestones, `docs/specs/issues.md#milestones`.

use super::{Category, Context, Decision, Description, Issue, Milestone, Rule, Tracker, View, damaged, decide, refuse, work::Work};
use crate::storage::{Error, Result};
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MilestoneEdit {
    pub title: Option<String>,
    pub description: Option<Description>,
    pub closed: Option<bool>,
    /// As a person writes it, or none.
    pub due: Option<String>,
    /// Comes right before this one, or last.
    pub before: Option<Option<u64>>,
    /// `false` also brings back a removed one.
    pub archived: Option<bool>,
    pub removed: Option<Removal>,
    /// By name, or none. Its issues come along.
    pub project: Option<Option<String>>,
}

/// What becomes of the issues of a milestone that is removed.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Removal {
    /// Nobody has said, which is only possible without issues.
    Undecided,
    /// They still name it.
    Keep,
    Clear,
    Move(u64),
}

/// Finds a milestone by `M3`, `3`, its title or both together, as `trk` prints it.
pub fn milestone_number(tracker: &Tracker, wanted: &str) -> std::result::Result<u64, String> {
    let wanted = wanted.trim();
    let titled = |title: &str| tracker.milestones.iter().find(|m| m.removed.is_none() && m.title.to_lowercase() == title.to_lowercase());
    let numbered = named(wanted).and_then(|number| tracker.milestone(number));
    let title = wanted.split_once(char::is_whitespace).map(|(_, title)| title.trim());
    if let (Some(found), Some(title)) = (numbered, title)
        && found.title.to_lowercase() != title.to_lowercase()
    {
        return Err(format!("{} has the title \"{}\", not \"{title}\"", found.name(), found.title));
    }
    numbered.or_else(|| titled(wanted)).map(|m| m.number).ok_or_else(|| {
        let open: Vec<_> = tracker.milestones.iter().filter(|m| m.closed.is_none()).map(|m| format!("{} {}", m.name(), m.title)).collect();
        format!(
            "unknown milestone \"{wanted}\". Valid: {}. Add one with trk milestone \"title\"",
            if open.is_empty() { "none yet".into() } else { open.join(", ") }
        )
    })
}

/// The number in `M3`, `3` or `M3 title`.
pub fn named(text: &str) -> Option<u64> {
    let text = text.trim();
    let first = text.split_whitespace().next()?;
    // "3 weeks of rest" is a title.
    let number = first.strip_prefix(['M', 'm']).or((first == text).then_some(first))?;
    number.parse().ok()
}

/// Anything else could not be told apart from another milestone's number.
pub(super) fn worded(title: &str) -> Rule<()> {
    if named(title).is_some() {
        return refuse(format!("\"{title}\" begins like the number of a milestone. Give it a title in words, the number comes by itself"));
    }
    Ok(())
}

/// Issues that are done, and all that count. What was dropped does not count, and a batch is only a way to work on its parts.
pub fn milestone_progress(tracker: &Tracker, issues: &[Issue], number: u64) -> (usize, usize) {
    progress(tracker, issues.iter().filter(|issue| issue.milestone == Some(number)))
}

pub(super) fn progress<'a>(tracker: &Tracker, issues: impl Iterator<Item = &'a Issue>) -> (usize, usize) {
    let dropped = |i: &Issue| tracker.state(&i.state).is_some_and(|s| matches!(s.category, Category::Canceled | Category::Duplicate));
    let counted: Vec<_> = issues.filter(|i| !i.batch && !dropped(i)).collect();
    (counted.iter().filter(|i| i.completed.is_some()).count(), counted.len())
}

/// Creates a milestone, or finds the one that an earlier try of the same command has created.
pub fn create_milestone(
    view: &dyn View,
    context: &Context,
    title: &str,
    description: Option<&str>,
    due: Option<&str>,
    project: Option<&str>,
) -> Result<Decision<Milestone>> {
    decide(view, context, |work| {
        let title = super::people::title(title)?;
        worded(&title)?;
        let description = description.map(str::trim_end);
        let due = due.map(super::planning::date).transpose()?.flatten();
        let project = project.map(|name| work.tracker.find_project(name).map(|project| project.key.clone())).transpose()?;
        if let Some(found) = work.tracker.milestones.iter().find(|m| m.removed.is_none() && m.title.to_lowercase() == title.to_lowercase()) {
            return match description {
                Some(text) if text != found.description => {
                    refuse(format!("{0} has this title already. Change its description with trk milestone {0} --description", found.name()))
                }
                _ if due.is_some() && due != found.due => {
                    refuse(format!("{0} has this title already. Change its date with trk milestone {0} --due", found.name()))
                }
                _ if project.is_some() && project != found.project => {
                    refuse(format!("{0} has this title already. Change its project with trk milestone {0} --project", found.name()))
                }
                _ => Ok(found.clone()),
            };
        }
        let number = work.tracker.milestones.iter().map(|m| m.number).max().unwrap_or(0) + 1;
        let new = Milestone { number, title, description: description.unwrap_or_default().into(), ..Milestone::default() };
        let new = Milestone { due, ..new };
        work.tracker.milestones.push(new);
        super::projects::into(&mut work.tracker, number, project.as_deref())?;
        Ok(work.tracker.milestone(number).expect("just added").clone())
    })
}

pub fn edit_milestone(view: &dyn View, context: &Context, number: u64, edit: &MilestoneEdit) -> Result<Decision<Milestone>> {
    decide(view, context, |work| {
        let title = edit.title.as_deref().map(super::people::title).transpose()?;
        if let Some(title) = &title {
            worded(title)?;
        }
        if let Some(title) = &title
            && let Some(other) =
                work.tracker.milestones.iter().find(|m| m.number != number && m.removed.is_none() && m.title.to_lowercase() == title.to_lowercase())
        {
            return refuse(format!("{} has the title {title} already", other.name()));
        }
        let due = edit.due.as_deref().map(super::planning::date).transpose()?;
        if edit.closed == Some(true) || edit.archived == Some(true) {
            let left: Vec<_> = work.open()?.values().filter(|i| i.milestone == Some(number)).map(|i| i.number).collect();
            if !left.is_empty() {
                return refuse(format!("M{number} still has open issues: {}. Finish them or move them with --milestone", work.names(left)));
            }
        }
        if let Some(removal) = &edit.removed {
            detach(work, number, removal)?;
        }
        if edit.archived == Some(false) {
            restore(work, number)?;
        }
        if let Some(next) = edit.before {
            place(work, number, next)?;
        }
        if let Some(project) = &edit.project {
            let key = project.as_deref().map(|name| work.tracker.find_project(name).map(|project| project.key.clone())).transpose()?;
            super::projects::into(&mut work.tracker, number, key.as_deref())?;
        }
        let now = work.context.now;
        let Some(found) = work.tracker.milestones.iter_mut().find(|m| m.number == number) else {
            return refuse(format!("there is no milestone M{number}"));
        };
        if let Some(title) = title {
            found.title = title;
        }
        if let Some(Description { text, read }) = &edit.description {
            if found.description != *read && found.description != *text {
                return super::correct(
                    format!(
                        "the description of {} is not the one you have read. Take this into account and repeat the command:\n{}",
                        found.name(),
                        found.description
                    ),
                    [super::Correction::Milestone(number, found.description.clone())],
                );
            }
            found.description.clone_from(text);
        }
        match edit.closed {
            Some(true) => found.closed = found.closed.or(Some(now)),
            Some(false) if found.removed.is_some() => return refuse(format!("{0} was removed. trk milestone {0} --restore brings it back", found.name())),
            Some(false) => (found.closed, found.archived) = (None, None),
            None => {}
        }
        if edit.archived == Some(true) {
            found.closed = found.closed.or(Some(now));
            found.archived = found.archived.or(Some(now));
        }
        // Closed too, so that also earlier versions of trk add nothing to it.
        if edit.removed.is_some() {
            found.closed = found.closed.or(Some(now));
            found.removed = found.removed.or(Some(now));
        }
        if let Some(due) = due {
            found.due = due;
        }
        Ok(found.clone())
    })
}

fn detach(work: &mut Work, number: u64, removal: &Removal) -> Rule<()> {
    if work.tracker.milestone(number).is_none_or(|m| m.removed.is_some()) {
        return Ok(());
    }
    if !work.view.identities_complete(&work.tracker)? {
        return refuse("cannot check every issue. Run trk doctor before removing a milestone");
    }
    let mut inside = Vec::new();
    let mut open = 0;
    for record in work.view.all_issues()? {
        let issue: Issue = serde_json::from_value(record).map_err(|_| Error::Denied(damaged("an issue")))?;
        // Its worker checks the selection again and again, and would have to stop.
        if matches!(removal, Removal::Clear | Removal::Move(_))
            && let Some(run) = issue.run().filter(|_| issue.is_open())
            && super::LabelScope::of(run)?.milestone() == Some(number)
        {
            return refuse(format!("the run of {} has selected its work by M{number}. Wait until it ends", work.name(issue.number)));
        }
        if issue.milestone == Some(number) {
            open += usize::from(issue.is_open());
            inside.push(issue.number);
        }
    }
    let target = match removal {
        Removal::Keep => return Ok(()),
        Removal::Undecided if inside.is_empty() => return Ok(()),
        Removal::Undecided => {
            let count = if inside.len() == 1 { "1 issue".to_owned() } else { format!("{} issues", inside.len()) };
            return refuse(format!(
                "M{number} has {count}, {open} of them open. Say what becomes of them: --issues keep (they still name it), --issues clear, or another milestone such as --issues M{}",
                if number == 1 { 2 } else { 1 }
            ));
        }
        Removal::Clear => None,
        Removal::Move(target) if *target == number => return refuse(format!("M{number} is the one that is removed. Name another milestone")),
        Removal::Move(target) => match work.tracker.milestone(*target) {
            None => return refuse(format!("there is no milestone M{target}")),
            Some(m) if m.closed.is_some() => return refuse(format!("{0} is closed. Open it again with trk milestone {0} --reopen", m.name())),
            Some(_) => Some(*target),
        },
    };
    let project = work.tracker.milestone(number).and_then(|milestone| milestone.project.clone());
    for issue in inside {
        let issue = work.issue(issue)?;
        issue.milestone = target;
        // Without a milestone it stays in the project by itself.
        issue.project = project.clone().filter(|_| target.is_none());
    }
    Ok(())
}

fn restore(work: &mut Work, number: u64) -> Rule<()> {
    let Some(old) = work.tracker.milestone(number).cloned() else { return refuse(format!("there is no milestone M{number}")) };
    let again = |m: &&Milestone| m.number != number && m.removed.is_none() && m.title.to_lowercase() == old.title.to_lowercase();
    if let Some(other) = work.tracker.milestones.iter().find(again).filter(|_| old.removed.is_some()) {
        return refuse(format!("{} has the title {} now. Change one of them with --title", other.name(), old.title));
    }
    // Its issues would otherwise be missing wherever people look for what is to be done.
    let open = work.open()?.values().any(|i| i.milestone == Some(number));
    if let Some(found) = work.tracker.milestones.iter_mut().find(|m| m.number == number) {
        (found.archived, found.removed) = (None, None);
        if open {
            found.closed = None;
        }
    }
    Ok(())
}

fn place(work: &mut Work, number: u64, next: Option<u64>) -> Rule<()> {
    let milestones = &mut work.tracker.milestones;
    let at = |milestones: &[Milestone], number: u64| milestones.iter().position(|m| m.number == number);
    if next == Some(number) {
        return refuse(format!("M{number} cannot come before itself"));
    }
    let Some(from) = at(milestones, number) else { return refuse(format!("there is no milestone M{number}")) };
    let moved = milestones.remove(from);
    let to = match next {
        None => milestones.len(),
        Some(next) => match at(milestones, next) {
            Some(to) => to,
            None => return refuse(format!("there is no milestone M{next}")),
        },
    };
    milestones.insert(to, moved);
    Ok(())
}

/// Puts an issue into a milestone.
pub(super) fn assign(work: &mut Work, number: u64, wanted: Option<&str>) -> Rule<()> {
    let milestone = match wanted {
        Some(wanted) => Some(milestone_number(&work.tracker, wanted)?),
        None => None,
    };
    let before = work.issue(number)?.clone();
    let known = before.milestone;
    if let Some(closed) = milestone.filter(|m| Some(*m) != known).and_then(|m| work.tracker.milestone(m)).filter(|m| m.closed.is_some()) {
        if closed.removed.is_some() {
            return refuse(format!("{0} was removed. trk milestone {0} --restore brings it back", closed.name()));
        }
        return refuse(format!("{0} is closed. Open it again with trk milestone {0} --reopen", closed.name()));
    }
    // With a milestone the issue follows its project. Without one it stays in the project that it had.
    let project = work.tracker.project_of(&before).map(|project| project.key.clone()).filter(|_| milestone.is_none());
    let issue = work.issue(number)?;
    (issue.milestone, issue.project) = (milestone, project);
    Ok(())
}
