//! `trk project`, `docs/specs/projects.md`.
use super::{
    Exit,
    issues::{self, current},
    reading,
    session::Session,
    show, text,
};
use crate::{
    rules::{self, Description, Issue, Project, ProjectEdit, Tracker},
    tracker::{AttemptKey, Shown},
};
use clap::Args;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::PathBuf,
    time::Duration,
};

#[derive(Args)]
#[command(after_help = r#"Examples:
  trk project                                            lists them with their progress
  trk project "Checkout" --description "A guest can pay" --lead anna --milestones M3,M4
  trk project Checkout                                   how it stands and what holds it up"#)]
pub struct Projects {
    /// One to show or change, or a new one together with --description. Without it, lists them
    name: Option<String>,
    /// Its goal and how it is proven, as Markdown. - reads standard input
    #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
    description: Option<String>,
    /// Read the description from a file
    #[arg(long, value_name = "PATH")]
    description_file: Option<PathBuf>,
    /// Another name. The earlier one still finds it
    #[arg(long, value_name = "NAME")]
    rename: Option<String>,
    /// The member in charge, me or none
    #[arg(long, value_name = "NAME")]
    lead: Option<String>,
    /// The last day, like 2026-12-31, or none
    #[arg(long, value_name = "DATE")]
    due: Option<String>,
    /// These milestones belong to it from now on, with all their issues
    #[arg(long, value_name = "NAMES", value_delimiter = ',')]
    milestones: Vec<String>,
    /// List it right before this one, or last with none
    #[arg(long, value_name = "PROJECT")]
    before: Option<String>,
    /// Only if none of its issues is open
    #[arg(long, conflicts_with_all = ["reopen", "remove"])]
    close: bool,
    /// Open a closed one again
    #[arg(long, conflicts_with = "remove")]
    reopen: bool,
    /// Take it out for good, with --issues if it has any
    #[arg(long)]
    remove: bool,
    /// With --remove: clear (its milestones and issues stay, in no project), or another project that takes them
    #[arg(long, value_name = "WHAT", requires = "remove")]
    issues: Option<String>,
    /// Also closed ones
    #[arg(long)]
    all: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

pub fn projects(args: Projects) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let description = text(args.description, args.description_file)?;
    let optional = |name: String| Some(name).filter(|name| !name.eq_ignore_ascii_case("none"));
    let mut edit = ProjectEdit {
        rename: args.rename,
        description: description.map(|text| Description { text: text.trim_end().into(), read: String::new() }),
        lead: args.lead.map(|name| issues::member(&s, name)),
        due: args.due,
        closed: if args.close { Some(true) } else { args.reopen.then_some(false) },
        before: args.before.map(optional),
        milestones: args.milestones,
        removed: args.remove.then(|| args.issues.map(|name| Some(name).filter(|name| !name.eq_ignore_ascii_case("clear")))),
    };
    let changes = edit != ProjectEdit::default();
    let Some(name) = args.name else {
        if changes {
            return Err(Exit::usage("say which project, such as trk project \"Checkout\""));
        }
        let age = s.refresh(issues::READ)?;
        let (tracker, all) = (s.tracker()?, s.copy_all()?);
        let found: Vec<_> = tracker.projects().filter(|project| args.all || project.closed.is_none()).collect();
        if args.json {
            current(&age)?;
            return Ok(Value::Array(found.iter().map(|project| record(&tracker, &all, project)).collect()).to_string());
        }
        let today = today(&s, &tracker, &found)?;
        let mut out: String = found.iter().map(|project| line(&tracker, &all, project, today.as_deref())).collect();
        if out.is_empty() {
            out = "no open projects. A goal that needs several milestones: trk project \"name\" --description \"goal\"".into();
        }
        return Ok(age + &out);
    };
    let mut age = s.refresh(if changes { Duration::from_secs(30) } else { issues::READ })?;
    if s.tracker()?.find_project(&name).is_err() {
        // It may be younger than the copy.
        age = s.refresh(Duration::ZERO)?;
    }
    let known = s.tracker()?.find_project(&name).ok().cloned();
    if changes {
        let tracker = s.tracker()?;
        // A later project can have the name of one that was removed, so a removal is about a certain one.
        let removed = edit.removed.as_ref().and(known.as_ref().or_else(|| tracker.removed_project(&name)));
        let words = intent(&name, removed.map(|project| project.key.as_str()), &edit, &s.context.by());
        if let (Some(description), Some(known)) = (&mut edit.description, &known) {
            // Repeating the command that created it changes nothing, so there is nothing to have read.
            description.read = if description.text == known.description {
                known.description.clone()
            } else {
                s.replacement_base(place(&known.key), || format!("trk project \"{}\"", known.name))?
            };
        }
        let look = known.as_ref().map_or("project".into(), |project| format!("project {}", project.key));
        let (changed, attempt) =
            s.once_on(&look, &words, |copy, context| rules::edit_project(copy, context, &name, &edit), |project| format!("project {} changed", project.name))?;
        let changed = match changed {
            Some(changed) => changed,
            // It has arrived before, so there is nothing to look for any more.
            None if edit.removed.is_some() => return Ok(super::reply(&format!("project {name} removed"), attempt)),
            None => s.tracker()?.find_project(edit.rename.as_deref().unwrap_or(&name))?.clone(),
        };
        if edit.description.as_ref().is_some_and(|description| description.text == changed.description) {
            s.has_read(place(&changed.key), &changed.description)?;
        }
        if changed.removed.is_some() {
            return Ok(super::reply(&format!("project {} removed", changed.name), attempt));
        }
        let (tracker, all) = (s.tracker()?, s.copy_all()?);
        let today = today(&s, &tracker, &[&changed])?;
        return Ok(super::reply(&line(&tracker, &all, &changed, today.as_deref()), attempt));
    }
    let (tracker, all) = (s.tracker()?, s.copy_all()?);
    let found = tracker.find_project(&name)?;
    let (waiting, outside) = held_up(&s, &tracker, &all, found)?;
    let today = today(&s, &tracker, &[found])?;
    let mut present = |text: String| {
        let shown = Shown { description: Some(found.description.clone()), ..Shown::default() };
        s.present(&text, vec![(place(&found.key), shown)], None)
    };
    if args.json {
        current(&age)?;
        let mut out = record(&tracker, &all, found);
        out["waits_for_a_person"] = json!(waiting.iter().map(|n| tracker.name(*n)).collect::<Vec<_>>());
        out["waits_for_others"] =
            outside.iter().map(|(issue, by)| (tracker.name(*issue), json!(by.iter().map(|n| tracker.name(*n)).collect::<Vec<_>>()))).collect();
        return present(out.to_string());
    }
    if let Some(reader) = reading::Reader::here() {
        return present(age + &for_a_person(&reader, &tracker, &all, found, &waiting, &outside, today.as_deref()));
    }
    present(age + &whole(&tracker, &all, found, &waiting, &outside, today.as_deref()))
}

/// Where a session's knowledge of a goal is kept: below that of the milestones, far above every issue.
pub(super) fn place(key: &str) -> u64 {
    let word = &crate::tracker::digest(&json!(key))[..8];
    rules::HIGHEST - (1 << 40) - u64::from_str_radix(word, 16).expect("a digest is hexadecimal")
}

fn intent(name: &str, removed_one: Option<&str>, edit: &ProjectEdit, by: &str) -> AttemptKey {
    let ProjectEdit { rename, description, lead, due, closed, before, milestones, removed } = edit;
    AttemptKey::v1(by, json!(["project", name, rename, description, lead, due, closed, before, milestones, removed, removed_one]), None)
}

/// Asked only if a date is shown, because it can take a process.
fn today(s: &Session, tracker: &Tracker, shown: &[&Project]) -> Result<Option<String>, Exit> {
    shown.iter().any(|project| project.due.is_some()).then(|| issues::planning::today(s, tracker)).transpose()
}

/// `Checkout 12/30, anna (in 60 days)`
pub(super) fn line(tracker: &Tracker, all: &[Issue], project: &Project, today: Option<&str>) -> String {
    let (done, count) = rules::project_progress(tracker, all, &project.key);
    let closed = if project.closed.is_some() { " closed" } else { "" };
    let lead = project.lead.as_ref().map(|lead| format!(", {lead}")).unwrap_or_default();
    let due = project.due.as_deref().zip(today).map(|(due, today)| format!(" ({})", rules::distance(due, project.closed.is_none(), today)));
    format!("{} {done}/{count}{closed}{lead}{}\n", project.name, due.unwrap_or_default())
}

fn record(tracker: &Tracker, all: &[Issue], project: &Project) -> Value {
    let (done, count) = rules::project_progress(tracker, all, &project.key);
    let milestones: Vec<_> = inside(tracker, project).map(rules::Milestone::name).collect();
    json!({
        "name": project.name, "description": project.description, "lead": project.lead, "due": project.due, "closed": project.closed,
        "done": done, "issues": count, "milestones": milestones,
    })
}

fn inside<'a>(tracker: &'a Tracker, project: &Project) -> impl Iterator<Item = &'a rules::Milestone> {
    let key = project.key.clone();
    tracker.milestones.iter().filter(move |milestone| milestone.is_listed() && milestone.project.as_deref() == Some(key.as_str()))
}

/// How a goal stands, in one call: its milestones, its issues without one, and what holds it up (PJ-03).
fn whole(tracker: &Tracker, all: &[Issue], project: &Project, waiting: &[u64], outside: &Outside, today: Option<&str>) -> String {
    let mut out = line(tracker, all, project, today);
    let _ = writeln!(out, "{}", project.description);
    let (closed, open): (Vec<_>, Vec<_>) = inside(tracker, project).partition(|milestone| milestone.closed.is_some());
    for milestone in open {
        let (done, count) = rules::milestone_progress(tracker, all, milestone.number);
        let _ = writeln!(out, "{} {done}/{count}  {}", milestone.name(), milestone.title);
    }
    // They grow over the years and hold nothing up.
    if !closed.is_empty() {
        let _ = writeln!(out, "{} closed milestone{}: trk milestone --state closed", closed.len(), if closed.len() == 1 { "" } else { "s" });
    }
    let direct: Vec<_> = all.iter().filter(|issue| issue.is_open() && issue.milestone.is_none() && issue.project.as_ref() == Some(&project.key)).collect();
    out.extend(direct.iter().take(MOST).map(|issue| show::line(tracker, issue) + "\n"));
    if direct.len() > MOST {
        let _ = writeln!(out, "({} more: trk ls --project \"{}\" --milestone none --all)", direct.len() - MOST, project.name);
    }
    if !waiting.is_empty() {
        let _ = writeln!(out, "waits for a person: {}", names(tracker, waiting));
    }
    for (issue, by) in outside.iter().take(MOST) {
        let _ = writeln!(out, "{} waits for {}", tracker.name(*issue), names(tracker, by));
    }
    if outside.len() > MOST {
        let _ = writeln!(out, "{} more wait for issues outside: trk ls --project \"{}\" --steps", outside.len() - MOST, project.name);
    }
    out
}

/// The same as [`whole`] with a heading for each part.
fn for_a_person(
    reader: &reading::Reader,
    tracker: &Tracker,
    all: &[Issue],
    project: &Project,
    waiting: &[u64],
    outside: &Outside,
    today: Option<&str>,
) -> String {
    let (done, count) = rules::project_progress(tracker, all, &project.key);
    let mut facts = vec![("Done", format!("{done}/{count}{}", if project.closed.is_some() { " closed" } else { "" }))];
    facts.extend(project.lead.clone().map(|lead| ("Lead", lead)));
    facts.extend(project.due.as_deref().zip(today).map(|(due, today)| ("Due", reading::due(due, project.closed.is_none(), today))));
    let milestones = inside(tracker, project).map(|milestone| {
        let (done, count) = rules::milestone_progress(tracker, all, milestone.number);
        (milestone.name(), format!("{}  ({done}/{count}{})", milestone.title, if milestone.closed.is_some() { " closed" } else { "" }))
    });
    let direct = all.iter().filter(|issue| issue.is_open() && issue.milestone.is_none() && issue.project.as_ref() == Some(&project.key));
    let known = |number: &u64| all.iter().find(|issue| issue.number == *number).map(|issue| reading::row(tracker, issue));
    let others = outside.iter().map(|(issue, by)| (tracker.name(*issue), format!("waits for {}", names(tracker, by))));
    let lists = [
        ("Milestones", milestones.collect()),
        ("Open issues without a milestone", direct.map(|issue| reading::row(tracker, issue)).collect()),
        ("Waits for a person", waiting.iter().filter_map(known).collect()),
        ("Waits for issues outside", others.collect()),
    ];
    reader.plan(&project.name, &facts, ("Goal", &project.description), &lists)
}

const MOST: usize = 10;

fn names(tracker: &Tracker, numbers: &[u64]) -> String {
    let names: Vec<_> = numbers.iter().take(MOST).map(|n| tracker.name(*n)).collect();
    names.join(", ") + &if numbers.len() > MOST { format!(" and {} more", numbers.len() - MOST) } else { String::new() }
}

type Outside = Vec<(u64, Vec<u64>)>;

/// What a person has to decide in it, and what waits for work that is not part of it. Its own order is no obstacle. The same for whoever asks.
fn held_up(s: &Session, tracker: &Tracker, all: &[Issue], project: &Project) -> Result<(Vec<u64>, Outside), Exit> {
    let own = |issue: &Issue| tracker.project_of(issue).is_some_and(|one| one.key == project.key);
    let waiting: BTreeSet<u64> = rules::to_decide(&s.copy, &s.context, &[], own)?.into_iter().map(|item| item.issue).collect();
    let open: BTreeMap<u64, &Issue> = all.iter().filter(|issue| issue.is_open()).map(|issue| (issue.number, issue)).collect();
    let others = |issue: &&Issue| {
        let by: Vec<u64> = issue.blocked_by.iter().copied().filter(|n| open.get(n).is_some_and(|other| !own(other))).collect();
        Some((issue.number, by)).filter(|(_, by)| !by.is_empty())
    };
    let outside = open.values().filter(|issue| own(issue)).filter_map(others).collect();
    Ok((waiting.into_iter().collect(), outside))
}
