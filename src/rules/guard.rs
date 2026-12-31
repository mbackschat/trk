//! Binding a change to what its author has read, `docs/specs/issues.md#changing-what-was-read`.
use super::{Issue, Time, Tracker, bulk::hash, milestone_number, people, state_key};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) const FIELDS: [&str; 12] =
    ["title", "state", "priority", "milestone", "project", "sprint", "assignee", "lead", "labels", "estimate", "due", "revision"];

/// Stands for everything people decide about an issue, comments and history included, so it also changes when a value has changed and changed back.
/// Progress, runs and which points are met are left out, because an agent's notes wait on its machine and would make the same issue look different
/// there. Whoever accepts work has the points checked anyway (IS-19).
pub fn revision(issue: &Issue) -> String {
    let mut record = json!(issue);
    record["criteria"] = json!(super::texts(issue));
    if let Some(history) = record["history"].as_array_mut() {
        let only_marks = |to: &Value| to.as_object().is_some_and(|kinds| kinds.keys().all(|kind| kind == "marked"));
        history.retain(|event| event["field"] != "confirmed" && (event["field"] != "criteria" || !only_marks(&event["to"])));
    }
    if let Some(fields) = record.as_object_mut() {
        for own in ["progress", "runs", "updated", "confirmed"] {
            fields.remove(own);
        }
    }
    hash(&record)[..12].to_owned()
}

/// Whether a field still has this value, and what it has now. `None` for a field that cannot be compared.
pub(super) fn compare(tracker: &Tracker, issue: &Issue, field: &str, wanted: &str, now: Time) -> Option<(bool, String)> {
    let none = wanted.eq_ignore_ascii_case("none");
    Some(match field {
        "title" => (issue.title == wanted, issue.title.clone()),
        "state" => (state_key(tracker, wanted).is_ok_and(|key| key == issue.state), tracker.state_name(&issue.state).to_owned()),
        "priority" => (
            people::priority(wanted).is_ok_and(|p| p == issue.priority),
            people::PRIORITIES.get(usize::from(issue.priority)).filter(|p| !p.is_empty()).map_or("none", |p| p).to_owned(),
        ),
        "milestone" => {
            (issue.milestone.map_or(none, |m| milestone_number(tracker, wanted) == Ok(m)), issue.milestone.map_or_else(|| "none".into(), |m| format!("M{m}")))
        }
        "project" => {
            let now = tracker.project_of(issue);
            let same = match tracker.find_project(wanted) {
                Ok(project) => now == Some(project),
                Err(_) => none && now.is_none(),
            };
            (same, now.map_or_else(|| "none".into(), |project| project.name.clone()))
        }
        "sprint" => {
            let own = tracker.sprint_of(issue, now);
            let same = tracker.find_sprint(wanted, now).map_or(none && own.is_none(), |sprint| own == Some(sprint));
            (same, own.map_or_else(|| "none".into(), super::Sprint::name))
        }
        "assignee" => {
            let now = issue.assignee.as_deref().unwrap_or("none");
            (now.eq_ignore_ascii_case(wanted), now.to_owned())
        }
        "lead" => {
            let now = issue.lead.as_deref().unwrap_or("none");
            (now.eq_ignore_ascii_case(wanted), now.to_owned())
        }
        "estimate" => (
            tracker.planning.estimate(wanted).is_ok_and(|estimate| estimate == issue.estimate)
                || wanted.parse().ok() == issue.estimate && issue.estimate.is_some(),
            issue.estimate.map_or_else(|| "none".into(), |estimate| estimate.to_string()),
        ),
        "due" => {
            let now = issue.due.as_deref().unwrap_or("none");
            (now.eq_ignore_ascii_case(wanted), now.to_owned())
        }
        "labels" => {
            let names = wanted.split(',').map(str::trim).filter(|n| !n.is_empty() && !none);
            let wanted: BTreeSet<_> = names.map(|n| tracker.label(n).unwrap_or_else(|_| n.into())).collect();
            (wanted == issue.labels, tracker.joined(&issue.labels).replace(", ", ","))
        }
        "revision" => {
            let now = revision(issue);
            (now == wanted, now)
        }
        _ => return None,
    })
}
