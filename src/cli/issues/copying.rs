//! Existing issues as a plan for `trk create-many`, to copy them or to keep them as a template (BC-10).
use super::{Exit, Session, show};
use crate::rules::{Category, Issue, Tracker};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// As many as one plan may hold.
const MOST: usize = 50;

/// Only what describes the work. Whatever tells how it went stays with the original: state, assignee, claim, notes, comments, answers, links and met criteria.
pub(super) fn plan(s: &Session, tracker: &Tracker, numbers: &[u64], tree: bool) -> Result<String, Exit> {
    let mut chosen = Vec::new();
    for number in numbers {
        chosen.push(s.known(*number)?.ok_or_else(|| crate::rules::missing(&tracker.name(*number)))?);
    }
    let mut taken: BTreeSet<u64> = numbers.iter().copied().collect();
    let mut next = 0;
    while tree && next < chosen.len() {
        for child in s.children(chosen[next].number)? {
            let given_up = tracker.state(&child.state).is_some_and(|state| matches!(state.category, Category::Canceled | Category::Duplicate));
            if !given_up && taken.insert(child.number) {
                chosen.push(child);
            }
        }
        next += 1;
    }
    if chosen.len() > MOST {
        return Err(Exit::usage(format!("these are {} issues, and a plan holds {MOST}. Name fewer", chosen.len())));
    }
    let rows: Vec<Value> = chosen.iter().map(|issue| row(tracker, issue, &taken)).collect();
    let request = format!("copy-{}-{}", numbers[0], &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let text = serde_json::to_string_pretty(&json!({"request": request, "issues": rows})).expect("only texts and numbers");
    Ok(text + "\n")
}

fn row(tracker: &Tracker, issue: &Issue, taken: &BTreeSet<u64>) -> Value {
    let inside = |numbers: &BTreeSet<u64>| numbers.iter().filter(|n| taken.contains(n)).map(|n| format!("@{n}")).collect::<Vec<_>>();
    let mut row = Map::new();
    row.insert("ref".into(), json!(issue.number.to_string()));
    row.insert("title".into(), json!(issue.title));
    let mut fill = |field: &str, value: Value| {
        if value.as_array().is_none_or(|list| !list.is_empty()) && value != json!("") {
            row.insert(field.into(), value);
        }
    };
    fill("description", json!(issue.description));
    fill("criteria", issue.criteria.iter().map(|c| c.text.clone()).collect());
    // Otherwise the plan could not be used as it is.
    let labels: BTreeSet<_> = issue.labels.iter().filter(|l| tracker.assignable(l).is_ok()).cloned().collect();
    fill("labels", json!(tracker.label_names(&labels)));
    // Said in every row, because an omitted one would be taken from the parent.
    fill("priority", json!(Some(show::priority_name(issue)).filter(|name| !name.is_empty()).unwrap_or("none")));
    if let Some(estimate) = issue.estimate.filter(|n| tracker.planning.accepts(*n)) {
        fill("estimate", json!(estimate));
    }
    let milestone = issue.milestone.filter(|m| tracker.milestone(*m).is_some_and(|m| m.closed.is_none()));
    fill("milestone", json!(milestone.map_or("none".into(), |m| format!("M{m}"))));
    if let Some(project) = tracker.project_of(issue).filter(|project| milestone.is_none() && project.closed.is_none()) {
        fill("project", json!(project.name));
    }
    if let Some(parent) = issue.parent {
        fill("parent", if taken.contains(&parent) { json!(format!("@{parent}")) } else { json!(parent) });
    }
    fill("blocked_by", json!(inside(&issue.blocked_by)));
    let named = issue.named.iter().filter(|n| !n.inverse && taken.contains(&n.to));
    let named = named.filter(|n| tracker.relation(&n.relation).is_ok()).map(|n| format!("{}=@{}", tracker.relation_word(&n.relation, false), n.to));
    fill("related", json!(inside(&issue.related).into_iter().chain(named).collect::<Vec<_>>()));
    Value::Object(row)
}
