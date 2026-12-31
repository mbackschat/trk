//! An issue as a text that a person edits, `docs/specs/cli.md#editing-by-hand`. A line that is missing says nothing about its field, so only
//! what differs from the text at the start is a change.

use super::show;
use crate::rules::{Issue, Item, Tracker};
use std::{collections::BTreeMap, fmt::Write};

const FIELDS: [&str; 11] = ["title", "state", "priority", "estimate", "due", "assignee", "labels", "milestone", "part of", "blocked by", "related to"];
const CRITERIA: &str = "## Done when";
const OURS: &str = "<<<<<<< yours";
const MIDDLE: &str = "=======";
const THEIRS: &str = ">>>>>>> stored in the meantime";

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    fields: BTreeMap<&'static str, String>,
    description: String,
    criteria: Option<Vec<Item>>,
    /// For the reader: what somebody else has stored in a field that this text changes too.
    remarks: Vec<String>,
}

/// Fields whose items are added and removed one by one.
const LISTS: [&str; 2] = ["blocked by", "related to"];

/// A field with its text at the start and now.
pub type Changed<'a> = (&'static str, &'a str, &'a str);

impl Document {
    pub fn of(tracker: &Tracker, issue: &Issue) -> Self {
        let names = |numbers: &mut dyn Iterator<Item = u64>| numbers.map(|n| tracker.name(n)).collect::<Vec<_>>().join(", ");
        let values = [
            issue.title.clone(),
            tracker.state_name(&issue.state).to_owned(),
            show::priority_name(issue).to_owned(),
            issue.estimate.map(|n| n.to_string()).unwrap_or_default(),
            issue.due.clone().unwrap_or_default(),
            issue.assignee.clone().unwrap_or_default(),
            tracker.label_names(&issue.labels).into_iter().collect::<Vec<_>>().join(", "),
            issue.milestone.map(|m| format!("M{m}")).unwrap_or_default(),
            names(&mut issue.parent.into_iter()),
            names(&mut issue.blocked_by.iter().copied()),
            names(&mut issue.related.iter().copied()),
        ];
        // A point is one line here.
        let criteria = issue.criteria.iter().map(|c| Item::new(c.text.split_whitespace().collect::<Vec<_>>().join(" "), c.done)).collect();
        Self { fields: FIELDS.into_iter().zip(values).collect(), description: normal(&issue.description), criteria: Some(criteria), remarks: Vec::new() }
    }

    /// An issue that is not stored yet. `remarks` name what the text cannot change.
    pub fn draft(fields: BTreeMap<&'static str, String>, description: String, points: Vec<String>, remarks: Vec<String>) -> Self {
        // A point is one line here, as above.
        let criteria = points.iter().map(|text| Item::new(text.split_whitespace().collect::<Vec<_>>().join(" "), false)).collect();
        Self { fields, description: normal(&description), criteria: Some(criteria), remarks }
    }

    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }

    /// The description and the texts of the points.
    pub fn texts(&self) -> (&str, Vec<&str>) {
        (&self.description, self.criteria.iter().flatten().map(|point| point.text.as_str()).collect())
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let mut lines = text.lines().enumerate().skip_while(|(_, line)| line.trim().is_empty());
        if lines.next().is_none_or(|(_, line)| line.trim_end() != "---") {
            return Err("the first line must be ---".into());
        }
        let mut fields = BTreeMap::new();
        loop {
            let Some((number, line)) = lines.next() else { return Err("the line --- that ends the fields is missing".into()) };
            match line.trim() {
                "---" => break,
                line if line.starts_with("# Resolve ") => return Err(line[2..].to_owned()),
                line if line.is_empty() || line.starts_with('#') => {}
                line => {
                    let (name, value) = line.split_once(':').ok_or(format!("line {} is not \"field: value\": {line}", number + 1))?;
                    let known = FIELDS.into_iter().find(|f| f.eq_ignore_ascii_case(name.trim()));
                    let known = known.ok_or(format!("unknown field \"{}\". Valid: {}", name.trim(), FIELDS.join(", ")))?;
                    if fields.insert(known, value.trim().to_owned()).is_some() {
                        return Err(format!("\"{known}\" is there twice"));
                    }
                }
            }
        }
        let body: Vec<_> = lines.map(|(_, line)| line).collect();
        if body.iter().any(|line| line.trim_end() == OURS || line.trim_end() == THEIRS) {
            return Err(format!("both versions of the description are still there. Keep what is right and remove the lines {OURS}, {MIDDLE} and {THEIRS}"));
        }
        // The description may have such a heading too, so the last one counts.
        let start = body.iter().rposition(|line| line.trim_end().eq_ignore_ascii_case(CRITERIA));
        let criteria = start.map(|start| points(&body[start + 1..])).transpose()?;
        Ok(Self { fields, description: normal(&body[..start.unwrap_or(body.len())].join("\n")), criteria, remarks: Vec::new() })
    }

    pub fn render(&self) -> String {
        let mut out = String::from("---\n");
        for name in FIELDS {
            if let Some(value) = self.fields.get(name) {
                let _ = writeln!(out, "{}", format!("{name}: {value}").trim_end());
            }
        }
        self.remarks.iter().for_each(|remark| out += &format!("# {remark}\n"));
        out += "# Save and close the file to store it. An empty value clears a field. Items are separated by commas.\n---\n\n";
        if !self.description.is_empty() {
            let _ = writeln!(out, "{}\n", self.description);
        }
        if let Some(criteria) = &self.criteria {
            let _ = writeln!(out, "{CRITERIA}\n");
            criteria.iter().for_each(|c| out += &format!("- [{}] {}\n", if c.done { 'x' } else { ' ' }, c.text));
        }
        out
    }

    /// The fields that differ from the text at the start. `description` and `done when` are not among them.
    pub fn fields<'a>(&'a self, start: &'a Self) -> impl Iterator<Item = Changed<'a>> {
        FIELDS.into_iter().filter_map(|name| {
            let (now, before) = (self.fields.get(name)?.as_str(), start.fields.get(name).map_or("", String::as_str));
            (now != before).then_some((name, before, now))
        })
    }

    pub fn description<'a>(&'a self, start: &Self) -> Option<&'a str> {
        (self.description != start.description).then_some(&self.description)
    }

    pub fn criteria<'a>(&'a self, start: &'a Self) -> Option<(&'a [Item], &'a [Item])> {
        let now = self.criteria.as_ref()?;
        let before = start.criteria.as_deref().unwrap_or_default();
        (now != before).then_some((before, now))
    }

    /// Repeats the changes made since `start` on what is stored now. If somebody else has changed the description too, both versions are in it.
    pub fn onto(self, tracker: &Tracker, start: &Self, stored: Self) -> Self {
        let mut out = stored;
        for (name, before, value) in self.fields(start) {
            let theirs = out.fields.get(name).cloned().unwrap_or_default();
            if name == "labels" {
                let (labels, problems) = tracker.merge_labels(before, value, &theirs);
                out.fields.insert(name, labels);
                out.remarks.extend(problems);
                continue;
            }
            if LISTS.contains(&name) {
                out.fields.insert(name, merged(before, value, &theirs));
                continue;
            }
            if theirs != before && theirs != value {
                out.remarks.push(format!("Somebody else has changed {name} to \"{theirs}\" in the meantime. Yours replaces it"));
            }
            out.fields.insert(name, value.to_owned());
        }
        if let Some((before, mine)) = self.criteria(start) {
            out.criteria = Some(points_of_both(before, mine, out.criteria.as_deref().unwrap_or_default()));
        }
        if self.description(start).is_some() && out.description != self.description {
            out.description = combined(&start.description, &self.description, &out.description)
                .unwrap_or_else(|| format!("{OURS}\n{}\n{MIDDLE}\n{}\n{THEIRS}", self.description, out.description));
        }
        out
    }
}

/// Both changes of a text, if at least one untouched line lies between them. Otherwise only a person can say what is right.
fn combined(before: &str, mine: &str, theirs: &str) -> Option<String> {
    let [before, mine, theirs] = [before, mine, theirs].map(|text| text.split('\n').collect::<Vec<_>>());
    // The lines of `before` from the first to the last change, and how many lines follow them.
    let changed = |now: &[&str]| {
        let start = before.iter().zip(now).take_while(|(a, b)| a == b).count();
        let left = before.len().min(now.len()) - start;
        (start, before.iter().rev().zip(now.iter().rev()).take(left).take_while(|(a, b)| a == b).count())
    };
    let ((my_start, my_rest), (their_start, their_rest)) = (changed(&mine), changed(&theirs));
    let (first, first_rest, second, second_rest) =
        if my_start <= their_start { (&mine, my_rest, &theirs, their_rest) } else { (&theirs, their_rest, &mine, my_rest) };
    let second_start = my_start.max(their_start);
    let first_end = before.len() - first_rest;
    if theirs == before {
        return Some(mine.join("\n"));
    }
    (first_end < second_start).then(|| {
        [
            &first[..first.len() - first_rest],
            &before[first_end..second_start],
            &second[second_start..second.len() - second_rest],
            &before[before.len() - second_rest..],
        ]
        .concat()
        .join("\n")
    })
}

/// Their list with what we added, and without what we removed.
fn merged(before: &str, mine: &str, theirs: &str) -> String {
    let items = |text: &str| text.split(',').map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect::<Vec<_>>();
    let (before, mine, mut all) = (items(before), items(mine), items(theirs));
    let has = |list: &[String], item: &str| list.iter().any(|i| i.eq_ignore_ascii_case(item));
    all.retain(|item| has(&mine, item) || !has(&before, item));
    for item in mine {
        if !has(&before, &item) && !has(&all, &item) {
            all.push(item);
        }
    }
    all.join(", ")
}

/// Our points, without those they removed and we left alone, then those they added. A mark we did not touch is theirs.
fn points_of_both(before: &[Item], mine: &[Item], theirs: &[Item]) -> Vec<Item> {
    let find = |list: &[Item], text: &str| list.iter().find(|i| i.text == text).cloned();
    let ours = mine.iter().filter_map(|item| match (find(before, &item.text), find(theirs, &item.text)) {
        (Some(old), None) if old.done == item.done => None,
        (Some(old), Some(now)) if old.done == item.done => Some(now),
        _ => Some(item.clone()),
    });
    let added = theirs.iter().filter(|i| find(before, &i.text).is_none() && find(mine, &i.text).is_none()).cloned();
    ours.chain(added).collect()
}

fn normal(text: &str) -> String {
    text.lines().collect::<Vec<_>>().join("\n").trim_matches('\n').trim_end().to_owned()
}

fn points(lines: &[&str]) -> Result<Vec<Item>, String> {
    let mut found: Vec<Item> = Vec::new();
    for line in lines.iter().filter(|line| !line.trim().is_empty()) {
        let text = line.trim();
        if let Some(text) = text.strip_prefix("- ").or(text.strip_prefix("* ")).or((text == "-").then_some("")) {
            let ticked = text.strip_prefix("[x]").or(text.strip_prefix("[X]"));
            let text = ticked.or(text.strip_prefix("[ ]")).unwrap_or(text).trim();
            found.push(Item::new(text.into(), ticked.is_some()));
        } else if let Some(last) = found.last_mut().filter(|_| line.starts_with(' ') || line.starts_with('\t')) {
            // Some editors break long lines.
            last.text = format!("{} {text}", last.text);
        } else {
            return Err(format!("after \"{CRITERIA}\" there can only be points like \"- [ ] a test covers it\", not: {text}"));
        }
    }
    found.retain(|item| !item.text.is_empty());
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::combined;

    #[test]
    fn cl_58_changes_in_different_places_are_combined_and_others_are_not() {
        let base = "one\ntwo\n\n| a | b |\n\nlast";
        let both = |mine: &str, theirs: &str| (combined(base, mine, theirs), combined(base, theirs, mine));
        let top = base.replace("one", "ONE\nmore");
        for (other, end) in [("last", "LAST"), ("| a | b |", "| a | c |\n| d | e |"), ("\nlast", ""), ("last", "last\n- [x] x")] {
            let theirs = base.replace(other, end);
            let expected = Some(top.replace(other, end));
            assert_eq!(both(&top, &theirs), (expected.clone(), expected), "{other}");
        }
        // The same line, neighbouring lines and two additions at one place need a decision.
        for (mine, theirs) in [("ONE\ntwo", "Uno\ntwo"), ("ONE\ntwo", "one\nTWO"), ("one\nx\ntwo", "one\ny\ntwo")] {
            assert_eq!(both(&base.replace("one\ntwo", mine), &base.replace("one\ntwo", theirs)), (None, None), "{mine}");
        }
    }
}
