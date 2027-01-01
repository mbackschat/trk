//! How the project develops, as numbers and the issues behind them. `trk stats` says the same of a period, by the same rules.
use super::Desk;
use crate::rules::{self, Category, Issue, Stats, Time};
use std::collections::{BTreeMap, BTreeSet};

const DAY: u64 = 86_400;
/// What can be looked at, in days. None is everything since the first issue.
pub const PERIODS: [Option<u64>; 4] = [Some(14), Some(30), Some(90), None];
/// So many weeks count for a forecast, and so many days are in the calendar.
const RECENT: u64 = 28;
pub const WEEKS: usize = 26;
/// Fewer finished issues say nothing about a speed or a usual time.
pub const ENOUGH: usize = 3;
const MOST: usize = 5;

/// Batches are left out, as in `trk stats`: they are one piece of work for an agent and no issue of their own.
#[derive(Clone, Debug, Default)]
pub struct Figures {
    /// One for each of [`PERIODS`].
    pub periods: Vec<Period>,
    /// Open issues by the key of their state, in the order of the states.
    pub states: Vec<(String, Vec<u64>)>,
    pub priorities: Vec<(u8, Vec<u64>)>,
    /// Changes of all issues on each day. The last one is today.
    pub changes: Vec<usize>,
    /// What changed within seven days.
    pub changed: Vec<u64>,
    /// Planned or begun work that has been where it is for the longest time.
    pub oldest: Vec<(u64, Time)>,
    /// What most others wait for, also through others.
    pub blocking: Vec<(u64, usize)>,
    /// By milestone.
    pub speeds: BTreeMap<u64, Speed>,
    /// Files that several open issues name or have changed.
    pub files: Vec<(String, Vec<u64>)>,
}

#[derive(Clone, Debug, Default)]
pub struct Period {
    pub stats: Stats,
    pub created: Vec<u64>,
    pub finished: Vec<u64>,
    pub canceled: Vec<u64>,
    /// By the Monday on which each begins.
    pub weeks: Vec<(Time, Vec<u64>)>,
    pub days: Vec<Day>,
    /// Who has finished the most first.
    pub people: Vec<Person>,
}

/// How many there were at the end of a day, since the period began. `open` counts all.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Day {
    pub at: Time,
    pub created: usize,
    pub finished: usize,
    pub open: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Person {
    pub name: String,
    pub working: Vec<u64>,
    pub finished: Vec<u64>,
}

/// What was finished of a milestone within so many days. That is less than [`RECENT`] if it is younger.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Speed {
    pub finished: usize,
    pub days: u64,
}

impl Speed {
    /// In how many days so many issues are finished if it goes on like this.
    pub fn until(self, left: usize) -> Option<u64> {
        (self.finished >= ENOUGH).then(|| (left as u64 * self.days).div_ceil(self.finished as u64))
    }
}

/// 1970-01-01 was a Thursday.
pub fn monday(at: Time) -> Time {
    Time((at.0 / DAY).saturating_sub((at.0 / DAY + 3) % 7) * DAY)
}

fn numbers<'i>(issues: impl Iterator<Item = &'i Issue>) -> Vec<u64> {
    issues.map(|issue| issue.number).collect()
}

/// The last one first, because that is what somebody looks for.
fn latest(mut issues: Vec<&Issue>, at: impl Fn(&Issue) -> Option<Time>) -> Vec<u64> {
    issues.sort_by_key(|issue| std::cmp::Reverse((at(issue), issue.number)));
    numbers(issues.into_iter())
}

impl Desk<'_> {
    pub fn figures(&self) -> Figures {
        let now = self.context.now;
        let all: Vec<Issue> = self.all().cloned().collect();
        let counted: Vec<&Issue> = all.iter().filter(|issue| !issue.batch).collect();
        let open: Vec<&Issue> = counted.iter().copied().filter(|issue| issue.is_open()).collect();
        let first = counted.iter().map(|issue| issue.created).min().unwrap_or(now);
        let since = |days: u64| Time((now.0 / DAY + 1).saturating_sub(days) * DAY);
        let periods = PERIODS.map(|days| self.period(&all, &counted, days.map_or(first, |days| since(days).max(Time(first.0 / DAY * DAY)))));
        let of = |fits: &dyn Fn(&Issue) -> bool| numbers(open.iter().copied().filter(|issue| fits(issue)));
        let states = self.tracker.states.iter().map(|state| (state.key.clone(), of(&|issue| issue.state == state.key)));
        // No priority comes last, as in every list.
        let priorities = [1, 2, 3, 4, 0].map(|priority| (priority, of(&|issue| issue.priority == priority)));
        let mut changes = vec![0; WEEKS * 7];
        let events = || counted.iter().flat_map(|issue| issue.history.iter().map(move |event| (issue.number, event.at)));
        for (_, at) in events() {
            let ago = (now.0 / DAY).saturating_sub(at.0 / DAY) as usize;
            if let Some(day) = changes.len().checked_sub(ago + 1) {
                changes[day] += 1;
            }
        }
        let week: BTreeSet<u64> = events().filter(|(_, at)| *at >= since(7)).map(|(number, _)| number).collect();
        Figures {
            periods: periods.into(),
            states: states.filter(|(_, issues)| !issues.is_empty()).collect(),
            priorities: priorities.into_iter().filter(|(_, issues)| !issues.is_empty()).collect(),
            changes,
            changed: latest(counted.iter().copied().filter(|issue| week.contains(&issue.number)).collect(), |issue| Some(issue.updated)),
            oldest: self.oldest(&open),
            blocking: self.blocking(&open),
            speeds: self.speeds(&counted),
            files: files(&open),
        }
    }

    fn period(&self, all: &[Issue], counted: &[&Issue], from: Time) -> Period {
        // What happens in this second belongs to it.
        let to = self.context.now.plus(1);
        let within = |at: Option<Time>| at.is_some_and(|at| from <= at && at < to);
        let some = |at: fn(&Issue) -> Option<Time>| latest(counted.iter().copied().filter(|issue| within(at(issue))).collect(), at);
        let finished = some(|issue| issue.completed);
        let week = |start: u64| {
            let is_in = |issue: &&Issue| issue.completed.is_some_and(|at| from <= at && monday(at).0 == start);
            (Time(start), latest(counted.iter().copied().filter(is_in).collect(), |issue| issue.completed))
        };
        let mut people: BTreeMap<String, Person> = BTreeMap::new();
        for issue in counted {
            let holder = issue.run().map(|run| &run.member);
            let (who, is_done) = if within(issue.completed) { (issue.assignee.as_ref(), true) } else { (holder.filter(|_| issue.is_open()), false) };
            let Some(name) = who else { continue };
            let person = people.entry(name.clone()).or_insert_with(|| Person { name: name.clone(), ..Person::default() });
            if is_done { &mut person.finished } else { &mut person.working }.push(issue.number);
        }
        let mut people: Vec<_> = people.into_values().collect();
        people.sort_by_key(|person| std::cmp::Reverse((person.finished.len(), person.working.len())));
        Period {
            stats: rules::stats(&self.tracker, all, from, to, |_| true),
            created: some(|issue| Some(issue.created)),
            finished,
            canceled: some(|issue| issue.canceled),
            weeks: (monday(from).0..to.0).step_by(7 * DAY as usize).map(week).collect(),
            days: days(counted, from, to),
            people,
        }
    }

    fn oldest(&self, open: &[&Issue]) -> Vec<(u64, Time)> {
        let is_work = |issue: &&&Issue| self.tracker.state(&issue.state).is_some_and(|state| state.category != Category::Backlog);
        // A parent is as old as its parts make it.
        let has_parts = |issue: &&Issue| self.parts.get(&issue.number).is_some_and(|(done, all)| done < all);
        let mut oldest: Vec<_> = open.iter().filter(is_work).filter(|issue| !has_parts(issue)).collect::<Vec<_>>();
        oldest.sort_by_key(|issue| (rules::entered(issue), issue.number));
        oldest.into_iter().take(MOST).filter_map(|issue| Some((issue.number, rules::entered(issue).or(Some(issue.created))?))).collect()
    }

    fn blocking(&self, open: &[&Issue]) -> Vec<(u64, usize)> {
        let behind = |issue: &&Issue| Some((issue.number, self.order.steps.get(&issue.number)?.behind)).filter(|(_, behind)| *behind > 0);
        let mut blocking: Vec<_> = open.iter().filter_map(behind).collect();
        blocking.sort_by_key(|(number, behind)| (std::cmp::Reverse(*behind), *number));
        blocking.truncate(MOST);
        blocking
    }

    fn speeds(&self, counted: &[&Issue]) -> BTreeMap<u64, Speed> {
        let now = self.context.now;
        let of = |milestone: u64| {
            let own = || counted.iter().filter(move |issue| issue.milestone == Some(milestone));
            let age = own().map(|issue| now.0.saturating_sub(issue.created.0)).max()?;
            let days = age.div_ceil(DAY).clamp(1, RECENT);
            let from = Time(now.0.saturating_sub(days * DAY));
            Some((milestone, Speed { finished: own().filter(|issue| issue.completed.is_some_and(|at| at >= from)).count(), days }))
        };
        self.tracker.milestones.iter().filter(|milestone| milestone.closed.is_none()).filter_map(|milestone| of(milestone.number)).collect()
    }
}

fn days(counted: &[&Issue], from: Time, to: Time) -> Vec<Day> {
    let first = from.0 / DAY;
    let mut days: Vec<Day> = (first..to.0.div_ceil(DAY)).map(|day| Day { at: Time(day * DAY), ..Day::default() }).collect();
    // First what has changed on each day, and then the sums. What was open before counts from the first day on.
    let last = days.len() - 1;
    let place = |at: Time| (at.0 / DAY).saturating_sub(first).min(last as u64) as usize;
    let mut change = vec![0_isize; days.len()];
    for issue in counted {
        days[place(issue.created)].created += usize::from(issue.created >= from);
        change[place(issue.created)] += 1;
        if let Some(at) = issue.completed {
            days[place(at)].finished += usize::from(at >= from);
        }
        if let Some(at) = issue.completed.or(issue.canceled).or(Some(issue.updated)).filter(|_| !issue.is_open()) {
            change[place(at)] -= 1;
        }
    }
    let (mut created, mut finished, mut open) = (0, 0, 0);
    for (day, change) in days.iter_mut().zip(change) {
        (created, finished, open) = (created + day.created, finished + day.finished, open + change);
        (day.created, day.finished, day.open) = (created, finished, open.max(0) as usize);
    }
    days
}

/// Where two people or agents would get in each other's way.
fn files(open: &[&Issue]) -> Vec<(String, Vec<u64>)> {
    let mut named: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    for issue in open {
        for file in rules::files_of(issue) {
            named.entry(file).or_default().insert(issue.number);
        }
    }
    let mut shared: Vec<(String, Vec<u64>)> = named.into_iter().filter(|(_, of)| of.len() > 1).map(|(file, of)| (file, of.into_iter().collect())).collect();
    shared.sort_by_key(|(_, of)| std::cmp::Reverse(of.len()));
    shared.truncate(MOST);
    shared
}
