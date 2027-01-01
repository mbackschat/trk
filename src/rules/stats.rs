//! Figures about finished work, `docs/specs/budgets.md#what-is-recorded`. Everything follows from the history of the issues.

use super::{Actor, Category, End, Issue, Time, Tracker, records::state};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A batch is one piece of work for an agent but no issue of its own, so issues are counted without batches. Times are medians in seconds, and
/// `None` if there is nothing to measure.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Stats {
    pub created: usize,
    pub finished: usize,
    pub canceled: usize,
    /// At the end, whatever the period.
    pub open: usize,
    pub handed_over: usize,
    pub stuck: usize,
    pub released: usize,
    pub expired: usize,
    /// How reviews ended.
    pub accepted: usize,
    pub sent_back: usize,
    /// From claim to handover per finished issue. The time of a batch is shared among its finished parts.
    pub agent_time: Option<u64>,
    /// How long finished work waited for a person.
    pub waiting_time: Option<u64>,
    /// From new to done.
    pub total_time: Option<u64>,
    pub runs_without_tokens: usize,
    /// `None` if no run has reported any.
    pub tokens: Option<Tokens>,
}

pub use crate::usage::Tokens;

impl Stats {
    pub fn runs(&self) -> usize {
        self.handed_over + self.stuck + self.released + self.expired
    }
}

/// The figures for what `wanted` accepts, from one instant until just before another.
pub fn stats(tracker: &Tracker, issues: &[Issue], from: Time, to: Time, wanted: impl Fn(&Issue) -> bool) -> Stats {
    let within = |at: Time| from <= at && at < to;
    let done = |issue: &Issue| issue.completed.is_some_and(within);
    let batches: BTreeMap<u64, usize> =
        issues.iter().filter(|i| i.batch).map(|b| (b.number, issues.iter().filter(|i| i.parent == Some(b.number) && done(i)).count())).collect();
    let mut found = Stats::default();
    let (mut agent, mut waiting, mut total) = (Vec::new(), Vec::new(), Vec::new());
    for issue in issues.iter().filter(|i| wanted(i)) {
        if !issue.batch {
            found.created += usize::from(within(issue.created));
            found.finished += usize::from(done(issue));
            found.canceled += usize::from(issue.canceled.is_some_and(within));
            found.open += usize::from(issue.is_open());
        }
        for (place, run) in issue.runs.iter().enumerate().filter(|(_, r)| r.ended.is_some_and(within)) {
            match run.end {
                Some(End::Finished) => found.handed_over += 1,
                Some(End::Stuck) => found.stuck += 1,
                Some(End::Expired) => found.expired += 1,
                // Accepted without a handover before, as `trk set-many` allows. The record says released, because nobody else took part.
                Some(End::Released) | None if accepted(tracker, issue, place) => found.handed_over += 1,
                Some(End::Released) | None => found.released += 1,
            }
            match run.other.get("tokens").and_then(|tokens| Tokens::deserialize(tokens).ok()) {
                Some(new) => {
                    let sum = found.tokens.get_or_insert_default();
                    *sum = *sum + new;
                }
                None => found.runs_without_tokens += 1,
            }
        }
        if issue.parent.is_some_and(|parent| batches.contains_key(&parent)) {
            // Reviewed and worked on as part of its batch, so counting it again would double everything.
            continue;
        }
        for event in issue.history.iter().filter(|e| e.field == "state" && e.from == state::REVIEW && within(e.at)) {
            let to = event.to.as_str().unwrap_or_default();
            match tracker.state(to).map(|s| s.category) {
                Some(Category::Completed) => found.accepted += 1,
                _ if to == state::MERGING => found.accepted += 1,
                Some(Category::Backlog | Category::Unstarted) => found.sent_back += 1,
                _ if to == state::IN_PROGRESS => found.sent_back += 1,
                _ => {}
            }
        }
        let Some(completed) = issue.completed.filter(|at| within(*at)) else { continue };
        let runs: Vec<_> = issue.runs.iter().filter_map(|r| Some(r.ended?.0.saturating_sub(r.started.0))).collect();
        if !runs.is_empty() {
            let parts = batches.get(&issue.number).copied().unwrap_or(1).max(1);
            agent.push(runs.iter().sum::<u64>() / parts as u64);
        }
        waiting.push(waited(tracker, issue, completed));
        total.push(completed.0.saturating_sub(issue.created.0));
    }
    (found.agent_time, found.waiting_time, found.total_time) = (median(agent), median(waiting), median(total));
    found
}

/// Whether a claim ended because its issue went on from In Progress, to a person or as done, whatever has become of it since.
fn accepted(tracker: &Tracker, issue: &Issue, place: usize) -> bool {
    let ended = issue.runs[place].ended;
    // Somebody else took it over, and may have been done within the same second.
    let is_last = issue.runs.get(place + 1).is_none_or(|next| Some(next.started) != ended);
    is_last
        && issue.history.iter().filter(|e| e.field == "state" && Some(e.at) == ended && e.from == state::IN_PROGRESS).any(|e| {
            let to = e.to.as_str().unwrap_or_default();
            [state::REVIEW, state::MERGING].contains(&to) || tracker.state(to).is_some_and(|s| s.category == Category::Completed)
        })
}

/// How long an issue was in states where a person has to act.
fn waited(tracker: &Tracker, issue: &Issue, until: Time) -> u64 {
    let changes: Vec<_> = issue.history.iter().filter(|e| e.field == "state").collect();
    let ends = changes.iter().skip(1).map(|e| e.at).chain([until]);
    let person = |key: &serde_json::Value| tracker.state(key.as_str().unwrap_or_default()).is_some_and(|s| s.actor == Actor::Person);
    changes.iter().zip(ends).filter(|(change, _)| person(&change.to)).map(|(change, end)| end.0.saturating_sub(change.at.0)).sum()
}

fn median(mut values: Vec<u64>) -> Option<u64> {
    values.sort_unstable();
    let middle = values.len() / 2;
    let upper = *values.get(middle)?;
    Some(if values.len().is_multiple_of(2) { u64::midpoint(values[middle - 1], upper) } else { upper })
}
