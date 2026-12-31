//! Which shared records are safe to carry into a stricter format. See EW-07 through EW-11.
use super::{Context, Decision, Issue, LabelGroup, LabelMode, Traces, Tracker, allocation, labels, people, repair, settings};
use crate::storage::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Use lists so repeated groups and children are diagnosed before projecting them into sets.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LabelMapping {
    #[serde(deserialize_with = "super::input::objects")]
    pub label_groups: Vec<MappedGroup>,
    #[serde(default)]
    pub unused_after_review: Vec<[u64; 2]>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MappedGroup {
    pub name: String,
    #[serde(default = "multiple")]
    pub mode: LabelMode,
    pub labels: Vec<String>,
}

fn multiple() -> LabelMode {
    LabelMode::Multi
}

fn issue_number(path: &str) -> Option<u64> {
    path.strip_prefix("issues/")?.parse::<u64>().ok().filter(|n| (1..super::HIGHEST).contains(n) && path == format!("issues/{n}"))
}

impl LabelMapping {
    pub const TARGET: u32 = allocation::FORMAT;

    pub(crate) fn read<'de>(source: impl serde::Deserializer<'de, Error = serde_json::Error>) -> serde_json::Result<Self> {
        super::input::Object::deserialize(source).map(|object| object.0)
    }

    /// TR-12. Neither evidence of deletion nor a mere hole in the counter authorizes reuse.
    fn apply_to(&self, tracker: &mut Tracker, records: &BTreeMap<String, Value>, problems: &mut Vec<String>) {
        if tracker.format != allocation::PREVIOUS {
            problems.push("a label mapping requires format 2. Use trk label on format 3".into());
            return;
        }
        for field in ["policy", "upgrades"] {
            if records["tracker"].get(field).is_some() {
                problems.push(format!("reserved setting {field} already in use. Preserve it before converting"));
            }
        }
        let mut policy = allocation::Policy::default();
        let mut names: BTreeSet<_> = tracker.labels.iter().map(|n| n.to_lowercase()).collect();
        if names.len() != tracker.labels.len()
            || records["tracker"]["labels"].as_array().is_some_and(|values| values.len() != names.len())
            || tracker.labels.iter().any(|label| !labels::valid(label))
        {
            problems.push("existing labels have ambiguous or invalid names. Resolve the names before converting".into());
        }
        let mut grouped = BTreeSet::new();
        for entry in &self.label_groups {
            let name = &entry.name;
            if !labels::valid(name) || !names.insert(name.to_lowercase()) {
                problems.push(format!("invalid or repeated label group {name:?}. Choose a distinct name"));
            }
            if !(1..=labels::LIMIT).contains(&entry.labels.len()) {
                problems.push(format!("label group {name:?} needs 1 to {} labels", labels::LIMIT));
            }
            for child in &entry.labels {
                if !labels::valid(child) || !tracker.labels.contains(child) {
                    problems.push(format!("{name:?}: use the exact name of an existing label instead of {child:?}"));
                } else if !grouped.insert(child) {
                    problems.push(format!("map {child:?} only once. Check label group {name:?}"));
                }
            }
            policy.groups.entry(name.clone()).or_insert_with(|| LabelGroup { mode: entry.mode, labels: entry.labels.iter().cloned().collect() });
        }
        tracker.format = Self::TARGET;
        tracker.policy = Some(policy);
        let numbers = records.keys().filter_map(|path| issue_number(path)).filter(|n| *n < tracker.next).collect::<BTreeSet<_>>();
        let mut start = 1;
        let mut gaps = Vec::new();
        for n in numbers {
            if n > start {
                gaps.push([start, n - 1]);
            }
            tracker.record_number(n);
            start = n + 1;
        }
        if gaps != self.unused_after_review {
            problems.push("unused_after_review must match every import gap in order. Check the original numbers and trk doctor".into());
        }
    }
}

/// Shared blockers name the affected issue without echoing private issue content.
#[derive(Debug, Serialize)]
pub struct Inventory {
    pub key: String,
    pub format: u32,
    pub issues: usize,
    pub closed: usize,
    pub next: u64,
    pub labels: usize,
    pub milestones: usize,
    pub members: usize,
    #[serde(skip)]
    pub problems: Vec<String>,
}

/// Preserve every source value when checking a synthetic future format (EW-11).
pub(crate) fn transition(records: &BTreeMap<String, Value>, key: &str, context: &Context, format: u32, mapping: &Value, token: &str) -> Result<Value> {
    let baseline = inspect(records, key, context)?;
    if let Some(reason) = baseline.problems.into_iter().next() {
        return Err(Error::Denied(reason));
    }
    if format <= baseline.format {
        return Err(Error::Denied("an upgrade must advance the tracker format".into()));
    }
    if format <= super::allocation::FORMAT {
        return Err(Error::Denied("a supported format needs a verified mapping for its required fields".into()));
    }
    let extension = mapping.as_object().filter(|fields| !fields.is_empty()).ok_or_else(|| Error::Denied("expected additional tracker settings".into()))?;
    let mut next = records["tracker"].clone();
    let target = next.as_object_mut().expect("checked tracker settings");
    // Omitted optional fields are still reserved. The typed reader must see only new extensions.
    for (field, value) in extension {
        if field.trim().is_empty() || matches!(field.as_str(), "upgrades" | "policy") || target.contains_key(field) {
            return Err(Error::Denied("an upgrade cannot replace an existing setting".into()));
        }
        target.insert(field.clone(), value.clone());
    }
    let checked = settings(next.clone()).map_err(Error::Denied)?;
    if !extension.keys().all(|field| checked.other.contains_key(field)) {
        return Err(Error::Denied("an upgrade cannot replace a reserved setting".into()));
    }
    // Format 2 has never issued an upgrade receipt. Refuse a pre-existing, unrelated extension.
    if next.get("upgrades").is_some() {
        return Err(Error::Denied("reserved upgrade receipts already in use".into()));
    }
    next["format"] = format.into();
    next["upgrades"] = serde_json::json!([token]);
    Ok(next)
}

pub(crate) fn contradictions(records: &BTreeMap<String, Value>, previous: &BTreeMap<String, Value>) -> Vec<String> {
    previous
        .keys()
        .filter(|path| !records.contains_key(*path))
        .filter_map(|path| issue_number(path))
        .map(|n| format!("{}-{n} was present. Check trk doctor and restore missing work", records["tracker"]["key"].as_str().unwrap_or("issue")))
        .collect()
}

/// RP-11. Only two views of the same revision can establish a silent edit. Never disclose the conflicting values.
pub(crate) fn disagreements(records: &BTreeMap<String, Value>, previous: &BTreeMap<String, Value>) -> Vec<String> {
    let key = records["tracker"]["key"].as_str().unwrap_or("issue");
    records
        .iter()
        .filter(|(path, record)| previous.get(*path) != Some(*record))
        .map(|(path, _)| {
            let name = issue_number(path).map_or_else(|| "settings".to_owned(), |n| format!("{key}-{n}"));
            format!("{name} differs in this copy at the same revision. Check trk doctor before converting")
        })
        .collect()
}

/// A later write or housekeeping can hide the original command, so the evidence travels with the settings.
pub(crate) fn stored(current: &Value, expected: &Value, token: &str) -> bool {
    current["key"] == expected["key"]
        && current["format"].as_u64().is_some_and(|n| n >= expected["format"].as_u64().expect("prepared format"))
        && current["upgrades"].as_array().is_some_and(|receipts| receipts.iter().any(|receipt| receipt == token))
}

pub(crate) fn inspect(records: &BTreeMap<String, Value>, key: &str, context: &Context) -> Result<Inventory> {
    Ok(inventory(records, key, context, None)?.0)
}

pub(crate) fn inventory(
    records: &BTreeMap<String, Value>,
    key: &str,
    context: &Context,
    proposal: Option<(&LabelMapping, &str)>,
) -> Result<(Inventory, Option<Value>)> {
    let mut tracker = settings(records.get("tracker").cloned().unwrap_or_default()).map_err(Error::Denied)?;
    if tracker.key != key {
        return Err(Error::Denied(format!("expected {key}, found a different tracker. Check the project configuration")));
    }
    let mut problems = Vec::new();
    if tracker.moved_to.is_some() {
        problems.push("tracker moved. Check the current project configuration".into());
    }
    let format = tracker.format;
    if let Some((mapping, _)) = proposal {
        mapping.apply_to(&mut tracker, records, &mut problems);
    }
    let mut issues = 0;
    let mut closed = 0;
    let mut issued = 0u64;
    for (path, value) in records {
        if path == "tracker" {
            continue;
        }
        let Some(number) = issue_number(path) else {
            problems.push("unrecognized record. Check the source with a compatible release".into());
            continue;
        };
        issues += 1;
        let name = tracker.name(number);
        if !tracker.was_issued(number) {
            problems.push(format!("{name} is outside the issued numbers. Run trk doctor"));
        } else {
            issued += 1;
        }
        let Ok(issue) = serde_json::from_value::<Issue>(value.clone()) else {
            problems.push(format!("{name} cannot be read. Run trk doctor"));
            continue;
        };
        if issue.number != number || !super::known_id(&issue.id, number) {
            problems.push(format!("{name} has an uncertain identity. Run trk doctor"));
        }
        if proposal.is_some() {
            if !issue.labels.is_subset(&tracker.labels) || value["labels"].as_array().is_some_and(|values| values.len() != issue.labels.len()) {
                problems.push(format!("{name} has unknown or repeated labels. Restore the original vocabulary and assignments"));
            }
            problems.extend(tracker.choice_problems(&issue.labels).map(|p| format!("{name}: {p}")));
        }
        closed += usize::from(!issue.is_open());
        if issue.runs.iter().any(|r| r.ended.is_none()) {
            problems.push(format!("{name} has an active claim. Finish or release it in its original clone"));
        }
        if let Some(reason) = people::ambiguity(&name, &issue.criteria) {
            problems.push(reason);
        }
    }
    if tracker.next != tracker.last_issued() + 1 {
        problems.push("the next issue number conflicts with the allocation record. Run trk doctor".into());
    }
    if issued != tracker.issued_count()
        && let Some(n) = tracker.issued_numbers().find(|n| !records.contains_key(&format!("issues/{n}")))
    {
        problems.push(if tracker.policy.is_some() {
            format!("{key}-{n} is missing. Run trk doctor before continuing")
        } else {
            format!("{key}-{n} has no record. Check for an import gap or a missing issue with trk doctor")
        });
    }
    // Repair runs on an in-memory view here. Even a repairable inconsistency requires a new baseline after correction.
    if !matches!(repair(records,context,&Traces::default())?, Decision::Nothing(found) if found.left.is_empty() && found.repaired.is_empty()) {
        problems.push("unresolved tracker data. Inspect with trk doctor and preview again".into());
    }
    let candidate = if let Some((_, token)) = proposal
        && problems.is_empty()
    {
        let mut next = records["tracker"].clone();
        next["format"] = tracker.format.into();
        next["policy"] = serde_json::json!(tracker.policy);
        next["upgrades"] = serde_json::json!([token]);
        settings(next.clone()).map_err(Error::Denied)?;
        Some(next)
    } else {
        None
    };
    Ok((
        Inventory {
            key: tracker.key,
            format,
            issues,
            closed,
            next: tracker.next,
            labels: tracker.labels.len(),
            milestones: tracker.milestones.len(),
            members: tracker.members.len(),
            problems,
        },
        candidate,
    ))
}
