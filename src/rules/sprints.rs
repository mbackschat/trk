//! Periods in which a team wants to finish something, `docs/specs/sprints.md`. Only their dates are stored. Which one an issue is in, and
//! what a report says, follows from the history, so nothing has to run when a sprint ends.
use super::{Context, Decision, Event, Issue, Rule, Time, Tracker, View, decide, planning, refuse, work::Work};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

const DAY: u64 = 86_400;
const USUAL: usize = 12;
const MOST: usize = 60;
/// How many ended ones say what a team can do.
const PAST: usize = 3;
/// Those between then and now would have ended before anybody planned them, so somebody has to name the day.
const AGAIN: &str = "Say when the next one begins: trk sprint --start DATE";

/// Kept in the policy, so that a program that does not know sprints refuses the tracker instead of losing them.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sprints {
    pub weeks: u32,
    #[serde(skip_serializing_if = "is_zero")]
    pub pause: u32,
    /// The highest number that was ever given out.
    issued: u64,
    /// In the order of time, never overlapping.
    pub list: Vec<Sprint>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Sprint {
    pub number: u64,
    /// The first and the last day, as people say it.
    pub first: String,
    pub last: String,
    /// The same as instants, worked out once in the tracker's time zone. The end is the first instant that does not belong to it.
    pub starts: Time,
    pub ends: Time,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub goal: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SprintEdit {
    pub start: Option<String>,
    pub weeks: Option<u32>,
    pub pause: Option<u32>,
    pub plan: Option<usize>,
    /// The one that the rest is about.
    pub which: Option<String>,
    pub goal: Option<String>,
    pub last: Option<String>,
    /// The day it is for the tracker.
    pub today: String,
    /// When the days begin that this change needs, see [`sprint_days`].
    pub midnights: BTreeMap<String, Time>,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Sprint {
    pub fn name(&self) -> String {
        format!("S{}", self.number)
    }

    pub fn has_ended(&self, now: Time) -> bool {
        self.ends <= now
    }

    fn days(&self) -> u64 {
        planning::day(&self.last).zip(planning::day(&self.first)).map_or(1, |(last, first)| last.saturating_sub(first) + 1)
    }

    /// The last instant that a report looks at.
    fn until(&self, now: Time) -> Time {
        now.min(Time(self.ends.0 - 1))
    }
}

impl Tracker {
    pub fn sprints(&self) -> &[Sprint] {
        self.policy.as_ref().and_then(|policy| policy.sprints.as_ref()).map_or(&[], |sprints| &sprints.list)
    }

    /// `current`, `next`, `previous`, `S4` or `4`.
    pub fn find_sprint(&self, wanted: &str, now: Time) -> std::result::Result<&Sprint, String> {
        let (list, wanted) = (self.sprints(), wanted.trim().to_lowercase());
        if list.is_empty() {
            return Err("there are no sprints. Plan them with trk sprint --start 2027-01-04 --weeks 2".into());
        }
        let next = list.iter().find(|sprint| now < sprint.starts);
        match wanted.as_str() {
            "current" => list.iter().find(|sprint| sprint.starts <= now && now < sprint.ends).ok_or_else(|| match next {
                Some(next) => format!("no sprint is running. The next one, {}, begins on {}", next.name(), next.first),
                None => format!("the last sprint has ended. {AGAIN}"),
            }),
            "next" => next.ok_or_else(|| match list.last().filter(|last| last.has_ended(now)) {
                Some(_) => format!("the last sprint has ended. {AGAIN}"),
                None => "no further sprint is planned. Plan more with trk sprint --plan 12".into(),
            }),
            "previous" => list.iter().rfind(|sprint| sprint.has_ended(now)).ok_or_else(|| "no sprint has ended yet".into()),
            _ => {
                let number = wanted.strip_prefix('s').unwrap_or(&wanted).parse::<u64>().ok();
                let (first, last) = (&list[0], &list[list.len() - 1]);
                list.iter()
                    .find(|sprint| Some(sprint.number) == number)
                    .ok_or_else(|| format!("no sprint {wanted:?}. Use current, next, previous or {} to {}", first.name(), last.name()))
            }
        }
    }

    /// The sprint an issue is in now.
    pub fn sprint_of(&self, issue: &Issue, now: Time) -> Option<&Sprint> {
        Then::of(self, issue, now).sprint
    }

    pub(super) fn is_current(&self, issue: &Issue, now: Time) -> bool {
        issue.sprint.is_some() && self.sprint_of(issue, now).is_some_and(|sprint| sprint.starts <= now && now < sprint.ends)
    }

    pub(super) fn sound_sprints(&self) -> bool {
        let list = self.sprints();
        list.iter().all(|sprint| sprint.starts < sprint.ends && sprint.first <= sprint.last && sprint.number > 0)
            && list.windows(2).all(|two| two[0].ends <= two[1].starts && two[0].number < two[1].number)
    }
}

/// What the history says about one moment, that second included.
struct Then<'a> {
    sprint: Option<&'a Sprint>,
    /// The number stored on the issue, which can be of an earlier sprint.
    stored: Option<u64>,
    /// When it was closed, and whether as done.
    closed: Option<(Time, bool)>,
    estimate: Option<u64>,
}

impl<'a> Then<'a> {
    fn of(tracker: &'a Tracker, issue: &Issue, at: Time) -> Self {
        let nothing = Self { sprint: None, stored: None, closed: None, estimate: None };
        if issue.created > at {
            return nothing;
        }
        // The next change says what was there before it. Without one, it is what is there now.
        let value = |field: &str, now: Value| issue.history.iter().find(|e| e.field == field && e.at > at).map_or(now, |e| e.from.clone());
        let stored = value("sprint", issue.sprint.into()).as_u64();
        let estimate = value("estimate", issue.estimate.into()).as_u64();
        let past = |field: &'static str| issue.history.iter().rev().filter(move |e| e.field == field && e.at <= at);
        let since = past("sprint").next().map_or(issue.created, |e| e.at);
        let category = |key: &str| tracker.state(key).map(|state| state.category);
        let state = value("state", issue.state.clone().into());
        let closed = category(state.as_str().unwrap_or_default()).filter(|now| now.closed()).map(|now| {
            let ended = past("state").find(|e| !category(e.from.as_str().unwrap_or_default()).is_some_and(super::Category::closed)).map(|e| e.at);
            (ended.or(issue.completed).or(issue.canceled).unwrap_or(issue.created), now == super::Category::Completed)
        });
        let sprint = stored.and_then(|number| place(tracker.sprints(), number, since, closed.map(|(ended, _)| ended), at));
        Self { sprint, stored, closed, estimate }
    }

    fn is_in(&self, sprint: &Sprint) -> bool {
        self.sprint.is_some_and(|own| own.number == sprint.number)
    }

    fn is_done(&self) -> bool {
        self.closed.is_some_and(|(_, done)| done)
    }
}

/// Unfinished work goes on to the sprint that runs, or in a pause to the one that comes. Finished work stays where it was finished.
fn place(list: &[Sprint], stored: u64, since: Time, closed: Option<Time>, now: Time) -> Option<&Sprint> {
    let own = list.iter().find(|sprint| sprint.number == stored);
    let finished_in = |closed: Time| list.iter().rfind(|sprint| sprint.starts <= closed);
    // Finished before its sprint has begun, which can have been given up since then.
    if let Some(closed) = closed.filter(|closed| own.is_none_or(|own| *closed < own.starts)) {
        return finished_in(closed).or(own);
    }
    let own = own?;
    let Some(closed) = closed else {
        return if now < own.ends { Some(own) } else { list.iter().find(|sprint| now < sprint.ends).or_else(|| list.last()) };
    };
    // Somebody can say afterwards where finished work belongs, also in the same second.
    if closed < own.ends || since >= closed { Some(own) } else { finished_in(closed) }
}

/// With the labels it had then. The team that did the work can have given it away since.
fn labelled(issue: &Issue, at: Time) -> Cow<'_, Issue> {
    let next = issue.history.iter().find(|e| e.field == "labels" && e.at > at);
    match next.and_then(|e| serde_json::from_value(e.from.clone()).ok()) {
        Some(labels) => Cow::Owned(Issue { labels, ..issue.clone() }),
        None => Cow::Borrowed(issue),
    }
}

/// Issues with their points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Amount {
    pub issues: u64,
    pub points: u64,
    /// Of these issues, how many have no estimate.
    pub without: u64,
}

impl Amount {
    fn add(&mut self, estimate: Option<u64>) {
        self.issues += 1;
        self.points += estimate.unwrap_or(0);
        self.without += u64::from(estimate.is_none());
    }

    /// `9 (24 points, 1 without)`, or `9` if nobody estimates.
    pub fn words(self) -> String {
        let without = if self.without > 0 { format!(", {} without", self.without) } else { String::new() };
        if self.points == 0 { self.issues.to_string() } else { format!("{} ({} points{without})", self.issues, self.points) }
    }
}

/// How a sprint stands, or how it stood when it ended.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SprintReport {
    pub planned: Vec<u64>,
    /// Of the planned ones, those that an earlier sprint has left.
    pub carried_in: Vec<u64>,
    pub later: Vec<u64>,
    pub taken_out: Vec<u64>,
    pub done: Vec<u64>,
    pub canceled: Vec<u64>,
    pub open: Vec<u64>,
    /// Known only after its end, and not part of what it achieved in time.
    pub afterwards: Vec<u64>,
    /// Finished in this time without being in any sprint.
    pub outside: Vec<u64>,
    pub finished: Amount,
    /// Everything that counts: finished and open.
    pub total: Amount,
    pub capacity: Option<Capacity>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Capacity {
    #[serde(flatten)]
    pub amount: Amount,
    /// The sprints it comes from.
    pub of: Vec<String>,
}

/// The report about the issues that `wanted` accepts as they were labelled then. A batch is no work of its own, so it does not count.
pub fn sprint_report(tracker: &Tracker, issues: &[Issue], sprint: &Sprint, now: Time, wanted: impl Fn(&Issue) -> bool) -> SprintReport {
    let mut found = SprintReport::default();
    let begun = sprint.starts <= now;
    let until = if begun { sprint.until(now) } else { now };
    let first_day = until.min(Time(sprint.starts.0 + DAY - 1));
    let mut capacity = BTreeMap::<String, Amount>::new();
    let past: Vec<_> = tracker.sprints().iter().filter(|other| other.has_ended(now) && other.number < sprint.number).rev().take(PAST).collect();
    for issue in issues.iter().filter(|issue| !issue.batch) {
        let number = issue.number;
        for other in &past {
            let then = Then::of(tracker, issue, other.until(now));
            let amount = capacity.entry(other.name()).or_default();
            if then.is_in(other) && then.is_done() && wanted(&labelled(issue, other.until(now))) {
                amount.add(then.estimate);
            }
        }
        if !wanted(&labelled(issue, until)) {
            continue;
        }
        let (start, end) = (Then::of(tracker, issue, first_day), Then::of(tracker, issue, until));
        // Issues that were closed before it are no plan for it, unless somebody has put them there.
        let planned = start.is_in(sprint);
        if planned {
            found.planned.push(number);
            if start.stored != Some(sprint.number) {
                found.carried_in.push(number);
            }
        }
        if end.is_in(sprint) {
            if !planned {
                found.later.push(number);
            }
            let list = match end.closed {
                Some((_, true)) => &mut found.done,
                Some(_) => &mut found.canceled,
                None => &mut found.open,
            };
            list.push(number);
            if end.is_done() {
                found.finished.add(end.estimate);
            }
            if end.closed.is_none() || end.is_done() {
                found.total.add(end.estimate);
            }
        } else if planned {
            found.taken_out.push(number);
        }
        let during = |at: Time| begun && sprint.starts <= at && at <= until;
        if end.stored.is_none() && end.closed.is_some_and(|(at, done)| done && during(at)) {
            found.outside.push(number);
        }
        if sprint.has_ended(now) && !(end.is_in(sprint) && end.is_done()) {
            let today = Then::of(tracker, issue, now);
            if today.is_in(sprint) && today.is_done() {
                found.afterwards.push(number);
            }
        }
    }
    let days: u64 = past.iter().map(|other| other.days()).sum();
    // Per day, because a sprint can be shorter than the others.
    let scaled = |sum: u64| (sum * sprint.days() + days / 2) / days;
    let sum = |of: fn(&Amount) -> u64| capacity.values().map(of).sum::<u64>();
    let amount = |()| Amount { issues: scaled(sum(|a| a.issues)), points: scaled(sum(|a| a.points)), without: scaled(sum(|a| a.without)) };
    found.capacity = (days > 0).then_some(()).map(|()| Capacity { amount: amount(()), of: past.iter().rev().map(|other| other.name()).collect() });
    found
}

/// The days whose beginning a change of the calendar needs to know. The rules cannot ask the system for it themselves.
pub fn sprint_days(tracker: &Tracker, edit: &SprintEdit, now: Time) -> BTreeSet<String> {
    let mut days = BTreeSet::new();
    let mut sprints = tracker.policy.as_ref().and_then(|policy| policy.sprints.clone()).unwrap_or_default();
    // What is wrong with it is said when it is stored.
    let _ = arrange(&mut sprints, edit, now, &mut |day| {
        days.insert(day.to_owned());
        Ok(Time(planning::day(day).unwrap_or(0) * DAY))
    });
    days
}

/// Changes the calendar or one sprint. Returns the tracker with all of them.
pub fn edit_sprints(view: &dyn View, context: &Context, edit: &SprintEdit) -> Result<Decision<Tracker>> {
    decide(view, context, |work| {
        let now = work.context.now;
        let before = work.tracker.sprints().to_vec();
        let Some(policy) = &mut work.tracker.policy else {
            return refuse("sprints need format 3. Preview the conversion with trk upgrade");
        };
        let mut sprints = policy.sprints.clone().unwrap_or_default();
        let named = |tracker: &Tracker| tracker.find_sprint(edit.which.as_deref().unwrap_or("current"), now).map(Sprint::name);
        let which = edit.last.as_ref().map(|_| named(&work.tracker)).transpose()?;
        // Together with a new beginning it is the goal of the one that begins then.
        let about = edit.goal.as_ref().filter(|_| edit.start.is_none()).map(|_| named(&work.tracker)).transpose()?;
        let edit = &SprintEdit { which, ..edit.clone() };
        arrange(&mut sprints, edit, now, &mut |day| match edit.midnights.get(day) {
            Some(at) => Ok(*at),
            None => refuse("the calendar has changed in the meantime. Look at it with trk sprint --all and repeat the command"),
        })?;
        if let Some(goal) = &edit.goal {
            let is_meant = |sprint: &Sprint| about.as_ref().map_or_else(|| edit.start.as_ref() == Some(&sprint.first), |name| *name == sprint.name());
            let Some(sprint) = sprints.list.iter_mut().find(|sprint| is_meant(sprint)) else {
                return refuse("no sprint begins on that day, so nothing has this goal");
            };
            still(sprint, now)?;
            goal.trim().clone_into(&mut sprint.goal);
        }
        let gone: BTreeSet<_> = before.iter().map(|sprint| sprint.number).filter(|n| !sprints.list.iter().any(|sprint| sprint.number == *n)).collect();
        if !gone.is_empty() {
            let inside: Vec<_> = work.open()?.values().filter(|issue| issue.sprint.is_some_and(|n| gone.contains(&n))).map(|issue| issue.number).collect();
            if !inside.is_empty() {
                let names = inside.iter().take(super::MOST_EDITS).map(|n| work.tracker.name(*n)).collect::<Vec<_>>().join(" ");
                let more = inside.len().saturating_sub(super::MOST_EDITS);
                let rest = if more > 0 { format!(", and the same for {more} more") } else { String::new() };
                return refuse(format!(
                    "a sprint that would go has {} open issues. Put them somewhere else first: trk set {names} --sprint none{rest}",
                    inside.len()
                ));
            }
        }
        work.tracker.policy.as_mut().expect("checked above").sprints = Some(sprints).filter(|sprints| *sprints != Sprints::default());
        // Nobody could read the tracker any more, and so not repair it either.
        if !work.tracker.sound_sprints() {
            return refuse("these sprints would overlap. Begin with a later day: trk sprint --start DATE");
        }
        Ok(work.tracker.clone())
    })
}

fn still(sprint: &Sprint, now: Time) -> Rule<()> {
    if sprint.has_ended(now) {
        return refuse(format!("{} has ended on {}, and its report does not change any more", sprint.name(), sprint.last));
    }
    Ok(())
}

/// The day after a date.
fn after(day: &str, days: u64) -> Rule<String> {
    planning::days_after(day, days).map_or_else(|| refuse(format!("no date {day:?}. Write it like 2027-01-04")), Ok)
}

fn arrange(sprints: &mut Sprints, edit: &SprintEdit, now: Time, midnight: &mut dyn FnMut(&str) -> Rule<Time>) -> Rule<()> {
    if let Some(last) = &edit.last {
        prolong(sprints, edit, &after(last, 0)?, now, midnight)?;
    }
    lay_out(sprints, edit, now, midnight)?;
    if edit.last.is_some() || is_layout(edit) { align(&mut sprints.list, &edit.today, now, midnight) } else { Ok(()) }
}

fn is_layout(edit: &SprintEdit) -> bool {
    edit.start.is_some() || edit.weeks.is_some() || edit.pause.is_some() || edit.plan.is_some()
}

/// The tracker can have another time zone than when these were planned. A new instant beside an old one would overlap with it, so all that is
/// still ahead is worked out again.
fn align(list: &mut [Sprint], today: &str, now: Time, midnight: &mut dyn FnMut(&str) -> Rule<Time>) -> Rule<()> {
    let mut before = Time(0);
    for sprint in list {
        let is_ahead = sprint.starts > now;
        // What has ended by either clock stays as it was.
        if !sprint.has_ended(now) && sprint.last.as_str() >= today {
            let (starts, ends) = (midnight(&sprint.first)?, midnight(&after(&sprint.last, 1)?)?);
            if is_ahead {
                sprint.starts = starts;
            }
            sprint.ends = ends;
        }
        if is_ahead {
            sprint.starts = sprint.starts.max(before);
        }
        before = sprint.ends;
    }
    Ok(())
}

fn lay_out(sprints: &mut Sprints, edit: &SprintEdit, now: Time, midnight: &mut dyn FnMut(&str) -> Rule<Time>) -> Rule<()> {
    if !is_layout(edit) {
        return Ok(());
    }
    if edit.start.is_none() && edit.weeks.is_none() && edit.pause.is_none() && edit.plan.is_none() {
        return Ok(());
    }
    let weeks = edit.weeks.or(Some(sprints.weeks).filter(|n| *n > 0)).unwrap_or(2);
    let pause = edit.pause.unwrap_or(sprints.pause);
    if !(1..=12).contains(&weeks) || pause > 12 || edit.plan.is_some_and(|n| n > MOST) {
        return refuse(format!("a sprint takes 1 to 12 weeks, a pause at most 12, and at most {MOST} can be planned"));
    }
    (sprints.weeks, sprints.pause) = (weeks, pause);
    let begun = sprints.list.iter().take_while(|sprint| sprint.starts <= now).count();
    let mut coming = sprints.list.split_off(begun);
    let count = edit.plan.unwrap_or(if coming.is_empty() { USUAL } else { coming.len() });
    let mut kept = Vec::new();
    let start = match &edit.start {
        Some(start) => {
            let start = after(start, 0)?;
            match sprints.list.last_mut().filter(|running| start <= running.last) {
                // It has begun on that day already, for example by the same command before its reply was lost.
                Some(running) if start == running.first && !running.has_ended(now) => None,
                Some(running) => {
                    still(running, now)?;
                    if start < running.first {
                        return refuse(format!("{} began on {}, so the next one can begin on the day after at the earliest", running.name(), running.first));
                    }
                    (running.ends, running.last) = (midnight(&start)?, before(&start)?);
                    Some(start)
                }
                None => Some(start),
            }
        }
        None if edit.weeks.is_none() && edit.pause.is_none() => {
            // Only more or fewer of them, so those that somebody has adjusted stay as they are.
            kept = std::mem::take(&mut coming);
            kept.truncate(count);
            None
        }
        None => coming.first().map(|sprint| sprint.first.clone()),
    };
    sprints.list.append(&mut kept);
    let mut start = match (start, sprints.list.last()) {
        (Some(start), _) => start,
        (None, Some(last)) => after(&last.last, 1 + u64::from(pause) * 7)?,
        (None, None) if count == 0 => return Ok(()),
        (None, None) => return refuse("say when the first sprint begins: trk sprint --start 2027-01-04 --weeks 2"),
    };
    let mut coming = coming.into_iter();
    // One that begins today or has begun before trk knew about it is not one of those that are still to come.
    let mut ahead = sprints.list.len() - begun;
    while ahead < count {
        if sprints.list.len() >= 10 * MOST {
            return refuse("too many sprints. Begin with a later day");
        }
        let old = coming.next();
        let number = old.as_ref().map_or(sprints.issued + 1, |old| old.number);
        sprints.issued = sprints.issued.max(number);
        let (last, next) = (after(&start, u64::from(weeks) * 7 - 1)?, after(&start, u64::from(weeks) * 7)?);
        if last < edit.today {
            let today = &edit.today;
            return refuse(format!("a sprint from {start} to {last} would have ended before it is planned. Say when it begins: trk sprint --start {today}"));
        }
        ahead += usize::from(start > edit.today);
        let goal = old.map(|old| old.goal).unwrap_or_default();
        sprints.list.push(Sprint { number, starts: midnight(&start)?, ends: midnight(&next)?, first: start, last, goal });
        start = after(&next, u64::from(pause) * 7)?;
    }
    Ok(())
}

fn before(day: &str) -> Rule<String> {
    let days = planning::day(day).unwrap_or(1) - 1;
    after("1970-01-01", days)
}

/// Another last day. Only the next one gives way, because the others are in people's calendars.
fn prolong(sprints: &mut Sprints, edit: &SprintEdit, last: &str, now: Time, midnight: &mut dyn FnMut(&str) -> Rule<Time>) -> Rule<()> {
    let wanted = edit.which.as_deref().unwrap_or("current").trim().to_lowercase();
    let place = sprints.list.iter().position(|sprint| match wanted.as_str() {
        "current" => sprint.starts <= now && now < sprint.ends,
        "next" => now < sprint.starts,
        name => name.strip_prefix('s').unwrap_or(name) == sprint.number.to_string(),
    });
    let Some(place) = place else { return refuse(format!("no sprint {wanted:?}")) };
    still(&sprints.list[place], now)?;
    if last < sprints.list[place].first.as_str() || last < edit.today.as_str() {
        return refuse("its last day cannot be before today or before its first. To begin the next one now: trk sprint --start DATE");
    }
    let ends = midnight(&after(last, 1)?)?;
    (sprints.list[place].last, sprints.list[place].ends) = (last.to_owned(), ends);
    if let Some(next) = sprints.list.get_mut(place + 1).filter(|next| next.first.as_str() <= last) {
        (next.first, next.starts) = (after(last, 1)?, ends);
        if next.first > next.last {
            let name = next.name();
            return refuse(format!("nothing would be left of {name}. Move all that follow with trk sprint --start DATE"));
        }
    }
    Ok(())
}

pub(super) fn assign(work: &mut Work, number: u64, wanted: Option<&str>) -> Rule<()> {
    let now = work.context.now;
    let sprint = wanted.map(|name| work.tracker.find_sprint(name, now).cloned()).transpose()?;
    let issue = work.issue(number)?.clone();
    if let Some(sprint) = &sprint {
        if !issue.is_open() && now < sprint.starts {
            return refuse(format!("{} has not begun, and {} is closed. Use current or previous", sprint.name(), work.name(number)));
        }
        if issue.is_open() && sprint.has_ended(now) {
            return refuse(format!("{} has ended on {}, and {} is still open. Use current or next", sprint.name(), sprint.last, work.name(number)));
        }
    }
    let wanted = sprint.map(|sprint| sprint.number);
    let whole = if issue.batch && issue.is_open() { Some(number) } else { work.batch_of(number)?.filter(|_| issue.is_open()) };
    let Some(whole) = whole else { return put(work, number, wanted) };
    for number in members(work, whole)? {
        put(work, number, wanted)?;
    }
    Ok(())
}

/// Nothing is stored for what is there already, so that a report still knows what an earlier sprint has left.
fn put(work: &mut Work, number: u64, wanted: Option<u64>) -> Rule<()> {
    let now = work.context.now;
    let issue = work.issue(number)?.clone();
    if wanted.is_some() && work.tracker.sprint_of(&issue, now).map(|own| own.number) == wanted {
        return Ok(());
    }
    if wanted.is_some() && issue.sprint == wanted {
        // It was left there, finished later, and now somebody says that it belongs there after all. Only the time of this tells the two apart.
        let by = work.context.by();
        let event = Event { at: now, by, field: "sprint".into(), from: wanted.into(), to: wanted.into(), other: serde_json::Map::new() };
        work.issue(number)?.history.push(event);
    }
    work.issue(number)?.sprint = wanted;
    Ok(())
}

/// A batch and what is open in it.
fn members(work: &mut Work, whole: u64) -> Rule<Vec<u64>> {
    let mut all = vec![whole];
    for part in work.children(whole)? {
        if work.issue(part)?.is_open() {
            all.push(part);
        }
    }
    Ok(all)
}

/// A batch is claimed as a whole, so it and its open parts are in one sprint: the earliest that one of them is in.
pub(super) fn together(work: &mut Work, whole: u64) -> Rule<()> {
    if work.tracker.sprints().is_empty() {
        return Ok(());
    }
    let (all, now) = (members(work, whole)?, work.context.now);
    let mut first = None;
    for number in &all {
        let issue = work.issue(*number)?.clone();
        first = [first, shared(&work.tracker, &issue, now)].into_iter().flatten().min();
    }
    for number in all.into_iter().filter(|_| first.is_some()) {
        put(work, number, first)?;
    }
    Ok(())
}

/// What an undo brings back. The sprint of an open issue can have ended meanwhile, and then the issue has been carried over, as it was before.
pub(super) fn restore(work: &mut Work, number: u64, stored: Option<u64>, changed: Time) -> Rule<()> {
    let issue = work.issue(number)?.clone();
    let shown = || Then::of(&work.tracker, &issue, Time(changed.0.saturating_sub(1))).sprint.map(|sprint| sprint.number);
    let back = if issue.is_open() { stored } else { shown().or(stored) };
    if back.is_some_and(|number| !work.tracker.sprints().iter().any(|sprint| sprint.number == number)) {
        return refuse(format!("the earlier sprint of {} does not exist any more", work.name(number)));
    }
    work.issue(number)?.sprint = back;
    Ok(())
}

/// What a part or a whole begins with: the sprint of the other, as long as that has not ended.
pub(super) fn shared(tracker: &Tracker, issue: &Issue, now: Time) -> Option<u64> {
    tracker.sprint_of(issue, now).filter(|sprint| issue.is_open() && !sprint.has_ended(now)).map(|sprint| sprint.number)
}
