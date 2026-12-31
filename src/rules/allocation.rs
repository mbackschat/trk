//! TR-10. Evidence of allocation must survive deletion of the issue and compaction of its history.
use super::{HIGHEST, Tracker};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub(super) const PREVIOUS: u32 = 2;
pub(super) const FORMAT: u32 = 3;

/// Every writer must understand these fields. Additive metadata belongs in the tracker's ordinary extensions.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    issued_numbers: Vec<[u64; 2]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) questions: bool,
    #[serde(default, rename = "label_groups", skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) groups: std::collections::BTreeMap<String, super::LabelGroup>,
    #[serde(default, rename = "label_info", skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) info: std::collections::BTreeMap<String, super::LabelInfo>,
    #[serde(default, rename = "common_points", skip_serializing_if = "Vec::is_empty")]
    pub(super) points: Vec<super::CommonPoint>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) templates: std::collections::BTreeMap<String, super::Template>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(super) attachments: bool,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) relation_names: std::collections::BTreeMap<String, super::RelationName>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) states: std::collections::BTreeMap<String, super::StateInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) arrivals: Option<super::Arrivals>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) projects: Vec<super::Project>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) sprints: Option<super::Sprints>,
}

impl Policy {
    fn valid(&self) -> bool {
        let mut previous = None;
        for &[first, last] in &self.issued_numbers {
            if first == 0 || first > last || last >= HIGHEST - 1 || previous.is_some_and(|n: u64| first <= n + 1) {
                return false;
            }
            previous = Some(last);
        }
        true
    }

    /// The caller has established that this number is unused. A late import can join two ranges.
    fn issue(&mut self, n: u64) {
        let ranges = &mut self.issued_numbers;
        let i = ranges.partition_point(|r| r[1] < n);
        let left = i > 0 && ranges[i - 1][1] + 1 == n;
        let right = i < ranges.len() && ranges[i][0] == n + 1;
        match (left, right) {
            (true, true) => {
                let end = ranges.remove(i)[1];
                ranges[i - 1][1] = end;
            }
            (true, false) => ranges[i - 1][1] = n,
            (false, true) => ranges[i][0] = n,
            (false, false) => ranges.insert(i, [n, n]),
        }
    }
}

/// RP-15. Imported links can lack events, and after unlinking only the event may survive. Neither can release an issued number.
pub(super) fn references(record: &Value) -> impl Iterator<Item = u64> + '_ {
    let single = ["parent", "duplicate_of"].into_iter().map(move |k| &record[k]);
    let many = ["blocked_by", "related"].into_iter().filter_map(move |k| record[k].as_array()).flatten();
    let past = record["history"].as_array().into_iter().flatten().flat_map(|event| {
        [&event["from"], &event["to"]].into_iter().flat_map(move |value| match event["field"].as_str() {
            Some("parent" | "duplicate_of") => std::slice::from_ref(value),
            Some("blocked_by" | "related") => value.as_array().map_or(&[][..], Vec::as_slice),
            _ => &[],
        })
    });
    single.chain(many).chain(past).filter_map(Value::as_u64).filter(|n| (1..HIGHEST - 1).contains(n))
}

impl Tracker {
    pub(super) fn valid_policy(&self) -> bool {
        match (self.format, &self.policy) {
            (PREVIOUS, None) => true,
            (FORMAT, Some(policy)) => {
                policy.valid() && policy.sound_points() && self.sound_groups() && self.sound_states() && self.sound_projects() && self.sound_sprints()
            }
            _ => false,
        }
    }
    pub(super) fn record_number(&mut self, n: u64) {
        if let Some(policy) = &mut self.policy {
            policy.issue(n);
        }
        self.next = self.next.max(n + 1);
    }

    /// Format 2 has only an upper bound. Treat its gaps as potentially issued until explicitly reconciled.
    pub(crate) fn was_issued(&self, n: u64) -> bool {
        let Some(policy) = &self.policy else { return n > 0 && n < self.next };
        let ranges = &policy.issued_numbers;
        let i = ranges.partition_point(|r| r[1] < n);
        ranges.get(i).is_some_and(|r| r[0] <= n)
    }

    pub(crate) fn last_issued(&self) -> u64 {
        self.policy.as_ref().map_or_else(|| self.next - 1, |policy| policy.issued_numbers.last().map_or(0, |r| r[1]))
    }

    fn ranges(&self) -> impl Iterator<Item = [u64; 2]> + '_ {
        let current = self.policy.iter().flat_map(|p| p.issued_numbers.iter().copied());
        current.chain((self.policy.is_none() && self.next > 1).then_some([1, self.next - 1]))
    }

    /// A raw snapshot includes paths that a normal issue query would reject. A number in the body alone proves nothing about its address.
    pub(crate) fn copy_problem(&self, records: &std::collections::BTreeMap<String, Value>) -> Option<String> {
        let issues = records.iter().filter(|(path, _)| path.starts_with("issues/"));
        for (path, issue) in issues.clone() {
            let Some(number) = issue["number"].as_u64() else { return Some(path.clone()) };
            if path != &format!("issues/{number}") {
                return Some(self.name(number));
            }
        }
        self.move_gap(issues.map(|(_, r)| r)).map(|n| self.name(n))
    }

    /// A surviving link can reveal loss even when the allocator and the remaining IDs agree (TR-06).
    pub(crate) fn move_gap<'a>(&self, issues: impl Iterator<Item = &'a Value>) -> Option<u64> {
        let mut present = std::collections::BTreeSet::new();
        let mut linked = std::collections::BTreeSet::new();
        for issue in issues {
            if let Some(n) = issue["number"].as_u64() {
                present.insert(n);
            }
            linked.extend(references(issue));
        }
        let allocated = self.policy.iter().flat_map(|_| self.issued_numbers());
        linked.into_iter().chain(allocated).find(|n| !present.contains(n)).or_else(|| present.into_iter().find(|&n| !self.was_issued(n)))
    }

    /// TR-06. A resumed move may have a newer destination. Check whole ranges, including numbers whose records are gone.
    pub(crate) fn missing_allocation(&self, destination: &Self) -> Option<u64> {
        let mut found = destination.ranges().peekable();
        for [start, end] in self.ranges() {
            while found.next_if(|&[_, last]| last < start).is_some() {}
            let Some(&[first, last]) = found.peek() else { return Some(start) };
            if first > start {
                return Some(start);
            }
            // Adjacent ranges must already have been joined by Policy::issue.
            if last < end {
                return Some(last + 1);
            }
        }
        None
    }

    pub(crate) fn issued_count(&self) -> u64 {
        self.ranges().map(|[a, b]| b + 1 - a).sum()
    }

    pub(super) fn issued_numbers(&self) -> impl Iterator<Item = u64> + '_ {
        self.ranges().flat_map(|[a, b]| a..=b)
    }
}
