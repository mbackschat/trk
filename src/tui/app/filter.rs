//! Choosing what to show instead of typing it. It only edits the words of the search, so that both ways are one thing and the bar always says what holds.
use super::{App, Effect, Shown};
use crate::tui::{
    complete,
    decide::{Check, Choice, Dialog, Means, Pick, Ticks},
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
}

impl Field {
    const ALL: [Self; 6] = [Self::State, Self::Label, Self::Priority, Self::Milestone, Self::Assignee, Self::Sprint];

    pub fn name(self) -> &'static str {
        match self {
            Self::State => "State",
            Self::Label => "Label",
            Self::Priority => "Priority",
            Self::Milestone => "Milestone",
            Self::Assignee => "Assignee",
            Self::Sprint => "Sprint",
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
            Self::State | Self::Priority => true,
            Self::Label => !tracker.labels.is_empty(),
            Self::Milestone => !tracker.milestones.is_empty(),
            Self::Assignee => !tracker.members.is_empty(),
            Self::Sprint => !tracker.sprints().is_empty(),
        };
        let values = shown.options.get(self.options()[0]).cloned().flatten();
        values.filter(|_| is_used).unwrap_or_default()
    }

    /// How a value is shown to people, who do not know a milestone by its number.
    fn words(self, shown: &Shown, value: &str) -> String {
        match self {
            _ if value == "none" => "none".into(),
            Self::State if value == "open" || value == "closed" => format!("all that are {value}"),
            Self::Milestone => {
                let found = shown.tracker.milestones.iter().find(|one| one.name() == value);
                found.map_or_else(|| value.to_owned(), |one| format!("{value}  {}", one.title))
            }
            _ => value.to_owned(),
        }
    }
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
        let line = |field: Field| {
            let now: Vec<String> = complete::values(&self.filter, field.options()).iter().map(|value| field.words(shown, value)).collect();
            Choice { words: format!("{:<11}{}", field.name(), now.join(", ")).trim_end().to_owned(), means: Means::Field(field) }
        };
        let choices = Field::ALL.into_iter().filter(|field| !field.known(shown).is_empty()).map(line).collect();
        self.dialog = Some(Dialog::choose(Pick::Field, choices));
        self.asked_about.clear();
        Vec::new()
    }

    /// Then the values, to tick if several are possible.
    pub(super) fn values(&mut self, field: Field) -> Vec<Effect> {
        let Some(shown) = &self.shown else { return Vec::new() };
        let now = complete::values(&self.filter, field.options());
        let mut known = field.known(shown);
        // What was typed stays to choose from, although nobody knows it here.
        known.extend(now.iter().filter(|value| !known.iter().any(|one| same(one, value))).cloned().collect::<Vec<_>>());
        let holds = |value: &String| now.iter().any(|one| same(one, value));
        self.dialog = Some(if field.takes_several() {
            let mut checks: Vec<Check> =
                known.iter().map(|value| Check { words: field.words(shown, value), key: value.clone(), now: Some(holds(value)), touched: false }).collect();
            checks.sort_by_key(|check| check.now == Some(false));
            Dialog::Check { what: Ticks::Shown(field), checks, narrow: tui_input::Input::default(), row: 0 }
        } else {
            let all = (!now.is_empty()).then(|| Choice { words: "any, so this is not looked at".into(), means: Means::Value(field, None) });
            let one = |value: &String| Choice { words: field.words(shown, value), means: Means::Value(field, Some(value.clone())) };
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
        let filter = complete::with(&self.filter, field.options(), values);
        self.narrow(filter)
    }
}
