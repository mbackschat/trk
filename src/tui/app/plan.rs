//! Planning on the screen: choosing several issues, changing what is planned about them, new issues, and what is stored at once.
use super::{About, App, Effect, Item, Storing, Undoable, said::Said};
use crate::{
    rules::{Action, Category, Issue, LabelMode, Reason, State, Waits},
    tracker::{Collected, Decided, Standing},
    tui::{
        complete::complete,
        decide::{self, Check, Dialog, Matter, Means, Order, Pick, Set, Ticks, What},
        keys::{Act, Plan, View, sign},
    },
    work::Row,
};
use std::time::{Duration, Instant};
use tui_input::Input;

/// How long a text can be only in the memory of this program. If the window closes, that much is lost.
const KEEP: Duration = Duration::from_secs(1);

impl App {
    /// What can be selected here: the rows of this tab, also those that the search leaves out at the moment.
    pub(super) fn reach(&self) -> impl Iterator<Item = &Row> {
        let shown = self.shown.as_deref();
        let whole = shown.and_then(|shown| shown.whole(self.view));
        let loose = shown
            .filter(|_| self.view == View::Milestones)
            .into_iter()
            .flat_map(|shown| shown.milestones.iter().flat_map(|progress| &progress.open).chain(&shown.loose));
        self.rows().into_iter().chain(whole.into_iter().flat_map(|page| &page.sections).flat_map(|section| &section.rows)).chain(loose)
    }

    pub(super) fn selectable(&self) -> std::collections::BTreeSet<u64> {
        self.reach().map(|row| row.issue.number).collect()
    }

    /// How many of the selected ones the search leaves out.
    pub fn out_of_sight(&self) -> usize {
        let seen: std::collections::BTreeSet<u64> = self.rows().iter().map(|row| row.issue.number).collect();
        self.selected.difference(&seen).count()
    }

    /// What a key is about: on a page that issue, in a list the selected ones or else the chosen row.
    pub(super) fn meant(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = Vec::new();
        if self.opened.is_empty() {
            for row in self.reach().filter(|row| self.selected.contains(&row.issue.number)) {
                // An issue can wait for several decisions and then has as many rows.
                if rows.iter().all(|known| known.issue.number != row.issue.number) {
                    rows.push(row.clone());
                }
            }
        }
        if rows.is_empty() { self.about().cloned().into_iter().collect() } else { rows }
    }

    /// The issues of a dialog by name.
    pub fn asked_names(&self) -> String {
        if let Some(title) = self.setting_title() {
            return title;
        }
        let numbers: Vec<_> = self.asked_about.iter().map(|issue| issue.number).collect();
        self.shown.as_ref().map(|shown| crate::tui::draw::names(&shown.tracker, &numbers)).unwrap_or_default()
    }

    pub(super) fn mark(&mut self) -> Vec<Effect> {
        if self.mark_here() { self.go(1) } else { Vec::new() }
    }

    pub(super) fn mark_here(&mut self) -> bool {
        let Some(Item::Issue(number)) = self.subject() else { return false };
        if !self.selected.remove(&number) {
            self.selected.insert(number);
        }
        true
    }

    /// The meant issues, if none of them has a decision on its way.
    fn free(&mut self) -> Option<Vec<Issue>> {
        let issues: Vec<Issue> = self.meant().into_iter().map(|row| row.issue).collect();
        for issue in &issues {
            if !self.is_free(issue.number) {
                return None;
            }
        }
        Some(issues).filter(|issues| !issues.is_empty())
    }

    pub(super) fn plan(&mut self, what: Plan) -> Vec<Effect> {
        let Some(issues) = self.free() else { return Vec::new() };
        let Some(shown) = &self.shown else { return Vec::new() };
        let tracker = &shown.tracker;
        let dialog = match what {
            Plan::Priority => Dialog::choose(Pick::Priority, decide::priorities()),
            Plan::Milestone => Dialog::choose(Pick::Milestone, decide::places(tracker)),
            Plan::Sprint => match shown.tracker.sprints() {
                [] => {
                    self.message = tracker.find_sprint("current", shown.now).err().map(Said::no);
                    return Vec::new();
                }
                all => Dialog::choose(Pick::Sprint, decide::sprints(all, shown.now)),
            },
            Plan::Owner => Dialog::choose(Pick::Owner, decide::owners(tracker)),
            Plan::Labels => {
                let known = tracker.labels.iter().filter(|key| tracker.assignable(key).is_ok());
                self.checks(&issues, Set::Labels, known.map(|key| (key.clone(), tracker.label_name(key).to_owned())))
            }
            Plan::Blockers => {
                let own: Vec<_> = issues.iter().map(|issue| issue.number).collect();
                let here = |number: &u64| issues.iter().any(|issue| issue.blocked_by.contains(number));
                let others = shown.issues.iter().filter(|other| (other.open || here(&other.number)) && (own.len() > 1 || !own.contains(&other.number)));
                self.checks(&issues, Set::Blockers, others.map(|other| (other.number.to_string(), format!("{} {}", tracker.name(other.number), other.title))))
            }
        };
        if matches!(&dialog, Dialog::Check { checks, .. } if checks.is_empty()) {
            self.message = Some(Said::no("there is nothing to choose from yet".into()));
            return Vec::new();
        }
        self.dialog = Some(dialog);
        self.asked_about = issues;
        Vec::new()
    }

    /// With what holds already, also through a decision that is not sent yet. That comes first.
    fn checks(&self, issues: &[Issue], what: Set, known: impl Iterator<Item = (String, String)>) -> Dialog {
        let tracker = &self.shown.as_ref().expect("asked by the caller").tracker;
        let unsent = self.unsent();
        let mut checks: Vec<Check> = known
            .map(|(key, words)| {
                let holding = issues.iter().filter(|issue| decide::holds(tracker, issue, what, &key, &unsent)).count();
                let now = if holding == 0 { Some(false) } else { (holding == issues.len()).then_some(true) };
                Check { words, key, now, touched: false }
            })
            .collect();
        checks.sort_by_key(|check| check.now == Some(false));
        Dialog::Check { what: Ticks::Of(what), checks, narrow: Input::default(), row: 0 }
    }

    fn unsent(&self) -> Vec<&Decided> {
        self.collected().iter().filter(|one| !matches!(one.standing, Standing::Refused(_))).map(|one| &one.decision).collect()
    }

    pub(super) fn toggle(&mut self) {
        let Some(place) = self.pointed() else { return };
        let Some(Dialog::Check { what, checks, narrow, row }) = &mut self.dialog else { return };
        // The next one is looked for from the start, and all ticks are in sight again.
        if !narrow.value().is_empty() {
            (*narrow, *row) = (Input::default(), place);
        }
        let on = checks[place].now != Some(true);
        (checks[place].now, checks[place].touched) = (Some(on), true);
        if let (true, Ticks::Of(Set::Labels), Some(shown)) = (on, *what, &self.shown) {
            // Of some labels an issue has only one, so choosing it means giving up the other.
            let key = checks[place].key.clone();
            for (_, group) in shown.tracker.groups().filter(|(_, group)| group.mode == LabelMode::Single && group.labels.contains(&key)) {
                for other in checks.iter_mut().filter(|other| other.key != key && group.labels.contains(&other.key)) {
                    (other.now, other.touched) = (Some(false), true);
                }
            }
        }
    }

    /// The place of the marked line among all choices, whatever the typed words have left out.
    pub(super) fn pointed(&self) -> Option<usize> {
        let dialog = self.dialog.as_ref()?;
        let (Dialog::Choose { row, .. } | Dialog::Check { row, .. }) = dialog else { return None };
        dialog.visible().get(*row).copied()
    }

    /// Goes on with what was chosen or checked.
    pub(super) fn chosen(&mut self) -> Vec<Effect> {
        let place = self.pointed();
        let Some(shown) = &self.shown else { return Vec::new() };
        let (tracker, issues) = (&shown.tracker, self.asked_about.clone());
        let decided: Vec<(Matter, Decided)> = match &self.dialog {
            Some(Dialog::Check { what: Ticks::Shown(field), .. }) => {
                let field = *field;
                return self.ticked(field);
            }
            Some(Dialog::Check { what: Ticks::Of(what), checks, .. }) => {
                if !checks.iter().any(|check| check.touched) {
                    self.dialog = None;
                    return Vec::new();
                }
                // The new decision replaces what was decided before about the same, so whatever nobody has touched here comes along from there.
                let unsent = self.unsent();
                let settled = |issue: &Issue| -> Vec<Check> {
                    let now = |check: &Check| if check.touched { check.now } else { Some(decide::holds(tracker, issue, *what, &check.key, &unsent)) };
                    checks.iter().map(|check| Check { now: now(check), ..check.clone() }).collect()
                };
                issues.iter().map(|issue| decide::checked(tracker, issue, *what, &settled(issue))).collect()
            }
            Some(Dialog::Choose { choices, .. }) => {
                let Some(means) = place.map(|place| choices[place].means.clone()) else { return Vec::new() };
                let category = |key: &String| tracker.states.iter().find(|state| state.key == *key).map(|state| state.category);
                let open = issues.iter().all(Issue::is_open);
                match &means {
                    Means::State(key) if category(key) == Some(crate::rules::Category::Canceled) => {
                        return self.next_question(issues, What::Cancel(key.clone()));
                    }
                    Means::State(key) if open && category(key) == Some(crate::rules::Category::Completed) => {
                        return self.next_question(issues, What::Unfinished(key.clone()));
                    }
                    Means::Closed(_) | Means::Archived => return self.end_milestone(&means.clone()),
                    Means::Status { path, was, to } => {
                        let (path, was, to) = (path.clone(), was.clone(), to.clone());
                        return self.run(Order::Status { path, was, to });
                    }
                    Means::Copy(text) => {
                        let text = text.clone();
                        self.message = Some(Said::done(format!("copied: {text}")));
                        self.selected.clear();
                        self.dialog = None;
                        return vec![Effect::Copy(text)];
                    }
                    Means::Elsewhere(to) => {
                        let to = to.clone();
                        return self.go_to(to);
                    }
                    Means::Setting(go) => {
                        let go = (**go).clone();
                        return self.go_setting(go);
                    }
                    Means::Field(field) => return self.values(*field),
                    Means::Period(place) => {
                        (self.period, self.dialog) = (*place, None);
                        return Vec::new();
                    }
                    Means::Sections(by) => return self.list_by(*by),
                    Means::Value(field, value) => return self.show_only(*field, value.as_slice()),
                    Means::Later => return self.next_question(issues, What::Later),
                    Means::Same => {
                        let others = shown.issues.iter().filter(|other| issues.iter().all(|issue| issue.number != other.number));
                        let words = |other: &super::Known| decide::Choice {
                            words: format!("{} {}", tracker.name(other.number), other.title),
                            means: Means::Original(other.number),
                        };
                        self.dialog = Some(Dialog::choose(Pick::Same, others.map(words).collect()));
                        return Vec::new();
                    }
                    _ => issues.iter().filter_map(|issue| decide::plan(tracker, issue, &means, shown.now)).collect(),
                }
            }
            _ => return Vec::new(),
        };
        self.dialog = None;
        self.collect(decided, Vec::new())
    }

    pub(super) fn next_question(&mut self, issues: Vec<Issue>, what: What) -> Vec<Effect> {
        self.write(issues, what);
        Vec::new()
    }

    /// Nothing is thrown away without a reason: a text comes back when the same is asked again, also after a crash.
    pub(super) fn close(&mut self) -> Vec<Effect> {
        if self.leaves_setting() {
            return Vec::new();
        }
        // One step back from the values.
        if let Some(Dialog::Check { what: Ticks::Shown(_), .. } | Dialog::Choose { what: Pick::Value(_), .. }) = self.dialog {
            return self.fields();
        }
        if matches!(self.dialog, Some(Dialog::Write { what: What::Filter, .. })) {
            let (filter, chosen) = std::mem::take(&mut self.before);
            self.chosen = chosen;
            return self.narrow(filter);
        }
        let kept = self.keep();
        self.dialog = None;
        kept
    }

    /// The text that is being written, if it is not kept yet as it is now.
    fn unkept(&self) -> Option<(String, String)> {
        let Some(Dialog::Write { what, input, .. }) = &self.dialog else { return None };
        let place = self.place_for(&self.asked_about, what)?;
        // What is written already and has not been touched is no unfinished text.
        let before = if matches!(what, What::Title | What::Text) || self.goal_place(what).is_some() {
            self.beginning(&self.asked_about, what)
        } else {
            self.drafts.get(&place).cloned().unwrap_or_default()
        };
        (before != input.value()).then(|| (place, input.value().to_owned()))
    }

    pub(super) fn keep(&mut self) -> Vec<Effect> {
        self.typed = None;
        let Some((place, text)) = self.unkept() else { return Vec::new() };
        let mut effects: Vec<_> = self.keep_read().into_iter().collect();
        self.drafts.insert(place.clone(), text.clone());
        self.keeping += 1;
        effects.push(Effect::Keep { place, text });
        effects
    }

    /// Asked all the time, so that a closed window or a crash loses no more than the last second of a text.
    pub(super) fn keep_in_time(&mut self, now: Instant) -> Vec<Effect> {
        if self.unkept().is_none() {
            self.typed = None;
            return Vec::new();
        }
        let since = *self.typed.get_or_insert(now);
        if now.saturating_duration_since(since) < KEEP { Vec::new() } else { self.keep() }
    }

    /// Texts whose decision was not kept wait again for the same key, unless something newer has been written there.
    pub(super) fn unfinish(&mut self, texts: Vec<(String, String)>) -> Vec<Effect> {
        let mut effects = Vec::new();
        for (place, text) in texts {
            if !text.is_empty() && !self.drafts.contains_key(&place) {
                self.drafts.insert(place.clone(), text.clone());
                self.keeping += 1;
                effects.push(Effect::Keep { place, text });
            }
        }
        effects
    }

    /// Says once what an earlier screen has left unfinished.
    pub(super) fn restore(&mut self) {
        let Some(shown) = self.shown.as_ref().filter(|_| !self.restored) else { return };
        self.restored = true;
        self.drafts = shown.drafts.clone();
        let mut about: Vec<String> = Vec::new();
        for place in self.drafts.keys() {
            let numbers = place.split(' ').next().unwrap_or_default();
            let name = if numbers == "new" {
                "a new issue".to_owned()
            } else if numbers == "milestone" {
                "a new milestone".to_owned()
            } else if numbers.starts_with('M') {
                numbers.to_owned()
            } else {
                numbers.split(',').filter_map(|number| number.parse().ok()).map(|number| shown.tracker.name(number)).collect::<Vec<_>>().join(", ")
            };
            if !about.contains(&name) {
                about.push(name);
            }
        }
        if !about.is_empty() {
            self.message = Some(Said::told(format!("an unfinished text is kept for {}. It is there when you press the same key again", about.join(", "))));
        }
    }

    /// While the title is written, issues that may be about the same appear below it.
    pub(super) fn look_alike(&self) -> Vec<Effect> {
        match &self.dialog {
            Some(Dialog::Write { what: What::Title, input, .. }) if self.asked_about.is_empty() && self.form_about == About::Issue => {
                vec![Effect::Alike(input.value().to_owned())]
            }
            _ => Vec::new(),
        }
    }

    /// `Tab` in a text. Where there is no other step and nothing to complete, it does nothing, and it is never part of the text.
    pub(super) fn along(&mut self, forward: bool) -> Vec<Effect> {
        if self.part().is_some() {
            return self.step(forward);
        }
        let Some(Dialog::Write { what, input, .. }) = &mut self.dialog else { return Vec::new() };
        if *what == What::Filter && forward {
            let Some(shown) = &self.shown else { return Vec::new() };
            let at = input.value().char_indices().nth(input.cursor()).map_or(input.value().len(), |(at, _)| at);
            let (before, after) = input.value().split_at(at);
            let (now, offers) = complete(before, &shown.options);
            let cursor = now.chars().count();
            *input = Input::new(now + after).with_cursor(cursor);
            self.message = Some(Said::told(offers.join("  "))).filter(|offers| !offers.is_empty());
            return self.follow();
        }
        Vec::new()
    }

    pub(super) fn copy(&mut self) -> Vec<Effect> {
        let rows = self.meant();
        if rows.is_empty() {
            return Vec::new();
        }
        let Some(shown) = &self.shown else { return Vec::new() };
        let all = |one: fn(&crate::rules::Tracker, &Issue) -> String, between: &str| {
            rows.iter().map(|row| one(&shown.tracker, &row.issue)).collect::<Vec<_>>().join(between)
        };
        let numbers = all(|_, issue| issue.number.to_string(), " ");
        let command = if rows.iter().all(|row| row.may(Action::Claim)) { format!("trk next {numbers}") } else { format!("trk show {numbers}") };
        let names = all(|tracker, issue| tracker.name(issue.number), " ");
        let titles = all(|tracker, issue| format!("{} {}", tracker.name(issue.number), crate::tui::page::clean(&issue.title)), "; ");
        // A link comes from others, and a line end in it would run whatever follows in the shell it is pasted into.
        let links = rows.iter().flat_map(|row| &row.issue.links).map(|link| crate::tui::page::clean(&link.url).split_whitespace().collect::<String>());
        let choices = [command, names, titles].into_iter().chain(links).map(|text| decide::Choice { words: text.clone(), means: Means::Copy(text) });
        let dialog = Dialog::choose(Pick::Copy, choices.collect());
        self.asked_about = rows.into_iter().map(|row| row.issue).collect();
        self.dialog = Some(dialog);
        Vec::new()
    }

    pub(super) fn document(&mut self) -> Vec<Effect> {
        let Some(row) = self.single() else { return Vec::new() };
        let unsent = self.collected().iter().any(|one| one.decision.issue == Some(row.issue.number) && one.decision.row.contains_key("answers"));
        if unsent {
            self.message = Some(Said::no(format!("the answer has to be stored first: {}", sign(Act::SendNow))));
            return Vec::new();
        }
        let answered = row.issue.questions().iter().enumerate().rfind(|(_, question)| !question.answers.is_empty()).map(|(index, _)| index + 1);
        match answered {
            Some(question) => self.write(vec![row.issue], What::Document(question)),
            None => self.refuse(&Reason::NothingAsked, row.issue.number),
        }
        Vec::new()
    }

    /// Ends the claim that is on the screen and no later one. It is asked first, because somebody may still be working.
    pub(super) fn release(&mut self) -> Vec<Effect> {
        let Some(row) = self.single() else { return Vec::new() };
        if let Some(Err(why)) = row.can.get(&Action::Release) {
            self.refuse(why, row.issue.number);
        } else if let (Some(run), Some(claim), Some(shown)) = (row.issue.run(), &row.claim, &self.shown) {
            let words = crate::tui::draw::held(shown, &row, claim);
            self.dialog = Some(Dialog::Sure { order: Order::Release { issue: row.issue.number, run: run.id.clone() }, words });
            self.asked_about = Vec::new();
        }
        Vec::new()
    }

    /// What is proposed before anything was typed.
    pub(super) fn proposal(about: &[Issue], what: &What) -> String {
        match what {
            What::Later => "7d".into(),
            What::Answer(question) => {
                let answer = about.first().and_then(|issue| issue.questions().get(question - 1)?.answers.last());
                answer.map(|answer| answer.text.clone()).unwrap_or_default()
            }
            What::Document(question) => {
                let text = about.first().and_then(|issue| issue.questions().get(question - 1).map(|question| question.text.clone())).unwrap_or_default();
                let words = text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).take(6).map(str::to_lowercase).collect::<Vec<_>>();
                format!("docs/decisions/{}.md", words.join("-"))
            }
            _ => String::new(),
        }
    }

    /// Stored already, so it takes a change of its own. What was stored last from here is meant, unless a page is open.
    pub(super) fn undo(&mut self) -> Vec<Effect> {
        let stored = self.stored.iter().rev().find(|one| !decide::is_new(&one.decision));
        let last = stored.and_then(|one| one.decision.issue).map(Item::Issue);
        if last.is_none() && !self.stored.is_empty() && self.opened.is_empty() {
            self.message = Some(Said::no(format!("a new issue cannot be taken back once it is stored. {} closes it", sign(Act::Sort))));
            return Vec::new();
        }
        let subject = if self.opened.is_empty() { last.or_else(|| self.subject()) } else { self.subject() };
        match subject {
            Some(Item::Issue(number)) => {
                // Its answer or question takes the place of this.
                self.message = Some(Said::told("looking for your last change …".into()));
                let group = stored.and_then(|one| self.together.iter().find(|group| group.contains(&one.number)));
                let with = |one: &&Collected| group.is_some_and(|group| group.contains(&one.number));
                let mut numbers: Vec<u64> = self.stored.iter().filter(with).filter_map(|one| one.decision.issue).collect();
                if !numbers.contains(&number) {
                    numbers = vec![number];
                }
                vec![Effect::Undoable(numbers)]
            }
            _ => {
                self.message = Some(Said::no("there is nothing to take back".into()));
                Vec::new()
            }
        }
    }

    pub(super) fn undoable(&mut self, found: Result<Undoable, String>) {
        // Its answer or question takes the place of the message that it is looked for.
        self.message = None;
        match found {
            Err(why) => self.message = Some(Said::no(why)),
            Ok(Undoable { changes, left }) if self.dialog.is_none() => {
                let Some(shown) = &self.shown else { return };
                let name = |number: &u64| shown.tracker.name(*number);
                let mut parts: Vec<(String, String)> = Vec::new();
                for (number, _, words) in &changes {
                    match parts.iter_mut().find(|(_, same)| same == words) {
                        Some((names, _)) => *names += &format!(", {}", name(number)),
                        None => parts.push((name(number), words.clone())),
                    }
                }
                let parts = parts.into_iter().map(|(names, words)| format!("{names}: {words}")).collect::<Vec<_>>().join("; ");
                let stays: String = left.iter().map(|(number, why)| format!(". {} stays as it is: {why}", name(number))).collect();
                let words = format!("Take back your last change of {parts}? It is a change of its own that everybody sees{stays}");
                let changes = changes.into_iter().map(|(number, change, _)| (number, change)).collect();
                self.dialog = Some(Dialog::Sure { order: Order::Undo { changes }, words });
                self.asked_about = Vec::new();
            }
            Ok(_) => {}
        }
    }

    pub(super) fn run(&mut self, order: Order) -> Vec<Effect> {
        if self.running.is_some() {
            self.message = Some(Said::no("the last change is still being stored. Try again when it is".into()));
            return Vec::new();
        }
        self.dialog = None;
        self.running = Some(order.issue());
        self.selected.clear();
        vec![Effect::Run(order)]
    }

    pub(super) fn ran(&mut self, order: &Order, result: Result<String, String>) -> Vec<Effect> {
        self.running = None;
        let mut effects = Vec::new();
        match result {
            Ok(said) => {
                if let Order::Undo { changes } = order {
                    self.stored.retain(|one| !changes.iter().any(|(issue, _)| one.decision.issue == Some(*issue)));
                }
                if let Order::Milestone { number, edit } = order {
                    effects.extend(self.forget_goal(*number));
                    self.begun = edit.title.clone().filter(|_| number.is_none());
                }
                // No storage tells this screen that a file has changed.
                if let Order::Status { .. } = order {
                    effects.push(self.load(false));
                    effects.extend(self.documents.is_some().then(|| self.wants_documents()).flatten());
                }
                if let Order::Ask { issue, .. } = order {
                    let place = format!("{issue} ask");
                    self.drafts.remove(&place);
                    self.keeping += 1;
                    effects.push(Effect::Keep { place, text: String::new() });
                }
                self.message = Some(Said::done(said.trim().lines().map(str::trim).collect::<Vec<_>>().join(". ")));
                effects.extend(self.leave());
            }
            Err(why) => {
                // Whoever was about to leave has to see it. The next q goes.
                self.leaving = None;
                let again = if matches!(order, Order::Undo { .. }) {
                    format!(". To see what the last one is, press {} again", sign(Act::TakeBack))
                } else {
                    String::new()
                };
                // The box says it.
                if self.setting_refused(order, &why) {
                    return vec![self.load(true)];
                }
                // In the settings it is clear what is meant.
                let what = match order {
                    Order::Setting { said, .. } if self.setting_title().is_none() => format!("not stored: {said}. "),
                    _ => String::new(),
                };
                self.message = Some(Said::failed(what + &why + &again));
            }
        }
        effects.push(self.load(true));
        effects
    }

    /// Collects decisions, each in place of an earlier one about the same. One without a field only takes that back.
    /// `texts` are what was typed for them, by place: from now on they are finished.
    pub(super) fn collect(&mut self, decided: Vec<(Matter, Decided)>, texts: Vec<(String, String)>) -> Vec<Effect> {
        let same = |one: &&Collected| {
            let about =
                |(matter, new): &(Matter, Decided)| *matter != Matter::New && one.decision.issue == new.issue && decide::matter(&one.decision) == *matter;
            one.standing != Standing::Sent && decided.iter().any(about)
        };
        let mut instead_of: Vec<u64> = self.collected().iter().filter(same).map(|one| one.number).collect();
        let other: Vec<u64> = decided.iter().filter(|(matter, _)| *matter == Matter::Priority).filter_map(|(_, one)| one.issue).collect();
        let mut decided: Vec<Decided> = decided.into_iter().map(|(_, decided)| decided).filter(|one| !one.row.is_empty()).collect();
        let together = decided.len() > 1;
        if instead_of.is_empty() && decided.is_empty() {
            self.message = Some(Said::told("nothing has changed".into()));
            return Vec::new();
        }
        let (places, moved) = self.without_place(&other);
        instead_of.extend(places);
        decided.extend(moved);
        let mut effects = Vec::new();
        let settles = |one: &Decided| matches!(decide::matter(one), Matter::State | Matter::Answer(_));
        let settled = decided.iter().any(settles);
        if self.opened.is_empty() && self.view == View::You && settled {
            effects = self.next_undecided(&decided);
        }
        // Somebody who plans often changes more than one thing about the same issues.
        if settled {
            self.selected.clear();
        }
        let places: Vec<String> = texts.iter().map(|(place, _)| place.clone()).collect();
        self.drafts.retain(|place, _| !places.contains(place));
        self.storing.push_back(Storing { takes: None, together, texts });
        self.later = self.wanted;
        // Worth an attempt of its own, whatever has become of the last one.
        self.problem = None;
        if let Some(words) = self.left_open(&decided) {
            self.message = Some(Said::told(words));
        }
        effects.push(Effect::Decide { instead_of, decided, texts: places });
        effects
    }

    /// Whoever calls an issue done may have overlooked what is still open below it.
    fn left_open(&self, decided: &[Decided]) -> Option<String> {
        let shown = self.shown.as_ref()?;
        let done: Vec<u64> =
            decided.iter().filter(|one| one.row.get("state").is_some_and(|to| to == crate::rules::state::DONE)).filter_map(|one| one.issue).collect();
        let parts: Vec<_> = shown.issues.iter().filter(|one| one.open && !done.contains(&one.number)).collect();
        let parent = done.iter().find(|number| parts.iter().any(|one| one.parent == Some(**number)))?;
        let names: Vec<_> = parts.iter().filter(|one| one.parent == Some(*parent)).map(|one| shown.tracker.name(one.number)).collect();
        Some(format!("still open below {}: {}", shown.tracker.name(*parent), names.join(", ")))
    }

    /// Moves the chosen cards, as the same change of the state in the list does it, with what that asks. What begins or ends with the work
    /// of somebody is never skipped without a word.
    pub(super) fn carry(&mut self, right: bool) -> Vec<Effect> {
        let rows = self.meant();
        let (Some(shown), false) = (&self.shown, rows.is_empty()) else { return Vec::new() };
        let columns: Vec<State> =
            shown.tracker.usable_states().filter(|state| !matches!(state.category, Category::Canceled | Category::Duplicate)).cloned().collect();
        let place = |key: &str| columns.iter().position(|state| state.key == key);
        // Where a card goes counts, although it is not there yet.
        let goes = |row: &Row| {
            let of = |one: &&Decided| one.issue == Some(row.issue.number) && decide::matter(one) == Matter::State;
            self.unsent().into_iter().rfind(of).and_then(|one| one.row.get("state")?.as_str().map(str::to_owned))
        };
        let moves: Vec<(Option<usize>, Option<usize>)> = rows.iter().map(|row| (place(&row.issue.state), goes(row).and_then(|key| place(&key)))).collect();
        let (stored, going) = moves[0];
        let Some(here) = going.or(stored).filter(|_| moves.iter().all(|one| *one == moves[0])) else {
            self.message = Some(Said::no(format!("they are not in one column. {} gives all of them one state", sign(Act::Sort))));
            return Vec::new();
        };
        let issues: Vec<Issue> = rows.iter().map(|row| row.issue.clone()).collect();
        // Back to where it is stored is no change but takes the move back.
        if stored.is_some_and(|stored| if right { here < stored } else { here > stored }) {
            let nothing = |issue: &Issue| (Matter::State, Decided { issue: Some(issue.number), row: serde_json::Map::new() });
            let back = issues.iter().map(nothing).collect();
            return self.collect(back, Vec::new());
        }
        let by_hand = |state: &State| matches!(state.category, Category::Backlog | Category::Unstarted);
        let target = if right { columns.get(here + 1) } else { columns[..here].iter().rfind(|state| by_hand(state)) };
        // A project can have states in between that only work brings, such as Merging.
        if right && here < columns.len() - 1 && rows.iter().all(|row| matches!(row.can.get(&Action::Accept), Some(Ok(()) | Err(Reason::OpenPoints(_))))) {
            return self.accept();
        }
        let Some(target) = target.cloned() else {
            self.message = Some(Said::no(if right { "this is the last column" } else { "this is the first column" }.into()));
            return Vec::new();
        };
        if !right && rows.iter().all(|row| row.may(Action::SendBack)) {
            return self.send_back();
        }
        if self.can(Action::Move).is_none() {
            return Vec::new();
        }
        if target.category == Category::Completed {
            return self.next_question(issues, What::Unfinished(target.key));
        }
        if !by_hand(&target) {
            let way = if target.key == crate::rules::state::IN_PROGRESS {
                format!("{} copies the command for an agent", sign(Act::Copy))
            } else {
                format!("{} shows where it can go", sign(Act::Sort))
            };
            self.message = Some(Said::no(format!("it gets to {} by work and not by hand. {way}", target.name)));
            return Vec::new();
        }
        let Some(shown) = &self.shown else { return Vec::new() };
        let means = decide::Means::State(target.key);
        let decided = issues.iter().filter_map(|issue| decide::plan(&shown.tracker, issue, &means, shown.now)).collect();
        self.collect(decided, Vec::new())
    }

    /// To the same place in the next column of the board.
    pub(super) fn across(&mut self, by: isize) -> Vec<Effect> {
        let Some(page) = self.page() else { return Vec::new() };
        let lengths: Vec<usize> = page.sections.iter().map(|section| section.rows.len()).filter(|length| *length > 0).collect();
        let mut row = self.row();
        let mut column = 0;
        while column + 1 < lengths.len() && row >= lengths[column] {
            row -= lengths[column];
            column += 1;
        }
        let next = (column as isize + by).clamp(0, lengths.len().saturating_sub(1) as isize) as usize;
        if next == column || lengths.is_empty() {
            return Vec::new();
        }
        let place = lengths[..next].iter().sum::<usize>() + row.min(lengths[next] - 1);
        self.view_row(place)
    }

    fn view_row(&mut self, place: usize) -> Vec<Effect> {
        self.chosen[self.view as usize] = self.items().get(place).copied();
        self.look()
    }

    /// Whether the next question of this issue is about a document.
    pub(super) fn is_document(row: &Row) -> bool {
        row.asks.as_ref().is_some_and(|asked| asked.kind == Waits::Document)
    }
}
