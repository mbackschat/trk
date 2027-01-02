//! Claims: which issue comes next, who may take it over, and when a claim ends.
use super::check_deadline;
use crate::{
    rules::{Context, Correction, Decision, End, Issue, LabelScope, Obstacle, Queue, Run, Time, View, correct, decide, records::state, refuse, work::Work},
    storage::Result,
};
use serde_json::Map;

/// Clocks of different machines may differ, so a run gets this much longer than its deadline.
const GRACE_SECONDS: u64 = 600;

#[derive(Clone, Debug, PartialEq)]
pub enum Which {
    Next,
    Number(u64),
    /// Ends the run `from` in the same step, so that nobody else can claim the issue in between. Any other run is respected.
    TakeOver {
        number: u64,
        from: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Claimed {
    pub issue: Issue,
    /// What the agent has to work through, if it is a batch.
    pub children: Vec<Issue>,
}

/// Claims an issue or batch for a new run. `None` means that nothing is ready.
pub fn claim(view: &dyn View, context: &Context, which: Which, run: &str, deadline: Option<Time>) -> Result<Decision<Option<Claimed>>> {
    claim_from_attempt(view, context, which, run, deadline, true)
}

pub fn prior_run(work: &mut Work, id: &str) -> crate::rules::Rule<Option<(u64, bool)>> {
    let matches = work.view.with_run(id)?;
    let Some(record) = matches.first() else { return Ok(None) };
    let number = record["number"].as_u64().ok_or_else(|| crate::rules::damaged("a run"))?;
    let issue = work.issue(number)?;
    if matches.len() != 1 || issue.runs.iter().filter(|r| r.id == id).count() != 1 {
        return refuse("a run appears more than once. Check its issues with trk doctor");
    }
    let active = issue.run().is_some_and(|r| r.id == id);
    if active && !issue.is_open() {
        return refuse("a closed issue still has a claim. Check it with trk doctor");
    }
    Ok(Some((number, active)))
}

/// A refusal alone (including a version mismatch) cannot retire this clone's interrupted attempt.
pub fn ended_claim(view: &dyn View, context: &Context, id: &str) -> Result<Decision<bool>> {
    decide(view, context, |work| {
        let Some((number, active)) = prior_run(work, id)? else { return Ok(false) };
        if !active {
            return Ok(true);
        }
        // CL-03. A refused claim discards its pending changes, including expiry. Store that expiry before retiring the attempt.
        expire_if_due(work, number)
    })
}

/// Only an id generated for this call can skip the historical lookup (CL-03).
pub fn claim_from_attempt(
    view: &dyn View,
    context: &Context,
    which: Which,
    run: &str,
    deadline: Option<Time>,
    known: bool,
) -> Result<Decision<Option<Claimed>>> {
    claim_matching(view, context, &Selecting { which, run, deadline, known, repeated: false, scope: &LabelScope::Unrestricted, queue: None })
}

/// What a claim asks for.
pub struct Selecting<'a> {
    pub which: Which,
    pub run: &'a str,
    pub deadline: Option<Time>,
    /// The ID may have been used before, so all history is searched for it.
    pub known: bool,
    /// The very same request again, whose reply was lost. What it holds is its own, whatever its words mean by now (SC-04).
    pub repeated: bool,
    pub scope: &'a LabelScope,
    pub queue: Option<&'a Queue>,
}

/// Check the requested labels in the same revision as eligibility, including after a competing write.
pub fn claim_matching(view: &dyn View, context: &Context, asked: &Selecting) -> Result<Decision<Option<Claimed>>> {
    let Selecting { ref which, run, deadline, known, repeated, scope, queue } = *asked;
    decide(view, context, |work| {
        expire_all(work)?;
        let mine = if known {
            prior_run(work, run)?
        } else {
            work.open()?.values().find(|i| i.runs.iter().any(|r| r.id == run)).map(|i| (i.number, i.run().is_some_and(|r| r.id == run)))
        };
        let number = match (mine, which) {
            (Some((number, true)), _) => {
                let active = work.issue(number)?.run().expect("active run");
                if !repeated && LabelScope::of(active)? != scope.settled(&work.tracker)? {
                    return refuse(format!("this run already holds {} under a different label selection. Repeat the original claim", work.name(number)));
                }
                number
            }
            (Some((number, false)), _) => return refuse(format!("this run on {} has ended. Start a new one", work.name(number))),
            (None, which) => {
                if known && !view.identities_complete(&work.tracker)? {
                    let (cause, remedy) = crate::rules::uncertain_identity(view, &work.tracker)?;
                    return refuse(format!("{cause} could hold this run. {remedy} before retrying"));
                }
                // The title of a milestone means what it means at this revision, not what this clone knew before (SC-03).
                let scope = &scope.settled(&work.tracker)?;
                let labels = scope.resolve(&work.tracker)?;
                let queued = queue.map(|queue| queue.scope.resolve(&work.tracker)).transpose()?;
                if let Which::Number(n) | Which::TakeOver { number: n, .. } = which
                    && let Some(mismatch) = labels.outside(work, *n)?
                {
                    return refuse(format!(
                        "{} does not match the label selection for {}. Keep the same selection when choosing work",
                        work.name(mismatch),
                        work.name(*n)
                    ));
                }
                let number = match which {
                    // Work that this clone holds already stays with it, also outside its queue.
                    Which::TakeOver { number, from } if work.issue(*number)?.run().is_some_and(|r| r.id == *from) => {
                        work.end_run(*number, End::Released)?;
                        *number
                    }
                    Which::Number(number) | Which::TakeOver { number, .. } => {
                        let number = *number;
                        if let Some(reason) = queue.map(|queue| queue.refusal(work, number)).transpose()?.flatten() {
                            return refuse(reason);
                        }
                        if let Some(reason) = obstacle(work, number)?.map(|found| found.text(&work.tracker, number, usize::MAX)) {
                            if let Some(run) = work.issue(number)?.run() {
                                return correct(reason, [Correction::Claim(number, run.id.clone())]);
                            }
                            return refuse(reason);
                        }
                        number
                    }
                    Which::Next => match in_selection(work, &[Some(&labels), queued.as_ref()])?.first() {
                        Some(number) => *number,
                        None => return Ok(None),
                    },
                };
                take(work, number, run, deadline, scope)?;
                number
            }
        };
        let children = work.unfinished_children(number)?;
        let is_batch = work.issue(number)?.batch;
        let children = children.into_iter().filter(|_| is_batch).map(|n| work.issue(n).cloned()).collect::<crate::rules::Rule<_>>()?;
        Ok(Some(Claimed { issue: work.issue(number)?.clone(), children }))
    })
}

/// Replaces `(issue, from, to)` in one step or not at all (CL-39). A claim with equal runs is only checked. Returns the issues whose
/// run is overdue: they wait for a person, and the others stay as they are.
pub fn take_over(view: &dyn View, context: &Context, claims: &[(u64, String, String)]) -> Result<Decision<Vec<u64>>> {
    decide(view, context, |work| {
        let mut expired = Vec::new();
        for (number, from, _) in claims {
            if work.issue(*number)?.run().is_none_or(|run| run.id != *from) {
                return refuse(format!("{} has another claim or none by now. Nothing was changed", work.name(*number)));
            }
            if expire_if_due(work, *number)? {
                expired.push(*number);
            }
        }
        for (number, _, to) in claims.iter().filter(|(_, from, to)| expired.is_empty() && from != to) {
            work.end_run(*number, End::Released)?;
            take(work, *number, to, None, &LabelScope::default())?;
        }
        Ok(expired)
    })
}

/// Claims several issues that the caller has chosen, or none (CL-49). A run that holds its issue already stays, so the command can be repeated.
pub fn claim_all(view: &dyn View, context: &Context, claims: &[(u64, String)], queue: Option<&Queue>) -> Result<Decision<Vec<Issue>>> {
    decide(view, context, |work| {
        expire_all(work)?;
        let mut reasons = Vec::new();
        // One session does the blocker first, as within a batch.
        let together: Vec<_> = claims.iter().map(|(number, _)| *number).collect();
        for (number, run) in claims {
            if work.issue(*number)?.run().is_none_or(|active| active.id != *run) {
                reasons.extend(queue.map(|queue| queue.refusal(work, *number)).transpose()?.flatten());
                reasons.extend(obstacle_beside(work, *number, &together)?.map(|found| found.text(&work.tracker, *number, usize::MAX)));
            }
        }
        if !reasons.is_empty() {
            return refuse(format!("nothing was claimed. {}", reasons.join(". ")));
        }
        for (number, run) in claims {
            if work.issue(*number)?.run().is_none() {
                take(work, *number, run, None, &LabelScope::default())?;
            }
        }
        claims.iter().map(|(number, _)| work.issue(*number).cloned()).collect()
    })
}

pub fn take(work: &mut Work, number: u64, run: &str, deadline: Option<Time>, scope: &LabelScope) -> crate::rules::Rule<()> {
    check_deadline(deadline)?;
    let context = work.context;
    work.tracker.members.insert(context.member.clone());
    work.move_to(number, state::IN_PROGRESS)?;
    let issue = work.issue(number)?;
    issue.assignee = Some(context.member.clone());
    let mut claim = Run {
        id: run.into(),
        member: context.member.clone(),
        agent: context.agent.clone(),
        machine: context.machine.clone(),
        started: context.now,
        deadline,
        ended: None,
        end: None,
        notes_through: 0,
        other: Map::new(),
    };
    scope.record(&mut claim);
    issue.runs.push(claim);
    Ok(())
}

/// Blockers within a batch can be handled in the same claim. Backlog parts are not planned.
pub fn outside(work: &mut Work, child: u64, siblings: &[u64]) -> crate::rules::Rule<Vec<u64>> {
    let part = work.issue(child)?.clone();
    if work.tracker.is_unplanned(&part.state) {
        return Ok(Vec::new());
    }
    Ok(part.blocked_by.clone().into_iter().filter(|b| work.is_open(*b) && !siblings.contains(b)).collect())
}

/// Why nobody, or not this member, can claim an issue now.
pub fn obstacle(work: &mut Work, number: u64) -> crate::rules::Rule<Option<Obstacle>> {
    obstacle_beside(work, number, &[])
}

/// The same if the issues in `together` are claimed along with it.
fn obstacle_beside(work: &mut Work, number: u64, together: &[u64]) -> crate::rules::Rule<Option<Obstacle>> {
    work.load_open()?;
    let issue = work.issue(number)?.clone();
    if let Some(found) = crate::rules::obstacle::held(&issue).or(issue.blocking_question().map(Obstacle::Question)) {
        return Ok(Some(found));
    }
    if let Some(batch) = work.batch_of(number)? {
        return Ok(Some(Obstacle::PartOf(batch)));
    }
    if !work.tracker.planned(&issue.state) {
        return Ok(Some(Obstacle::NotPlanned(issue.state)));
    }
    let put_off = issue.put_off(work.context.now);
    if let Some(other) = issue.assignee.filter(|a| *a != work.context.member) {
        return Ok(Some(Obstacle::Assigned(other)));
    }
    if let Some((time, why)) = put_off {
        return Ok(Some(Obstacle::Until(time, why)));
    }
    let blockers: Vec<_> = issue.blocked_by.into_iter().filter(|b| work.is_open(*b) && !together.contains(b)).collect();
    if !blockers.is_empty() {
        return Ok(Some(Obstacle::Blocked(blockers)));
    }
    let parts = work.open_children(number);
    if !issue.batch {
        if parts.is_empty() {
            return Ok(None);
        }
        let mut free = Vec::new();
        for part in &parts {
            let issue = work.issue(*part)?.clone();
            let whole = issue.batch || work.open_children(*part).is_empty();
            let can_start = issue.put_off(work.context.now).is_none();
            if whole
                && can_start
                && issue.run().is_none()
                && work.tracker.planned(&issue.state)
                && !issue.blocked_by.iter().any(|blocker| work.is_open(*blocker))
            {
                free.push(*part);
            }
        }
        return Ok(Some(Obstacle::HasParts(parts, free)));
    }
    for part in &parts {
        let by = outside(work, *part, &parts)?;
        if !by.is_empty() {
            return Ok(Some(Obstacle::PartBlocked { part: *part, by }));
        }
    }
    Ok(None)
}

/// Numbers of all issues this member could claim now, the most urgent first.
pub fn in_order(work: &mut Work) -> crate::rules::Rule<Vec<u64>> {
    in_selection(work, &[])
}

/// Only what matches each of the selections.
pub fn in_selection(work: &mut Work, selections: &[Option<&crate::rules::selection::Resolved>]) -> crate::rules::Rule<Vec<u64>> {
    let (tracker, now) = (work.tracker.clone(), work.context.now);
    let mut candidates: Vec<_> = work.open()?.values().map(|i| (tracker.turn(i, now), tracker.placed(i), i.created, i.number)).collect();
    candidates.sort_unstable();
    let mut ready = Vec::new();
    'candidates: for (_, _, _, number) in candidates {
        for selection in selections.iter().flatten() {
            if selection.outside(work, number)?.is_some() {
                continue 'candidates;
            }
        }
        if obstacle(work, number)?.is_none() {
            ready.push(number);
        }
    }
    Ok(ready)
}

/// Hands issues of runs that are long past their deadline to a person. Returns their numbers.
pub fn expire(view: &dyn View, context: &Context) -> Result<Decision<Vec<u64>>> {
    decide(view, context, expire_all)
}

fn overdue(issue: &Issue, now: Time) -> Option<String> {
    let run = issue.run()?;
    let deadline = run.deadline.filter(|d| d.plus(GRACE_SECONDS) < now)?;
    Some(format!("The run of {} on {} passed its deadline at {deadline} without finishing.", run.member, run.machine))
}

pub fn expire_if_due(work: &mut Work, number: u64) -> crate::rules::Rule<bool> {
    let now = work.context.now;
    let Some(text) = overdue(work.issue(number)?, now) else { return Ok(false) };
    expire_run(work, number, &text)?;
    Ok(true)
}

fn expire_run(work: &mut Work, number: u64, text: &str) -> crate::rules::Rule<()> {
    work.end_run(number, End::Expired)?;
    work.move_to(number, state::NEEDS_ATTENTION)?;
    work.comment(number, text)?;
    Ok(())
}

fn expire_all(work: &mut Work) -> crate::rules::Rule<Vec<u64>> {
    let now = work.context.now;
    let late: Vec<_> = work.open()?.values().filter_map(|issue| Some((issue.number, overdue(issue, now)?))).collect();
    for (number, text) in &late {
        expire_run(work, *number, text)?;
    }
    Ok(late.into_iter().map(|(number, _)| number).collect())
}
