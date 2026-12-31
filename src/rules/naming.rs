//! Names that a project gives to relations, `docs/specs/issues.md#named-relations`.
//!
//! A name says more about an edge that is there, "related" or "blocked by". It is no third kind of edge, so blockers, loops, merges and
//! repairs need no rules of their own for it, and a wording can never decide whether work may start.
use super::{Context, Decision, Edit, Issue, Rule, Tracker, View, decide, labels::same, refuse, work::Work};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// By its key, which is the name it was created with and which nobody else ever gets.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RelationName {
    /// Only if it differs from the key.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// From the other end. Without one, both ends say the same.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inverse: Option<String>,
    /// The issue that has it waits for the other one.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub blocks: bool,
    /// Earlier names, and whether each was that of the inverse. They keep leading here.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    former: BTreeMap<String, bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
}

/// Kept at both ends like "related", so that either end shows, finds, passes on and takes back what it is called.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Named {
    pub relation: String,
    pub to: u64,
    /// This end has the inverse name.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inverse: bool,
}

/// What a name says something about, seen from one end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Related,
    Waits,
    Blocks,
}

/// Issues that are only related, and those with a name for it.
pub type Relates = (Vec<u64>, Vec<(String, u64)>);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelationEdit {
    pub inverse: Option<String>,
    pub blocks: bool,
    pub rename: Option<String>,
    pub removed: Option<bool>,
}

/// These already mean something here, some of them in `trk ls --has`.
pub const OWN_WORDS: [&str; 35] = [
    "parent",
    "part of",
    "child",
    "children",
    "open-children",
    "blocks",
    "blocked by",
    "blockers",
    "relates",
    "related",
    "related to",
    "duplicate",
    "duplicate of",
    "duplicates",
    "duplicated by",
    "mentions",
    "none",
    "label",
    "milestone",
    "sprint",
    "assignee",
    "lead",
    "priority",
    "estimate",
    "due",
    "snooze",
    "snoozed",
    "description",
    "criteria",
    "links",
    "attachments",
    "questions",
    "comments",
    "open-discussion",
    "project",
];

impl Tracker {
    pub fn relation_names(&self) -> impl Iterator<Item = (&String, &RelationName)> {
        self.policy.iter().flat_map(|p| p.relation_names.iter())
    }

    fn relation_info(&self, key: &str) -> Option<&RelationName> {
        self.policy.as_ref()?.relation_names.get(key)
    }

    /// What it is called at one of its ends.
    pub fn relation_word<'a>(&'a self, key: &'a str, inverse: bool) -> &'a str {
        let info = self.relation_info(key);
        let name = info.and_then(|info| info.name.as_deref()).unwrap_or(key);
        info.filter(|_| inverse).and_then(|info| info.inverse.as_deref()).unwrap_or(name)
    }

    fn find_relation(&self, word: &str) -> Option<(&String, bool)> {
        let current = |inverse: bool| {
            self.relation_names()
                .find(move |(key, info): &(&String, &RelationName)| (!inverse || info.inverse.is_some()) && same(self.relation_word(key, inverse), word))
        };
        let former = || {
            self.relation_names().find_map(|(key, info)| {
                let earlier = info.former.iter().find(|(name, _)| same(name, word)).map(|(_, inverse)| *inverse);
                Some((key, earlier.or_else(|| same(key, word).then_some(false))?))
            })
        };
        current(false).map(|(key, _)| (key, false)).or_else(|| current(true).map(|(key, _)| (key, true))).or_else(former)
    }

    /// The key for a name, and whether it is the name at the other end.
    pub fn relation(&self, word: &str) -> std::result::Result<(String, bool), String> {
        let define = "Define one: trk relation \"implements\" --inverse \"implemented by\"";
        match self.find_relation(word) {
            Some((key, _)) if self.relation_info(key).is_some_and(|info| info.removed) => {
                Err(format!("{word} was removed. trk relation {key:?} --restore brings it back"))
            }
            Some((key, inverse)) => Ok((key.clone(), inverse)),
            None => {
                let words: Vec<_> = self.relation_names().filter(|(_, info)| !info.removed).map(|(key, info)| info.words(self, key)).collect();
                let known = if words.is_empty() { "This project has none".into() } else { format!("This project has: {}", words.join(", ")) };
                Err(format!("no relation is called {word:?}. {known}. {define}"))
            }
        }
    }

    /// Also for a relation that has been removed.
    pub fn is_relation(&self, name: &Named, word: &str) -> bool {
        self.find_relation(word).is_some_and(|(key, _)| *key == name.relation)
    }

    pub fn relation_edge(&self, word: &str) -> std::result::Result<Edge, String> {
        self.relation(word).map(|(relation, inverse)| self.edge(&Named { relation, to: 0, inverse }))
    }

    fn edge(&self, name: &Named) -> Edge {
        match self.relation_info(&name.relation) {
            Some(info) if info.blocks && name.inverse => Edge::Blocks,
            Some(info) if info.blocks => Edge::Waits,
            _ => Edge::Related,
        }
    }

    /// What an issue calls this edge.
    pub fn edge_words<'a>(&'a self, issue: &'a Issue, edge: Edge, to: u64) -> Vec<&'a str> {
        self.relation_words(issue).filter(|(n, _)| n.to == to && self.edge(n) == edge).map(|(_, word)| word).collect()
    }

    pub fn relation_words<'a>(&'a self, issue: &'a Issue) -> impl Iterator<Item = (&'a Named, &'a str)> {
        let used = issue.named.iter().filter(|n| self.relation_info(&n.relation).is_some_and(|info| !info.removed));
        used.map(|n| (n, self.relation_word(&n.relation, n.inverse)))
    }

    fn mirrored(&self, name: &Named, from: u64) -> Named {
        let same_word = self.relation_info(&name.relation).is_none_or(|info| info.inverse.is_none());
        Named { relation: name.relation.clone(), to: from, inverse: !same_word && !name.inverse }
    }
}

impl RelationName {
    /// `implements / implemented by`
    pub fn words(&self, tracker: &Tracker, key: &str) -> String {
        let name = tracker.relation_word(key, false);
        self.inverse.as_ref().map_or_else(|| name.to_owned(), |inverse| format!("{name} / {inverse}"))
    }
}

impl Issue {
    pub fn has_relation(&self, (key, inverse): &(String, bool), to: Option<u64>) -> bool {
        self.named.iter().any(|n| n.relation == *key && n.inverse == *inverse && to.is_none_or(|to| n.to == to))
    }
}

/// Defines a relation, or changes the one that has this name.
pub fn edit_relation(view: &dyn View, context: &Context, word: &str, edit: &RelationEdit) -> Result<Decision<(String, Tracker)>> {
    decide(view, context, |work| {
        if work.tracker.policy.is_none() {
            return refuse("names for relations need format 3. Preview the conversion with trk upgrade");
        }
        let known = work.tracker.find_relation(word).map(|(key, inverse)| (key.clone(), inverse));
        let (key, mut info) = match &known {
            Some((key, _)) => (key.clone(), work.tracker.relation_info(key).cloned().expect("just found")),
            None if edit.rename.is_some() || edit.removed.is_some() => return refuse(work.tracker.relation(word).expect_err("nobody has this name")),
            None => {
                let info = RelationName { inverse: edit.inverse.clone().map(|name| name.trim().to_owned()), blocks: edit.blocks, ..RelationName::default() };
                (word.trim().to_owned(), info)
            }
        };
        if let Some((_, at_inverse)) = &known {
            if info.removed && edit.removed.is_none() {
                work.tracker.relation(word)?;
            }
            if edit.blocks && !info.blocks {
                return refuse(format!("{word} never made anybody wait, and issues rely on that. Define another relation for it"));
            }
            if edit.removed == Some(true) && work.context.agent.is_some() {
                return refuse(format!("only a person can remove a relation: trk relation {key:?} --remove"));
            }
            info.removed = edit.removed.unwrap_or(info.removed);
            if let Some(wanted) = &edit.inverse {
                let other_end = info.inverse.is_some().then(|| work.tracker.relation_word(&key, !at_inverse).to_owned());
                match other_end {
                    None => return refuse(format!("{word} means the same at both ends, and issues rely on that. Define another relation with two names")),
                    Some(now) if !same(&now, wanted) => {
                        return refuse(format!("the other end of {word} is called {now}. To change that: trk relation {now:?} --rename {:?}", wanted.trim()));
                    }
                    Some(_) => {}
                }
            }
            if let Some(new) = &edit.rename {
                info.former.insert(work.tracker.relation_word(&key, *at_inverse).to_owned(), *at_inverse);
                if *at_inverse {
                    info.inverse = Some(new.trim().into());
                } else {
                    info.name = Some(new.trim().to_owned()).filter(|name| *name != key);
                }
            }
        }
        let name = info.name.clone().unwrap_or_else(|| key.clone());
        info.former.retain(|old, _| !same(old, &name) && !info.inverse.as_ref().is_some_and(|inverse| same(old, inverse)));
        for (new, inverse) in [Some((&name, false)), info.inverse.as_ref().map(|name| (name, true))].into_iter().flatten() {
            if new.is_empty() || new.chars().count() > 40 || new.contains(['=', ',', ';', '\n', '\r', '/']) || new.parse::<u64>().is_ok() {
                return refuse("a relation needs a name of up to 40 characters without , ; = / and line breaks");
            }
            if OWN_WORDS.iter().any(|own| same(own, new)) {
                return refuse(format!("{new} has a meaning of its own here. Choose another name"));
            }
            match work.tracker.find_relation(new) {
                Some((other, _)) if *other != key => return refuse(format!("{new} belongs to the relation {other}, or did earlier. Choose another name")),
                // Otherwise an old command would record the opposite.
                Some((_, end)) if end != inverse => return refuse(format!("{new} is or was the name of the other end. Choose another name")),
                _ => {}
            }
        }
        if info.inverse.as_ref().is_some_and(|inverse| same(inverse, &name)) {
            return refuse("both ends have the same name. Leave out --inverse if the relation means the same at both ends");
        }
        if info.blocks && info.inverse.is_none() {
            return refuse("one issue waits for the other, so name both ends: --inverse");
        }
        work.tracker.policy.as_mut().expect("checked above").relation_names.insert(key.clone(), info);
        Ok((key, work.tracker.clone()))
    })
}

/// What names stand for. It follows from the definitions alone and not from what is stored.
pub(super) struct Resolved {
    /// With the edges that the names need.
    pub edit: Edit,
    names: Vec<Named>,
}

fn named(tracker: &Tracker, names: &[(String, u64)]) -> Rule<Vec<Named>> {
    let one = |(word, to): &(String, u64)| tracker.relation(word).map(|(relation, inverse)| Named { relation, to: *to, inverse });
    Ok(names.iter().map(one).collect::<std::result::Result<_, _>>()?)
}

pub(super) fn resolve(tracker: &Tracker, edit: &Edit) -> Rule<Option<Resolved>> {
    if edit.names.is_empty() {
        return Ok(None);
    }
    let (names, mut edit) = (named(tracker, &edit.names)?, edit.clone());
    for name in &names {
        match tracker.edge(name) {
            Edge::Related => edit.relates.push(name.to),
            Edge::Waits => edit.blocked_by.push(name.to),
            Edge::Blocks => edit.blocks.push(name.to),
        }
    }
    Ok(Some(Resolved { edit, names }))
}

impl Resolved {
    /// After the edges are there.
    pub fn store(self, work: &mut Work, number: u64) -> Rule<()> {
        for name in &self.names {
            insert(work, number, name)?;
            // Whoever states it wants it, also after a duplicate that has brought it leaves.
            let mirrored = work.tracker.mirrored(name, number);
            work.issue(number)?.taken.iter_mut().for_each(|t| _ = t.named.remove(name));
            work.issue(name.to)?.taken.iter_mut().for_each(|t| _ = t.named.remove(&mirrored));
        }
        Ok(())
    }
}

/// Takes off what an edit does not want any more. It comes before everything that is added, in all edits of a request, so that one request can
/// replace a relation or turn it round, whichever end each edit names.
pub(super) fn take_away(work: &mut Work, number: u64, edit: &Edit) -> Rule<()> {
    for name in named(&work.tracker, &edit.not_names)? {
        remove(work, number, &name)?;
    }
    let mut lost = Vec::new();
    for other in &edit.not_blocked_by {
        work.issue(number)?.blocked_by.remove(other);
        lost.push((Edge::Waits, number, *other));
    }
    for other in &edit.not_blocks {
        work.issue(*other)?.blocked_by.remove(&number);
        lost.push((Edge::Blocks, number, *other));
    }
    for other in &edit.not_relates {
        work.issue(number)?.related.remove(other);
        work.issue(*other)?.related.remove(&number);
        lost.push((Edge::Related, number, *other));
    }
    drop_loose(work, &lost)
}

pub(super) fn insert(work: &mut Work, number: u64, name: &Named) -> Rule<()> {
    let mirrored = work.tracker.mirrored(name, number);
    work.issue(number)?.named.insert(name.clone());
    work.issue(name.to)?.named.insert(mirrored);
    Ok(())
}

pub(super) fn remove(work: &mut Work, number: u64, name: &Named) -> Rule<()> {
    let mirrored = work.tracker.mirrored(name, number);
    work.issue(number)?.named.remove(name);
    if work.exists(name.to)? {
        work.issue(name.to)?.named.remove(&mirrored);
    }
    Ok(())
}

/// Whether somebody can see and use this name.
pub(super) fn is_used(tracker: &Tracker, name: &Named) -> bool {
    tracker.relation_info(&name.relation).is_some_and(|info| !info.removed)
}

/// Whether the edge is there that a name is about.
pub(super) fn has_edge(work: &mut Work, number: u64, name: &Named) -> Rule<bool> {
    if !work.exists(name.to)? {
        return Ok(false);
    }
    Ok(match work.tracker.edge(name) {
        Edge::Related => work.issue(number)?.related.contains(&name.to),
        Edge::Waits => work.issue(number)?.blocked_by.contains(&name.to),
        Edge::Blocks => work.issue(name.to)?.blocked_by.contains(&number),
    })
}

/// A name goes with its edge, whichever command has removed that and from whichever end.
pub(super) fn drop_loose(work: &mut Work, lost: &[(Edge, u64, u64)]) -> Rule<()> {
    for (edge, number, to) in lost {
        let names: Vec<_> = work.issue(*number)?.named.iter().filter(|n| n.to == *to).cloned().collect();
        for name in names {
            if work.tracker.edge(&name) == *edge && !has_edge(work, *number, &name)? {
                remove(work, *number, &name)?;
            }
        }
    }
    Ok(())
}

/// What a duplicate is called and its original is not, or only because of another duplicate.
pub(super) fn brought(work: &mut Work, from: &Issue, original: u64, waiting: &BTreeSet<u64>) -> Rule<BTreeSet<Named>> {
    let target = work.issue(original)?.clone();
    let known = |n: &Named| target.named.contains(n) && !target.taken.iter().any(|t| t.named.contains(n));
    let passes = |n: &Named| match work.tracker.edge(n) {
        Edge::Related => from.related.contains(&n.to),
        Edge::Blocks => waiting.contains(&n.to),
        // An original does not take over what its duplicate waited for.
        Edge::Waits => false,
    };
    Ok(from.named.iter().filter(|n| n.to != original && passes(n) && !known(n)).cloned().collect())
}
