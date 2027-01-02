//! What has just arrived, in the lowest line of the frame for a few seconds (UI-65). It answers no key, so it changes nothing else: errors and
//! answers stay in the last line until the next key.
use super::{App, Shown};
use crate::rules::{Issue, Time, is_from};
use std::{
    cmp::Reverse,
    collections::BTreeMap,
    time::{Duration, Instant},
};

const SEEN: Duration = Duration::from_secs(5);

/// The first one is shown first. Of each there is one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Topic {
    Connection,
    Program,
    Changes,
}

/// One sentence, about an issue or milestone by its name. What matters most has the lowest rank.
#[derive(Clone, Debug)]
struct Part {
    rank: u8,
    at: Time,
    about: String,
    words: String,
}

#[derive(Clone, Debug, Default)]
pub struct Notices {
    waiting: BTreeMap<Topic, Vec<Part>>,
    /// Whether the first one was drawn. Its time begins then, and not while nobody is there.
    pub is_drawn: bool,
    until: Option<Instant>,
}

impl Notices {
    /// Of the one that is to be seen now, the most important first.
    pub fn now(&self) -> Vec<&str> {
        self.waiting.values().next().map(|parts| parts.iter().map(|part| part.words.as_str()).collect()).unwrap_or_default()
    }

    pub(super) fn say(&mut self, topic: Topic, words: &str) {
        self.add(topic, vec![Part { rank: 0, at: Time(0), about: String::new(), words: words.into() }]);
    }

    /// What is newer about the same takes the place of the older.
    fn add(&mut self, topic: Topic, new: Vec<Part>) {
        if new.is_empty() {
            return;
        }
        let parts = self.waiting.entry(topic).or_default();
        parts.retain(|old| new.iter().all(|new| new.about != old.about));
        parts.extend(new);
        parts.sort_by_key(|part| (part.rank, Reverse(part.at)));
        if self.waiting.keys().next() == Some(&topic) {
            (self.is_drawn, self.until) = (false, None);
        }
    }
}

impl App {
    /// Whether the time of a notice is over, so that the screen has to be drawn without it.
    pub fn notice_ends(&mut self, now: Instant) -> bool {
        let notices = &mut self.notices;
        if !notices.is_drawn || self.unused {
            return false;
        }
        let ends = now >= *notices.until.get_or_insert(now + SEEN);
        if ends {
            notices.waiting.pop_first();
            (notices.is_drawn, notices.until) = (false, None);
        }
        ends
    }

    /// Compares what was shown with what is shown now. What the bell has named is not said twice.
    pub(super) fn notice_changes(&mut self, before: &Shown, called: &[String]) {
        let Some(shown) = &self.shown else { return };
        let mut parts = changes(before, shown);
        parts.retain(|part| !called.iter().any(|name| name.split('/').next() == Some(&part.about)));
        self.notices.add(Topic::Changes, parts);
    }
}

fn issues(shown: &Shown) -> BTreeMap<u64, &Issue> {
    [&shown.work, &shown.backlog]
        .into_iter()
        .flat_map(|page| &page.sections)
        .flat_map(|section| &section.rows)
        .map(|row| (row.issue.number, &row.issue))
        .collect()
}

/// What others and agents have done since then. What this person has done themselves is confirmed elsewhere.
fn changes(before: &Shown, now: &Shown) -> Vec<Part> {
    let old = issues(before);
    let goals = now.milestones.iter().map(|progress| &progress.milestone).filter_map(|goal| {
        let known = before.milestones.iter().map(|progress| &progress.milestone).find(|old| old.number == goal.number);
        let event = goal.history.iter().skip(known.map_or(0, |old| old.history.len())).rfind(|event| event.by != now.member)?;
        let what = if known.is_none() { " is new" } else { "" };
        Some(Part { rank: 3, at: event.at, about: goal.name(), words: format!("{}: {}{what}", who(&event.by, &now.member), goal.name()) })
    });
    issues(now).into_iter().filter_map(|(number, issue)| change(old.get(&number).copied(), issue, before, now)).chain(goals).collect()
}

/// The most important change of one issue, and of several like it the last.
fn change(old: Option<&Issue>, issue: &Issue, before: &Shown, now: &Shown) -> Option<Part> {
    // Most issues have not changed, and that is seen without looking at their history.
    let size = |issue: &Issue| (issue.updated, issue.history.len(), issue.comments.len(), issue.runs.len(), said(issue).count());
    if old.is_some_and(|old| size(old) == size(issue)) {
        return None;
    }
    let name = now.tracker.name(issue.number);
    let is_new = old.is_none() && issue.number >= before.tracker.next;
    // One that was not in any list, for example closed long ago, is compared by time.
    let arrived = |index: usize, known: Option<usize>, at: Time| is_new || known.map_or(at > before.now, |known| index >= known);
    let mut found = Vec::new();
    let mut add = |rank: u8, at: Time, by: &str, words: String| {
        if by != now.member {
            found.push(Part { rank, at, about: name.clone(), words: format!("{}: {words}", who(by, &now.member)) });
        }
    };
    if let Some(run) =
        issue.run().filter(|run| old.is_none_or(|old| old.runs.iter().all(|known| known.id != run.id))).filter(|run| old.is_some() || run.started > before.now)
    {
        let by = run.agent.as_ref().map_or_else(|| run.member.clone(), |agent| format!("{} ({agent})", run.member));
        add(2, run.started, &by, format!("{name} begun"));
    }
    for (_, event) in issue.history.iter().enumerate().filter(|(index, event)| arrived(*index, old.map(|old| old.history.len()), event.at)) {
        let to = event.to.as_str().and_then(|key| now.tracker.state(key)).filter(|_| event.field == "state");
        match to {
            Some(state) => {
                let rank = if state.actor == crate::rules::Actor::Person {
                    0
                } else if state.category.closed() {
                    1
                } else {
                    2
                };
                add(rank, event.at, &event.by, format!("{name} → {}", state.name));
            }
            None if event.field == "created" => add(3, event.at, &event.by, format!("{name} is new")),
            None => add(5, event.at, &event.by, format!("{name}, {}", event.field.replace('_', " "))),
        }
    }
    for (_, comment) in issue.comments.iter().enumerate().filter(|(index, comment)| arrived(*index, old.map(|old| old.comments.len()), comment.at)) {
        add(4, comment.at, &comment.by, format!("comment on {name}"));
    }
    for (_, (at, by, words)) in said(issue).enumerate().filter(|(index, (at, ..))| arrived(*index, old.map(|old| said(old).count()), *at)) {
        add(4, at, by, format!("{words} {name}"));
    }
    found.into_iter().min_by_key(|part| (part.rank, Reverse(part.at)))
}

/// The questions and answers in the order of their time, which only adds to them.
fn said(issue: &Issue) -> impl Iterator<Item = (Time, &str, &'static str)> {
    let mut all: Vec<_> = issue.questions().iter().map(|one| (one.at, one.by.as_str(), "question in")).collect();
    all.extend(issue.questions().iter().flat_map(|one| &one.answers).map(|one| (one.at, one.by.as_str(), "answer in")));
    all.sort_by_key(|(at, ..)| *at);
    all.into_iter()
}

/// An agent of this person by its own name, and everybody else in full.
fn who(by: &str, member: &str) -> String {
    let agent = by.strip_prefix(member).filter(|_| is_from(by, member)).and_then(|rest| rest.strip_prefix(" (")?.strip_suffix(')'));
    agent.map_or_else(|| by.to_owned(), |agent| agent.trim_start_matches("told ").to_owned())
}
