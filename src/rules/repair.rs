//! Finds and repairs records that somebody has changed without `trk`, `docs/specs/repair.md`.

use super::{
    Category, Context, Decision, End, HIGHEST, Issue, Rule, Run, Time, Tracker, View, decide,
    people::state_key,
    records::state,
    work::{ANOTHER_VERSION, Work, duplicate_definition, of_another_version},
};
use crate::storage::{Change, Result};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const MOST_MISSING: usize = 100_000;

/// Every issue has these, so one without them was not written by `trk`.
const NEEDED: [&str; 5] = ["id", "title", "state", "created", "updated"];

/// What was found, as lines to show. They say what a repair does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub repaired: Vec<String>,
    /// Without a safe repair, because only a person knows what was meant.
    pub left: Vec<String>,
    /// Worth knowing, but nothing anybody could do about.
    pub noticed: Vec<String>,
}

/// What the storage knows beyond the records as they are now.
#[derive(Clone, Debug, Default)]
pub struct Traces {
    /// Older versions of what [`unreadable`] names, the newest first.
    pub earlier: BTreeMap<String, Vec<Value>>,
    /// The last version of records that are not there any more.
    pub removed: BTreeMap<String, Value>,
    /// Records that were changed in a way other clones cannot notice.
    pub unnoticed: BTreeSet<String>,
}

/// For errors of other commands. They stop at such a record instead of guessing.
pub fn damaged(what: &str) -> String {
    format!("{what} cannot be read, so somebody has changed the data without trk. See what a repair would do: trk doctor")
}

struct Records(BTreeMap<String, Value>);

impl Records {
    fn issues(&self, wanted: impl Fn(&Value) -> bool) -> Vec<Value> {
        self.0.iter().filter(|(path, record)| number(path).is_some() && wanted(record)).map(|(_, record)| record.clone()).collect()
    }
}

impl View for Records {
    fn record(&self, path: &str) -> Result<Option<Value>> {
        Ok(self.0.get(path).cloned())
    }

    fn all_issues(&self) -> Result<Vec<Value>> {
        Ok(self.issues(|_| true))
    }

    fn open_issues(&self) -> Result<Vec<Value>> {
        Ok(self.issues(|i| i["completed"].is_null() && i["canceled"].is_null()))
    }

    fn children(&self, parent: u64) -> Result<Vec<Value>> {
        Ok(self.issues(|i| i["parent"] == parent))
    }

    fn with_id(&self, id: &str) -> Result<Vec<Value>> {
        Ok(self.issues(|i| i["id"] == id))
    }
}

fn number(path: &str) -> Option<u64> {
    path.strip_prefix("issues/")?.parse().ok().filter(|n| (1..HIGHEST).contains(n))
}

fn is_settings(record: &Value) -> bool {
    super::settings(record.clone()).is_ok()
}

/// Definite recovery candidates. A legacy counter alone cannot distinguish a deletion from a sparse import.
pub fn missing_issues(records: &BTreeMap<String, Value>) -> Vec<String> {
    let Some(t) = records.get("tracker").and_then(|r| super::settings(r.clone()).ok()) else { return Vec::new() };
    let allocated = t.policy.iter().flat_map(|_| t.issued_numbers());
    let linked = records.iter().filter(|(path, _)| number(path).is_some()).flat_map(|(_, r)| super::allocation::references(r));
    let mut missing = BTreeSet::new();
    for n in linked.chain(allocated) {
        let path = format!("issues/{n}");
        if !records.contains_key(&path) {
            missing.insert(path);
            if missing.len() > MOST_MISSING {
                break;
            }
        }
    }
    missing.into_iter().collect()
}

/// Whether a field has a value that `trk` could have written.
fn fits(name: &str, value: &Value) -> bool {
    if name == "priority" {
        return value.as_u64().is_some_and(|p| p <= 4);
    }
    let empty = value.is_null() || value == "";
    !(empty && NEEDED.contains(&name)) && serde_json::from_value::<Issue>(json!({ name: value })).is_ok()
}

/// The fields of an issue that cannot be used, or `None` if the record has no fields at all.
fn unusable(number: u64, record: &Value) -> Option<Vec<String>> {
    let fields = record.as_object()?;
    let wrong = fields
        .iter()
        .filter(|(name, value)| match name.as_str() {
            "number" => **value != number,
            "id" => !value.as_str().is_some_and(|id| super::known_id(id, number) || id == format!("repaired-{number}")),
            _ => !fits(name, value),
        })
        .map(|(name, _)| name.clone());
    let missing = NEEDED.iter().chain(&["number"]).filter(|name| !fields.contains_key(**name)).map(|name| (*name).to_owned());
    Some(wrong.chain(missing).collect())
}

/// Records for whose repair an earlier version helps.
pub fn unreadable(records: &BTreeMap<String, Value>) -> Vec<String> {
    let settings = records.get("tracker").is_some_and(|r| !is_settings(r)).then(|| "tracker".to_owned());
    let issues = records.iter().filter(|(path, record)| number(path).is_some_and(|n| unusable(n, record).is_none_or(|wrong| !wrong.is_empty())));
    settings.into_iter().chain(issues.map(|(path, _)| path.clone())).collect()
}

/// Issues that an earlier repair had to give a placeholder, because no version with their ID was at hand.
pub fn without_original_id(records: &BTreeMap<String, Value>) -> Vec<String> {
    records.iter().filter(|(path, r)| number(path).is_some_and(|n| r["id"] == format!("repaired-{n}"))).map(|(path, _)| path.clone()).collect()
}

/// A person accepts that nobody can tell any more which request or run created the issue (BC-03).
pub fn accept_lost(view: &dyn View, context: &Context, number: u64, id: &str) -> Result<Decision<()>> {
    decide(view, context, |work| {
        let name = work.name(number);
        let issue = work.issue(number)?;
        if issue.id != format!("repaired-{number}") {
            return super::refuse(format!("{name} has its ID, so there is nothing to accept"));
        }
        issue.id = id.into();
        work.comment(number, "trk doctor: the original ID is lost, and a new one was accepted. A plan that created this issue cannot be repeated")
    })
}

/// Makes an issue readable again. Returns it with what happened to it.
fn readable(number: u64, record: &Value, earlier: &[Value], context: &Context) -> (Value, String) {
    let older = earlier.iter().find(|v| unusable(number, v).is_some_and(|wrong| wrong.is_empty())).and_then(Value::as_object);
    let Some(wrong) = unusable(number, record) else {
        if let Some(older) = older {
            let done = "the content could not be read. The last readable version is back, later changes may be missing";
            return (json!(older), done.into());
        }
        let text = record.as_str().map_or_else(|| record.to_string(), str::to_owned);
        let lost = json!({
            "id": format!("repaired-{number}"), "number": number, "title": "(title lost)", "description": text,
            "state": state::NEEDS_ATTENTION, "created": context.now, "updated": context.now,
        });
        return (lost, "the content could not be read. No earlier version is known, so all of it is in the description now".into());
    };
    let mut fields = record.as_object().cloned().unwrap_or_default();
    let mut done = Vec::new();
    for name in wrong {
        let old = fields.remove(&name);
        if name == "number" {
            fields.insert(name, number.into());
            done.push("the number did not fit the place of the issue".into());
        } else if let Some(value) = older.and_then(|o| o.get(&name)) {
            fields.insert(name.clone(), value.clone());
            done.push(format!("{name} could not be read and is back from an earlier version"));
        } else if let Some(runs) = old.as_ref().filter(|_| name == "runs").and_then(Value::as_array) {
            // They say who works on the issue, so only what is wrong in them goes.
            fields.insert(name, runs.iter().filter_map(|run| readable_run(run, context)).collect());
            done.push(format!("runs could not be read in full, and wrong values in them were removed: {}", json!(runs)));
        } else {
            let replacement = match name.as_str() {
                "id" => Some(json!(format!("repaired-{number}"))),
                "title" => Some(json!("(title lost)")),
                "state" => Some(json!(state::NEEDS_ATTENTION)),
                "created" | "updated" => Some(json!(context.now)),
                _ => None,
            };
            fields.extend(replacement.map(|value| (name.clone(), value)));
            done.push(format!("{name} could not be read and was removed: {}", old.unwrap_or_default()));
        }
    }
    (Value::Object(fields), done.join("; "))
}

fn readable_run(run: &Value, context: &Context) -> Option<Value> {
    let mut fields = run.as_object()?.clone();
    for name in ["agent", "deadline", "ended", "end", "notes_through"] {
        let Some(value) = fields.get(name) else { continue };
        let probe = json!({ "id": "", "member": "", "machine": "", "started": context.now, name: value });
        if serde_json::from_value::<Run>(probe).is_err() {
            fields.remove(name);
            if name == "ended" {
                // It had ended, whenever that was.
                fields.insert(name.into(), json!(context.now));
            }
        }
    }
    let run = Value::Object(fields);
    serde_json::from_value::<Run>(run.clone()).is_ok().then_some(run)
}

/// Makes the settings usable again. Labels and members have no other source, so without an earlier version only the fields with a usual value come
/// back.
fn readable_settings(record: &Value, earlier: &[Value]) -> Option<(Value, String)> {
    // A broken finish state in the last settings can coexist with newer, valid allocation evidence (ST-15).
    let from_history = !record.is_object();
    let record = if from_history { earlier.iter().find(|r| r.is_object())? } else { record };
    if duplicate_definition(record).is_some() {
        return None;
    }
    let older = earlier.iter().find(|v| is_settings(v));
    let usual = json!(Tracker::new(""));
    let mut mended = record.clone();
    let mut done = Vec::new();
    for name in ["states", "finish_state", "next"] {
        let mut probe = usual.clone();
        probe[name] = record[name].clone();
        if !is_settings(&probe) {
            mended[name] = older.unwrap_or(&usual)[name].clone();
            done.push(name);
        }
    }
    if is_settings(&mended) {
        if from_history && done.is_empty() {
            return Some((mended, "settings: could not be read. The last readable version is back, later labels and members may be missing".into()));
        }
        return Some((mended, format!("settings: {} could not be used and got the last known value back", done.join(", "))));
    }
    // Never recover older settings over a known policy. Doing so could make a lost number available.
    let older = older?;
    if record.get("format").is_some_and(|f| f != &older["format"]) || record.get("policy") != older.get("policy") {
        return None;
    }
    Some((older.clone(), "settings: could not be read. The last readable version is back, later labels and members may be missing".into()))
}

/// Decides on the repair of a whole tracker.
pub fn repair(records: &BTreeMap<String, Value>, context: &Context, traces: &Traces) -> Result<Decision<Found>> {
    if records.get("tracker").is_some_and(of_another_version) {
        return Ok(Decision::Refuse(ANOTHER_VERSION.into()));
    }
    if let Some(reason) = records.get("tracker").and_then(duplicate_definition) {
        return Ok(Decision::Refuse(reason.into()));
    }
    let mut view = Records(records.clone());
    let mut found = Found::default();
    let mut comments = Vec::new();
    // The rules see these as they are after the repair, so they would not notice that something has to be stored.
    let mut stored = traces.unnoticed.clone();
    let key = records.get("tracker").and_then(|t| t["key"].as_str()).unwrap_or("issue").to_owned();
    for path in unreadable(records) {
        let Some(earlier) = traces.earlier.get(&path) else {
            return Ok(Decision::Refuse("somebody changed the tracker in the meantime. Run the same command again".into()));
        };
        let record = if let Some(number) = number(&path) {
            let (record, done) = readable(number, &records[&path], earlier, context);
            comments.push((number, done));
            record
        } else if earlier.iter().take_while(|r| !is_settings(r)).any(of_another_version) {
            // RP-07. Skipping incompatible settings could resurrect the old format over a newer tracker.
            return Ok(Decision::Refuse(ANOTHER_VERSION.into()));
        } else if let Some((record, done)) = readable_settings(&records[&path], earlier) {
            found.repaired.push(done);
            record
        } else {
            return Ok(Decision::Refuse("the tracker's settings cannot be read, and no earlier version is known. A person has to bring back a copy".into()));
        };
        stored.insert(path.clone());
        view.0.insert(path, record);
    }
    for path in without_original_id(&view.0) {
        let Some(number) = number(&path) else { continue };
        let versions = traces.earlier.get(&path).into_iter().flatten();
        let used = |id: &str| view.0.values().any(|r| r["id"] == id);
        let Some(id) = versions.filter_map(|v| v["id"].as_str()).find(|id| super::known_id(id, number) && !used(id)) else { continue };
        let id = id.to_owned();
        if let Some(record) = view.0.get_mut(&path) {
            record["id"] = json!(id);
        }
        comments.push((number, "the original ID is back from an earlier version".into()));
        stored.insert(path);
    }
    let mut untraced = Vec::new();
    let mut restored = Vec::new();
    let mut pending: BTreeSet<_> = missing_issues(&view.0).into_iter().collect();
    pending.extend(traces.removed.keys().filter(|path| number(path).is_some() && !view.0.contains_key(*path)).cloned());
    let mut checked = BTreeSet::new();
    while let Some(path) = pending.pop_first() {
        if !checked.insert(path.clone()) {
            continue;
        }
        if checked.len() > MOST_MISSING {
            return Ok(Decision::Refuse("too many missing issues to reconcile. Restore the records from a trusted copy".into()));
        }
        let Some(number) = number(&path) else { continue };
        let deleted = traces.removed.get(&path);
        let id = deleted.and_then(|r| r["id"].as_str());
        let versions = deleted.into_iter().chain(traces.earlier.get(&path).into_iter().flatten());
        match versions.filter(|r| id.is_none_or(|id| r["id"] == id)).find(|r| unusable(number, r).is_some_and(|wrong| wrong.is_empty())) {
            Some(record) => {
                // A recovered issue can reveal a second missing target outside the restored settings.
                for n in super::allocation::references(record) {
                    let target = format!("issues/{n}");
                    if !view.0.contains_key(&target) {
                        pending.insert(target);
                    }
                }
                restored.push(number);
                view.0.insert(path.clone(), record.clone());
                stored.insert(path);
                let recovery = if deleted == Some(record) { "last version is back" } else { "last readable version is back. Newer changes may be missing" };
                found.repaired.push(format!("{key}-{number}: was deleted, and its {recovery}"));
            }
            None => untraced.push(format!("{key}-{number}")),
        }
    }
    if !untraced.is_empty() {
        let more = if untraced.len() > 5 { format!(" and {} more", untraced.len() - 5) } else { String::new() };
        let names = untraced.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        return Ok(Decision::Refuse(format!("missing issue records: {names}{more}. Keep the references and restore the records from a trusted copy").into()));
    }
    for path in traces.unnoticed.iter().filter(|path| !traces.earlier.contains_key(*path)) {
        let name = number(path).map_or("settings".into(), |n| format!("{key}-{n}"));
        found.repaired.push(format!("{name}: was changed without trk, so other clones do not know it yet"));
    }
    let numbers: BTreeSet<_> = view.0.keys().filter_map(|path| number(path)).collect();
    let decision = decide(&view, context, |work| {
        for (number, done) in &comments {
            work.comment(*number, &format!("trk doctor: {done}"))?;
            found.repaired.push(format!("{}: {done}", work.name(*number)));
        }
        for n in restored {
            if !work.tracker.was_issued(n) {
                work.tracker.record_number(n);
            }
        }
        resolve(work, &numbers, &mut found)?;
        Ok(found.clone())
    })?;
    let (mut changes, found) = match decision {
        Decision::Change(changes, found) => (changes, found),
        Decision::Nothing(found) => (Vec::new(), found),
        refused => return Ok(refused),
    };
    for path in stored {
        if let Some(record) = view.0.get(&path).filter(|_| !changes.iter().any(|c| c.path == path)) {
            changes.push(Change::put(path, record.clone()));
        }
    }
    Ok(if changes.is_empty() { Decision::Nothing(found) } else { Decision::Change(changes, found) })
}

/// Removes contradictions between readable records.
fn resolve(work: &mut Work, numbers: &BTreeSet<u64>, found: &mut Found) -> Rule<()> {
    let known = |n: &u64| numbers.contains(n);
    let highest = numbers.last().copied().unwrap_or(0).max(work.tracker.last_issued());
    if work.tracker.policy.is_none() && highest > numbers.len() as u64 {
        // Count ambiguous gaps arithmetically. Never let a display limit displace a real deletion (RP-15).
        let missing = highest - numbers.len() as u64;
        let names = work.names((1..=highest).filter(|n| !numbers.contains(n)).take(5));
        let more = if missing > 5 { format!(" and {} more", missing - 5) } else { String::new() };
        found.noticed.push(format!("numbers without an issue, and without a trace of one: {names}{more}"));
    }
    let mut lost = Vec::new();
    for n in numbers {
        if work.issue(*n)?.id == format!("repaired-{n}") {
            lost.push(*n);
        }
    }
    if !lost.is_empty() {
        let more = if lost.len() > 5 { format!(" and {} more", lost.len() - 5) } else { String::new() };
        let first = work.name(lost[0]);
        let names = work.names(lost.into_iter().take(5));
        found.noticed.push(format!(
            "original ID lost, so trk create-many refuses new work: {names}{more}. Run trk doctor --repair in a clone that has it. If none has, check for issues created twice, then: trk doctor --accept-lost {first}"
        ));
    }
    if work.tracker.policy.is_some() {
        if let Some(n) = numbers.iter().find(|n| !work.tracker.was_issued(**n)) {
            return super::refuse(format!("{} is outside the issued numbers. Check the original settings and restore a trusted copy", work.name(*n)));
        }
        if work.tracker.next > highest + 1 {
            return super::refuse("the next issue number exceeds the recorded allocation. Check the original settings and restore a trusted copy");
        }
    }
    if work.tracker.next <= highest {
        work.tracker.next = highest + 1;
        found.repaired.push(format!("settings: the next number was in use already and is {} now", work.name(highest + 1)));
    }
    let mut identities = BTreeMap::new();
    let mut runs = BTreeMap::new();
    for number in numbers {
        let id = work.issue(*number)?.id.clone();
        if let Some(first) = identities.insert(id, *number) {
            found.left.push(format!("{} and {} have the same ID. Restore the original IDs from a trusted copy", work.name(first), work.name(*number)));
        }
        for run in work.issue(*number)?.runs.iter().map(|r| r.id.clone()).collect::<Vec<_>>() {
            if let Some(first) = runs.insert(run, *number) {
                found.left.push(format!(
                    "{} and {} have the same run ID. Check both histories and restore the original IDs",
                    work.name(first),
                    work.name(*number)
                ));
            }
        }
        for done in contradictions(work, *number, &known)? {
            found.repaired.push(format!("{}: {done}", work.name(*number)));
        }
    }
    // RP-04 and RE-02. Validate the keys resolved from display names, with every original link intact.
    work.check_originals(numbers.iter().copied())?;
    for number in numbers {
        let mut above = vec![*number];
        while let Some(parent) = work.issue(above[above.len() - 1])?.parent {
            if above.contains(&parent) {
                let last = above[above.len() - 1];
                work.issue(last)?.parent = None;
                found.repaired.push(format!("{}: its parents formed a loop, so it has no parent now", work.name(last)));
                break;
            }
            above.push(parent);
        }
    }
    let open: Vec<_> = work.open()?.into_keys().collect();
    for number in &open {
        let issue = work.issue(*number)?.clone();
        let parent = issue.parent.filter(|p| open.contains(p));
        let children = work.children(*number)?;
        let family = issue.blocked_by.iter().copied().find(|b| parent == Some(*b) || open.contains(b) && children.contains(b));
        if let Some(blocker) = family {
            let (name, blocker) = (work.name(*number), work.name(blocker));
            found
                .left
                .push(format!("{name} and {blocker} are parent and sub-issue, so they cannot block each other: trk set {name} --not-blocked-by {blocker}"));
        } else if issue.batch && work.batch_of(*number)?.is_some() {
            let name = work.name(*number);
            found.left.push(format!("{name} is a batch within a batch, which is not possible: trk set {name} --parent none"));
        }
    }
    if found.left.is_empty() {
        let waits = work.waits()?;
        let path = open.iter().find_map(|number| waits.back_to(*number));
        if let Some((path, (issue, blocker))) = path.and_then(|path| Some((waits.cause(&path)?, path))).map(|(cause, path)| (path, cause)) {
            let names: Vec<_> = path.iter().map(|n| work.name(*n)).collect();
            found.left.push(format!(
                "these wait for each other: {}. Remove what is wrong, such as trk set {} --not-blocked-by {}",
                names.join(" → "),
                work.name(issue),
                work.name(blocker)
            ));
        }
    }
    Ok(())
}

fn contradictions(work: &mut Work, number: u64, known: &impl Fn(&u64) -> bool) -> Rule<Vec<String>> {
    let mut done = Vec::new();
    let mut issue = work.issue(number)?.clone();
    if work.tracker.state(&issue.state).is_none() {
        let old = issue.state.clone();
        issue.state = match state_key(&work.tracker, &old) {
            Ok(key) => key,
            Err(_) if issue.completed.is_some() => state::DONE.into(),
            Err(_) if issue.canceled.is_some() => state::CANCELED.into(),
            Err(_) => state::NEEDS_ATTENTION.into(),
        };
        done.push(format!("there is no state \"{old}\", so it is in {} now", work.tracker.state_name(&issue.state)));
    }
    let category = work.tracker.state(&issue.state).map_or(Category::Started, |s| s.category);
    let closed = category.closed();
    if let Some(run) = issue.run().cloned().filter(|_| issue.state != state::IN_PROGRESS) {
        let now = work.tracker.state_name(&issue.state).to_owned();
        if closed {
            if let Some(run) = issue.runs.last_mut() {
                (run.ended, run.end) = (Some(work.context.now), Some(End::Released));
            }
            done.push(format!("it was {now} but still claimed by {}, so the claim has ended", run.member));
        } else {
            issue.state = state::IN_PROGRESS.into();
            done.push(format!("it was in {now} although {} works on it, so it is in {} again", run.member, work.tracker.state_name(state::IN_PROGRESS)));
        }
    }
    let category = work.tracker.state(&issue.state).map_or(Category::Started, |s| s.category);
    let at = |old: Option<Time>, wanted: bool| old.or(Some(issue.updated)).filter(|_| wanted);
    let completed = at(issue.completed, category == Category::Completed);
    let canceled = at(issue.canceled, matches!(category, Category::Canceled | Category::Duplicate));
    let started = if category == Category::Started { at(issue.started, true) } else { issue.started };
    if (completed, canceled, started) != (issue.completed, issue.canceled, issue.started) {
        (issue.completed, issue.canceled, issue.started) = (completed, canceled, started);
        done.push(format!("its dates did not fit the state {}", work.tracker.state_name(&issue.state)));
    }
    if let Some(milestone) = issue.milestone.filter(|m| work.tracker.milestone(*m).is_none()) {
        issue.milestone = None;
        done.push(format!("it no longer belongs to M{milestone}, which does not exist"));
    }
    if let Some(project) = issue.project.take_if(|key| work.tracker.project(key).is_none()) {
        done.push(format!("it no longer belongs to the project {project}, which does not exist"));
    }
    let right = |other: &u64| known(other) && *other != number;
    let mut gone: Vec<u64> =
        issue.blocked_by.iter().chain(&issue.related).chain(&issue.parent).chain(&issue.duplicate_of).copied().filter(|n| !right(n)).collect();
    gone.sort_unstable();
    gone.dedup();
    if let Some(n) = gone.iter().find(|&&n| !known(&n) && (1..HIGHEST - 1).contains(&n)) {
        return super::refuse(format!(
            "{} refers to missing {}. Keep the reference and restore the record from a trusted copy",
            work.name(number),
            work.name(*n)
        ));
    }
    if !gone.is_empty() {
        issue.blocked_by.retain(right);
        issue.related.retain(right);
        issue.parent = issue.parent.filter(right);
        done.push(format!("it no longer refers to {}, which cannot be", work.names(gone)));
    }
    for other in issue.related.clone() {
        if work.issue(other)?.related.insert(number) {
            done.push(format!("{} is related to it as well now", work.name(other)));
        }
    }
    *work.issue(number)? = issue;
    for name in work.issue(number)?.named.clone() {
        let known = work.tracker.relation_names().any(|(key, _)| *key == name.relation);
        if !known || !super::naming::has_edge(work, number, &name)? {
            work.issue(number)?.named.remove(&name);
            done.push(format!(
                "it no longer calls {} {:?}, because they are not connected like that",
                work.name(name.to),
                work.tracker.relation_word(&name.relation, name.inverse)
            ));
            continue;
        }
        let there = work.issue(name.to)?.named.len();
        super::naming::insert(work, number, &name)?;
        if work.issue(name.to)?.named.len() > there {
            done.push(format!("{} knows the name of their relation as well now", work.name(name.to)));
        }
    }
    Ok(done)
}
