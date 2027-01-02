//! What the tab with the figures says, as areas with rows. Each row that counts issues opens them, so the same list serves the keys, the
//! mouse and the drawing (UI-44).
use super::{
    app::{Item, Shown},
    draw::{Stage, ago, due, pie, since},
    page::clean,
};
use crate::{
    rules::PRIORITIES,
    work::{ENOUGH, PERIODS, Period, Speed},
};

/// What an area draws above its rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Picture {
    Nothing,
    /// Created against finished.
    Flow,
    /// How many are open.
    Open,
    Calendar,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Sign {
    Nothing,
    Stage(Stage),
    Priority(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// What it leads to. None only says something.
    pub item: Option<Item>,
    pub sign: Sign,
    pub words: String,
    /// At the right edge.
    pub value: String,
    /// For a bar: its length, and the longest one beside it.
    pub bar: Option<(usize, usize)>,
    /// The issues that it counts.
    pub issues: Vec<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub title: String,
    pub picture: Picture,
    pub entries: Vec<Entry>,
}

impl Entry {
    fn says(words: impl Into<String>, value: impl Into<String>) -> Self {
        Self { item: None, sign: Sign::Nothing, words: words.into(), value: value.into(), bar: None, issues: Vec::new() }
    }

    /// Gets its place when all of them are known.
    fn counts(words: impl Into<String>, issues: &[u64]) -> Self {
        Self { item: Some(Item::Figure(0)), issues: issues.to_vec(), ..Self::says(words, issues.len().to_string()) }
    }

    fn with(self, stage: Stage) -> Self {
        Self { sign: Sign::Stage(stage), ..self }
    }

    fn bar(self, most: usize) -> Self {
        Self { bar: Some((self.issues.len(), most)), ..self }
    }
}

pub fn time(period: usize) -> String {
    PERIODS.get(period).copied().flatten().map_or_else(|| "since the beginning".into(), |days| format!("last {days} days"))
}

/// In the order of what somebody asks first. An area without anything to say is left out.
pub fn areas(shown: &Shown, period: usize) -> Vec<Area> {
    let figures = &shown.figures;
    let Some(now) = figures.periods.get(period) else { return Vec::new() };
    let tracker = &shown.tracker;
    let area = |title: &str, picture, entries| Area { title: title.into(), picture, entries };
    let most = |sizes: &mut dyn Iterator<Item = usize>| sizes.max().unwrap_or_default();
    let title = |number: u64| shown.issues.iter().find(|issue| issue.number == number).map(|issue| clean(&issue.title)).unwrap_or_default();
    let issue = |number: u64, stage: Stage, value: String| Entry {
        item: Some(Item::Issue(number)),
        ..Entry::says(format!("{}  {}", tracker.name(number), title(number)), value).with(stage)
    };
    let stage = |number: u64| shown.issues.iter().find(|issue| issue.number == number).map_or(Stage::Ready, |issue| Stage::of_state(tracker, &issue.state));
    let busiest = most(&mut now.weeks.iter().map(|(_, issues)| issues.len()));
    let state = most(&mut figures.states.iter().map(|(_, issues)| issues.len()));
    let priority = most(&mut figures.priorities.iter().map(|(_, issues)| issues.len()));
    let mut flow = vec![Entry::counts("created", &now.created).with(Stage::Ready), Entry::counts("finished", &now.finished).with(Stage::Done)];
    flow.extend((!now.canceled.is_empty()).then(|| Entry::counts("dropped", &now.canceled).with(Stage::Dropped)));
    let open: Vec<u64> = figures.states.iter().flat_map(|(_, issues)| issues).copied().collect();
    let mut areas = vec![
        area("Created and finished", Picture::Flow, flow),
        // A bar for each of many weeks would be a page of its own.
        area("Finished each week", Picture::Nothing, weeks(now, busiest)),
        area("Milestones", Picture::Nothing, milestones(shown)),
        area("Open issues", Picture::Open, vec![Entry::counts("open now", &open)]),
        area("In the same state for longest", Picture::Nothing, {
            let entry = |(number, at): &(u64, _)| issue(*number, stage(*number), since(shown.now, *at));
            figures.oldest.iter().map(entry).collect()
        }),
        area("Most others wait for", Picture::Nothing, {
            figures.blocking.iter().map(|(number, behind)| issue(*number, stage(*number), format!("blocks {behind}"))).collect()
        }),
        area("By state", Picture::Nothing, {
            let entry =
                |(key, issues): &(String, Vec<u64>)| Entry::counts(clean(tracker.state_name(key)), issues).with(Stage::of_state(tracker, key)).bar(state);
            figures.states.iter().map(entry).collect()
        }),
        area("By priority", Picture::Nothing, {
            let name = |priority: u8| PRIORITIES.get(usize::from(priority)).copied().filter(|name| !name.is_empty()).unwrap_or("none");
            let entry = |(priority_of, issues): &(u8, Vec<u64>)| Entry {
                sign: Sign::Priority(*priority_of),
                ..Entry::counts(name(*priority_of), issues).bar(priority)
            };
            figures.priorities.iter().map(entry).collect()
        }),
        area("People", Picture::Nothing, {
            let entry = |person: &crate::work::Person| {
                let all: Vec<u64> = person.working.iter().chain(&person.finished).copied().collect();
                let value = format!("{} in progress, {} finished", person.working.len(), person.finished.len());
                Entry { value, ..Entry::counts(clean(&person.name), &all) }
            };
            now.people.iter().map(entry).collect()
        }),
        area("Time for an issue", Picture::Nothing, times(now)),
        area("Activity", Picture::Calendar, vec![Entry::counts("changed within seven days", &figures.changed)]),
        area("Files that several open issues touch", Picture::Nothing, {
            figures.files.iter().map(|(file, issues)| Entry::counts(clean(file), issues)).collect()
        }),
    ];
    // Flow and activity are empty until there is an issue, and then nothing else says anything either.
    areas.retain(|area| area.entries.iter().any(|entry| !entry.issues.is_empty() || entry.item != Some(Item::Figure(0))));
    let counted = areas.iter_mut().flat_map(|area| &mut area.entries).filter(|entry| entry.item == Some(Item::Figure(0)));
    counted.enumerate().for_each(|(place, entry)| entry.item = Some(Item::Figure(place)));
    areas
}

fn weeks(now: &Period, busiest: usize) -> Vec<Entry> {
    const MOST: usize = 8;
    let some = now
        .weeks
        .iter()
        .rev()
        .take(MOST)
        .map(|(monday, issues)| Entry::counts(format!("from {}", &monday.to_string()[5..10]), issues).with(Stage::Done).bar(busiest));
    some.collect()
}

fn milestones(shown: &Shown) -> Vec<Entry> {
    let open = shown.milestones.iter().filter(|progress| progress.milestone.closed.is_none() && !progress.open.is_empty());
    let entry = |progress: &crate::work::Progress| {
        let speed = shown.figures.speeds.get(&progress.milestone.number).copied().unwrap_or_default();
        let value = format!("{} {}/{}", pie(progress.done, progress.all), progress.done, progress.all);
        let first = Entry {
            item: Some(Item::Milestone(progress.milestone.number)),
            ..Entry::says(format!("{}  {}", progress.milestone.name(), clean(&progress.milestone.title)), value)
        };
        let more = [Some(forecast(speed, progress.open.len())), due(shown, progress)];
        std::iter::once(first).chain(more.into_iter().flatten().map(|words| Entry::says(format!("    {words}"), "")))
    };
    open.flat_map(entry).collect()
}

/// A forecast never stands without what it is made of.
fn forecast(speed: Speed, left: usize) -> String {
    let days = |days: u64| if days == 1 { "1 day".into() } else { format!("{days} days") };
    match speed.until(left) {
        Some(more) => {
            format!("about {} more: {} finished in the last {}", days(more), speed.finished, days(speed.days))
        }
        None if speed.finished == 0 => format!("no forecast, as none of its issues was finished in the last {}", days(speed.days)),
        None => format!("no forecast from only {} finished in the last {}", speed.finished, days(speed.days)),
    }
}

fn times(now: &Period) -> Vec<Entry> {
    let stats = &now.stats;
    let times = [(stats.total_time, "from new to done"), (stats.agent_time, "with the agent"), (stats.waiting_time, "waiting for a person")];
    let mut times: Vec<_> = times.into_iter().filter_map(|(time, words)| Some(Entry::says(words, ago(time?)))).collect();
    if !times.is_empty() {
        let few = if now.finished.len() < ENOUGH { ", too few to go by" } else { "" };
        times.push(Entry::counts(format!("median of these finished issues{few}"), &now.finished));
    }
    times
}

/// The issues behind a row, and its name.
pub fn behind(shown: &Shown, period: usize, place: usize) -> Option<(String, Vec<u64>)> {
    let found = areas(shown, period).into_iter().find_map(|area| {
        let entry = area.entries.into_iter().find(|entry| entry.item == Some(Item::Figure(place)))?;
        Some((area.title, entry.words, entry.issues))
    });
    found.map(|(title, words, issues)| (if words == "open now" { title } else { format!("{title}: {words}") }, issues))
}
