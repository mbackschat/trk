use super::agent::{in_order, obstacle, outside};
use super::{Context, Obstacle, Rule, Stop, View, state, work::Work};
use crate::storage::{Error, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// Run a read or hypothetical transition without ever collecting changes for storage.
pub(super) fn observe<T>(view: &dyn View, context: &Context, rule: impl FnOnce(&mut Work) -> Rule<T>) -> Result<T> {
    Work::new(view, context).and_then(|mut work| rule(&mut work)).map_err(|why| match why {
        Stop::Storage(error) => error,
        Stop::Refused(refusal) => Error::Denied(refusal.reason),
    })
}

#[derive(Default)]
pub struct Availability {
    pub ready: usize,
    pub blocked: usize,
}

/// Count claims for this member, using the same exclusions as a claim.
pub fn availability(view: &dyn View, context: &Context) -> Result<Availability> {
    observe(view, context, |work| {
        let mut totals = Availability::default();
        for number in work.open()?.into_keys().collect::<Vec<_>>() {
            match obstacle(work, number)? {
                None => totals.ready += 1,
                Some(found) if !found.issues().is_empty() => totals.blocked += 1,
                Some(_) => {}
            }
        }
        Ok(totals)
    })
}

#[derive(Serialize)]
pub struct Impact {
    pub name: String,
    pub ready: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip)]
    pub reason_count: usize,
    #[serde(skip)]
    pub reason_shows_blockers: bool,
    #[serde(skip)]
    pub run: Option<String>,
    pub blocked_by: Vec<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub part_blockers: Vec<u64>,
    pub blocks: Vec<u64>,
    pub downstream: Vec<u64>,
    pub unlocks: Vec<u64>,
}

/// Distinguish open dependency paths from claims that closing this issue would actually enable.
pub fn impact(view: &dyn View, context: &Context, number: u64, limit: usize) -> Result<Impact> {
    observe(view, context, |work| {
        let obstacle = obstacle(work, number)?;
        let reason_count = obstacle.as_ref().map_or(0, |found| found.issues().len());
        let reason_shows_blockers = matches!(obstacle, Some(Obstacle::Blocked(_)));
        let reason = obstacle.map(|found| found.text(&work.tracker, number, limit));
        let mut report = Impact {
            name: work.name(number),
            ready: reason.is_none(),
            reason,
            reason_count,
            reason_shows_blockers,
            run: work.issue(number)?.run().map(|r| r.id.clone()),
            blocked_by: Vec::new(),
            part_blockers: Vec::new(),
            blocks: Vec::new(),
            downstream: Vec::new(),
            unlocks: Vec::new(),
        };
        let selected = work.issue(number)?;
        if selected.batch && selected.is_open() {
            let children = work.open_children(number);
            let mut external = BTreeSet::new();
            for child in &children {
                external.extend(outside(work, *child, &children)?);
            }
            report.part_blockers = external.into_iter().collect();
        }
        let open = work.open()?;
        let Some(target) = open.get(&number) else { return Ok(report) };
        report.blocked_by = target.blocked_by.iter().copied().filter(|n| open.contains_key(n)).collect();
        let mut dependents: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for (n, issue) in open {
            for blocker in &issue.blocked_by {
                dependents.entry(*blocker).or_default().push(n);
            }
        }
        report.blocks = dependents.remove(&number).unwrap_or_default();
        let mut seen = BTreeSet::new();
        let mut pending = report.blocks.clone();
        while let Some(n) = pending.pop() {
            if n != number
                && seen.insert(n)
                && let Some(more) = dependents.remove(&n)
            {
                pending.extend(more);
            }
        }
        report.downstream = seen.into_iter().collect();

        // A batch can close reviewed parts, and ordinary parents can become ready without a blocking edge.
        let before: BTreeSet<_> = in_order(work)?.into_iter().collect();
        // Supposed to be done, its questions are answered too. Otherwise the most important case, work that has stopped, had no reply.
        work.issue(number)?.journal = super::Journal::default();
        work.move_to(number, state::DONE)?;
        report.unlocks = in_order(work)?.into_iter().filter(|n| !before.contains(n)).collect();
        Ok(report)
    })
}
