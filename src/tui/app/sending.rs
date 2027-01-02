//! From a decision to its delivery: the time to think again, sending, the answer, and leaving.
use super::{App, CALLS_APART, Effect, Item, Leaving, Left, MINUTE, Storing, THINK, said::Said};
use crate::{
    rules::{Action, state},
    tracker::{Collected, Sent, Standing},
    tui::{
        decide,
        keys::{Act, sign},
        worker::Delivery,
    },
};
use std::time::Instant;

impl App {
    /// The person was somewhere else, so the time to think again about a decision begins anew.
    pub fn returned(&mut self) {
        (self.due, self.left) = (None, None);
    }

    /// Something is being stored at once, which takes as long as the network does.
    pub fn is_storing(&self) -> bool {
        self.running.is_some()
    }

    /// Asked for with S while something else has to end first.
    pub fn goes_next(&self) -> bool {
        self.wanted && !self.sending
    }

    pub fn collected(&self) -> &[Collected] {
        self.shown.as_ref().map_or(&[], |shown| &shown.collected)
    }

    pub fn leaves(&self) -> Left {
        Left {
            stored: self.parting.clone(),
            decisions: self.collected().len(),
            running: self.running,
            next: self.next.clone().filter(|_| self.leaving.is_some()),
        }
    }

    fn waiting(&self) -> bool {
        self.collected().iter().any(|one| one.standing == Standing::Waiting && one.screen == self.screen)
    }

    pub(super) fn take_back(&mut self) -> Vec<Effect> {
        if !self.storing.is_empty() {
            self.message = Some(Said::no(format!("the last decision is just being kept. Press {} again", sign(Act::TakeBack))));
            return Vec::new();
        }
        let subject = self.subject();
        let mine = |one: &&Collected| subject == one.decision.issue.map(Item::Issue);
        let free = |one: &&Collected| one.standing != Standing::Sent;
        let last = self.collected().iter().rev().filter(free);
        let found = last.clone().find(mine).or_else(|| last.clone().find(|one| one.screen == self.screen || matches!(one.standing, Standing::Refused(_))));
        let Some(shown) = &self.shown else { return Vec::new() };
        if let Some(one) = found {
            let group = self.together.iter().find(|group| group.contains(&one.number));
            let those: Vec<&Collected> = self
                .collected()
                .iter()
                .filter(free)
                .filter(|other| other.number == one.number || group.is_some_and(|group| group.contains(&other.number)))
                .collect();
            let issues: Vec<u64> = those.iter().filter_map(|one| one.decision.issue).collect();
            let name = if issues.is_empty() { "the new issue".into() } else { crate::tui::draw::names(&shown.tracker, &issues) };
            let (numbers, words) =
                (those.iter().map(|one| one.number).collect::<Vec<_>>(), format!("{name} → {}", decide::words(&shown.tracker, &one.decision)));
            self.storing.push_back(Storing { takes: Some((numbers.clone(), words)), ..Storing::default() });
            return vec![Effect::Decide { instead_of: numbers, decided: Vec::new(), texts: Vec::new() }];
        }
        if self.collected().is_empty() {
            return self.undo();
        }
        let sent = self.collected().iter().any(|one| one.standing == Standing::Sent);
        let why = if sent { "it is on its way and cannot be taken back now" } else { "choose the issue whose decision is to be taken back" };
        self.message = Some(Said::no(why.into()));
        Vec::new()
    }

    pub(super) fn send_now(&mut self) -> Vec<Effect> {
        self.hold = false;
        self.problem = None;
        if self.sending || self.fetching || !self.storing.is_empty() {
            // They go with the next tick after it.
            (self.wanted, self.later) = (true, false);
            return Vec::new();
        }
        if !self.collected().iter().any(|one| !matches!(one.standing, Standing::Refused(_))) {
            self.message = Some(Said::no(if self.collected().is_empty() {
                "there is nothing to store".into()
            } else {
                format!("a refused decision has to be made again, or {} takes it back", sign(Act::TakeBack))
            }));
            return Vec::new();
        }
        self.sending = true;
        vec![Effect::Send { all: true }]
    }

    /// Asked all the time. Sends what was decided here five seconds after the last key, and what may have been lost on its way earlier.
    pub fn tick(&mut self, now: Instant) -> Vec<Effect> {
        let kept = self.keep_in_time(now);
        kept.into_iter().chain(self.send_in_time(now)).collect()
    }

    fn send_in_time(&mut self, now: Instant) -> Vec<Effect> {
        self.left = None;
        let unknown = self.collected().iter().any(|one| one.standing == Standing::Sent);
        let free = !self.sending && self.storing.is_empty() && self.dialog.is_none();
        // What is asked for goes into a queue behind a fetch, and until its turn the person may have held everything or decided more.
        if free && !self.fetching && self.wanted && !self.later {
            self.wanted = false;
            // What it was about may have gone with the request before it.
            return if self.collected().iter().any(|one| !matches!(one.standing, Standing::Refused(_))) { self.send_now() } else { Vec::new() };
        }
        let quiet = free && !self.hold && !self.unused;
        if !quiet || !(unknown || self.waiting()) {
            self.due = None;
            return Vec::new();
        }
        // Without a connection it is tried again now and then, not all the time.
        let pause = if self.problem.is_some() { MINUTE } else { THINK };
        let due = *self.due.get_or_insert(now + pause);
        if now >= due && !self.fetching {
            (self.due, self.sending, self.later) = (None, true, false);
            return vec![Effect::Send { all: std::mem::take(&mut self.wanted) }];
        }
        self.left = Some(due.saturating_duration_since(now).as_secs() + 1);
        Vec::new()
    }

    /// Remembers what has come to wait for this person since the last look.
    pub(super) fn notice(&mut self) {
        let Some(shown) = &self.shown else { return };
        let rows = shown.decisions.sections.iter().flat_map(|section| &section.rows);
        let asked: Vec<_> = rows.filter_map(|row| row.asks.as_ref()).map(|asked| (format!("{:?} {}", asked.kind, asked.name), asked)).collect();
        let ends: Vec<_> =
            shown.ending().map(|(progress, event)| (format!("end {} {}", progress.milestone.name(), event.at), progress.milestone.name())).collect();
        if let Some(before) = &self.waited {
            self.news.extend(ends.iter().filter(|(key, _)| !before.contains(key)).map(|(_, name)| name.clone()));
            let new = asked.iter().filter(|(key, asked)| asked.calls && !before.contains(key));
            self.news.extend(new.map(|(_, asked)| asked.name.clone()));
        }
        self.waited = Some(asked.into_iter().map(|(key, _)| key).chain(ends.into_iter().map(|(key, _)| key)).collect());
    }

    /// Whether to call the person now. Several arrivals are one call.
    pub fn calls(&mut self, now: Instant) -> bool {
        let early = self.called.is_some_and(|called| now.saturating_duration_since(called) < CALLS_APART);
        if self.news.is_empty() || early {
            return false;
        }
        self.called = Some(now);
        let news = std::mem::take(&mut self.news);
        let more = if news.len() > 3 { format!(" and {} more", news.len() - 3) } else { String::new() };
        self.message = Some(Said::told(format!("new for you: {}{more}", news[..news.len().min(3)].join(", "))));
        true
    }

    pub(super) fn sent(&mut self, result: Result<Option<Delivery>, String>) -> Vec<Effect> {
        self.sending = false;
        self.problem = None;
        let going = self.leaving.take();
        // Asked for before it was known that something is wrong.
        self.wanted &= matches!(result, Ok(None | Some(Delivery { sent: Sent::Stored(_), .. })));
        let several = |count: usize| if count == 1 { "1 decision".into() } else { format!("{count} decisions") };
        match result {
            // Another screen is at it, or it has just stored them. Then the next look shows that nothing is left.
            Ok(None) if going.is_some() => {
                self.leaving = Some(Leaving::Warned);
                let (goal, hurry) = self.ends_with();
                self.message = Some(Said::told(format!("another screen is storing. When all is stored, {goal}, and {hurry}")));
            }
            Ok(None) => self.message = Some(Said::told("another screen is storing, so this waits for it".into())),
            Ok(Some(Delivery { sent: Sent::Stored(created), decisions })) => {
                if let Some(shown) = &mut self.shown {
                    shown.collected.retain(|one| !decisions.iter().any(|stored| stored.number == one.number));
                }
                let names: Vec<_> = created.iter().filter_map(|(_, number)| Some(self.shown.as_ref()?.tracker.name(*number))).collect();
                let new = if names.is_empty() { String::new() } else { format!(", new: {}", names.join(", ")) };
                self.message = Some(Said::done(format!("{} stored{new}. {} shows the commands", several(decisions.len()), sign(Act::Commands))));
                if going.is_some()
                    && let Some(shown) = &self.shown
                {
                    let words = |one: &Collected| {
                        let about = one.decision.issue.map_or_else(|| "a new issue".into(), |issue| shown.tracker.name(issue));
                        format!("{about} → {}", decide::words(&shown.tracker, &one.decision))
                    };
                    self.parting.extend(decisions.iter().map(words));
                }
                self.stored = decisions;
                for one in &mut self.stored {
                    let number = created.iter().find(|(decision, _)| *decision == one.number).map(|(_, issue)| *issue);
                    one.decision.issue = one.decision.issue.or(number);
                }
                self.own = self.stored.iter().filter_map(|one| one.decision.issue).collect();
                self.arrived =
                    created.last().map(|(_, number)| *number).filter(|_| self.opened.is_empty() && self.dialog.is_none() && self.selected.is_empty());
                self.leaving = going;
            }
            Ok(Some(Delivery { sent: Sent::Refused(why, at_fault), .. })) => {
                // Nothing goes by itself now, because the person may want to see first what has changed.
                self.hold = true;
                let first = at_fault.first().map_or(why, |(_, why)| why.clone());
                self.message = Some(Said::failed(format!("nothing was stored: {first}. {} stores the others", sign(Act::SendNow))));
            }
            Ok(Some(Delivery { sent: Sent::NotSent(why), .. })) | Err(why) => {
                self.message = Some(Said::failed(format!("not stored yet, it is tried again: {why}")));
                self.problem = Some(why);
            }
            Ok(Some(Delivery { sent: Sent::Unknown(why), .. })) => {
                self.message = Some(Said::failed(format!("nobody knows yet whether it has arrived, so it is asked again: {why}")));
                self.problem = Some(why);
            }
        }
        if going.is_some() && self.leaving.is_none() {
            self.leaving = Some(Leaving::Warned);
            let keeps = self.keeps();
            self.message = self.message.take().map(|said| Said { words: format!("{}. {keeps}", said.words), ..said });
        }
        let mut effects = if self.leaving == Some(Leaving::Warned) { Vec::new() } else { self.leave() };
        effects.push(self.load(false));
        effects
    }

    /// Whether something that was decided here is not stored, or may not be.
    pub(super) fn unfinished(&self) -> bool {
        self.collected().iter().any(|one| one.standing == Standing::Sent || one.screen == self.screen)
    }

    /// Goes on with leaving, if that was asked for and nothing holds it up.
    pub(super) fn leave(&mut self) -> Vec<Effect> {
        let Some(leaving) = self.leaving else { return Vec::new() };
        if !self.storing.is_empty() || self.keeping > 0 {
            return Vec::new();
        }
        let open = self.unfinished();
        let (goal, hurry) = self.ends_with();
        let stored = format!("it is being stored, then {goal}. {hurry}");
        match leaving {
            Leaving::Kept => return vec![Effect::Quit],
            _ if self.running.is_some() => self.message = Some(Said::told(stored)),
            Leaving::Stored | Leaving::Warned if !open => return vec![Effect::Quit],
            Leaving::Stored if self.sending => self.message = Some(Said::told(stored)),
            Leaving::Stored if self.waiting() && !self.hold && self.problem.is_none() => {
                self.message = Some(Said::told(stored));
                if self.fetching {
                    return Vec::new();
                }
                self.sending = true;
                return vec![Effect::Send { all: false }];
            }
            Leaving::Stored | Leaving::Warned => {
                self.leaving = Some(Leaving::Warned);
                self.message = Some(Said::no(format!("not everything is stored. {} stores it, {}", sign(Act::SendNow), self.keeps())));
            }
        }
        Vec::new()
    }

    /// Commits are read once, and again for work that was handed over later, that waited for finished work or that goes on beside other work.
    pub(super) fn evidence(&mut self) -> Vec<Effect> {
        let Some(detail) = &self.detail else { return Vec::new() };
        let row = &detail.row;
        let finished = row.may(Action::SendBack) || row.issue.state == state::DONE || detail.delivered().next().is_some();
        // Two that work at the same time can change the same files.
        let beside = row.issue.run().is_some() && self.shown.iter().any(|shown| shown.begun().iter().any(|other| other.number != row.issue.number));
        let key = (row.issue.number, row.issue.runs.last().and_then(|run| run.ended));
        if !(finished || beside) || !self.asked.insert(key) {
            return Vec::new();
        }
        vec![Effect::Commits]
    }
}
