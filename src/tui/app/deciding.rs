//! Decisions about issues: who may, with which question, and the next one that waits.
use super::{App, Effect, Item, said::Said};
use crate::{
    rules::{Action, Issue, Obstacle, Reason, Waits},
    tracker::{Decided, Standing},
    tui::{
        decide::{self, Dialog, Matter, Order, Pick, What},
        keys::{Act, View, sign},
    },
    work::Row,
};
use tui_input::Input;

impl App {
    /// The issue that a key is about, with what can be done with it. On a page it is that one, in a list the chosen row.
    pub(super) fn about(&self) -> Option<&Row> {
        let Some(Item::Issue(number)) = self.subject() else { return None };
        let row = if self.opened.is_empty() { self.listed() } else { None };
        row.or_else(|| self.detail.iter().map(|detail| &detail.row).find(|row| row.issue.number == number))
    }

    /// The chosen row of the list, also while its issue is opened. An issue with two questions has two rows, and the chosen one is meant.
    fn listed(&self) -> Option<&Row> {
        let (items, row) = (self.items(), self.row());
        let (Item::Issue(_), _) = items.get(row)? else { return None };
        self.rows().get(items.iter().take(row).filter(|(item, _)| matches!(item, Item::Issue(_))).count()).copied()
    }

    /// Why this cannot be done now, in words for somebody at a screen.
    pub(super) fn refuse(&mut self, reason: &Reason, number: u64) {
        let Some(shown) = &self.shown else { return };
        let (tracker, name) = (&shown.tracker, shown.tracker.name(number));
        self.message = Some(Said::no(match reason {
            Reason::NotFinished => format!("nobody has handed {name} over yet"),
            Reason::NothingAsked => format!("{name} has no open question"),
            Reason::NotClaimed => format!("nobody works on {name}"),
            Reason::OpenPoints(_) => format!("{name} has open points"),
            Reason::Obstacle(Obstacle::Held { member, .. }) => format!("{member} works on {name}. trk release {number} would end that"),
            Reason::Obstacle(Obstacle::Question(question)) => format!("question {question} of {name} needs its answer first: {}", sign(Act::Answer)),
            Reason::Obstacle(Obstacle::PartOf(batch)) => format!("{name} is decided with its batch {}", tracker.name(*batch)),
            Reason::Obstacle(other) => other.text(tracker, number, 3),
        }));
    }

    /// What is shown of an issue is from before the decision that is on its way, and a second one would be bound to that and refused.
    pub(super) fn is_free(&mut self, number: u64) -> bool {
        let sent = self.collected().iter().any(|one| one.decision.issue == Some(number) && one.standing == Standing::Sent);
        if let Some(shown) = self.shown.as_ref().filter(|_| sent) {
            self.message = Some(Said::no(format!("the last decision about {} is still on its way. Try again when it is stored", shown.tracker.name(number))));
        }
        !sent
    }

    /// The meant issues if this can be done with each of them. Otherwise it is said why not, and nothing is decided.
    pub(super) fn can(&mut self, action: Action) -> Option<Vec<Row>> {
        let rows = self.meant();
        for row in &rows {
            if !self.is_free(row.issue.number) {
                return None;
            }
            if let Some(Err(reason)) = row.can.get(&action) {
                self.refuse(reason, row.issue.number);
                return None;
            }
        }
        Some(rows).filter(|rows| !rows.is_empty())
    }

    /// The one meant issue, for what cannot be done with several at once.
    pub(super) fn single(&mut self) -> Option<Row> {
        let mut rows = self.meant();
        if rows.len() > 1 {
            self.message = Some(Said::no(format!("this goes one issue at a time, and {} are selected", rows.len())));
            return None;
        }
        rows.pop()
    }

    /// Answers that an agent has recorded for this person, if only such are meant: the chosen row, or those of all selected issues.
    pub(super) fn recorded(&self) -> Vec<(Issue, usize)> {
        if self.view != View::You {
            return Vec::new();
        }
        let told = |row: &Row| row.asks.as_ref().filter(|asked| asked.kind == Waits::Told).and_then(|asked| Some((row.issue.clone(), asked.question?)));
        if self.selected.is_empty() || !self.opened.is_empty() {
            // An opened issue keeps what its row can do. Another one that it has led to has no row.
            let row = self.listed().filter(|row| self.subject() == Some(Item::Issue(row.issue.number)));
            return row.and_then(told).into_iter().collect();
        }
        self.reach().filter(|row| self.selected.contains(&row.issue.number)).map(told).collect::<Option<_>>().unwrap_or_default()
    }

    pub(super) fn accept(&mut self) -> Vec<Effect> {
        let recorded = self.recorded();
        if !recorded.is_empty() {
            let decided = recorded.iter().filter_map(|(issue, question)| Some((Matter::Answer(format!("Q{question}")), decide::confirm(issue, *question)?)));
            return self.collect(decided.collect(), Vec::new());
        }
        let mut rows = self.meant();
        if let [row] = rows.as_mut_slice()
            && let Some(Err(Reason::OpenPoints(open))) = row.can.get(&Action::Accept)
        {
            let number = row.issue.number;
            if self.is_free(number) {
                let own = open.iter().filter(|(one, _)| *one == number).flat_map(|(_, points)| points).map(|(mark, text)| (*mark, text.clone(), false));
                let parts = open.iter().filter(|(one, _)| *one != number).cloned().collect();
                self.dialog = Some(Dialog::Points { own: own.collect(), parts, row: 0 });
                self.asked_about = vec![row.issue.clone()];
            }
            return Vec::new();
        }
        let (Some(rows), Some(shown)) = (self.can(Action::Accept), &self.shown) else { return Vec::new() };
        let decided = rows.iter().map(|row| (Matter::State, decide::accept(&shown.tracker, &row.issue, &[]))).collect();
        self.collect(decided, Vec::new())
    }

    pub(super) fn send_back(&mut self) -> Vec<Effect> {
        if let Some(rows) = self.can(Action::SendBack) {
            self.write(rows.into_iter().map(|row| row.issue).collect(), What::SendBack);
        }
        Vec::new()
    }

    pub(super) fn answer(&mut self) -> Vec<Effect> {
        if let [(issue, question)] = self.recorded().as_slice() {
            self.write(vec![issue.clone()], What::Answer(*question));
            return Vec::new();
        }
        let rows = self.meant();
        let [row] = rows.as_slice() else {
            let asks = |row: &Row| row.may(Action::Answer) || row.issue.questions().iter().any(|question| question.answers.is_empty());
            if rows.iter().any(asks) {
                self.message = Some(Said::no(format!("each question needs an answer of its own, and {} issues are selected", rows.len())));
            } else if !rows.is_empty() {
                self.write(rows.into_iter().map(|row| row.issue).collect(), What::Comment);
            }
            return Vec::new();
        };
        let (row, number) = (row.clone(), row.issue.number);
        if let Some(asked) = row.asks.as_ref().filter(|_| Self::is_document(&row)) {
            self.message = Some(Said::no(format!("write its status into {}", asked.name)));
            return Vec::new();
        }
        let mine: Vec<_> = self.collected().iter().filter(|one| one.decision.issue == Some(number) && !matches!(one.standing, Standing::Refused(_))).collect();
        let open = |question: usize| !mine.iter().any(|one| decide::answers(&one.decision, question));
        let asked: Vec<usize> =
            row.issue.questions().iter().enumerate().filter(|(_, question)| question.answers.is_empty()).map(|(index, _)| index + 1).collect();
        let first = row.asks.as_ref().and_then(|asked| asked.question).filter(|question| asked.contains(question));
        match first.into_iter().chain(row.issue.blocking_question()).chain(asked.iter().copied()).find(|question| open(*question)) {
            Some(question) => self.write(vec![row.issue], What::Answer(question)),
            None if asked.is_empty() && row.may(Action::Answer) => {
                if self.is_free(number) {
                    self.write(vec![row.issue], What::GoOn);
                }
            }
            None if asked.is_empty() => self.write(vec![row.issue], What::Comment),
            None => self.message = Some(Said::no(format!("it is answered. {} takes the answer back", sign(Act::TakeBack)))),
        }
        Vec::new()
    }

    pub(super) fn sort(&mut self) -> Vec<Effect> {
        if let Some(rows) = self.can(Action::Move)
            && let Some(shown) = &self.shown
        {
            let waits = rows.iter().all(|row| row.asks.is_some());
            let handed_over = rows.iter().any(|row| !matches!(row.can.get(&Action::Accept), Some(Err(Reason::NotFinished))));
            let issues: Vec<Issue> = rows.into_iter().map(|row| row.issue).collect();
            self.dialog = Some(Dialog::choose(Pick::State, decide::states(&shown.tracker, &issues, (waits, handed_over))));
            self.asked_about = issues;
        }
        Vec::new()
    }

    pub(super) fn write(&mut self, about: Vec<Issue>, what: What) {
        let input = Input::new(self.beginning(&about, &what));
        self.dialog = Some(Dialog::Write { what, input, wrong: None });
        self.asked_about = about;
    }

    pub(super) fn enter(&mut self) -> Vec<Effect> {
        if self.part().is_some() {
            return self.store_new();
        }
        let Some(shown) = &self.shown else { return Vec::new() };
        let tracker = &shown.tracker;
        let done = match self.dialog.clone() {
            None | Some(Dialog::Note(_) | Dialog::Keys { .. }) => Ok(Vec::new()),
            Some(Dialog::Choose { .. } | Dialog::Check { .. }) => Ok(self.chosen()),
            // The list stays open, because whoever sorts out labels has several of them.
            Some(Dialog::Sure { order: order @ Order::Setting { .. }, .. }) => {
                if self.running.is_some() {
                    // The box stays, with what was typed for it.
                    self.message = Some(Said::no("the last change is still being stored. Try again when it is".into()));
                    return Vec::new();
                }
                let effects = self.run(order);
                self.after_setting();
                Ok(effects)
            }
            Some(Dialog::Sure { order, .. }) => Ok(self.run(order)),
            Some(Dialog::Write { what: What::Setting(ask), input, .. }) => self.setting_written(&ask, input.value()),
            Some(Dialog::Write { what: What::Filter, input, .. }) => {
                let filter = input.value().trim().to_owned();
                Ok(self.narrow(filter))
            }
            Some(Dialog::Write { what: What::Document(question), input, .. }) => match (input.value().trim(), self.asked_about.first()) {
                ("", _) | (_, None) => Err(format!("It needs a file. {} closes this", sign(Act::Close))),
                (path, Some(issue)) => Ok(self.run(Order::Document { issue: issue.number, question, path: path.to_owned() })),
            },
            Some(Dialog::Write { what: What::Ask, input, .. }) => match (input.value().trim(), self.asked_about.first().map(|issue| issue.number)) {
                ("", _) | (_, None) => Err(format!("It needs some words. {} closes this", sign(Act::Close))),
                (text, Some(issue)) => {
                    let text = text.to_owned();
                    // Kept until it is stored, because the network can fail.
                    let mut effects = self.keep();
                    effects.extend(self.run(Order::Ask { issue, text }));
                    Ok(effects)
                }
            },
            Some(Dialog::Write { what, input, .. }) => {
                let matter = |one: Decided| (decide::matter(&one), one);
                let entries = self.asked_about.iter().map(|issue| what.entry(tracker, issue, input.value()).map(matter));
                entries.collect::<Result<Vec<_>, _>>().map(|decided| {
                    let place = what.place(&self.asked_about);
                    self.dialog = None;
                    self.collect(decided, place.map(|place| (place, input.value().to_owned())).into_iter().collect())
                })
            }
            Some(Dialog::Points { own, parts, .. }) => {
                let met: Vec<_> = own.iter().filter(|(.., checked)| *checked).map(|(mark, ..)| *mark).collect();
                let Some(issue) = self.asked_about.first() else { return Vec::new() };
                if met.len() == own.len() && parts.is_empty() {
                    let decided = decide::accept(tracker, issue, &met);
                    self.dialog = None;
                    Ok(self.collect(vec![(Matter::State, decided)], Vec::new()))
                } else if tracker.families.strict {
                    Err("In this project each point has to be met before work is accepted".into())
                } else {
                    let issue = issue.clone();
                    Ok(self.next_question(vec![issue], What::Despite(met)))
                }
            }
        };
        done.unwrap_or_else(|why| {
            match &mut self.dialog {
                Some(Dialog::Write { wrong, .. }) => *wrong = Some(why),
                _ => self.message = Some(Said::no(why)),
            }
            Vec::new()
        })
    }

    pub(super) fn next_undecided(&mut self, decided: &[Decided]) -> Vec<Effect> {
        let Some(shown) = &self.shown else { return Vec::new() };
        let known: Vec<&Decided> =
            shown.collected.iter().filter(|one| !matches!(one.standing, Standing::Refused(_))).map(|one| &one.decision).chain(decided).collect();
        let is_open = |row: &Row| {
            let about = known.iter().filter(|one| one.issue == Some(row.issue.number));
            let question = row.asks.as_ref().filter(|asked| asked.kind != Waits::Document).and_then(|asked| asked.question);
            !about.into_iter().any(|one| question.map_or_else(|| decide::about_state(one), |question| decide::answers(one, question)))
        };
        let rows: Vec<bool> = shown.decisions.sections.iter().flat_map(|section| &section.rows).map(is_open).collect();
        let now = self.row();
        let next = (now + 1..rows.len()).chain(0..now).find(|place| rows[*place]);
        if let Some(next) = next {
            self.chosen[self.view as usize] = self.items().get(next).copied();
        }
        self.look()
    }
}
