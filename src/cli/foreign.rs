//! `trk import --from`, `docs/specs/imports.md`: files of other trackers become the records that `trk import` stores. Fetches nothing.
use super::{Exit, count};
use crate::rules::{self, Category, Comment, Foreign, Import, Item, Link, Milestone, Time, Tracker, View};
use clap::ValueEnum;
use serde::Deserialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// How many examples or problems one reply names.
const SHOWN: usize = 5;
/// Names within the file for rows without a usable number. No issue can have such a number.
const UNNUMBERED: u64 = 2_000_000_000;

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Source {
    /// JSON of gh issue list, or of the REST API
    Github,
    /// The CSV that Linear exports
    Linear,
    /// Any other table with a header
    Csv,
}

/// What somebody has decided about the names of the other tracker.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mapping {
    /// What the other tracker is called here, as the beginning of the links to its issues.
    name: Option<String>,
    states: BTreeMap<String, String>,
    /// `null` leaves the name out.
    people: BTreeMap<String, Option<String>>,
    labels: BTreeMap<String, Option<String>>,
    /// Also of a label that means a priority.
    priorities: BTreeMap<String, String>,
    columns: BTreeMap<String, Option<String>>,
    /// Only rows with one of these values in the column.
    only: BTreeMap<String, Vec<String>>,
}

impl Mapping {
    /// A file, or the JSON itself.
    pub fn read(given: Option<&str>) -> Result<Self, Exit> {
        let Some(given) = given else { return Ok(Self::default()) };
        let text = if given.trim_start().starts_with('{') { given.to_owned() } else { super::text(None, Some(given.into()))?.unwrap_or_default() };
        serde_json::from_str(&text).map_err(|why| Exit::usage(format!("the mapping cannot be read: {why}")))
    }
}

fn find<'a, T>(names: &'a BTreeMap<String, T>, wanted: &str) -> Option<&'a T> {
    names.iter().find(|(name, _)| name.trim().to_lowercase() == wanted.trim().to_lowercase()).map(|(_, value)| value)
}

/// One issue as the other tracker writes it, with its names.
#[derive(Default)]
struct Row {
    /// What it is called in messages and by other rows.
    id: String,
    source: String,
    number: Option<u64>,
    title: String,
    description: String,
    state: String,
    priority: String,
    estimate: String,
    due: String,
    people: Vec<String>,
    lead: String,
    author: String,
    labels: Vec<String>,
    milestone: String,
    parent: String,
    blocked_by: Vec<String>,
    related: Vec<String>,
    duplicate_of: String,
    links: Vec<String>,
    criteria: Vec<String>,
    milestone_due: String,
    comments: Vec<(String, String, String)>,
    created: String,
    updated: String,
    completed: String,
    canceled: String,
    /// It has no place here, and is kept as text.
    rest: Vec<(String, String)>,
}

/// What is worth knowing about the conversion, counted by kind with a few examples.
#[derive(Default)]
struct Noted(Vec<(String, usize, Vec<String>)>);

impl Noted {
    fn add(&mut self, what: impl Into<String>, example: &str) {
        let what = what.into();
        let place = self.0.iter().position(|(known, ..)| *known == what).unwrap_or_else(|| {
            self.0.push((what, 0, Vec::new()));
            self.0.len() - 1
        });
        let (_, count, examples) = &mut self.0[place];
        *count += 1;
        if examples.len() < 3 && !example.is_empty() && !examples.iter().any(|known| known == example) {
            examples.push(example.to_owned());
        }
    }

    fn lines(&self) -> Vec<String> {
        let line = |(what, count, examples): &(String, usize, Vec<String>)| {
            let more = if *count > examples.len() { ", …" } else { "" };
            format!("{count} × {what}{}", if examples.is_empty() { String::new() } else { format!(" ({}{more})", examples.join(", ")) })
        };
        self.0.iter().map(line).collect()
    }
}

/// The records for the tracker, and what a person has to know about them before they are stored.
pub fn convert(source: Source, text: &str, mapping: &Mapping, tracker: &Tracker, view: &dyn View, renumber: bool) -> Result<(Import, String), Exit> {
    let (mut noted, mut wrong) = (Noted::default(), Noted::default());
    let mut rows = match source {
        Source::Github => github(text, &mut noted, &mut wrong)?,
        Source::Linear | Source::Csv => table(source, text, mapping, &mut noted, &mut wrong)?,
    };
    if rows.is_empty() && wrong.0.is_empty() {
        return Err("the file has no issues to import".into());
    }
    if let Some((name, wanted)) = mapping.priorities.iter().find(|(_, wanted)| rules_priority(wanted).is_none()) {
        return Err(Exit::usage(format!("\"priorities\" gives {name:?} the priority {wanted:?}. Valid: urgent, high, medium, low and none")));
    }
    untangle(&mut rows, &mut noted);
    // Also what an earlier file has brought, such as another team.
    let elsewhere = |row: &Row, id: &str| row.source.strip_suffix(&row.id).map(|name| format!("{name}{}", id.trim()));
    let mut sources: BTreeSet<String> = rows.iter().map(|row| row.source.clone()).collect();
    for row in &rows {
        sources.extend(row.blocked_by.iter().chain(&row.related).chain([&row.parent, &row.duplicate_of]).filter_map(|id| elsewhere(row, id)));
    }
    let known = rules::arrivals(view, &sources.iter().map(String::as_str).collect())?;
    let mut numbers: BTreeMap<String, u64> = BTreeMap::new();
    let mut used = BTreeSet::new();
    let mut unnumbered = BTreeSet::new();
    for (index, row) in rows.iter().enumerate() {
        let number = match row.number.filter(|n| (1..=999_999_999).contains(n)) {
            Some(number) if used.insert(number) => number,
            other => {
                let new = !known.contains_key(&row.source);
                if other.is_some() && !renumber && new {
                    wrong.add("another row has this number too. Name one team with \"only\", or add --renumber", &row.id);
                } else if other.is_none() && !renumber && new {
                    wrong.add("no number in the ID. Add --renumber", &row.id);
                }
                let number = UNNUMBERED + index as u64;
                unnumbered.insert(number);
                number
            }
        };
        if numbers.insert(row.id.to_lowercase(), number).is_some() {
            wrong.add("this ID is in the file twice", &row.id);
        }
    }
    let mut milestones: BTreeMap<String, Milestone> = BTreeMap::new();
    let mut issues = Vec::new();
    for row in rows {
        let number = numbers[&row.id.to_lowercase()];
        if known.get(&row.source).is_some_and(|(_, title)| *title != one_line(&row.title)) {
            noted.add("is here already with another title, and stays as it is", &row.id);
        }
        let earlier = |id: &str| known.get(&elsewhere(&row, id)?).map(|(number, _)| rules::HERE + number);
        let mut converting = Converting {
            mapping,
            tracker,
            numbers: &numbers,
            earlier: &earlier,
            noted: &mut noted,
            wrong: &mut wrong,
            rest: row.rest.clone(),
            id: row.id.clone(),
        };
        let mut issue = converting.issue(source, &row);
        (issue.number, issue.unnumbered) = (number, unnumbered.contains(&number));
        // One that is here already keeps its milestone, which may have another name by now.
        if !row.milestone.trim().is_empty() && !known.contains_key(&row.source) {
            let due = moment(row.milestone_due.trim()).map(|_| day(&row.milestone_due));
            issue.milestone = Some(milestone(tracker, &mut milestones, row.milestone.trim(), due));
        }
        issues.push(issue);
    }
    if !wrong.0.is_empty() {
        let lines = wrong.lines();
        let more = if lines.len() > SHOWN { format!("\nand {} other kinds of problems", lines.len() - SHOWN) } else { String::new() };
        return Err(format!("nothing was imported, because this needs a decision:\n{}{more}", lines[..lines.len().min(SHOWN)].join("\n")).into());
    }
    let lines = noted.lines();
    let shown = lines.len().min(2 * SHOWN);
    let mut said: String = lines[..shown].iter().map(|line| format!("{line}\n")).collect();
    if lines.len() > shown {
        said += &format!("and {} other kinds of remarks\n", lines.len() - shown);
    }
    let mut milestones: Vec<_> = milestones.into_values().collect();
    milestones.sort_by_key(|milestone| milestone.number);
    Ok((Import { milestones, issues, renumber }, said))
}

/// Whether `from` leads to `to`.
fn leads(edges: &BTreeMap<String, BTreeSet<String>>, from: &str, to: &str) -> bool {
    let (mut open, mut seen) = (vec![from], BTreeSet::new());
    while let Some(at) = open.pop() {
        if at == to {
            return true;
        }
        if seen.insert(at) {
            open.extend(edges.get(at).into_iter().flatten().map(String::as_str));
        }
    }
    false
}

/// Other trackers allow loops, and a parent that blocks its part. Here one of the two would never be ready, so that relation stays only as text.
fn untangle(rows: &mut [Row], noted: &mut Noted) {
    let key = |id: &str| id.trim().to_lowercase();
    let (mut above, mut waits): (BTreeMap<String, BTreeSet<String>>, BTreeMap<String, BTreeSet<String>>) = Default::default();
    for row in rows.iter_mut().filter(|row| !row.parent.trim().is_empty()) {
        let (own, parent) = (key(&row.id), key(&row.parent));
        if leads(&above, &parent, &own) {
            noted.add("a parent within its own parts is kept only as text", &row.id);
            row.rest.push(("parent".into(), std::mem::take(&mut row.parent)));
            continue;
        }
        above.entry(own.clone()).or_default().insert(parent.clone());
        waits.entry(parent).or_default().insert(own);
    }
    for row in rows {
        let own = key(&row.id);
        for blocker in std::mem::take(&mut row.blocked_by) {
            let other = key(&blocker);
            if leads(&waits, &other, &own) || leads(&above, &own, &other) {
                noted.add("a blocker that is its parent, its part or waits for it itself is kept only as text", &row.id);
                row.rest.push(("blocked by".into(), blocker));
                continue;
            }
            waits.entry(own.clone()).or_default().insert(other);
            row.blocked_by.push(blocker);
        }
    }
}

/// By its title, because its number is only known there.
fn milestone(tracker: &Tracker, new: &mut BTreeMap<String, Milestone>, title: &str, due: Option<String>) -> u64 {
    let same = |known: &str| known.trim().to_lowercase() == title.to_lowercase();
    if let Some(known) = tracker.milestones.iter().find(|m| same(&m.title)) {
        return known.number;
    }
    let highest = tracker.milestones.iter().chain(new.values()).map(|m| m.number).max().unwrap_or_default();
    new.entry(title.to_lowercase()).or_insert_with(|| Milestone { number: highest + 1, title: title.into(), due, ..Milestone::default() }).number
}

struct Converting<'a> {
    mapping: &'a Mapping,
    tracker: &'a Tracker,
    numbers: &'a BTreeMap<String, u64>,
    /// By its ID, an issue that an earlier import has brought.
    earlier: &'a dyn Fn(&str) -> Option<u64>,
    noted: &'a mut Noted,
    wrong: &'a mut Noted,
    rest: Vec<(String, String)>,
    id: String,
}

impl Converting<'_> {
    fn issue(&mut self, source: Source, row: &Row) -> Foreign {
        let (mut labels, mut priority) = (BTreeSet::new(), self.priority(&row.priority));
        for label in &row.labels {
            if let Some(name) = find(&self.mapping.priorities, label) {
                priority = rules_priority(name).unwrap_or(priority);
                continue;
            }
            match find(&self.mapping.labels, label) {
                Some(Some(name)) => drop(labels.insert(name.clone())),
                Some(None) => {}
                None => drop(labels.insert(label.trim().replace(',', " "))),
            }
        }
        let duplicate_of = self.reference("duplicate of", &row.duplicate_of);
        let state = self.state(&row.state, duplicate_of.is_some());
        let category = self.tracker.state(&state).map_or(Category::Backlog, |state| state.category);
        let [created, updated, completed, canceled] = [&row.created, &row.updated, &row.completed, &row.canceled].map(|text| self.time(text));
        let ended = completed.or(canceled).or(updated);
        let mut assignee = None;
        for name in &row.people {
            match self.member("Assignee", name) {
                Some(member) if assignee.is_none() => assignee = Some(member),
                Some(_) => self.rest.push(("Assignee".into(), name.clone())),
                None => {}
            }
        }
        let lead = self.member("Lead", &row.lead);
        let mut comments: Vec<Comment> = Vec::new();
        for (at, by, text) in &row.comments {
            let at = self.time(at).or(created).unwrap_or_default();
            let by = Some(self.author(by)).filter(|name| !name.is_empty()).unwrap_or_else(|| "somebody".into());
            comments.push(Comment { at, by, text: text.trim_end().into(), other: Map::new() });
        }
        let files = ["github.com/user-attachments/", "user-images.githubusercontent.com/", "uploads.linear.app/"];
        if files.iter().any(|place| row.description.contains(place) || row.comments.iter().any(|(_, _, text)| text.contains(place))) {
            self.noted.add("linked files stay in the other tracker and need access to it", &row.id);
        }
        let links = row.links.iter().filter_map(|text| Link::named(text).ok()).filter(|link| link.url != row.source).collect();
        if category != Category::Duplicate && !row.duplicate_of.trim().is_empty() {
            self.rest.push(("duplicate of".into(), row.duplicate_of.trim().into()));
        }
        let parent = self.reference("parent", &row.parent);
        let [blocked_by, related] =
            [("blocked by", &row.blocked_by), ("related to", &row.related)].map(|(what, ids)| ids.iter().filter_map(|id| self.reference(what, id)).collect());
        let estimate = self.estimate(&row.estimate);
        let due = self.date(&row.due);
        // Last, because everything above can add to it.
        if !self.rest.is_empty() {
            let name = match source {
                Source::Github => "GitHub",
                Source::Linear => "Linear",
                Source::Csv => self.mapping.name.as_deref().unwrap_or("Import"),
            };
            let text = self.rest.iter().map(|(field, value)| format!("- {field}: {}", value.trim().replace('\n', "\n  "))).collect::<Vec<_>>().join("\n");
            let at = updated.or(created).unwrap_or_default();
            comments.push(Comment { at, by: name.into(), text: format!("Not taken over into fields:\n\n{text}"), other: Map::new() });
        }
        Foreign {
            source: Some(row.source.clone()),
            author: Some(self.author(&row.author)).filter(|name| !name.is_empty()),
            title: one_line(&row.title),
            criteria: row.criteria.iter().map(|line| point(line)).collect(),
            description: row.description.replace("\r\n", "\n"),
            state,
            priority,
            estimate,
            due,
            lead,
            assignee,
            labels: labels.into_iter().filter(|label| !label.trim().is_empty()).collect(),
            parent,
            blocked_by,
            related,
            duplicate_of: duplicate_of.filter(|_| category == Category::Duplicate),
            links,
            comments,
            created,
            completed: ended.filter(|_| category == Category::Completed),
            canceled: canceled.or(completed).or(updated).filter(|_| matches!(category, Category::Canceled | Category::Duplicate)),
            ..Foreign::default()
        }
    }

    fn state(&mut self, name: &str, duplicate: bool) -> String {
        let key = |wanted: &str| rules::state_key(self.tracker, wanted).ok();
        if let Some(wanted) = find(&self.mapping.states, name) {
            return key(wanted).unwrap_or_else(|| {
                self.wrong.add(format!("the mapping names a state {wanted:?} that this tracker does not have"), "");
                String::new()
            });
        }
        let usual = match name.trim().to_lowercase().as_str() {
            "duplicate" => Some(if duplicate { "duplicate" } else { "canceled" }),
            "in progress" | "started" | "doing" => {
                self.noted.add("was in progress there and waits for a person here", &self.id);
                Some("needs-attention")
            }
            lower => key(name).is_none().then_some(match lower {
                "open" | "reopened" | "triage" | "new" => "backlog",
                "to do" | "unstarted" => "todo",
                "in review" => "review",
                "closed" | "completed" | "resolved" => "done",
                "cancelled" | "not planned" | "won't fix" | "won't do" => "canceled",
                _ => "",
            }),
        };
        match usual {
            Some("") => {
                self.wrong.add(format!("the state {name:?} needs a mapping, for example --map '{{\"states\":{{{name:?}:\"todo\"}}}}'"), &self.id);
                String::new()
            }
            Some(usual) => usual.into(),
            None => key(name).unwrap_or_default(),
        }
    }

    fn priority(&mut self, name: &str) -> u8 {
        let wanted = find(&self.mapping.priorities, name).map_or(name, String::as_str);
        rules_priority(wanted).unwrap_or_else(|| {
            self.wrong.add(format!("the priority {name:?} needs a mapping, for example --map '{{\"priorities\":{{{name:?}:\"high\"}}}}'"), &self.id);
            0
        })
    }

    /// Only somebody who is a member here or was named in the mapping. A login elsewhere must not become a member by itself.
    fn member(&mut self, role: &str, name: &str) -> Option<String> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        match find(&self.mapping.people, name) {
            Some(mapped) => mapped.clone(),
            None => {
                let known = self.tracker.members.iter().find(|member| member.to_lowercase() == name.to_lowercase()).cloned();
                if known.is_none() {
                    self.noted.add("a person who is no member here was not assigned. Map them with \"people\"", name);
                    self.rest.push((role.into(), name.into()));
                }
                known
            }
        }
    }

    fn author(&self, name: &str) -> String {
        find(&self.mapping.people, name).map_or_else(|| name.trim().to_owned(), |mapped| mapped.clone().unwrap_or_default())
    }

    fn reference(&mut self, what: &str, id: &str) -> Option<u64> {
        let id = id.trim();
        if id.is_empty() {
            return None;
        }
        let found = self.numbers.get(&id.to_lowercase()).copied().filter(|_| !id.eq_ignore_ascii_case(&self.id)).or_else(|| (self.earlier)(id));
        if found.is_none() {
            self.noted.add("a reference to an issue that is neither in the file nor here is kept only as text", id);
            self.rest.push((what.into(), id.into()));
        }
        found
    }

    fn estimate(&mut self, text: &str) -> Option<u32> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let whole = text.strip_suffix(".0").unwrap_or(text).parse().ok();
        if whole.is_none() {
            self.noted.add("an estimate that is no whole number is kept only as text", text);
            self.rest.push(("Estimate".into(), text.into()));
        }
        whole
    }

    fn date(&mut self, text: &str) -> Option<String> {
        self.time(text)?;
        Some(day(text))
    }

    fn time(&mut self, text: &str) -> Option<Time> {
        if text.trim().is_empty() {
            return None;
        }
        let at = moment(text.trim());
        if at.is_none() {
            self.wrong.add(format!("{text:?} is no date that can be read. Write 2026-12-30 or 2026-12-30T08:00:00Z"), &self.id);
        }
        at
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A readable date as it is written there. Converted to UTC it could become the day before.
fn day(text: &str) -> String {
    let local: Vec<_> = text.split_whitespace().take(5).collect();
    let utc = if text.contains("GMT") { format!("{} GMT+0000", local.join(" ")) } else { text.trim().chars().take(10).collect() };
    moment(&utc).unwrap_or_default().to_string()[..10].to_owned()
}

/// `[x] text`, as our own export writes it, or only the text.
fn point(line: &str) -> Item {
    let line = line.trim().trim_start_matches("- ");
    let done = line.starts_with("[x]") || line.starts_with("[X]");
    let text = ["[x]", "[X]", "[ ]"].iter().find_map(|mark| line.strip_prefix(mark)).unwrap_or(line);
    Item::new(text.trim().into(), done)
}

/// One reference in each line as our export writes them, or several between spaces.
fn references(cell: &str) -> Vec<String> {
    let lines = cell.lines().map(str::trim);
    let words =
        lines.flat_map(|line| if line.starts_with('[') { vec![line] } else { line.split_whitespace().map(|word| word.trim_end_matches([',', ';'])).collect() });
    words.filter(|word| !word.is_empty()).map(str::to_owned).collect()
}

fn rules_priority(name: &str) -> Option<u8> {
    Some(match name.trim().to_lowercase().as_str() {
        "" | "0" | "none" | "no priority" => 0,
        "1" | "urgent" | "critical" | "highest" => 1,
        "2" | "high" => 2,
        "3" | "medium" | "normal" => 3,
        "4" | "low" | "lowest" => 4,
        _ => return None,
    })
}

/// ISO dates with or without a time, fraction and offset, and what JavaScript prints, as in older exports of Linear.
fn moment(text: &str) -> Option<Time> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let words: Vec<_> = text.split_whitespace().collect();
    if let [_, month, day, year, clock, zone, ..] = words.as_slice()
        && let Some(month) = MONTHS.iter().position(|name| name == month)
    {
        let offset = zone.strip_prefix("GMT").filter(|offset| offset.len() == 5)?;
        return moment(&format!("{year}-{:02}-{day}T{clock}{}:{}", month + 1, offset.get(..3)?, offset.get(3..)?));
    }
    let (date, rest) = (text.get(..10)?, text.get(10..)?);
    if rest.is_empty() {
        return format!("{date}T00:00:00Z").parse().ok();
    }
    let clock = rest.strip_prefix(['T', ' '])?;
    let end = clock.find(['Z', '+', '-']).unwrap_or(clock.len());
    let (clock, zone) = (clock[..end].trim(), &clock[end..]);
    let clock = clock.split('.').next()?;
    let clock = if clock.len() == 5 { format!("{clock}:00") } else { clock.to_owned() };
    let at: Time = format!("{date}T{clock}Z").parse().ok()?;
    if zone.is_empty() || zone == "Z" {
        return Some(at);
    }
    let digits: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
    let (hours, minutes): (u64, u64) = (digits.get(..2)?.parse().ok()?, digits.get(2..4).unwrap_or("00").parse().ok()?);
    let offset = hours * 3_600 + minutes * 60;
    Some(Time(if zone.starts_with('+') { at.0.checked_sub(offset)? } else { at.0 + offset }))
}

/// `gh issue list --json …` and the REST API name the same things differently.
fn github(text: &str, noted: &mut Noted, wrong: &mut Noted) -> Result<Vec<Row>, Exit> {
    let unreadable = |why: String| Exit::from(format!("this is no JSON list of GitHub issues: {why}"));
    let list: Vec<Map<String, Value>> = serde_json::from_str(text).map_err(|why| unreadable(why.to_string()))?;
    let mut rows = Vec::new();
    for item in list {
        let string = |names: &[&str]| names.iter().find_map(|name| item.get(*name)?.as_str()).unwrap_or_default().to_owned();
        let login = |value: &Value| value["login"].as_str().or(value["name"].as_str()).unwrap_or_default().to_owned();
        let listed = |name: &str| item.get(name).and_then(Value::as_array).cloned().unwrap_or_default();
        let number = item.get("number").and_then(Value::as_u64);
        let (url, title) = (string(&["html_url", "url"]), string(&["title"]));
        let id = number.map(|n| format!("#{n}")).unwrap_or_default();
        if item.contains_key("pull_request") || url.contains("/pull/") {
            noted.add("a pull request is no issue", &id);
            continue;
        }
        if number.is_none() || title.is_empty() || !url.contains("/issues/") || url.contains("://api.") {
            let fields = "number,title,body,state,stateReason,url,labels,assignees,author,milestone,comments,createdAt,updatedAt,closedAt";
            wrong.add(format!("an issue needs number, title and url. Export again: gh issue list --state all --limit 9999 --json {fields}"), &id);
            continue;
        }
        let reason = string(&["stateReason", "state_reason"]).to_lowercase().replace('_', " ");
        let state = string(&["state"]).to_lowercase();
        let given = listed("comments");
        let comments = given.iter().map(|comment| {
            let text = |names: &[&str]| names.iter().find_map(|name| comment[*name].as_str()).unwrap_or_default().to_owned();
            let by = if comment["author"].is_null() { &comment["user"] } else { &comment["author"] };
            (text(&["createdAt", "created_at"]), login(by), text(&["body"]))
        });
        let comments = comments.collect::<Vec<_>>();
        if item.get("comments").and_then(Value::as_u64).is_some_and(|count| count > 0) {
            noted.add("comments are not in this file. gh issue list with --json comments has them", &id);
        } else if !item.contains_key("comments") {
            noted.add("the file does not say whether there are comments", &id);
        }
        const KNOWN: [&str; 24] = [
            "number",
            "title",
            "body",
            "state",
            "stateReason",
            "state_reason",
            "url",
            "html_url",
            "labels",
            "assignees",
            "assignee",
            "author",
            "user",
            "milestone",
            "comments",
            "createdAt",
            "created_at",
            "updatedAt",
            "updated_at",
            "closedAt",
            "closed_at",
            "id",
            "node_id",
            "closed",
        ];
        // Addresses of the interface say nothing about the issue.
        let said =
            |value: &Value| !(value.is_null() || value == &Value::Bool(false) || value.as_array().is_some_and(Vec::is_empty) || value.as_str() == Some(""));
        for (name, _) in item.iter().filter(|(name, value)| !KNOWN.contains(&name.as_str()) && !name.ends_with("_url") && said(value)) {
            noted.add(format!("the field {name} is not taken over"), &id);
        }
        let author = item.get("author").or(item.get("user")).map(login).unwrap_or_default();
        rows.push(Row {
            source: url,
            number,
            title,
            description: string(&["body"]),
            state: if state == "closed" && !reason.is_empty() { reason } else { state },
            people: listed("assignees").iter().map(login).collect(),
            author,
            labels: listed("labels").iter().filter_map(|label| label["name"].as_str().or(label.as_str())).map(str::to_owned).collect(),
            milestone: item.get("milestone").and_then(|m| m["title"].as_str()).unwrap_or_default().into(),
            milestone_due: item.get("milestone").and_then(|m| m["dueOn"].as_str().or(m["due_on"].as_str())).unwrap_or_default().into(),
            comments,
            created: string(&["createdAt", "created_at"]),
            updated: string(&["updatedAt", "updated_at"]),
            completed: string(&["closedAt", "closed_at"]),
            id,
            ..Row::default()
        });
    }
    Ok(rows)
}

/// The fields a column can stand for, with the headers that are recognized.
const COLUMNS: [(&str, &[&str]); 23] = [
    ("id", &["id", "key", "issue key", "identifier", "number"]),
    ("title", &["title", "summary", "subject", "name"]),
    ("description", &["description", "body"]),
    ("state", &["state", "status"]),
    ("priority", &["priority"]),
    ("estimate", &["estimate", "story points", "points"]),
    ("due", &["due", "due date"]),
    ("assignee", &["assignee"]),
    ("lead", &["lead"]),
    ("author", &["author", "creator", "reporter", "created by"]),
    ("labels", &["labels", "tags"]),
    ("milestone", &["milestone", "project milestone"]),
    ("parent", &["parent", "parent issue"]),
    ("blocked_by", &["blocked by"]),
    ("related", &["related", "related to"]),
    ("duplicate_of", &["duplicate of"]),
    ("links", &["links", "link"]),
    ("url", &["url"]),
    ("criteria", &["done when", "acceptance criteria"]),
    ("created", &["created", "created at"]),
    ("updated", &["updated", "updated at"]),
    ("completed", &["completed", "closed", "closed at", "resolved"]),
    ("canceled", &["canceled", "cancelled"]),
];

fn table(source: Source, text: &str, mapping: &Mapping, noted: &mut Noted, wrong: &mut Noted) -> Result<Vec<Row>, Exit> {
    let mut lines = records(text)?.into_iter();
    let header = lines.next().unwrap_or_default();
    for (kind, names) in [("columns", mapping.columns.keys().collect::<Vec<_>>()), ("only", mapping.only.keys().collect())] {
        if let Some(name) = names.into_iter().find(|name| !header.iter().any(|known| known.trim().eq_ignore_ascii_case(name.trim()))) {
            return Err(Exit::usage(format!("\"{kind}\" names {name:?}, which is no column. The file has {}", header.join(", "))));
        }
    }
    let mut fields: Vec<Option<Option<&str>>> = Vec::new();
    for name in &header {
        let usual = || COLUMNS.iter().find(|(_, names)| names.contains(&name.trim().to_lowercase().as_str())).map(|(field, _)| *field);
        let field = match find(&mapping.columns, name) {
            Some(None) => None,
            Some(Some(field)) => match COLUMNS.iter().find(|(known, _)| known == field) {
                Some((known, _)) => Some(Some(*known)),
                None => return Err(Exit::usage(format!("{field:?} is no field. Valid: {}", COLUMNS.map(|(known, _)| known).join(", ")))),
            },
            None => Some(usual()),
        };
        // The first column of a kind counts. Another one is kept as text.
        fields.push(field.map(|field| field.filter(|field| !fields.iter().any(|known| known == &Some(Some(*field))))));
    }
    let has = |field: &str| fields.iter().any(|known| known == &Some(Some(field)));
    if let Some(missing) = ["id", "title", "state"].into_iter().find(|field| !has(field)) {
        return Err(Exit::usage(format!(
            "no column for {missing}. Name it, for example --map '{{\"columns\":{{{:?}:\"{missing}\"}}}}'",
            header.first().map_or("Key", String::as_str)
        )));
    }
    let name = match (source, mapping.name.as_deref().map(str::trim).filter(|name| !name.is_empty())) {
        (_, Some(name)) => Some(name),
        (Source::Linear, None) => Some("linear"),
        _ if has("url") => None,
        _ => return Err(Exit::usage("say what the other tracker is called, so that a repeated import knows its issues again: --map '{\"name\":\"jira\"}'")),
    };
    // Only our own export puts an apostrophe before a formula.
    let own = header.join(",") == super::export::COLUMNS.join(",");
    let mut rows = Vec::new();
    for (index, cells) in lines.enumerate() {
        if cells.len() != header.len() {
            wrong.add("a row has another number of cells than the header", &format!("row {}", index + 2));
            continue;
        }
        let excluded = mapping.only.iter().find(|(column, wanted)| {
            let place = header.iter().position(|name| name.trim().eq_ignore_ascii_case(column.trim()));
            place.is_some_and(|place| !wanted.iter().any(|value| value.trim().eq_ignore_ascii_case(cells[place].trim())))
        });
        if let Some((column, _)) = excluded {
            noted.add(format!("left out, because \"only\" takes other values of {column}"), "");
            continue;
        }
        let mut row = Row::default();
        let mut url = String::new();
        for ((name, field), cell) in header.iter().zip(&fields).zip(cells) {
            let cell = if own && cell.starts_with("'") && cell[1..].starts_with(['=', '+', '-', '@', '\t', '\r']) { cell[1..].to_owned() } else { cell };
            let list = |cell: &str| cell.split([',', '\n', ';']).map(|item| item.trim().to_owned()).filter(|item| !item.is_empty()).collect::<Vec<_>>();
            let place = match field {
                None => continue,
                Some(None) => {
                    if !cell.trim().is_empty() {
                        noted.add(format!("the column {name} has no field here and is kept as a comment"), "");
                        row.rest.push((name.trim().into(), cell));
                    }
                    continue;
                }
                Some(Some(field)) => match *field {
                    "labels" => &mut row.labels,
                    "blocked_by" => &mut row.blocked_by,
                    "related" => &mut row.related,
                    "links" => {
                        row.links = references(&cell);
                        continue;
                    }
                    "criteria" => {
                        row.criteria = cell.lines().filter(|line| !line.trim().is_empty()).map(str::to_owned).collect();
                        continue;
                    }
                    "assignee" => &mut row.people,
                    single => {
                        *match single {
                            "id" => &mut row.id,
                            "title" => &mut row.title,
                            "description" => &mut row.description,
                            "state" => &mut row.state,
                            "priority" => &mut row.priority,
                            "estimate" => &mut row.estimate,
                            "due" => &mut row.due,
                            "lead" => &mut row.lead,
                            "author" => &mut row.author,
                            "milestone" => &mut row.milestone,
                            "parent" => &mut row.parent,
                            "duplicate_of" => &mut row.duplicate_of,
                            "url" => &mut url,
                            "created" => &mut row.created,
                            "updated" => &mut row.updated,
                            "completed" => &mut row.completed,
                            _ => &mut row.canceled,
                        } = cell;
                        continue;
                    }
                },
            };
            *place = list(&cell);
        }
        row.id = row.id.trim().to_owned();
        if row.id.is_empty() || row.title.trim().is_empty() {
            wrong.add("a row has no ID or no title", &format!("row {}", index + 2));
            continue;
        }
        let digits = row.id.rsplit(|c: char| !c.is_ascii_digit()).next().unwrap_or_default();
        row.number = digits.parse().ok();
        row.source = match name {
            Some(name) => format!("{name}:{}", row.id),
            None if url.trim().is_empty() => {
                wrong.add("a row has no URL", &row.id);
                continue;
            }
            None => url.trim().to_owned(),
        };
        if !url.is_empty() {
            row.links.push(url);
        }
        rows.push(row);
    }
    Ok(rows)
}

/// RFC 4180. Some spreadsheets separate with a semicolon.
fn records(text: &str) -> Result<Vec<Vec<String>>, Exit> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let first = text.lines().next().unwrap_or_default();
    let separator = if first.contains(';') && !first.contains(',') { ';' } else { ',' };
    let (mut out, mut row, mut cell) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut begun) = (false, 1);
    let mut line = 1;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        line += usize::from(character == '\n');
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => (quoted, begun) = (true, line),
            _ if quoted => cell.push(character),
            '\r' if characters.peek() == Some(&'\n') => {}
            '\n' => {
                row.push(std::mem::take(&mut cell));
                out.push(std::mem::take(&mut row));
            }
            _ if character == separator => row.push(std::mem::take(&mut cell)),
            _ => cell.push(character),
        }
    }
    if quoted {
        return Err(format!("the table ends within a quoted text that begins on line {begun}").into());
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        out.push(row);
    }
    out.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    Ok(out)
}

/// What `--withdraw` says.
pub fn withdrawn(tracker: &Tracker, done: &rules::Withdrawn, check: bool) -> String {
    let mut out = format!("{} {}", count(done.issues.len(), "issue"), if check { "can be canceled" } else { "canceled" });
    if done.before > 0 {
        out += &format!(", {} were canceled before", done.before);
    }
    if !done.kept.is_empty() {
        let names: Vec<_> = done.kept.iter().take(10).map(|n| tracker.name(*n)).collect();
        let more = if done.kept.len() > 10 { format!(" and {} more", done.kept.len() - 10) } else { String::new() };
        out += &format!("\nunchanged, because somebody has worked on them or needs them: {}{more}", names.join(", "));
    }
    out + "\n"
}

#[cfg(test)]
mod tests {
    use super::{moment, records};

    /// IM-02
    #[test]
    fn dates_of_other_trackers() {
        for (text, wanted) in [
            ("2026-12-30", "2026-12-30T00:00:00Z"),
            ("2026-12-30T08:05:09Z", "2026-12-30T08:05:09Z"),
            ("2026-12-30T08:05:09.123Z", "2026-12-30T08:05:09Z"),
            ("2026-12-30 08:05", "2026-12-30T08:05:00Z"),
            ("2026-12-30T08:05:09+02:00", "2026-12-30T06:05:09Z"),
            ("2026-12-30T23:05:09.5-0130", "2026-12-31T00:35:09Z"),
            ("Wed Dec 30 2026 08:05:09 GMT+0100 (Central European Standard Time)", "2026-12-30T07:05:09Z"),
        ] {
            assert_eq!(moment(text).map(|at| at.to_string()).as_deref(), Some(wanted), "{text}");
        }
        for text in ["30.12.2026", "12/30/2026", "2026-02-30", "soon", "ä2026-12-30", "2026-12-30T08:05:09+x"] {
            assert_eq!(moment(text), None, "{text}");
        }
    }

    /// IM-02
    #[test]
    fn tables_as_spreadsheets_write_them() {
        let read = |text: &str| records(text).ok().unwrap();
        assert_eq!(read("\u{feff}a,b\r\n\"x, \"\"y\"\"\nz\",\r\n\r\n1,2"), [vec!["a", "b"], vec!["x, \"y\"\nz", ""], vec!["1", "2"]]);
        assert_eq!(read("a;b\n1,5;2\n"), [["a", "b"], ["1,5", "2"]]);
        assert!(records("a,b\n\"x,1\n").is_err_and(|exit| exit.reason.contains("line 2")));
    }
}
