//! What commands print. Every line costs its reader tokens, see `docs/specs/cli.md#output`.

use crate::rules::{Actor, Comment, Edge, End, Event, Issue, Item, Link, Said, Time, Tracker, numbered};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;

use crate::rules::PRIORITIES;
pub use crate::rules::priority;
const NOTES: usize = 3;
const COMMENTS: usize = 2;
const REPLIES: usize = 5;
const FILES: usize = 5;

/// Empty for none.
pub fn priority_name(issue: &Issue) -> &'static str {
    PRIORITIES.get(usize::from(issue.priority)).copied().unwrap_or_default()
}

/// One issue in one line: number, state, priority, who has it, title.
pub fn line(tracker: &Tracker, issue: &Issue) -> String {
    let mut parts = vec![tracker.name(issue.number), tracker.state_name(&issue.state).to_owned()];
    parts.extend(Some(priority_name(issue).to_owned()).filter(|p| !p.is_empty()));
    parts.extend(issue.assignee.clone());
    parts.extend(issue.batch.then(|| "batch".to_owned()));
    format!("{}  {}", parts.join(" "), issue.title)
}

/// How much of the growing lists to print.
#[derive(Clone, Copy, Default)]
pub struct Full {
    pub comments: bool,
    pub notes: bool,
    pub history: bool,
}

/// What an issue has to do with others, which `others` finds.
pub fn relations(tracker: &Tracker, issue: &Issue, others: impl Fn(u64) -> Option<Issue>) -> Vec<String> {
    let refer = |n: u64| match others(n) {
        Some(other) => format!("{} {}", tracker.name(n), tracker.state_name(&other.state)),
        None => tracker.name(n),
    };
    let mut facts = Vec::new();
    if let Some(parent) = issue.parent {
        facts.push(format!("part of {}", refer(parent)));
    }
    // A closed one holds nothing up, and "blocked by PAY-1 Done" made an agent wonder whether it may start (2027-01-01).
    let (over, open): (Vec<u64>, Vec<u64>) = issue.blocked_by.iter().copied().partition(|n| others(*n).is_some_and(|other| !other.is_open()));
    for (words, blockers) in [("blocked by", open), ("was blocked by", over)] {
        if !blockers.is_empty() {
            let names = blockers.into_iter().map(|n| refer(n) + &named(tracker, issue, Edge::Waits, n));
            facts.push(format!("{words} {}", names.collect::<Vec<_>>().join(", ")));
        }
    }
    let mut related = std::collections::BTreeMap::<String, Vec<String>>::new();
    for n in &issue.related {
        let words = tracker.edge_words(issue, Edge::Related, *n).join(" and ");
        related.entry(if words.is_empty() { "related to".into() } else { words }).or_default().push(refer(*n));
    }
    facts.extend(related.into_iter().map(|(words, names)| format!("{words} {}", names.join(", "))));
    if let Some(original) = issue.duplicate_of {
        facts.push(format!("duplicate of {}", refer(original)));
    }
    facts
}

/// ` (needs)`, for an edge that already says who waits.
pub fn named(tracker: &Tracker, issue: &Issue, edge: Edge, to: u64) -> String {
    let words = tracker.edge_words(issue, edge, to).join(", ");
    if words.is_empty() { words } else { format!(" ({words})") }
}

/// Everything needed to start or resume. `others` finds issues this one refers to, `incoming` says which refer to it.
pub fn issue(tracker: &Tracker, issue: &Issue, full: Full, seen: Option<usize>, incoming: Vec<String>, others: impl Fn(u64) -> Option<Issue>) -> String {
    let name = tracker.name(issue.number);
    let mut out = line(tracker, issue);
    out.push('\n');
    let mut facts = relations(tracker, issue, others);
    facts.extend(incoming);
    if !issue.labels.is_empty() {
        facts.push(format!("labels {}", tracker.label_names(&issue.labels).into_iter().collect::<Vec<_>>().join(", ")));
    }
    facts.extend(milestone(tracker, issue).map(|m| format!("milestone {m}")));
    facts.extend(project(tracker, issue));
    facts.extend(sprint(tracker, issue).map(|name| format!("sprint {name}")));
    facts.extend(issue.lead.as_ref().map(|lead| format!("lead {lead}")));
    facts.extend(crate::rules::estimated(tracker, issue));
    // Without a clock here: how late it is says trk ls --due.
    facts.extend(issue.due.as_ref().map(|due| format!("due {due}")));
    facts.extend(issue.repeat.as_ref().map(|key| format!("repeat {key}")));
    facts.extend(issue.snoozed.map(|until| format!("put off until {}", moment(until))));
    if !facts.is_empty() {
        let _ = writeln!(out, "{}", facts.join("; "));
    }
    let given = reactions(issue, None);
    if !given.is_empty() {
        let _ = writeln!(out, "reactions {given}");
    }
    out += &super::files::line(issue, &name);
    let (changed, links): (Vec<_>, Vec<_>) = issue.links.iter().partition(|link| link.kind == Link::CHANGED);
    for link in links {
        let _ = writeln!(out, "{} {}", link.kind, link.text());
    }
    if !changed.is_empty() {
        let more = if changed.len() > FILES { format!(" and {} more", changed.len() - FILES) } else { String::new() };
        let _ = writeln!(out, "changed {}{more}", changed.iter().take(FILES).map(|link| link.url.as_str()).collect::<Vec<_>>().join(", "));
    }
    out.push_str(&task_with_answers(issue, &name, seen));
    out.push_str(&super::questions::latest(&name, issue));
    out.push_str(&known(issue, &name, full, seen));
    if full.history {
        let earlier = if issue.versions().is_empty() { String::new() } else { format!(" (earlier descriptions: trk show {name} --versions)") };
        let _ = writeln!(out, "history{earlier}");
        for event in &issue.history {
            let _ = writeln!(out, "- {}", self::event(event, Zone::Reader));
        }
    }
    out
}

/// `M1 Refunds work`
pub fn milestone(tracker: &Tracker, issue: &Issue) -> Option<String> {
    let found = tracker.milestone(issue.milestone?)?;
    Some(format!("{} {}", found.name(), found.title))
}

/// `sprint S4`. By the clock, because an open issue moves on when its sprint ends.
pub fn sprint(tracker: &Tracker, issue: &Issue) -> Option<String> {
    issue.sprint?;
    tracker.sprint_of(issue, crate::rules::Time::now().ok()?).map(crate::rules::Sprint::name)
}

/// `project Checkout`
pub fn project(tracker: &Tracker, issue: &Issue) -> Option<String> {
    tracker.project_of(issue).map(|project| format!("project {}", project.name))
}

pub fn versions(name: &str, issue: &Issue) -> String {
    let versions = issue.versions();
    if versions.is_empty() {
        return format!("{name} has no earlier descriptions");
    }
    let print = |(i, (event, text)): (usize, &(&Event, &str))| format!("--- {}, replaced {} by {}\n{text}\n", i + 1, moment(event.at), event.by);
    format!("earlier descriptions, brought back with trk edit {name} --restore NUMBER\n") + &versions.iter().enumerate().map(print).collect::<String>()
}

pub fn event(event: &Event, zone: Zone) -> String {
    let what = format!("{} {}: {}", zone.moment(event.at), event.by, event.field);
    // The text itself can be long, and it is there for whoever asks for the versions.
    if event.field == "description" || event.from == Value::Null && event.to == Value::Null {
        what
    } else if let ("criteria", Some(changed)) = (event.field.as_str(), event.to.as_object()) {
        // The texts are in --json history, for whoever has to compare them.
        let count = |kind: &str, done: Option<bool>| {
            changed.get(kind).and_then(Value::as_array).map_or(0, |points| points.iter().filter(|p| done.is_none_or(|d| p["done"] == d)).count())
        };
        let counts = [("removed", None, "removed"), ("added", None, "added"), ("marked", Some(true), "met"), ("marked", Some(false), "no longer met")];
        let counts = counts.map(|(kind, done, word)| (count(kind, done), word)).into_iter().filter(|(n, _)| *n > 0);
        format!("{what} {}", counts.map(|(n, word)| format!("{n} {word}")).collect::<Vec<_>>().join(", "))
    } else if let ("confirmed", Some(from), Some(to)) = (event.field.as_str(), event.from.as_object(), event.to.as_object()) {
        let changed = |a: &Map<String, Value>, b: &Map<String, Value>| a.keys().filter(|name| !b.contains_key(*name)).cloned().collect::<Vec<_>>();
        let words = [(changed(to, from), "met"), (changed(from, to), "no longer met")];
        let words = words.iter().filter(|(names, _)| !names.is_empty()).map(|(names, word)| format!("{} {word}", names.join(", ")));
        format!("{what} {}", words.collect::<Vec<_>>().join(", "))
    } else if event.field == "places" {
        let words = |value: &Value| {
            let all = value.as_object().into_iter().flatten().map(|(order, place)| format!("{order} {}", place.as_str().unwrap_or_default()));
            Some(all.collect::<Vec<_>>().join(", ")).filter(|text| !text.is_empty()).unwrap_or_else(|| "none".into())
        };
        format!("{what} {} → {}", words(&event.from), words(&event.to))
    } else if event.field == "snoozed" {
        // The one field whose values are instants.
        let at = |value: &Value| value.as_str().and_then(|text| zone.for_people(text.parse().ok()?)).unwrap_or_else(|| plain(value));
        format!("{what} {} → {}", at(&event.from), at(&event.to))
    } else {
        format!("{what} {} → {}", plain(&event.from), plain(&event.to))
    }
}

/// A multi-issue review needs one line per issue unless the caller explicitly requests detail.
pub fn selected(tracker: &Tracker, issue: &Issue, full: Full) -> String {
    let mut out = line(tracker, issue) + "\n";
    let name = tracker.name(issue.number);
    if full.notes {
        out += &list("notes", &name, &issue.progress.notes, usize::MAX, |note| format!("- {note}"));
    }
    if full.comments {
        out += &list("comments", &name, &issue.said(), usize::MAX, entry);
    }
    if full.history {
        out += &list("history", &name, &issue.history, usize::MAX, |e| format!("- {}", event(e, Zone::Reader)));
    }
    out
}

/// What every issue has to meet. The wording costs as much each time, so a reader who has it gets only the numbers.
pub fn common(tracker: &Tracker, issue: &Issue, part: bool, known: bool) -> String {
    let mark = |point: &crate::rules::CommonPoint| {
        let name = point.name();
        let state = issue.confirmed.get(&name);
        let sign = if state.is_some() { "[x]" } else { "[ ]" };
        let exempt = if state.is_some_and(|c| c.exempt.is_some()) { " (exempt)" } else { "" };
        if known { format!("{sign}{name}{exempt}") } else { format!("{sign}{name} {}{exempt}", point.text) }
    };
    let points: Vec<_> = tracker.common_for(issue, part).map(mark).collect();
    if points.is_empty() { String::new() } else { format!("also done when: {}\n", points.join("  ")) }
}

/// Description and criteria.
pub fn task(issue: &Issue) -> String {
    let mut out = String::new();
    if !issue.description.is_empty() {
        let _ = writeln!(out, "{}", issue.description.trim_end());
    }
    if !issue.criteria.is_empty() {
        let _ = writeln!(out, "done when: {}", numbered(&issue.criteria));
    }
    out
}

/// What runs and people have left behind, except what was said since the last run.
fn known(issue: &Issue, name: &str, full: Full, seen: Option<usize>) -> String {
    // CL-35. Pending fallback previews can fill the usual two slots before a new comment is seen.
    let past = by_last_run(issue).0;
    let recent = past.len().saturating_sub(COMMENTS);
    let shown = past.iter().enumerate().filter(|(i, c)| full.comments || *i >= recent || c.last > seen.unwrap_or(usize::MAX)).map(|(_, c)| c);
    let (progress, mut out) = (&issue.progress, String::new());
    if !progress.plan.is_empty() {
        let _ = writeln!(out, "plan {}: {}", ratio(&progress.plan), numbered(&progress.plan));
    }
    if !progress.next.is_empty() {
        let _ = writeln!(out, "next: {}", progress.next);
    }
    out + &list("notes", name, &progress.notes, if full.notes { usize::MAX } else { NOTES }, |note| format!("- {note}"))
        + &some("comments", name, past.len(), shown.collect(), entry)
}

fn task_with_answers(issue: &Issue, name: &str, seen: Option<usize>) -> String {
    let mut out = open_discussions(issue, name, seen);
    let (_, answers) = by_last_run(issue);
    if !answers.is_empty() {
        out.push_str("new comments\n");
        answers.iter().for_each(|c| out.push_str(&(entry(c) + "\n")));
    }
    if !out.is_empty() {
        // Without a heading the description would read as part of what was said.
        out.push_str("description\n");
    }
    out.push_str(&task(issue));
    out
}

/// What waits for a reply or a decision, each with its latest replies.
fn open_discussions(issue: &Issue, name: &str, seen: Option<usize>) -> String {
    let mut out = String::new();
    let said = issue.said();
    for thread in issue.open_threads() {
        let all: Vec<_> = said.iter().filter(|c| c.thread == thread).collect();
        let recent = all.len().saturating_sub(REPLIES);
        let shown: Vec<_> = all.iter().enumerate().filter(|(i, c)| *i == 0 || *i >= recent || c.last > seen.unwrap_or(usize::MAX)).map(|(_, c)| c).collect();
        let more = if shown.len() < all.len() { format!(" ({} of {}, all: trk show {name}/C{thread})", shown.len(), all.len()) } else { String::new() };
        // Said once, by the issue that needs it, instead of in a guide that everybody would have to read.
        let how = if out.is_empty() { format!(". Reply or settle it: trk comment {name}/C{thread} \"text\" [--resolve]") } else { String::new() };
        let _ = writeln!(out, "open discussion{more}{how}");
        shown.iter().for_each(|c| out.push_str(&(entry(c) + "\n")));
    }
    out
}

/// The signs with who gave them, empty if there are none.
pub fn reactions(issue: &Issue, comment: Option<usize>) -> String {
    issue.reactions_to(comment).map(|(sign, by)| format!("{sign} {}", by.join(", "))).collect::<Vec<_>>().join("; ")
}

/// One discussion with everything that was ever said in it.
pub fn discussion(tracker: &Tracker, issue: &Issue, id: usize) -> Result<String, String> {
    let name = tracker.name(issue.number);
    let said = issue.said();
    let thread = said.iter().find(|c| c.id == id).map(|c| c.thread).ok_or_else(|| format!("{name} has no comment C{id}. All: trk show {name} --comments"))?;
    let mut out = line(tracker, issue) + "\n";
    for c in said.iter().filter(|c| c.thread == thread) {
        let _ = writeln!(out, "{}", entry(c));
        let texts = issue.texts_of(c.id);
        texts[..texts.len() - 1].iter().for_each(|old| out.push_str(&format!("  before, {}: {}\n", moment(old.at), old.text)));
        let given = reactions(issue, Some(c.id));
        if !given.is_empty() {
            let _ = writeln!(out, "  {given}");
        }
        if let Some(new) = issue.became.get(&format!("C{}", c.id)) {
            let _ = writeln!(out, "  became {}", tracker.name(*new));
        }
    }
    if issue.open_threads().contains(&thread) {
        let _ = writeln!(out, "open. Settle it with trk comment {name}/C{thread} \"how\" --resolve");
    }
    Ok(out)
}

/// A part of a batch, for whoever works through the batch.
pub fn part(tracker: &Tracker, issue: &Issue, seen: Option<usize>, others: impl Fn(u64) -> Option<Issue>) -> String {
    // The batch stands right above. What a part has to wait for decides the order of work.
    let relations = relations(tracker, &Issue { parent: None, ..issue.clone() }, others);
    let relations = if relations.is_empty() { String::new() } else { relations.join("; ") + "\n" };
    let name = tracker.name(issue.number);
    relations + &task_with_answers(issue, &name, seen) + &super::questions::latest(&name, issue) + &known(issue, &name, Full::default(), seen)
}

/// The comments up to the end of the last run and those after it, with the question they answer. The latter are what a new run has to act on.
/// Open discussions are in neither, because they are shown on their own. Of a settled one, a new run needs how it ended.
fn by_last_run(issue: &Issue) -> (Vec<Said<'_>>, Vec<Said<'_>>) {
    let open = issue.open_threads();
    let start = answers_from(issue);
    let settled = issue.settled_threads();
    let over = |c: &Said| settled.get(&c.thread).is_some_and(|end| *end != c.id && c.thread != c.id);
    issue.said().into_iter().filter(|c| !open.contains(&c.thread)).partition(|c| c.last <= start || over(c))
}

fn answers_from(issue: &Issue) -> usize {
    let Some((run, ended)) = issue.runs.iter().rev().find_map(|r| Some((r, r.ended?))) else { return usize::MAX };
    // What the run said last has the same time as its end, and an answer can follow within the same second.
    let own = |c: &Comment| c.at < ended || c.at == ended && crate::rules::is_from(&c.by, &run.member);
    let said = issue.comments.iter().rposition(own).map_or(0, |i| i + 1);
    // An answer is of little use without the question, which is the last thing a stuck run says.
    let asked = usize::from(run.end == Some(End::Stuck) && said > 0 && said < issue.comments.len());
    said - asked
}

pub fn ratio(list: &[Item]) -> String {
    format!("{}/{}", list.iter().filter(|i| i.done).count(), list.len())
}

/// The latest entries of a growing list. Says how many are missing and how to get them.
fn list<T>(what: &str, name: &str, all: &[T], count: usize, print: impl Fn(&T) -> String) -> String {
    some(what, name, all.len(), all[all.len().saturating_sub(count)..].iter().collect(), print)
}

fn some<T>(what: &str, name: &str, all: usize, shown: Vec<&T>, print: impl Fn(&T) -> String) -> String {
    if shown.is_empty() {
        return String::new();
    }
    let mut out = if shown.len() < all { format!("{what} ({} of {all}, all: trk show {name} --{what})\n", shown.len()) } else { format!("{what}\n") };
    for entry in shown {
        let _ = writeln!(out, "{}", print(entry));
    }
    out
}

/// In a list, where its number is the mark of the line.
fn entry(said: &Said) -> String {
    (if is_preview(said) { "- " } else { "" }).to_owned() + &comment(said)
}

fn is_preview(said: &Said) -> bool {
    said.comment.other.contains_key(Comment::PREVIEW)
}

pub fn comment(said: &Said) -> String {
    format!("{}: {}", author(said, Zone::Reader), said.text)
}

/// `C5 re C3 2026-12-30 09:14Z ben on "after 30" (resolved)`
pub fn author(said: &Said, zone: Zone) -> String {
    let mut out = if is_preview(said) { String::new() } else { format!("C{} ", said.id) };
    if said.thread != said.id {
        let _ = write!(out, "re C{} ", said.thread);
    }
    let _ = write!(out, "{} {}", zone.moment(said.comment.at), said.comment.by);
    if let Some(passage) = said.on() {
        let _ = write!(out, " on \"{passage}\"");
    }
    match said.open() {
        Some(false) => out += " (resolved)",
        Some(true) if said.thread != said.id => out += " (open again)",
        _ => {}
    }
    if said.edited.is_some() {
        out += " (corrected)";
    }
    out
}

/// A comment as data, with its latest text.
fn projected(said: &Said, open: &[usize]) -> Value {
    let mut object = Map::new();
    if !is_preview(said) {
        object.insert("id".into(), json!(format!("C{}", said.id)));
    }
    object.extend([("at".into(), json!(said.comment.at)), ("by".into(), json!(said.comment.by)), ("text".into(), json!(said.text))]);
    if said.thread != said.id {
        object.insert("thread".into(), json!(format!("C{}", said.thread)));
    }
    // The first comment has the state of the discussion now, a reply what it did to it.
    let opened = if said.thread == said.id { open.contains(&said.id) } else { said.open() == Some(true) };
    if opened {
        object.insert("open".into(), json!(true));
    }
    object.extend(said.on().map(|passage| ("on".into(), json!(passage))));
    object.extend(said.open().filter(|open| !open).map(|_| ("resolved".into(), json!(true))));
    object.extend(said.edited.map(|last| ("corrected".into(), json!(last.at))));
    Value::Object(object)
}

/// In which zone an instant is written, `docs/specs/cli.md#for-a-person-at-a-terminal`.
#[derive(Clone, Copy)]
pub enum Zone {
    /// Markdown, pages and exports, also when a person at a terminal asks for them.
    Utc,
    /// `trk tui`, which only a person has.
    Local,
    /// A reply: the local time for a person at a terminal, else UTC in the short form with `Z`.
    Reader,
}

impl Zone {
    /// None for an agent or a pipe.
    fn for_people(self, at: Time) -> Option<String> {
        match self {
            Self::Utc => Some(at.utc()),
            Self::Local => Some(at.local()),
            Self::Reader => super::edit::is_person(None).then(|| at.local()),
        }
    }

    pub fn moment(self, at: Time) -> String {
        self.for_people(at).unwrap_or_else(|| at.to_string()[..16].replace('T', " ") + "Z")
    }
}

/// An instant in a reply.
pub fn moment(at: Time) -> String {
    Zone::Reader.moment(at)
}

/// The rules say since when an issue is held and until when it waits, as it is stored, because `--json` has their words too. Here they are written for a reply.
pub fn held_since(words: &str) -> String {
    ["since ", "until "].into_iter().fold(words.to_owned(), |words, before| {
        let mut parts = words.split(before);
        let mut out = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            out += before;
            match part.get(..20).and_then(|at| Zone::Reader.for_people(at.parse().ok()?)) {
                Some(local) => out = out + &local + &part[20..],
                None => out += part,
            }
        }
        out
    })
}

fn plain(value: &Value) -> String {
    value.as_str().map_or_else(|| if value.is_null() { "none".into() } else { value.to_string() }, str::to_owned)
}

fn times_of(tracker: &Tracker, issue: &Issue) -> Value {
    let now = Time::now().unwrap_or(issue.updated);
    let visits = crate::rules::visits(issue);
    json!(
        visits
            .iter()
            .map(|v| json!({"state": tracker.state_name(&v.state), "from": v.from, "until": v.until, "seconds": v.seconds(now), "by": v.by}))
            .collect::<Vec<_>>()
    )
}

/// The sum for each state and the last visits, `docs/specs/issues.md#time-in-each-state`.
pub fn times(tracker: &Tracker, issue: &Issue, now: Time) -> String {
    const LAST: usize = 10;
    let visits = crate::rules::visits(issue);
    let length = |seconds: Option<u64>| seconds.map_or("unknown".into(), super::stats::duration);
    let mut order: Vec<&str> = Vec::new();
    visits.iter().for_each(|v| {
        if !order.contains(&v.state.as_str()) {
            order.push(&v.state)
        }
    });
    let sums: Vec<_> = order
        .into_iter()
        .map(|state| {
            let same: Vec<_> = visits.iter().filter(|v| v.state == state).collect();
            // One unknown part makes the sum unknown.
            let sum = same.iter().map(|v| v.seconds(now)).sum::<Option<u64>>();
            let times = if same.len() > 1 { format!(" in {} visits", same.len()) } else { String::new() };
            format!("{} {}{times}", tracker.state_name(state), length(sum))
        })
        .collect();
    let mut out = format!("{} {}\n", tracker.name(issue.number), sums.join(", "));
    if !issue.runs.is_empty() {
        let worked = issue.runs.iter().map(|r| r.ended.unwrap_or(now).0.saturating_sub(r.started.0)).sum();
        let _ = writeln!(out, "claimed {} in {} runs", super::stats::duration(worked), issue.runs.len());
    }
    let skipped = visits.len().saturating_sub(LAST);
    if skipped > 0 {
        let _ = writeln!(out, "({skipped} earlier visits: --json times)");
    }
    for v in &visits[skipped..] {
        let by = v.by.as_ref().map(|by| format!(" by {by}")).unwrap_or_default();
        let _ = writeln!(out, "{} {} {}{by}", v.from.map_or("unknown".into(), moment), tracker.state_name(&v.state), length(v.seconds(now)));
    }
    out
}

/// The fields `--json` can print.
pub(super) const FIELDS: &[&str] = &[
    "name",
    "id",
    "number",
    "title",
    "description",
    "criteria",
    "common_points",
    "template",
    "repeat",
    "state",
    "actor",
    "priority",
    "estimate",
    "due",
    "snoozed",
    "assignee",
    "lead",
    "contributors",
    "attachments",
    "labels",
    "label_groups",
    "milestone",
    "project",
    "sprint",
    "parent",
    "places",
    "batch",
    "blocked_by",
    "related",
    "duplicate_of",
    "links",
    "progress",
    "comments",
    "discussions",
    "reactions",
    "became",
    "questions",
    "runs",
    "history",
    "created",
    "updated",
    "started",
    "completed",
    "canceled",
    "times",
    "revision",
];

/// Refuses unknown names, also if there is no issue to print.
pub fn check_fields(fields: &str) -> Result<(), String> {
    match fields.split(',').map(str::trim).find(|f| !FIELDS.contains(f)) {
        Some(field) => Err(format!("unknown field \"{field}\". Valid: {}", FIELDS.join(", "))),
        None => Ok(()),
    }
}

pub fn json(tracker: &Tracker, issue: &Issue, fields: &str) -> Value {
    let mut record = json!(issue);
    if let Some(runs) = record.get_mut("runs").and_then(Value::as_array_mut) {
        for run in runs.iter_mut().filter_map(Value::as_object_mut) {
            run.remove(crate::rules::progress::RECEIPTS);
        }
    }
    let mut object = Map::new();
    for field in fields.split(',').map(str::trim) {
        let value = match field {
            "name" => json!(tracker.name(issue.number)),
            "questions" => super::questions::projection(issue),
            "comments" | "discussions" => {
                let open = issue.open_threads();
                issue.said().iter().filter(|c| field == "comments" || open.contains(&c.thread)).map(|c| projected(c, &open)).collect()
            }
            "template" => json!(issue.template),
            "attachments" => json!(issue.files().collect::<Vec<_>>()),
            // Everybody who has worked on it, in the order of their first run.
            "contributors" => {
                let mut names: Vec<String> = Vec::new();
                for run in &issue.runs {
                    let name = run.agent.as_ref().map_or_else(|| run.member.clone(), |agent| format!("{} ({agent})", run.member));
                    if !names.contains(&name) {
                        names.push(name);
                    }
                }
                json!(names)
            }
            "common_points" => tracker
                .common_for(issue, false)
                .map(|point| {
                    let state = issue.confirmed.get(&point.name());
                    let mut row = json!({"id": point.name(), "text": point.text, "done": state.is_some()});
                    if let Some(state) = state {
                        (row["by"], row["at"]) = (json!(state.by), json!(state.at));
                        if let Some(reason) = &state.exempt {
                            row["exempt"] = json!(reason);
                        }
                    }
                    row
                })
                .collect(),
            "label_groups" => json!(tracker.assignments(issue)),
            "labels" => json!(tracker.label_names(&issue.labels)),
            "milestone" => json!(issue.milestone.map(|m| format!("M{m}"))),
            "sprint" => json!(sprint(tracker, issue)),
            "project" => json!(tracker.project_of(issue).map(|project| &project.name)),
            "state" => json!(tracker.state_name(&issue.state)),
            "actor" => json!(tracker.state(&issue.state).map_or(Actor::Nobody, |s| s.actor)),
            // Records leave out what is empty. Whoever asks for a list must not have to know that.
            "progress" => json!({ "plan": issue.progress.plan, "notes": issue.progress.notes, "next": issue.progress.next }),
            "criteria" | "blocked_by" | "related" | "links" | "runs" | "history" => record.get(field).cloned().unwrap_or(json!([])),
            "times" => times_of(tracker, issue),
            "revision" => json!(crate::rules::revision(issue)),
            "description" => json!(issue.description),
            "batch" => json!(issue.batch),
            "became" => json!(issue.became.iter().map(|(id, new)| (id, tracker.name(*new))).collect::<BTreeMap<_, _>>()),
            "reactions" => json!(issue.reactions),
            _ => record.get(field).cloned().unwrap_or(Value::Null),
        };
        object.insert(field.to_owned(), value);
    }
    Value::Object(object)
}
