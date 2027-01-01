//! Choosing issues by words, by what they are connected with and by what they lack (CL-41, CL-42).
use super::{Exit, Session, milestone_filter, project_filter, sprint_filter};
use crate::rules::{self, Issue, Link, Tracker};
use clap::Args;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const PARTS: [&str; 10] = ["title", "description", "criteria", "comments", "notes", "questions", "links", "history", "files", "all"];
pub(super) const HAS: [&str; 24] = [
    "parent",
    "children",
    "open-children",
    "blockers",
    "blocks",
    "related",
    "duplicates",
    "label",
    "milestone",
    "project",
    "sprint",
    "assignee",
    "lead",
    "priority",
    "estimate",
    "due",
    "snooze",
    "description",
    "criteria",
    "links",
    "attachments",
    "questions",
    "comments",
    "open-discussion",
];
const NOT: [&str; 11] = ["text", "label", "state", "priority", "assignee", "lead", "milestone", "project", "sprint", "parent", "link"];

#[derive(Args)]
pub struct Filter {
    /// Words or "a phrase" in title or description, all of them, including Backlog. An ID, UUID or stored link finds its issue
    #[arg(value_name = "TEXT")]
    pub(super) text: Vec<String>,
    /// One of the texts is enough
    #[arg(long, requires = "text")]
    any: bool,
    /// Look here instead and show the passage: title, description, criteria, comments, notes, questions, links, history, files (changed), or all
    #[arg(long = "in", value_name = "PARTS", value_delimiter = ',', requires = "text", value_parser = PARTS, hide_possible_values = true)]
    within: Vec<String>,
    /// Leave these out, for example label=security. Also text, state, priority, assignee, lead, milestone, project, sprint, parent, link. Can be repeated
    #[arg(long, value_name = "FIELD=VALUE")]
    pub(super) not: Vec<String>,
    /// Only issues that have all of these, also by a name of the project: parent, children, open-children, blockers, blocks, related, duplicates, label, milestone, assignee, lead, priority, estimate, due, description, criteria, links, questions, comments
    #[arg(long, value_name = "WHAT", value_delimiter = ',')]
    has: Vec<String>,
    /// Only issues that have none of these
    #[arg(long, value_name = "WHAT", value_delimiter = ',')]
    no: Vec<String>,
    /// What this issue waits for
    #[arg(long, value_name = "ID")]
    blocks: Option<String>,
    /// What waits for this issue
    #[arg(long, value_name = "ID")]
    blocked_by: Option<String>,
    /// Related to this issue
    #[arg(long, value_name = "ID")]
    related: Option<String>,
    /// Everything below this issue, not only its direct sub-issues
    #[arg(long, value_name = "ID")]
    under: Option<String>,
}

/// The filter with every name resolved. A name that does not exist is an error, never an empty or a wider result.
pub(super) struct Chosen<'a> {
    filter: &'a Filter,
    tracker: &'a Tracker,
    not: Vec<Not>,
    graph: Option<Graph>,
    among: Vec<BTreeSet<u64>>,
}

enum Not {
    Text(String),
    Label(BTreeSet<String>),
    State(BTreeSet<String>),
    Priority(u8),
    Assignee(Option<String>),
    Lead(Option<String>),
    Milestone(Option<u64>),
    Project(Option<String>),
    Sprint(Option<u64>, rules::Time),
    Parent(Option<u64>),
    Link(String),
}

/// What an issue does not say itself, because the other end stores it.
#[derive(Default)]
struct Graph {
    parents: BTreeSet<u64>,
    open_parents: BTreeSet<u64>,
    open: BTreeSet<u64>,
    /// Open issues that an open issue waits for.
    blocking: BTreeSet<u64>,
    originals: BTreeSet<u64>,
}

impl Graph {
    fn new(all: &[Issue]) -> Self {
        let mut graph = Self { open: all.iter().filter(|i| i.is_open()).map(|i| i.number).collect(), ..Self::default() };
        for issue in all {
            graph.parents.extend(issue.parent);
            graph.originals.extend(issue.duplicate_of);
            if issue.is_open() {
                graph.open_parents.extend(issue.parent);
                graph.blocking.extend(&issue.blocked_by);
            }
        }
        graph
    }
}

impl Filter {
    /// For the cursor of a page, which stands for exactly these options.
    pub(super) fn key(&self) -> Value {
        json!([self.text, self.any, self.within, self.not, self.has, self.no, self.blocks, self.blocked_by, self.related, self.under])
    }

    pub(super) fn resolve<'a>(&'a self, s: &Session, tracker: &'a Tracker) -> Result<Chosen<'a>, Exit> {
        if self.text.iter().any(|t| t.trim().is_empty()) {
            return Err(Exit::usage("give a nonempty text"));
        }
        let related = [&self.blocks, &self.blocked_by, &self.related, &self.under].into_iter().any(Option::is_some);
        let all = if related || !self.has.is_empty() || !self.no.is_empty() { s.copy_all()? } else { Vec::new() };
        let mut among = Vec::new();
        let target = |id: &String| -> Result<&Issue, Exit> {
            let number = s.number(id)?;
            all.iter().find(|i| i.number == number).ok_or_else(|| format!("{} does not exist", tracker.name(number)).into())
        };
        let those = |fits: &dyn Fn(&Issue) -> bool| all.iter().filter(|i| fits(i)).map(|i| i.number).collect::<BTreeSet<_>>();
        if let Some(id) = &self.blocks {
            among.push(target(id)?.blocked_by.clone());
        }
        if let Some(id) = &self.blocked_by {
            let number = target(id)?.number;
            among.push(those(&|i| i.blocked_by.contains(&number)));
        }
        if let Some(id) = &self.related {
            if let Some((word, id)) = id.split_once('=') {
                let (relation, issue) = (tracker.relation(word)?, target(&id.trim().to_owned())?);
                among.push(those(&|i| i.has_relation(&relation, Some(issue.number))));
            } else {
                let issue = target(id)?;
                among.push(those(&|i| i.related.contains(&issue.number) || issue.related.contains(&i.number)));
            }
        }
        if let Some(id) = &self.under {
            let top = target(id)?.number;
            let parents: BTreeMap<u64, u64> = all.iter().filter_map(|i| Some((i.number, i.parent?))).collect();
            among.push(those(&|i| {
                // A damaged family can lead back to itself.
                let mut seen = BTreeSet::from([i.number]);
                let mut above = parents.get(&i.number);
                while let Some(parent) = above.filter(|p| seen.insert(**p)) {
                    if *parent == top {
                        return i.number != top;
                    }
                    above = parents.get(parent);
                }
                false
            }));
        }
        let not = self.not.iter().map(|text| Not::read(text, s, tracker)).collect::<Result<_, _>>()?;
        for what in self.has.iter().chain(&self.no).filter(|what| !HAS.contains(&what.as_str())) {
            let relation =
                tracker.relation(what).map_err(|why| Exit::usage(format!("{what:?} is nothing an issue can have. Valid: {}. {why}", HAS.join(", "))))?;
            let having: BTreeSet<u64> = all.iter().filter(|i| i.has_relation(&relation, None)).map(|i| i.number).collect();
            among.push(if self.has.contains(what) { having } else { those(&|i| !having.contains(&i.number)) });
        }
        let graph = (!self.has.is_empty() || !self.no.is_empty()).then(|| Graph::new(&all));
        Ok(Chosen { filter: self, tracker, not, graph, among })
    }
}

impl Filter {
    /// Readiness has to look at them too, because it depends on every part of a batch.
    pub(super) fn without_labels(&self) -> Vec<String> {
        let name = |text: &String| text.split_once('=').filter(|(field, _)| field.trim() == "label").map(|(_, name)| name.trim().to_owned());
        self.not.iter().filter_map(name).collect()
    }
}

/// A member by name, `me` or nobody.
pub(super) fn someone(s: &Session, tracker: &Tracker, name: &str) -> Result<Option<String>, Exit> {
    super::member(s, name.to_owned()).map(|name| rules::find("member", &name, tracker.members.iter())).transpose().map_err(Exit::from)
}

pub(super) fn same(a: Option<&String>, b: Option<&String>) -> bool {
    a.map(|name| name.to_lowercase()) == b.map(|name| name.to_lowercase())
}

impl Not {
    fn read(text: &str, s: &Session, tracker: &Tracker) -> Result<Self, Exit> {
        let valid = || Exit::usage(format!("write --not FIELD=VALUE with one of {}", NOT.join(", ")));
        let (field, value) = text.split_once('=').ok_or_else(valid)?;
        let value = value.trim();
        if value.is_empty() {
            return Err(valid());
        }
        let none = value.eq_ignore_ascii_case("none");
        Ok(match field.trim() {
            "text" => Self::Text(value.to_lowercase()),
            // A group stands for each of its labels, so this finds what nobody has classified yet.
            "label" => Self::Label(match tracker.group(value) {
                Some((_, group)) => group.labels.clone(),
                None => BTreeSet::from([tracker.label(value)?]),
            }),
            "state" => Self::State(rules::states_named(tracker, value)?),
            "priority" => Self::Priority(super::show::priority(value).map_err(Exit::usage)?),
            "assignee" => Self::Assignee(someone(s, tracker, value)?),
            "lead" => Self::Lead(someone(s, tracker, value)?),
            "milestone" => Self::Milestone(milestone_filter(tracker, value)?),
            "project" => Self::Project(project_filter(tracker, value)?),
            "sprint" => Self::Sprint(sprint_filter(tracker, value, s.context.now)?, s.context.now),
            "parent" => Self::Parent(if none { None } else { Some(s.number(value)?) }),
            "link" => Self::Link(value.to_owned()),
            _ => return Err(valid()),
        })
    }

    fn applies(&self, tracker: &Tracker, issue: &Issue) -> bool {
        match self {
            Self::Text(text) => [&issue.title, &issue.description].iter().any(|t| t.to_lowercase().contains(text)),
            Self::Label(labels) => !issue.labels.is_disjoint(labels),
            Self::State(states) => states.contains(&issue.state),
            Self::Priority(priority) => issue.priority == *priority,
            Self::Assignee(name) => same(issue.assignee.as_ref(), name.as_ref()),
            Self::Lead(name) => same(issue.lead.as_ref(), name.as_ref()),
            Self::Milestone(milestone) => issue.milestone == *milestone,
            Self::Project(key) => tracker.project_of(issue).map(|project| &project.key) == key.as_ref(),
            Self::Sprint(number, now) => tracker.sprint_of(issue, *now).map(|sprint| sprint.number) == *number,
            Self::Parent(parent) => issue.parent == *parent,
            Self::Link(url) => issue.links.iter().any(|link| link.url == *url),
        }
    }
}

impl Chosen<'_> {
    pub(super) fn project(&self, issue: &Issue) -> Option<&str> {
        self.tracker.project_of(issue).map(|project| project.key.as_str())
    }

    pub(super) fn sprint(&self, issue: &Issue, now: rules::Time) -> Option<u64> {
        self.tracker.sprint_of(issue, now).map(|sprint| sprint.number)
    }

    pub(super) fn fits(&self, issue: &Issue) -> bool {
        let graph = self.graph.as_ref();
        self.among.iter().all(|numbers| numbers.contains(&issue.number))
            && !self.not.iter().any(|not| not.applies(self.tracker, issue))
            && graph.is_none_or(|graph| {
                self.filter.has.iter().all(|what| has(self.tracker, issue, what, graph))
                    && !self.filter.no.iter().any(|what| HAS.contains(&what.as_str()) && has(self.tracker, issue, what, graph))
            })
            && self.says(issue)
    }

    fn says(&self, issue: &Issue) -> bool {
        let mut texts = self.filter.text.iter();
        let found = |text: &String| self.is(issue, text) || self.passage(issue, text).is_some();
        if self.filter.any { texts.any(found) } else { texts.all(found) }
    }

    /// Whether the text is another name of this issue. Then it does not matter where else it occurs.
    pub(super) fn is(&self, issue: &Issue, text: &str) -> bool {
        let text = text.trim();
        self.tracker.name(issue.number).eq_ignore_ascii_case(text) || issue.id.eq_ignore_ascii_case(text) || issue.links.iter().any(|link| link.url == text)
    }

    pub(super) fn exact(&self, issue: &Issue) -> bool {
        self.filter.text.iter().any(|text| self.is(issue, text))
    }

    fn passage(&self, issue: &Issue, text: &str) -> Option<(&'static str, String)> {
        let within = &self.filter.within;
        let wanted = |part: &str| if within.is_empty() { matches!(part, "title" | "description") } else { within.iter().any(|w| w == part || w == "all") };
        let text = text.to_lowercase();
        PARTS.into_iter().filter(|part| wanted(part)).find_map(|part| {
            let content = content(issue, part);
            content.into_iter().find(|c| c.to_lowercase().contains(&text)).map(|c| (part, c))
        })
    }

    /// Why an issue is listed, if its line does not already say so.
    pub(super) fn evidence(&self, issue: &Issue) -> Option<String> {
        if self.filter.within.is_empty() {
            return None;
        }
        let (text, (part, content)) = self.filter.text.iter().find_map(|t| self.passage(issue, t).filter(|(part, _)| *part != "title").map(|p| (t, p)))?;
        // Somebody's word and what a run was seen to do are different evidence.
        let said =
            issue.links.iter().find(|link| part == "files" && link.kind == Link::CHANGED && link.url == content && issue.touched().all(|path| path != content));
        let by = said.map(|link| format!(" (says {})", link.other.get("by").and_then(Value::as_str).unwrap_or("somebody"))).unwrap_or_default();
        Some(format!("  {part}: {}{by}\n", excerpt(&content, text)))
    }

    /// What a search without --all has not looked at. Filing a duplicate of finished work is the usual consequence of not knowing.
    pub(super) fn searches(&self) -> bool {
        !self.filter.text.is_empty()
    }
}

fn has(tracker: &Tracker, issue: &Issue, what: &str, graph: &Graph) -> bool {
    match what {
        "parent" => issue.parent.is_some(),
        "children" => graph.parents.contains(&issue.number),
        "open-children" => graph.open_parents.contains(&issue.number),
        "blockers" => issue.blocked_by.iter().any(|n| graph.open.contains(n)),
        "blocks" => issue.is_open() && graph.blocking.contains(&issue.number),
        "related" => !issue.related.is_empty(),
        "duplicates" => graph.originals.contains(&issue.number),
        "label" => !issue.labels.is_empty(),
        "milestone" => issue.milestone.is_some(),
        "project" => tracker.project_of(issue).is_some(),
        "sprint" => issue.sprint.is_some(),
        "assignee" => issue.assignee.is_some(),
        "lead" => issue.lead.is_some(),
        "priority" => issue.priority != 0,
        "estimate" => issue.estimate.is_some(),
        "due" => issue.due.is_some(),
        "snooze" => issue.snoozed.is_some(),
        "description" => !issue.description.trim().is_empty(),
        "criteria" => !issue.criteria.is_empty(),
        "links" => !issue.links.is_empty(),
        "attachments" => issue.files().next().is_some(),
        "questions" => issue.questions().iter().any(|q| q.answers.is_empty()),
        "comments" => !issue.comments.is_empty(),
        "open-discussion" => !issue.open_threads().is_empty(),
        // A name of the project. The issues that have it are chosen already.
        _ => true,
    }
}

fn content(issue: &Issue, part: &str) -> Vec<String> {
    match part {
        "title" => vec![issue.title.clone()],
        "description" => vec![issue.description.clone()],
        "criteria" => issue.criteria.iter().map(|c| c.text.clone()).collect(),
        "comments" => issue.said().iter().map(|c| c.text.to_owned()).collect(),
        "notes" => {
            let progress = &issue.progress;
            progress.notes.iter().cloned().chain(progress.plan.iter().map(|i| i.text.clone())).chain([progress.next.clone()]).collect()
        }
        "questions" => issue.questions().iter().flat_map(|q| std::iter::once(q.text.clone()).chain(q.answers.iter().map(|a| a.text.clone()))).collect(),
        "links" => issue.links.iter().map(Link::text).collect(),
        "history" => {
            let mut texts = Vec::new();
            issue.history.iter().for_each(|event| [&event.from, &event.to].into_iter().for_each(|value| strings(value, &mut texts)));
            texts
        }
        "files" => issue.touched().chain(issue.links.iter().filter(|link| link.kind == Link::CHANGED).map(|link| link.url.clone())).collect(),
        _ => Vec::new(),
    }
}

fn strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        Value::Object(fields) => fields.values().for_each(|item| strings(item, out)),
        _ => {}
    }
}

/// At most about 120 bytes around the text, on one line.
fn excerpt(content: &str, text: &str) -> String {
    const AROUND: usize = 50;
    let line = content.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = line.to_lowercase();
    // Lower case can have another length, as with İ. Then the beginning has to do.
    let at = if lower.len() == line.len() { lower.find(&text.to_lowercase()).unwrap_or_default() } else { 0 };
    let start = line.floor_char_boundary(at.saturating_sub(AROUND));
    let end = line.ceil_char_boundary((at + text.len().min(AROUND) + AROUND).min(line.len()));
    format!("{}{}{}", if start > 0 { "…" } else { "" }, &line[start..end], if end < line.len() { "…" } else { "" })
}

#[cfg(test)]
mod tests {
    #[test]
    fn rn_03_no_relation_can_be_called_like_something_an_issue_has() {
        let free: Vec<_> = super::HAS.iter().filter(|what| !crate::rules::OWN_WORDS.contains(what)).collect();
        assert!(free.is_empty(), "{free:?}");
    }
}
