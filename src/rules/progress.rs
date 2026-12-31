//! Exact outcomes for local progress. See NF-03 and NF-04 in docs/specs/storage.md.

use super::{Comment, Context, Decision, Issue, Item, Note, Rule, RunRef, Time, View, Waiting, decide, known_id, refuse, work::Work};
use crate::storage::{Change, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub(crate) const RECEIPTS: &str = "progress_receipts";

/// The claim and the input seen by the author, before the next sender can change either.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub(super) nonce: String,
    key: String,
    origin: String,
    target: String,
    claim: RunRef,
    started: Time,
    by: String,
    plan: Option<Vec<(String, bool)>>,
    next: Option<String>,
}

fn steps(issue: &Issue) -> Vec<(String, bool)> {
    issue.progress.plan.iter().map(|item| (item.text.clone(), item.done)).collect()
}

impl Source {
    pub(super) fn capture(work: &mut Work, run: &RunRef, note: &Note) -> Rule<Self> {
        let key = work.tracker.key.clone();
        let by = work.context.by();
        let origin = work.issue(run.issue)?;
        let started = origin.run().expect("checked by covered").started;
        let origin = origin.id.clone();
        let issue = work.issue(note.issue)?;
        if !known_id(&origin, run.issue) || !known_id(&issue.id, note.issue) {
            return refuse("cannot identify the issue for this note. Check trk doctor");
        }
        Ok(Self {
            nonce: String::new(),
            key,
            by,
            origin,
            target: issue.id.clone(),
            claim: run.clone(),
            started,
            plan: (note.plan.is_some() || !note.tick.is_empty()).then(|| steps(issue)),
            next: note.next.as_ref().map(|_| issue.progress.next.clone()),
        })
    }

    pub(super) fn step(&self, n: usize) -> Option<String> {
        self.plan.as_ref()?.get(n.checked_sub(1)?).map(|(name, _)| name.clone())
    }
}

impl Note {
    /// A later tick refers to the plan this writer saw or supplied, even if delivery skipped it.
    pub(super) fn same_plan(&self, issue: &Issue) -> Option<bool> {
        let current = issue.progress.plan.iter().map(|step| &step.text);
        Some(if let Some(plan) = &self.plan { current.eq(plan) } else { current.eq(self.source.as_ref()?.plan.as_ref()?.iter().map(|(name, _)| name)) })
    }

    /// Add fresh entropy once at enqueue, never when replaying the rule.
    pub(crate) fn identify(&mut self, nonce: String) {
        self.source.as_mut().expect("validated note").nonce = nonce;
    }

    pub(crate) fn owner(&self) -> Option<&RunRef> {
        self.source.as_ref().filter(|s| super::new_id(&s.nonce)).map(|s| &s.claim)
    }
}

impl Waiting {
    pub(crate) fn identity(&self) -> String {
        let payload = serde_json::to_vec(&("progress-v1", self)).expect("serializable note");
        format!("{:x}", Sha256::digest(payload))
    }
}

/// A checkpoint can be recovered after later work changes the ratios.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Outcome {
    pub issue: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<(usize, usize)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub criteria: Option<(usize, usize)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skipped: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fallback: Option<Fallback>,
}

/// The part can leave the batch before the run ends. Only the original cause reproduces the saved comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Fallback {
    Ended,
    Detached,
    Changed,
}

impl Fallback {
    fn text(self, reason: &str, note: &Note) -> String {
        let prefix = match self {
            Self::Ended => "Note that arrived after the run had ended".into(),
            Self::Detached => "Note for a former batch part".into(),
            Self::Changed => format!("Note saved after a change, skipped {reason}"),
        };
        format!("{prefix}: {}", note.in_words())
    }
}

impl Outcome {
    fn matches(&self, source: &Source, note: &Note, comment: Option<&Comment>) -> bool {
        self.issue == note.issue
            && match (self.skipped.as_deref(), self.fallback, comment) {
                (None, None, None) => true,
                (Some(reason), Some(cause), Some(comment)) => {
                    comment.by == source.by && comment.text == cause.text(reason, note) && comment.other.get(Comment::HANDOVER) == Some(&Value::Null)
                }
                _ => false,
            }
    }
}

fn ratio(items: &[Item]) -> (usize, usize) {
    (items.iter().filter(|i| i.done).count(), items.len())
}

impl Comment {
    pub(crate) fn delivery_ids(&self) -> impl Iterator<Item = &str> {
        self.other
            .get(Self::PROGRESS)
            .into_iter()
            .flat_map(|ids| ids.as_array().map_or_else(|| std::slice::from_ref(ids), Vec::as_slice))
            .filter_map(Value::as_str)
    }

    fn add_fallback(issue: &mut Issue, at: Time, by: &str, text: String, id: &str) {
        if let Some(last) = issue.comments.last_mut()
            && last.by == by
            && last.text == text
            && last.other.get(Self::HANDOVER) == Some(&Value::Null)
            && let Some(ids) = last.other.get_mut(Self::PROGRESS)
        {
            match ids {
                Value::String(previous) => {
                    *ids = json!([previous, id]);
                    return;
                }
                Value::Array(previous) if !previous.is_empty() && previous.iter().all(Value::is_string) => {
                    previous.push(json!(id));
                    return;
                }
                _ => {}
            }
        }
        let mut comment = Self { at, by: by.to_owned(), text, other: Default::default() };
        comment.other.insert(Self::HANDOVER.into(), Value::Null);
        comment.other.insert(Self::PROGRESS.into(), json!(id));
        issue.comments.push(comment);
    }
}

fn apply(work: &mut Work, run: &RunRef, note: &Note, source: &Source, active: bool, id: &str) -> Rule<Outcome> {
    let at = work.context.now;
    let covered = active && (note.issue == run.issue || work.batch_of(note.issue)? == Some(run.issue));
    let issue = work.issue(note.issue)?;
    let mut skipped = Vec::new();
    if covered {
        let mut allowed = note.clone();
        if let Some(prior) = &source.plan {
            let changed =
                if note.plan.is_some() { steps(issue) != *prior } else { !issue.progress.plan.iter().map(|i| &i.text).eq(prior.iter().map(|(t, _)| t)) };
            if changed {
                allowed.plan = None;
                allowed.tick.clear();
                skipped.push("plan");
            }
        }
        if source.next.as_ref().is_some_and(|prior| prior != &issue.progress.next && note.next.as_ref() != Some(&issue.progress.next)) {
            allowed.next = None;
            skipped.push("next step");
        }
        if !note.met.is_empty() {
            if super::people::duplicate(issue.criteria.iter().map(|c| c.text.as_str())).is_some() {
                allowed.met.clear();
            } else {
                allowed.met.retain(|text| issue.criteria.iter().any(|c| &c.text == text));
            }
            if allowed.met.len() != note.met.len() {
                skipped.push("marks");
            }
        }
        allowed.apply(issue);
    } else {
        skipped.push("progress");
    }
    let skipped = (!skipped.is_empty()).then(|| skipped.join(", "));
    let fallback = skipped.as_deref().map(|reason| {
        let cause = if !active {
            Fallback::Ended
        } else if !covered {
            Fallback::Detached
        } else {
            Fallback::Changed
        };
        Comment::add_fallback(issue, at, &source.by, cause.text(reason, note), id);
        cause
    });
    Ok(Outcome {
        issue: note.issue,
        fallback,
        skipped,
        plan: (covered && (note.plan.is_some() || !note.tick.is_empty())).then(|| ratio(&issue.progress.plan)),
        criteria: (covered && !note.met.is_empty()).then(|| ratio(&issue.criteria)),
    })
}

fn confirm(work: &mut Work, run: &RunRef, waiting: &Waiting, already_acknowledged: bool) -> Rule<Outcome> {
    let note = &waiting.note;
    let Some(source) = note.source.as_ref() else { return refuse("pending note has no author evidence. Keep this clone and reconcile the original input") };
    let name = work.name(run.issue);
    let id = waiting.identity();
    if source.claim != *run || source.key != work.tracker.key || source.target != work.issue(note.issue)?.id {
        return refuse(format!("cannot verify a pending note on {name}. Keep this clone and check its original tracker"));
    }
    // A restore can separate the parent's receipt from the original part's comment (NF-04).
    let fallback = {
        let mut matches = work.issue(note.issue)?.comments.iter().flat_map(|c| c.delivery_ids().filter(|seen| *seen == id).map(move |_| c));
        let found = matches.next().cloned();
        if matches.next().is_some() {
            return refuse(format!("duplicate progress receipt on {name}. Keep this clone and check trk doctor"));
        }
        found
    };
    let origin = work.issue(run.issue)?;
    let Some(index) = origin.runs.iter().position(|r| r.id == run.id) else { return refuse(format!("{name} knows nothing of this run")) };
    let entry = &origin.runs[index];
    if source.origin != origin.id || entry.started != source.started {
        return refuse(format!("cannot identify the original run on {name}. Keep this clone and check trk doctor"));
    }
    if let Some(receipts) = entry.other.get(RECEIPTS) {
        let Some(receipts) = receipts.as_object() else { return refuse(format!("cannot read progress receipts on {name}. Keep this clone")) };
        if let Some(saved) = receipts.get(&id) {
            return match serde_json::from_value::<Outcome>(saved.clone()) {
                Ok(outcome) if outcome.matches(source, note, fallback.as_ref()) => Ok(outcome),
                _ => refuse(format!("cannot verify progress receipt on {name}. Keep this clone")),
            };
        }
    }
    if fallback.is_some() {
        return refuse(format!("missing progress receipt on {name}. Keep this clone and check trk doctor"));
    }
    if already_acknowledged {
        return refuse(format!("cannot verify a prior checkpoint on {name}. Keep this clone and restore the original delivery evidence"));
    }
    let active = origin.run().is_some_and(|current| current.id == run.id);
    let outcome = apply(work, run, note, source, active, &id)?;
    let receipts = work.issue(run.issue)?.runs[index].other.entry(RECEIPTS).or_insert_with(|| json!({}));
    receipts[id] = json!(outcome);
    Ok(outcome)
}

pub(super) fn unique_run(work: &mut Work, run: &RunRef) -> Rule<()> {
    match super::agent::prior_run(work, &run.id)? {
        Some((number, _)) if number == run.issue => Ok(()),
        _ => refuse(format!("{} knows nothing of this run", work.name(run.issue))),
    }
}

pub(super) fn deliver(work: &mut Work, run: &RunRef, notes: &[Waiting]) -> Rule<()> {
    if !notes.is_empty() {
        unique_run(work, run)?;
    }
    for note in notes {
        confirm(work, run, note, false)?;
    }
    Ok(())
}

/// The issues as they will be when the notes that wait here are delivered, for a person who looks now (UI-05). Nobody knows when a note was
/// taken, so the last sign of life stays the stored one.
pub(crate) fn foreseen(view: &dyn View, context: &Context, groups: &[(RunRef, Vec<Waiting>)]) -> Result<Vec<Change>> {
    let mut changes = match share_all(view, context, groups, &std::collections::BTreeSet::new())? {
        Decision::Change(changes, _) => changes,
        Decision::Nothing(_) => Vec::new(),
        Decision::Refuse(refusal) => return Err(Error::Denied(refusal.to_string())),
    };
    for change in &mut changes {
        if let (Some(record), Some(stored)) = (&mut change.record, view.record(&change.path)?) {
            record["updated"] = stored["updated"].clone();
        }
    }
    Ok(changes)
}

pub(crate) fn share_all(
    view: &dyn View,
    context: &Context,
    groups: &[(RunRef, Vec<Waiting>)],
    acknowledged: &std::collections::BTreeSet<u64>,
) -> Result<Decision<Vec<Outcome>>> {
    decide(view, context, |work| {
        let mut outcomes = Vec::new();
        for (run, notes) in groups {
            unique_run(work, run)?;
            for note in notes {
                outcomes.push(confirm(work, run, note, acknowledged.contains(&note.number))?);
            }
        }
        Ok(outcomes)
    })
}
