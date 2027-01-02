//! The settings of the project: from one list to the next, back again, and what is stored from there.
use super::{App, Effect, Said};
use crate::tui::{
    decide::{Dialog, Means, Order, Pick, What},
    settings::{Ask, At, Facts, Go},
};
use tui_input::Input;

/// Where somebody is in the settings.
#[derive(Clone, Debug, Default)]
pub struct Visit {
    /// The list that is open, or that the question leads back to.
    at: Option<At>,
    /// What was typed and is not stored yet, for a way back or a refusal.
    typed: Option<(Ask, String)>,
}

impl App {
    pub(super) fn settings(&mut self) -> Vec<Effect> {
        self.visit.typed = None;
        self.asked_about.clear();
        self.open_setting(At::All);
        Vec::new()
    }

    fn facts(&self) -> Option<Facts<'_>> {
        let shown = self.shown.as_ref()?;
        let rows = [&shown.work, &shown.backlog].into_iter().flat_map(|page| &page.sections).flat_map(|section| &section.rows);
        let open: std::collections::BTreeMap<u64, _> = rows.filter(|row| row.issue.is_open()).map(|row| (row.issue.number, &row.issue)).collect();
        Some(Facts { tracker: &shown.tracker, open: open.into_values().collect(), member: &shown.member })
    }

    /// The row from which somebody has come is chosen on the way back.
    fn open_setting(&mut self, at: At) {
        let Some(facts) = self.facts() else { return };
        let choices = at.choices(&facts);
        let came = self.visit.at.as_ref().filter(|before| before.back().as_ref() == Some(&at));
        let is_from = |means: &Means| matches!((means, came), (Means::Setting(go), Some(before)) if matches!(&**go, Go::Open(to) if to == before));
        let is_now = |words: &str| matches!(at, At::Rule(_)) && words.ends_with("as it is now");
        let row = choices.iter().position(|choice| is_from(&choice.means) || is_now(&choice.words)).unwrap_or_default();
        self.visit.at = Some(at);
        self.dialog = Some(Dialog::Choose { what: Pick::Setting, choices, narrow: Input::default(), row });
    }

    pub(super) fn go_setting(&mut self, go: Go) -> Vec<Effect> {
        match go {
            Go::Open(at) => self.open_setting(at),
            Go::Ask(ask) => {
                let text = self.shown.as_ref().map(|shown| ask.present(&shown.tracker)).unwrap_or_default();
                self.ask_setting(ask, text, None);
            }
            Go::Sure(change, said, more) => {
                let more = if more.is_empty() { String::new() } else { format!(". {more}") };
                let words = format!("Store this for everybody: {said}{more}");
                self.dialog = Some(Dialog::Sure { order: Order::Setting { change: Box::new(change), said }, words });
            }
        }
        Vec::new()
    }

    fn ask_setting(&mut self, ask: Ask, text: String, wrong: Option<String>) {
        self.visit.typed = None;
        self.dialog = Some(Dialog::Write { what: What::Setting(ask), input: Input::new(text), wrong });
    }

    pub(super) fn setting_written(&mut self, ask: &Ask, text: &str) -> Result<Vec<Effect>, String> {
        let Some(facts) = self.facts() else { return Ok(Vec::new()) };
        let Some(go) = ask.goes(&facts, text)? else {
            self.message = Some(Said::no("nothing has changed".into()));
            self.back_to_setting();
            return Ok(Vec::new());
        };
        let effects = self.go_setting(go);
        self.visit.typed = Some((ask.clone(), text.to_owned()));
        Ok(effects)
    }

    /// What the title of the box says.
    pub(super) fn setting_title(&self) -> Option<String> {
        let tracker = &self.shown.as_ref()?.tracker;
        match &self.dialog {
            Some(Dialog::Choose { what: Pick::Setting, .. }) => self.visit.at.as_ref().map(|at| at.title(tracker)),
            Some(Dialog::Write { what: What::Setting(ask), .. }) => Some(ask.title(tracker)),
            _ => None,
        }
    }

    /// One step back, if it is a box of the settings that is closed.
    pub(super) fn leaves_setting(&mut self) -> bool {
        match &self.dialog {
            Some(Dialog::Choose { what: Pick::Setting, .. }) => {
                let Some(back) = self.visit.at.as_ref().and_then(At::back) else { return false };
                self.open_setting(back);
            }
            Some(Dialog::Write { what: What::Setting(_), .. }) => self.back_to_setting(),
            Some(Dialog::Sure { order: Order::Setting { .. }, .. }) => match self.visit.typed.take() {
                Some((ask, text)) => self.ask_setting(ask, text, None),
                None => self.back_to_setting(),
            },
            _ => return false,
        }
        true
    }

    pub(super) fn back_to_setting(&mut self) {
        if let Some(at) = self.visit.at.clone() {
            self.open_setting(at);
        }
    }

    /// The list from which a value was changed, and not the one with its values: there the new one is seen with all others.
    pub(super) fn after_setting(&mut self) {
        if let Some(At::Rule(_) | At::Kinds | At::Scopes | At::Into(_) | At::Member(_)) = self.visit.at
            && let Some(back) = self.visit.at.as_ref().and_then(At::back)
        {
            return self.open_setting(back);
        }
        self.back_to_setting();
    }

    /// What was typed is not needed any more.
    pub(super) fn visit_stored(&mut self) {
        self.visit.typed = None;
    }

    /// It was refused, so it is corrected where it was typed.
    pub(super) fn setting_refused(&mut self, why: &str) -> bool {
        let Some((ask, text)) = self.visit.typed.take() else { return false };
        self.ask_setting(ask, text, Some(why.into()));
        true
    }

    /// The open list says what has been read last. What was typed to find a row and the row itself stay.
    pub(super) fn renew_setting(&mut self) {
        let (Some(at), Some(facts)) = (self.visit.at.clone(), self.facts()) else { return };
        if !matches!(self.dialog, Some(Dialog::Choose { what: Pick::Setting, .. })) {
            return;
        }
        if !at.is_known(facts.tracker) {
            return self.open_setting(at.back().unwrap_or(At::All));
        }
        let new = at.choices(&facts);
        if let Some(Dialog::Choose { choices, row, .. }) = &mut self.dialog {
            (*choices, *row) = (new, *row);
        }
        let last = self.dialog.as_ref().map_or(0, |dialog| dialog.visible().len()).saturating_sub(1);
        if let Some(Dialog::Choose { row, .. }) = &mut self.dialog {
            *row = (*row).min(last);
        }
    }
}
