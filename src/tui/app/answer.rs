//! What a key says that changes nothing. Without a word it would look broken (UI-19).
use super::{App, Effect, Item};
use crate::tui::{
    decide::{Dialog, What},
    keys::{Act, View, sign},
};
use crossterm::event::{KeyCode, KeyEvent};
use std::collections::BTreeSet;

/// Everything of the screen that a key can change by itself.
#[derive(PartialEq)]
pub(super) struct Look {
    view: View,
    /// Counted, because the first row is chosen also before anybody has said so.
    row: usize,
    opened: Vec<super::Opened>,
    over: Option<usize>,
    /// Written out, because the field of the library cannot be compared.
    dialog: String,
    selected: BTreeSet<u64>,
    filter: String,
    hold: bool,
    sections: (super::Sections, Vec<super::Fold>, Vec<super::Family>),
    works: (bool, bool, bool, Option<u64>),
}

impl App {
    pub(super) fn looks(&self) -> Look {
        Look {
            view: self.view,
            row: self.row(),
            opened: self.opened.clone(),
            over: self.over,
            dialog: format!("{:?}", self.dialog),
            selected: self.selected.clone(),
            filter: self.query(),
            hold: self.hold,
            sections: (self.by, self.folds.clone(), self.families.clone()),
            works: (self.fetching, self.sending, self.wanted, self.running),
        }
    }

    /// Why nothing has happened, or nothing if something has.
    pub(super) fn unanswered(&self, before: &Look, act: Option<Act>, key: KeyEvent, effects: &[Effect]) -> Option<String> {
        // These only read what is shown anyway. All others can be seen, or leave the screen.
        let quiet = |effect: &Effect| {
            matches!(effect, Effect::Issue(_) | Effect::Load { .. } | Effect::Documents | Effect::Commits | Effect::Alike(_) | Effect::Keep { .. })
        };
        if self.message.is_some() || !effects.iter().all(quiet) || *before != self.looks() {
            return None;
        }
        let Some(act) = act else {
            // Whoever writes sees what a key does to the text.
            let writes = matches!(self.dialog, Some(Dialog::Write { .. } | Dialog::Choose { .. } | Dialog::Check { .. } | Dialog::Keys { .. }));
            let name = if let KeyCode::Char(c) = key.code { c.to_string() } else { "this key".into() };
            let way = if self.dialog.is_some() || self.over.is_some() {
                format!("{} closes this", sign(Act::Close))
            } else {
                format!("{} shows all keys", sign(Act::Help))
            };
            return (!writes).then(|| format!("{name} does nothing here. {way}"));
        };
        let is_empty = self.dialog.is_none() && self.over.is_none() && self.opened.is_empty() && self.items().is_empty();
        if act == Act::Open && self.shown.is_some() && !self.opened.is_empty() && !self.links().is_empty() {
            return Some(format!("{} chooses an issue that is named here, and {} opens it", sign(Act::NextLink), sign(Act::Open)));
        }
        if let (Some(Item::Milestone(_)), true) = (
            self.subject(),
            matches!(act, Act::Accept | Act::SendBack | Act::Answer | Act::Plan(_) | Act::Mark | Act::Copy | Act::Document | Act::Release | Act::Ask),
        ) {
            let (edit, sort, only) = (sign(Act::Edit), sign(Act::Sort), sign(Act::Only));
            return Some(format!("that key is for issues. On a milestone {edit} edits it, {sort} closes it and {only} shows only its issues"));
        }
        if self.is_on_document()
            && !matches!(act, Act::NextLink | Act::PreviousLink | Act::Down | Act::Up | Act::PageDown | Act::PageUp | Act::First | Act::Last)
        {
            let (edit, sort) = (sign(Act::Edit), sign(Act::Sort));
            if !matches!(act, Act::View(_) | Act::Clear | Act::Refresh | Act::Open) {
                return Some(format!("that key is for issues. On a document {edit} edits it and {sort} changes its status"));
            }
        }
        let words = match act {
            _ if self.shown.is_none() => "the tracker is still being read",
            Act::View(_) => "you are here already",
            Act::Clear => "nothing is selected",
            Act::Refresh => "it is being fetched already",
            Act::NextLink | Act::PreviousLink => "no other issue is named here",
            Act::Open if !self.opened.is_empty() => "no issue is named here",
            Act::Forward if matches!(self.dialog, Some(Dialog::Write { what: What::Filter, .. })) => "no option or name begins with that",
            Act::Forward | Act::Backward => "there is no other step here",
            Act::Confirm | Act::Enter => "nothing is chosen",
            _ if is_empty && self.shown.as_ref().is_some_and(|shown| shown.filter != self.query()) => "it is still being searched. Press the key again",
            _ if is_empty => "nothing is in this list",
            Act::Down | Act::PageDown | Act::Last if self.view == View::You && self.opened.is_empty() => {
                let (agents, work) = (sign(Act::View(View::Agents)), sign(Act::View(View::Work)));
                return Some(format!("this is the end of what waits for you. {agents} shows the work of agents, and {work} what was closed"));
            }
            Act::Down | Act::PageDown | Act::Last => "this is the end",
            Act::Up | Act::PageUp | Act::First => "this is the beginning",
            Act::Left if self.view != View::Board => match self.subject() {
                Some(Item::Folded(_)) => "this is folded already",
                _ => "there is nothing here to fold",
            },
            Act::Left => "this is the first column",
            Act::Right => "this is the last column",
            _ => match self.subject() {
                Some(Item::Figure(_)) => "this counts issues. Open it first, that key is for one of them",
                Some(Item::Folded(_)) => "this section is folded, and that key is for one of its issues. Open it first",
                Some(Item::Setting(_)) => "that key is for issues, and this is a setting",
                Some(Item::Earlier) => "this leads to the closed issues, and that key is for one of them",
                Some(Item::Issue(_)) if self.about().is_none() => "this issue is still being read. Press the key again",
                _ => "there is nothing to do",
            },
        };
        Some(words.into())
    }
}
