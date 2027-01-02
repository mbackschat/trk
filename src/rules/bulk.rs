//! Independent issues created together, including requests repeated from another clone (BC-01 to BC-09).

mod creation;
mod edits;

use super::{Category, Description, Edit, Reply, Rule, Stop, Voice, find, milestone_number, people, state_key, work::Work};
pub use creation::{Created, Plan, create_many};
pub(super) use creation::{draft, identifier};
pub use edits::{Changed, Edits, Finished, Handovers, set_many};
use edits::{NO_CHANGE, handovers, name_of};
use serde::{Deserialize, Serialize, de};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub const MAX: usize = 50;

// Keep wrong field types until the whole plan can be diagnosed. Value by itself would silently discard duplicate fields.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row(BTreeMap<String, Value>);

impl Row {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn of(fields: serde_json::Map<String, Value>) -> Self {
        Self(fields.into_iter().collect())
    }

    pub(super) fn text(&self, field: &str) -> &str {
        self.0.get(field).and_then(Value::as_str).unwrap_or_default()
    }

    pub(super) fn has(&self, field: &str) -> bool {
        self.0.contains_key(field)
    }

    /// A template has no title of its own, but every issue needs one.
    pub(super) fn titled(&self) -> Self {
        let mut row = self.clone();
        row.0.insert("title".into(), "title".into());
        row
    }

    fn form(&self, faults: &mut Vec<String>) -> Option<super::Form> {
        let answers = match self.0.get("answers") {
            None => Vec::new(),
            Some(Value::Object(answers)) => answers.iter().map(|(name, v)| (name.clone(), v.as_str().map_or_else(|| v.to_string(), str::to_owned))).collect(),
            Some(_) => {
                faults.push("answers must be an object with the names of the questions".into());
                Vec::new()
            }
        };
        match self.0.get("template") {
            Some(Value::String(name)) => return Some(super::Form { name: name.clone(), answers }),
            Some(_) => faults.push("template must be a string".into()),
            None if self.has("answers") => faults.push("answers need a template".into()),
            None => {}
        }
        None
    }
}

impl<'de> Deserialize<'de> for Row {
    fn deserialize<D: de::Deserializer<'de>>(input: D) -> std::result::Result<Self, D::Error> {
        struct Object;
        impl<'de> de::Visitor<'de> for Object {
            type Value = Row;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an issue object")
            }
            fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> std::result::Result<Row, A::Error> {
                let mut fields = BTreeMap::new();
                while let Some((name, value)) = map.next_entry::<String, Value>()? {
                    if fields.insert(name.clone(), value).is_some() {
                        return Err(de::Error::custom(format!("duplicate field {name:?}")));
                    }
                }
                Ok(Row(fields))
            }
        }
        input.deserialize_map(Object)
    }
}

/// The field for a name of `trk set`, or of the other kind of row (CL-76). Only named, because `criteria` there replaces all points.
fn meant(key: &str, fields: &[&'static str]) -> Option<&'static str> {
    const SAME: &[&[&str]] = &[
        &["add_criteria", "criteria", "criterion", "add_criterion"],
        &["add_labels", "labels", "label", "add_label"],
        &["remove_labels", "not_label", "not_labels", "remove_label"],
        &["add_links", "links", "link", "add_link"],
        &["remove_links", "not_link", "not_links", "remove_link"],
        &["related", "relates"],
        &["not_related", "not_relates"],
    ];
    let key = key.trim_start_matches('-').replace('-', "_");
    let names = SAME.iter().find(|names| names.contains(&key.as_str())).copied().unwrap_or_default();
    fields.iter().copied().find(|field| *field == key || names.contains(field))
}

/// One answer to a row that was meant for another command, instead of one for each field that is unknown or missing (BE-10).
fn existing(rows: &[Row], nothing: &str, place: &str) -> std::result::Result<(), String> {
    let Some(row) = rows.iter().find(|row| row.has("id")) else { return Ok(()) };
    Err(if row.has("summary") {
        handovers(nothing)
    } else {
        format!(r#"{nothing}. "id" names an existing issue, which {place}: {{"request":"key","edits":[{{"id":17,"priority":"high"}}]}}. A new one has "ref""#)
    })
}

pub(super) fn hash(value: &impl Serialize) -> String {
    format!("{:x}", Sha256::digest(serde_json::to_vec(value).expect("plan has only JSON fields")))
}

fn valid_ref(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('@') && !name.contains(|c: char| c.is_whitespace() || c.is_control())
}

impl Row {
    fn local(&self) -> Option<&str> {
        self.0.get("ref").and_then(Value::as_str).filter(|s| valid_ref(s))
    }
}

struct Problems {
    /// A plan of new issues, whose rows can refer to each other. Otherwise edits of existing ones.
    creates: bool,
    /// Rows can name new issues as `@ref`.
    refs: bool,
    /// The names that new issues would get, which nobody else may read as those of real ones.
    provisional: BTreeMap<String, String>,
    causes: Vec<(String, Vec<String>)>,
    /// What a cause shows of an issue, by its position. A session has read only what was not cut off.
    shown: Vec<(usize, super::Correction)>,
    choices: BTreeMap<&'static str, (usize, String)>,
}

fn notice(parts: &[&str]) -> String {
    if parts.is_empty() { String::new() } else { format!("\n{}. Repeat with --all-errors", parts.join(", ")) }
}

impl Problems {
    fn new(creates: bool) -> Self {
        Self { creates, refs: creates, provisional: BTreeMap::new(), causes: Vec::new(), shown: Vec::new(), choices: BTreeMap::new() }
    }

    /// The same text with `@a` in place of the number that a new issue would get.
    fn by_ref(&self, text: &str) -> String {
        if self.provisional.is_empty() {
            return text.to_owned();
        }
        let part = |c: char| c.is_alphanumeric() || c == '-';
        let words = text.split_inclusive(|c| !part(c)).map(|piece| {
            let word = piece.trim_end_matches(|c| !part(c));
            self.provisional.get(word).map_or_else(|| piece.to_owned(), |name| name.clone() + &piece[word.len()..])
        });
        words.collect()
    }

    fn rows(&self) -> usize {
        self.causes.iter().map(|(_, rows)| rows.len()).sum()
    }

    fn add(&mut self, row: &str, reason: impl Into<String>) {
        let reason = reason.into();
        if let Some((_, rows)) = self.causes.iter_mut().find(|(text, _)| text == &reason) {
            if !rows.iter().any(|name| name == row) {
                rows.push(row.into());
            }
        } else {
            self.causes.push((reason, vec![row.into()]));
        }
    }

    /// What applying an entry has met. It names new issues by numbers that nobody has yet, while a text to be read stays as it is.
    fn correct(&mut self, row: &str, refusal: super::Refusal) {
        let reason = if refusal.shown.is_empty() { self.by_ref(&refusal.reason) } else { refusal.reason };
        self.add(row, reason);
        self.shown.extend(refusal.shown.into_iter().map(|correction| (self.causes.len(), correction)));
    }

    fn cycle(&mut self, kind: &str, path: &[u64], entries: &BTreeMap<u64, (String, Edit)>) {
        self.add(kind, path.iter().map(|n| entries[n].0.as_str()).collect::<Vec<_>>().join(" → "));
    }

    fn result(self, all: bool) -> Rule<()> {
        if self.causes.is_empty() {
            return Ok(());
        }
        let entries: Vec<_> = self.causes.iter().flat_map(|(text, rows)| rows.iter().map(move |row| (row.clone(), text.clone()))).collect();
        // BC-02/BU-33. Include the CLI prefix and newline in the byte budget. Never split a cause or its refs.
        const LIMIT: usize = 2_048 - "error: \n".len();
        let mut reason = String::from(if self.creates { "no issues created" } else { NO_CHANGE });
        let mut ends = vec![reason.len()];
        for (text, rows) in &self.causes {
            let line = format!("\n{}: {text}", rows.join(", "));
            // The first one comes whole, because it can be a text that the caller has to read before anything else.
            if !all && ends.len() > 1 && reason.len() + line.len() > LIMIT {
                break;
            }
            reason += &line;
            ends.push(reason.len());
        }
        let choices = self
            .choices
            .into_iter()
            .map(|(kind, (first, values))| {
                (first, if kind == "field" { format!("\nValid fields: {values}") } else { format!("\nValid {kind} values: {values}") })
            })
            .collect::<Vec<_>>();
        for (shown, &end) in ends.iter().enumerate().rev() {
            reason.truncate(end);
            let more = self.causes.len() - shown;
            let omitted = match more {
                0 => String::new(),
                1 => "1 more cause".into(),
                n => format!("{n} more causes"),
            };
            let mut notices = Vec::new();
            if more != 0 {
                notices.push(omitted.as_str());
            }
            for (first, line) in &choices {
                if *first <= shown {
                    reason += line;
                }
            }
            if !all && reason.len() + notice(&notices).len() > LIMIT && reason.len() > end {
                reason.truncate(end);
                notices.push("valid choices omitted");
            }
            let suffix = notice(&notices);
            if all || shown <= 1 || reason.len() + suffix.len() <= LIMIT {
                reason += &suffix;
                let shown = self.shown.into_iter().filter(|(cause, _)| *cause <= shown).map(|(_, correction)| correction).collect();
                return Err(Stop::Refused(super::Refusal { reason, shown, entries }));
            }
        }
        unreachable!("the omission notice alone always fits")
    }
}

struct Fields<'a> {
    row: &'a Row,
    name: String,
    problems: &'a mut Problems,
}

impl Fields<'_> {
    fn error(&mut self, reason: impl Into<String>) {
        self.problems.add(&self.name, reason);
    }

    fn unknown(&mut self, kind: &'static str, name: &str, valid: impl Iterator<Item = String>) {
        self.error(format!("unknown {kind} {name:?}"));
        let first = self.problems.causes.len();
        self.problems.choices.entry(kind).or_insert_with(|| {
            let names = valid.collect::<Vec<_>>().join(", ");
            (first, if names.is_empty() { "none yet".into() } else { names })
        });
    }

    fn text(&mut self, field: &str) -> Option<String> {
        match self.row.0.get(field)? {
            Value::String(s) => Some(s.clone()),
            val if matches!(field, "priority" | "parent" | "milestone" | "estimate" | "before" | "after") && val.is_u64() => Some(val.to_string()),
            _ => {
                self.error(format!("{field} must be a string"));
                None
            }
        }
    }

    fn list(&mut self, field: &str) -> Vec<String> {
        let Some(value) = self.row.0.get(field) else { return vec![] };
        let Some(list) = value.as_array() else {
            self.error(format!("{field} must be an array"));
            return vec![];
        };
        let mut items = Vec::new();
        for v in list {
            match v {
                Value::String(s) => items.push(s.clone()),
                val if matches!(field, "blocked_by" | "not_blocked_by" | "related" | "not_related") && val.is_u64() => items.push(val.to_string()),
                _ => self.error(format!("invalid entry in {field}")),
            }
        }
        items
    }

    fn target(&mut self, work: &mut Work, locals: &BTreeMap<&str, u64>, field: &str, wanted: &str) -> Rule<Option<u64>> {
        let text = wanted.trim();
        if let Some(local) = text.strip_prefix('@') {
            if let Some(n) = locals.get(local) {
                return Ok(Some(*n));
            }
        } else {
            let (key, digits) = text.rsplit_once('-').unwrap_or((&work.tracker.key, text));
            if key.eq_ignore_ascii_case(&work.tracker.key)
                && let Ok(n) = digits.parse::<u64>()
                && (1..super::HIGHEST).contains(&n)
            {
                // Local numbers cannot be used to guess the allocation at this revision.
                if !locals.values().any(|id| *id == n) && work.view.record(&format!("issues/{n}"))?.is_some() {
                    work.issue(n)?;
                    return Ok(Some(n));
                }
                let hint = if self.problems.refs { ". Use @ref for a new issue" } else { "" };
                self.error(format!("unknown {field} {}{hint}", work.name(n)));
                return Ok(None);
            }
        }
        let hint = if self.problems.refs { "@ref or an existing issue" } else { "an existing issue" };
        self.error(format!("unknown {field} {wanted:?}. Use {hint}"));
        Ok(None)
    }

    fn criteria(&mut self, field: &str) -> Vec<String> {
        let criteria = self.list(field);
        if criteria.iter().any(|text| text.trim().is_empty()) {
            self.error("give each criterion a text");
        }
        if let Some((a, b)) = people::duplicate(criteria.iter().map(String::as_str)) {
            self.error(format!("same criterion at {a} and {b}. Use distinct texts"));
        }
        criteria
    }

    /// Checked here too, so that one reply names every wrong value of a plan.
    fn planned(&mut self, work: &Work, field: &str) -> Option<String> {
        let text = self.text(field)?;
        let wrong = match field {
            "due" => super::planning::date(&text).err(),
            _ => work.tracker.planning.estimate(&text).err(),
        };
        if let Some(super::Stop::Refused(why)) = wrong {
            self.error(why.reason);
            return None;
        }
        Some(text)
    }

    fn priority(&mut self) -> Option<u8> {
        self.text("priority").and_then(|p| match people::priority(&p) {
            Ok(n) => Some(n),
            Err(_) => {
                self.error("priority must be urgent, high, medium, low or none");
                None
            }
        })
    }

    /// Labels that exist and can be assigned. Two of one group are refused here only for a new issue, which has no others.
    fn labels(&mut self, field: &str, work: &Work) -> Vec<String> {
        let add_labels = self.list(field);
        let mut choices = BTreeSet::new();
        for label in &add_labels {
            if let Err(why) = work.tracker.leaf(label) {
                self.error(why);
                continue;
            }
            match (work.tracker.label(label), work.tracker.retired(label)) {
                (Ok(label), _) => {
                    // For an existing issue it depends on what it has.
                    if field == "labels"
                        && let Err(why) = work.tracker.assignable(&label)
                    {
                        self.error(why);
                    }
                    choices.insert(label);
                }
                (Err(_), Some(why)) => self.error(why),
                (Err(_), None) => self.unknown("label", label, work.tracker.shown_labels()),
            }
        }
        if field == "labels" {
            for why in work.tracker.choice_problems(&choices) {
                self.error(why);
            }
        }
        add_labels
    }

    fn member(&mut self, field: &str, work: &Work) -> Option<Option<String>> {
        let name = self.text(field)?;
        let member = match name.to_lowercase().as_str() {
            "none" => None,
            "me" => Some(work.context.member.clone()),
            _ => Some(name),
        };
        if let Some(name) = &member
            && name.to_lowercase() != work.context.member.to_lowercase()
            && find("member", name, work.tracker.members.iter()).is_err()
        {
            self.unknown("member", name, work.tracker.members.iter().cloned());
        }
        Some(member)
    }

    fn milestone(&mut self, work: &Work) -> Option<Option<String>> {
        let milestone = self.text("milestone").map(|m| Some(m).filter(|m| !m.eq_ignore_ascii_case("none")));
        if let Some(Some(m)) = &milestone {
            match milestone_number(&work.tracker, m) {
                Err(_) => {
                    self.unknown("milestone", m, work.tracker.milestones.iter().filter(|m| m.closed.is_none()).map(|m| format!("{} {}", m.name(), m.title)))
                }
                Ok(n) if work.tracker.milestone(n).is_some_and(|m| m.closed.is_some()) => self.error(format!("M{n} is closed")),
                _ => {}
            }
        }
        milestone
    }

    fn sprint(&mut self, work: &Work) -> Option<Option<String>> {
        let sprint = self.text("sprint").map(|name| Some(name).filter(|name| !name.eq_ignore_ascii_case("none")));
        if let Some(Err(why)) = sprint.as_ref().and_then(|name| name.as_deref()).map(|name| work.tracker.find_sprint(name, work.context.now)) {
            self.error(why);
        }
        sprint
    }

    fn project(&mut self, work: &Work) -> Option<Option<String>> {
        let project = self.text("project").map(|name| Some(name).filter(|name| !name.eq_ignore_ascii_case("none")));
        if let Some(Err(why)) = project.as_ref().and_then(|name| name.as_deref()).map(|name| work.tracker.find_project(name)) {
            self.error(why);
        }
        project
    }

    fn read(&mut self, work: &mut Work, locals: &BTreeMap<&str, u64>) -> Rule<(Edit, bool)> {
        const FIELDS: &[&str] = &[
            "ref",
            "title",
            "description",
            "criteria",
            "state",
            "priority",
            "estimate",
            "due",
            "labels",
            "milestone",
            "project",
            "sprint",
            "assignee",
            "lead",
            "parent",
            "blocked_by",
            "related",
            "links",
            "template",
            "answers",
        ];
        for key in self.row.0.keys().filter(|key| !FIELDS.contains(&key.as_str())) {
            match meant(key, FIELDS) {
                Some(name) => self.error(format!("unknown field {key:?}. Use {name}")),
                None => self.unknown("field", key, FIELDS.iter().map(|name| (*name).to_owned())),
            }
        }
        let title = self.text("title").unwrap_or_default();
        if title.trim().is_empty() {
            self.error("give a nonempty title");
        }
        let description = self.text("description").map(|text| Description { text: text.trim_end().into(), read: String::new() });
        let criteria = self.criteria("criteria");
        let priority = self.priority();
        // BC-09. Only a genuinely omitted state defaults to open. An invalid state cannot establish a dependency loop.
        let mut open = !self.row.0.contains_key("state");
        let state = self.text("state");
        if let Some(s) = &state {
            match state_key(&work.tracker, s) {
                Err(_) => self.unknown("state", s, work.tracker.states.iter().filter(|s| s.category != Category::Duplicate).map(|s| s.name.clone())),
                Ok(key) if work.tracker.state(&key).is_some_and(|s| s.category == Category::Duplicate) => {
                    self.error("create the issue first, then set --duplicate-of")
                }
                Ok(key) => open = work.tracker.state(&key).is_some_and(|s| !s.category.closed()),
            }
        }
        let (assignee, lead) = (self.member("assignee", work), self.member("lead", work));
        let add_labels = self.labels("labels", work);
        let (milestone, project) = (self.milestone(work), self.project(work));
        let sprint = self.sprint(work);
        let parent = match self.text("parent") {
            Some(s) if s != "none" => self.target(work, locals, "parent", &s)?.map(Some),
            _ => None,
        };
        let mut edit = Edit {
            links: self.links("links"),
            title: Some(title),
            description,
            add_criteria: criteria,
            priority,
            estimate: self.planned(work, "estimate"),
            due: self.planned(work, "due"),
            state,
            assignee,
            lead,
            add_labels,
            milestone,
            project,
            sprint,
            parent,
            ..Edit::default()
        };
        let mut faults = Vec::new();
        edit.template = self.row.form(&mut faults);
        faults.into_iter().for_each(|why| self.error(why));
        // An empty list says that nothing is wanted, also not from the template.
        let nothing = |field: &str| self.row.0.get(field).is_some_and(|list| list.as_array().is_some_and(Vec::is_empty));
        if edit.template.is_some() {
            edit.replace_labels = nothing("labels").then(Vec::new);
            edit.criteria = nothing("criteria").then(Vec::new);
        }
        for wanted in self.list("blocked_by") {
            edit.blocked_by.extend(self.target(work, locals, "blocked_by", &wanted)?);
        }
        (edit.relates, edit.names) = self.relations(work, locals, "related")?;
        // A wrong name has been reported already.
        if let Ok(Some(named)) = super::naming::resolve(&work.tracker, &edit) {
            edit = named.edit;
        }
        Ok((edit, open))
    }
}

impl Fields<'_> {
    fn existing(&mut self, work: &mut Work, locals: &BTreeMap<&str, u64>, field: &str) -> Rule<Vec<u64>> {
        let mut found = Vec::new();
        for wanted in self.list(field) {
            found.extend(self.target(work, locals, field, &wanted)?);
        }
        Ok(found)
    }

    /// Plain ones, and those with a name of the project as in `implements=@api`.
    fn relations(&mut self, work: &mut Work, locals: &BTreeMap<&str, u64>, field: &str) -> Rule<super::Relates> {
        let (mut plain, mut named) = (Vec::new(), Vec::new());
        for wanted in self.list(field) {
            let (word, wanted) = wanted.split_once('=').map_or((None, wanted.as_str()), |(word, id)| (Some(word.trim()), id));
            if let Some(Err(why)) = word.map(|word| work.tracker.relation(word)) {
                self.error(why);
            }
            let Some(n) = self.target(work, locals, field, wanted)? else { continue };
            match word {
                Some(word) => named.push((word.to_owned(), n)),
                None => plain.push(n),
            }
        }
        Ok((plain, named))
    }

    fn change(&mut self, work: &mut Work, locals: &BTreeMap<&str, u64>, number: u64, edits: &Edits) -> Rule<Edit> {
        const FIELDS: [&str; 31] = [
            "id",
            "title",
            "description",
            "answers",
            "assignee",
            "despite",
            "add_criteria",
            "met",
            "add_labels",
            "remove_labels",
            "add_links",
            "remove_links",
            "priority",
            "estimate",
            "due",
            "milestone",
            "project",
            "sprint",
            "lead",
            "blocked_by",
            "not_blocked_by",
            "related",
            "not_related",
            "state",
            "duplicate_of",
            "snooze",
            "comment",
            "before",
            "after",
            "within",
            "was",
        ];
        for key in self.row.0.keys().filter(|key| !FIELDS.contains(&key.as_str())) {
            match meant(key, &FIELDS) {
                // `trk set --labels` replaces them all, and nothing here does.
                Some(name) if matches!(key.as_str(), "criteria" | "labels" | "links") => {
                    self.error(format!("unknown field {key:?}. Use {name}, which keeps the others"));
                }
                Some(name) => self.error(format!("unknown field {key:?}. Use {name}")),
                None => self.unknown("field", key, FIELDS.iter().map(ToString::to_string)),
            }
        }
        if !self.row.0.keys().any(|key| key != "id" && key != "was") {
            self.error("give at least one change");
        }
        if self.row.has("despite") && !self.row.has("state") {
            self.error("despite needs the state that accepts it");
        }
        let decides = ["state", "duplicate_of", "assignee"].iter().any(|field| self.row.0.contains_key(*field));
        // In the clone of a person every claim made there counts as theirs, also one that an agent is working on.
        let own = |id: &String| work.context.agent.is_some() && edits.held.contains(id);
        let batch = work.batch_of(number)?;
        for holder in [Some(number), batch].into_iter().flatten().filter(|_| decides) {
            if let Some(member) = work.issue(holder)?.run().filter(|run| !own(&run.id)).map(|run| run.member.clone()) {
                let (name, whole) = (work.name(number), work.name(holder));
                let part = if holder == number { String::new() } else { format!(" as part of {whole}") };
                self.error(format!(
                    "{member} works on {name}{part}. That run itself changes the state with trk set {name}. To take it away: trk release {whole}"
                ));
            }
        }
        let original = self.row.0.get("duplicate_of").map(name_of);
        let met = self.met();
        let duplicate_of = original.map(|id| self.target(work, locals, "duplicate_of", &id)).transpose()?.flatten();
        self.expected(work, number)?;
        let (relates, names) = self.relations(work, locals, "related")?;
        let (not_relates, not_names) = self.relations(work, locals, "not_related")?;
        let place = self.place(work, locals)?;
        Ok(Edit {
            place,
            add_criteria: self.criteria("add_criteria"),
            priority: self.priority(),
            estimate: self.planned(work, "estimate"),
            due: self.planned(work, "due"),
            add_labels: self.labels("add_labels", work),
            remove_labels: self.labels("remove_labels", work),
            milestone: self.milestone(work),
            project: self.project(work),
            sprint: self.sprint(work),
            lead: self.member("lead", work),
            blocked_by: self.existing(work, locals, "blocked_by")?,
            not_blocked_by: self.existing(work, locals, "not_blocked_by")?,
            relates,
            not_relates,
            names,
            not_names,
            title: self.title(),
            description: self.description(number, edits),
            assignee: self.member("assignee", work),
            despite: self.text("despite"),
            links: self.links("add_links"),
            not_links: self.list("remove_links"),
            state: self.text("state"),
            duplicate_of,
            snooze: self.text("snooze"),
            comment: self.text("comment"),
            points: people::Points {
                met: super::Mark::own(&met),
                seen: self.read_points().or_else(|| edits.seen.get(&number).cloned()),
                ..people::Points::default()
            },
            confirm: super::Confirm { met: super::Mark::common(&met), ..super::Confirm::default() },
            held: edits.held.clone(),
            by_rule: edits.by_rule,
            ..Edit::default()
        })
    }

    fn place(&mut self, work: &mut Work, locals: &BTreeMap<&str, u64>) -> Rule<Option<super::Move>> {
        let given = [(super::Side::Before, "before"), (super::Side::After, "after")].map(|(side, field)| self.text(field).map(|text| (side, field, text)));
        let within = self.text("within");
        let (side, field, text) = match given {
            [Some(one), None] | [None, Some(one)] => one,
            [None, None] => {
                if within.is_some() {
                    self.error("within needs before or after");
                }
                return Ok(None);
            }
            _ => {
                self.error("give before or after, not both");
                return Ok(None);
            }
        };
        let within = match super::Within::read(within.as_deref()) {
            Ok(within) => within,
            Err(problem) => {
                self.error(problem);
                return Ok(None);
            }
        };
        let of = if text.trim().eq_ignore_ascii_case("all") { None } else { self.target(work, locals, field, &text)? };
        Ok(Some(super::Move { side, of, within, skip: BTreeSet::new() }))
    }

    fn met(&mut self) -> Vec<super::Mark> {
        let Some(given) = self.row.0.get("met") else { return Vec::new() };
        serde_json::from_value(given.clone()).unwrap_or_else(|_| {
            self.error("met must be a list of point numbers such as [1,2]");
            Vec::new()
        })
    }

    /// The points as a program has shown them, which `met` counts in.
    fn read_points(&mut self) -> Option<Vec<String>> {
        let given = self.row.0.get("was")?.get("criteria")?.clone();
        let points = serde_json::from_value(given).ok();
        if points.is_none() {
            self.error("criteria in was must be the list of texts");
        }
        points
    }

    /// Bound to the text that its author has read: in `was`, or else as this session was shown it.
    fn description(&mut self, number: u64, edits: &Edits) -> Option<Description> {
        let text = self.text("description")?.trim_end().to_owned();
        let read = self.row.0.get("was").and_then(|was| was["description"].as_str()).map(str::to_owned);
        Some(Description { text, read: read.or_else(|| edits.read.get(&number).cloned()).unwrap_or_default() })
    }

    /// Texts by the name of the question, as in `{"Q1": "EUR only"}`, or `{"Q1": {"confirm": 1}}` for one that an agent has recorded.
    fn answers(&mut self) -> Vec<(usize, Reply)> {
        let Some(given) = self.row.0.get("answers") else { return Vec::new() };
        let read = given.as_object().and_then(|answers| {
            let one = |(name, text): (&String, &Value)| Some((name.strip_prefix(['Q', 'q'])?.parse().ok()?, reply(text)?));
            answers.iter().map(one).collect::<Option<Vec<_>>>()
        });
        read.filter(|answers| !answers.is_empty()).unwrap_or_else(|| {
            self.error(r#"answers must name questions and their texts, such as {"Q1":"EUR only"} or {"Q1":{"text":"EUR only","told":true}}"#);
            Vec::new()
        })
    }

    fn title(&mut self) -> Option<String> {
        let title = self.row.0.get("title")?.as_str().map(str::trim).filter(|title| !title.is_empty()).map(str::to_owned);
        if title.is_none() {
            self.error("title must be a nonempty text");
        }
        title
    }

    fn links(&mut self, field: &str) -> Vec<super::Link> {
        let mut links = Vec::new();
        for text in self.list(field) {
            match super::Link::named(&text) {
                Ok(link) => links.push(link),
                Err(problem) => self.error(format!("{field}: {problem}")),
            }
        }
        links
    }

    /// `was` holds what the caller has read. A change made since then has to be looked at first (BE-02).
    fn expected(&mut self, work: &mut Work, number: u64) -> Rule<()> {
        let Some(was) = self.row.0.get("was") else { return Ok(()) };
        let Some(was) = was.as_object() else {
            self.error("was must be an object");
            return Ok(());
        };
        let issue = work.issue(number)?.clone();
        if was.contains_key("criteria") && !self.row.has("met") {
            self.error("criteria in was needs met");
        }
        // The text is compared where it is replaced, so that the refusal shows it once.
        if was.contains_key("description") && !self.row.has("description") {
            self.error("description in was needs a new description");
        }
        let before = self.problems.causes.len();
        // The revision comes last, because a value that has changed says more than that something has.
        let (last, first): (Vec<_>, Vec<_>) = was.iter().partition(|(field, _)| *field == "revision");
        for (field, value) in first.into_iter().chain(last).filter(|(field, _)| !["description", "criteria"].contains(&field.as_str())) {
            let wanted = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
            let Some((same, now)) = super::guard::compare(&work.tracker, &issue, field, &wanted, work.context.now) else {
                self.error(format!("unknown field {field:?} in was. Valid: {}", super::guard::FIELDS.join(", ")));
                continue;
            };
            if !same && field == "revision" {
                if self.problems.causes.len() > before {
                    break;
                }
                self.error(format!("it has changed since it was read. Look at it again, its revision is {now} now"));
            } else if !same {
                self.error(format!("{field} is {now} now, not {wanted}"));
            }
        }
        Ok(())
    }
}

/// What one entry says to a question: a text, or an object with `text`, `revise` and `told`, or with `confirm`.
fn reply(value: &Value) -> Option<Reply> {
    if let Some(text) = value.as_str() {
        return Some(Reply { text: text.into(), revise: None, voice: Voice::Own });
    }
    let fields = value.as_object()?;
    let version = |name: &str| fields.get(name).map(|n| n.as_u64().and_then(|n| usize::try_from(n).ok()).filter(|n| *n > 0));
    if let Some(version) = version("confirm") {
        let reply = Reply { text: String::new(), revise: Some(version?), voice: Voice::Confirm };
        return (fields.len() == 1).then_some(reply);
    }
    let known = fields.keys().all(|name| ["text", "revise", "told"].contains(&name.as_str()));
    let revise = version("revise").map_or(Some(None), |version| version.map(Some))?;
    let told = fields.get("told").map_or(Some(false), Value::as_bool)?;
    let text = fields.get("text")?.as_str().filter(|_| known)?;
    Some(Reply { text: text.into(), revise, voice: if told { Voice::Told } else { Voice::Own } })
}
