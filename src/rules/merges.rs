//! What the original takes over from a duplicate, and how it gives that back, `docs/specs/issues.md#merging-duplicates`.
use super::{Edit, Link, Rule, work::Work};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// Kept on the original and not on the duplicate, so that two duplicates which bring the same do not take it from each other.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Taken {
    /// The duplicate.
    pub number: u64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub related: BTreeSet<u64>,
    /// The contents of attachments, by digest.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub files: BTreeSet<String>,
    /// Issues that waited for the duplicate and now wait for the original.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub blocks: BTreeSet<u64>,
    /// What the project calls some of these edges, or others that the original had already.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub named: BTreeSet<super::Named>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Taken {
    fn is_empty(&self) -> bool {
        self.links.is_empty() && self.related.is_empty() && self.blocks.is_empty() && self.files.is_empty() && self.named.is_empty()
    }
}

/// Points `number`, which is in the Duplicate state already, to its original. That one takes over what it did not have.
pub(super) fn merge(work: &mut Work, number: u64, original: u64) -> Rule<()> {
    match work.issue(number)?.duplicate_of {
        Some(known) if known == original => return Ok(()),
        Some(known) => split(work, number, known)?,
        None => {}
    }
    work.issue(number)?.duplicate_of = Some(original);
    // The check of the whole change refuses this.
    if original == number {
        return Ok(());
    }
    let waiting: BTreeSet<u64> = work.open()?.iter().filter(|(n, i)| **n != original && i.blocked_by.contains(&number)).map(|(n, _)| *n).collect();
    let issue = work.issue(number)?.clone();
    let target = work.issue(original)?;
    let taken = |n: &u64, of: fn(&Taken) -> &BTreeSet<u64>| target.taken.iter().any(|t| of(t).contains(n));
    // What it has of its own stays its own.
    let mut links = Vec::new();
    // A decision belongs to a question of this issue, and the other one has its own Q1.
    for link in issue.links.iter().filter(|link| link.kind != Link::DECISION).cloned() {
        let same = |known: &&Link| known.matches(&link.kind, &link.url);
        match target.links.iter().find(same) {
            // As the first duplicate has brought it, perhaps with another title.
            Some(known) if target.taken.iter().any(|t| t.links.iter().any(|l| same(&l))) => links.push(known.clone()),
            Some(_) => {}
            None => links.push(link),
        }
    }
    let related = issue.related.iter().copied().filter(|n| *n != original && (!target.related.contains(n) || taken(n, |t| &t.related))).collect();
    // One that both have is there once. What the original had of its own is not taken over.
    let brought = |sha: &String| target.taken.iter().any(|t| t.files.contains(sha));
    let files = issue.attachments.iter().filter(|a| a.removed.is_none()).map(|a| a.sha256.clone());
    let files: BTreeSet<_> = files.filter(|sha| brought(sha) || !target.files().any(|a| a.sha256 == *sha)).collect();
    // Work that is done holds nobody up. A duplicate passes on what waits for it.
    let holds = target.is_open() || target.duplicate_of.is_some();
    let known: BTreeSet<u64> = target.taken.iter().flat_map(|t| &t.blocks).copied().collect();
    let mut blocks = BTreeSet::new();
    let waiting = if holds { waiting } else { BTreeSet::new() };
    for n in &waiting {
        if known.contains(n) || !work.issue(*n)?.blocked_by.contains(&original) {
            blocks.insert(*n);
        }
    }
    let named = super::naming::brought(work, &issue, original, &waiting)?;
    let new = Taken { number, links, related, files, blocks, named, other: Map::new() };
    if new.is_empty() {
        return Ok(());
    }
    let target = work.issue(original)?;
    for link in &new.links {
        if !target.links.iter().any(|known| known.matches(&link.kind, &link.url)) {
            target.links.push(link.clone());
        }
    }
    for file in issue.attachments.iter().filter(|a| a.removed.is_none() && new.files.contains(&a.sha256)) {
        if !target.files().any(|a| a.sha256 == file.sha256) {
            let id = super::files::next_id(target);
            target.attachments.push(super::Attachment { id, from: Some(format!("{number}/{}", file.id)), ..file.clone() });
        }
    }
    target.related.extend(&new.related);
    target.taken.push(new.clone());
    for n in &new.related {
        work.issue(*n)?.related.insert(original);
    }
    for n in &new.blocks {
        work.issue(*n)?.blocked_by.insert(original);
        work.check(*n)?;
    }
    for name in &new.named {
        super::naming::insert(work, original, name)?;
    }
    Ok(())
}

/// Ends the merge. The original loses what only this duplicate has brought and nobody has changed since.
pub(super) fn split(work: &mut Work, number: u64, original: u64) -> Rule<()> {
    if !work.exists(original)? {
        return Ok(());
    }
    let taken = &mut work.issue(original)?.taken;
    let Some(at) = taken.iter().position(|t| t.number == number) else { return Ok(()) };
    let gone = taken.remove(at);
    withdraw(work, original, gone)
}

fn withdraw(work: &mut Work, mut holder: u64, mut gone: Taken) -> Rule<()> {
    let now = work.context.now;
    loop {
        let issue = work.issue(holder)?;
        for other in &issue.taken {
            gone.links.retain(|l| !other.links.iter().any(|k| k.matches(&l.kind, &l.url)));
            gone.related.retain(|n| !other.related.contains(n));
            gone.blocks.retain(|n| !other.blocks.contains(n));
            gone.files.retain(|sha| !other.files.contains(sha));
            gone.named.retain(|n| !other.named.contains(n));
        }
        for file in issue.attachments.iter_mut().filter(|a| a.from.is_some() && gone.files.contains(&a.sha256)) {
            file.removed.get_or_insert(now);
        }
        gone.links.retain(|l| issue.links.contains(l));
        issue.links.retain(|l| !gone.links.contains(l));
        issue.related.retain(|n| !gone.related.contains(n));
        let next = issue.duplicate_of;
        for n in gone.related.iter().chain(&gone.blocks) {
            if work.exists(*n)? {
                let other = work.issue(*n)?;
                if gone.related.contains(n) {
                    other.related.remove(&holder);
                }
                if gone.blocks.contains(n) {
                    other.blocked_by.remove(&holder);
                }
            }
        }
        for name in &gone.named {
            super::naming::remove(work, holder, name)?;
        }
        if gone.is_empty() {
            return Ok(());
        }
        // The holder may have passed it on to an original of its own.
        let Some(next) = next.filter(|n| *n != holder) else { return Ok(()) };
        if !work.exists(next)? {
            return Ok(());
        }
        let Some(passed) = work.issue(next)?.taken.iter_mut().find(|t| t.number == holder) else { return Ok(()) };
        gone.links.retain(|l| passed.links.contains(l));
        gone.related.retain(|n| passed.related.contains(n));
        gone.blocks.retain(|n| passed.blocks.contains(n));
        gone.files.retain(|sha| passed.files.contains(sha));
        gone.named.retain(|n| passed.named.contains(n));
        passed.links.retain(|l| !gone.links.contains(l));
        passed.related.retain(|n| !gone.related.contains(n));
        passed.blocks.retain(|n| !gone.blocks.contains(n));
        passed.files.retain(|sha| !gone.files.contains(sha));
        passed.named.retain(|n| !gone.named.contains(n));
        holder = next;
    }
}

/// Whatever somebody states about the original itself stays when a duplicate leaves.
pub(super) fn own(work: &mut Work, number: u64, edit: &Edit) -> Rule<()> {
    for taken in &mut work.issue(number)?.taken {
        taken.links.retain(|l| !edit.links.iter().any(|k| k.matches(&l.kind, &l.url)));
        taken.related.retain(|n| !edit.relates.contains(n));
        taken.blocks.retain(|n| !edit.blocks.contains(n));
    }
    for other in &edit.relates {
        work.issue(*other)?.taken.iter_mut().for_each(|t| _ = t.related.remove(&number));
    }
    for other in &edit.blocked_by {
        work.issue(*other)?.taken.iter_mut().for_each(|t| _ = t.blocks.remove(&number));
    }
    Ok(())
}
