//! What only the other end of a relation stores, and issues nested below their parents (CL-44).
use super::{Exit, Session, show};
use crate::cli::{commits, reading};
use crate::rules::{self, Issue, Tracker};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const FIELDS: &[&str] =
    &["ancestors", "children", "blocks", "duplicates", "mentions", "mentioned_by", "relations", "blockers_elsewhere", "same_files"];

/// Whether a relation says already what a mention would only repeat.
fn tied(a: &Issue, b: &Issue) -> bool {
    let one = |a: &Issue, b: &Issue| {
        a.parent == Some(b.number) || a.duplicate_of == Some(b.number) || a.blocked_by.contains(&b.number) || a.related.contains(&b.number)
    };
    one(a, b) || one(b, a)
}

pub(super) struct Family {
    issues: BTreeMap<u64, Issue>,
    /// Asked of Git at most once, and only for the field that needs it.
    beside: commits::Beside,
}

/// Whether the fields need every issue of the tracker.
pub(super) fn wanted(fields: &str) -> bool {
    fields.split(',').any(|field| FIELDS.contains(&field.trim()))
}

pub(super) fn check(fields: &str) -> Result<(), String> {
    let own: Vec<_> = fields.split(',').filter(|field| !FIELDS.contains(&field.trim())).collect();
    if own.is_empty() {
        return Ok(());
    }
    show::check_fields(&own.join(",")).map_err(|error| format!("{error}, {}", FIELDS.join(", ")))
}

impl Family {
    pub(super) fn read(s: &Session) -> Result<Self, Exit> {
        let issues: BTreeMap<u64, Issue> = s.copy_all()?.into_iter().map(|issue| (issue.number, issue)).collect();
        let open = issues.values().filter(|issue| issue.is_open()).map(|issue| issue.number).collect();
        Ok(Self { issues, beside: commits::Beside::of(&s.project.root, &s.entry, open) })
    }

    fn numbers(&self, tracker: &Tracker, issue: &Issue, field: &str) -> Vec<u64> {
        let those = |fits: &dyn Fn(&Issue) -> bool| self.issues.values().filter(|other| fits(other)).map(|other| other.number).collect();
        match field {
            "ancestors" => {
                let mut above = Vec::new();
                let mut next = issue.parent;
                // A damaged family can lead back to itself.
                while let Some(parent) = next.filter(|n| *n != issue.number && !above.contains(n)) {
                    above.push(parent);
                    next = self.issues.get(&parent).and_then(|p| p.parent);
                }
                above
            }
            "children" => those(&|other| other.parent == Some(issue.number)),
            "blocks" => those(&|other| other.blocked_by.contains(&issue.number)),
            "mentions" => rules::mentions(issue, &tracker.key).into_iter().filter(|n| self.issues.get(n).is_none_or(|other| !tied(issue, other))).collect(),
            "mentioned_by" => those(&|other| !tied(issue, other) && rules::mentions(other, &tracker.key).contains(&issue.number)),
            _ => those(&|other| other.duplicate_of == Some(issue.number)),
        }
    }

    /// Each as number and state, because an agent would otherwise ask for the states next. A missing issue has none.
    pub(super) fn value(&self, tracker: &Tracker, issue: &Issue, field: &str) -> Value {
        if field == "relations" {
            let row = |(n, word): (&rules::Named, &str)| json!({"name": word, "number": n.to, "state": self.issues.get(&n.to).map(|other| tracker.state_name(&other.state))});
            return tracker.relation_words(issue).map(row).collect();
        }
        if field == "blockers_elsewhere" {
            // Without a finished blocker there is nothing to ask Git for.
            let delivered = |n: &&u64| issue.is_open() && self.issues.get(n).is_some_and(Issue::is_completed);
            let wanted: BTreeSet<u64> = issue.blocked_by.iter().filter(delivered).copied().collect();
            return self.beside.elsewhere(Some(&wanted)).iter().map(|(n, one)| one.json(*n)).collect();
        }
        if field == "same_files" {
            let open: Vec<&Issue> = self.issues.values().filter(|other| other.is_open()).collect();
            return self.beside.overlaps(&[issue], &open).iter().map(commits::json).collect();
        }
        let row = |n| json!({"number": n, "state": self.issues.get(&n).map(|other| tracker.state_name(&other.state))});
        self.numbers(tracker, issue, field).into_iter().map(row).collect()
    }

    /// Who still waits for this issue, and what was filed a second time.
    fn facts(&self, tracker: &Tracker, issue: &Issue) -> Vec<String> {
        const MOST: usize = 10;
        let mut facts = Vec::new();
        for (field, words) in [("blocks", "blocks"), ("duplicates", "duplicated by")] {
            let mut numbers = self.numbers(tracker, issue, field);
            if field == "blocks" {
                numbers.retain(|n| issue.is_open() && self.issues.get(n).is_some_and(Issue::is_open));
            }
            if numbers.is_empty() {
                continue;
            }
            let called = |n: u64| if field == "blocks" { show::named(tracker, issue, rules::Edge::Blocks, n) } else { String::new() };
            let name =
                |n: &u64| format!("{} {}{}", tracker.name(*n), self.issues.get(n).map_or("missing", |other| tracker.state_name(&other.state)), called(*n));
            let more = if numbers.len() > MOST { format!(" and {} more", numbers.len() - MOST) } else { String::new() };
            facts.push(format!("{words} {}{more}", numbers.iter().take(MOST).map(name).collect::<Vec<_>>().join(", ")));
        }
        facts
    }
}

pub(super) fn incoming(s: &Session, tracker: &Tracker, issue: &Issue) -> Vec<String> {
    // Damage in another issue must not hide this one, and must not look as if nobody waited.
    Family::read(s).map_or_else(|_| vec!["who waits for it is unknown, see trk doctor".into()], |family| family.facts(tracker, issue))
}

/// The same as [`incoming`] for a person: each with its title, and the words and number apart.
pub(super) fn waiting(s: &Session, tracker: &Tracker, issue: &Issue) -> Vec<(String, String)> {
    let Ok(family) = Family::read(s) else { return vec![("who waits for it is unknown, see trk doctor".into(), String::new())] };
    let mut rows = Vec::new();
    for (field, words) in [("blocks", "blocks"), ("duplicates", "duplicated by")] {
        for number in family.numbers(tracker, issue, field) {
            let Some(other) = family.issues.get(&number).filter(|other| field != "blocks" || issue.is_open() && other.is_open()) else { continue };
            rows.push((format!("{words} {}", tracker.name(number)), reading::with_state(tracker, other)));
        }
    }
    rows
}

/// Parents before their children, both in the order they had. Returns how deep each issue lies among those that are listed.
pub(super) fn nest(issues: Vec<Issue>) -> (Vec<Issue>, Vec<usize>) {
    let listed: BTreeSet<u64> = issues.iter().map(|i| i.number).collect();
    let mut below: BTreeMap<Option<u64>, Vec<usize>> = BTreeMap::new();
    for (index, issue) in issues.iter().enumerate() {
        below.entry(issue.parent.filter(|p| listed.contains(p))).or_default().push(index);
    }
    let mut order: Vec<(usize, usize)> = Vec::new();
    let mut open: Vec<(usize, usize)> = below.get(&None).into_iter().flatten().rev().map(|index| (*index, 0)).collect();
    while let Some((index, depth)) = open.pop() {
        order.push((index, depth));
        open.extend(below.get(&Some(issues[index].number)).into_iter().flatten().rev().map(|child| (*child, depth + 1)));
    }
    // Issues of a loop have no beginning. They are listed all the same.
    let placed: BTreeSet<usize> = order.iter().map(|(index, _)| *index).collect();
    order.extend((0..issues.len()).filter(|index| !placed.contains(index)).map(|index| (index, 0)));
    let mut issues: Vec<_> = issues.into_iter().map(Some).collect();
    order.into_iter().filter_map(|(index, depth)| Some((issues[index].take()?, depth))).unzip()
}
