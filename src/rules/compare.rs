//! Two states of one tracker beside each other, for a person who decides which one counts. Changes nothing.
use super::{Issue, people::PRIORITIES, work::differences};
use serde_json::Value;
use std::collections::BTreeMap;

/// How many issues are shown with their fields. The others are named.
const SHOWN: usize = 30;
/// Longer values are only said to differ.
const SHORT: usize = 60;

/// One line per issue that is not the same. Empty if both are equal.
pub fn compare(here: &BTreeMap<String, Value>, there: &BTreeMap<String, Value>) -> Vec<String> {
    let key = here.get("tracker").and_then(|t| t["key"].as_str()).unwrap_or("issue").to_owned();
    let numbers = |records: &BTreeMap<String, Value>| -> BTreeMap<u64, Value> {
        records.iter().filter_map(|(path, record)| Some((path.strip_prefix("issues/")?.parse().ok()?, record.clone()))).collect()
    };
    let (ours, theirs) = (numbers(here), numbers(there));
    let mut lines = Vec::new();
    let mut more = Vec::new();
    for (number, one) in &ours {
        let Some(other) = theirs.get(number).filter(|other| *other != one) else { continue };
        let name = format!("{key}-{number}");
        if lines.len() == SHOWN {
            more.push(name);
        } else {
            lines.push(format!("{name} {}", between(one, other, here, there)));
        }
    }
    let only = |a: &BTreeMap<u64, Value>, b: &BTreeMap<u64, Value>| a.keys().filter(|n| !b.contains_key(n)).map(|n| format!("{key}-{n}")).collect::<Vec<_>>();
    let rest = [("also different", more), ("only here", only(&ours, &theirs)), ("only there", only(&theirs, &ours))];
    lines.extend(rest.into_iter().filter(|(_, names)| !names.is_empty()).map(|(what, names)| format!("{what}: {}", names.join(", "))));
    if here.get("tracker") != there.get("tracker") {
        lines.push("the settings or issued numbers differ".into());
    }
    lines
}

fn between(one: &Value, other: &Value, here: &BTreeMap<String, Value>, there: &BTreeMap<String, Value>) -> String {
    let read = |record: &Value| serde_json::from_value::<Issue>(record.clone()).ok();
    // A file that cannot be read says nothing, and least of all that the number is free.
    let (Some(a), Some(b)) = (read(one), read(other)) else {
        return format!("cannot be read {}", if read(one).is_none() { "here" } else { "there" });
    };
    if a.id != b.id {
        return format!("is another issue there: {:?} here, {:?} there", a.title, b.title);
    }
    let mut found: Vec<_> = differences(&a, &b).into_iter().map(|(field, from, to)| words(field, &from, &to, here, there)).collect();
    if a.comments != b.comments {
        found.push(format!("comments ({} here, {} there)", a.comments.len(), b.comments.len()));
    }
    if a.runs != b.runs {
        let who = |issue: &Issue| issue.run().map_or_else(|| "nobody".to_owned(), |run| run.member.clone());
        found.push(if who(&a) == who(&b) { "earlier work on it".into() } else { format!("claimed by {} here, {} there", who(&a), who(&b)) });
    }
    if found.is_empty() { "history or other details".into() } else { found.join("; ") }
}

fn words(field: &str, from: &Value, to: &Value, here: &BTreeMap<String, Value>, there: &BTreeMap<String, Value>) -> String {
    let say = |value: &Value, records: &BTreeMap<String, Value>| match value {
        Value::Null => Some("none".to_owned()),
        Value::String(key) if field == "state" => {
            let states = records.get("tracker").and_then(|t| t["states"].as_array());
            let name = states.into_iter().flatten().find(|s| s["key"] == *key).and_then(|s| s["name"].as_str());
            Some(name.unwrap_or(key).to_owned())
        }
        Value::Number(n) if field == "priority" => {
            Some(n.as_u64().and_then(|n| PRIORITIES.get(n as usize)).filter(|p| !p.is_empty()).unwrap_or(&"none").to_string())
        }
        Value::String(text) => Some(if text.is_empty() { "none".into() } else { text.clone() }),
        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
        Value::Array(list) => {
            let items: Option<Vec<_>> = list.iter().map(|item| item.as_str().map(str::to_owned).or_else(|| item.as_u64().map(|n| n.to_string()))).collect();
            items.map(|items| if items.is_empty() { "none".into() } else { items.join(", ") })
        }
        Value::Object(_) => None,
    };
    let name = field.replace('_', " ");
    match (say(from, here), say(to, there)) {
        // The new text is not in the comparison, so both would look empty.
        _ if ["description", "criteria", "links", "attachments"].contains(&field) => name,
        (Some(a), Some(b)) if a.chars().count() <= SHORT && b.chars().count() <= SHORT && !(a.contains('\n') || b.contains('\n')) => {
            format!("{name}: {a} here, {b} there")
        }
        _ => name,
    }
}
