//! What a person sees and decides about, as facts for any kind of screen: `docs/specs/screen.md`.
//!
//! It adds nothing to what the rules say, so a screen and a command cannot differ (UI-01). It holds no words for a screen and knows no terminal, command or storage.

mod figures;
mod text;

use crate::{
    rules::{self, Action, Context, Issue, Mark, Milestone, Possible, Proposed, Queue, Time, ToDecide, Tracker, View, Within},
    storage::Result,
    usage::Tokens,
};
pub use figures::{Day, ENOUGH, Figures, PERIODS, Period, Person, Speed, WEEKS, monday};
pub use rules::Quiet;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
pub use text::{Block, Entry, Span, Style, blocks};

/// Rows in the order in which they are shown, under what they have in common.
#[derive(Clone, Debug)]
pub struct Page {
    pub sections: Vec<Section>,
}

#[derive(Clone, Debug)]
pub struct Section {
    pub by: By,
    pub rows: Vec<Row>,
}

/// What the rows of a section have in common. A project or a period of time is one more kind and nothing else.
#[derive(Clone, Debug, PartialEq)]
pub enum By {
    /// One list, whose order says everything.
    Nothing,
    State(String),
    Sprint(Option<u64>),
    Priority(u8),
    /// None is what belongs to none.
    Milestone(Option<u64>),
    /// By its key.
    Label(Option<String>),
    Assignee(Option<String>),
    Parent(Option<u64>),
    /// What waits for a person.
    Waiting,
    /// What agents and others work on.
    Worked,
    /// Closed a short time ago.
    Closed,
    /// How far documents are, in their own words.
    Status(String),
    /// Where documents are.
    Folder(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Split {
    State,
    Sprint,
    /// By priority, and within each in the order that people have given it.
    Priority,
}

#[derive(Clone, Debug)]
pub struct Row {
    /// The key of the tracker, because a number says nothing without it.
    pub tracker: String,
    pub issue: Issue,
    /// What a person has to decide here, if the page is about that.
    pub asks: Option<ToDecide>,
    pub claim: Option<Claim>,
    /// The open issues directly before and behind it.
    pub waits_for: Vec<u64>,
    pub blocks: Vec<u64>,
    /// The column in a drawing: 1 waits for nothing. None if it is closed or waits for itself.
    pub step: Option<usize>,
    /// How many open issues wait for it, also through others.
    pub behind: usize,
    /// Of its points, also the common ones: how many are done, and all.
    pub points: (usize, usize),
    /// Of its parts, without canceled ones.
    pub parts: (usize, usize),
    /// Without an answer.
    pub questions: usize,
    pub can: Possible,
}

impl Row {
    pub fn may(&self, action: Action) -> bool {
        self.can.get(&action).is_some_and(std::result::Result::is_ok)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Claim {
    pub member: String,
    pub agent: Option<String>,
    pub machine: String,
    pub since: Time,
    pub deadline: Option<Time>,
    /// The first point of its plan that is not done, how many are done and how many there are.
    pub doing: Option<(String, usize, usize)>,
    pub next: String,
    pub note: Option<String>,
    /// When something was stored last. Notes that wait on the machine of the agent are not in it.
    pub last: Time,
    /// Notes that only this computer has.
    pub unsent: usize,
    /// As the program has reported them that has started the agent. None if it has not.
    pub tokens: Option<Tokens>,
    pub quiet: Option<Quiet>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Relation {
    PartOf,
    Part,
    WaitsFor,
    Blocks,
    Related,
    DuplicateOf,
    Duplicate,
}

/// An issue that another one has to do with.
#[derive(Clone, Debug)]
pub struct Related {
    pub relation: Relation,
    pub number: u64,
    /// None for an issue that does not exist.
    pub issue: Option<Issue>,
    /// 0 is a relation of the issue itself. A part of a part has 1, and so has what has to be done before something it waits for.
    pub depth: usize,
    /// How many of its own parts are done, and how many it has.
    pub parts: (usize, usize),
}

/// Everything about one issue that is not in its record.
#[derive(Clone, Debug)]
pub struct Detail {
    pub row: Row,
    pub description: Vec<Block>,
    /// In both directions, also to closed ones. What it waits for and its parts are trees, each issue once and below the one that leads to it.
    pub relations: Vec<Related>,
    /// What can be claimed as soon as it is done.
    pub unlocks: Vec<u64>,
    /// Its own "done when" points and the common ones that apply to it.
    pub points: Vec<Point>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub mark: Mark,
    pub text: String,
    pub done: bool,
    /// Who has confirmed it and when. None if nobody has, or if it came in like this.
    pub by: Option<(String, Time)>,
    /// Why it does not apply.
    pub exempt: Option<String>,
}

/// The points of an issue and the common ones that apply to it, others if it is a part of a batch.
pub fn points(tracker: &Tracker, issue: &Issue, part: bool) -> Vec<Point> {
    let own = issue.criteria.iter().enumerate().map(|(index, point)| Point {
        mark: Mark::Own(index + 1),
        text: point.text.clone(),
        done: point.done,
        by: rules::confirmed(issue, point).filter(|_| point.done),
        exempt: None,
    });
    let common = tracker.common_for(issue, part).map(|point| {
        let confirmed = issue.confirmed.get(&point.name());
        Point {
            mark: Mark::Common(point.number),
            text: point.text.clone(),
            done: confirmed.is_some(),
            by: confirmed.map(|by| (by.by.clone(), by.at)),
            exempt: confirmed.and_then(|by| by.exempt.clone()),
        }
    });
    own.chain(common).collect()
}

/// A commit of the project that names an issue. It is evidence and changes nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub day: String,
    pub subject: String,
    pub reverted_by: Option<String>,
    /// Its repository, if several on this computer have the same tracker.
    pub repository: Option<String>,
    /// Nobody can read it on another computer yet.
    pub unpushed: bool,
}

#[derive(Clone, Debug)]
pub struct Progress {
    pub milestone: Milestone,
    pub done: usize,
    pub all: usize,
    /// What is still open in it, in the order in which it is given out.
    pub open: Vec<Row>,
    /// Who has asked a person to close it.
    pub proposed: Option<rules::Event>,
}

/// One state of the tracker as a member sees it. Everything asked of it fits together.
pub struct Desk<'a> {
    view: &'a dyn View,
    context: &'a Context,
    pub tracker: Tracker,
    issues: BTreeMap<u64, Issue>,
    order: rules::Order,
    blocks: BTreeMap<u64, Vec<u64>>,
    /// How many parts of each issue are done, and all.
    parts: BTreeMap<u64, (usize, usize)>,
    /// How many notes on each claim still wait on this computer. Whoever opens the desk fills it.
    pub unsent: BTreeMap<u64, usize>,
}

impl Detail {
    /// The finished issues that this open one has waited for. Their code has to be there.
    pub fn delivered(&self) -> impl Iterator<Item = &Issue> {
        let blockers = self.relations.iter().filter(|one| self.row.issue.is_open() && one.relation == Relation::WaitsFor && one.depth == 0);
        blockers.filter_map(|one| one.issue.as_ref()).filter(|other| other.is_completed())
    }
}

impl<'a> Desk<'a> {
    pub fn new(view: &'a dyn View, context: &'a Context, tracker: Tracker, issues: Vec<Issue>, queue: Option<&Queue>) -> Result<Self> {
        let open: BTreeSet<u64> = issues.iter().filter(|issue| issue.is_open()).map(|issue| issue.number).collect();
        let order = rules::order(view, context, &open, queue)?;
        let mut blocks: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
        for (number, step) in &order.steps {
            for before in &step.after {
                blocks.entry(*before).or_default().push(*number);
            }
        }
        let mut parts: BTreeMap<u64, (usize, usize)> = BTreeMap::new();
        for issue in issues.iter().filter(|issue| issue.is_open() || issue.is_completed()) {
            if let Some(parent) = issue.parent {
                let (done, all) = parts.entry(parent).or_default();
                (*done, *all) = (*done + usize::from(issue.is_completed()), *all + 1);
            }
        }
        Ok(Self {
            view,
            context,
            tracker,
            parts,
            issues: issues.into_iter().map(|issue| (issue.number, issue)).collect(),
            order,
            blocks,
            unsent: BTreeMap::new(),
        })
    }

    pub fn all(&self) -> impl Iterator<Item = &Issue> {
        self.issues.values()
    }

    /// What the next claim takes, if anything can be claimed.
    pub fn next(&self) -> Option<u64> {
        self.order.next
    }

    /// What waits for a person, as `trk status --problems` lists it.
    pub fn decisions(&self, proposed: &[Proposed]) -> Result<Page> {
        let asked = rules::to_decide(self.view, self.context, proposed, |_| true)?;
        let mut rows = self.rows(asked.iter().map(|item| item.issue))?;
        for (row, item) in rows.iter_mut().zip(asked) {
            row.asks = Some(item);
        }
        Ok(Page { sections: vec![Section { by: By::Nothing, rows }] })
    }

    /// Who works on what. Quiet is what has stored nothing after `since`.
    pub fn claims(&self, since: Time) -> Result<Page> {
        let mut held: Vec<Issue> = self.issues.values().filter(|issue| issue.is_open() && issue.run().is_some()).cloned().collect();
        rules::by_state(&self.tracker, &mut held);
        let quiet = rules::quiet_claims(self.view, self.context, since)?;
        let mut rows = self.rows(held.iter().map(|issue| issue.number))?;
        for row in &mut rows {
            if let Some(claim) = &mut row.claim {
                claim.quiet = quiet.get(&row.issue.number).copied();
            }
        }
        Ok(Page { sections: vec![Section { by: By::Nothing, rows }] })
    }

    /// The chosen issues in the order of `trk ls`, or by step in that of `trk ls --steps`.
    pub fn issues(&self, chosen: impl Fn(&Issue) -> bool, split: Split) -> Result<Page> {
        let mut found: Vec<Issue> = self.issues.values().filter(|issue| chosen(issue)).cloned().collect();
        rules::by_state(&self.tracker, &mut found);
        let sprint = |issue: &Issue| self.tracker.sprint_of(issue, self.context.now).map(|sprint| sprint.number);
        match split {
            // What nobody has planned yet comes after all that is, and only what is closed after that.
            Split::State => found.sort_by_key(|issue| (!issue.is_open(), issue.state == rules::state::BACKLOG)),
            // Those without one come last.
            Split::Sprint => found.sort_by_key(|issue| sprint(issue).unwrap_or(u64::MAX)),
            Split::Priority => {
                found.retain(Issue::is_open);
                found.sort_by_key(|issue| (issue.priority.wrapping_sub(1), rules::placed(issue, Within::Priority)));
            }
        }
        let mut sections: Vec<Section> = Vec::new();
        for row in self.rows(found.iter().map(|issue| issue.number))? {
            let by = match split {
                Split::State => By::State(row.issue.state.clone()),
                Split::Sprint => By::Sprint(sprint(&row.issue)),
                Split::Priority => By::Priority(row.issue.priority),
            };
            match sections.last_mut().filter(|section| section.by == by) {
                Some(section) => section.rows.push(row),
                None => sections.push(Section { by, rows: vec![row] }),
            }
        }
        if split == Split::State {
            sections.iter_mut().for_each(|section| section.rows = families(std::mem::take(&mut section.rows)));
        }
        Ok(Page { sections })
    }

    /// What was closed after that, the last one first.
    pub fn closed(&self, since: Time) -> Result<Section> {
        let at = |issue: &Issue| issue.completed.or(issue.canceled);
        let mut found: Vec<(Time, u64)> = self.issues.values().filter_map(|issue| Some((at(issue).filter(|at| *at > since)?, issue.number))).collect();
        found.sort_unstable_by(|one, other| other.cmp(one));
        Ok(Section { by: By::Closed, rows: self.rows(found.into_iter().map(|(_, number)| number))? })
    }

    /// The milestones in their order, with the same numbers as `trk milestone`.
    pub fn milestones(&self) -> Result<Vec<Progress>> {
        let all: Vec<Issue> = self.issues.values().cloned().collect();
        let mut open: Vec<Issue> = all.iter().filter(|issue| issue.is_open() && issue.milestone.is_some()).cloned().collect();
        rules::by_turn(&self.tracker, &self.order, &mut open);
        let rows = self.rows(open.iter().map(|issue| issue.number))?;
        let of = |milestone: &Milestone| {
            let (done, count) = rules::milestone_progress(&self.tracker, &all, milestone.number);
            let open = rows.iter().filter(|row| row.issue.milestone == Some(milestone.number)).cloned().collect();
            let proposed = milestone.proposed(&all).cloned();
            Progress { milestone: milestone.clone(), done, all: count, open, proposed }
        };
        Ok(self.tracker.milestones.iter().filter(|milestone| milestone.is_listed()).map(of).collect())
    }

    /// The open issues in no milestone, in the order of those in one.
    pub fn loose(&self) -> Result<Vec<Row>> {
        let mut open: Vec<Issue> = self.issues.values().filter(|issue| issue.is_open() && issue.milestone.is_none()).cloned().collect();
        rules::by_turn(&self.tracker, &self.order, &mut open);
        self.rows(open.iter().map(|issue| issue.number))
    }

    /// None if there is no such issue.
    pub fn issue(&self, number: u64) -> Result<Option<Detail>> {
        let Some(row) = self.rows([number])?.pop() else { return Ok(None) };
        let issue = &row.issue;
        let mut relations: Vec<(Relation, u64)> = Vec::new();
        relations.extend(issue.parent.map(|n| (Relation::PartOf, n)));
        relations.extend(issue.blocked_by.iter().map(|n| (Relation::WaitsFor, *n)));
        relations.extend(issue.related.iter().map(|n| (Relation::Related, *n)));
        relations.extend(issue.duplicate_of.map(|n| (Relation::DuplicateOf, n)));
        for other in self.issues.values() {
            let from = [
                (other.parent == Some(number), Relation::Part),
                (other.blocked_by.contains(&number), Relation::Blocks),
                (other.duplicate_of == Some(number), Relation::Duplicate),
            ];
            relations.extend(from.into_iter().filter(|(is, _)| *is).map(|(_, relation)| (relation, other.number)));
        }
        relations.sort_unstable();
        let relations = self.trees(number, &relations);
        let unlocks = rules::impact(self.view, self.context, number, usize::MAX)?.unlocks;
        let points = self.points(issue);
        Ok(Some(Detail { description: blocks(&issue.description), relations, unlocks, points, row }))
    }

    /// The relations of an issue, each part with its parts and each blocker with what that waits for.
    fn trees(&self, from: u64, direct: &[(Relation, u64)]) -> Vec<Related> {
        // What is a relation of the issue itself stands there and not further below.
        let mut seen: BTreeSet<(Relation, u64)> = direct.iter().copied().collect();
        let mut found = Vec::new();
        let mut next: Vec<(Relation, u64, usize)> = direct.iter().rev().map(|(relation, number)| (*relation, *number, 0)).collect();
        while let Some((relation, number, depth)) = next.pop() {
            let issue = self.issues.get(&number).cloned();
            let further: Vec<u64> = match (relation, &issue) {
                // What was before a finished one matters no longer.
                (Relation::WaitsFor, Some(issue)) if issue.is_open() => issue.blocked_by.iter().copied().collect(),
                (Relation::Part, _) => self.issues.values().filter(|other| other.parent == Some(number)).map(|other| other.number).collect(),
                _ => Vec::new(),
            };
            let further = further.into_iter().filter(|other| *other != from && seen.insert((relation, *other))).collect::<Vec<_>>();
            next.extend(further.into_iter().rev().map(|other| (relation, other, depth + 1)));
            found.push(Related { relation, number, issue, depth, parts: self.parts.get(&number).copied().unwrap_or_default() });
        }
        found
    }

    fn points(&self, issue: &Issue) -> Vec<Point> {
        points(&self.tracker, issue, issue.parent.and_then(|parent| self.issues.get(&parent)).is_some_and(|parent| parent.batch))
    }

    /// One row for each number, so an issue that is asked for twice has two.
    pub fn rows(&self, numbers: impl IntoIterator<Item = u64>) -> Result<Vec<Row>> {
        let known: Vec<&Issue> = numbers.into_iter().filter_map(|number| self.issues.get(&number)).collect();
        let can = rules::possible(self.view, self.context, &known.iter().map(|issue| issue.number).collect())?;
        let row = |issue: &&Issue| {
            let step = self.order.steps.get(&issue.number);
            let points = self.points(issue);
            Row {
                tracker: self.tracker.key.clone(),
                issue: (*issue).clone(),
                asks: None,
                claim: claim(issue).map(|claim| Claim { unsent: self.unsent.get(&issue.number).copied().unwrap_or_default(), ..claim }),
                waits_for: step.map(|step| step.after.clone()).unwrap_or_default(),
                blocks: self.blocks.get(&issue.number).cloned().unwrap_or_default(),
                step: step.and_then(|step| step.step),
                behind: step.map_or(0, |step| step.behind),
                points: (points.iter().filter(|point| point.done).count(), points.len()),
                parts: self.parts.get(&issue.number).copied().unwrap_or_default(),
                questions: issue.questions().iter().filter(|question| question.answers.is_empty()).count(),
                can: can.get(&issue.number).cloned().unwrap_or_default(),
            }
        };
        Ok(known.iter().map(row).collect())
    }
}

/// Parts directly after their parent, where the first one of them was. So nothing urgent sinks because of its parent.
fn families(rows: Vec<Row>) -> Vec<Row> {
    let parents: BTreeMap<u64, Option<u64>> = rows.iter().map(|row| (row.issue.number, row.issue.parent)).collect();
    let above = |number: u64| parents[&number].filter(|parent| parents.contains_key(parent));
    // No issue is its own parent over others, which the rules refuse.
    let mut below: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    let (mut firsts, mut seen) = (Vec::new(), BTreeSet::new());
    for row in &rows {
        let mut number = row.issue.number;
        while seen.insert(number) {
            match above(number) {
                Some(parent) => below.entry(parent).or_default().push(number),
                None => firsts.push(number),
            }
            number = above(number).unwrap_or(number);
        }
    }
    let mut known: BTreeMap<u64, Row> = rows.into_iter().map(|row| (row.issue.number, row)).collect();
    let (mut found, mut next) = (Vec::new(), firsts.into_iter().rev().collect::<Vec<_>>());
    while let Some(number) = next.pop() {
        found.extend(known.remove(&number));
        next.extend(below.remove(&number).into_iter().flatten().rev());
    }
    found
}

fn claim(issue: &Issue) -> Option<Claim> {
    let run = issue.run()?;
    let plan = &issue.progress.plan;
    let done = plan.iter().filter(|point| point.done).count();
    Some(Claim {
        member: run.member.clone(),
        agent: run.agent.clone(),
        machine: run.machine.clone(),
        since: run.started,
        deadline: run.deadline,
        doing: plan.iter().find(|point| !point.done).map(|point| (point.text.clone(), done, plan.len())),
        next: issue.progress.next.clone(),
        note: issue.progress.notes.last().cloned(),
        tokens: run.other.get("tokens").and_then(|tokens| Tokens::deserialize(tokens).ok()),
        last: issue.updated,
        unsent: 0,
        quiet: None,
    })
}
