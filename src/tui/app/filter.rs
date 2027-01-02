//! Choosing what to show instead of typing it. It only edits the words of the search, so that both ways are one thing and the bar always says what holds.
use super::{App, Effect, Shown};
use crate::{
    rules::{self, Issue},
    tui::{
        complete,
        decide::{Check, Choice, Dialog, Means, Pick, Ticks},
        figures,
    },
    work::PERIODS,
};

/// What issues can be chosen by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    State,
    Label,
    Priority,
    Milestone,
    Assignee,
    Sprint,
    /// Chooses nothing, but stands in the same words and ends with them.
    Sort,
}

impl Field {
    pub const ALL: [Self; 7] = [Self::State, Self::Label, Self::Priority, Self::Milestone, Self::Assignee, Self::Sprint, Self::Sort];

    pub fn name(self) -> &'static str {
        match self {
            Self::State => "State",
            Self::Label => "Label",
            Self::Priority => "Priority",
            Self::Milestone => "Milestone",
            Self::Assignee => "Assignee",
            Self::Sprint => "Sprint",
            Self::Sort => "Sort",
        }
    }

    /// The options of `trk ls` for it. The first one is written, and all are understood.
    fn options(self) -> &'static [&'static str] {
        match self {
            Self::State => &["--state"],
            // With several labels people mean those that have any of them.
            Self::Label => &["--any-label", "--label"],
            Self::Priority => &["--priority"],
            Self::Milestone => &["--milestone"],
            Self::Assignee => &["--assignee"],
            Self::Sprint => &["--sprint"],
            Self::Sort => &["--sort"],
        }
    }

    /// `trk ls` takes one value for the others.
    fn takes_several(self) -> bool {
        matches!(self, Self::State | Self::Label | Self::Priority)
    }

    /// What this project has of it, as the options take it.
    fn known(self, shown: &Shown) -> Vec<String> {
        let tracker = &shown.tracker;
        let is_used = match self {
            Self::State | Self::Priority | Self::Sort => true,
            Self::Label => !tracker.labels.is_empty(),
            Self::Milestone => !tracker.milestones.is_empty(),
            Self::Assignee => !tracker.members.is_empty(),
            Self::Sprint => !tracker.sprints().is_empty(),
        };
        let values = shown.options.get(self.options()[0]).cloned().flatten();
        values.filter(|_| is_used).unwrap_or_default()
    }

    /// How many issues have this value: of all for the state, and of the open ones for everything else. None where a number would say nothing.
    fn count(self, shown: &Shown, value: &str) -> Option<usize> {
        let (tracker, none) = (&shown.tracker, value == "none");
        let open = |fits: &dyn Fn(&Issue) -> bool| {
            Some(shown.work.sections.iter().flat_map(|section| &section.rows).filter(|row| row.issue.is_open() && fits(&row.issue)).count())
        };
        match self {
            Self::State => {
                let states = rules::states_named(tracker, value).ok()?;
                Some(shown.issues.iter().filter(|issue| states.contains(&issue.state)).count())
            }
            Self::Label => open(&|issue| tracker.label_names(&issue.labels).contains(value)),
            Self::Priority => {
                let place = if none { 0 } else { rules::PRIORITIES.iter().position(|name| same(name, value))? };
                open(&|issue| usize::from(issue.priority) == place)
            }
            Self::Milestone => {
                let number = tracker.milestones.iter().find(|one| one.name() == value).map(|one| one.number);
                (none || number.is_some()).then(|| open(&|issue| issue.milestone == number))?
            }
            Self::Assignee => {
                let name = if value == "me" { &shown.member } else { value };
                open(&|issue| issue.assignee.as_deref().map_or(none, |one| one.eq_ignore_ascii_case(name)))
            }
            Self::Sprint => {
                let number = if none { None } else { Some(tracker.find_sprint(value, shown.now).ok()?.number) };
                open(&|issue| tracker.sprint_of(issue, shown.now).map(|sprint| sprint.number) == number)
            }
            Self::Sort => None,
        }
    }

    /// What a search says about it, as the bar shows it. None if this project has nothing to choose there.
    pub fn now(self, shown: &Shown, filter: &str) -> Option<String> {
        let values = complete::values(filter, self.options());
        (!values.is_empty() || !self.known(shown).is_empty()).then(|| values.iter().map(|value| self.words(shown, value)).collect::<Vec<_>>().join(", "))
    }

    /// A value in the menu, with how many it would show.
    fn offer(self, shown: &Shown, value: &str) -> String {
        let words = self.words(shown, value);
        self.count(shown, value).map_or(words.clone(), |count| format!("{words} · {count}"))
    }

    /// How a value is shown to people, who do not know a milestone by its number.
    fn words(self, shown: &Shown, value: &str) -> String {
        match self {
            _ if value == "none" => "none".into(),
            Self::State if value == "open" || value == "closed" => value.to_owned(),
            Self::Sort => complete::SORTS.iter().find(|(by, _)| *by == value).map_or(value, |(_, words)| words).into(),
            Self::Milestone => {
                let found = shown.tracker.milestones.iter().find(|one| one.name() == value);
                found.map_or_else(|| value.to_owned(), |one| format!("{value}  {}", one.title))
            }
            _ => value.to_owned(),
        }
    }
}

/// Where a state stands in the menu: below `open` or `closed`, which mean all of theirs, or at the end if nobody knows it.
fn stands(shown: &Shown, value: &str) -> (usize, bool) {
    if let Some(at) = ["open", "closed"].iter().position(|word| *word == value) {
        return (at, false);
    }
    let state = rules::states_named(&shown.tracker, value).ok().and_then(|keys| shown.tracker.state(keys.first()?));
    state.map_or((2, false), |state| (usize::from(state.category.closed()), true))
}

/// `in-progress` and `In Progress` are the same to `trk ls`.
fn same(one: &str, other: &str) -> bool {
    let plain = |word: &str| word.to_lowercase().replace(['-', '_'], " ");
    plain(one) == plain(other)
}

impl App {
    /// First what to choose by, each with what holds now.
    pub(super) fn fields(&mut self) -> Vec<Effect> {
        let Some(shown) = &self.shown else { return Vec::new() };
        let query = self.query();
        let line = |field: Field| {
            let now: Vec<String> = complete::values(&query, field.options()).iter().map(|value| field.words(shown, value)).collect();
            Choice { words: format!("{:<11}{}", field.name(), now.join(", ")).trim_end().to_owned(), means: Means::Field(field) }
        };
        let choices = Field::ALL.into_iter().filter(|field| !field.known(shown).is_empty()).map(line).collect();
        self.dialog = Some(Dialog::choose(Pick::Field, choices));
        self.asked_about.clear();
        Vec::new()
    }

    /// Which time the figures are about.
    pub(super) fn periods(&mut self) -> Vec<Effect> {
        let choices = (0..PERIODS.len()).map(|place| Choice { words: figures::time(place), means: Means::Period(place) }).collect();
        self.dialog = Some(Dialog::Choose { what: Pick::Period, choices, narrow: tui_input::Input::default(), row: self.period });
        self.asked_about.clear();
        Vec::new()
    }

    /// Then the values, to tick if several are possible.
    pub(super) fn values(&mut self, field: Field) -> Vec<Effect> {
        let Some(shown) = &self.shown else { return Vec::new() };
        let now = complete::values(&self.query(), field.options());
        let mut known = field.known(shown);
        // What was typed stays to choose from, although nobody knows it here.
        known.extend(now.iter().filter(|value| !known.iter().any(|one| same(one, value))).cloned().collect::<Vec<_>>());
        let holds = |value: &String| now.iter().any(|one| same(one, value));
        self.dialog = Some(if field.takes_several() {
            if field == Field::State {
                known.sort_by_key(|value| stands(shown, value));
            }
            let mut checks: Vec<Check> =
                known.iter().map(|value| Check { words: field.offer(shown, value), key: value.clone(), now: Some(holds(value)), touched: false }).collect();
            let mut row = 0;
            if field == Field::State {
                for check in checks.iter_mut().filter(|check| matches!(stands(shown, &check.key), (_, true))) {
                    check.words.insert_str(0, "  ");
                }
                row = checks.iter().position(|check| check.now == Some(true)).unwrap_or_default();
            } else {
                checks.sort_by_key(|check| check.now == Some(false));
            }
            Dialog::Check { what: Ticks::Shown(field), checks, narrow: tui_input::Input::default(), row }
        } else {
            let all = (!now.is_empty()).then(|| Choice {
                words: if field == Field::Sort { "as each tab has it" } else { "any, so this is not looked at" }.into(),
                means: Means::Value(field, None),
            });
            let one = |value: &String| Choice { words: field.offer(shown, value), means: Means::Value(field, Some(value.clone())) };
            Dialog::choose(Pick::Value(field), all.into_iter().chain(known.iter().map(one)).collect())
        });
        Vec::new()
    }

    /// `Enter` without a tick means the marked line, because most often it is one value that is looked for.
    pub(super) fn ticked(&mut self, field: Field) -> Vec<Effect> {
        if let Some(Dialog::Check { checks, .. }) = &self.dialog
            && !checks.iter().any(|check| check.touched)
        {
            match self.pointed() {
                Some(place) if checks[place].now != Some(true) => self.toggle(),
                _ => return self.fields(),
            }
        }
        let Some(Dialog::Check { checks, .. }) = &self.dialog else { return Vec::new() };
        let values: Vec<String> = checks.iter().filter(|check| check.now == Some(true)).map(|check| check.key.clone()).collect();
        self.show_only(field, &values)
    }

    /// Replaces what the search says about this, and leaves the rest as it was written.
    pub(super) fn show_only(&mut self, field: Field, values: &[String]) -> Vec<Effect> {
        if field == Field::Sort {
            self.sort = values.first().cloned();
        }
        let filter = complete::with(&self.filter, field.options(), values);
        self.narrow(filter)
    }
}
