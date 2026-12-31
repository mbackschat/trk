//! Issue-local questions, decisions and their receipts (IS-14 to IS-16).
use super::{Context, Correction, Decision, Issue, Rule, RunRef, Time, Tracker, View, Waiting, agent, correct, decide, refuse, state, work::Work};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const FIELD: &str = "tracker_questions";

/// A question signalled in the tracker, independent of the order of ordinary comments.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    pub text: String,
    pub blocking: bool,
    pub by: String,
    pub at: Time,
    command: String,
    pub answers: Vec<Answer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub text: String,
    pub by: String,
    pub at: Time,
    command: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Journal {
    entries: Vec<Question>,
    /// Distinguish work stopped by a question from work already awaiting attention.
    resume: bool,
}

impl Journal {
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn valid(&self, issue: &Issue) -> bool {
        let blocking = self.entries.iter().any(|q| q.blocking && q.answers.is_empty());
        !self.is_empty()
            && (!self.resume || blocking)
            && (!blocking || issue.state == state::NEEDS_ATTENTION && issue.run().is_none() && issue.is_open())
            && self.entries.iter().all(|q| {
                !q.command.is_empty()
                    && !q.by.is_empty()
                    && !q.text.trim().is_empty()
                    && q.answers.iter().all(|a| !a.command.is_empty() && !a.by.is_empty() && !a.text.trim().is_empty())
            })
    }
}

/// One digest for each decision actually printed, keyed by its permanent one-based position.
pub type Decisions = BTreeMap<usize, String>;

impl Issue {
    /// A format 2 or early format 3 extension, even one shaped like a journal, remains opaque without its policy marker.
    pub fn read_questions<E: From<String>>(&mut self, settings: impl FnOnce() -> std::result::Result<bool, E>) -> std::result::Result<(), E> {
        if self.other.contains_key(FIELD) && settings()? {
            let raw = self.other.remove(FIELD).expect("present");
            self.journal = serde_json::from_value::<Journal>(raw)
                .ok()
                .filter(|j| j.valid(self))
                .ok_or_else(|| format!("issue {} has damaged questions. Restore its original record", self.number))?;
        }
        Ok(())
    }

    pub fn questions(&self) -> &[Question] {
        &self.journal.entries
    }

    pub fn question_for(&self, command: &str) -> Option<usize> {
        self.questions().iter().position(|q| q.command == command || q.answers.iter().any(|a| a.command == command)).map(|i| i + 1)
    }

    /// The first that stops the work, counted from 1.
    pub fn blocking_question(&self) -> Option<usize> {
        self.questions().iter().position(|q| q.blocking && q.answers.is_empty()).map(|index| index + 1)
    }

    pub fn decisions(&self) -> Decisions {
        self.questions()
            .iter()
            .enumerate()
            .filter_map(|(i, q)| {
                let a = q.answers.last()?;
                let proof = (&self.id, i + 1, &q.text, q.blocking, &q.by, q.at, q.answers.len(), &a.text, &a.by, a.at);
                let digest = Sha256::digest(serde_json::to_vec(&proof).expect("decision fields"));
                Some((i + 1, format!("{digest:x}")))
            })
            .collect()
    }

    /// The caller records exactly the decisions this text carries, only after it has reached the reader.
    pub fn show_decisions(&self, name: &str, known: Option<&Decisions>, out: &mut String) -> Decisions {
        let mut decisions = self.decisions();
        decisions.retain(|n, digest| known.and_then(|m| m.get(n)) != Some(digest));
        for n in decisions.keys() {
            let q = &self.questions()[*n - 1];
            let a = q.answers.last().expect("decision");
            *out += &format!("\n{name}/Q{n} {} — {} (v{}, {})", q.text, a.text, q.answers.len(), a.by);
        }
        decisions
    }
}

impl Tracker {
    pub fn has_questions(&self) -> bool {
        self.policy.as_ref().is_some_and(|p| p.questions)
    }
}

fn enable(work: &mut Work) -> Rule<()> {
    if work.tracker.has_questions() {
        return Ok(());
    }
    if work.tracker.policy.is_none() {
        return refuse("numbered questions need trk upgrade. Keep using comments or stuck until then");
    };
    for row in work.view.all_issues()? {
        if row.get(FIELD).is_some() {
            let name = row["number"].as_u64().map_or_else(|| "an issue".into(), |n| work.tracker.name(n));
            return refuse(format!("{name} already uses {FIELD}. Preserve and relocate this extension before enabling questions"));
        }
    }
    work.tracker.policy.as_mut().expect("format 3").questions = true;
    Ok(())
}

pub struct Asking<'a> {
    pub text: &'a str,
    pub blocking: bool,
    pub command: &'a str,
    pub run: Option<&'a RunRef>,
    pub waiting: &'a [Waiting],
}

pub struct Receipt {
    pub question: usize,
    pub state: String,
    pub version: usize,
    pub left: Vec<u64>,
}

fn stop(work: &mut Work, number: u64, request: &Asking) -> Rule<Vec<u64>> {
    let name = work.name(number);
    let batch = work.batch_of(number)?;
    let owner = batch.unwrap_or(number);
    let state = work.issue(number)?.state.clone();
    let planned = work.tracker.planned(&state);
    let claim = work.issue(owner)?.run().map(|r| r.id.clone());
    if let Some(id) = claim {
        let Some(run) = request.run.filter(|run| run.issue == owner && run.id == id) else {
            return refuse(format!("only the run holding {} can stop {name}. Use trk ask {name} without --blocking", work.name(owner)));
        };
        if !planned && state != state::IN_PROGRESS {
            return refuse(format!("{name} is in {}. Return it to Todo before asking a blocking question", work.state_name(number)));
        }
        agent::deliver(work, run, request.waiting)?;
        let stopped = agent::stop(work, run, number)?;
        return Ok(if batch.is_some() { stopped } else { Vec::new() });
    }
    if request.run.is_some() {
        return refuse(format!("the claim on {name} changed. Check trk show {name} before asking again"));
    }
    if let Some(batch) = batch {
        return refuse(format!("{name} belongs to {}. Claim the batch or remove this part first", work.name(batch)));
    }
    match state.as_str() {
        state::NEEDS_ATTENTION => {}
        _ if planned => work.move_to(number, state::NEEDS_ATTENTION)?,
        _ => return refuse(format!("{name} is in {}. Return it to Todo before asking a blocking question", work.state_name(number))),
    }
    Ok(Vec::new())
}

pub fn ask(view: &dyn View, context: &Context, number: u64, request: &Asking) -> Result<Decision<Receipt>> {
    decide(view, context, |work| {
        let name = work.name(number);
        let text = request.text.trim();
        if text.is_empty() {
            return refuse("supply the question text");
        }
        // A duplicate is no evidence about progress still held by a previous run (IS-15).
        if let Some(run) = request.run {
            agent::covered(work, run, number)?;
        }
        let issue = work.issue(number)?;
        if !issue.is_open() {
            return refuse(format!("{name} is closed. Reopen it before asking a question"));
        }
        let by = context.by();
        if let Some(i) = issue.questions().iter().position(|q| q.answers.is_empty() && q.by == by && q.blocking == request.blocking && q.text == text) {
            return Ok(Receipt { question: i + 1, state: issue.state.clone(), version: 0, left: Vec::new() });
        }
        let resume = request.blocking && issue.state != state::NEEDS_ATTENTION;
        enable(work)?;
        let left = if request.blocking { stop(work, number, request)? } else { Vec::new() };
        let issue = work.issue(number)?;
        issue.journal.resume |= resume;
        issue.journal.entries.push(Question {
            text: text.into(),
            by,
            at: context.now,
            blocking: request.blocking,
            command: request.command.into(),
            answers: Vec::new(),
        });
        Ok(Receipt { question: issue.questions().len(), state: issue.state.clone(), version: 0, left })
    })
}

pub fn answer_question(
    view: &dyn View,
    context: &Context,
    number: u64,
    position: usize,
    revise: Option<usize>,
    text: &str,
    command: &str,
) -> Result<Decision<Receipt>> {
    decide(view, context, |work| answered(work, number, position, revise, text, command))
}

pub(super) fn answered(work: &mut Work, number: u64, position: usize, revise: Option<usize>, text: &str, command: &str) -> Rule<Receipt> {
    let (name, context) = (work.name(number), work.context);
    let issue = work.issue(number)?;
    let Some(q) = position.checked_sub(1).and_then(|i| issue.questions().get(i)) else {
        return refuse(format!("{name} has no Q{position}. Use trk questions {name} --all"));
    };
    if q.blocking && context.agent.is_some() {
        return refuse(format!("{name}/Q{position} is blocking. A person must answer it"));
    }
    if text.trim().is_empty() {
        return refuse("supply the answer text");
    }
    let current = q.answers.len();
    if current != revise.unwrap_or_default() || revise == Some(0) {
        let Some(answer) = q.answers.last() else {
            return refuse(format!("{name}/Q{position} has no answer. Leave out --revise"));
        };
        let mut shown = issue.decisions();
        shown.retain(|n, _| *n == position);
        return correct(
            format!("{name}/Q{position} {} — {} (v{current}, {}). To change it use --revise {current}", q.text, answer.text, answer.by),
            [Correction::Answers(number, shown)],
        );
    }
    let resume = q.blocking && current == 0 && issue.journal.resume;
    issue.journal.entries[position - 1].answers.push(Answer { text: text.trim().into(), by: context.by(), at: context.now, command: command.into() });
    if resume && issue.blocking_question().is_none() {
        issue.journal.resume = false;
        work.move_to(number, state::TODO)?;
    }
    Ok(Receipt { question: position, version: current + 1, state: work.issue(number)?.state.clone(), left: Vec::new() })
}
