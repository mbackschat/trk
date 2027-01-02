//! Moving issues up and down in a list that people have ordered (UI-16).
use super::{Act, App, Effect, Shown, Storing, said::Said, sign};
use crate::{
    rules::{self, Within},
    tracker::{Collected, Decided, Standing},
    tui::{
        decide::{self, Matter},
        keys::{Plan, View},
    },
};
use std::collections::BTreeSet;

/// The issues of each section, as they stand on the screen.
type Lists = Vec<Vec<u64>>;

/// Where issues go. Several go as one block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Move {
    Up,
    Down,
    /// Directly before this one, or after it.
    To(u64, bool),
}

impl App {
    /// Moves what is chosen by one place. While an earlier move is still being kept, this one waits for it, because it begins where that ends.
    pub(super) fn shift(&mut self, up: bool) -> Vec<Effect> {
        if !self.view.is_ranked() {
            let (order, backlog) = (sign(Act::View(View::Order)), sign(Act::View(View::Backlog)));
            self.message = Some(Said::no(format!(
                "{} and {} move an issue in {order}, the order of agents, and in {backlog}, what is not planned",
                sign(Act::Raise),
                sign(Act::Lower)
            )));
            return Vec::new();
        }
        let numbers: Vec<u64> = self.meant().iter().map(|row| row.issue.number).collect();
        self.put(numbers, if up { Move::Up } else { Move::Down })
    }

    pub(super) fn put(&mut self, numbers: Vec<u64>, to: Move) -> Vec<Effect> {
        if !self.filter.is_empty() {
            self.message = Some(Said::no(needs_all()));
            return Vec::new();
        }
        if numbers.is_empty() {
            return Vec::new();
        }
        self.moves.push((numbers, to));
        self.reorder()
    }

    /// Where a held issue would go if it was let go on this row, in words, or why it cannot go there.
    pub(super) fn would_stand(&self, held: u64, target: u64, after: bool) -> Result<(Vec<u64>, Move, String), String> {
        let Some(shown) = &self.shown else { return Err(String::new()) };
        // One of the selected ones takes the others along.
        let numbers: Vec<u64> = if self.selected.contains(&held) { self.selected.iter().copied().collect() } else { vec![held] };
        let name = |numbers: &[u64]| crate::tui::draw::names(&shown.tracker, numbers);
        if !self.filter.is_empty() {
            return Err(needs_all());
        }
        if numbers.contains(&target) {
            return Err("this is one of those that you hold".into());
        }
        if step(&mut lists(shown), &numbers, Move::To(target, after)).is_err() {
            return Err(apart(&name(&[numbers.as_slice(), &[target]].concat())));
        }
        let words = format!("let go: {} {} {}", name(&numbers), if after { "after" } else { "before" }, name(&[target]));
        Ok((numbers, Move::To(target, after), words))
    }

    /// Makes decisions of all moves that wait. Each moved issue has one, which names the issue above it, in the order of the list. So the whole
    /// comes out the same when the request is stored, however often something was moved to and fro.
    pub(super) fn reorder(&mut self) -> Vec<Effect> {
        if self.moves.is_empty() || !self.storing.is_empty() {
            return Vec::new();
        }
        let moves = std::mem::take(&mut self.moves);
        let (within, Some(shown)) = (Within::Priority, &self.shown) else { return Vec::new() };
        let name = |numbers: &[u64]| crate::tui::draw::names(&shown.tracker, numbers);
        let (own, others): (Vec<&Collected>, Vec<_>) = shown
            .collected
            .iter()
            .filter(|one| decide::moved(&one.decision).is_some() && !matches!(one.standing, Standing::Refused(_)))
            .partition(|one| decide::moved(&one.decision) == Some(within));
        if own.iter().any(|one| one.standing == Standing::Sent) {
            self.message = Some(Said::no("the last order is still on its way. Try again when it is stored".into()));
            return Vec::new();
        }
        let mut lists = lists(shown);
        let mut moved: BTreeSet<u64> = own.iter().filter_map(|one| one.decision.issue).collect();
        let mut why = None;
        for (numbers, to) in &moves {
            if others.iter().any(|one| one.decision.issue.is_some_and(|number| numbers.contains(&number))) {
                why = Some(format!("{} also has a new place in the other order. {} stores that first", name(numbers), sign(Act::SendNow)));
                continue;
            }
            match step(&mut lists, numbers, *to) {
                Ok(true) => moved.extend(numbers),
                Ok(false) => {
                    let end = if *to == Move::Up { "first" } else { "last" };
                    why = Some(format!("{} is the {end} of its priority already. {} changes the priority", name(numbers), sign(Act::Plan(Plan::Priority))));
                }
                Err(()) => why = Some(apart(&name(numbers))),
            }
        }
        let decided = decisions(&lists, &moved, within, &base(shown, within));
        // The list still shows the old priority, in which the place would mean nothing once the new one is stored.
        let changes = |number: u64| shown.collected.iter().any(|one| one.decision.issue == Some(number) && decide::matter(&one.decision) == Matter::Priority);
        let beside = decided.iter().flat_map(|one| one.issue.into_iter().chain(decide::target(one).map(|(number, _)| number)));
        if let Some(number) = beside.into_iter().find(|number| changes(*number)) {
            self.message = Some(Said::told(format!("{} gets another priority first. {} stores that", name(&[number]), sign(Act::SendNow))));
            return Vec::new();
        }
        // Of one that is not shown at the moment, nothing is known here.
        let shows = |one: &&&Collected| one.decision.issue.is_some_and(|number| lists.iter().flatten().any(|n| *n == number));
        let instead_of: Vec<u64> = own.iter().filter(shows).map(|one| one.number).collect();
        let before: Vec<&Decided> = own.iter().filter(shows).map(|one| &one.decision).collect();
        let same = before.iter().map(|one| &one.row).eq(decided.iter().map(|one| &one.row));
        self.message = why.map(Said::told);
        if same {
            return Vec::new();
        }
        self.storing.push_back(Storing::default());
        self.later = self.wanted;
        self.problem = None;
        vec![Effect::Decide { instead_of, decided, texts: Vec::new() }]
    }

    /// Issues that get another priority give up a place in the old one, and what was moved beside them keeps its own (UI-27). The decisions to
    /// take back, and those that come instead.
    pub(super) fn without_place(&self, numbers: &[u64]) -> (Vec<u64>, Vec<Decided>) {
        let Some(shown) = self.shown.as_ref().filter(|_| !numbers.is_empty()) else { return Default::default() };
        let waits = |one: &&Collected| one.standing != Standing::Sent && decide::moved(&one.decision) == Some(Within::Priority);
        let own: Vec<&Collected> = shown.collected.iter().filter(waits).collect();
        let concerns = |one: &&Collected| {
            let beside = decide::target(&one.decision).map(|(number, _)| number);
            one.decision.issue.into_iter().chain(beside).any(|number| numbers.contains(&number))
        };
        if !own.iter().any(concerns) {
            return Default::default();
        }
        let without = |lists: Lists| -> Lists { lists.into_iter().map(|list| list.into_iter().filter(|number| !numbers.contains(number)).collect()).collect() };
        let moved = own.iter().filter_map(|one| one.decision.issue).filter(|number| !numbers.contains(number)).collect();
        let decided = decisions(&without(lists(shown)), &moved, Within::Priority, &without(base(shown, Within::Priority)));
        (own.iter().map(|one| one.number).collect(), decided)
    }

    /// Shows the list as it will be once everything decided is stored.
    pub(super) fn arrange(&mut self) {
        // While somebody types, the last search that was answered stays in sight.
        let (typing, query) = (self.searches(), self.query());
        let documents = self.documents.clone();
        let (within, by, Some(shown)) = (Within::Priority, self.by, &mut self.shown) else { return };
        (shown.by, shown.documents) = (by, documents);
        for section in shown.order.sections.iter_mut().chain(&mut shown.backlog.sections) {
            section.rows.sort_by_key(|row| rules::placed(&row.issue, within));
            for one in shown.collected.iter().filter(|one| !matches!(one.standing, Standing::Refused(_)) && decide::moved(&one.decision) == Some(within)) {
                let place = |number: Option<u64>| section.rows.iter().position(|row| Some(row.issue.number) == number);
                let (Some(from), Some((target, after))) = (place(one.decision.issue), decide::target(&one.decision)) else { continue };
                if place(Some(target)).is_none() || one.decision.issue == Some(target) {
                    continue;
                }
                let row = section.rows.remove(from);
                let at = section.rows.iter().position(|row| row.issue.number == target).expect("found above");
                section.rows.insert(at + usize::from(after), row);
            }
        }
        let filter = if typing { shown.filter.clone() } else { query };
        shown.sift(&filter);
    }
}

/// What agents take, and what nobody has planned. No issue is in both.
fn ranked(shown: &Shown) -> impl Iterator<Item = &crate::work::Section> {
    shown.order.sections.iter().chain(&shown.backlog.sections)
}

fn lists(shown: &Shown) -> Lists {
    ranked(shown).map(|section| section.rows.iter().map(|row| row.issue.number).collect()).collect()
}

/// As it is stored.
fn base(shown: &Shown, within: Within) -> Lists {
    let list = |section: &crate::work::Section| {
        let mut rows: Vec<_> = section.rows.iter().map(|row| (rules::placed(&row.issue, within), row.issue.number)).collect();
        rows.sort_unstable();
        rows.into_iter().map(|(_, number)| number).collect()
    };
    ranked(shown).map(list).collect()
}

fn needs_all() -> String {
    format!("an order needs the whole list. {} ends the search", sign(Act::Clear))
}

fn apart(names: &str) -> String {
    format!("{names} have different priorities, so they have no order among each other. {} changes that", sign(Act::Plan(Plan::Priority)))
}

/// Several go as one block. False at the end of the list, and an error if they are in different ones.
fn step(lists: &mut Lists, numbers: &[u64], to: Move) -> Result<bool, ()> {
    let list = lists.iter_mut().find(|list| numbers.iter().all(|number| list.contains(number))).ok_or(())?;
    let is_own = |number: &u64| numbers.contains(number);
    let (neighbor, after) = match to {
        Move::Up => (list[..list.iter().position(is_own).ok_or(())?].last().copied(), false),
        Move::Down => (list.get(list.iter().rposition(is_own).ok_or(())? + 1).copied(), true),
        Move::To(target, after) => (Some(target), after),
    };
    let Some(neighbor) = neighbor else { return Ok(false) };
    if !list.contains(&neighbor) {
        return Err(());
    }
    let block: Vec<u64> = list.iter().copied().filter(is_own).collect();
    list.retain(|number| !is_own(number));
    let at = list.iter().position(|number| *number == neighbor).ok_or(())? + usize::from(after);
    list.splice(at..at, block);
    Ok(true)
}

/// From the top, so that the one above has its place already. Nothing if all of a list is where it was.
fn decisions(lists: &Lists, moved: &BTreeSet<u64>, within: Within, base: &Lists) -> Vec<Decided> {
    let mut decided = Vec::new();
    for (list, _) in lists.iter().zip(base).filter(|(list, base)| list != base) {
        for (at, number) in list.iter().enumerate().filter(|(_, number)| moved.contains(number)) {
            let above = at.checked_sub(1).map(|at| (list[at], true));
            let below = || list.iter().find(|number| !moved.contains(number)).or_else(|| list.get(at + 1)).map(|number| (*number, false));
            if let Some((target, after)) = above.or_else(below) {
                decided.push(decide::place(*number, target, after, within));
            }
        }
    }
    decided
}
