//! `trk milestone`, `docs/specs/issues.md#milestones`.

use super::{Exit, markdown, reading, session::Session, show, text};
use crate::{
    rules::{self, Description, Issue, Milestone, MilestoneEdit, Removal, Tracker},
    tracker::Shown,
};
use clap::Args;
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};

#[derive(Args)]
pub struct Milestones {
    /// M1 to show or change one, or the title of a new one. Without it, lists them
    which: Option<String>,
    /// Its new title
    #[arg(long, value_name = "TEXT")]
    title: Option<String>,
    /// Its goal and how it is proven, as Markdown. - reads standard input
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    description: Option<String>,
    /// Read the description from a file
    #[arg(long, value_name = "PATH")]
    description_file: Option<PathBuf>,
    /// Only if none of its issues is open. A person closes it
    #[arg(long, conflicts_with = "reopen")]
    close: bool,
    /// With --close or --archive: what proves that its goal is reached
    #[arg(long, value_name = "TEXT")]
    evidence: Option<String>,
    /// Ask a person to close it, with what proves that its goal is reached. Only if none of its issues is open
    #[arg(long, value_name = "EVIDENCE", conflicts_with_all = ["close", "reopen", "archive", "restore", "remove", "evidence"])]
    propose: Option<String>,
    /// Open a closed one again
    #[arg(long)]
    reopen: bool,
    /// The last day, like 2026-12-31, or none
    #[arg(long, value_name = "DATE")]
    due: Option<String>,
    /// List it right before this one, or last with none
    #[arg(long, value_name = "MILESTONE")]
    before: Option<String>,
    /// The project it belongs to with all its issues, or none
    #[arg(long, value_name = "NAME")]
    project: Option<String>,
    /// Close it and leave it out of lists. Only if none of its issues is open
    #[arg(long, conflicts_with_all = ["reopen", "restore", "remove"])]
    archive: bool,
    /// Bring back an archived or removed one
    #[arg(long, conflicts_with_all = ["close", "remove"])]
    restore: bool,
    /// Take it out for good, with --issues if it has any. Its number is not used again
    #[arg(long, conflicts_with_all = ["close", "reopen"])]
    remove: bool,
    /// With --remove: keep (they still name it), clear, or another milestone that takes them
    #[arg(long, value_name = "WHAT", requires = "remove")]
    issues: Option<String>,
    /// Also closed, archived and removed ones
    #[arg(long)]
    all: bool,
    /// List only those that are open, or only those that are closed
    #[arg(long, value_enum, conflicts_with_all = ["which", "all", "title", "description", "description_file", "close", "reopen", "due", "before", "archive", "restore", "remove"])]
    state: Option<Closure>,
    /// The whole schedule: the open ones in order, with their open issues in the order they are given out
    #[arg(long, conflicts_with_all = ["which", "all", "state", "title", "description", "description_file", "close", "reopen", "due", "before", "archive", "restore", "remove", "markdown", "json"])]
    steps: bool,
    /// For people to read
    #[arg(long, conflicts_with = "json")]
    markdown: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

/// Whether somebody has closed it. Finished issues alone do not close a milestone.
#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum Closure {
    Open,
    Closed,
}

pub fn milestones(args: Milestones) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let description = text(args.description, args.description_file)?;
    let description = description.map(|text| Description { text: text.trim_end().into(), read: String::new() });
    let other = |name: &str| -> Result<u64, Exit> { Ok(rules::milestone_number(&s.tracker()?, name)?) };
    let before = args.before.as_deref().map(|name| if name.eq_ignore_ascii_case("none") { Ok(None) } else { other(name).map(Some) }).transpose()?;
    let removed = match args.issues.as_deref().map(str::to_lowercase).as_deref() {
        _ if !args.remove => None,
        None => Some(Removal::Undecided),
        Some("keep") => Some(Removal::Keep),
        Some("clear") => Some(Removal::Clear),
        Some(name) => Some(Removal::Move(other(name)?)),
    };
    let mut edit = MilestoneEdit {
        title: args.title,
        description,
        closed: if args.close { Some(true) } else { args.reopen.then_some(false) },
        due: args.due,
        before,
        archived: if args.archive { Some(true) } else { args.restore.then_some(false) },
        project: args.project.map(|name| Some(name).filter(|name| !name.eq_ignore_ascii_case("none"))),
        removed,
        propose: args.propose,
        evidence: args.evidence,
    };
    if edit.evidence.is_some() && !(args.close || args.archive) {
        return Err(Exit::usage("--evidence goes with --close or --archive"));
    }
    let changes = edit != MilestoneEdit::default();
    let Some(which) = args.which else {
        if changes {
            return Err(Exit::usage("say which milestone, such as trk milestone M1"));
        }
        let age = s.refresh(Duration::from_secs(30))?;
        let (tracker, issues) = (s.tracker()?, s.copy_all()?);
        let found: Vec<_> =
            tracker.milestones.iter().filter(|m| args.all || m.is_listed() && m.closed.is_some() == (args.state == Some(Closure::Closed))).collect();
        let today = today(&s, &tracker, &found)?;
        if args.steps {
            return Ok(age + &schedule(&s, &tracker, &issues, &found, today.as_deref())?);
        }
        if args.json {
            super::issues::current(&age)?;
            return Ok(Value::Array(found.iter().map(|m| record(&tracker, &issues, m)).collect()).to_string());
        }
        if args.markdown {
            let row = |m: &&Milestone| vec![m.name(), progress(&tracker, &issues, m), m.title.clone()];
            return Ok(age + &markdown::table(&["Milestone", "Done", "Title"], &found.iter().map(row).collect::<Vec<_>>()));
        }
        let out: String = found.iter().map(|m| line(&tracker, &issues, m, today.as_deref())).collect();
        let none = if args.state == Some(Closure::Closed) { "no closed milestones" } else { "no open milestones. Add one with trk milestone \"title\"" };
        return Ok(age + &if out.is_empty() { none.into() } else { out });
    };
    let age = s.refresh(Duration::from_secs(30))?;
    // Whoever names a number means one that exists. Everything else may be the title of a new one.
    let mut found = rules::milestone_number(&s.tracker()?, &which);
    if found.is_err() {
        // It may be younger than the copy.
        s.refresh(Duration::ZERO)?;
        found = rules::milestone_number(&s.tracker()?, &which);
    }
    let known = match found {
        Ok(number) if rules::named(&which).is_some() => Some(number),
        Err(reason) if rules::named(&which).is_some() => return Err(reason.into()),
        _ => None,
    };
    let Some(number) = known else {
        if (MilestoneEdit { description: None, due: None, project: None, ..edit.clone() }) != MilestoneEdit::default() {
            return Err(Exit::usage(
                "a new milestone takes only its title, --description, --due and --project. To change one, name it by its number, such as M1",
            ));
        }
        let new = s.change(
            |copy, context| {
                rules::create_milestone(
                    copy,
                    context,
                    &which,
                    edit.description.as_ref().map(|d| d.text.as_str()),
                    edit.due.as_deref(),
                    edit.project.as_ref().and_then(|name| name.as_deref()),
                )
            },
            |m| format!("{} created", m.name()),
        )?;
        // A title can also resolve to an existing milestone. Its one-line reply never shows a description.
        if let Some(submitted) = edit.description {
            s.has_read(place(new.number), &submitted.text)?;
        }
        let (tracker, issues) = (s.tracker()?, s.copy_all()?);
        return Ok(line(&tracker, &issues, &new, today(&s, &tracker, &[&new])?.as_deref()));
    };
    if changes {
        let words = super::intent::milestone(number, &edit, &s.context.by());
        if let Some(description) = &mut edit.description {
            description.read = s.replacement_base(place(number), || format!("trk milestone {number}"))?;
        }
        let look = format!("milestone M{number}");
        let (changed, attempt) =
            s.once_on(&look, &words, |copy, context| rules::edit_milestone(copy, context, number, &edit), |m| format!("{} changed", m.name()))?;
        let now = s.tracker()?.milestone(number).cloned();
        if let Some(now) = &now
            && edit.description.as_ref().is_some_and(|d| d.text == now.description)
        {
            s.has_read(place(number), &now.description)?;
        }
        let Some(changed) = changed.or(now) else { return Err(format!("there is no milestone M{number}").into()) };
        let (tracker, issues) = (s.tracker()?, s.copy_all()?);
        let next = if edit.propose.is_some() { format!("proposed. A person closes it: trk milestone M{number} --close\n") } else { String::new() };
        return Ok(super::reply(&(line(&tracker, &issues, &changed, today(&s, &tracker, &[&changed])?.as_deref()) + &next), attempt));
    }
    let (tracker, issues) = (s.tracker()?, s.copy_all()?);
    let Some(found) = tracker.milestone(number) else { return Err(format!("there is no milestone M{number}").into()) };
    let today = today(&s, &tracker, &[found])?;
    let mut present = |text: String| {
        let shown = Shown { description: Some(found.description.clone()), ..Shown::default() };
        s.present(&text, vec![(place(number), shown)], None)
    };
    if args.json {
        super::issues::current(&age)?;
        let mut out = record(&tracker, &issues, found);
        let carried = rules::carried(&issues, number);
        if !found.history.is_empty() {
            out["history"] = found.history.iter().map(|event| json!({"at": event.at, "by": event.by, "what": event.field, "text": event.to})).collect();
            out["carried"] = carried.iter().map(|(to, issues)| json!({"to": to.map(|to| format!("M{to}")), "issues": issues})).collect();
        }
        return present(out.to_string());
    }
    let mut open: Vec<Issue> = issues.iter().filter(|i| i.milestone == Some(number) && i.is_open()).cloned().collect();
    let rank = |i: &Issue| tracker.states.iter().position(|t| t.key == i.state);
    open.sort_by_key(|i| (std::cmp::Reverse(rank(i)), i.priority.wrapping_sub(1), i.number));
    if args.markdown {
        return present(age + &markdown::milestone(&tracker, found, &progress(&tracker, &issues, found), &open));
    }
    if let Some(reader) = reading::Reader::here() {
        let mut facts = vec![("Done", progress(&tracker, &issues, found))];
        facts.extend(found.due.as_deref().zip(today.as_deref()).map(|(due, today)| ("Due", reading::due(due, found.closed.is_none(), today))));
        facts.extend(ends(&tracker, &issues, found, |at| at.local()));
        facts.extend(found.project.as_deref().and_then(|key| tracker.project(key)).map(|project| ("Project", project.name.clone())));
        let rows = open.iter().map(|issue| reading::row(&tracker, issue)).collect();
        return present(age + &reader.plan(&format!("{}  {}", found.name(), found.title), &facts, ("Goal", &found.description), &[("Open issues", rows)]));
    }
    let description = if found.description.is_empty() { String::new() } else { format!("{}\n", found.description) };
    let ends: String =
        ends(&tracker, &issues, found, |at| at.to_string()[..10].to_owned()).iter().map(|(what, text)| format!("{} {text}\n", what.to_lowercase())).collect();
    let lines: String = open.iter().map(|i| show::line(&tracker, i) + "\n").collect();
    present(age + &line(&tracker, &issues, found, today.as_deref()) + &description + &ends + &lines)
}

/// What a person has planned on the screen, where the description is bound to the one that was shown.
pub(super) fn planned(number: Option<u64>, edit: &MilestoneEdit) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let Some(number) = number else {
        let (title, text) = (edit.title.as_deref().unwrap_or_default(), edit.description.as_ref().map(|description| description.text.as_str()));
        let new = s.change(
            |copy, context| rules::create_milestone(copy, context, title, text, edit.due.as_deref(), None),
            |milestone| format!("{} created", milestone.name()),
        )?;
        return Ok(format!("{} {} is stored", new.name(), new.title));
    };
    let words = super::intent::milestone(number, edit, &s.context.by());
    let (changed, attempt) = s.once_on(
        &format!("milestone M{number}"),
        &words,
        |copy, context| rules::edit_milestone(copy, context, number, edit),
        |milestone| format!("{} changed", milestone.name()),
    )?;
    attempt.done();
    let name = changed.map_or_else(|| format!("M{number}"), |milestone| format!("{} {}", milestone.name(), milestone.title));
    Ok(match edit {
        MilestoneEdit { archived: Some(true), .. } => format!("{name} is archived. trk milestone M{number} --restore brings it back"),
        MilestoneEdit { closed: Some(true), .. } => format!("{name} is closed"),
        MilestoneEdit { closed: Some(false), .. } => format!("{name} is open again"),
        MilestoneEdit { before: Some(_), .. } => format!("{name} has its new place"),
        _ => format!("{name} is changed"),
    })
}

/// How it came to its end, and what went on elsewhere (MI-13).
fn ends(tracker: &Tracker, issues: &[Issue], milestone: &Milestone, day: impl Fn(rules::Time) -> String) -> Vec<(&'static str, String)> {
    let mut found = Vec::new();
    for event in &milestone.history {
        let what = match event.field.as_str() {
            "proposed" => "Proposed",
            "closed" => "Closed",
            "reopened" => "Reopened",
            "archived" => "Archived",
            "removed" => "Removed",
            "restored" => "Restored",
            _ => continue,
        };
        let words = event.to.as_str().map(|text| format!(": {text}")).unwrap_or_default();
        found.push((what, format!("{} by {}{words}", day(event.at), event.by)));
    }
    // What was planned differently on the way is of no interest before the end.
    if !found.is_empty() {
        let place = |to: Option<u64>| to.map_or_else(|| "no milestone".into(), |to| format!("M{to}"));
        let names = |issues: &[u64]| issues.iter().map(|number| tracker.name(*number)).collect::<Vec<_>>().join(", ");
        let carried: Vec<_> = rules::carried(issues, milestone.number).iter().map(|(to, issues)| format!("{} to {}", names(issues), place(*to))).collect();
        found.extend((!carried.is_empty()).then(|| ("Carried", carried.join("; "))));
    }
    found
}

/// Every milestone with its work, in the order in which it is given out (MI-12).
fn schedule(s: &Session, tracker: &Tracker, issues: &[Issue], found: &[&Milestone], today: Option<&str>) -> Result<String, Exit> {
    let mut open: Vec<Issue> = issues.to_vec();
    let order = super::issues::steps::sorted(s, &mut open)?.1;
    rules::by_turn(tracker, &order, &mut open);
    let mut out = String::new();
    for milestone in found {
        out += &line(tracker, issues, milestone, today);
        let here: Vec<_> = open.iter().filter(|i| i.milestone == Some(milestone.number)).collect();
        for issue in here.iter().take(rules::SCHEDULED) {
            out += &format!("  {}{}\n", show::line(tracker, issue), super::issues::steps::after(s, tracker, &order, issue.number, None)?);
        }
        if here.len() > rules::SCHEDULED {
            out += &format!("  ({} more: trk ls --milestone {} --steps)\n", here.len() - rules::SCHEDULED, milestone.name());
        }
    }
    let loose = open.iter().filter(|i| i.milestone.is_none()).count();
    if loose > 0 {
        out += &format!("{loose} open issue{} without a milestone: trk ls --milestone none\n", if loose == 1 { "" } else { "s" });
    }
    if !tracker.planning.in_order && found.len() > 1 {
        out += "trk next goes by priority across all of them. A person changes that: trk settings --milestones-in-order true\n";
    }
    Ok(if out.is_empty() { "no open milestones. Add one with trk milestone \"title\"".into() } else { out })
}

/// Where a session's knowledge of a milestone is kept: beside that of the issues, whose numbers never get there.
pub(super) fn place(number: u64) -> u64 {
    rules::HIGHEST - number
}

fn progress(tracker: &Tracker, issues: &[Issue], milestone: &Milestone) -> String {
    let (done, all) = rules::milestone_progress(tracker, issues, milestone.number);
    let state = match milestone {
        Milestone { removed: Some(_), .. } => " removed",
        Milestone { archived: Some(_), .. } => " archived",
        Milestone { closed: Some(_), .. } => " closed",
        _ => "",
    };
    format!("{done}/{all}{state}")
}

/// Asked only if a date is shown, because it can take a process.
fn today(s: &Session, tracker: &Tracker, shown: &[&Milestone]) -> Result<Option<String>, Exit> {
    shown.iter().any(|m| m.due.is_some()).then(|| super::issues::planning::today(s, tracker)).transpose()
}

fn line(tracker: &Tracker, issues: &[Issue], milestone: &Milestone, today: Option<&str>) -> String {
    let due = milestone.due.as_deref().zip(today).map(|(due, today)| format!(" ({})", rules::distance(due, milestone.closed.is_none(), today)));
    let project = milestone.project.as_deref().and_then(|key| tracker.project(key)).map(|project| format!(" · {}", project.name));
    format!("{} {}  {}{}{}\n", milestone.name(), progress(tracker, issues, milestone), milestone.title, due.unwrap_or_default(), project.unwrap_or_default())
}

fn record(tracker: &Tracker, issues: &[Issue], milestone: &Milestone) -> Value {
    let (done, all) = rules::milestone_progress(tracker, issues, milestone.number);
    let mut out = json!({
        "name": milestone.name(), "title": milestone.title, "description": milestone.description, "closed": milestone.closed, "done": done, "issues": all,
    });
    let project = milestone.project.as_deref().and_then(|key| tracker.project(key)).map(|project| &project.name);
    // Only if it is so, because every reader of a list pays for it.
    for (name, value) in
        [("due", json!(milestone.due)), ("project", json!(project)), ("archived", json!(milestone.archived)), ("removed", json!(milestone.removed))]
    {
        if !value.is_null() {
            out[name] = value;
        }
    }
    out
}
