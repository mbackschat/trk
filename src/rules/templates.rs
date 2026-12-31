//! Reusable forms for new issues, `docs/specs/creation.md#templates`.
//!
//! A template is only read when an issue is created. The issue holds the result, so a later change of the template cannot touch an answer.
use super::{
    Context, Decision, Description, Edit, Issue, LabelMode, Rule, Stop, Tracker, View,
    bulk::{Row, draft, identifier},
    decide, find, people, refuse, state,
    work::Work,
};
use crate::storage::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub(super) const CHILDREN: usize = 20;
/// What a template can ask for besides a label group.
const PROPERTIES: [&str; 7] = ["priority", "estimate", "due", "milestone", "lead", "assignee", "description"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    /// Counts the definitions with this name.
    #[serde(default)]
    pub version: u64,
    /// Fields as in a row of `trk create-many`.
    #[serde(default, skip_serializing_if = "Row::is_empty")]
    pub issue: Row,
    /// Label groups and properties that need a value.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub require: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub questions: Vec<Asked>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sub_issues: Vec<Row>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    pub name: String,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub required: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Text,
    Choice,
    Checkbox,
    Date,
}

/// Which template an issue came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    pub name: String,
    pub version: u64,
}

/// A template with the answers of whoever creates the issue.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Form {
    pub name: String,
    pub answers: Vec<(String, String)>,
}

impl Template {
    pub fn title(&self) -> &str {
        self.issue.text("title")
    }
}

impl Asked {
    /// The stored form of an answer.
    fn read(&self, text: &str) -> std::result::Result<String, String> {
        let (name, text) = (&self.name, text.trim());
        match self.kind {
            Kind::Text => Ok(text.into()),
            Kind::Choice => {
                let chosen = self.options.iter().find(|option| option.to_lowercase() == text.to_lowercase());
                chosen.cloned().ok_or_else(|| format!("{name:?} is one of {}, not {text:?}", self.options.join(", ")))
            }
            Kind::Checkbox => match text.to_lowercase().as_str() {
                "yes" | "true" => Ok("yes".into()),
                "no" | "false" => Ok("no".into()),
                _ => Err(format!("{name:?} is yes or no, not {text:?}")),
            },
            Kind::Date => match super::planning::date(text) {
                Ok(_) => Ok(text.into()),
                Err(_) => Err(format!("{name:?} is a date like 2026-12-31, not {text:?}")),
            },
        }
    }

    /// What to write, for whoever has to answer.
    pub fn wanted(&self) -> String {
        match self.kind {
            Kind::Text => "text".into(),
            Kind::Choice => self.options.join(", "),
            Kind::Checkbox => "yes or no".into(),
            Kind::Date => "date".into(),
        }
    }
}

impl Tracker {
    pub fn templates(&self) -> impl Iterator<Item = (&String, &Template)> {
        self.policy.iter().flat_map(|policy| policy.templates.iter())
    }

    pub fn template(&self, wanted: &str) -> std::result::Result<(String, Template), String> {
        let names: Vec<_> = self.templates().map(|(name, _)| name.clone()).collect();
        let name = find("template", wanted, names.iter())?;
        let found = self.templates().find(|(known, _)| **known == name).map(|(_, template)| template.clone());
        Ok((name, found.expect("listed above")))
    }

    /// What has to be chosen for a required name, or nothing if there is no such group or property.
    pub fn required(&self, wanted: &str) -> Option<String> {
        if let Some(property) = PROPERTIES.iter().find(|p| p.eq_ignore_ascii_case(wanted)) {
            return Some(match *property {
                "priority" => "give a priority: urgent, high, medium or low".into(),
                "estimate" => format!("give an estimate: {}", self.planning.choices()),
                "due" => "give the due day, like 2026-12-31".into(),
                "milestone" => {
                    let open: Vec<_> = self.milestones.iter().filter(|m| m.closed.is_none() && m.is_listed()).map(|m| m.name()).collect();
                    format!("give a milestone: {}", if open.is_empty() { "none is open".into() } else { open.join(", ") })
                }
                "lead" => "name who answers for it as lead, or me".into(),
                "assignee" => "give an assignee, or me".into(),
                _ => "give a description".into(),
            });
        }
        let (name, group) = self.group(wanted)?;
        let choices = group.labels.iter().filter(|label| self.assignable(label).is_ok()).map(|label| self.label_name(label)).collect::<Vec<_>>();
        let how = if group.mode == LabelMode::Single { "one label" } else { "one or more labels" };
        Some(format!("choose {how} of {}: {}", self.label_name(name), choices.join(", ")))
    }

    fn has(&self, edit: &Edit, wanted: &str) -> bool {
        let given = |text: &Option<String>| text.as_ref().is_some_and(|text| !text.eq_ignore_ascii_case("none"));
        match wanted.to_lowercase().as_str() {
            "priority" => edit.priority.is_some_and(|priority| priority > 0),
            "estimate" => given(&edit.estimate),
            "due" => given(&edit.due),
            "milestone" => edit.milestone.as_ref().is_some_and(Option::is_some),
            "lead" => edit.lead.as_ref().is_some_and(Option::is_some),
            "assignee" => edit.assignee.as_ref().is_some_and(Option::is_some),
            "description" => edit.description.as_ref().is_some_and(|d| !d.text.trim().is_empty()),
            _ => self.group(wanted).is_some_and(|(_, g)| edit.add_labels.iter().filter_map(|l| self.label(l).ok()).any(|l| g.labels.contains(&l))),
        }
    }
}

/// What a template adds to an issue once it exists.
pub(super) struct Filled {
    origin: Origin,
    children: Vec<Edit>,
}

/// Lays what was given over the template, and names everything that is missing or wrong at once.
pub(super) fn fill(work: &mut Work, edit: &mut Edit, faults: &mut Vec<String>) -> Rule<Option<Filled>> {
    let Some(form) = edit.template.take() else { return Ok(None) };
    let (name, template) = match work.tracker.template(&form.name) {
        Ok(found) => found,
        Err(why) => {
            faults.push(why);
            return Ok(None);
        }
    };
    let broken = |why: String| format!("template {name}: {why}");
    let (base, wrong) = draft(work, &template.issue.titled())?;
    faults.extend(wrong.into_iter().map(broken));
    overlay(&work.tracker, edit, base);
    for wanted in &template.require {
        if !work.tracker.has(edit, wanted) {
            faults.push(work.tracker.required(wanted).unwrap_or_else(|| broken(format!("there is no label group {wanted:?} any more"))));
        }
    }
    let answers = answered(&template, &form, faults);
    if !answers.is_empty() {
        let own = edit.description.take().map(|d| d.text).filter(|text| !text.is_empty());
        edit.description = Some(Description { text: own.into_iter().chain(answers).collect::<Vec<_>>().join("\n\n"), read: String::new() });
    }
    let mut children = Vec::new();
    for row in &template.sub_issues {
        let (child, wrong) = draft(work, row)?;
        faults.extend(wrong.into_iter().map(broken));
        children.push(child);
    }
    Ok(Some(Filled { origin: Origin { name, version: template.version }, children }))
}

/// Lists are joined, and an empty one leaves out those of the template. For everything else the given value counts, also when it is none.
fn overlay(tracker: &Tracker, edit: &mut Edit, base: Edit) {
    if edit.replace_labels.take().is_none() {
        let given: super::labels::Names = edit.add_labels.iter().filter_map(|label| tracker.label(label).ok()).collect();
        let decided = |label: &String| {
            let key = tracker.label(label).ok();
            tracker.groups().any(|(_, g)| g.mode == LabelMode::Single && key.as_ref().is_some_and(|k| g.labels.contains(k)) && !g.labels.is_disjoint(&given))
        };
        edit.add_labels.extend(base.add_labels.into_iter().filter(|label| !decided(label)));
    }
    if edit.criteria.take().is_none() {
        let own = std::mem::take(&mut edit.add_criteria);
        edit.add_criteria = base.add_criteria;
        let more: Vec<_> = own.into_iter().filter(|text| !edit.add_criteria.contains(text)).collect();
        edit.add_criteria.extend(more);
    }
    edit.links.extend(base.links);
    edit.description = edit.description.take().or(base.description);
    edit.state = edit.state.take().or(base.state);
    edit.priority = edit.priority.or(base.priority);
    edit.estimate = edit.estimate.take().or(base.estimate);
    edit.assignee = edit.assignee.take().or(base.assignee);
    edit.lead = edit.lead.take().or(base.lead);
    edit.milestone = edit.milestone.take().or(base.milestone);
}

/// The answers as sections, in the order of the template.
fn answered(template: &Template, form: &Form, faults: &mut Vec<String>) -> Vec<String> {
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    for (i, (name, _)) in form.answers.iter().enumerate() {
        if !template.questions.iter().any(|q| same(&q.name, name)) {
            let known = template.questions.iter().map(|q| q.name.as_str()).collect::<Vec<_>>().join(", ");
            faults.push(format!("the template does not ask for {name:?}. Valid: {}", if known.is_empty() { "none" } else { &known }));
        } else if form.answers[..i].iter().any(|(earlier, _)| same(earlier, name)) {
            faults.push(format!("{name:?} is answered twice"));
        }
    }
    let mut sections = Vec::new();
    for question in &template.questions {
        let answer = form.answers.iter().find(|(name, text)| same(name, &question.name) && !text.trim().is_empty());
        match answer.map(|(_, text)| question.read(text)) {
            Some(Ok(text)) => sections.push(format!("## {}\n\n{text}", question.name)),
            Some(Err(why)) => faults.push(why),
            None if question.required => faults.push(format!("answer {:?}: {}", question.name, question.wanted())),
            None => {}
        }
    }
    sections
}

/// For a single new issue. A plan finds the faults of its own values while it is read.
pub(super) fn fill_one(work: &mut Work, edit: &mut Edit) -> Rule<Option<Filled>> {
    let Some(form) = edit.template.clone() else { return Ok(None) };
    let mut faults = Vec::new();
    let tracker = &work.tracker;
    for label in &edit.add_labels {
        faults.extend(tracker.leaf(label).and_then(|()| tracker.label(label)).and_then(|key| tracker.assignable(&key)).err());
    }
    let mut wrong = |checked: Rule<()>| match checked {
        Err(Stop::Refused(why)) => {
            faults.push(why.reason);
            Ok(())
        }
        other => other,
    };
    if let Some(estimate) = &edit.estimate {
        wrong(tracker.planning.estimate(estimate).map(|_| ()))?;
    }
    if let Some(due) = &edit.due {
        wrong(super::planning::date(due).map(|_| ()))?;
    }
    if let Some(Some(milestone)) = &edit.milestone {
        faults.extend(super::milestone_number(tracker, milestone).err());
    }
    if let Some(name) = &edit.state {
        faults.extend(super::state_key(tracker, name).err());
    }
    for member in [&edit.assignee, &edit.lead].into_iter().flatten().flatten().filter(|name| **name != work.context.member) {
        faults.extend(find("member", member, tracker.members.iter()).err());
    }
    let filled = fill(work, edit, &mut faults)?;
    if faults.is_empty() { Ok(filled) } else { refuse(format!("no issue created from template {}\n{}", form.name, faults.join("\n"))) }
}

/// The sub-issues are ordinary issues. They wait in Backlog if their parent does.
pub(super) fn complete(work: &mut Work, number: u64, filled: Option<Filled>) -> Rule<()> {
    let Some(Filled { origin, children }) = filled else { return Ok(()) };
    work.issue(number)?.template = Some(origin);
    sub_issues(work, number, children)
}

pub(super) fn sub_issues(work: &mut Work, number: u64, children: Vec<Edit>) -> Rule<()> {
    let issue = work.issue(number)?;
    let (id, first) = (issue.id.clone(), issue.state.clone());
    let waits = work.tracker.is_unplanned(&first);
    for (position, mut edit) in children.into_iter().enumerate() {
        let child = work.add(Issue { id: identifier(&id, position), state: if waits { first.clone() } else { state::BACKLOG.into() }, ..Issue::default() })?;
        edit.parent = Some(Some(number));
        edit.state = edit.state.filter(|_| !waits);
        people::apply(work, child, &edit)?;
        people::inherit(work, child, &edit)?;
        super::states::arrive(work, child, None)?;
    }
    Ok(())
}

/// Stores a definition under a name, or removes it.
pub fn define_template(view: &dyn View, context: &Context, name: &str, definition: Option<&Template>) -> Result<Decision<Tracker>> {
    decide(view, context, |work| {
        if work.tracker.policy.is_none() {
            return refuse("templates need format 3. Preview the conversion with trk upgrade");
        }
        let known = work.tracker.template(name).ok();
        let key = known.as_ref().map_or_else(|| name.trim().to_owned(), |(key, _)| key.clone());
        let Some(definition) = definition else {
            work.tracker.policy.as_mut().expect("checked above").templates.remove(&key);
            return Ok(work.tracker.clone());
        };
        if key.is_empty() || key.len() > 64 || key.contains(|c: char| c.is_whitespace() || c.is_control()) {
            return refuse("name a template with one word");
        }
        let faults = definition.faults(work)?;
        if !faults.is_empty() {
            return refuse(format!("template {key} is not stored\n{}", faults.join("\n")));
        }
        let version = known.as_ref().map_or(0, |(_, template)| template.version);
        let next = Template { version, ..definition.clone() };
        if known.is_none_or(|(_, template)| template != next) {
            work.tracker.policy.as_mut().expect("checked above").templates.insert(key, Template { version: version + 1, ..next });
        }
        Ok(work.tracker.clone())
    })
}

impl Template {
    pub fn read(text: &str) -> std::result::Result<Self, String> {
        let example = r#"Expected {"issue":{"labels":["Bug"]},"require":["priority"],"questions":[{"name":"Steps","required":true}]}"#;
        serde_json::from_str::<super::input::Object<Self>>(text).map(|read| read.0).map_err(|e| format!("template not stored. {e}. {example}"))
    }

    fn faults(&self, work: &mut Work) -> Rule<Vec<String>> {
        let mut faults = Vec::new();
        // They belong to one certain issue, or to the plan around it.
        let foreign = |row: &Row, own: &[&str]| -> Vec<String> {
            let fields = ["ref", "title", "parent", "blocked_by", "related", "due", "template", "answers"];
            fields.iter().filter(|f| row.has(f) && !own.contains(f)).map(|field| format!("leave out {field:?}")).collect()
        };
        let rows =
            [(self.issue.titled(), foreign(&self.issue, &[]))].into_iter().chain(self.sub_issues.iter().map(|row| (row.clone(), foreign(row, &["title"]))));
        for (row, wrong) in rows.collect::<Vec<_>>() {
            faults.extend(wrong);
            let (edit, wrong) = draft(work, &row)?;
            faults.extend(wrong);
            let state = edit.state.and_then(|name| super::state_key(&work.tracker, &name).ok());
            if state.as_ref().and_then(|key| work.tracker.state(key)).is_some_and(|s| s.category.closed() || s.key == state::IN_PROGRESS) {
                faults.push("new issues start in a state that waits for work".into());
            }
        }
        if self.sub_issues.len() > CHILDREN {
            faults.push(format!("a template has at most {CHILDREN} sub-issues"));
        }
        for wanted in &self.require {
            if work.tracker.required(wanted).is_none() {
                let groups = work.tracker.groups().map(|(name, _)| work.tracker.label_name(name).to_owned());
                let valid = groups.chain(PROPERTIES.map(str::to_owned)).collect::<Vec<_>>().join(", ");
                faults.push(format!("require does not know {wanted:?}. Valid: {valid}"));
            }
        }
        let mut names = BTreeSet::new();
        for question in &self.questions {
            let name = question.name.trim();
            if name.is_empty() || name.contains(|c: char| c == '=' || c.is_control()) || !names.insert(name.to_lowercase()) {
                faults.push(format!("question {name:?} needs a name of its own on one line, without ="));
            }
            if (question.kind == Kind::Choice) != (question.options.len() > 1) {
                faults.push(format!("question {name:?}: a choice has two or more options, and nothing else has any"));
            }
        }
        Ok(faults)
    }
}
