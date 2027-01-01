//! A new issue, with all its fields in sight. `Enter` stores it from each of them, so that one idea takes one line and two keys.
//! Title and description of an issue are corrected in the same form.
use super::{About, App, Effect, Item, Shown};
use crate::{
    rules::{Issue, state},
    tracker::Collected,
    tui::{
        decide::{self, Check, Choice, Dialog, Matter, Means, Pick, Ticks, What},
        page::clean,
    },
};
use serde_json::{Value, json};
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
    /// How many letters the names take, with the sign before them.
    pub const ROOM: usize = 14;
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

    /// The issue whose words are corrected here, as it was when that began.
    pub fn corrects(&self) -> Option<&Issue> {
        self.asked_about.first().filter(|_| matches!(self.part(), Some(Part::Title | Part::Why)))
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
            _ => Some(self.text_of(part).lines().filter(|line| !line.trim().is_empty()).collect::<Vec<_>>().join(" · ")),
        };
        self.parts().into_iter().map(|part| (part, clean(&value(part).unwrap_or_default()))).collect()
    }

    fn parts(&self) -> Vec<Part> {
        if self.form_about != About::Issue {
            return vec![Part::Title, Part::Why, Part::Due];
        }
        if self.corrects().is_some() {
            return vec![Part::Title, Part::Why];
        }
        // Texts can be written before the tracker has been read.
        let Some(shown) = &self.shown else { return Part::ALL.into_iter().filter(|part| part.text().is_some()).collect() };
        let is_used = |part: &Part| match part {
            Part::Labels => shown.tracker.labels.iter().any(|key| shown.tracker.assignable(key).is_ok()),
            Part::Place => part.choices(shown).len() > 1,
            _ => true,
        };
        Part::ALL.into_iter().filter(is_used).collect()
    }

    pub(super) fn text_of(&self, part: Part) -> String {
        part.text().map(|what| self.beginning(&self.asked_about, &what)).unwrap_or_default()
    }

    /// The name under which this text is kept while it is not finished.
    pub(super) fn place_for(&self, about: &[Issue], what: &What) -> Option<String> {
        self.goal_place(what).or_else(|| what.place(about))
    }

    /// What was written there before, or else what is there now.
    pub(super) fn beginning(&self, about: &[Issue], what: &What) -> String {
        let draft = self.place_for(about, what).and_then(|place| self.drafts.get(&place));
        if self.goal_place(what).is_some() {
            return draft.cloned().unwrap_or_else(|| self.goal_text(what));
        }
        let field = match (what, about) {
            (What::Title, [issue]) => Some(("title", &issue.title)),
            (What::Text, [issue]) => Some(("description", &issue.description)),
            _ => None,
        };
        let Some((name, stored)) = field else { return draft.cloned().unwrap_or_else(|| Self::proposal(about, what)) };
        let decided = self.correction(about[0].number).and_then(|one| one.decision.row.get(name)?.as_str().map(str::to_owned));
        draft.cloned().or(decided).unwrap_or_else(|| stored.clone())
    }

    /// What is decided about the words of this issue and not stored, perhaps because it was refused.
    fn correction(&self, number: u64) -> Option<&Collected> {
        self.collected().iter().rfind(|one| one.decision.issue == Some(number) && decide::matter(&one.decision) == Matter::Words)
    }

    /// The words that somebody had before them when they began to write others.
    fn read(&self) -> Option<(String, Value)> {
        if self.form_about != About::Issue {
            return self.goal_read();
        }
        let issue = self.corrects()?;
        Some((format!("{} read", issue.number), json!({"title": issue.title, "description": issue.description})))
    }

    /// Whether the words of the issue have changed since somebody began to write others, perhaps days ago.
    pub fn is_overtaken(&self) -> bool {
        if self.form_about != About::Issue {
            return self.part().is_some() && self.is_goal_overtaken();
        }
        let Some((place, now)) = self.read() else { return false };
        let kept = self.drafts.get(&place).and_then(|text| serde_json::from_str::<Value>(text).ok());
        let was = kept.or_else(|| self.correction(self.corrects()?.number)?.decision.row.get("was").cloned());
        was.and_then(|was| Some(was.as_object()?.iter().any(|(field, value)| now[field] != *value))).unwrap_or_default()
    }

    /// Kept with a text that is not finished, so that it later replaces only what its author has read.
    pub(super) fn keep_read(&mut self) -> Option<Effect> {
        let (place, read) = self.read().filter(|(place, _)| !self.drafts.contains_key(place))?;
        let text = read.to_string();
        self.drafts.insert(place.clone(), text.clone());
        self.keeping += 1;
        Some(Effect::Keep { place, text })
    }

    pub(super) fn begin_correction(&mut self) -> Vec<Effect> {
        if let Some(row) = self.single() {
            self.form_about = About::Issue;
            self.asked_about = vec![row.issue];
            self.write(self.asked_about.clone(), What::Title);
        }
        Vec::new()
    }

    /// A row further in the text, and at its edge the next field.
    pub(super) fn along_rows(&mut self, down: bool) -> Vec<Effect> {
        let in_form = self.part().is_some();
        let width = self.width.saturating_sub(if in_form { Part::ROOM } else { 0 } + 1);
        let Some(Dialog::Write { input, .. }) = &mut self.dialog else { return Vec::new() };
        if decide::along_rows(input, width, down) || !in_form {
            return Vec::new();
        }
        // An arrow ends at the edge, while Tab goes round.
        let edge = if down { self.parts().last().copied() } else { Some(Part::Title) };
        if self.part() == edge { Vec::new() } else { self.step(down) }
    }

    pub(super) fn begin_new(&mut self) -> Vec<Effect> {
        self.form_about = About::Issue;
        // On a milestone a new issue is meant for it, unless one has been begun already.
        if let Some(Item::Milestone(number)) = self.subject()
            && self.draft.place == Means::Nowhere
            && self.shown.as_ref().is_some_and(|shown| shown.tracker.milestone(number).is_some_and(|goal| goal.closed.is_none()))
        {
            self.draft.place = Means::Milestone(number);
        }
        self.ask(Part::Title);
        self.look_alike()
    }

    pub(super) fn ask(&mut self, part: Part) {
        if let Some(what) = part.text() {
            let about = self.corrects().cloned();
            self.write(about.into_iter().collect(), what);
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
            _ => return self.keep(),
        }
        Vec::new()
    }

    /// The field that somebody has clicked.
    pub(super) fn step_to(&mut self, part: Part) -> Vec<Effect> {
        let mut effects = self.take();
        self.ask(part);
        effects.extend(self.look_alike());
        effects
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

    fn store_correction(&mut self, issue: &Issue) -> Vec<Effect> {
        let (title, text) = (self.text_of(Part::Title), self.text_of(Part::Why));
        if title.trim().is_empty() {
            self.ask(Part::Title);
            if let Some(Dialog::Write { wrong, .. }) = &mut self.dialog {
                *wrong = Some("It needs a title".into());
            }
            return Vec::new();
        }
        let decided = decide::correct(issue, &title, &text);
        let places = [What::Title, What::Text].into_iter().filter_map(|what| what.place(std::slice::from_ref(issue)));
        let mut texts: Vec<_> = places.zip([title, text]).collect();
        texts.extend(self.read().and_then(|(place, _)| Some((place.clone(), self.drafts.get(&place)?.clone()))));
        self.dialog = None;
        self.collect(vec![(Matter::Words, decided)], texts)
    }

    /// Whatever field it is stored from. What is missing is asked for where it belongs.
    pub(super) fn store_new(&mut self) -> Vec<Effect> {
        if self.form_about != About::Issue {
            return self.store_milestone();
        }
        let mut effects = self.take();
        if let Some(issue) = self.corrects().cloned() {
            effects.extend(self.store_correction(&issue));
            return effects;
        }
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
