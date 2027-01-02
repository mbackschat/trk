//! Taking back one's own last change, `docs/specs/issues.md#taking-a-change-back`.
use super::{Context, Decision, Event, Issue, Item, Rule, Time, View, decide, records::state, refuse, work::Work};
use crate::storage::{Error, Result};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

/// In the event of an undo: which change it takes back.
pub(super) const UNDOES: &str = "undoes";
const UNDOES_AGAIN: &str = "undoes_again";
/// Times are whole seconds. This counts the changes of an issue that came later in the same one.
const AGAIN: &str = "again";

/// Tells the changes of one issue apart.
pub type Moment = (Time, u64);

fn moment(event: &Event) -> Moment {
    (event.at, event.other.get(AGAIN).and_then(Value::as_u64).unwrap_or(0))
}

fn undone(event: &Event) -> Option<Moment> {
    let at = event.other.get(UNDOES)?.as_str()?.parse().ok()?;
    Some((at, event.other.get(UNDOES_AGAIN).and_then(Value::as_u64).unwrap_or(0)))
}

/// What the events of a change made now say about when it was, and about the change it takes back.
pub(super) fn marks(history: &[Event], now: Time, undoes: Option<&Moment>) -> Vec<(String, Value)> {
    let again = history.iter().rfind(|e| e.at == now).map(|e| moment(e).1 + 1);
    let count = |name: &str, n: u64| (n > 0).then(|| (name.to_owned(), n.into()));
    let back = undoes.into_iter().flat_map(move |(at, again)| [Some((UNDOES.to_owned(), serde_json::json!(at))), count(UNDOES_AGAIN, *again)]);
    back.flatten().chain(count(AGAIN, again.unwrap_or(0))).collect()
}

/// What was taken back, as the time of the change and its fields.
pub struct Undone {
    pub issue: Issue,
    pub change: Moment,
    pub fields: Vec<String>,
}

/// All of the issues or none. Whatever others have added since stays. Somebody who was asked about certain changes means `only` those, one for each issue.
pub fn undo(view: &dyn View, context: &Context, numbers: &[u64], held: &[String], only: &[Moment]) -> Result<Decision<Vec<Undone>>> {
    decide(view, context, |work| {
        let mut found = Vec::new();
        for (place, number) in numbers.iter().enumerate() {
            let last = one(work, *number, held)?;
            if only.get(place).is_some_and(|only| *only != last.1) {
                return refuse(format!("you have changed {} again since: {}. Nothing was taken back", work.name(*number), last.2.join(", ")));
            }
            found.push(last);
        }
        for number in numbers {
            work.check(*number)?;
        }
        found.into_iter().map(|(number, change, fields)| Ok(Undone { issue: work.issue(number)?.clone(), change, fields })).collect()
    })
}

fn one(work: &mut Work, number: u64, held: &[String]) -> Rule<(u64, Moment, Vec<String>)> {
    let (name, by) = (work.name(number), work.context.by());
    let history = work.issue(number)?.history.clone();
    let undone: Vec<_> = history.iter().filter_map(undone).collect();
    // A reaction is taken back with --unreact and stands in nobody's way here.
    let own = |e: &&Event| e.by == by && e.field != "reaction" && !e.other.contains_key(UNDOES) && !undone.contains(&moment(e));
    let Some(last) = history.iter().rfind(own).filter(|e| !["created", super::FILED].contains(&e.field.as_str())) else {
        return refuse(format!("{name} has no change of {by} that could be taken back"));
    };
    let (at, change) = (last.at, moment(last));
    elsewhere(work, number, &by, at)?;
    // Two sessions of one member are the same author, but not the same run.
    let moves = ["state", "duplicate_of", "assignee", "criteria", "confirmed"];
    if history.iter().any(|e| moment(e) == change && own(&e) && moves.contains(&e.field.as_str())) {
        super::people::not_held_by_another(work, number, held)?;
    }
    // One that has been taken back itself has left the value as it was.
    let stands = |e: &Event| !e.other.contains_key(UNDOES) && !undone.contains(&moment(e));
    let mut fields = Vec::new();
    let named = work.issue(number)?.named.clone();
    for (place, event) in history.iter().enumerate().filter(|(_, e)| moment(e) == change && own(e)) {
        let later = history[place + 1..].iter().find(|e| e.field == event.field && moment(e) != change && stands(e));
        take_back(work, number, event, later)?;
        fields.push(event.field.clone());
    }
    let now = work.issue(number)?.named.clone();
    for relation in &now {
        if !super::naming::is_used(&work.tracker, relation) || super::naming::has_edge(work, number, relation)? {
            continue;
        }
        let word = |n: &super::Named| work.tracker.relation_word(&n.relation, n.inverse).to_owned();
        let (called, other) = (word(relation), work.name(relation.to));
        if !named.contains(relation) {
            return refuse(format!(
                "{name} and {other} are not connected any more, so {called:?} cannot come back. Set it anew: trk set {name} --relates {called:?}={other}"
            ));
        }
        // Whoever only wants to be rid of their own name must not take away that of somebody else.
        let own = named.difference(&now).find(|n| n.to == relation.to).map(word);
        let how = own.map_or_else(
            || "Remove both with the relation itself if that is meant".into(),
            |own| format!("To take off only yours: trk set {name} --not-relates {own:?}={other}"),
        );
        return refuse(format!("{name} is also connected with {other} as {called:?}, and that would go too. {how}"));
    }
    work.undoes.insert(number, change);
    Ok((number, change, fields))
}

/// A relation is stored with the issue that waits. Without this, the undo would reach for an older change of the named issue.
fn elsewhere(work: &mut Work, number: u64, by: &str, at: Time) -> Rule<()> {
    let concerns = |e: &Event| {
        let holds = |v: &Value| v.as_array().is_some_and(|list| list.iter().any(|n| n.as_u64() == Some(number)));
        // Also of the same second, where nobody can tell which came first.
        e.at >= at && e.by == by && e.field == "blocked_by" && !e.other.contains_key(UNDOES) && holds(&e.from) != holds(&e.to)
    };
    let found = work.open()?.into_iter().find(|(n, i)| {
        let taken_back = |change: Moment| i.history.iter().any(|e| undone(e) == Some(change));
        *n != number && i.history.iter().any(|e| concerns(e) && !taken_back(moment(e)))
    });
    let Some(other) = found.map(|(n, _)| n) else { return Ok(()) };
    refuse(format!("your last change about {} is stored with {1}, which waits for it: trk undo {1}", work.name(number), work.name(other)))
}

fn take_back(work: &mut Work, number: u64, event: &Event, later: Option<&Event>) -> Rule<()> {
    fn value<T: DeserializeOwned>(from: &Value) -> Rule<T> {
        serde_json::from_value(from.clone()).map_err(|_| Error::Denied(super::damaged("the history")).into())
    }
    /// Without what the change has added, and with what it has removed. The rest is not its business.
    fn delta<T: Serialize + DeserializeOwned>(now: &T, event: &Event) -> Rule<T> {
        let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
        let (from, to) = (list(&event.from), list(&event.to));
        let mut now = list(&serde_json::json!(now));
        now.retain(|item| from.contains(item) || !to.contains(item));
        let missing: Vec<_> = from.iter().filter(|item| !to.contains(item) && !now.contains(item)).cloned().collect();
        now.extend(missing);
        value(&now.into())
    }
    let name = work.name(number);
    let sets = ["labels", "blocked_by", "related", "named", "links", "attachments", "criteria"].contains(&event.field.as_str());
    if let Some(later) = later.filter(|_| !sets) {
        return refuse(format!("{} of {name} was changed again by {}. Set what it should be now", event.field, later.by));
    }
    let from = &event.from;
    match event.field.as_str() {
        "state" => {
            if [from, &event.to].iter().any(|v| **v == state::IN_PROGRESS) {
                return refuse(format!("the last change of {name} began or ended a claim. Use trk release {name} or trk next {name}"));
            }
            work.move_to(number, &value::<String>(from)?)?;
        }
        // Follows from the state.
        "duplicate_of" if !from.is_number() => {}
        "duplicate_of" => return refuse(format!("{name} had another original before. Name it: trk set {name} --duplicate-of ID")),
        "title" => work.issue(number)?.title = value(from)?,
        "description" => work.issue(number)?.description = from.as_str().unwrap_or_default().into(),
        "priority" => work.issue(number)?.prioritize(value(from)?),
        "places" => work.issue(number)?.places = value(from)?,
        "confirmed" => work.issue(number)?.confirmed = value(from)?,
        "lead" => work.issue(number)?.lead = value(from)?,
        "estimate" => work.issue(number)?.estimate = value(from)?,
        "due" => work.issue(number)?.due = value(from)?,
        "snoozed" => work.issue(number)?.snoozed = value(from)?,
        "assignee" => work.issue(number)?.assignee = value(from)?,
        "milestone" => {
            let milestone: Option<u64> = value(from)?;
            if milestone.is_some_and(|m| work.tracker.milestone(m).is_none()) {
                return refuse(format!("the earlier milestone of {name} does not exist any more"));
            }
            if let Some(earlier) = milestone {
                super::milestones::takes(&work.tracker, earlier)?;
            }
            work.issue(number)?.milestone = milestone;
        }
        "project" => {
            let project: Option<String> = value(from)?;
            if project.as_ref().is_some_and(|key| work.tracker.project(key).is_none()) {
                return refuse(format!("the earlier project of {name} does not exist any more"));
            }
            work.issue(number)?.project = project;
        }
        "sprint" => {
            let sprint: Option<u64> = value(from)?;
            super::sprints::restore(work, number, sprint, event.at)?;
        }
        "parent" => {
            let parent: Option<u64> = value(from)?;
            if let Some(batch) = work.batch_of(number)?.filter(|batch| parent != Some(*batch)) {
                super::people::not_out_of_held_batch(work, number, batch)?;
            }
            work.issue(number)?.move_under(parent);
        }
        "batch" => {
            let batch: bool = value(from)?;
            if !batch {
                super::people::not_out_of_held_batch(work, number, number)?;
            }
            work.issue(number)?.batch = batch;
        }
        "labels" => {
            let labels: std::collections::BTreeSet<String> = delta(&work.issue(number)?.labels, event)?;
            if let Some(gone) = labels.iter().find(|label| !work.tracker.labels.contains(*label)) {
                return refuse(format!("the earlier label {} of {name} does not exist any more", work.tracker.label_name(gone)));
            }
            work.issue(number)?.labels = labels;
        }
        "links" => {
            let links = delta(&work.issue(number)?.links, event)?;
            work.issue(number)?.links = links;
        }
        "attachments" => {
            let ids = |v: &Value| -> Vec<String> { v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect() };
            let (before, after) = (ids(from), ids(&event.to));
            if let Some(gone) = before.iter().find(|entry| !after.contains(entry)) {
                // Whether its content is still there has to be looked up first.
                let id = gone.split(' ').next().unwrap_or_default();
                return refuse(format!("bring a removed file back with trk files {name} {id} --restore"));
            }
            let now = work.context.now;
            for file in &mut work.issue(number)?.attachments {
                if after.iter().any(|entry| !before.contains(entry) && entry.split(' ').next() == Some(&file.id)) {
                    file.removed.get_or_insert(now);
                }
            }
        }
        "blocked_by" => {
            let blocked_by = delta(&work.issue(number)?.blocked_by, event)?;
            work.issue(number)?.blocked_by = blocked_by;
        }
        "named" => {
            let before = work.issue(number)?.named.clone();
            let after: std::collections::BTreeSet<super::Named> = delta(&before, event)?;
            for name in before.difference(&after) {
                super::naming::remove(work, number, name)?;
            }
            for name in after.difference(&before) {
                super::naming::insert(work, number, name)?;
            }
        }
        "related" => {
            let before = work.issue(number)?.related.clone();
            let after: std::collections::BTreeSet<u64> = delta(&before, event)?;
            for other in before.symmetric_difference(&after) {
                if work.exists(*other)? {
                    let related = &mut work.issue(*other)?.related;
                    if after.contains(other) {
                        related.insert(number)
                    } else {
                        related.remove(&number)
                    };
                }
            }
            work.issue(number)?.related = after;
        }
        "repeat" => {
            let key = event.to.as_str().unwrap_or("it").to_owned();
            return refuse(format!("{name} comes again as {key} since then, and that is stored for all of them. End it: trk repeat {key} --end"));
        }
        "criteria" => points(&name, &mut work.issue(number)?.criteria, &event.to)?,
        field => return refuse(format!("a change of {field} cannot be taken back")),
    }
    Ok(())
}

fn points(name: &str, criteria: &mut Vec<Item>, changed: &Value) -> Rule<()> {
    if changed.is_null() {
        return refuse(format!("the earlier order of the points of {name} is not stored. Set it with --criteria"));
    }
    let list = |kind: &str| -> Vec<Item> { changed.get(kind).and_then(|items| serde_json::from_value(items.clone()).ok()).unwrap_or_default() };
    let added = list("added");
    criteria.retain(|c| !added.iter().any(|a| a.text == c.text));
    for mark in list("marked") {
        // Marked by somebody else meanwhile, or gone: that stays.
        if let Some(point) = criteria.iter_mut().find(|c| c.text == mark.text && c.done == mark.done) {
            point.done = !mark.done;
        }
    }
    for item in list("removed") {
        if !criteria.iter().any(|c| c.text == item.text) {
            criteria.push(item);
        }
    }
    Ok(())
}
