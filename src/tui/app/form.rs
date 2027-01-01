//! A new issue, with all its fields in sight. `Enter` stores it from each of them, so that one idea takes one line and two keys.
use super::{App, Effect, Shown};
use crate::{
    rules::state,
    tui::{
        decide::{self, Check, Choice, Dialog, Matter, Means, Pick, Ticks, What},
        page::clean,
    },
};
use tui_input::Input;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Title,
    When,
    Priority,
    Why,
    Points,
    Labels,
    Place,
    Due,
}

impl Part {
    /// In the order in which `Tab` goes through them: what decides about the work comes before what explains it.
    const ALL: [Self; 8] = [Self::Title, Self::When, Self::Priority, Self::Why, Self::Points, Self::Labels, Self::Place, Self::Due];

    pub fn name(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::When => "For",
            Self::Priority => "Priority",
            Self::Why => "Why",
            Self::Points => "Done when",
            Self::Labels => "Labels",
            Self::Place => "Milestone",
            Self::Due => "Due",
        }
    }

    /// What to write there, as long as nothing is.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Title => "what it is about",
            Self::Why => "what is better afterwards",
            Self::Points => "one point in each line",
            Self::Due => "a date such as 2027-01-31",
            _ => "none",
        }
    }

    fn text(self) -> Option<What> {
        Some(match self {
            Self::Title => What::Title,
            Self::Why => What::Text,
            Self::Points => What::Points,
            Self::Due => What::Due,
            _ => return None,
        })
    }

    /// What can be chosen. The first letter of a priority, of now and of later is enough.
    fn choices(self, shown: &Shown) -> Vec<Choice> {
        let state = |words: &str, key: &str| Choice { words: format!("{words}: {}", shown.tracker.state_name(key)), means: Means::State(key.into()) };
        match self {
            Self::When => vec![state("now", state::TODO), state("later", state::BACKLOG)],
            Self::Priority => {
                let names = ["none", "urgent", "high", "medium", "low"];
                names.into_iter().zip(0..).map(|(name, priority)| Choice { words: name.into(), means: Means::Priority(priority) }).collect()
            }
            Self::Place => decide::places(&shown.tracker),
            _ => Vec::new(),
        }
    }
}

impl App {
    /// The field of a new issue that has the keys, if one is being written.
    pub fn part(&self) -> Option<Part> {
        match self.dialog.as_ref()? {
            Dialog::Write { what, .. } => Part::ALL.into_iter().find(|part| part.text().as_ref() == Some(what)),
            Dialog::Choose { what: Pick::New(part), .. } => Some(*part),
            Dialog::Check { what: Ticks::New, .. } => Some(Part::Labels),
            _ => None,
        }
    }

    /// Those that this project can use, each with what it has now.
    pub fn form(&self) -> Vec<(Part, String)> {
        let Some(shown) = &self.shown else { return Vec::new() };
        let words = |part: Part, means: &Means| part.choices(shown).into_iter().find(|choice| choice.means == *means).map(|choice| choice.words);
        let value = |part: Part| match part {
            Part::When => words(part, &self.draft.state),
            Part::Priority => words(part, &Means::Priority(self.draft.priority)),
            Part::Place => Some(words(part, &self.draft.place).filter(|_| self.draft.place != Means::Nowhere).unwrap_or_default()),
            Part::Labels => Some(self.draft.labels.iter().map(|key| shown.tracker.label_name(key)).collect::<Vec<_>>().join(", ")),
            _ => Some(self.text_of(part).lines().collect::<Vec<_>>().join(" · ")),
        };
        self.parts().into_iter().map(|part| (part, clean(&value(part).unwrap_or_default()))).collect()
    }

    fn parts(&self) -> Vec<Part> {
        // Texts can be written before the tracker has been read.
        let Some(shown) = &self.shown else { return Part::ALL.into_iter().filter(|part| part.text().is_some()).collect() };
        let is_used = |part: &Part| match part {
            Part::Labels => shown.tracker.labels.iter().any(|key| shown.tracker.assignable(key).is_ok()),
            Part::Place => part.choices(shown).len() > 1,
            _ => true,
        };
        Part::ALL.into_iter().filter(is_used).collect()
    }

    fn text_of(&self, part: Part) -> String {
        part.text().and_then(|what| what.place(&[])).and_then(|place| self.drafts.get(&place).cloned()).unwrap_or_default()
    }

    pub(super) fn begin_new(&mut self) -> Vec<Effect> {
        self.ask(Part::Title);
        self.look_alike()
    }

    fn ask(&mut self, part: Part) {
        if let Some(what) = part.text() {
            self.write(Vec::new(), what);
            return;
        }
        let Some(shown) = &self.shown else { return };
        self.asked_about.clear();
        self.dialog = Some(if part == Part::Labels {
            let known = shown.tracker.labels.iter().filter(|key| shown.tracker.assignable(key).is_ok());
            let check = |key: &String| Check {
                words: shown.tracker.label_name(key).to_owned(),
                key: key.clone(),
                now: Some(self.draft.labels.contains(key)),
                touched: false,
            };
            Dialog::Check { what: Ticks::New, checks: known.map(check).collect(), narrow: Input::default(), row: 0 }
        } else {
            let now = match part {
                Part::When => self.draft.state.clone(),
                Part::Priority => Means::Priority(self.draft.priority),
                _ => self.draft.place.clone(),
            };
            let choices = part.choices(shown);
            let row = choices.iter().position(|choice| choice.means == now).unwrap_or_default();
            Dialog::Choose { what: Pick::New(part), choices, narrow: Input::default(), row }
        });
    }

    /// What the field with the keys says now belongs to the new issue, whichever key comes next.
    fn take(&mut self) -> Vec<Effect> {
        let pointed = self.pointed();
        match &self.dialog {
            Some(Dialog::Choose { what: Pick::New(_), choices, .. }) => match pointed.map(|place| choices[place].means.clone()) {
                Some(Means::Priority(priority)) => self.draft.priority = priority,
                Some(state @ Means::State(_)) => self.draft.state = state,
                Some(place) => self.draft.place = place,
                None => {}
            },
            Some(Dialog::Check { what: Ticks::New, checks, .. }) => {
                self.draft.labels = checks.iter().filter(|check| check.now == Some(true)).map(|check| check.key.clone()).collect();
            }
            _ => return self.keep().into_iter().collect(),
        }
        Vec::new()
    }

    /// The next field, and after the last one the first.
    pub(super) fn step(&mut self, forward: bool) -> Vec<Effect> {
        let Some(here) = self.part() else { return Vec::new() };
        let mut effects = self.take();
        let parts = self.parts();
        let at = parts.iter().position(|part| *part == here).unwrap_or_default();
        self.ask(parts[(at + if forward { 1 } else { parts.len() - 1 }) % parts.len()]);
        effects.extend(self.look_alike());
        effects
    }

    /// Whatever field it is stored from. What is missing is asked for where it belongs.
    pub(super) fn store_new(&mut self) -> Vec<Effect> {
        let mut effects = self.take();
        let (title, due) = (self.text_of(Part::Title), self.text_of(Part::Due));
        let is_date = due.trim().is_empty() || crate::rules::days_until(due.trim(), "2027-01-01").is_some();
        for (part, why) in [
            (Part::Title, title.trim().is_empty().then(|| "It needs a title".to_owned())),
            (Part::Due, (!is_date).then(|| "It needs a date such as 2027-01-31, or nothing".into())),
        ] {
            if why.is_some() {
                self.ask(part);
                if let Some(Dialog::Write { wrong, .. }) = &mut self.dialog {
                    *wrong = why;
                }
                return effects;
            }
        }
        let Some(shown) = &self.shown else { return effects };
        let (why, points) = (self.text_of(Part::Why), self.text_of(Part::Points));
        let decided = decide::new(&shown.tracker, &[&title, &why, &points, &due].map(|text| text.trim()), &self.draft);
        let texts = [(Part::Title, title), (Part::Why, why), (Part::Points, points), (Part::Due, due)];
        let texts = texts.into_iter().filter_map(|(part, text)| Some((part.text()?.place(&[])?, text))).collect();
        self.dialog = None;
        self.unsaved = Some(std::mem::take(&mut self.draft));
        effects.extend(self.collect(vec![(Matter::New, decided)], texts));
        effects
    }
}
