//! Moving issues up and down in a list that people have ordered (UI-16).
use super::{Act, App, Effect, Shown, Storing, sign};
use crate::{
    rules::{self, Within},
    tracker::{Collected, Decided, Standing},
    tui::{
        decide::{self, Matter},
        keys::Plan,
    },
    work::Split,
};
use std::collections::BTreeSet;

/// The issues of each section, as they stand on the screen.
type Lists = Vec<Vec<u64>>;

impl App {
    /// Moves what is chosen by one place. While an earlier move is still being kept, this one waits for it, because it begins where that ends.
    pub(super) fn shift(&mut self, up: bool) -> Vec<Effect> {
        let sorted = match self.split {
            Split::State => "by state",
            Split::Milestone => "by milestone",
            Split::Sprint => "by sprint",
            Split::Step => "by step",
            Split::Priority | Split::Hand => "",
        };
        if self.view != 2 {
            self.message = Some(format!("{} shows the work, and {} there goes to the order by hand", sign(Act::View(2)), sign(Act::Split)));
            return Vec::new();
        }
        if !sorted.is_empty() {
            self.message = Some(format!("this list is sorted {sorted}. {} goes to an order by hand", sign(Act::Split)));
            return Vec::new();
        }
        let numbers: Vec<u64> = self.meant().iter().map(|row| row.issue.number).collect();
        if numbers.is_empty() {
            return Vec::new();
        }
        self.moves.push((numbers, up));
        self.reorder()
    }

    /// Makes decisions of all moves that wait. Each moved issue has one, which names the issue above it, in the order of the list. So the whole
    /// comes out the same when the request is stored, however often something was moved to and fro.
    pub(super) fn reorder(&mut self) -> Vec<Effect> {
        if self.moves.is_empty() || !self.storing.is_empty() {
            return Vec::new();
        }
        let moves = std::mem::take(&mut self.moves);
        let (Some(within), Some(shown)) = (self.split.within(), &self.shown) else { return Vec::new() };
        let name = |numbers: &[u64]| crate::tui::draw::names(&shown.tracker, numbers);
        let (own, others): (Vec<&Collected>, Vec<_>) = shown
            .collected
            .iter()
            .filter(|one| decide::moved(&one.decision).is_some() && !matches!(one.standing, Standing::Refused(_)))
            .partition(|one| decide::moved(&one.decision) == Some(within));
        if own.iter().any(|one| one.standing == Standing::Sent) {
            self.message = Some("the last order is still on its way. Try again when it is stored".into());
            return Vec::new();
        }
        let mut lists = lists(shown);
        let mut moved: BTreeSet<u64> = own.iter().filter_map(|one| one.decision.issue).collect();
        let mut why = None;
        for (numbers, up) in &moves {
            if others.iter().any(|one| one.decision.issue.is_some_and(|number| numbers.contains(&number))) {
                why = Some(format!("{} also has a new place in the other order. {} sends that first", name(numbers), sign(Act::SendNow)));
                continue;
            }
            match step(&mut lists, numbers, *up) {
                Ok(true) => moved.extend(numbers),
                Ok(false) if within == Within::Priority => {
                    let end = if *up { "first" } else { "last" };
                    why = Some(format!("{} is the {end} of its priority already. {} changes the priority", name(numbers), sign(Act::Plan(Plan::Priority))));
                }
                Ok(false) => {}
                Err(()) => {
                    why = Some(format!(
                        "{} have different priorities, so they have no order among each other. {} changes that",
                        name(numbers),
                        sign(Act::Plan(Plan::Priority))
                    ))
                }
            }
        }
        let decided = decisions(&lists, &moved, within, &base(shown, within));
        // The list still shows the old priority, in which the place would mean nothing once the new one is stored.
        let changes = |number: u64| {
            within == Within::Priority
                && shown.collected.iter().any(|one| one.decision.issue == Some(number) && decide::matter(&one.decision) == Matter::Priority)
        };
        let beside = decided.iter().flat_map(|one| one.issue.into_iter().chain(decide::target(one).map(|(number, _)| number)));
        if let Some(number) = beside.into_iter().find(|number| changes(*number)) {
            self.message = Some(format!("{} gets another priority first. {} sends that", name(&[number]), sign(Act::SendNow)));
            return Vec::new();
        }
        // Of one that is not shown at the moment, nothing is known here.
        let shows = |one: &&&Collected| one.decision.issue.is_some_and(|number| lists.iter().flatten().any(|n| *n == number));
        let instead_of: Vec<u64> = own.iter().filter(shows).map(|one| one.number).collect();
        let before: Vec<&Decided> = own.iter().filter(shows).map(|one| &one.decision).collect();
        let same = before.iter().map(|one| &one.row).eq(decided.iter().map(|one| &one.row));
        self.message = why;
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
        if self.split.within() != Some(Within::Priority) {
            // That order is not on the screen, so nobody can say what comes beside what.
            return (own.iter().filter(|one| concerns(one)).map(|one| one.number).collect(), Vec::new());
        }
        let moved = own.iter().filter_map(|one| one.decision.issue).filter(|number| !numbers.contains(number)).collect();
        let decided = decisions(&without(lists(shown)), &moved, Within::Priority, &without(base(shown, Within::Priority)));
        (own.iter().map(|one| one.number).collect(), decided)
    }

    /// Shows the list as it will be once everything decided is stored.
    pub(super) fn arrange(&mut self) {
        let (Some(within), Some(shown)) = (self.split.within(), &mut self.shown) else { return };
        for section in &mut shown.work.sections {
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
    }
}

fn lists(shown: &Shown) -> Lists {
    shown.work.sections.iter().map(|section| section.rows.iter().map(|row| row.issue.number).collect()).collect()
}

/// As it is stored.
fn base(shown: &Shown, within: Within) -> Lists {
    let list = |section: &crate::work::Section| {
        let mut rows: Vec<_> = section.rows.iter().map(|row| (rules::placed(&row.issue, within), row.issue.number)).collect();
        rows.sort_unstable();
        rows.into_iter().map(|(_, number)| number).collect()
    };
    shown.work.sections.iter().map(list).collect()
}

/// Several go as one block around their next neighbor. False at the end of the list, and an error if they are in different ones.
fn step(lists: &mut Lists, numbers: &[u64], up: bool) -> Result<bool, ()> {
    let list = lists.iter_mut().find(|list| numbers.iter().all(|number| list.contains(number))).ok_or(())?;
    let is_own = |number: &u64| numbers.contains(number);
    let neighbor = if up {
        let first = list.iter().position(is_own).ok_or(())?;
        list[..first].last().copied()
    } else {
        let last = list.iter().rposition(is_own).ok_or(())?;
        list.get(last + 1).copied()
    };
    let Some(neighbor) = neighbor else { return Ok(false) };
    let block: Vec<u64> = list.iter().copied().filter(is_own).collect();
    list.retain(|number| !is_own(number));
    let at = list.iter().position(|number| *number == neighbor).ok_or(())? + usize::from(!up);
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
