//! In which order open issues can be done, and which of them belong into one hand (CL-45, CL-46).
use super::{Context, Issue, Queue, Tracker, View, agent::in_selection, overview::observe, work::Work};
use crate::storage::Result;
use std::collections::{BTreeMap, BTreeSet};

pub struct Step {
    /// 1 waits for nothing, 2 for something in step 1. None if it waits for itself through a damaged loop.
    pub step: Option<usize>,
    /// Open issues directly before it, listed or not. For part of a batch those of the whole batch.
    pub after: Vec<u64>,
    /// How many open issues wait for it, also through others.
    pub behind: usize,
}

pub struct Order {
    pub steps: BTreeMap<u64, Step>,
    /// The best of the given issues that can be claimed now, and how many are just as good.
    pub start: Option<(u64, usize)>,
    /// What a claim without a number would take.
    pub next: Option<u64>,
    pub loose: Vec<Loose>,
    /// When it was found out. A sprint can begin at any moment.
    pub at: super::Time,
}

/// A parent waits, and these parts of it can start all the same. As in Linear, a relation holds for the issue that has it.
pub struct Loose {
    pub parent: u64,
    pub blocker: u64,
    /// Without those that wait for another one of them.
    pub parts: Vec<u64>,
}

/// Parts of the given parents that do not share the wait of their parent (CL-45).
pub fn loose(view: &dyn View, context: &Context, parents: &BTreeSet<u64>) -> Result<Vec<Loose>> {
    observe(view, context, |work: &mut Work| {
        let waits = work.waits()?;
        let open = work.open()?;
        Ok(parts_ahead(&open, &open.keys().map(|n| (*n, waits.before(*n))).collect(), parents))
    })
}

fn parts_ahead(open: &BTreeMap<u64, &Issue>, before: &BTreeMap<u64, BTreeSet<u64>>, parents: &BTreeSet<u64>) -> Vec<Loose> {
    let ordinary = |n: &u64| open.get(n).is_some_and(|i| !i.batch);
    let below = |number: u64, top: u64| {
        let mut seen = BTreeSet::new();
        std::iter::successors(open[&number].parent, |n| open.get(n)?.parent).take_while(|n| ordinary(n) && seen.insert(*n)).any(|n| n == top)
    };
    let mut found = Vec::new();
    for parent in parents.iter().filter(|n| ordinary(n)) {
        for blocker in open[parent].blocked_by.iter().filter(|b| open.contains_key(b) && !below(**b, *parent)) {
            let first = closure(before, *blocker);
            let free: BTreeSet<u64> =
                open.keys().filter(|n| below(**n, *parent) && !first.contains(n) && !closure(before, **n).contains(blocker)).copied().collect();
            let parts: Vec<u64> = free.iter().filter(|n| closure(before, **n).is_disjoint(&free)).copied().collect();
            if !parts.is_empty() {
                found.push(Loose { parent: *parent, blocker: *blocker, parts });
            }
        }
    }
    found
}

/// The usual order of a list: by state, what was closed last first, then by priority and age.
pub fn by_state(tracker: &Tracker, issues: &mut [Issue]) {
    let place = |issue: &Issue| tracker.states.iter().position(|state| state.key == issue.state);
    // Priority 0 means none and comes after 4.
    issues.sort_by_key(|i| (place(i), i.completed.or(i.canceled).map(std::cmp::Reverse), i.priority.wrapping_sub(1), tracker.placed(i), i.created, i.number));
}

/// As many issues of one milestone as a schedule shows.
pub const SCHEDULED: usize = 20;

/// The order in which the work is given out (MI-12). Those that wait for each other have no step and come last.
pub fn by_turn(tracker: &Tracker, order: &Order, issues: &mut [Issue]) {
    let step = |issue: &Issue| order.steps.get(&issue.number).and_then(|step| step.step).unwrap_or(usize::MAX);
    issues.sort_by_key(|i| (step(i), tracker.turn(i, order.at), tracker.placed(i), i.created, i.number));
}

/// Everything that has to be closed first, also through others.
fn closure(before: &BTreeMap<u64, BTreeSet<u64>>, number: u64) -> BTreeSet<u64> {
    let (mut seen, mut left) = (BTreeSet::new(), vec![number]);
    while let Some(n) = left.pop() {
        left.extend(before.get(&n).into_iter().flatten().filter(|b| seen.insert(**b)));
    }
    seen
}

/// How many open issues wait for each open one, also through others.
pub(super) fn behind(work: &mut Work) -> super::Rule<BTreeMap<u64, usize>> {
    let waits = work.waits()?;
    Ok(counted(&work.open()?.keys().map(|n| (*n, waits.before(*n))).collect()))
}

fn counted(before: &BTreeMap<u64, BTreeSet<u64>>) -> BTreeMap<u64, usize> {
    let mut dependents: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for (n, before) in before {
        for blocker in before {
            dependents.entry(*blocker).or_default().push(*n);
        }
    }
    let behind = |number: u64| {
        let (mut seen, mut waiting) = (BTreeSet::from([number]), vec![number]);
        while let Some(n) = waiting.pop() {
            waiting.extend(dependents.get(&n).into_iter().flatten().filter(|d| seen.insert(**d)));
        }
        seen.len() - 1
    };
    before.keys().map(|n| (*n, behind(*n))).collect()
}

/// Steps follow from all open issues, so that a prerequisite outside the selection still counts.
pub fn order(view: &dyn View, context: &Context, selected: &BTreeSet<u64>, queue: Option<&Queue>) -> Result<Order> {
    observe(view, context, |work: &mut Work| {
        let waits = work.waits()?;
        let queue = queue.map(|queue| queue.scope.resolve(&work.tracker)).transpose()?;
        let ready = in_selection(work, &[queue.as_ref()])?;
        let tracker = work.tracker.clone();
        let at = work.context.now;
        let open = work.open()?;
        let before: BTreeMap<u64, BTreeSet<u64>> = open.keys().map(|n| (*n, waits.before(*n))).collect();
        let mut level: BTreeMap<u64, usize> = BTreeMap::new();
        loop {
            let found: Vec<_> = before
                .iter()
                .filter(|(n, _)| !level.contains_key(n))
                .filter_map(|(n, before)| before.iter().map(|b| level.get(b).copied()).try_fold(0, |most, l| Some(most.max(l?))).map(|most| (*n, most + 1)))
                .collect();
            if found.is_empty() {
                break;
            }
            level.extend(found);
        }
        let behind = counted(&before);
        let steps: BTreeMap<_, _> = selected
            .iter()
            .filter_map(|n| Some((*n, Step { step: level.get(n).copied(), after: before.get(n)?.iter().copied().collect(), behind: behind[n] })))
            .collect();
        let rank = |n: &u64| (tracker.turn(open[n], at), tracker.placed(open[n]), std::cmp::Reverse(steps[n].behind));
        let able: Vec<_> = ready.iter().filter(|n| steps.contains_key(n)).copied().collect();
        // The first of equals, which is the one waiting longest.
        let start = able.iter().min_by_key(|n| rank(n)).map(|best| (*best, able.iter().filter(|n| rank(n) == rank(best)).count() - 1));
        Ok(Order { start, next: ready.first().copied(), steps, loose: parts_ahead(&open, &before, selected), at })
    })
}

/// Marks a reason that is no common name: the first of the two waits for the second.
pub const WAITS: &str = "waits ";

/// Issues that name the same rare thing, with what they name. Only a hint: nothing here groups them.
pub fn together(issues: &[&Issue]) -> BTreeMap<Vec<u64>, Vec<String>> {
    /// What more issues than this have in common says nothing about any two of them. A longer row is too much for one session.
    const RARE: usize = 5;
    let mut naming: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    for issue in issues {
        let texts = std::iter::once(&issue.description).chain(issue.criteria.iter().map(|c| &c.text));
        for name in texts.flat_map(|text| references(text)).chain(issue.links.iter().map(|l| l.url.clone())).chain(issue.touched()) {
            naming.entry(name).or_default().insert(issue.number);
        }
    }
    let mut groups: BTreeMap<Vec<u64>, Vec<String>> = BTreeMap::new();
    for (name, numbers) in naming.into_iter().filter(|(_, numbers)| (2..=RARE).contains(&numbers.len())) {
        groups.entry(numbers.into_iter().collect()).or_default().push(name);
    }
    // Each issue with all that has to come before it, because one session can do a whole row.
    let open: BTreeSet<u64> = issues.iter().map(|i| i.number).collect();
    let before: BTreeMap<u64, BTreeSet<u64>> = issues.iter().map(|i| (i.number, i.blocked_by.intersection(&open).copied().collect())).collect();
    for number in &open {
        let mut row = closure(&before, *number);
        row.insert(*number);
        if (2..=RARE).contains(&row.len()) {
            let waits = row.iter().flat_map(|n| before[n].iter().map(move |b| format!("{WAITS}{n} {b}"))).collect::<Vec<_>>();
            groups.entry(row.into_iter().collect()).or_default().extend(waits);
        }
    }
    groups
}

/// The files that an issue names or that work on it has changed, by their path in the project.
pub fn files_of(issue: &Issue) -> BTreeSet<String> {
    let texts = std::iter::once(&issue.description).chain(issue.criteria.iter().map(|criterion| &criterion.text));
    let named = texts.flat_map(|text| references(text)).filter(|name| name.contains('/')).map(|name| name.split('#').next().unwrap_or_default().to_owned());
    // An address begins with the name of a computer.
    let is_file = |name: &String| name.split('/').next().is_some_and(|first| !first.trim_start_matches('.').contains('.'));
    named.filter(is_file).chain(issue.touched()).collect()
}

/// Files, addresses and names such as LB-42 in a text.
pub(super) fn references(text: &str) -> BTreeSet<String> {
    let words = text.split(|c: char| !(c.is_alphanumeric() || "_./#-".contains(c))).map(|word| word.trim_matches(|c| "./#-".contains(c)));
    let file = |word: &str| word.split('#').next().and_then(|path| path.rsplit_once('/')).is_some_and(|(_, name)| name.contains('.'));
    let name = |word: &str| {
        word.split_once('-').is_some_and(|(key, number)| {
            key.len() >= 2 && key.chars().all(|c| c.is_ascii_uppercase()) && !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
        })
    };
    words.filter(|word| file(word) || name(word)).map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn cl_46_references_are_files_and_names_but_not_ordinary_words() {
        let found = super::references("See (docs/a-b.md#part), LB-42. Either/or, UTF-8x and e.g. ../src/x.rs; https://example.invalid/p.html");
        assert_eq!(found.into_iter().collect::<Vec<_>>(), ["LB-42", "docs/a-b.md#part", "example.invalid/p.html", "src/x.rs"]);
    }
}
