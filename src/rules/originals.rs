//! RE-01. Duplicate links survive closure, so the open-issue wait graph cannot validate them.

use super::{Category, Rule, Tracker, work::Work};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Check each shared suffix once. A repeated node on the current path is a cycle, unlike two paths to one original.
fn paths<E: From<String>>(key: &str, starts: impl IntoIterator<Item = u64>, mut target: impl FnMut(u64) -> Result<Option<u64>, E>) -> Result<(), E> {
    let mut proven = BTreeSet::new();
    for start in starts {
        let mut path = Vec::new();
        let mut on_path = BTreeSet::new();
        let mut n = start;
        while !proven.contains(&n) {
            if !on_path.insert(n) {
                let cycle = path.into_iter().skip_while(|i| *i != n).chain([n]).map(|id| format!("{key}-{id}")).collect::<Vec<_>>().join(" → ");
                return Err(format!("duplicate loop: {cycle}. Choose another --duplicate-of target or reopen with trk set {key}-{n} --state todo").into());
            }
            path.push(n);
            let Some(next) = target(n)? else { break };
            n = next;
        }
        proven.extend(path);
    }
    Ok(())
}

fn target(key: &str, n: u64, duplicate: bool, original: Option<u64>) -> Result<Option<u64>, String> {
    if duplicate != original.is_some() {
        return Err(format!("{key}-{n} has inconsistent duplicate state and original. Check the history and restore the correct relationship"));
    }
    Ok(original)
}

impl Work<'_> {
    /// Follow the edited version of each issue, including records in the same import.
    pub(super) fn check_originals(&mut self, numbers: impl IntoIterator<Item = u64>) -> Rule<()> {
        let key = self.tracker.key.clone();
        paths(&key, numbers, |n| {
            let issue = self.issue(n)?;
            let (state, to) = (issue.state.clone(), issue.duplicate_of);
            let duplicate = self.tracker.duplicate_state(n, &state)?;
            Ok(target(&key, n, duplicate, to)?)
        })
    }
}

impl Tracker {
    fn duplicate_state(&self, n: u64, state: &str) -> Result<bool, String> {
        self.state(state)
            .map(|s| s.category == Category::Duplicate)
            .ok_or_else(|| format!("{} has an unknown state. Check it with trk doctor before choosing an original", self.name(n)))
    }

    /// A move or restoration must also validate the snapshot it copies, including a resumed move.
    pub(crate) fn check_originals<'a>(&self, issues: impl Iterator<Item = &'a Value>) -> Result<(), String> {
        let mut edges = BTreeMap::new();
        for issue in issues {
            let n = issue["number"].as_u64().ok_or_else(|| super::damaged("an issue"))?;
            let duplicate = self.duplicate_state(n, issue["state"].as_str().unwrap_or_default())?;
            let original = match &issue["duplicate_of"] {
                Value::Null => None,
                value => Some(value.as_u64().ok_or_else(|| super::damaged(&self.name(n)))?),
            };
            edges.insert(n, target(&self.key, n, duplicate, original)?);
        }
        paths(&self.key, edges.keys().copied(), |n| {
            edges.get(&n).copied().ok_or_else(|| format!("missing duplicate target {}. Restore the original first", self.name(n)))
        })
    }

    pub(crate) fn check_copy_originals(&self, records: &BTreeMap<String, Value>) -> Result<(), String> {
        self.check_originals(records.iter().filter(|(path, _)| path.starts_with("issues/")).map(|(_, r)| r))
    }
}
