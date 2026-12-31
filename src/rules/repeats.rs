//! Issues that come again, `docs/specs/creation.md#issues-that-come-again`.
//!
//! Nothing here runs by itself. The definition remembers the last date, so whoever asks first creates the next issue, and nobody a second one.
use super::{
    Context, Decision, Edit, Issue, Rule, Template, Time, Tracker, View,
    bulk::{Row, draft, identifier},
    days_after, decide, people, refuse, state,
    work::Work,
};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// A daily one reaches this after more than a hundred years.
const MOST: u32 = 50_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Repeat {
    /// `R1`. Never given to another one.
    pub key: String,
    /// As [`Every`] writes it, such as `2 weeks`.
    pub every: String,
    /// The date from which the others are counted.
    pub first: String,
    /// The date of the last issue, or of the last one that was passed over with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<String>,
    /// The last issue. The next one waits until it is closed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issue: Option<u64>,
    /// What each issue begins with. No later change of an issue or a template reaches it.
    pub template: Template,
    /// Whether one agent does all its sub-issues in one go.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub batch: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<Time>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Every {
    Days(u32),
    /// Monday to Friday.
    Weekday,
    Months(u32),
}

impl Every {
    pub fn read(text: &str) -> std::result::Result<Self, String> {
        let wrong = || format!("no interval {text:?}. Write day, weekday, week, month or year, or a number of them such as \"2 weeks\"");
        let words = text.trim().to_lowercase();
        let (count, unit) = words.split_once(' ').map_or((Some(1), words.as_str()), |(count, unit)| (count.parse().ok(), unit.trim()));
        let count = count.filter(|n: &u32| (1..=1000).contains(n)).ok_or_else(wrong)?;
        match unit.strip_suffix('s').unwrap_or(unit) {
            "day" => Ok(Self::Days(count)),
            "week" => Ok(Self::Days(7 * count)),
            "month" => Ok(Self::Months(count)),
            "year" => Ok(Self::Months(12 * count)),
            "weekday" if count == 1 => Ok(Self::Weekday),
            _ => Err(wrong()),
        }
    }

    pub fn words(self) -> String {
        let some = |n: u32, unit: &str| if n == 1 { unit.to_owned() } else { format!("{n} {unit}s") };
        match self {
            Self::Days(n) if n % 7 == 0 => some(n / 7, "week"),
            Self::Days(n) => some(n, "day"),
            Self::Weekday => "weekday".into(),
            Self::Months(n) if n % 12 == 0 => some(n / 12, "year"),
            Self::Months(n) => some(n, "month"),
        }
    }

    /// All dates from the first one on. Months are counted from there too, so the 31st comes back after a shorter month.
    pub fn dates(self, first: &str) -> impl Iterator<Item = String> + '_ {
        let nth = move |n: u32| match self {
            Self::Days(days) => days_after(first, (n * days).into()),
            Self::Weekday => Some(first.to_owned()),
            Self::Months(months) => months_after(first, n * months),
        };
        let mut weekday = days_after(first, 0);
        (0..MOST).map_while(move |n| {
            if self != Self::Weekday {
                return nth(n);
            }
            let now = weekday.take()?;
            weekday = (1..=3).filter_map(|days| days_after(&now, days)).find(|date| works(date));
            Some(now)
        })
    }
}

/// 1970 began on a Thursday.
fn works(date: &str) -> bool {
    super::planning::day(date).is_some_and(|day| (day + 3) % 7 < 5)
}

fn months_after(date: &str, months: u32) -> Option<String> {
    let part = |range| date.get(range).and_then(|text: &str| text.parse::<u32>().ok());
    let (year, month, day) = (part(0..4)?, part(5..7)?, part(8..10)?);
    let months = year * 12 + month - 1 + months;
    // The last day of a month that is shorter.
    (28..=day.max(28)).rev().map(|last| format!("{:04}-{:02}-{:02}", months / 12, months % 12 + 1, day.min(last))).find(|date| days_after(date, 0).is_some())
}

/// What is to be said about a repeat today.
#[derive(Clone, Debug, PartialEq)]
pub enum Standing {
    Ended,
    /// The last issue is still open. The next one would be due then.
    Open {
        next: String,
    },
    /// Finished before its date. The next issue comes on the day after that.
    Early {
        from: String,
        next: String,
    },
    /// The next issue can be created. Dates went by without one.
    Due {
        next: String,
        missed: Vec<String>,
    },
}

impl Repeat {
    pub fn standing(&self, open: bool, today: &str) -> std::result::Result<Standing, String> {
        if self.ended.is_some() {
            return Ok(Standing::Ended);
        }
        let every = Every::read(&self.every)?;
        let after = |date: &String| self.last.as_ref().is_none_or(|last| date > last);
        let over = || format!("{} has no further date", self.key);
        if let Some(last) = self.last.as_ref().filter(|last| open || last.as_str() >= today) {
            let next = every.dates(&self.first).find(|date| after(date) && (!open || date.as_str() >= today)).ok_or_else(over)?;
            return Ok(if open { Standing::Open { next } } else { Standing::Early { from: days_after(last, 1).ok_or_else(over)?, next } });
        }
        let mut missed = Vec::new();
        for date in every.dates(&self.first).filter(after) {
            if date.as_str() >= today {
                // Before the first issue nothing was missed.
                return Ok(Standing::Due { next: date, missed: if self.last.is_some() { missed } else { Vec::new() } });
            }
            missed.push(date);
        }
        Err(over())
    }
}

impl Tracker {
    pub fn repeat(&self, wanted: &str) -> std::result::Result<&Repeat, String> {
        self.repeats.iter().find(|one| one.key.eq_ignore_ascii_case(wanted.trim())).ok_or_else(|| {
            let keys: Vec<_> = self.repeats.iter().filter(|one| one.ended.is_none()).map(|one| one.key.as_str()).collect();
            format!("unknown repeat {wanted:?}. Valid: {}", if keys.is_empty() { "none yet".into() } else { keys.join(", ") })
        })
    }

    /// Whether anything can be due by this day, without looking at an issue.
    pub fn may_repeat(&self, today: &str) -> bool {
        self.repeats.iter().any(|one| one.ended.is_none() && one.last.as_deref().is_none_or(|last| last < today))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct RepeatEdit {
    pub every: Option<String>,
    /// When the next issue is due. The others are counted from there.
    pub due: Option<String>,
    /// The issue whose content the next ones have.
    pub like: Option<u64>,
    pub end: bool,
}

/// Makes an existing issue the first of many.
pub fn start_repeat(view: &dyn View, context: &Context, number: u64, every: &str, due: Option<&str>) -> Result<Decision<(Tracker, String)>> {
    decide(view, context, |work| {
        let key = begin(work, number, every, due)?;
        Ok((work.tracker.clone(), key))
    })
}

pub(super) fn begin(work: &mut Work, number: u64, every: &str, due: Option<&str>) -> Rule<String> {
    if work.tracker.policy.is_none() {
        return refuse("repeats need format 3. Preview the conversion with trk upgrade");
    }
    let every = Every::read(every)?.words();
    let issue = work.issue(number)?.clone();
    let name = work.name(number);
    let Some(first) = date(due)?.or_else(|| issue.due.clone()) else {
        return refuse(format!("say when {} is due: --due 2027-01-15", if issue.is_open() { &name } else { "the next one" }));
    };
    let known = issue.repeat.as_deref().and_then(|key| work.tracker.repeat(key).ok()).filter(|known| known.ended.is_none());
    if let Some(known) = known {
        // The same command again, after its reply was lost.
        if known.every == every && known.first == first && (known.issue == Some(number) || !issue.is_open()) {
            return Ok(known.key.clone());
        }
        return refuse(format!("{name} belongs to {0} already, every {1}. Change that: trk repeat {0} --every ... --due ...", known.key, known.every));
    }
    on_a_weekday(&every, &first)?;
    let key = format!("R{}", work.tracker.repeats.len() + 1);
    let template = snapshot(work, number)?;
    let open = issue.is_open();
    let batch = issue.batch && !template.sub_issues.is_empty();
    let repeat = Repeat { key: key.clone(), every, first: first.clone(), template, batch, ..Repeat::default() };
    let issue = work.issue(number)?;
    issue.repeat = Some(key.clone());
    // One that is closed already only shows what the next ones are like.
    let (last, last_issue) = if open { (Some(first.clone()), Some(number)) } else { (None, None) };
    if open {
        issue.due = Some(first);
    }
    work.tracker.repeats.push(Repeat { last, issue: last_issue, ..repeat });
    Ok(key)
}

fn date(text: Option<&str>) -> Rule<Option<String>> {
    match text {
        None => Ok(None),
        Some(text) => match super::planning::date(text)? {
            Some(date) => Ok(Some(date)),
            None => refuse("a repeat needs a date. End it with --end"),
        },
    }
}

fn on_a_weekday(every: &str, first: &str) -> Rule<()> {
    if Every::read(every)? == Every::Weekday && !works(first) {
        return refuse(format!("{first} is a Saturday or a Sunday. Give a day from Monday to Friday, or repeat it every day"));
    }
    Ok(())
}

/// The issue whose end a repeat waits for. If its last one is a duplicate, the same work goes on in the original.
pub fn original<E>(number: u64, mut read: impl FnMut(u64) -> std::result::Result<Option<Issue>, E>) -> std::result::Result<Option<Issue>, E> {
    let mut issue = read(number)?;
    let mut seen = std::collections::BTreeSet::from([number]);
    while let Some(of) = issue.as_ref().and_then(|issue| issue.duplicate_of).filter(|of| seen.insert(*of)) {
        let Some(next) = read(of)? else { break };
        issue = Some(next);
    }
    Ok(issue)
}

/// What describes the work, with its sub-issues in their order. A milestone, a parent and relations belong to this one time.
fn snapshot(work: &mut Work, number: u64) -> Rule<Template> {
    let mut children = Vec::new();
    for child in work.children(number)? {
        let issue = work.issue(child)?.clone();
        if issue.canceled.is_none() {
            children.push((super::placed(&issue, super::Within::Parent), child));
        }
    }
    children.sort_unstable();
    let mut rows = Vec::new();
    for (_, child) in children {
        if !work.children(child)?.is_empty() {
            let name = work.name(child);
            return refuse(format!("{name} has sub-issues itself, and a repeat holds only one level. Let {name} repeat on its own, or move its sub-issues up"));
        }
        rows.push(row(work, child, false)?);
    }
    if rows.len() > super::templates::CHILDREN {
        return refuse(format!("{} has {} sub-issues, and a repeat holds {}", work.name(number), rows.len(), super::templates::CHILDREN));
    }
    Ok(Template { issue: row(work, number, true)?, sub_issues: rows, ..Template::default() })
}

fn row(work: &mut Work, number: u64, first: bool) -> Rule<Row> {
    let issue = work.issue(number)?.clone();
    let tracker = &work.tracker;
    let mut row = Map::new();
    row.insert("title".into(), json!(issue.title));
    let mut fill = |field: &str, value: Option<Value>| {
        if let Some(value) = value {
            row.insert(field.into(), value);
        }
    };
    let some = |text: &String| (!text.is_empty()).then(|| json!(text));
    fill("description", some(&super::files::of_another(&issue.description, &tracker.name(number))));
    let points: Vec<_> = issue.criteria.iter().map(|point| &point.text).collect();
    fill("criteria", (!points.is_empty()).then(|| json!(points)));
    fill("labels", (!issue.labels.is_empty()).then(|| json!(tracker.label_names(&issue.labels))));
    fill("priority", Some(json!(people::PRIORITIES.get(usize::from(issue.priority)).filter(|name| !name.is_empty()).unwrap_or(&"none"))));
    fill("estimate", issue.estimate.map(|n| json!(n)));
    fill("lead", issue.lead.as_ref().map(|name| json!(name)));
    // Whoever has claimed it is not meant for the next one.
    fill("assignee", issue.assignee.as_ref().filter(|_| issue.runs.is_empty()).map(|name| json!(name)));
    let state = if tracker.is_unplanned(&issue.state) { &issue.state } else { state::TODO };
    fill("state", Some(json!(tracker.state_name(state))));
    if first {
        fill("project", tracker.project_of(&issue).map(|project| json!(project.name)));
    }
    Ok(Row::of(row))
}

/// Changes the definition. Issues that exist stay as they are.
pub fn change_repeat(view: &dyn View, context: &Context, key: &str, edit: &RepeatEdit) -> Result<Decision<Tracker>> {
    decide(view, context, |work| {
        let mut repeat = work.tracker.repeat(key)?.clone();
        if repeat.ended.is_some() {
            return if edit.end { Ok(work.tracker.clone()) } else { refuse(format!("{0} has ended. Begin a new one: trk repeat ID --every ...", repeat.key)) };
        }
        let before = repeat.every.clone();
        if let Some(every) = &edit.every {
            repeat.every = Every::read(every)?.words();
        }
        if let Some(due) = date(edit.due.as_deref())? {
            if let Some(last) = repeat.last.as_ref().filter(|last| **last >= due) {
                return refuse(format!("the last one of {} was due {last}, so the next one has to be later than that", repeat.key));
            }
            on_a_weekday(&repeat.every, &due)?;
            repeat.first = due;
        } else if repeat.every != before {
            repeat.first = repeat.last.clone().unwrap_or(repeat.first);
        }
        if let Some(like) = edit.like {
            repeat.template = snapshot(work, like)?;
            repeat.batch = work.issue(like)?.batch && !repeat.template.sub_issues.is_empty();
        }
        if edit.end {
            repeat.ended = Some(work.context.now);
        }
        if let Some(place) = work.tracker.repeats.iter().position(|one| one.key == repeat.key) {
            work.tracker.repeats[place] = repeat;
        }
        Ok(work.tracker.clone())
    })
}

/// An issue that has come again.
#[derive(Clone, Debug, PartialEq)]
pub struct Again {
    pub key: String,
    pub issue: Issue,
}

/// Creates the issues that are due today, of all repeats or of one, at most one of each. Stored with the dates in one change, so that of two
/// callers at the same time only one creates something (RC-01).
pub fn create_due(view: &dyn View, context: &Context, today: &str, only: Option<&str>) -> Result<Decision<Vec<Again>>> {
    decide(view, context, |work| {
        let mut made = Vec::new();
        for place in 0..work.tracker.repeats.len() {
            let repeat = work.tracker.repeats[place].clone();
            if only.is_some_and(|key| key != repeat.key) {
                continue;
            }
            // One that was deleted does not hold up the next one.
            let read = |number| Ok::<_, super::Stop>(if work.exists(number)? { Some(work.issue(number)?.clone()) } else { None });
            let last = repeat.issue.map(|number| original(number, read)).transpose()?.flatten();
            let open = last.as_ref().is_some_and(Issue::is_open);
            let Standing::Due { next, missed } = repeat.standing(open, today)? else { continue };
            let id = identifier(&format!("repeat:{}:{}:{next}", work.tracker.key, repeat.key), 0);
            let number = match work.with_id(&id)? {
                Some(number) => number,
                None => create(work, &repeat, last.is_some_and(|last| last.is_completed()), &id, &next, &missed)?,
            };
            let stored = &mut work.tracker.repeats[place];
            (stored.last, stored.issue) = (Some(next), Some(number));
            made.push(Again { key: repeat.key, issue: work.issue(number)?.clone() });
        }
        Ok(made)
    })
}

fn create(work: &mut Work, repeat: &Repeat, finished: bool, id: &str, due: &str, missed: &[String]) -> Rule<u64> {
    const SHOWN: usize = 5;
    // Once somebody has planned and finished one, nobody has to plan each of the others.
    let plan = |work: &Work, edit: Edit| {
        let waits = edit.state.as_deref().and_then(|name| super::state_key(&work.tracker, name).ok()).is_some_and(|key| work.tracker.is_unplanned(&key));
        if finished && waits { Edit { state: Some(work.tracker.state_name(state::TODO).into()), ..edit } } else { edit }
    };
    let (edit, mut gone) = draft(work, &repeat.template.issue)?;
    let edit = plan(work, edit);
    let mut children = Vec::new();
    for row in &repeat.template.sub_issues {
        let (child, wrong) = draft(work, row)?;
        gone.extend(wrong);
        let child = plan(work, child);
        children.push(known(work, child, &mut gone));
    }
    let state = work.tracker.first_state(work.context);
    let title = edit.title.clone().unwrap_or_default();
    let number = work.add(Issue { id: id.into(), title, state, repeat: Some(repeat.key.clone()), ..Issue::default() })?;
    let edit = Edit { title: None, due: Some(due.into()), ..known(work, edit, &mut gone) };
    people::apply(work, number, &edit)?;
    super::templates::sub_issues(work, number, children)?;
    work.issue(number)?.batch = repeat.batch;
    super::states::arrive(work, number, None)?;
    if !missed.is_empty() {
        let more = if missed.len() > SHOWN { format!(" and {} earlier", missed.len() - SHOWN) } else { String::new() };
        let last = missed[missed.len().saturating_sub(SHOWN)..].join(", ");
        work.comment(number, &format!("There was no issue for {last}{more}."))?;
    }
    if !gone.is_empty() {
        gone.dedup();
        work.comment(number, &format!("{} asks for something that is not there any more, so this issue lacks it: {}.", repeat.key, gone.join("; ")))?;
    }
    Ok(number)
}

/// Without members and projects that have gone and labels that are archived. Everything else is left out by the draft already.
fn known(work: &Work, mut edit: Edit, gone: &mut Vec<String>) -> Edit {
    let there = |name: &Option<Option<String>>| {
        name.as_ref().is_none_or(|name| name.as_ref().is_none_or(|name| super::find("member", name, work.tracker.members.iter()).is_ok()))
    };
    edit.add_labels.retain(|label| work.tracker.label(label).is_ok_and(|key| work.tracker.assignable(&key).is_ok()));
    if !there(&edit.assignee) {
        edit.assignee = None;
    }
    if !there(&edit.lead) {
        edit.lead = None;
    }
    match edit.project.iter().flatten().next().map(|name| work.tracker.find_project(name)) {
        Some(Ok(project)) if project.closed.is_some() => gone.push(format!("the project {} is closed", project.name)),
        Some(Err(_)) => {}
        _ => return edit,
    }
    edit.project = None;
    edit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dates(every: &str, first: &str, count: usize) -> Vec<String> {
        Every::read(every).unwrap().dates(first).take(count).collect()
    }

    #[test]
    fn rc_02_dates_keep_their_day_through_short_months_and_leap_years() {
        assert_eq!(dates("month", "2027-10-31", 6), ["2027-10-31", "2027-11-30", "2027-12-31", "2028-01-31", "2028-02-29", "2028-03-31"]);
        assert_eq!(dates("year", "2028-02-29", 5), ["2028-02-29", "2029-02-28", "2030-02-28", "2031-02-28", "2032-02-29"]);
        assert_eq!(dates("2 weeks", "2026-12-25", 3), ["2026-12-25", "2027-01-08", "2027-01-22"]);
        assert_eq!(dates("10 days", "2026-12-25", 2), ["2026-12-25", "2027-01-04"]);
        // 2027-01-01 is a Friday.
        assert_eq!(dates("weekday", "2026-12-31", 4), ["2026-12-31", "2027-01-01", "2027-01-04", "2027-01-05"]);
        for (text, words) in [("Weeks", "week"), ("1 month", "month"), ("12 months", "year"), ("7 days", "week"), ("weekday", "weekday")] {
            assert_eq!(Every::read(text).unwrap().words(), words);
        }
        assert!(["", "0 days", "2 weekdays", "fortnight", "-1 day", "9999 days", "2  "].iter().all(|text| Every::read(text).is_err()));
    }

    #[test]
    fn rc_01_the_next_issue_waits_for_the_last_one_and_its_date() {
        let mut one = Repeat { key: "R1".into(), every: "week".into(), first: "2027-01-01".into(), ..Repeat::default() };
        let due = |next: &str, missed: &[&str]| Standing::Due { next: next.into(), missed: missed.iter().map(|date| (*date).to_owned()).collect() };
        assert_eq!(one.standing(false, "2027-01-10"), Ok(due("2027-01-15", &[])), "nothing was missed before the first");
        one.last = Some("2027-01-01".into());
        assert_eq!(one.standing(true, "2027-01-20"), Ok(Standing::Open { next: "2027-01-22".into() }));
        assert_eq!(one.standing(false, "2027-01-01"), Ok(Standing::Early { from: "2027-01-02".into(), next: "2027-01-08".into() }));
        assert_eq!(one.standing(false, "2027-01-02"), Ok(due("2027-01-08", &[])));
        assert_eq!(one.standing(false, "2027-01-08"), Ok(due("2027-01-08", &[])));
        assert_eq!(one.standing(false, "2027-01-20"), Ok(due("2027-01-22", &["2027-01-08", "2027-01-15"])));
        one.ended = Some(Time(0));
        assert_eq!(one.standing(false, "2027-01-20"), Ok(Standing::Ended));
    }
}
