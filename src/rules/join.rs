//! Several decisions about the same issues as one request for [`super::set_many`], which takes each issue once.
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

/// What decides about the state. Of several such decisions on one issue the last one is meant.
const ABOUT_STATE: [&str; 6] = ["state", "duplicate_of", "snooze", "despite", "met", "comment"];
const OPPOSITES: [(&str, &str); 4] =
    [("add_labels", "remove_labels"), ("blocked_by", "not_blocked_by"), ("related", "not_related"), ("add_links", "remove_links")];

/// Each with the name for it if it is new, the issue if it is not, and its fields, in the order in which they were made.
pub fn joined(request: &str, decisions: &[(String, Option<u64>, &Map<String, Value>)]) -> String {
    let (mut new, mut edits) = (Vec::new(), BTreeMap::<u64, Map<String, Value>>::new());
    // One place can depend on another, so these come last and in the order in which they were decided.
    let mut placed = BTreeMap::new();
    for (at, (local, issue, row)) in decisions.iter().enumerate() {
        if let Some(number) = issue {
            if row.contains_key("before") || row.contains_key("after") {
                placed.insert(*number, at);
            }
            join(edits.entry(*number).or_default(), row);
        } else {
            let mut row = (*row).clone();
            row.insert("ref".into(), json!(local));
            new.push(row);
        }
    }
    let mut edits: Vec<_> = edits.into_iter().collect();
    edits.sort_by_key(|(number, _)| (placed.get(number).copied(), *number));
    let edits: Vec<_> = edits
        .into_iter()
        .map(|(number, mut row)| {
            row.insert("id".into(), json!(number));
            row
        })
        .collect();
    let mut whole = json!({ "request": request, "edits": edits });
    if !new.is_empty() {
        whole["issues"] = json!(new);
    }
    whole.to_string()
}

fn join(known: &mut Map<String, Value>, later: &Map<String, Value>) {
    if ["state", "duplicate_of", "snooze"].iter().any(|field| later.contains_key(*field)) {
        known.retain(|field, _| !ABOUT_STATE.contains(&field.as_str()));
        // They were read for the points that were confirmed.
        if let Some(Value::Object(was)) = known.get_mut("was") {
            was.remove("criteria");
        }
    }
    if later.contains_key("before") || later.contains_key("after") {
        known.retain(|field, _| !["before", "after", "within"].contains(&field.as_str()));
    }
    for (field, value) in later {
        let opposite = OPPOSITES.iter().find_map(|(a, b)| if a == field { Some(*b) } else { (b == field).then_some(*a) });
        if let (Some(Value::Array(other)), Value::Array(now)) = (opposite.and_then(|name| known.get_mut(name)), value) {
            other.retain(|one| !now.contains(one));
        }
        match (known.get_mut(field), value) {
            (Some(Value::Array(before)), Value::Array(now)) => {
                let more: Vec<_> = now.iter().filter(|one| !before.contains(one)).cloned().collect();
                before.extend(more);
            }
            // What was seen first is what is stored, because nothing of this has been sent.
            (Some(Value::Object(before)), Value::Object(now)) if field == "was" => {
                for (name, seen) in now {
                    before.entry(name.clone()).or_insert_with(|| seen.clone());
                }
            }
            (Some(Value::Object(before)), Value::Object(now)) => before.extend(now.clone()),
            _ => {
                known.insert(field.clone(), value.clone());
            }
        }
    }
    known.retain(|_, value| value.as_array().is_none_or(|list| !list.is_empty()));
}
