//! `trk status` and `trk impact`, `docs/specs/cli.md`.

use super::{Exit, decisions, issues, reading, session::Session};
use crate::{
    rules::{self, Impact, Tracker},
    tracker::Shown,
};
use clap::Args;
use serde::Serialize;
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    time::Duration,
};

#[derive(Serialize)]
struct StateTotal<'a> {
    key: &'a str,
    name: &'a str,
    count: usize,
}

#[derive(Serialize)]
struct MilestoneTotal<'a> {
    name: String,
    title: &'a str,
    state: &'static str,
    done: usize,
    issues: usize,
}

#[derive(Args)]
pub struct Status {
    /// What needs somebody today, with the reason for each issue, instead of the totals
    #[arg(long)]
    problems: bool,
    /// A claim without news for this long counts as abandoned: 12h, 7d, 4w
    #[arg(long = "for", value_name = "PERIOD", default_value = "7d", requires = "problems")]
    silent: String,
    /// A member, me or none
    #[arg(long, value_name = "NAME", requires = "problems")]
    assignee: Option<String>,
    /// M1, a title or none
    #[arg(long, value_name = "NAME", requires = "problems")]
    milestone: Option<String>,
    /// A project, also through its milestones, or none
    #[arg(long, value_name = "NAME", requires = "problems")]
    project: Option<String>,
    #[command(flatten)]
    labels: issues::Kind,
    /// Print at most this many of each kind
    #[arg(long, default_value_t = 10, requires = "problems")]
    limit: usize,
    /// Ask the server first
    #[arg(long)]
    fresh: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

fn problems(args: &Status) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let scope = args.labels.scope()?;
    let since = s.since(&args.silent)?;
    let mut out = refresh(&mut s, args.fresh, args.json)?;
    let assignee = args.assignee.clone().map(|name| issues::member(&s, name));
    let (tracker, found) = s.snapshot(|tracker| {
        let proposed = decisions::proposed(&s, &tracker)?;
        let labels = scope.resolve(&tracker)?;
        let milestone = args.milestone.as_ref().map(|name| issues::milestone_filter(&tracker, name)).transpose()?;
        let project = args.project.as_ref().map(|name| issues::project_filter(&tracker, name)).transpose()?;
        if let Some(Some(name)) = &assignee {
            rules::find("member", name, tracker.members.iter())?;
        }
        let lower = |name: Option<&String>| name.map(|n| n.to_lowercase());
        let found = rules::problems(&s.copy, &s.context, since, &issues::planning::today(&s, &tracker)?, &proposed, |issue| {
            labels.matches(issue)
                && milestone.is_none_or(|m| issue.milestone == m)
                && project.as_ref().is_none_or(|key| tracker.project_of(issue).map(|project| &project.key) == key.as_ref())
                && assignee.as_ref().is_none_or(|name| lower(name.as_ref()) == lower(issue.assignee.as_ref()))
        })?;
        Ok((tracker, found))
    })?;
    if args.json {
        return Ok(json!(found).to_string());
    }
    let _ = writeln!(out, "{} {} of {} open issues need something", tracker.key, found.issues, found.looked_at);
    for (kind, title) in rules::PROBLEMS {
        let these: Vec<_> = found.findings.iter().filter(|f| f.kind == kind).collect();
        if these.is_empty() {
            continue;
        }
        let rest = if these.len() > args.limit { format!(" ({} shown, all: --limit {})", args.limit, these.len()) } else { String::new() };
        let _ = writeln!(out, "{title}: {}{rest}", these.len());
        for f in these.iter().take(args.limit) {
            let time = f.seconds.map(|s| format!(" {}", super::stats::duration(s))).unwrap_or_default();
            let detail = if f.detail.is_empty() { String::new() } else { format!(", {}", f.detail) };
            let _ = writeln!(out, "  {}{time}{detail}  {}", f.name, f.title);
        }
    }
    for (what, counts) in [("milestones", &found.milestones), ("labels", &found.labels)] {
        if counts.keys().any(|name| name != "none") {
            let _ = writeln!(out, "{what}: {}", counts.iter().map(|(name, n)| format!("{name} {n}")).collect::<Vec<_>>().join(", "));
        }
    }
    for (person, states) in &found.people {
        let _ = writeln!(out, "{person}: {}", states.iter().map(|(state, n)| format!("{state} {n}")).collect::<Vec<_>>().join(", "));
    }
    Ok(out)
}

/// One line that leads to the list, or nothing (WT-03).
pub(super) fn for_a_person(totals: &rules::Totals) -> String {
    let of = |n: usize, one: &str, many: &str| (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }));
    let parts: Vec<_> = [
        of(totals.stopped, "stopped", "stopped"),
        of(totals.questions, "question", "questions"),
        of(totals.reviews, "review", "reviews"),
        of(totals.documents, "document", "documents"),
        of(totals.answers, "answer to confirm", "answers to confirm"),
        of(totals.milestones, "milestone to close", "milestones to close"),
        of(totals.other, "other", "other"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let line = |what: &str| format!("waits for a person: {what} (trk status --problems)\n");
    match totals.all() {
        0 => String::new(),
        all => Some(line(&parts.join(", "))).filter(|line| line.len() <= 100).unwrap_or_else(|| line(&all.to_string())),
    }
}

pub(super) fn to_decide(s: &Session, tracker: &Tracker) -> Result<rules::Totals, Exit> {
    let proposed = decisions::proposed(s, tracker)?;
    let mut totals = rules::Totals::of(&rules::to_decide(&s.copy, &s.context, &proposed, |_| true)?);
    totals.milestones = rules::to_close(&s.copy, tracker, |_| true)?.len();
    Ok(totals)
}

fn refresh(s: &mut Session, fresh: bool, json: bool) -> Result<String, Exit> {
    let age = s.refresh(if fresh { Duration::ZERO } else { issues::READ })?;
    if json {
        issues::current(&age)?;
    }
    Ok(age)
}

pub fn status(args: &Status) -> Result<String, Exit> {
    if args.problems {
        return problems(args);
    }
    if args.labels.scope()?.restricted() {
        return Err(Exit::usage("labels filter --problems"));
    }
    let Status { fresh, json, .. } = *args;
    let mut s = Session::open()?;
    let mut out = refresh(&mut s, fresh, json)?;
    let (tracker, records, availability, totals) = s.snapshot(|tracker| {
        let totals = to_decide(&s, &tracker)?;
        Ok((tracker, s.copy_all()?, rules::availability(&s.copy, &s.context)?, totals))
    })?;
    let member = &s.context.member;
    let total = records.len();
    let rules::Availability { ready, blocked } = availability;
    let waiting = totals.all();
    let mut counts = BTreeMap::new();
    for issue in &records {
        if tracker.state(&issue.state).is_none() {
            return Err(format!("{} has unknown state \"{}\". Check with trk doctor", tracker.name(issue.number), issue.state).into());
        }
        *counts.entry(issue.state.as_str()).or_insert(0) += 1;
    }
    let states: Vec<_> = tracker
        .states
        .iter()
        .map(|state| StateTotal { key: &state.key, name: &state.name, count: counts.get(state.key.as_str()).copied().unwrap_or_default() })
        .collect();
    let milestones: Vec<_> = tracker
        .milestones
        .iter()
        .filter(|m| m.is_listed())
        .map(|m| {
            let (done, issues) = rules::milestone_progress(&tracker, &records, m.number);
            let state = if m.closed.is_some() { "closed" } else { "open" };
            MilestoneTotal { name: m.name(), title: &m.title, state, done, issues }
        })
        .collect();

    if json {
        return Ok(json!({"tracker": tracker.key, "member": member, "total": total, "ready": ready, "blocked": blocked, "waiting": waiting,
            "states": states, "milestones": milestones})
        .to_string());
    }
    let nothing = if waiting == 0 { ", 0 waiting" } else { "" };
    let _ = writeln!(out, "{} ({member}) {total} issues, {ready} ready, {blocked} blocked{nothing}", tracker.key);
    out += &for_a_person(&totals);
    let counts: Vec<_> = states.iter().filter(|s| s.count > 0).map(|s| format!("{} {}", s.name, s.count)).collect();
    if !counts.is_empty() {
        let _ = writeln!(out, "{}", counts.join(", "));
    }
    for m in milestones {
        let _ = writeln!(out, "{} {} {}/{}  {}", m.name, m.state, m.done, m.issues, m.title);
    }
    Ok(out)
}

pub fn impact(id: &str, fresh: bool, json: bool, limit: usize) -> Result<String, Exit> {
    let mut s = Session::open()?;
    let number = s.number(id)?;
    let age = s.refresh_for(&[number], fresh)?;
    if json {
        issues::current(&age)?;
    }
    let (tracker, report) = s.snapshot(|tracker| Ok((tracker, rules::impact(&s.copy, &s.context, number, limit)?)))?;
    let required =
        [report.reason_count, report.blocked_by.len(), report.part_blockers.len(), report.blocks.len(), report.downstream.len(), report.unlocks.len()]
            .into_iter()
            .max()
            .unwrap_or(0);
    let text = if json {
        if required > limit {
            return Err(Exit::usage(format!("the largest impact list has {required} issues. Set --limit {required}")));
        }
        json!(report).to_string()
    } else {
        match reading::Reader::here() {
            Some(reader) => age + &impact_for_a_person(&s, &reader, &tracker, number, &report)?,
            None => impact_text(age, &tracker, &report, limit, required),
        }
    };
    let Some(run) = report.run else { return Ok(text) };
    s.present(&text, vec![(number, Shown { run: Some(run), ..Shown::default() })], None)
}

/// The same as [`impact_text`] with a heading for each part, and with the titles.
fn impact_for_a_person(s: &Session, reader: &reading::Reader, tracker: &Tracker, number: u64, report: &Impact) -> Result<String, Exit> {
    let rows = |numbers: &[u64]| -> Result<Vec<_>, Exit> {
        numbers.iter().map(|n| Ok(s.known(*n)?.map_or_else(|| (tracker.name(*n), String::new()), |issue| reading::row(tracker, &issue)))).collect()
    };
    let indirect: Vec<_> = report.downstream.iter().copied().filter(|n| !report.blocks.contains(n)).collect();
    let mut facts = vec![("Now", report.reason.as_deref().map_or_else(|| "ready to be claimed".into(), super::show::held_since))];
    if report.downstream.is_empty() {
        facts.push(("Afterwards", "nothing waits for it".into()));
    }
    let lists = [
        ("Waits for", rows(&report.blocked_by)?),
        ("Its sub-issues wait for", rows(&report.part_blockers)?),
        ("These wait for it", rows(&report.blocks)?),
        ("These wait for one of those", rows(&indirect)?),
        ("Can start once it is Done", rows(&report.unlocks)?),
    ];
    let title = s.known(number)?.map(|issue| issue.title).unwrap_or_default();
    Ok(reader.plan(&format!("{}  {title}", report.name), &facts, ("", ""), &lists))
}

fn impact_text(mut out: String, tracker: &Tracker, report: &Impact, limit: usize, required: usize) -> String {
    if let Some(reason) = &report.reason {
        let _ = writeln!(out, "{reason}");
    } else {
        let _ = writeln!(out, "{} ready", report.name);
    }
    let direct: BTreeSet<_> = report.blocks.iter().copied().collect();
    let indirect: Vec<_> = report.downstream.iter().copied().filter(|n| !direct.contains(n)).collect();
    if !report.blocked_by.is_empty() && !report.reason_shows_blockers {
        impact_list(&mut out, tracker, "blocked by", &report.blocked_by, limit);
    }
    if !report.part_blockers.is_empty() && (report.reason_shows_blockers || report.part_blockers.len() != report.reason_count) {
        impact_list(&mut out, tracker, "parts blocked by", &report.part_blockers, limit);
    }
    if !report.blocks.is_empty() {
        impact_list(&mut out, tracker, "blocks", &report.blocks, limit);
    }
    let _ = writeln!(out, "{} downstream", report.downstream.len());
    if !indirect.is_empty() {
        impact_list(&mut out, tracker, "indirect", &indirect, limit);
    }
    impact_list(&mut out, tracker, "unlocks", &report.unlocks, limit);
    if [&report.blocked_by, &report.part_blockers, &report.blocks, &indirect, &report.unlocks].into_iter().any(|numbers| numbers.len() > limit) {
        let _ = writeln!(out, "(all: add --limit {required})");
    }
    out
}

fn impact_list(out: &mut String, tracker: &Tracker, label: &str, numbers: &[u64], limit: usize) {
    if numbers.is_empty() {
        let _ = writeln!(out, "{label} none");
        return;
    }
    let shown = numbers.len().min(limit);
    out.push_str(label);
    if shown > 0 {
        let names = numbers[..shown].iter().map(|n| tracker.name(*n)).collect::<Vec<_>>().join(", ");
        let _ = write!(out, " {names}");
    }
    if shown < numbers.len() {
        let _ = write!(out, " ({shown} of {})", numbers.len());
    }
    out.push('\n');
}
