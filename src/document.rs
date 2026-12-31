//! An issue's record as Markdown with fields at the top, `docs/specs/git-backend.md#an-issue-as-a-file`. Whatever a text says, writing and
//! reading a file gives the same record: what Markdown cannot say exactly is returned as a rest, which is stored beside it.

use serde_json::{Map, Value, json};
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Number,
    Flag,
    Priority,
    /// Written as "M3", as everywhere else.
    Milestone,
    Texts,
    Numbers,
    /// Objects with `kind` and `url`, written as "pr https://…".
    Links,
}

/// Names in the file and in the record.
const FIELDS: [(&str, &str, Kind); 15] = [
    ("title", "title", Kind::Text),
    ("state", "state", Kind::Text),
    ("priority", "priority", Kind::Priority),
    ("assignee", "assignee", Kind::Text),
    ("labels", "labels", Kind::Texts),
    ("milestone", "milestone", Kind::Milestone),
    ("part of", "parent", Kind::Number),
    ("batch", "batch", Kind::Flag),
    ("blocked by", "blocked_by", Kind::Numbers),
    ("related to", "related", Kind::Numbers),
    ("duplicate of", "duplicate_of", Kind::Number),
    ("links", "links", Kind::Links),
    ("created", "created", Kind::Text),
    ("completed", "completed", Kind::Text),
    ("canceled", "canceled", Kind::Text),
];
const PRIORITIES: [&str; 5] = ["none", "urgent", "high", "medium", "low"];
const SECTIONS: [&str; 5] = ["Done when", "Plan", "Next step", "Notes", "Comments"];

/// In every rest: fields that the file only seems to have. It also tells a rest from a whole record, whose Markdown file nobody needs to miss.
pub const MARK: &str = "$markdown";

/// The file and the fields that it does not say, or not exactly. `None` for a record that cannot be written like this.
pub fn write(record: &Value) -> Option<(String, Map<String, Value>)> {
    let record = record.as_object().filter(|record| !record.contains_key(MARK))?;
    let text = render(record);
    let said = read(&text)?;
    let rest = record.iter().filter(|(name, value)| said.get(*name) != Some(value)).map(|(name, value)| (name.clone(), value.clone()));
    let mut rest: Map<_, _> = rest.collect();
    let absent: Vec<_> = said.keys().filter(|name| !record.contains_key(*name)).collect();
    rest.insert(MARK.into(), json!(absent));
    Some((text, rest))
}

/// The record that a file and its rest stand for, or `None` if the file has lost its structure or the rest is not one that [`write`] has made.
pub fn join(text: &str, mut rest: Map<String, Value>) -> Option<Value> {
    let mut record = read(text)?;
    let absent = rest.remove(MARK)?;
    record.retain(|name, _| !absent.as_array().is_some_and(|names| names.contains(&json!(name))));
    record.extend(rest);
    Some(Value::Object(record))
}

fn render(record: &Map<String, Value>) -> String {
    let mut out = String::from("---\n");
    for (shown, name, kind) in FIELDS {
        if let Some(value) = record.get(name).and_then(|value| field(value, kind)) {
            let _ = writeln!(out, "{shown}: {value}");
        }
    }
    out += "---\n";
    let progress = &record.get("progress").unwrap_or(&Value::Null);
    if let Some(text) = record.get("description").and_then(Value::as_str) {
        let _ = write!(out, "\n{}\n", escaped(text));
    }
    let list = |value: Option<&Value>, line: fn(&Value) -> Option<String>| {
        let items = value.and_then(Value::as_array).into_iter().flatten();
        items.filter_map(line).map(|text| entry(&text)).collect::<String>()
    };
    let sections = [
        list(record.get("criteria"), check),
        list(progress.get("plan"), check),
        progress.get("next").and_then(Value::as_str).filter(|t| !t.is_empty()).map(|t| escaped(t) + "\n").unwrap_or_default(),
        list(progress.get("notes"), |note| note.as_str().map(str::to_owned)),
        record.get("comments").and_then(Value::as_array).into_iter().flatten().filter_map(comment).collect::<Vec<_>>().join("\n"),
    ];
    for (name, text) in SECTIONS.iter().zip(sections).filter(|(_, text)| !text.is_empty()) {
        let _ = write!(out, "\n## {name}\n\n{text}");
    }
    out
}

fn field(value: &Value, kind: Kind) -> Option<String> {
    let list = |item: fn(&Value) -> Option<String>| {
        let items: Vec<_> = value.as_array()?.iter().filter_map(item).collect();
        (!items.is_empty()).then(|| format!("[{}]", items.join(", ")))
    };
    match kind {
        Kind::Text => value.as_str().map(|text| scalar(text, false)),
        Kind::Number => value.as_u64().map(|n| n.to_string()),
        Kind::Milestone => value.as_u64().map(|n| format!("M{n}")),
        Kind::Flag => value.as_bool().map(|b| b.to_string()),
        Kind::Priority => Some((*PRIORITIES.get(usize::try_from(value.as_u64()?).ok()?)?).to_owned()),
        Kind::Texts => list(|item| item.as_str().map(|text| scalar(text, true))),
        Kind::Numbers => list(|item| item.as_u64().map(|n| n.to_string())),
        Kind::Links => list(|link| Some(scalar(&format!("{} {}", link["kind"].as_str()?, link["url"].as_str()?), true))),
    }
}

/// A text as YAML reads it, so that other programs show the fields as well. JSON's strings are valid there.
fn scalar(text: &str, in_list: bool) -> String {
    let words = ["true", "false", "yes", "no", "on", "off", "null", "none"];
    let plain = text.starts_with(|c: char| c.is_alphanumeric())
        && !text.ends_with([' ', ':'])
        && !text.contains(": ")
        && !text.contains(" #")
        && !text.contains(char::is_control)
        && !(in_list && text.contains([',', '[', ']', '{', '}']))
        && !words.contains(&text.to_lowercase().as_str())
        && text.parse::<f64>().is_err();
    if plain { text.to_owned() } else { json!(text).to_string() }
}

fn check(item: &Value) -> Option<String> {
    Some(format!("[{}] {}", if item["done"].as_bool()? { 'x' } else { ' ' }, item["text"].as_str()?))
}

/// An item of a list. Its further lines are indented.
fn entry(text: &str) -> String {
    let mut out = String::new();
    for (i, line) in text.split('\n').enumerate() {
        let start = if i == 0 {
            "- "
        } else if line.is_empty() {
            ""
        } else {
            "  "
        };
        let _ = writeln!(out, "{start}{line}");
    }
    out
}

fn comment(comment: &Value) -> Option<String> {
    let [by, at, text] = ["by", "at", "text"].map(|name| comment[name].as_str());
    let head = format!("### {}, {}", by?, at?);
    // Anything else would be taken for a part of the comment before.
    (comment_head(&head) == Some((by?, at?)) && !head.contains('\n')).then_some(())?;
    Some(format!("{head}\n\n{}\n", escaped(text?)))
}

/// Says who has written a comment and when.
fn comment_head(line: &str) -> Option<(&str, &str)> {
    let (by, at) = line.strip_prefix("### ")?.rsplit_once(", ")?;
    (at.len() == 20 && at.starts_with(|c: char| c.is_ascii_digit()) && at.ends_with('Z')).then_some((by, at))
}

fn section(line: &str) -> Option<usize> {
    let name = line.strip_prefix("## ")?.trim_end();
    SECTIONS.iter().position(|section| *section == name)
}

/// Git writes these around two versions when a person merges by hand. As ordinary text they would hide that one version has to go.
fn is_conflict(line: &str) -> bool {
    line.starts_with("<<<<<<< ") || line.starts_with(">>>>>>> ")
}

/// Whether a line would be taken for one of ours, with or without the backslashes before it.
fn is_ours(line: &str) -> bool {
    let line = line.trim_start_matches('\\');
    section(line).is_some() || comment_head(line).is_some() || is_conflict(line)
}

fn escaped(text: &str) -> String {
    text.split('\n').map(|line| if is_ours(line) { format!("\\{line}") } else { line.to_owned() }).collect::<Vec<_>>().join("\n")
}

fn unescaped(lines: &[&str]) -> String {
    lines.iter().map(|line| if is_ours(line) { line.strip_prefix('\\').unwrap_or(line) } else { line }).collect::<Vec<_>>().join("\n")
}

/// Without the empty lines that separate a text from what surrounds it.
fn between<'a>(lines: &'a [&'a str]) -> &'a [&'a str] {
    let lines = lines.strip_prefix(&[""]).unwrap_or(lines);
    lines.strip_suffix(&[""]).unwrap_or(lines)
}

fn read(text: &str) -> Option<Map<String, Value>> {
    // Some editors change the ends of all lines.
    let unified = text.starts_with("---\r\n").then(|| text.replace("\r\n", "\n"));
    let text = unified.as_deref().unwrap_or(text);
    let mut lines = text.split('\n').collect::<Vec<_>>();
    // Every line ends with a line break, also the last one.
    if lines.last() == Some(&"") {
        lines.pop();
    }
    if lines.first()?.trim_end() != "---" || lines.iter().any(|line| is_conflict(line)) {
        return None;
    }
    let end = 1 + lines[1..].iter().position(|line| line.trim_end() == "---")?;
    let mut record = Map::new();
    for line in lines[1..end].iter().map(|line| line.trim()).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let (shown, value) = line.split_once(':')?;
        let known = FIELDS.iter().find(|(name, _, _)| *name == shown.trim());
        // What does not fit is kept as it is. The rules know what to do with a wrong value.
        let (name, kind) = known.map_or((shown.trim(), Kind::Text), |(_, name, kind)| (*name, *kind));
        // A field that is there twice says nothing certain.
        if !value.trim().is_empty() && record.insert(name.to_owned(), value_of(value.trim(), kind)).is_some() {
            return None;
        }
    }
    let body = &lines[end + 1..];
    let starts: Vec<_> = body.iter().enumerate().filter_map(|(i, line)| Some((i, section(line)?))).collect();
    let until = |n: usize| starts.get(n).map_or(body.len(), |(i, _)| *i);
    let first = &body[..until(0)];
    // The empty line before a section belongs to the section.
    let description = if starts.is_empty() { first.strip_prefix(&[""]).unwrap_or(first) } else { between(first) };
    if !description.is_empty() {
        record.insert("description".into(), json!(unescaped(description)));
    }
    // The same section twice comes from a merge, and one of them would be lost.
    if starts.iter().enumerate().any(|(n, (_, section))| starts[..n].iter().any(|(_, before)| before == section)) {
        return None;
    }
    let mut progress = Map::new();
    for (n, (start, section)) in starts.iter().enumerate() {
        let lines = &body[start + 1..until(n + 1)];
        let last = n + 1 == starts.len();
        let lines = if last { lines.strip_prefix(&[""]).unwrap_or(lines) } else { between(lines) };
        match SECTIONS[*section] {
            "Done when" => drop(record.insert("criteria".into(), checks(lines)?)),
            "Plan" => drop(progress.insert("plan".into(), checks(lines)?)),
            "Next step" => drop(progress.insert("next".into(), json!(unescaped(lines)))),
            "Notes" => drop(progress.insert("notes".into(), json!(entries(lines)?))),
            _ => drop(record.insert("comments".into(), comments(lines)?)),
        }
    }
    if !progress.is_empty() {
        record.insert("progress".into(), Value::Object(progress));
    }
    Some(record)
}

fn value_of(text: &str, kind: Kind) -> Value {
    let plain = |text: &str| serde_json::from_str::<String>(text).unwrap_or_else(|_| text.to_owned());
    let number = |text: &str| text.parse::<u64>().map_or_else(|_| json!(text), |n| json!(n));
    match kind {
        Kind::Text => json!(plain(text)),
        Kind::Number => number(text),
        Kind::Milestone => number(text.strip_prefix(['M', 'm']).unwrap_or(text)),
        Kind::Flag => text.parse::<bool>().map_or_else(|_| json!(text), |b| json!(b)),
        Kind::Priority => PRIORITIES.iter().position(|name| name.eq_ignore_ascii_case(text)).map_or_else(|| json!(text), |n| json!(n)),
        Kind::Texts => items(text).iter().map(|item| json!(plain(item))).collect(),
        Kind::Numbers => items(text).iter().map(|item| number(item)).collect(),
        Kind::Links => {
            let link = |item: &String| plain(item).split_once(' ').map_or_else(|| json!(plain(item)), |(kind, url)| json!({ "kind": kind, "url": url }));
            items(text).iter().map(link).collect()
        }
    }
}

/// The items of `[a, "b, c"]`, as they are written there.
fn items(text: &str) -> Vec<String> {
    let text = text.strip_prefix('[').and_then(|text| text.strip_suffix(']')).unwrap_or(text);
    let (mut found, mut quoted, mut escape) = (vec![String::new()], false, false);
    for c in text.chars() {
        if c == ',' && !quoted {
            found.push(String::new());
            continue;
        }
        quoted ^= c == '"' && !escape;
        escape = quoted && c == '\\' && !escape;
        found.last_mut().expect("never empty").push(c);
    }
    found.iter().map(|item| item.trim().to_owned()).filter(|item| !item.is_empty()).collect()
}

fn entries(lines: &[&str]) -> Option<Vec<String>> {
    let mut found: Vec<String> = Vec::new();
    for line in lines {
        if let Some(text) = line.strip_prefix("- ").or((*line == "-").then_some("")) {
            found.push(text.to_owned());
        } else if let Some(last) = found.last_mut() {
            let text = if line.is_empty() { "" } else { line.strip_prefix("  ")? };
            last.push('\n');
            last.push_str(text);
        } else if !line.is_empty() {
            return None;
        }
    }
    Some(found)
}

fn checks(lines: &[&str]) -> Option<Value> {
    let check = |text: String| {
        let (mark, text) = text.strip_prefix('[')?.split_at_checked(1)?;
        Some(json!({ "text": text.strip_prefix("] ").or(text.strip_prefix(']'))?, "done": mark.eq_ignore_ascii_case("x") }))
    };
    entries(lines)?.into_iter().map(check).collect()
}

fn comments(lines: &[&str]) -> Option<Value> {
    let starts: Vec<_> = lines.iter().enumerate().filter_map(|(i, line)| Some((i, comment_head(line)?))).collect();
    if lines[..starts.first().map_or(lines.len(), |(i, _)| *i)].iter().any(|line| !line.is_empty()) {
        return None;
    }
    let one = |(n, (start, (by, at))): (usize, &(usize, (&str, &str)))| {
        let end = starts.get(n + 1).map(|(i, _)| *i);
        let text = &lines[start + 1..end.unwrap_or(lines.len())];
        let text = if end.is_some() { between(text) } else { text.strip_prefix(&[""]).unwrap_or(text) };
        json!({ "by": by, "at": at, "text": unescaped(text) })
    };
    Some(starts.iter().enumerate().map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_rest() -> Map<String, Value> {
        Map::from_iter([(MARK.to_owned(), json!([]))])
    }

    fn same(record: &Value) -> (String, Map<String, Value>) {
        let (text, rest) = write(record).unwrap();
        assert_eq!(join(&text, rest.clone()).as_ref(), Some(record), "{text}\n{rest:?}");
        (text, rest)
    }

    /// GB-09. Every pair of awkward texts in every place where somebody can put one.
    #[test]
    fn a_record_reads_back_as_it_was_written() {
        let awkward = [
            "",
            " ",
            "\n",
            "a",
            "a\n",
            "\na",
            "a\n\n",
            "a\n\nb",
            "a\r\nb",
            "---",
            "- [x] a",
            "- a\n- b",
            "  a\n   b",
            "## Comments",
            "\\## Comments",
            "\\\\## Plan\n## Notes",
            "### anna, 2026-12-28T00:36:46Z\n\ntext",
            "\\### b, 2026-12-28T00:36:46Z",
            "# x",
            "a: b",
            "a #b",
            "\"a\"",
            "\\\"",
            "[a, b]",
            "a, b",
            "null",
            "Yes",
            "12",
            "1e3",
            "{}",
            "ä\u{2028}ö\t\u{0}",
            "``` \n## Done when\n```",
            "<!-- a",
            "-",
            "'a'",
            "a:",
            "@a",
            "x\n  \ny",
            "## Comments ",
            "\u{85}",
            "\u{feff}a",
            "<<<<<<< a\n=======\n>>>>>>> b",
            "\\>>>>>>> b",
        ];
        for a in awkward {
            for b in awkward {
                same(&json!({
                    "title": a, "state": b, "assignee": a, "labels": [a, b], "description": b, "criteria": [{"text": a, "done": true}, {"text": b, "done": false}],
                    "links": [{"kind": a, "url": b}], "progress": {"plan": [{"text": b, "done": false}], "notes": [a, b], "next": a},
                    "comments": [{"at": "2026-12-28T00:36:46Z", "by": a, "text": b}, {"at": b, "by": "x", "text": a}],
                }));
                same(&json!({ "description": a, "comments": [{"at": "2026-12-28T00:36:46Z", "by": "x, y", "text": b}] }));
                same(&json!({ a: b, "description": a }));
            }
        }
        for odd in
            [json!(null), json!([]), json!({}), json!(-1), json!(7), json!([{}]), json!([1, "2"]), json!("x"), json!(true), json!({"plan": 1}), json!([null])]
        {
            let names = FIELDS.iter().map(|(_, name, _)| *name).chain(["description", "criteria", "progress", "comments", "runs"]);
            same(&Value::Object(names.map(|name| (name.to_owned(), odd.clone())).collect()));
        }
    }

    /// An ordinary issue needs no rest for what a person reads.
    #[test]
    fn a_person_finds_everything_in_the_file() {
        let record = json!({
            "title": "Refund: show the currency", "state": "review", "priority": 2, "assignee": "anna", "labels": ["api", "v1, v2"], "parent": 3, "blocked_by": [4, 5],
            "links": [{"kind": "pr", "url": "https://example.invalid/1"}], "created": "2026-12-28T00:36:46Z",
            "description": "First line.\n\n## Why\n\nBecause.", "criteria": [{"text": "A test covers it", "done": true}],
            "progress": {"plan": [{"text": "Find it", "done": true}], "notes": ["Two\nlines"], "next": "Ask"},
            "comments": [{"at": "2026-12-28T00:36:46Z", "by": "anna (claude)", "text": "Done."}, {"at": "2026-12-28T01:36:46Z", "by": "ben", "text": "Thanks\n"}],
        });
        let (text, rest) = same(&record);
        assert_eq!(json!(rest), json!({ MARK: [] }));
        let expected = "---\ntitle: \"Refund: show the currency\"\nstate: review\npriority: high\nassignee: anna\nlabels: [api, \"v1, v2\"]\npart of: 3\nblocked by: [4, 5]\nlinks: [pr https://example.invalid/1]\ncreated: 2026-12-28T00:36:46Z\n---\n\nFirst line.\n\n## Why\n\nBecause.\n\n## Done when\n\n- [x] A test covers it\n\n## Plan\n\n- [x] Find it\n\n## Next step\n\nAsk\n\n## Notes\n\n- Two\n  lines\n\n## Comments\n\n### anna (claude), 2026-12-28T00:36:46Z\n\nDone.\n\n### ben, 2026-12-28T01:36:46Z\n\nThanks\n\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn what_a_person_has_written_is_understood() {
        let text = "---\r\ntitle: By hand\r\nlabels: a, b\r\npriority: hihg\r\n---\r\nText\r\n\r\n## Done when\r\n- [X] one\r\n- [ ] two\r\n";
        let read = join(text, no_rest()).unwrap();
        let criteria = json!([{"text": "one", "done": true}, {"text": "two", "done": false}]);
        assert_eq!(read, json!({"title": "By hand", "labels": ["a", "b"], "priority": "hihg", "description": "Text", "criteria": criteria}));
        for broken in [
            "",
            "title: a",
            "---\ntitle: a",
            "---\nno field\n---\n",
            "---\ntitle: a\ntitle: b\n---\n",
            "---\n---\n\n## Notes\n\n- a\n\n## Notes\n\n- b\n",
            "---\n---\n\n## Notes\n\nno entry\n",
            "---\n---\n\n<<<<<<< a\n",
        ] {
            assert_eq!(join(broken, no_rest()), None, "{broken}");
        }
    }
}
