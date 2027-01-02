//! Milestones, planned where they are shown: new ones, their words and date, their order, and when they end (UI-40).
use super::{App, Effect, Field, Item, Part, What, said::Said};
use crate::{
    rules::{self, Description, Milestone, MilestoneEdit},
    tui::{
        decide::{Choice, Dialog, Means, Order, Pick},
        keys::{Act, View, sign},
    },
};
use serde_json::{Value, json};

/// What the form on the screen is about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum About {
    /// A new one, or the one that is asked about.
    #[default]
    Issue,
    /// None for a new one.
    Milestone(Option<u64>),
}

impl App {
    pub(super) fn begin_milestone(&mut self) -> Vec<Effect> {
        self.begin_goal(None);
        Vec::new()
    }

    fn begin_goal(&mut self, number: Option<u64>) {
        self.form_about = About::Milestone(number);
        // What was read for a text that is still unfinished counts, perhaps from days ago.
        let now = self.goal_now();
        self.goal_was = now.map(|(place, now)| self.drafts.get(&place).and_then(|text| serde_json::from_str(text).ok()).unwrap_or(now));
        self.write(Vec::new(), What::Title);
    }

    /// Whether somebody has changed the milestone since its author read it.
    pub(super) fn is_goal_overtaken(&self) -> bool {
        self.goal_now().is_some_and(|(_, now)| self.goal_was.as_ref() != Some(&now))
    }

    /// The milestone that the form is about. None for a new one and for issues.
    fn goal(&self) -> Option<&Milestone> {
        let About::Milestone(Some(number)) = self.form_about else { return None };
        self.shown.as_ref()?.tracker.milestone(number)
    }

    fn chosen_milestone(&self) -> Option<&Milestone> {
        let Some(Item::Milestone(number)) = self.subject() else { return None };
        self.shown.as_ref()?.tracker.milestone(number)
    }

    /// The name under which an unfinished text about it is kept.
    pub(super) fn goal_place(&self, what: &What) -> Option<String> {
        let About::Milestone(number) = self.form_about else { return None };
        let field = match what {
            What::Title => "title",
            What::Text => "text",
            What::Due => "due",
            _ => return None,
        };
        Some(number.map_or_else(|| format!("milestone {field}"), |number| format!("M{number} {field}")))
    }

    pub(super) fn goal_text(&self, what: &What) -> String {
        let Some(goal) = self.goal() else { return String::new() };
        match what {
            What::Title => goal.title.clone(),
            What::Text => goal.description.clone(),
            What::Due => goal.due.clone().unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// What its author has read, to be kept under this name with an unfinished text.
    pub(super) fn goal_read(&self) -> Option<(String, Value)> {
        Some((self.goal_now()?.0, self.goal_was.clone()?))
    }

    fn goal_now(&self) -> Option<(String, Value)> {
        let goal = self.goal()?;
        Some((format!("{} read", goal.name()), json!({"title": goal.title, "description": goal.description, "due": goal.due})))
    }

    /// If the key is for the chosen milestone, this has done it.
    pub(super) fn on_milestone(&mut self, act: Act) -> Option<Vec<Effect>> {
        let goal = self.chosen_milestone()?.clone();
        Some(match act {
            Act::Edit => {
                self.begin_goal(Some(goal.number));
                Vec::new()
            }
            Act::Sort => self.end_or_reopen(&goal),
            Act::Raise | Act::Lower => self.reorder_milestone(&goal, act == Act::Raise),
            _ => return None,
        })
    }

    fn end_or_reopen(&mut self, goal: &Milestone) -> Vec<Effect> {
        let Some(shown) = &self.shown else { return Vec::new() };
        // Of all its issues, also those that a search leaves out.
        let open = shown.milestones.iter().find(|progress| progress.milestone.number == goal.number).map_or(0, |progress| progress.open.len());
        let name = goal.name();
        if goal.closed.is_none() && open > 0 {
            let (issues, them) = if open == 1 { ("issue", "it") } else { ("issues", "them") };
            self.dialog = Some(Dialog::Note(format!(
                "{name} has {open} open {issues}, so it cannot be closed yet. {} on an issue moves {them} to another milestone",
                sign(Act::Plan(crate::tui::keys::Plan::Milestone))
            )));
            return Vec::new();
        }
        let choice = |words: &str, means| Choice { words: words.into(), means };
        let mut choices = vec![if goal.closed.is_none() {
            choice("closed: it stays at the end of this tab", Means::Closed(true))
        } else {
            choice("open again", Means::Closed(false))
        }];
        choices.push(choice("archived: closed, and no longer in this tab", Means::Archived));
        self.form_about = About::Milestone(Some(goal.number));
        self.asked_about.clear();
        self.dialog = Some(Dialog::choose(Pick::End, choices));
        Vec::new()
    }

    pub(super) fn end_milestone(&mut self, means: &Means) -> Vec<Effect> {
        let edit = match means {
            Means::Closed(closed) => MilestoneEdit { closed: Some(*closed), ..MilestoneEdit::default() },
            _ => MilestoneEdit { archived: Some(true), ..MilestoneEdit::default() },
        };
        let About::Milestone(number) = self.form_about else { return Vec::new() };
        self.run(Order::Milestone { number, edit: Box::new(edit) })
    }

    /// One place up or down among the open ones, which is the order in which their work is listed and can be given out.
    fn reorder_milestone(&mut self, goal: &Milestone, up: bool) -> Vec<Effect> {
        let Some(shown) = &self.shown else { return Vec::new() };
        if self.view != View::Milestones || !self.opened.is_empty() {
            self.message = Some(Said::no(format!("{} shows the milestones, where they can be put in order", sign(Act::View(View::Milestones)))));
            return Vec::new();
        }
        if !self.filter.is_empty() {
            self.message = Some(Said::no(format!("an order needs the whole list. {} ends the search", sign(Act::Clear))));
            return Vec::new();
        }
        let open: Vec<u64> = shown.schedule().map(|(progress, _)| progress.milestone.number).collect();
        let Some(here) = open.iter().position(|number| *number == goal.number) else {
            self.message = Some(Said::no(format!("{} is closed, and only open milestones have an order", goal.name())));
            return Vec::new();
        };
        let before = match (up, here) {
            (true, 0) => None,
            (true, _) => Some(Some(open[here - 1])),
            (false, _) if here + 1 == open.len() => None,
            (false, _) => Some(open.get(here + 2).copied()),
        };
        if before.is_none() {
            self.message = Some(Said::no(format!("{} is the {} already", goal.name(), if up { "first" } else { "last" })));
            return Vec::new();
        }
        self.run(Order::Milestone { number: Some(goal.number), edit: Box::new(MilestoneEdit { before, ..MilestoneEdit::default() }) })
    }

    /// Only the issues of the chosen milestone, or of the one that the chosen issue is in, in every tab.
    pub(super) fn only_milestone(&mut self) -> Vec<Effect> {
        let number = match self.subject() {
            Some(Item::Milestone(number)) => Some(number),
            _ => self.about().and_then(|row| row.issue.milestone),
        };
        let Some(shown) = &self.shown else { return Vec::new() };
        let Some(name) = number.and_then(|number| shown.tracker.milestone(number)).map(Milestone::name) else {
            let lacks = |row: &crate::work::Row| {
                let give = sign(Act::Plan(crate::tui::keys::Plan::Milestone));
                format!("{} is in no milestone. {give} gives it one", shown.tracker.name(row.issue.number))
            };
            self.message = self.about().map(lacks).map(Said::no);
            return Vec::new();
        };
        let before = self.filter.clone();
        // Where nothing is open, only the closed issues are left to be seen.
        let over = number.is_some_and(|number| shown.milestones.iter().any(|one| one.milestone.number == number && one.open.is_empty()));
        if over && !self.filter.split_whitespace().any(|word| word == "--all") {
            self.filter = format!("--all {}", self.filter).trim_end().into();
        }
        let effects = self.show_only(Field::Milestone, std::slice::from_ref(&name));
        if self.filter == before {
            self.message = Some(Said::no(format!("only {name} is shown already. {} shows all", sign(Act::Clear))));
            return Vec::new();
        }
        effects
    }

    /// From whichever field it is stored. What was typed is kept until it has arrived, because the network can fail.
    pub(super) fn store_milestone(&mut self) -> Vec<Effect> {
        let About::Milestone(number) = self.form_about else { return Vec::new() };
        let mut effects = self.keep();
        let text = |part: Part| self.text_of(part);
        let (title, goal, due) = (text(Part::Title), text(Part::Why), text(Part::Due));
        let (title, goal, due) = (title.split_whitespace().collect::<Vec<_>>().join(" "), goal.trim_end().to_owned(), due.trim().to_owned());
        if title.is_empty() || !due.is_empty() && rules::days_until(&due, "2027-01-01").is_none() {
            let (part, why) = if title.is_empty() { (Part::Title, "It needs a title") } else { (Part::Due, "It needs a date such as 2027-01-31, or nothing") };
            self.ask(part);
            if let Some(Dialog::Write { wrong, .. }) = &mut self.dialog {
                *wrong = Some(why.into());
            }
            return effects;
        }
        // Against what stands above the form, where a change of somebody else is announced. A field that nobody has touched here stays as it is.
        let read = self.goal_now().map(|(_, now)| now);
        let was = |field: &str| read.as_ref().and_then(|read| read[field].as_str()).unwrap_or_default().to_owned();
        let edit = MilestoneEdit {
            title: (title != was("title")).then_some(title),
            description: (goal != was("description").trim_end()).then(|| Description { text: goal, read: was("description") }),
            due: (due != was("due")).then(|| if due.is_empty() { "none".into() } else { due }),
            ..MilestoneEdit::default()
        };
        if edit == MilestoneEdit::default() {
            effects.extend(self.forget_goal(number));
            self.dialog = None;
            self.message = Some(Said::no("nothing has changed".into()));
            return effects;
        }
        effects.extend(self.run(Order::Milestone { number, edit: Box::new(edit) }));
        effects
    }

    /// The texts of a form that is stored are no longer unfinished.
    pub(super) fn forget_goal(&mut self, number: Option<u64>) -> Vec<Effect> {
        let begin = number.map_or_else(|| "milestone ".to_owned(), |number| format!("M{number} "));
        let places: Vec<String> = self.drafts.keys().filter(|place| place.starts_with(&begin)).cloned().collect();
        places
            .into_iter()
            .map(|place| {
                self.drafts.remove(&place);
                self.keeping += 1;
                Effect::Keep { place, text: String::new() }
            })
            .collect()
    }

    /// A new one is chosen when it is there, as a new issue is.
    pub(super) fn choose_new_milestone(&mut self) {
        let Some(shown) = self.shown.as_ref().filter(|_| self.begun.is_some()) else { return };
        let same = |milestone: &&Milestone| milestone.removed.is_none() && Some(&milestone.title) == self.begun.as_ref();
        if let Some(number) = shown.tracker.milestones.iter().find(same).map(|milestone| milestone.number) {
            self.begun = None;
            self.chosen[View::Milestones as usize] = Some((Item::Milestone(number), 0));
        }
    }
}
