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
    /// What stood there when somebody began to write. None after a refusal that has named the present one.
    read: Option<String>,
    /// The list from which something is being stored.
    sent: Option<At>,
}

impl App {
    pub(super) fn settings(&mut self) -> Vec<Effect> {
        self.asked_about.clear();
        self.open_setting(At::All);
        Vec::new()
    }

    fn facts(&self) -> Option<Facts<'_>> {
        let shown = self.shown.as_ref()?;
        let rows = [&shown.work, &shown.backlog].into_iter().flat_map(|page| &page.sections).flat_map(|section| &section.rows);
        let open: std::collections::BTreeMap<u64, _> = rows.filter(|row| row.issue.is_open()).map(|row| (row.issue.number, &row.issue)).collect();
        Some(Facts { tracker: &shown.tracker, open: open.into_values().collect(), member: &shown.member, colors: self.theme })
    }

    /// The row from which somebody has come is chosen on the way back.
    fn open_setting(&mut self, at: At) {
        let Some(facts) = self.facts() else { return };
        let choices = at.choices(&facts);
        let came = self.visit.at.as_ref().filter(|before| before.back().as_ref() == Some(&at));
        let is_from = |means: &Means| matches!((means, came), (Means::Setting(go), Some(before)) if matches!(&**go, Go::Open(to) if to == before));
        let is_now = |words: &str| matches!(at, At::Rule(_) | At::Colors) && words.ends_with("as it is now");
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
            Go::Colors(theme) => {
                // Seen at once, and the list stays for another try.
                self.theme = theme;
                self.open_setting(At::Colors);
                return vec![Effect::Colors(theme)];
            }
            Go::Sure(change, said, more) => {
                let more = if more.is_empty() { String::new() } else { format!(". {more}") };
                let words = format!("Store this for everybody: {said}{more}");
                let read = self.shown.as_ref().and_then(|shown| change.replaces(&shown.tracker));
                self.dialog = Some(Dialog::Sure { order: Order::Setting { change: Box::new(change), said, read, typed: None }, words });
            }
        }
        Vec::new()
    }

    fn ask_setting(&mut self, ask: Ask, text: String, wrong: Option<String>) {
        self.visit.read = self.shown.as_ref().filter(|_| wrong.is_none()).map(|shown| ask.present(&shown.tracker));
        self.dialog = Some(Dialog::Write { what: What::Setting(ask), input: Input::new(text), wrong });
    }

    pub(super) fn setting_written(&mut self, ask: &Ask, text: &str) -> Result<Vec<Effect>, String> {
        let Some(facts) = self.facts() else { return Ok(Vec::new()) };
        let now = ask.present(facts.tracker);
        if self.visit.read.as_ref().is_some_and(|read| *read != now) {
            let why = format!("somebody has changed it since you have read it. Now it says: {}", if now.is_empty() { "nothing" } else { &now });
            self.visit.read = Some(now);
            return Err(why);
        }
        let Some(go) = ask.goes(&facts, text)? else {
            self.message = Some(Said::no("nothing has changed".into()));
            self.back_to_setting();
            return Ok(Vec::new());
        };
        let effects = self.go_setting(go);
        if let Some(Dialog::Sure { order: Order::Setting { typed, .. }, .. }) = &mut self.dialog {
            *typed = Some(Box::new((ask.clone(), text.to_owned())));
        }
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
            Some(Dialog::Sure { order: Order::Setting { typed, .. }, .. }) => match typed.clone().map(|typed| *typed) {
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
        self.leave_value();
        self.visit.sent.clone_from(&self.visit.at);
    }

    fn leave_value(&mut self) {
        if let Some(At::Rule(_) | At::Kinds | At::Scopes | At::Into(_) | At::Member(_)) = self.visit.at
            && let Some(back) = self.visit.at.as_ref().and_then(At::back)
        {
            return self.open_setting(back);
        }
        self.back_to_setting();
    }

    /// It was refused, so it is corrected where it was typed. Whoever has gone on since then is only told: what they type now is meant for
    /// another place.
    pub(super) fn setting_refused(&mut self, order: &Order, why: &str) -> bool {
        let Order::Setting { typed: Some(typed), .. } = order else { return false };
        let waits = matches!(&self.dialog, Some(Dialog::Choose { what: Pick::Setting, narrow, .. }) if narrow.value().is_empty());
        if !waits || self.visit.sent != self.visit.at {
            return false;
        }
        let (ask, text) = (**typed).clone();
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
