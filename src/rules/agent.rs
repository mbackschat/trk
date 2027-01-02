//! Commands of agents: claim, record progress, hand over.

mod claiming;
mod notes;

pub(super) use super::progress::deliver;
use super::{
    Actor, Context, Correction, Decision, End, Issue, LabelScope, Link, Mark, Queue, RunRef, Time, View, correct, decide, records::state, refuse, work::Work,
};
use crate::storage::Result;
pub use claiming::{Claimed, Selecting, Which, claim, claim_all, claim_from_attempt, claim_matching, ended_claim, expire, take_over};
pub(super) use claiming::{expire_if_due, in_order, in_selection, obstacle, outside, prior_run, take};
use notes::saved_marks;
pub use notes::{Note, NoteInput, Waiting, note, numbered, points, share, texts};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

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
            (None, _) if issue.snoozed.is_some() => format!("you gave it back until its time has come. Then: trk next {own}"),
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
                // What only a person accepts waits for one, wherever finished work goes otherwise.
                let marked = !super::acceptance::marks(work, run.issue)?.is_empty();
                let target = if marked { state::REVIEW.into() } else { work.tracker.finish_state.clone() };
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

/// Hands over and claims the next issue, or the one that is wanted, under the ID `next` in one change (CL-61). Whatever stands in the way of the claim, the finished work is
/// stored. `repeated` says that the reply to this very command was lost, so that what `next` holds is its own.
pub fn finish_and_claim(
    view: &dyn View,
    context: &Context,
    run: &RunRef,
    (next, repeated, wanted): (&str, bool, Option<u64>),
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
    // Whoever names an issue means it, whatever labels the finished claim was about.
    let scope = if wanted.is_some() { Ok(LabelScope::Unrestricted) } else { ended.map_or(Ok(LabelScope::Unrestricted), LabelScope::of) };
    let following = match scope {
        Err(_) => Following::Kept("nothing was claimed, because the label selection of the finished run cannot be read. trk next claims the next one".into()),
        Ok(scope) => {
            let asked =
                Selecting { which: wanted.map_or(Which::Next, Which::Number), run: next, deadline: None, known: repeated, repeated, scope: &scope, queue };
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

    pub(crate) fn is_progress(&self) -> bool {
        self.other.contains_key(Self::PROGRESS)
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

/// Gives the claimed issue back until a time, for what needs no person, such as a build. Then `trk next` offers it again.
pub fn later(
    view: &dyn View,
    context: &Context,
    run: &RunRef,
    waiting: &[Waiting],
    (number, reason): (u64, &str),
    until: Time,
) -> Result<Decision<Vec<Issue>>> {
    decide(view, context, |work| {
        deliver(work, run, waiting)?;
        if number != run.issue {
            covered(work, run, number)?;
            let (part, batch) = (work.name(number), work.name(run.issue));
            return refuse(format!(
                "{part} is part of {batch}, which goes on. Do the other parts first, or let all wait: trk stuck {batch} \"why\" --until TIME"
            ));
        }
        if !(ended(work, run, End::Released)? && work.has_comment(number, reason)?) {
            covered(work, run, number)?;
            if until <= work.context.now {
                return refuse("that time is over already");
            }
            work.comment(number, reason)?;
            work.move_to(number, state::TODO)?;
            work.end_run(number, End::Released)?;
            work.issue(number)?.snoozed = Some(until);
        }
        Ok(vec![work.issue(number)?.clone()])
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
