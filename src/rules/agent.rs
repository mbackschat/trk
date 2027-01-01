//! Commands of agents: claim, record progress, hand over.

use super::progress::Source;
pub(super) use super::progress::deliver;
use super::{
    Actor, Context, Correction, Decision, End, Issue, Item, LabelScope, Link, Mark, Obstacle, Queue, Refusal, Run, RunRef, Time, View, correct, decide,
    records::state, refuse, work::Work,
};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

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

pub(super) fn prior_run(work: &mut Work, id: &str) -> super::Rule<Option<(u64, bool)>> {
    let matches = work.view.with_run(id)?;
    let Some(record) = matches.first() else { return Ok(None) };
    let number = record["number"].as_u64().ok_or_else(|| super::damaged("a run"))?;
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
                    let (cause, remedy) = super::uncertain_identity(view, &work.tracker)?;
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
        let children = children.into_iter().filter(|_| is_batch).map(|n| work.issue(n).cloned()).collect::<super::Rule<_>>()?;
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

pub(super) fn take(work: &mut Work, number: u64, run: &str, deadline: Option<Time>, scope: &LabelScope) -> super::Rule<()> {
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
pub(super) fn outside(work: &mut Work, child: u64, siblings: &[u64]) -> super::Rule<Vec<u64>> {
    let part = work.issue(child)?.clone();
    if work.tracker.is_unplanned(&part.state) {
        return Ok(Vec::new());
    }
    Ok(part.blocked_by.clone().into_iter().filter(|b| work.is_open(*b) && !siblings.contains(b)).collect())
}

/// Why nobody, or not this member, can claim an issue now.
pub(super) fn obstacle(work: &mut Work, number: u64) -> super::Rule<Option<Obstacle>> {
    obstacle_beside(work, number, &[])
}

/// The same if the issues in `together` are claimed along with it.
fn obstacle_beside(work: &mut Work, number: u64, together: &[u64]) -> super::Rule<Option<Obstacle>> {
    work.load_open()?;
    let issue = work.issue(number)?.clone();
    if let Some(found) = super::obstacle::held(&issue).or(issue.blocking_question().map(Obstacle::Question)) {
        return Ok(Some(found));
    }
    if let Some(batch) = work.batch_of(number)? {
        return Ok(Some(Obstacle::PartOf(batch)));
    }
    if !work.tracker.planned(&issue.state) {
        return Ok(Some(Obstacle::NotPlanned(issue.state)));
    }
    if let Some(other) = issue.assignee.filter(|a| *a != work.context.member) {
        return Ok(Some(Obstacle::Assigned(other)));
    }
    let blockers: Vec<_> = issue.blocked_by.into_iter().filter(|b| work.is_open(*b) && !together.contains(b)).collect();
    if !blockers.is_empty() {
        return Ok(Some(Obstacle::Blocked(blockers)));
    }
    let parts = work.open_children(number);
    if !issue.batch {
        return Ok((!parts.is_empty()).then_some(Obstacle::HasParts(parts)));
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
pub(super) fn in_order(work: &mut Work) -> super::Rule<Vec<u64>> {
    in_selection(work, &[])
}

/// Only what matches each of the selections.
pub(super) fn in_selection(work: &mut Work, selections: &[Option<&super::selection::Resolved>]) -> super::Rule<Vec<u64>> {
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

pub(super) fn expire_if_due(work: &mut Work, number: u64) -> super::Rule<bool> {
    let now = work.context.now;
    let Some(text) = overdue(work.issue(number)?, now) else { return Ok(false) };
    expire_run(work, number, &text)?;
    Ok(true)
}

fn expire_run(work: &mut Work, number: u64, text: &str) -> super::Rule<()> {
    work.end_run(number, End::Expired)?;
    work.move_to(number, state::NEEDS_ATTENTION)?;
    work.comment(number, text)?;
    Ok(())
}

fn expire_all(work: &mut Work) -> super::Rule<Vec<u64>> {
    let now = work.context.now;
    let late: Vec<_> = work.open()?.values().filter_map(|issue| Some((issue.number, overdue(issue, now)?))).collect();
    for (number, text) in &late {
        expire_run(work, *number, text)?;
    }
    Ok(late.into_iter().map(|(number, _)| number).collect())
}

/// Progress as an agent enters it, with items by number.
#[derive(Clone, Debug, Default)]
pub struct NoteInput {
    pub issue: u64,
    pub plan: Option<Vec<String>>,
    pub tick: Vec<usize>,
    pub met: Vec<usize>,
    pub text: Option<String>,
    pub next: Option<String>,
    /// The criteria as the agent has seen them, which `met` counts in.
    pub seen: Option<Vec<String>>,
    /// A correction must restore both texts after an interrupted read (CL-27).
    pub uncertain_description: bool,
}

/// Progress as it waits on the machine. Criteria are named by their text, because a person may change their order before it arrives.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Note {
    pub issue: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tick: Vec<usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub met: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A note with the number it has on its machine.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Waiting {
    pub number: u64,
    pub note: Note,
}

impl Note {
    fn proposed_plan(&self) -> Option<Vec<Item>> {
        self.plan.as_ref().map(|plan| plan.iter().map(|text| Item::new(text.clone(), false)).collect())
    }

    /// Apply only the effects authorized at delivery (NF-04).
    pub(super) fn apply(&self, issue: &mut Issue) {
        let progress = &mut issue.progress;
        if let Some(plan) = self.proposed_plan() {
            progress.plan = plan;
        }
        for item in &self.tick {
            if let Some(item) = progress.plan.get_mut(item.wrapping_sub(1)) {
                item.done = true;
            }
        }
        for criterion in issue.criteria.iter_mut().filter(|c| self.met.contains(&c.text)) {
            criterion.done = true;
        }
        if let Some(text) = &self.text
            && progress.notes.last() != Some(text)
        {
            progress.notes.push(text.clone());
        }
        if let Some(next) = &self.next {
            progress.next.clone_from(next);
        }
    }
}

impl Note {
    /// Reject unreadable input before attempting delivery (ST-13).
    pub fn from_pending(value: Value) -> Option<Self> {
        if !value.is_object() {
            return None;
        }
        let note: Self = serde_json::from_value(value).ok()?;
        (note.issue > 0 && !note.tick.contains(&0) && note != Self { issue: note.issue, ..Self::default() }).then_some(note)
    }

    /// For a run that may no longer write progress.
    pub(super) fn in_words(&self) -> String {
        let mark = |n: usize| if self.tick.contains(&n) { "x" } else { " " };
        let plan =
            self.plan.as_ref().map(|plan| plan.iter().enumerate().map(|(i, t)| format!("[{}]{} {t}", mark(i + 1), i + 1)).collect::<Vec<_>>().join("  "));
        let ticked: Vec<_> =
            self.tick.iter().filter(|_| plan.is_none()).map(|n| self.source.as_ref().and_then(|s| s.step(*n)).unwrap_or_else(|| n.to_string())).collect();
        let named = |name: &str, text: String| Some(text).filter(|t| !t.is_empty()).map(|t| format!("{name}: {t}"));
        [
            self.text.clone(),
            plan.map(|p| if p.is_empty() { "clear plan".to_owned() } else { format!("plan: {p}") }),
            named("done in the plan", ticked.join(", ")),
            named("met", self.met.join(", ")),
            self.next.as_ref().map(|n| if n.is_empty() { "clear next step".to_owned() } else { format!("next: {n}") }),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("; ")
    }
}

/// Checks a note against the state known here, including notes that still wait. Returns what to keep and the issue as it will look.
pub fn note(view: &dyn View, context: &Context, run: &RunRef, waiting: &[Waiting], input: &NoteInput) -> Result<Decision<(Note, Issue)>> {
    let decision = decide(view, context, |work| {
        covered(work, run, input.issue)?;
        if waiting.is_empty() {
            super::progress::unique_run(work, run)?;
        } else {
            deliver(work, run, waiting)?;
        }
        let clean = |text: &String| Some(text.trim().to_owned()).filter(|t| !t.is_empty());
        let mut note = Note {
            issue: input.issue,
            source: None,
            plan: input.plan.as_ref().map(|plan| plan.iter().filter_map(clean).collect()),
            tick: input.tick.clone(),
            text: input.text.as_ref().and_then(clean),
            next: input.next.as_ref().map(|t| t.trim().to_owned()),
            met: Vec::new(),
        };
        let name = work.name(input.issue);
        let issue = work.issue(input.issue)?;
        if note.plan.is_none()
            && !note.tick.is_empty()
            && waiting.iter().rev().filter(|w| w.note.issue == input.issue).find_map(|w| w.note.same_plan(issue)) == Some(false)
        {
            return refuse(format!(
                "the plan of {name} changed. Check it with trk show {name} --fresh before marking steps: {}",
                numbered(&issue.progress.plan)
            ));
        }
        let steps = note.plan.as_ref().map_or(issue.progress.plan.len(), Vec::len);
        if let Some(wrong) = note.tick.iter().find(|n| **n == 0 || **n > steps) {
            return refuse(match steps {
                0 => format!("{name} has no plan yet. Set one with --plan \"step\" --plan \"step\""),
                _ => format!("the plan of {name} has no item {wrong}: {}", numbered(note.proposed_plan().as_deref().unwrap_or(&issue.progress.plan))),
            });
        }
        note.met = points(issue, &name, &input.met, input.seen.as_deref()).map_err(|mut refusal| {
            if input.uncertain_description && !refusal.shown.is_empty() {
                describe(&mut refusal.reason, &mut refusal.shown, &name, issue);
            }
            refusal
        })?;
        if note == (Note { issue: input.issue, ..Note::default() }) {
            return refuse("nothing to note. Give a text, --plan, --tick, --met or --next");
        }
        note.source = Some(Source::capture(work, run, &note)?);
        let issue = work.issue(input.issue)?;
        note.apply(issue);
        Ok((note, issue.clone()))
    })?;
    // The changes are not stored from here: the note waits on this machine and arrives with `share`.
    Ok(match decision {
        Decision::Change(_, result) => Decision::Nothing(result),
        other => other,
    })
}

/// Show saved marks in both ordinary replies and corrective lists (CL-24).
pub fn numbered(list: &[Item]) -> String {
    saved_marks(list, &[])
}

/// A refusal rolls back marks supplied with finish. Earlier notes still count (CL-32).
fn saved_marks(list: &[Item], submitted: &[usize]) -> String {
    list.iter()
        .enumerate()
        .map(|(i, item)| {
            let number = i + 1;
            let mark = if item.done && !submitted.contains(&number) { "x" } else { " " };
            format!("[{mark}]{number} {}", item.text)
        })
        .collect::<Vec<_>>()
        .join("  ")
}

pub fn texts(issue: &Issue) -> Vec<String> {
    issue.criteria.iter().map(|c| c.text.clone()).collect()
}

/// The texts of the criteria with these numbers. They count in the list that the writer has `seen`: somebody may have removed one since, and
/// then the same number means another point.
pub fn points(issue: &Issue, name: &str, numbers: &[usize], seen: Option<&[String]>) -> std::result::Result<Vec<String>, Refusal> {
    if numbers.is_empty() {
        return Ok(Vec::new());
    }
    if let Some(reason) = super::people::ambiguity(name, &issue.criteria) {
        return Err(reason.into());
    }
    let now = texts(issue);
    if let Some(previous) = seen
        && super::people::duplicate(previous.iter().map(String::as_str)).is_some()
    {
        let reason = format!("the earlier order of {name} had a repeated criterion. Check this order: {}", numbered(&issue.criteria));
        return Err(Refusal { shown: vec![Correction::Criteria(issue.number, now)], ..reason.into() });
    }
    let text = |number: &usize| match seen.unwrap_or_default().get(number.wrapping_sub(1)) {
        _ if now.is_empty() => Err(format!("{name} has no \"done when\" points, so leave out --met")),
        Some(text) if now.contains(text) => Ok(text.clone()),
        Some(text) => Err(format!("number {number} was \"{text}\" when you saw {name}, and that is gone: {}", numbered(&issue.criteria))),
        None if *number > 0 && *number <= now.len() => {
            Err(format!("number {number} was not in the list you saw for {name}. Check this order: {}", numbered(&issue.criteria)))
        }
        None => Err(format!("{name} has no number {number}: {}", numbered(&issue.criteria))),
    };
    numbers
        .iter()
        .map(text)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|reason| Refusal { shown: vec![Correction::Criteria(issue.number, now)], ..reason.into() })
}

/// Stores the waiting notes of a run. Notes of a run that lost its claim become a comment.
pub fn share(view: &dyn View, context: &Context, run: &RunRef, waiting: &[Waiting]) -> Result<Decision<()>> {
    decide(view, context, |work| deliver(work, run, waiting))
}

/// Refuses unless the run is the current one and the issue belongs to it.
pub(super) fn covered(work: &mut Work, run: &RunRef, number: u64) -> super::Rule<()> {
    let (own, asked) = (work.name(run.issue), work.name(number));
    let issue = work.issue(run.issue)?;
    if issue.run().is_none_or(|r| r.id != run.id) {
        let reason = match (issue.run(), issue.runs.iter().find(|r| r.id == run.id).and_then(|r| r.end)) {
            (Some(other), _) => format!("{} works on it now", other.member),
            (None, Some(End::Finished)) => format!("it was finished. Add to it with trk comment or trk set {own} --pr"),
            (None, Some(End::Stuck)) => "it was reported stuck. Add to it with trk comment".into(),
            (None, Some(End::Expired)) => "it passed its deadline".into(),
            (None, _) => "a person took it back".into(),
        };
        return refuse(format!("your run no longer holds {own}: {reason}. Stop working on it"));
    }
    if number != run.issue && work.batch_of(number)? != Some(run.issue) {
        return refuse(format!("{asked} does not belong to your run on {own}. Finish that first, then trk next {asked}"));
    }
    Ok(())
}

fn check_deadline(deadline: Option<Time>) -> super::Rule<()> {
    if deadline.is_some_and(|at| at > Time::MAX) {
        return refuse("a deadline must fall in year 9999 or earlier");
    }
    Ok(())
}

fn valid_usage(value: &Value) -> bool {
    let counts = |v: &Value| {
        v.as_object().is_some_and(|fields| fields.len() == 3 && ["input", "cached", "output"].iter().all(|key| v[*key].is_u64() || v[*key] == "overflow"))
    };
    counts(value) || value.as_object().is_some_and(|outer| outer.len() == 1 && outer.get("partial").is_some_and(|v| v.is_null() || counts(v)))
}

// The extension map shares a namespace with claim fields. Only allow the facts this client owns, so
// newly introduced evidence and third-party fields are protected even when absent from this run (IS-07).
pub(super) fn check_usage(facts: &Map<String, Value>) -> super::Rule<()> {
    for (name, value) in facts {
        let (valid, expected) = match name.as_str() {
            "model" | "effort" => (value.is_string(), "text"),
            "sessions" | "messages" => (value.is_u64(), "an unsigned count"),
            "tokens" => (valid_usage(value), "input, cached, output only"),
            "changes" => (valid_changes(value), "since with added, edited, deleted, renamed, left_out and merged, or unknown"),
            _ => return refuse(format!("--facts cannot set {name:?}. Use model, effort, sessions, messages, tokens or changes")),
        };
        if !value.is_null() && !valid {
            return refuse(format!("invalid --facts {name}. Give {expected}"));
        }
    }
    Ok(())
}

/// What a run has done to files, or why that is unknown.
fn valid_changes(value: &Value) -> bool {
    let path = |path: &Value| path.as_str().is_some_and(|path| !path.is_empty());
    let all = |value: &Value, valid: &dyn Fn(&Value) -> bool| value.as_array().is_some_and(|list| list.iter().all(valid));
    value.as_object().is_some_and(|fields| {
        let known = fields.iter().all(|(name, value)| match name.as_str() {
            "since" => path(value),
            "added" | "edited" | "deleted" => all(value, &path),
            "renamed" => all(value, &|pair| all(pair, &path) && pair.as_array().is_some_and(|pair| pair.len() == 2)),
            "left_out" => value.is_u64(),
            "merged" => value.is_boolean(),
            "unknown" => path(value) && fields.len() == 1,
            _ => false,
        });
        known && (fields.contains_key("since") || fields.contains_key("unknown"))
    })
}

/// Adds what only the program knows that has started the agent to a run, also after its end: model, messages, tokens. A pause moves the deadline.
pub fn record(view: &dyn View, context: &Context, number: u64, run: &str, facts: &Map<String, Value>, deadline: Option<Time>) -> Result<Decision<()>> {
    decide(view, context, |work| {
        check_deadline(deadline)?;
        check_usage(facts)?;
        // IS-07. Late facts still belong to this run, even after someone else has claimed the work.
        if deadline.is_some() && work.issue(number)?.run().is_some_and(|active| active.id == run) {
            expire_if_due(work, number)?;
        }
        let name = work.name(number);
        let Some(run) = work.issue(number)?.runs.iter_mut().find(|r| r.id == run) else { return refuse(format!("{name} knows nothing of this run")) };
        run.other.extend(facts.iter().filter(|(_, value)| !value.is_null()).map(|(name, value)| (name.clone(), value.clone())));
        if run.ended.is_none()
            && let Some(at) = deadline
        {
            run.deadline = Some(at);
            // An absolute deadline can itself be overdue. Repeating the same update must not cause another transition.
            if at < context.now {
                expire_if_due(work, number)?;
            }
        }
        Ok(())
    })
}

/// Whether the run ended this way before, so that the command is a repetition.
fn ended(work: &mut Work, run: &RunRef, end: End) -> super::Rule<bool> {
    Ok(work.issue(run.issue)?.runs.iter().any(|r| r.id == run.id && r.end == Some(end)))
}

/// What an agent says when it hands its work over.
#[derive(Clone, Copy, Debug)]
pub struct Handover<'a> {
    pub summary: &'a str,
    /// Only a single-issue handover can supply marks. A refusal may need to refresh any part’s numbering.
    pub met: &'a [super::Mark],
    pub seen: &'a BTreeMap<u64, Vec<String>>,
    /// Omission means uncertain delivery. A session with no previous read can supply only an empty text (CL-27).
    pub descriptions: &'a BTreeMap<u64, String>,
    pub answers: &'a BTreeMap<u64, super::Decisions>,
    /// Only asked whether it would be accepted. That needs a live claim, even when a final reply could be replayed.
    pub checking: bool,
    /// Address of the work's pull request, kept on the claimed issue.
    pub pr: Option<&'a str>,
    /// Evidence, attached to the first of the issues.
    pub files: &'a super::FileEdit,
}

fn describe(reason: &mut String, shown: &mut Vec<Correction>, name: &str, issue: &Issue) {
    let text = if issue.description.is_empty() { "(empty)" } else { &issue.description };
    *reason += &format!("\n{name}: {text}");
    shown.push(Correction::Description(issue.number, issue.description.clone()));
}

/// Also names the decisions about parts that were handed over before. Refuse before applying provisional marks (CL-27, IS-16).
fn check_requirements(work: &mut Work, run: &RunRef, numbers: &[u64], handover: Handover) -> super::Rule<()> {
    let mut changed = false;
    let targets = || numbers.iter().copied().chain((!numbers.contains(&run.issue)).then_some(run.issue));
    for n in targets() {
        covered(work, run, n)?;
        changed |= handover.descriptions.get(&n) != Some(&work.issue(n)?.description);
    }
    let mut extra = Vec::new();
    if numbers.contains(&run.issue) && work.issue(run.issue)?.batch {
        for n in work.children(run.issue)? {
            let part = work.issue(n)?;
            if !numbers.contains(&n) && part.state == state::REVIEW && part.questions().iter().any(|q| !q.answers.is_empty()) {
                extra.push(n);
            }
        }
    }
    let mut details = String::new();
    let mut shown = Vec::new();
    for n in targets().chain(extra) {
        let name = work.name(n);
        let answers = work.issue(n)?.show_decisions(&name, handover.answers.get(&n), &mut details);
        if !answers.is_empty() {
            shown.push(Correction::Answers(n, answers));
        }
    }
    if !changed && shown.is_empty() {
        return Ok(());
    }
    let mut reason = if changed {
        String::from("Description changed. Check the work, then repeat trk finish.")
    } else {
        String::from("New decision. Check the work, then repeat trk finish.")
    };
    reason.push_str(&details);
    for n in targets() {
        let name = work.name(n);
        let issue = work.issue(n)?;
        if handover.descriptions.get(&n) != Some(&issue.description) {
            describe(&mut reason, &mut shown, &name, issue);
        }
        let current = texts(issue);
        if handover.seen.get(&n).map_or(!current.is_empty(), |previous| *previous != current) {
            if current.is_empty() {
                reason += &format!("\n{name} has no points. Leave out --met.");
            } else {
                reason += &format!("\n{name} current order: {}", numbered(&issue.criteria));
                if numbers.contains(&n) {
                    let marks = issue.criteria.iter().enumerate().filter(|(_, c)| !c.done).map(|(i, _)| (i + 1).to_string()).collect::<Vec<_>>().join(",");
                    if !marks.is_empty() {
                        let action = if numbers.len() == 1 { format!("--met {marks}") } else { format!("trk note {name} --met {marks}") };
                        reason += &format!(". Once verified, use {action}");
                    }
                }
            }
            shown.push(Correction::Criteria(n, current));
        }
    }
    correct(reason, shown)
}

/// Hands over the claimed issue or batch, or single sub-issues of the batch. Returns them as they are afterwards.
pub fn finish(view: &dyn View, context: &Context, run: &RunRef, waiting: &[Waiting], numbers: &[u64], handover: Handover) -> Result<Decision<Vec<Issue>>> {
    let Handover { summary, met, seen, checking, pr, files, .. } = handover;
    decide(view, context, |work| {
        deliver(work, run, waiting)?;
        let numbers = if numbers.is_empty() { &[run.issue][..] } else { numbers };
        let linked = pr.is_none_or(|url| work.issue(run.issue).is_ok_and(|i| i.links.iter().any(|l| l.url == url)));
        let repeated = !checking && numbers.contains(&run.issue) && ended(work, run, End::Finished)? && linked && work.has_comment(run.issue, summary)?;
        let mut submitted = Vec::new();
        if repeated {
            check_returned_parts(work, run, numbers)?;
            if !super::files::has(work, numbers[0], files)? {
                let name = work.name(numbers[0]);
                return refuse(format!("{name} is handed over already, without these files. Add them: trk set {name} --attach PATH"));
            }
        } else {
            super::files::apply(work, numbers[0], files)?;
            if let Some(active) = work.issue(run.issue)?.run().filter(|r| r.id == run.id && r.deadline.is_some()) {
                let labels = LabelScope::of(active)?;
                if labels.restricted() {
                    work.load_open()?;
                    if let Some(n) = labels.resolve(&work.tracker)?.outside(work, run.issue)? {
                        return refuse(format!("{} no longer matches this run's label selection. Stop for reassignment", work.name(n)));
                    }
                }
            }
            if !checking && pr.is_none() && repeated_parts(work, run, numbers, summary)? {
                return numbers.iter().map(|n| work.issue(*n).cloned()).collect::<super::Rule<_>>();
            }
            check_requirements(work, run, numbers, handover)?;
            // The reviewer may have cleared a point since this part was first handed over.
            let first = numbers[0];
            if first == run.issue || work.actor(first) != Actor::Person || handed_over(work, run, first, summary)?.is_none() {
                let name = work.name(first);
                let issue = work.issue(first)?;
                let met = points(issue, &name, &Mark::own(met), seen.get(&first).map(Vec::as_slice))?;
                for (i, point) in issue.criteria.iter_mut().enumerate() {
                    if !point.done && met.contains(&point.text) {
                        submitted.push(i + 1);
                        point.done = true;
                    }
                }
                super::common::confirm(work, first, &super::Confirm { met: Mark::common(handover.met), ..Default::default() })?;
            }
            let fresh = |number| if number == first { submitted.as_slice() } else { &[] };
            let give_to_review = |work: &mut Work, number, target: &str| hand_over(work, run, number, target, handover, fresh(number), numbers.len() > 1);
            // Sub-issues first, so that one call can finish the last of them together with the batch.
            for number in numbers.iter().copied().filter(|n| *n != run.issue) {
                match work.actor(number) {
                    Actor::Agent => {
                        if let Some(since) = handed_over(work, run, number, summary)? {
                            return refuse(format!(
                                "{} was handed over with this text already and has come back since{since}. Do what it asks, then finish it with a new summary",
                                work.name(number)
                            ));
                        }
                        give_to_review(work, number, state::REVIEW)?;
                    }
                    // Finished before in this run, and changed again since, unless the command is a repetition.
                    Actor::Person if handed_over(work, run, number, summary)?.is_none() => {
                        require_met(work, number, handover, fresh(number), numbers.len() > 1)?;
                        work.handover_comment(number, summary, run)?;
                    }
                    Actor::Person => {}
                    _ => return refuse(format!("{} is in {}, so it is not part of your work. Leave it out", work.name(number), work.state_name(number))),
                }
            }
            add_link(work, run.issue, "pr", pr)?;
            if numbers.contains(&run.issue) {
                let unfinished = if work.issue(run.issue)?.batch { work.unfinished_children(run.issue)? } else { Vec::new() };
                if !unfinished.is_empty() {
                    let (batch, all) = (work.name(run.issue), work.names(unfinished));
                    let words = all.replace(',', "");
                    return refuse(format!(
                        "{batch} still has open parts: {all}. Finish them, also in one call: trk finish {words} {batch} \"summary\". Or report them with trk stuck"
                    ));
                }
                // unfinished_children loaded the parts. Review can still contain a reopened point (IS-09).
                if work.issue(run.issue)?.batch {
                    for part in work.open_children(run.issue) {
                        if work.issue(part)?.state == state::REVIEW {
                            require_met(work, part, handover, &[], true)?;
                        }
                    }
                }
                let target = work.tracker.finish_state.clone();
                give_to_review(work, run.issue, &target)?;
                work.end_run(run.issue, End::Finished)?;
            }
        }
        numbers.iter().map(|n| work.issue(*n).cloned()).collect()
    })
}

/// One entry of a request that hands over several issues, each with evidence of its own.
pub struct Part<'a> {
    pub run: &'a RunRef,
    pub waiting: &'a [Waiting],
    pub number: u64,
    pub handover: Handover<'a>,
}

/// Every entry is judged by the rule for a single one, on the state that the entries before it leave. All are stored or none (FM-01).
pub fn finish_many(view: &dyn View, context: &Context, parts: &[Part]) -> Result<Decision<Vec<Issue>>> {
    let mut changes: Vec<crate::storage::Change> = Vec::new();
    let mut issues = Vec::new();
    let (mut reasons, mut shown, mut refused) = (Vec::new(), Vec::new(), BTreeSet::new());
    for part in parts {
        // A batch cannot be complete without its refused part. Saying so would only repeat the fault.
        if refused.contains(&part.run.id) && part.number == part.run.issue {
            continue;
        }
        let state = super::Overlay { view, changes: &changes };
        match finish(&state, context, part.run, part.waiting, &[part.number], part.handover)? {
            Decision::Refuse(refusal) => {
                refused.insert(part.run.id.clone());
                reasons.push(refusal.reason);
                shown.extend(refusal.shown);
            }
            Decision::Nothing(found) => issues.extend(found),
            Decision::Change(new, found) => {
                issues.extend(found);
                changes.retain(|change| new.iter().all(|n| n.path != change.path));
                changes.extend(new);
            }
        }
    }
    Ok(if !reasons.is_empty() {
        Decision::Refuse(super::Refusal { shown, ..format!("nothing handed over\n{}", reasons.join("\n")).into() })
    } else if changes.is_empty() {
        Decision::Nothing(issues)
    } else {
        Decision::Change(changes, issues)
    })
}

/// What a session has got to go on with after its handover.
pub enum Following {
    Claimed(Box<Claimed>),
    /// Nothing is ready for the labels that the finished run worked on.
    Nothing(LabelScope),
    /// Why no issue was looked for or claimed.
    Kept(String),
    /// This command was here before, and its reply has arrived. It is no wish for more work.
    Before,
}

/// Hands over and claims the next issue under the ID `next` in one change (CL-61). Whatever stands in the way of the claim, the finished work is
/// stored. `repeated` says that the reply to this very command was lost, so that what `next` holds is its own.
pub fn finish_and_claim(
    view: &dyn View,
    context: &Context,
    run: &RunRef,
    (next, repeated): (&str, bool),
    queue: Option<&Queue>,
    finish: impl Fn(&dyn View) -> Result<Decision<Vec<Issue>>>,
) -> Result<Decision<(Vec<Issue>, Following)>> {
    let (mut changes, issues) = match finish(view)? {
        Decision::Refuse(refusal) => return Ok(Decision::Refuse(refusal)),
        Decision::Nothing(issues) if !repeated => return Ok(Decision::Nothing((issues, Following::Before))),
        Decision::Nothing(issues) => (Vec::new(), issues),
        Decision::Change(changes, issues) => (changes, issues),
    };
    let ended = issues.iter().filter(|issue| issue.number == run.issue).flat_map(|issue| &issue.runs).find(|r| r.id == run.id);
    let following = match ended.map_or(Ok(LabelScope::Unrestricted), LabelScope::of) {
        Err(_) => Following::Kept("nothing was claimed, because the label selection of the finished run cannot be read. trk next claims the next one".into()),
        Ok(scope) => {
            let asked = Selecting { which: Which::Next, run: next, deadline: None, known: repeated, repeated, scope: &scope, queue };
            let (new, claimed) = match claim_matching(&super::Overlay { view, changes: &changes }, context, &asked)? {
                Decision::Refuse(refusal) => (Vec::new(), Err(refusal.reason)),
                Decision::Nothing(claimed) => (Vec::new(), Ok(claimed)),
                Decision::Change(new, claimed) => (new, Ok(claimed)),
            };
            changes.retain(|change| new.iter().all(|n| n.path != change.path));
            changes.extend(new);
            match claimed {
                Ok(Some(claimed)) => Following::Claimed(Box::new(claimed)),
                Ok(None) => Following::Nothing(scope),
                Err(reason) => Following::Kept(format!("nothing was claimed: {reason}")),
            }
        }
    };
    let found = (issues, following);
    Ok(if changes.is_empty() { Decision::Nothing(found) } else { Decision::Change(changes, found) })
}

/// The issue that was claimed together with the handover of this run, and the claim. Both were stored with the same time by the same member,
/// agent and machine. None if there is no such claim, or if several fit. It can be one of another session in the same second, so it says only
/// what became of an issue, and never whose it is.
pub fn claimed_with<'a>(all: &'a [Issue], run: &RunRef) -> Option<(&'a Issue, &'a super::Run)> {
    let ended = all.iter().find(|issue| issue.number == run.issue)?.runs.iter().find(|r| r.id == run.id)?;
    let with = |r: &&super::Run| Some(r.started) == ended.ended && (&r.member, &r.agent, &r.machine) == (&ended.member, &ended.agent, &ended.machine);
    let mut found = all.iter().filter(|issue| issue.number != run.issue).filter_map(|issue| Some((issue, issue.runs.iter().find(with)?)));
    found.next().filter(|_| found.next().is_none())
}

/// A late answer belongs to the next handover. Repeating an already confirmed part cannot change it (IS-16).
fn repeated_parts(work: &mut Work, run: &RunRef, numbers: &[u64], summary: &str) -> super::Rule<bool> {
    if numbers.contains(&run.issue) {
        return Ok(false);
    }
    for &n in numbers {
        covered(work, run, n)?;
        if work.issue(n)?.state != state::REVIEW || handed_over(work, run, n, summary)?.is_none() {
            return Ok(false);
        }
    }
    Ok(true)
}

/// An ended batch is evidence of a past handover, even if a reviewer has since returned a part (CL-07).
fn check_returned_parts(work: &mut Work, run: &RunRef, numbers: &[u64]) -> super::Rule<()> {
    for &number in numbers.iter().filter(|n| **n != run.issue) {
        let (part, batch) = (work.name(number), work.name(run.issue));
        if work.issue(number)?.parent != Some(run.issue) {
            return refuse(format!("{part} is outside {batch}. Check trk show {part} {batch} before continuing"));
        }
        if work.actor(number) == Actor::Agent {
            let action = if work.issue(run.issue)?.state == state::REVIEW {
                format!("A reviewer can run trk answer {batch} \"reason\"")
            } else {
                format!("Check trk show {batch} for the current owner")
            };
            return refuse(format!("{part} returned. {action}"));
        }
    }
    Ok(())
}

impl super::Comment {
    /// The reason with which this run gave up a part of its batch.
    pub(crate) fn departure_of(&self, run: &RunRef) -> bool {
        self.other.get(Self::DEPARTURE).is_some_and(|v| v["run"] == run.id)
    }

    pub(crate) fn is_part_handover(&self) -> bool {
        self.other.get(Self::HANDOVER).is_some_and(Value::is_string)
    }

    fn is_handover(&self, run: &RunRef) -> bool {
        self.other.get(Self::HANDOVER).and_then(Value::as_str) == Some(&run.id)
    }
}

impl Issue {
    /// Only a recorded run and summary identify a worker's own comment on a repeated handover (CL-35).
    pub(crate) fn handover_index(&self, run: &RunRef, summary: &str) -> Option<usize> {
        self.comments.iter().position(|c| c.is_handover(run) && c.text == summary.trim())
    }
}

/// Whether this run has handed over a part with this summary before, so that finishing it again may be a repetition that would undo what a
/// reviewer decided. Returns what was said since.
fn handed_over(work: &mut Work, run: &RunRef, number: u64, summary: &str) -> super::Rule<Option<String>> {
    let Some(started) = work.issue(run.issue)?.runs.iter().find(|r| r.id == run.id).map(|r| r.started) else { return Ok(None) };
    let (by, issue) = (work.context.by(), work.issue(number)?);
    let summary = summary.trim();
    let from_run = |c: &super::Comment| c.is_handover(run);
    // IS-09. A resumed session can have a different agent name. Only older comments need the display name as evidence.
    let mut said = issue.handover_index(run, summary);
    if said.is_none() {
        let first = issue.comments.iter().position(from_run).unwrap_or(issue.comments.len());
        let reviews = || issue.history.iter().filter(|e| e.at >= started && e.field == "state" && e.to == state::REVIEW);
        let reviewed = reviews().next().is_some();
        for (i, c) in issue.comments.iter().enumerate() {
            if c.text != summary {
                continue;
            }
            if let Some(marker) = c.other.get(super::Comment::HANDOVER) {
                // Older clients could reuse an equal ordinary comment instead of appending the summary.
                // A marked handover accounts for its own Review transition, even on a one-second timestamp tie.
                if !marker.is_null()
                    || !reviews().any(|e| {
                        e.at >= c.at && e.by == c.by && !issue.comments.iter().any(|receipt| from_run(receipt) && receipt.at == e.at && receipt.by == e.by)
                    })
                {
                    continue;
                }
            } else if i < first {
                if !reviewed || c.at < started {
                    continue;
                }
                if c.by == by {
                    said = Some(i);
                    break;
                }
            }
            // After a downgrade there is no way to tell a correction from an ordinary comment.
            return refuse(format!("{}: unclear older client history. Verify and use a new summary", work.name(number)));
        }
    }
    Ok(said.map(|i| issue.comments[i + 1..].iter().map(|c| format!(": {} by {}", c.text, c.by)).collect()))
}

fn add_link(work: &mut Work, number: u64, kind: &str, url: Option<&str>) -> super::Rule<()> {
    let Some(url) = url else { return Ok(()) };
    let links = &mut work.issue(number)?.links;
    // The last one counts. Keep metadata on a link that is already here (ST-13).
    let link = links.iter().position(|l| l.matches(kind, url)).map_or_else(|| Link::new(kind, url.into()), |i| links.remove(i));
    links.push(link);
    Ok(())
}

fn require_met(work: &mut Work, number: u64, handover: Handover, submitted: &[usize], many: bool) -> super::Rule<()> {
    let (name, common) = (work.name(number), super::common::open(work, number)?);
    let issue = work.issue(number)?;
    if let Some(reason) = super::people::ambiguity(&name, &issue.criteria) {
        return refuse(reason);
    }
    let own = issue.criteria.iter().enumerate().filter(|(_, c)| !c.done).map(|(i, c)| (Mark::Own(i + 1), c.text.clone()));
    let unmet: Vec<_> = own.chain(common).collect();
    if !unmet.is_empty() {
        // A refusal rolls back marks supplied with finish. Earlier notes still count (CL-32).
        let mut retry: Vec<_> = unmet.iter().map(|(n, _)| *n).chain(submitted.iter().map(|n| Mark::Own(*n))).collect();
        if !many {
            retry.extend(Mark::common(handover.met).into_iter().map(Mark::Common));
        }
        retry.sort_unstable();
        retry.dedup();
        let marks = retry.iter().map(Mark::to_string).collect::<Vec<_>>().join(",");
        let missing = unmet.iter().map(|(n, text)| format!("{n} {text}")).collect::<Vec<_>>().join("; ");
        // A note takes only the points of the issue.
        let command = if retry.iter().any(|mark| matches!(mark, Mark::Common(_))) { "set" } else { "note" };
        let action = if many { format!("trk {command} {name} --met {marks}, then retry finish") } else { format!("retry with --met {marks}") };
        let mut reason = format!("{name} is not done: {missing}. Once verified, {action}. Otherwise use trk stuck {name} \"reason\"");
        let current = texts(issue);
        if handover.seen.get(&number) != Some(&current) {
            reason += &format!("\nCurrent order: {}", saved_marks(&issue.criteria, submitted));
            return correct(reason, [Correction::Criteria(number, current)]);
        }
        return refuse(reason);
    }
    Ok(())
}

fn hand_over(work: &mut Work, run: &RunRef, number: u64, target: &str, handover: Handover, submitted: &[usize], many: bool) -> super::Rule<()> {
    require_met(work, number, handover, submitted, many)?;
    // The plan was a means to get here. Left open, it would tell the reviewer and the next run that something is missing.
    let progress = &mut work.issue(number)?.progress;
    progress.next.clear();
    progress.plan.iter_mut().for_each(|item| item.done = true);
    work.handover_comment(number, handover.summary, run)?;
    work.move_to(number, target)
}

impl Issue {
    /// A stuck part can lose both its parent and its dependent edges before the worker gets the reply (CL-35).
    pub(crate) fn departure_run(&self) -> Option<&str> {
        if self.state == state::NEEDS_ATTENTION { self.last_departure() } else { None }
    }

    /// Also after a person has answered. A part that was claimed on its own since then belongs to that claim.
    fn last_departure(&self) -> Option<&str> {
        let (at, run) = self.comments.iter().rev().find_map(|c| Some((c.at, c.other.get(super::Comment::DEPARTURE)?["run"].as_str()?)))?;
        let claimed = self.runs.iter().any(|r| r.id != run && r.started >= at);
        (self.parent.is_none() && !claimed).then_some(run)
    }

    pub(crate) fn departure(&self, run: &RunRef, reason: &str) -> Option<usize> {
        self.comments.iter().rposition(|c| c.text == reason.trim() && c.departure_of(run))
    }
}

fn departed(work: &mut Work, run: &RunRef, number: u64, reason: &str) -> super::Rule<Vec<u64>> {
    let issue = work.issue(number)?;
    let Some(index) = issue.departure(run, reason) else {
        // Old clients did not record the departing set. Only the named part is known.
        return Ok(vec![number]);
    };
    let receipt = &issue.comments[index].other[super::Comment::DEPARTURE];
    let invalid = || format!("cannot confirm which parts left {}. Check the original batch before continuing", run.issue);
    let members: Vec<(u64, String)> = serde_json::from_value(receipt["parts"].clone()).map_err(|_| invalid())?;
    if members.first().map(|m| m.0) != Some(number) {
        return refuse(invalid());
    }
    let mut left = Vec::new();
    for (n, id) in members {
        if n == run.issue || left.contains(&n) || work.issue(n)?.id != id {
            return refuse(invalid());
        }
        left.push(n);
    }
    Ok(left)
}

fn leave(work: &mut Work, run: &RunRef, number: u64, reason: &str) -> super::Rule<Vec<u64>> {
    if number == run.issue {
        work.comment(number, reason)?;
        return stop(work, run, number);
    }
    let left = stop(work, run, number)?;
    let parts = left.iter().map(|&n| Ok((n, work.issue(n)?.id.clone()))).collect::<super::Rule<Vec<_>>>()?;
    let receipt = serde_json::json!({"run":run.id, "parts":parts});
    work.departure_comment(number, reason, receipt)?;
    Ok(left)
}

/// Gives the claimed issue to a person. A stuck sub-issue leaves its batch instead, and the run goes on. Sub-issues that wait for it leave
/// with it, because this run cannot do them either. Returns the stuck issue and then those.
pub fn stuck(view: &dyn View, context: &Context, run: &RunRef, waiting: &[Waiting], number: u64, reason: &str) -> Result<Decision<Vec<Issue>>> {
    decide(view, context, |work| {
        deliver(work, run, waiting)?;
        let repeated = if number == run.issue {
            ended(work, run, End::Stuck)? && work.has_comment(number, reason)?
        } else {
            let issue = work.issue(number)?;
            let departure = issue.last_departure();
            let gone = departure.is_some() || issue.parent.is_none() && issue.state == state::NEEDS_ATTENTION && issue.related.contains(&run.issue);
            if gone
                && !match departure {
                    Some(id) => id == run.id && issue.departure(run, reason).is_some(),
                    None => work.has_comment(number, reason)?,
                }
            {
                return refuse(format!("{0} has left your batch already. Add to it with trk comment {0}", work.name(number)));
            }
            gone
        };
        let left = if repeated {
            departed(work, run, number, reason)?
        } else {
            covered(work, run, number)?;
            leave(work, run, number, reason)?
        };
        left.iter().map(|n| work.issue(*n).cloned()).collect::<super::Rule<_>>()
    })
}

/// A blocking request and an ordinary stuck report must detach the same work (IS-15).
pub(super) fn stop(work: &mut Work, run: &RunRef, number: u64) -> super::Rule<Vec<u64>> {
    work.move_to(number, state::NEEDS_ATTENTION)?;
    if number == run.issue {
        work.end_run(number, End::Stuck)?;
        return Ok(vec![number]);
    }
    let mut left = vec![number];
    // Ideas that wait for it leave as well, although they are not part of the work.
    let mut open = work.children(run.issue)?;
    open.retain(|n| work.is_open(*n) && work.actor(*n) != Actor::Person);
    loop {
        let next = open.iter().copied().find(|n| !left.contains(n) && work.issue(*n).is_ok_and(|i| i.blocked_by.iter().any(|b| left.contains(b))));
        let Some(next) = next else { break };
        left.push(next);
    }
    for number in &left {
        let issue = work.issue(*number)?;
        issue.move_under(None);
        issue.related.insert(run.issue);
        work.issue(run.issue)?.related.insert(*number);
    }
    // What stays and waits for one of these is finished, so it did not need it. Kept, the blocker would hold up the batch when it
    // comes back from review, for ever if the stuck issue waits for something in the batch.
    for number in work.children(run.issue)? {
        work.issue(number)?.blocked_by.retain(|b| !left.contains(b));
    }
    Ok(left)
}
