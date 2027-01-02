//! Why something cannot be done with an issue, as data. A screen has other words and other space than a command, but the same reason (UI-01).
use super::{Actor, Context, Issue, Rule, Time, Tracker, View, agent, common::Mark, overview::observe, people::open_points, records::state, work::Work};
use crate::storage::Result;
use std::collections::{BTreeMap, BTreeSet};

/// Issues are given by number, states by key.
#[derive(Clone, Debug, PartialEq)]
pub enum Obstacle {
    Held {
        member: String,
        machine: String,
        since: Time,
    },
    /// The first blocking question without an answer, counted from 1.
    Question(usize),
    PartOf(u64),
    /// It is in this state, where nothing is claimed.
    NotPlanned(String),
    Assigned(String),
    /// It waits for this time, and why if somebody has said so.
    Until(Time, Option<String>),
    Blocked(Vec<u64>),
    /// This part of the batch waits for something outside.
    PartBlocked {
        part: u64,
        by: Vec<u64>,
    },
    /// Only its open sub-issues can be claimed, and of those the second ones now.
    HasParts(Vec<u64>, Vec<u64>),
}

impl Obstacle {
    /// The open issues that have to be closed first. None if it is held up by something else.
    pub fn issues(&self) -> &[u64] {
        match self {
            Self::Blocked(issues) | Self::PartBlocked { by: issues, .. } | Self::HasParts(issues, _) => issues,
            _ => &[],
        }
    }

    /// What an issue would be that was not created. It has no number, so there is no command for it (CL-82).
    pub(super) fn of_new(&self, tracker: &Tracker) -> String {
        let names = |numbers: &[u64]| numbers.iter().map(|n| tracker.name(*n)).collect::<Vec<_>>().join(", ");
        match self {
            Self::PartOf(batch) => format!("part of batch {}", tracker.name(*batch)),
            Self::NotPlanned(state) => format!("in {}", tracker.state_name(state)),
            Self::Assigned(other) => format!("assigned to {other}"),
            Self::Until(time, _) => format!("put off until {time}"),
            Self::Blocked(by) | Self::PartBlocked { by, .. } => format!("blocked by {}", names(by)),
            Self::HasParts(..) => "only the parent of its sub-issues".into(),
            Self::Held { member, .. } => format!("held by {member}"),
            Self::Question(_) => "waiting for an answer".into(),
        }
    }

    /// The words of the commands. Longer lists than `limit` are only counted.
    pub fn text(&self, tracker: &Tracker, number: u64, limit: usize) -> String {
        let name = tracker.name(number);
        let names = |numbers: &[u64]| {
            if numbers.len() > limit {
                return format!("{0} issues (use --limit {0})", numbers.len());
            }
            numbers.iter().map(|n| tracker.name(*n)).collect::<Vec<_>>().join(", ")
        };
        match self {
            Self::Held { member, machine, since } => format!("{name} is held by {member} on {machine} since {since}. trk next claims another"),
            Self::Question(n) => format!("{name}/Q{n} is blocking. Ask a person to use trk answer {name} --question Q{n} \"answer\""),
            Self::PartOf(batch) => format!("{name} is part of batch {0}. Claim the batch: trk next {0}", tracker.name(*batch)),
            // Whoever has settled it may have done so without a word here, for example an upload.
            Self::NotPlanned(now) if now == state::NEEDS_ATTENTION => format!(
                "{name} is in {} and waits for a person. Once that is settled: trk set {name} --state {} && trk next {name}",
                tracker.state_name(now),
                state::TODO
            ),
            Self::NotPlanned(now) if now == state::BACKLOG => format!(
                "{name} is in {}, for later. If a person asks for it now: trk set {name} --state {} && trk next {name}",
                tracker.state_name(now),
                state::TODO
            ),
            Self::NotPlanned(now) => format!("{name} is in {}. Only issues in {} can be claimed", tracker.state_name(now), tracker.state_name(state::TODO)),
            Self::Assigned(other) => format!("{name} is assigned to {other}. trk next claims another"),
            Self::Until(time, why) => {
                let why = why.as_ref().map(|why| format!(": {why}")).unwrap_or_default();
                format!("{name} waits until {time}{why}. trk next claims another. If it is over already: trk set {name} --snooze none && trk next {name}")
            }
            Self::Blocked(by) => format!("{name} is blocked by {}. trk next claims another", names(by)),
            Self::PartBlocked { part, by } => format!("{} in batch {name} is blocked by {}", tracker.name(*part), names(by)),
            Self::HasParts(parts, free) if free.is_empty() => {
                format!("{name} is only the parent of its sub-issues, and none of the open ones can be claimed now: {}", names(parts))
            }
            Self::HasParts(_, free) => format!("{name} is only the parent of its sub-issues. Claim one of {}", names(free)),
        }
    }
}

/// What a person can want to do with an issue. Everything else, such as another priority, is always possible.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Action {
    Claim,
    /// A question, or work that has stopped.
    Answer,
    Accept,
    SendBack,
    /// Into another state, by hand.
    Move,
    /// End the claim of somebody.
    Release,
}

impl Action {
    pub const ALL: [Self; 6] = [Self::Claim, Self::Answer, Self::Accept, Self::SendBack, Self::Move, Self::Release];
}

/// For each issue its points that nobody has confirmed.
pub type OpenPoints = Vec<(u64, Vec<(Mark, String)>)>;

#[derive(Clone, Debug, PartialEq)]
pub enum Reason {
    Obstacle(Obstacle),
    /// Also those of the parts that would be accepted with it.
    OpenPoints(OpenPoints),
    /// Nobody has handed anything over that could be accepted or sent back.
    NotFinished,
    NothingAsked,
    NotClaimed,
}

pub type Possible = BTreeMap<Action, std::result::Result<(), Reason>>;

/// What can be done with each of these issues now, and why not.
pub fn possible(view: &dyn View, context: &Context, numbers: &BTreeSet<u64>) -> Result<BTreeMap<u64, Possible>> {
    observe(view, context, |work| {
        let mut found = BTreeMap::new();
        for number in numbers {
            let mut possible = Possible::new();
            for action in Action::ALL {
                possible.insert(action, reason(work, *number, action)?.map_or(Ok(()), Err));
            }
            found.insert(*number, possible);
        }
        Ok(found)
    })
}

fn reason(work: &mut Work, number: u64, action: Action) -> Rule<Option<Reason>> {
    let issue = work.issue(number)?.clone();
    let question = issue.blocking_question().map(Obstacle::Question);
    // The parts of a batch are held with it.
    let holder = work.batch_of(number)?.unwrap_or(number);
    let held = held(work.issue(holder)?);
    // A project can have further states in which a person looks at finished work. What has just arrived is in none of them.
    let decides = issue.is_open() && work.actor(number) == Actor::Person && !work.tracker.is_queue(&issue.state) && issue.state != state::NEEDS_ATTENTION;
    let obstacle = |found: Option<Obstacle>| found.map(Reason::Obstacle);
    Ok(match action {
        Action::Claim => obstacle(agent::obstacle(work, number)?),
        Action::Answer => {
            let asked = issue.questions().iter().any(|question| question.answers.is_empty());
            (!asked && issue.state != state::NEEDS_ATTENTION).then_some(Reason::NothingAsked)
        }
        Action::Accept | Action::SendBack if !decides => Some(Reason::NotFinished),
        Action::SendBack => obstacle(held.or(question)),
        Action::Accept => match obstacle(held.or(question)) {
            None => Some(open_points(work, number)?).filter(|open| !open.is_empty()).map(Reason::OpenPoints),
            found => found,
        },
        Action::Move => obstacle(held.or(question)),
        Action::Release if holder != number => obstacle(Some(Obstacle::PartOf(holder))),
        Action::Release => held.is_none().then_some(Reason::NotClaimed),
    })
}

pub(super) fn held(issue: &Issue) -> Option<Obstacle> {
    issue.run().map(|run| Obstacle::Held { member: run.member.clone(), machine: run.machine.clone(), since: run.started })
}
