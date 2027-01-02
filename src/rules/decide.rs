//! What waits for a person: work, questions and proposed documents, `docs/specs/mine.md#what-waits-for-a-person` (WT-01, WT-02).
use super::{Context, Issue, Rule, Time, Tracker, View, entered, overview::observe, records::state, steps, work::Work};
use crate::storage::Result;
use serde::Serialize;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

/// A document that came from an answer and says of itself that it is only proposed. The files are in the checkout, so the caller looks.
#[derive(Clone, Debug)]
pub struct Proposed {
    pub issue: u64,
    pub question: usize,
    pub path: String,
    /// When the answer was given.
    pub at: Time,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub issue: u64,
    /// What to decide about: `PAY-7`, `PAY-7/Q2` or the path of a document.
    pub name: String,
    pub text: String,
    pub kind: Kind,
    pub seconds: Option<u64>,
    /// How many open issues wait for the decision, also through others.
    pub waiting: usize,
    /// The question it is about, or the one whose answer became the document. Counted from 1.
    pub question: Option<usize>,
    /// How many of its points nobody has confirmed, and how many it has.
    pub open_points: (usize, usize),
    /// Whoever reviews it has nothing to go by.
    pub without_summary: bool,
    /// The key of its state.
    pub state: String,
    /// Worth calling this member for: somebody else or an agent has caused it, and it is about work of this member or of nobody. The list has
    /// everything all the same, because a question has no addressee.
    pub calls: bool,
}

impl Item {
    /// The words of the commands for why it is in the list and what depends on it.
    pub(super) fn detail(&self, tracker: &Tracker) -> String {
        let mut parts = Vec::new();
        match (self.kind, self.question) {
            (Kind::Document, question) => parts.push(format!("Proposed, from {}/Q{}", tracker.name(self.issue), question.unwrap_or_default())),
            (Kind::Told, _) => parts.push("your answer as an agent has recorded it".into()),
            (Kind::Stopped, Some(_)) => parts.push("stops the work".into()),
            (_, Some(_)) => {}
            _ => parts.push(tracker.state_name(&self.state).to_owned()),
        }
        if let (open @ 1.., all) = self.open_points {
            parts.push(format!("{open} of {all} points open"));
        }
        if self.without_summary {
            parts.push("without a summary".into());
        }
        match self.waiting {
            0 => {}
            1 => parts.push("1 issue waits".into()),
            n => parts.push(format!("{n} issues wait")),
        }
        parts.join(", ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Nothing goes on without an answer.
    Stopped,
    /// The agent goes on in the meantime.
    Question,
    Review,
    Document,
    /// An agent has recorded what this member said, who has not confirmed it yet.
    Told,
    Other,
}

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Totals {
    pub stopped: usize,
    pub questions: usize,
    pub reviews: usize,
    pub documents: usize,
    pub answers: usize,
    pub milestones: usize,
    pub other: usize,
}

impl Totals {
    pub fn all(&self) -> usize {
        self.stopped + self.questions + self.reviews + self.documents + self.answers + self.milestones + self.other
    }

    pub fn of(items: &[Item]) -> Self {
        let mut totals = Self::default();
        for item in items {
            *match item.kind {
                Kind::Stopped => &mut totals.stopped,
                Kind::Question => &mut totals.questions,
                Kind::Review => &mut totals.reviews,
                Kind::Document => &mut totals.documents,
                Kind::Told => &mut totals.answers,
                Kind::Other => &mut totals.other,
            } += 1;
        }
        totals
    }
}

pub fn to_decide(view: &dyn View, context: &Context, proposed: &[Proposed], wanted: impl Fn(&Issue) -> bool) -> Result<Vec<Item>> {
    observe(view, context, |work| items(work, proposed, &wanted))
}

/// Whether its assignee, its lead or whoever has worked on it last is this member, or nobody is known.
fn concerns(issue: &Issue, member: &str) -> bool {
    let people = [issue.assignee.as_deref(), issue.lead.as_deref(), issue.runs.last().map(|run| run.member.as_str())];
    let mut people = people.into_iter().flatten().peekable();
    people.peek().is_none() || people.any(|name| name == member)
}

pub(super) fn first_line(text: &str) -> String {
    text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default().trim().chars().take(100).collect()
}

/// An agent acts under the name of its member with its own behind it.
fn moved_by(issue: &Issue) -> Option<&String> {
    issue.history.iter().rfind(|event| event.field == "state" || event.field == "created").map(|event| &event.by)
}

/// Stopped work first, then what most open issues wait for, then the longest waiting. What somebody has put off is left out until its time.
pub(super) fn items(work: &mut Work, proposed: &[Proposed], wanted: &dyn Fn(&Issue) -> bool) -> Rule<Vec<Item>> {
    let now = work.context.now;
    let ago = |at: Time| now.0.saturating_sub(at.0);
    let open: BTreeMap<u64, Issue> = work.open()?.iter().filter(|(_, issue)| wanted(issue)).map(|(number, issue)| (*number, (*issue).clone())).collect();
    let mut items = Vec::new();
    for (number, issue) in &open {
        if issue.snoozed.is_some_and(|until| until > now) {
            continue;
        }
        let name = work.name(*number);
        let mut asked = false;
        for (index, question) in issue.questions().iter().enumerate().filter(|(_, question)| question.answers.is_empty()) {
            asked |= question.blocking;
            // Nobody has to decide what they have asked themselves. It is for whoever works on the issue next.
            if !question.blocking && work.context.agent.is_none() && question.by == work.context.member {
                continue;
            }
            let kind = if question.blocking { Kind::Stopped } else { Kind::Question };
            items.push(Item {
                issue: *number,
                name: format!("{name}/Q{}", index + 1),
                text: first_line(&question.text),
                kind,
                seconds: Some(ago(question.at)),
                waiting: 0,
                question: Some(index + 1),
                open_points: (0, 0),
                without_summary: false,
                state: issue.state.clone(),
                calls: question.by != work.context.member && concerns(issue, &work.context.member),
            });
        }
        // Only whoever said it knows whether it is right.
        for (index, question) in issue.questions().iter().enumerate() {
            let Some((_, answer)) = question.unconfirmed().filter(|(_, answer)| answer.told().is_some_and(|(member, _)| member == work.context.member)) else {
                continue;
            };
            items.push(Item {
                issue: *number,
                name: format!("{name}/Q{}", index + 1),
                text: format!("{} — {}", first_line(&question.text), first_line(&answer.text)),
                kind: Kind::Told,
                seconds: Some(ago(answer.at)),
                waiting: 0,
                question: Some(index + 1),
                open_points: (0, 0),
                without_summary: false,
                state: issue.state.clone(),
                // They have just said it themselves.
                calls: false,
            });
        }
        // The question that has stopped it stands for it.
        if !work.waits_for_person(*number) || asked && issue.state == state::NEEDS_ATTENTION {
            continue;
        }
        let kind = match issue.state.as_str() {
            state::NEEDS_ATTENTION => Kind::Stopped,
            state::REVIEW => Kind::Review,
            _ => Kind::Other,
        };
        items.push(Item {
            issue: *number,
            name,
            text: issue.title.clone(),
            kind,
            seconds: entered(issue).map(ago),
            waiting: 0,
            question: None,
            open_points: (issue.criteria.iter().filter(|point| !point.done).count(), issue.criteria.len()),
            without_summary: kind == Kind::Review && issue.comments.is_empty() && issue.links.is_empty(),
            state: issue.state.clone(),
            calls: moved_by(issue) != Some(&work.context.member) && concerns(issue, &work.context.member),
        });
    }
    // Several issues can have led to one document. It is there as long as one of them is wanted.
    let mut seen = BTreeSet::new();
    for document in proposed {
        let issue = work.issue(document.issue)?;
        if !wanted(issue) || issue.snoozed.is_some_and(|until| until > now) || !seen.insert(&document.path) {
            continue;
        }
        items.push(Item {
            issue: document.issue,
            name: document.path.clone(),
            text: issue.title.clone(),
            kind: Kind::Document,
            seconds: Some(ago(document.at)),
            waiting: 0,
            question: Some(document.question),
            open_points: (0, 0),
            without_summary: false,
            state: issue.state.clone(),
            // It came from the answer of a person.
            calls: false,
        });
    }
    if items.is_empty() {
        return Ok(items);
    }
    let behind = steps::behind(work)?;
    // Work does not wait for a document or a confirmation. It went on with the answer.
    for item in items.iter_mut().filter(|item| !matches!(item.kind, Kind::Document | Kind::Told)) {
        item.waiting = behind.get(&item.issue).copied().unwrap_or_default();
    }
    items.sort_by_key(|item| (item.kind != Kind::Stopped, Reverse(item.waiting), Reverse(item.seconds), item.issue));
    Ok(items)
}
