//! The settings: from the chosen row to what is behind it, back again, and what is stored from there.
use super::{App, Effect, Said, Shown};
use crate::tui::{
    decide::{Dialog, Means, Order, Pick, What},
    draw::Theme,
    keys::View,
    settings::{Ask, At, Facts, Go, Group, NOW, Setting, groups},
};
use tui_input::Input;

/// Where somebody is in the settings.
#[derive(Clone, Debug, Default)]
pub struct Visit {
    /// The list that is open, or that the question leads back to. None for the tab itself.
    at: Option<At>,
    /// What stood there when somebody began to write. None after a refusal that has named the present one.
    read: Option<String>,
    /// The list from which something is being stored.
    sent: Option<At>,
}

impl Shown {
    pub(in crate::tui) fn facts(&self, colors: Theme) -> Facts<'_> {
        let rows = [&self.work, &self.backlog].into_iter().flat_map(|page| &page.sections).flat_map(|section| &section.rows);
        let open: std::collections::BTreeMap<u64, _> = rows.filter(|row| row.issue.is_open()).map(|row| (row.issue.number, &row.issue)).collect();
        Facts { tracker: &self.tracker, open: open.into_values().collect(), member: &self.member, colors }
    }

    /// The rows of the tab. A search looks for its words, and its options are about issues.
    pub(in crate::tui) fn settings(&self, colors: Theme) -> Vec<Group> {
        groups(&self.facts(colors), &self.files, if self.searched { &self.words } else { &[] })
    }

    /// One of them, and for whom it holds.
    pub(in crate::tui) fn setting(&self, colors: Theme, place: usize) -> Option<(String, Setting)> {
        let all = groups(&self.facts(colors), &self.files, &[]);
        all.into_iter().find_map(|group| Some((group.title, group.settings.into_iter().find(|one| one.place == place)?)))
    }
}

impl App {
    /// What everything is drawn in. Colors that somebody goes through are seen at once, and kept only if they are taken.
    pub fn theme(&self) -> Theme {
        if self.plain { Theme::None } else { self.previewed().unwrap_or(self.theme) }
    }

    /// The colors that are chosen in their list and not taken yet.
    pub fn previewed(&self) -> Option<Theme> {
        let (Some(At::Colors), Some(dialog @ Dialog::Choose { choices, row, .. })) = (self.chooses_setting(), &self.dialog) else {
            return None;
        };
        match &choices[*dialog.visible().get(*row)?].means {
            Means::Setting(go) => {
                if let Go::Colors(theme) = **go {
                    Some(theme)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// The list of choices that is open.
    pub fn chooses_setting(&self) -> Option<&At> {
        self.visit.at.as_ref().filter(|_| matches!(self.dialog, Some(Dialog::Choose { what: Pick::Setting, .. })))
    }

    /// What the chosen row of the tab leads to.
    pub(super) fn change_setting(&mut self, place: usize) -> Vec<Effect> {
        let Some((_, one)) = self.shown.as_ref().and_then(|shown| shown.setting(self.theme, place)) else { return Vec::new() };
        self.asked_about.clear();
        self.visit = Visit::default();
        self.go_setting(one.go)
    }

    fn facts(&self) -> Option<Facts<'_>> {
        self.shown.as_ref().map(|shown| shown.facts(self.theme))
    }

    /// The row from which somebody has come is chosen on the way back.
    fn open_setting(&mut self, at: At) {
        let Some(facts) = self.facts() else { return };
        let choices = at.choices(&facts);
        let came = self.visit.at.as_ref().filter(|before| before.back().as_ref() == Some(&at));
        let is_from = |means: &Means| matches!((means, came), (Means::Setting(go), Some(before)) if matches!(&**go, Go::Open(to) if to == before));
        let is_now = |words: &str| matches!(at, At::Rule(_) | At::Colors) && words.ends_with(NOW);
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
                (self.theme, self.dialog, self.visit) = (theme, None, Visit::default());
                return vec![Effect::Colors(theme)];
            }
            Go::Edit(whose) => return vec![Effect::EditSettings(whose)],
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
                let Some(back) = self.visit.at.as_ref().and_then(At::back) else {
                    self.visit.at = None;
                    return false;
                };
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
        match self.visit.at.clone() {
            Some(at) => self.open_setting(at),
            None => self.dialog = None,
        }
    }

    /// The list from which a value was changed, and not the one with its values: there the new one is seen with all others.
    pub(super) fn after_setting(&mut self) {
        self.leave_value();
        self.visit.sent.clone_from(&self.visit.at);
    }

    fn leave_value(&mut self) {
        if let Some(at @ (At::Rule(_) | At::Kinds | At::Scopes | At::Into(_) | At::Member(_))) = &self.visit.at {
            match at.back() {
                Some(back) => return self.open_setting(back),
                None => self.visit.at = None,
            }
        }
        self.back_to_setting();
    }

    /// It was refused, so it is corrected where it was typed. Whoever has gone on since then is only told: what they type now is meant for
    /// another place.
    pub(super) fn setting_refused(&mut self, order: &Order, why: &str) -> bool {
        let Order::Setting { typed: Some(typed), .. } = order else { return false };
        let waits = match &self.dialog {
            Some(Dialog::Choose { what: Pick::Setting, narrow, .. }) => narrow.value().is_empty(),
            None => self.view == View::Settings && self.opened.is_empty(),
            _ => false,
        };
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
            self.visit.at = at.back();
            return self.back_to_setting();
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
