//! What can be done here now: the keys in the last lines, and the list of all keys, from which each can be run (UI-45).
use super::{App, Effect, Item, Message, said::Said, said::Tone, sections::Around};
use crate::{
    rules::{Action, Reason},
    tui::{
        decide::{Dialog, Pick, Ticks, What},
        keys::{self, Act, Binding, Place, Plan, View},
    },
};
use tui_input::Input;

/// A line in the list of all keys.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyLine {
    pub place: Place,
    /// Its place in the table.
    pub binding: usize,
    /// The key and what it does, as they can be searched.
    pub words: String,
    /// Why it does nothing now.
    pub why: Option<String>,
}

impl App {
    /// Whether a key is worth its place in the last lines. The list of all keys has the others.
    pub fn offers(&self, act: Act) -> bool {
        let on_milestone = matches!(self.subject(), Some(Item::Milestone(_)));
        let plans = matches!(self.view, View::Work | View::Backlog | View::Milestones | View::Order | View::Board | View::Sprint);
        let rows = self.meant();
        let all = |action: Action| !rows.is_empty() && rows.iter().all(|row| row.may(action));
        match act {
            // Open points are asked about, if it is only one.
            Act::Accept | Act::SendBack if self.decides_document() => true,
            Act::Accept if !self.recorded().is_empty() => true,
            Act::Sort | Act::Edit if self.is_on_document() => act == Act::Edit || self.decides_document(),
            Act::Accept => all(Action::Accept) || matches!(rows.as_slice(), [row] if matches!(row.can.get(&Action::Accept), Some(Err(Reason::OpenPoints(_))))),
            Act::SendBack => all(Action::SendBack),
            Act::Answer => !rows.is_empty(),
            Act::Sort => on_milestone || all(Action::Move),
            Act::Plan(Plan::Labels) if self.shown.as_ref().is_some_and(|shown| shown.tracker.labels.is_empty()) => false,
            Act::Plan(_) => plans && !rows.is_empty(),
            Act::Edit => on_milestone || rows.len() == 1,
            Act::Only => on_milestone,
            Act::NextLink => !self.links().is_empty(),
            Act::Open if !self.opened.is_empty() => !self.links().is_empty(),
            Act::Left if self.view != View::Board => self.around().is_some(),
            Act::Open | Act::Left | Act::Right => !self.items().is_empty(),
            Act::MoveRight => !rows.is_empty(),
            Act::NewMilestone => self.view == View::Milestones,
            Act::New => self.view != View::Settings,
            Act::Fields => self.view == View::Figures && self.opened.is_empty(),
            Act::TakeBack => !self.collected().is_empty() || !self.stored.is_empty(),
            _ => true,
        }
    }

    /// What a key does here, where that can be said better than for everywhere.
    pub fn does(&self, binding: &Binding) -> &'static str {
        let on_milestone = matches!(self.subject(), Some(Item::Milestone(_)));
        match (binding.act, &self.dialog) {
            (Act::Open, None) if matches!(self.subject(), Some(Item::Folded(_))) => "open the section",
            (Act::Open | Act::Edit | Act::Editor, None) if matches!(self.subject(), Some(Item::Setting(_))) => "change it",
            (Act::Left, None) if self.view != View::Board => match self.around() {
                Some(Around::Parts { .. }) => "fold its parts",
                Some(Around::Parent { .. }) => "fold these parts",
                Some(Around::Section(_)) => "fold the section",
                None => binding.words,
            },
            (Act::Sort, None) if on_milestone => "close it",
            (Act::SendBack, None) if self.decides_document() => "reject it",
            (Act::Accept, None) if !self.recorded().is_empty() => "confirm it",
            (Act::Answer, None) if !self.recorded().is_empty() => "correct it",
            (Act::Sort, None) if self.is_on_document() => "change its status",
            (Act::Edit | Act::Editor, None) if self.is_on_document() => "edit it",
            (Act::Edit, None) if on_milestone => "edit it",
            (Act::Fields, None) if self.view == View::Figures && self.opened.is_empty() => "choose the time",
            _ if self.part().is_some() => binding.words,
            (Act::Enter, Some(Dialog::Write { what, .. })) => match what {
                What::Answer(_) => "answer",
                What::GoOn => "let it go on",
                What::Comment => "comment",
                What::Ask => "ask",
                What::SendBack => "send it back",
                What::Despite(_) => "accept it",
                What::Unfinished(_) => "call it done",
                What::Cancel(_) => "drop it",
                What::Later => "put it off",
                What::Document(_) => "propose it",
                What::Title | What::Text | What::Points | What::Due | What::Filter | What::Setting(_) => binding.words,
            },
            (Act::Enter, Some(Dialog::Check { what, .. })) => match what {
                Ticks::Of(_) => "set them",
                Ticks::Shown(_) => "show these",
                Ticks::New => binding.words,
            },
            (Act::Enter, Some(Dialog::Choose { what, .. })) => match what {
                Pick::State => "move it there, letters search",
                Pick::Priority | Pick::Milestone | Pick::Sprint | Pick::Owner => "set it, letters search",
                Pick::Value(_) | Pick::Period => "show it, letters search",
                Pick::Sections => "take it, letters search",
                Pick::Copy => "copy it, letters search",
                Pick::Status => "write it into the file",
                Pick::Elsewhere => "open it, letters search",
                Pick::Same | Pick::Field | Pick::New(_) | Pick::End | Pick::Setting => binding.words,
            },
            _ => binding.words,
        }
    }

    /// All keys, first those that work here. Each of these is tried on a copy of everything, so that no rule is repeated and none is forgotten.
    pub(super) fn all_keys(&mut self) {
        let (here, editor) = (self.place(), self.shown.as_ref().map(|shown| crate::tui::page::clean(&shown.editor)).unwrap_or_default());
        let words = |binding: &Binding| match binding.act {
            Act::Editor if !editor.is_empty() => format!("{} {} in {editor}", binding.sign, binding.words),
            _ => format!("{} {}", binding.sign, self.does(binding)),
        };
        let table = || keys::KEYS.iter().enumerate();
        let mut lines: Vec<KeyLine> = table()
            .filter(|(_, binding)| binding.at.contains(&here))
            .map(|(index, binding)| KeyLine { place: here, binding: index, words: words(binding), why: self.hinders(here, binding.act) })
            .collect();
        for (place, title) in keys::PLACES.into_iter().filter(|(place, _)| *place != here) {
            // What a board has in common with a list is said once.
            let known = |binding: &Binding| matches!(place, Place::List | Place::Board | Place::Issue) && binding.at.contains(&here);
            let mut letters = title.chars();
            let why: String = letters.next().iter().flat_map(|first| first.to_lowercase()).chain(letters).collect();
            lines.extend(table().filter(|(_, binding)| binding.at.contains(&place) && !known(binding)).map(|(index, binding)| KeyLine {
                place,
                binding: index,
                words: format!("{} {}", binding.sign, binding.words),
                why: Some(why.clone()),
            }));
        }
        let row = lines.iter().position(|line| line.why.is_none()).unwrap_or_default();
        self.dialog = Some(Dialog::Keys { lines, narrow: Input::default(), row });
    }

    /// What a key would say here if it changes nothing.
    fn hinders(&self, place: Place, act: Act) -> Option<String> {
        // This list is open, so it can be. A trial would try all of them again, without an end.
        if act == Act::Help {
            return None;
        }
        let mut trial = self.clone();
        // Nothing of it is carried out. What a key wants to have done is returned, and dropped here.
        trial.update(Message::Key(keys::event(place, act)?));
        match (trial.dialog, trial.message) {
            (Some(Dialog::Note(why)), _) | (None, Some(Said { tone: Tone::No, words: why })) => Some(why),
            _ => None,
        }
    }

    /// The chosen key of the list, as if it was pressed where the list was opened.
    pub(super) fn run_key(&mut self) -> Vec<Effect> {
        let Some(Dialog::Keys { lines, row, .. }) = &self.dialog else { return Vec::new() };
        let visible = self.dialog.as_ref().map(Dialog::visible).unwrap_or_default();
        let Some(line) = visible.get(*row).and_then(|at| lines.get(*at)) else { return Vec::new() };
        let (place, act) = (line.place, keys::KEYS[line.binding].act);
        if let Some(why) = line.why.clone() {
            self.message = Some(Said::no(why));
            return Vec::new();
        }
        self.dialog = None;
        keys::event(place, act).map(|key| self.update(Message::Key(key))).unwrap_or_default()
    }
}
