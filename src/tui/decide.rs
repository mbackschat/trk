//! What a person decides with a few keys, as entries of one request (`docs/specs/edits.md`), and the words for it. What is allowed is said by the
//! rules: before in [`Row::can`](crate::work::Row), and in the end when it is stored.
use super::{
    app::{Field, KeyLine, Part, Sections},
    keys::{Act, sign},
};
use crate::{
    rules::{Category, Issue, Mark, MilestoneEdit, Moment, PRIORITIES, Sprint, Time, Tracker, Within, state},
    tracker::{Collected, Decided, Standing},
};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use tui_input::{Input, InputRequest};

/// What has to be known before something can be decided. It stands below the evidence and never covers it.
#[derive(Clone, Debug)]
pub enum Dialog {
    Write {
        what: What,
        input: Input,
        wrong: Option<String>,
    },
    /// The points that nobody has confirmed, each with whether this person does, and those of its parts, which are confirmed there.
    Points {
        own: Vec<(Mark, String, bool)>,
        parts: Vec<(u64, Vec<(Mark, String)>)>,
        row: usize,
    },
    /// One of these. What is typed leaves only those that contain it.
    Choose {
        what: Pick,
        choices: Vec<Choice>,
        narrow: Input,
        row: usize,
    },
    /// Any of these.
    Check {
        what: Ticks,
        checks: Vec<Check>,
        narrow: Input,
        row: usize,
    },
    /// All keys, and what each does here.
    Keys {
        lines: Vec<KeyLine>,
        narrow: Input,
        row: usize,
    },
    /// Something that is stored at once and for everybody.
    Sure {
        order: Order,
        words: String,
    },
    /// Why there is nothing to ask. A box and no message, so that a sentence that is typed all the same goes nowhere.
    Note(String),
}

/// What a text is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// The question, counted from 1.
    Answer(usize),
    /// Work has stopped without a question.
    GoOn,
    /// Nobody has asked.
    Comment,
    /// For whoever works on it next.
    Ask,
    SendBack,
    /// Accept although points are open, except these.
    Despite(Vec<Mark>),
    /// Nobody has handed it over, and still it is finished.
    Unfinished(String),
    Cancel(String),
    Later,
    /// These two are about a new issue, or correct the one they are asked about.
    Title,
    Text,
    Points,
    Due,
    /// The options of `trk ls`.
    Filter,
    /// The file for the answer to this question.
    Document(usize),
    Setting(super::settings::Ask),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    State,
    Same,
    Priority,
    Milestone,
    Sprint,
    Owner,
    /// By what the lists are narrowed down, and then to which value.
    Field,
    Value(Field),
    /// The time that the figures are about.
    Period,
    /// What the list of the work is sectioned by.
    Sections,
    /// A field of a new issue.
    New(Part),
    /// What becomes of a milestone.
    End,
    /// Into the clipboard.
    Copy,
    /// How far a document is.
    Status,
    /// Another project of this computer.
    Elsewhere,
    /// One of the lists with the settings of the project.
    Setting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    Labels,
    Blockers,
}

/// What the ticks are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ticks {
    /// A change of issues.
    Of(Set),
    /// Only what the lists show.
    Shown(Field),
    /// The labels of a new issue.
    New,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub words: String,
    pub means: Means,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Means {
    State(String),
    Later,
    /// The next question is which issue.
    Same,
    Original(u64),
    Priority(u8),
    Milestone(u64),
    Project(String),
    Nowhere,
    Sprint(Option<u64>),
    Owner(Option<String>),
    /// A milestone ends, or goes on.
    Closed(bool),
    Archived,
    Field(Field),
    /// None is all.
    Value(Field, Option<String>),
    Period(usize),
    Sections(Sections),
    Copy(String),
    Elsewhere(super::app::Elsewhere),
    Setting(Box<super::settings::Go>),
    Status {
        path: String,
        was: String,
        to: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub words: String,
    /// The key of the label or the number of the issue.
    pub key: String,
    /// None if only some of the chosen issues have it, and the person has not touched it.
    pub now: Option<bool>,
    /// The person has decided about it here.
    pub touched: bool,
}

/// What two decisions about one issue have in common, so that the later one is meant instead of the earlier one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Matter {
    State,
    Answer(String),
    /// Its title and description.
    Words,
    Priority,
    Place,
    Sprint,
    Owner,
    Labels,
    Blockers,
    /// Its place in an order by hand.
    Order,
    /// A new issue is like no other.
    New,
}

/// A command of its own, stored at once.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Takes back this change, if it is still the last one of this person.
    /// For each issue its own, and all of them or none.
    Undo { changes: Vec<(u64, Moment)> },
    /// Ends this claim and no later one.
    Release { issue: u64, run: String },
    /// Nobody has to answer before the work goes on.
    Ask { issue: u64, text: String },
    /// Makes an answer a proposed decision.
    Document { issue: u64, question: usize, path: String },
    /// A new milestone without a number.
    Milestone { number: Option<u64>, edit: Box<MilestoneEdit> },
    /// What a document says about how far it is. `was` is what the person has seen.
    Status { path: String, was: String, to: String },
    /// Something for the whole project, and what it is in one sentence.
    Setting {
        change: Box<super::settings::Change>,
        said: String,
        /// What it replaces, as the person has seen it.
        read: Option<String>,
        /// What was typed for it, for the way back and for a refusal.
        typed: Option<Box<(super::settings::Ask, String)>>,
    },
}

impl Order {
    /// The first one, if there are several. Nought if it is about none.
    pub fn issue(&self) -> u64 {
        match self {
            Self::Milestone { .. } | Self::Status { .. } | Self::Setting { .. } => 0,
            Self::Undo { changes } => changes.first().map_or(0, |(issue, _)| *issue),
            Self::Release { issue, .. } | Self::Ask { issue, .. } | Self::Document { issue, .. } => *issue,
        }
    }
}

impl Pick {
    pub fn title(self, name: &str) -> String {
        match self {
            Self::State => format!("Where does {name} go?"),
            Self::Same => format!("Which issue is the same as {name}?"),
            Self::Period => "Which time?".into(),
            Self::Sections => "List the work by".into(),
            Self::Priority => format!("How urgent is {name}?"),
            Self::Milestone => format!("Where does {name} belong?"),
            Self::Sprint => format!("In which sprint is {name}?"),
            Self::Owner => format!("Who is to work on {name}?"),
            Self::Field => "Show only issues by".into(),
            Self::Value(field) => format!("Show only this: {}", field.name()),
            Self::New(part) => part.name().into(),
            Self::End => "What becomes of this milestone?".into(),
            Self::Copy if name.is_empty() => "What to copy?".into(),
            Self::Copy => format!("What to copy from {name}?"),
            Self::Status => "How far is this document?".into(),
            Self::Elsewhere => "Which project?".into(),
            Self::Setting => name.to_owned(),
        }
    }
}

impl Ticks {
    pub fn title(self, name: &str) -> String {
        match self {
            Self::Of(set) => set.title(name),
            Self::Shown(field) => format!("Show only these: {}", field.name()),
            Self::New => Part::Labels.name().into(),
        }
    }
}

impl Set {
    pub fn title(self, name: &str) -> String {
        match self {
            Self::Labels => format!("Labels of {name}"),
            Self::Blockers => format!("What has to be done before {name}?"),
        }
    }
}

/// Those that contain everything that was typed, by their places. An issue whose number was typed comes first.
pub fn visible<'a>(words: impl Iterator<Item = &'a str>, typed: &str) -> Vec<usize> {
    let typed = typed.trim().to_lowercase();
    let mut found: Vec<(bool, usize)> = Vec::new();
    for (place, words) in words.enumerate() {
        let words = words.to_lowercase();
        if typed.split_whitespace().all(|part| words.contains(part)) {
            let exact = words.split_whitespace().next().is_some_and(|name| name == typed || name.rsplit_once('-').is_some_and(|(_, number)| number == typed));
            found.push((!exact, place));
        }
    }
    found.sort_unstable();
    found.into_iter().map(|(_, place)| place).collect()
}

impl Dialog {
    pub fn choose(what: Pick, choices: Vec<Choice>) -> Self {
        Self::Choose { what, choices, narrow: Input::default(), row: 0 }
    }

    /// The places of what the typed words leave.
    pub fn visible(&self) -> Vec<usize> {
        match self {
            Self::Choose { choices, narrow, .. } => visible(choices.iter().map(|choice| choice.words.as_str()), narrow.value()),
            Self::Check { checks, narrow, .. } => visible(checks.iter().map(|check| check.words.as_str()), narrow.value()),
            Self::Keys { lines, narrow, .. } => visible(lines.iter().map(|line| line.words.as_str()), narrow.value()),
            _ => Vec::new(),
        }
    }

    /// The text that a key goes into, if it means nothing else.
    pub fn typed(&mut self) -> Option<&mut Input> {
        match self {
            Self::Write { input, wrong, .. } => {
                *wrong = None;
                Some(input)
            }
            Self::Choose { narrow, row, .. } | Self::Check { narrow, row, .. } | Self::Keys { narrow, row, .. } => {
                *row = 0;
                Some(narrow)
            }
            _ => None,
        }
    }
}

impl What {
    pub fn title(&self, name: &str) -> String {
        match self {
            Self::Answer(question) => format!("Your answer to question {question} of {name}"),
            Self::GoOn => format!("What helps {name} to go on? It returns to the agents with this"),
            Self::Comment => format!("A comment on {name}. It changes nothing else"),
            Self::Ask => format!("What do you ask about {name}? The work goes on meanwhile"),
            Self::SendBack => format!("What is missing in {name}? It returns to the agents with this"),
            Self::Despite(_) => format!("Why is {name} accepted with open points?"),
            Self::Unfinished(_) => format!("Nobody has handed {name} over. Why is it done?"),
            Self::Cancel(_) => format!("Why is {name} not done?"),
            Self::Later => format!("When does {name} come back? 12h, 7d, 4w or a date like 2027-01-31"),
            Self::Title => Part::Title.name().into(),
            Self::Text => Part::Why.name().into(),
            Self::Points => Part::Points.name().into(),
            Self::Due => Part::Due.name().into(),
            Self::Filter => "Words, or options of trk ls such as --label Backend".into(),
            Self::Setting(_) => name.to_owned(),
            Self::Document(question) => format!("In which file is the answer to question {question} of {name} proposed as a decision?"),
        }
    }

    /// The name under which a text that is not finished is kept. None if it is quickly written again.
    pub fn place(&self, issues: &[Issue]) -> Option<String> {
        let word = match self {
            Self::Answer(question) => format!("answer {question}"),
            Self::GoOn => "go on".into(),
            Self::Comment => "comment".into(),
            Self::Ask => "ask".into(),
            Self::SendBack => "send back".into(),
            Self::Despite(_) => "despite".into(),
            Self::Unfinished(_) => "unfinished".into(),
            Self::Cancel(_) => "cancel".into(),
            Self::Title | Self::Text if issues.is_empty() => return Some(format!("new {}", if *self == Self::Title { "title" } else { "text" })),
            Self::Title => "title".into(),
            Self::Text => "text".into(),
            Self::Points => return Some("new points".into()),
            Self::Due => return Some("new due".into()),
            Self::Later | Self::Filter | Self::Document(_) | Self::Setting(_) => return None,
        };
        let numbers: Vec<_> = issues.iter().map(|issue| issue.number.to_string()).collect();
        Some(format!("{} {word}", numbers.join(",")))
    }

    /// The entry of the request for this text, or what is wrong with it.
    pub fn entry(&self, tracker: &Tracker, issue: &Issue, text: &str) -> Result<Decided, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err(format!("It needs some words. {} closes this", sign(Act::Close)));
        }
        Ok(match self {
            // Whether somebody else has answered meanwhile is checked for each question, and what else has changed does not matter.
            Self::Answer(question) => {
                // Other words for an answer replace only the one that stands there.
                let version = issue.questions().get(question - 1).map_or(0, |asked| asked.answers.len());
                let answer = if version == 0 { json!(text) } else { json!({ "text": text, "revise": version }) };
                Decided { issue: Some(issue.number), row: fields(json!({ "answers": { (format!("Q{question}")): answer } })) }
            }
            Self::GoOn | Self::SendBack => entry(tracker, issue, json!({"state": state::TODO, "comment": text})),
            // Bound to nothing: it is as true after any other change.
            Self::Comment => Decided { issue: Some(issue.number), row: fields(json!({ "comment": text })) },
            Self::Despite(met) => {
                let mut decided = accept(tracker, issue, met);
                decided.row.insert("despite".into(), json!(text));
                decided
            }
            Self::Unfinished(state) => {
                let common = tracker.common_for(issue, false).any(|point| !issue.confirmed.contains_key(&point.name()));
                let field = if common || issue.criteria.iter().any(|point| !point.done) { "despite" } else { "comment" };
                entry(tracker, issue, json!({"state": state, (field): text}))
            }
            Self::Cancel(state) => entry(tracker, issue, json!({"state": state, "comment": text})),
            // A length counts from the decision and not from the moment when it is sent.
            Self::Later => match Time::local_day(text).map_or_else(|| Time::now()?.until(text), |day| Ok(Some(day)))? {
                Some(until) => entry(tracker, issue, json!({ "snooze": until.to_string() })),
                None => return Err(format!("It needs a time. {} leaves it as it is", sign(Act::Close))),
            },
            Self::Title | Self::Text | Self::Points | Self::Due | Self::Ask | Self::Filter | Self::Document(_) | Self::Setting(_) => {
                return Err("this is no decision about an issue".into());
            }
        })
    }
}

/// What is chosen for a new issue, beside its texts.
#[derive(Clone, Debug)]
pub struct Draft {
    pub state: Means,
    pub priority: u8,
    pub place: Means,
    pub labels: BTreeSet<String>,
}

impl Default for Draft {
    fn default() -> Self {
        Self { state: Means::State(state::BACKLOG.into()), priority: 0, place: Means::Nowhere, labels: BTreeSet::new() }
    }
}

/// A new issue from its texts, which are title, reason, points and date, and from what was chosen. What is left out is not mentioned.
pub fn new(tracker: &Tracker, [title, text, points, due]: &[&str; 4], draft: &Draft) -> Decided {
    let points: Vec<_> = points.lines().map(str::trim).filter(|point| !point.is_empty()).collect();
    let labels: Vec<_> = draft.labels.iter().map(|key| tracker.label_name(key)).collect();
    let priority = PRIORITIES.get(usize::from(draft.priority)).map(|name| name.to_lowercase()).unwrap_or_default();
    let (milestone, project) = match &draft.place {
        Means::Milestone(number) => (format!("M{number}"), ""),
        Means::Project(key) => (String::new(), key.as_str()),
        _ => (String::new(), ""),
    };
    // Without a state it begins where the project lets new issues begin.
    let state = if let Means::State(key) = &draft.state { key.as_str() } else { "" };
    let state = if state == state::BACKLOG { "" } else { state };
    let mut row = fields(json!({
        "title": title, "description": text, "criteria": points, "state": state, "priority": priority, "labels": labels,
        "milestone": milestone, "project": project, "due": due,
    }));
    row.retain(|_, value| value.as_str().is_none_or(|text| !text.is_empty()) && value.as_array().is_none_or(|list| !list.is_empty()));
    Decided { issue: None, row }
}

fn fields(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

/// Bound to what the person has seen (UI-03).
fn entry(tracker: &Tracker, issue: &Issue, row: Value) -> Decided {
    let mut row = fields(row);
    row.insert("was".into(), json!({"state": tracker.state_name(&issue.state), "revision": crate::rules::revision(issue)}));
    Decided { issue: Some(issue.number), row }
}

pub fn accept(tracker: &Tracker, issue: &Issue, met: &[Mark]) -> Decided {
    let mut decided = entry(tracker, issue, json!({"state": state::DONE}));
    if !met.is_empty() {
        let marks: Vec<Value> = met.iter().map(|mark| if let Mark::Own(n) = mark { json!(n) } else { json!(mark.to_string()) }).collect();
        decided.row.insert("met".into(), json!(marks));
        decided.row["was"]["criteria"] = json!(crate::rules::texts(issue));
    }
    decided
}

/// Yes, this is what I said. Bound to the version that the person has read.
pub fn confirm(issue: &Issue, question: usize) -> Option<Decided> {
    let (version, _) = issue.questions().get(question.checked_sub(1)?)?.unconfirmed()?;
    Some(Decided { issue: Some(issue.number), row: fields(json!({ "answers": { (format!("Q{question}")): { "confirm": version } } })) })
}

/// Other words for an issue. Bound only to the ones that are replaced, so that no correction of somebody else is lost and nothing else matters.
pub fn correct(issue: &Issue, title: &str, text: &str) -> Decided {
    let (title, text) = (title.split_whitespace().collect::<Vec<_>>().join(" "), text.trim_end());
    let (mut row, mut was) = (Map::new(), Map::new());
    for (field, new, old) in [("title", title.as_str(), &issue.title), ("description", text, &issue.description)] {
        if new != old.trim_end() {
            row.insert(field.into(), json!(new));
            was.insert(field.into(), json!(old));
        }
    }
    if !row.is_empty() {
        row.insert("was".into(), Value::Object(was));
    }
    Decided { issue: Some(issue.number), row }
}

/// What this choice means for an issue. Without a field nothing has to be stored, because it is so already.
pub fn plan(tracker: &Tracker, issue: &Issue, means: &Means, now: Time) -> Option<(Matter, Decided)> {
    let bound = |value: Value, was: Value| {
        let mut row = fields(value);
        row.insert("was".into(), was);
        Decided { issue: Some(issue.number), row }
    };
    let nothing = Decided { issue: Some(issue.number), row: Map::new() };
    let milestone = |number: Option<u64>| number.map_or_else(|| "none".into(), |number| format!("M{number}"));
    let project = tracker.project_of(issue).map(|project| project.key.clone());
    let place = json!({"milestone": milestone(issue.milestone), "project": project.as_deref().unwrap_or("none")});
    let name = |priority: u8| PRIORITIES.get(usize::from(priority)).filter(|name| !name.is_empty()).map_or_else(|| "none".into(), |name| name.to_lowercase());
    let sprint = tracker.sprint_of(issue, now).map(|sprint| sprint.number);
    let sprint_name = |number: Option<u64>| number.map_or_else(|| "none".into(), |number| format!("S{number}"));
    let owner = |name: &Option<String>| name.clone().unwrap_or_else(|| "none".into());
    Some(match means {
        Means::State(state) => (Matter::State, entry(tracker, issue, json!({ "state": state }))),
        Means::Original(other) => (Matter::State, entry(tracker, issue, json!({ "duplicate_of": other }))),
        Means::Priority(now) if *now == issue.priority => (Matter::Priority, nothing),
        Means::Priority(now) => (Matter::Priority, bound(json!({"priority": name(*now)}), json!({"priority": name(issue.priority)}))),
        Means::Milestone(now) if issue.milestone == Some(*now) => (Matter::Place, nothing),
        Means::Milestone(now) => (Matter::Place, bound(json!({"milestone": milestone(Some(*now))}), place)),
        Means::Project(now) if issue.milestone.is_none() && project.as_ref() == Some(now) => (Matter::Place, nothing),
        Means::Project(now) => (Matter::Place, bound(json!({"milestone": "none", "project": now}), place)),
        Means::Nowhere if issue.milestone.is_none() && project.is_none() => (Matter::Place, nothing),
        Means::Nowhere => (Matter::Place, bound(json!({"milestone": "none", "project": "none"}), place)),
        Means::Sprint(wanted) if *wanted == sprint => (Matter::Sprint, nothing),
        Means::Sprint(wanted) => (Matter::Sprint, bound(json!({"sprint": sprint_name(*wanted)}), json!({"sprint": sprint_name(sprint)}))),
        Means::Owner(now) if *now == issue.assignee => (Matter::Owner, nothing),
        Means::Owner(now) => (Matter::Owner, bound(json!({"assignee": owner(now)}), json!({"assignee": owner(&issue.assignee)}))),
        Means::Later
        | Means::Same
        | Means::Closed(_)
        | Means::Archived
        | Means::Field(_)
        | Means::Value(..)
        | Means::Period(_)
        | Means::Sections(_)
        | Means::Copy(_)
        | Means::Elsewhere(_)
        | Means::Setting(_)
        | Means::Status { .. } => {
            return None;
        }
    })
}

/// What was changed in a list with checks, compared with what is stored. Labels and dependencies of others are left alone.
pub fn checked(tracker: &Tracker, issue: &Issue, what: Set, checks: &[Check]) -> (Matter, Decided) {
    let has = |key: &String| match what {
        Set::Labels => issue.labels.contains(key),
        Set::Blockers => key.parse().is_ok_and(|number| issue.blocked_by.contains(&number)),
    };
    let value = |key: &String| match what {
        Set::Labels => json!(tracker.label_name(key)),
        Set::Blockers => json!(key.parse::<u64>().unwrap_or_default()),
    };
    let own = |check: &&Check| what != Set::Blockers || check.key != issue.number.to_string();
    let those = |wanted: bool| -> Vec<Value> {
        checks.iter().filter(own).filter(|check| check.now == Some(wanted) && has(&check.key) != wanted).map(|check| value(&check.key)).collect()
    };
    let (matter, more, less) = match what {
        Set::Labels => (Matter::Labels, "add_labels", "remove_labels"),
        Set::Blockers => (Matter::Blockers, "blocked_by", "not_blocked_by"),
    };
    let mut row = Map::new();
    for (field, values) in [(more, those(true)), (less, those(false))] {
        if !values.is_empty() {
            row.insert(field.into(), json!(values));
        }
    }
    (matter, Decided { issue: Some(issue.number), row })
}

/// Whether an issue has this label or waits for this issue, once what was decided and not sent yet is stored.
pub fn holds(tracker: &Tracker, issue: &Issue, what: Set, key: &str, unsent: &[&Decided]) -> bool {
    let (mut now, value, more, less) = match what {
        Set::Labels => (issue.labels.contains(key), json!(tracker.label_name(key)), "add_labels", "remove_labels"),
        Set::Blockers => {
            let number = key.parse::<u64>().unwrap_or_default();
            (issue.blocked_by.contains(&number), json!(number), "blocked_by", "not_blocked_by")
        }
    };
    for decided in unsent.iter().filter(|one| one.issue == Some(issue.number)) {
        let names = |field: &str| decided.row.get(field).and_then(Value::as_array).is_some_and(|all| all.contains(&value));
        now = (now || names(more)) && !names(less);
    }
    now
}

/// Where issues can go by hand. Work is claimed and not begun here, and what was handed over is accepted with its points.
pub fn states(tracker: &Tracker, issues: &[Issue], (waits, handed_over): (bool, bool)) -> Vec<Choice> {
    let by_hand = |category: Category| match category {
        Category::Backlog | Category::Unstarted | Category::Canceled => true,
        Category::Completed => !handed_over && issues.iter().all(Issue::is_open),
        _ => false,
    };
    let all_there = |key: &str| issues.iter().all(|issue| issue.state == key);
    let states = tracker.usable_states().filter(|other| by_hand(other.category) && !all_there(&other.key));
    let mut choices: Vec<_> = states.map(|other| Choice { words: other.name.clone(), means: Means::State(other.key.clone()) }).collect();
    choices.push(Choice { words: "the same as another issue".into(), means: Means::Same });
    if waits {
        choices.push(Choice { words: "decide later: it comes back after some days".into(), means: Means::Later });
    }
    choices
}

pub fn priorities() -> Vec<Choice> {
    let word = |(place, name): (usize, &&str)| Choice {
        words: if name.is_empty() { "no priority".into() } else { (*name).into() },
        means: Means::Priority(place.try_into().unwrap_or_default()),
    };
    PRIORITIES.iter().enumerate().skip(1).chain(PRIORITIES.iter().enumerate().take(1)).map(word).collect()
}

/// Open milestones in their order, then projects for what has no milestone yet.
pub fn places(tracker: &Tracker) -> Vec<Choice> {
    let open = tracker.milestones.iter().filter(|milestone| milestone.closed.is_none());
    let mut choices: Vec<_> = open.map(|one| Choice { words: format!("{} {}", one.name(), one.title), means: Means::Milestone(one.number) }).collect();
    let projects = tracker.projects().filter(|project| project.closed.is_none());
    choices.extend(projects.map(|one| Choice { words: format!("project {}, no milestone", one.name), means: Means::Project(one.key.clone()) }));
    choices.push(Choice { words: "no milestone and no project".into(), means: Means::Nowhere });
    choices
}

/// Those in which something can still be planned.
pub fn sprints(all: &[Sprint], now: Time) -> Vec<Choice> {
    let ahead = all.iter().filter(|one| !one.has_ended(now));
    let mut choices: Vec<_> = ahead.map(|one| Choice { words: sprint(one, now), means: Means::Sprint(Some(one.number)) }).collect();
    choices.push(Choice { words: "no sprint".into(), means: Means::Sprint(None) });
    choices
}

pub fn sprint(one: &Sprint, now: Time) -> String {
    let when = if one.has_ended(now) {
        ", ended"
    } else if one.starts <= now {
        ", current"
    } else {
        ""
    };
    let goal = if one.goal.is_empty() { String::new() } else { format!("  {}", crate::tui::page::clean(&one.goal)) };
    format!("{} {} to {}{when}{goal}", one.name(), one.first, one.last)
}

pub fn owners(tracker: &Tracker) -> Vec<Choice> {
    let mut choices: Vec<_> = tracker.members.iter().map(|name| Choice { words: name.clone(), means: Means::Owner(Some(name.clone())) }).collect();
    choices.push(Choice { words: "nobody in particular".into(), means: Means::Owner(None) });
    choices
}

pub fn is_new(decided: &Decided) -> bool {
    decided.issue.is_none() || decided.row.contains_key("title")
}

pub fn about_state(decided: &Decided) -> bool {
    matter(decided) == Matter::State
}

pub fn matter(decided: &Decided) -> Matter {
    let has = |fields: &[&str]| fields.iter().any(|field| decided.row.contains_key(*field));
    match () {
        () if decided.issue.is_none() => Matter::New,
        () if has(&["state", "duplicate_of", "snooze"]) => Matter::State,
        () if has(&["title", "description"]) => Matter::Words,
        () if has(&["priority"]) => Matter::Priority,
        () if has(&["milestone", "project"]) => Matter::Place,
        () if has(&["sprint"]) => Matter::Sprint,
        () if has(&["assignee"]) => Matter::Owner,
        () if has(&["add_labels", "remove_labels"]) => Matter::Labels,
        () if has(&["blocked_by", "not_blocked_by"]) => Matter::Blockers,
        () if has(&["before", "after"]) => Matter::Order,
        () => {
            let question = decided.row.get("answers").and_then(Value::as_object).and_then(|answers| answers.keys().next().cloned());
            question.map_or(Matter::New, Matter::Answer)
        }
    }
}

/// A place beside another issue. It is bound to nothing: wherever that one stands by then, this is what the person wants.
pub fn place(issue: u64, target: u64, after: bool, within: Within) -> Decided {
    let word = if within == Within::Priority { "priority" } else { "manual" };
    Decided { issue: Some(issue), row: fields(json!({ (if after { "after" } else { "before" }): target, "within": word })) }
}

/// In which order this decision moves its issue.
pub fn moved(decided: &Decided) -> Option<Within> {
    (matter(decided) == Matter::Order).then(|| if decided.row.get("within") == Some(&json!("priority")) { Within::Priority } else { Within::Manual })
}

/// Beside which issue, and whether behind it.
pub fn target(decided: &Decided) -> Option<(u64, bool)> {
    let beside = |field: &str| decided.row.get(field).and_then(Value::as_u64);
    beside("before").map(|number| (number, false)).or_else(|| beside("after").map(|number| (number, true)))
}

pub fn answers(decided: &Decided, question: usize) -> bool {
    decided.row.get("answers").is_some_and(|answers| answers.get(format!("Q{question}")).is_some())
}

/// What was decided, in a few words.
pub fn words(tracker: &Tracker, decided: &Decided) -> String {
    let row = &decided.row;
    let text = |field: &str| row.get(field).and_then(Value::as_str);
    let mut said = Vec::new();
    if let Some(state) = text("state") {
        said.push(tracker.state_name(state).to_owned());
    }
    if let Some(other) = row.get("duplicate_of").and_then(Value::as_u64) {
        said.push(format!("the same as {}", tracker.name(other)));
    }
    said.extend(text("snooze").map(|when| format!("put off until {}", when.split('T').next().unwrap_or(when))));
    let list = |field: &str| -> Vec<String> {
        let one = |value: &Value| value.as_u64().map_or_else(|| value.as_str().unwrap_or_default().to_owned(), |number| tracker.name(number));
        row.get(field).and_then(Value::as_array).into_iter().flatten().map(one).collect()
    };
    if decided.issue.is_none() {
        said.push(format!("new: {}", text("title").unwrap_or_default()));
    }
    if decided.issue.is_some() {
        said.extend(text("title").map(|title| format!("title: {title}")));
        said.extend(text("description").map(|text| if text.is_empty() { "no description".into() } else { "a corrected description".to_owned() }));
    }
    said.extend(text("priority").map(|name| if name == "none" { "no priority".into() } else { format!("priority {name}") }));
    said.extend(match (text("milestone"), text("project")) {
        (Some("none"), Some("none")) => Some("no milestone, no project".into()),
        (_, Some(key)) => Some(format!("project {}", tracker.project(key).map_or(key, |project| &project.name))),
        (milestone, None) => milestone.map(str::to_owned),
    });
    said.extend(text("sprint").map(|name| if name == "none" { "no sprint".into() } else { format!("sprint {name}") }));
    said.extend(text("assignee").map(|name| if name == "none" { "for nobody in particular".into() } else { format!("for {name}") }));
    said.extend(list("add_labels").into_iter().map(|name| format!("+{name}")));
    said.extend(list("labels"));
    said.extend(text("due").map(|date| format!("due {date}")));
    said.extend(list("remove_labels").into_iter().map(|name| format!("-{name}")));
    said.extend(Some(list("blocked_by").join(", ")).filter(|names| !names.is_empty()).map(|names| format!("waits for {names}")));
    said.extend(Some(list("not_blocked_by").join(", ")).filter(|names| !names.is_empty()).map(|names| format!("waits no longer for {names}")));
    said.extend(target(decided).map(|(number, after)| format!("{} {}", if after { "after" } else { "before" }, tracker.name(number))));
    said.extend(row.get("answers").and_then(Value::as_object).into_iter().flatten().map(
        |(name, answer)| match answer.get("text").unwrap_or(answer).as_str() {
            Some(text) => format!("{name}: {text}"),
            None => format!("{name} confirmed"),
        },
    ));
    said.extend(["despite", "comment"].into_iter().filter_map(|field| Some(format!("{field}: {}", text(field)?))));
    said.join(", ")
}

pub fn standing(one: &Collected, screen: &str) -> String {
    match &one.standing {
        Standing::Waiting if one.screen == screen => "not stored yet".into(),
        Standing::Waiting => "not stored yet, from another screen".into(),
        Standing::Sent => "on its way".into(),
        Standing::Refused(why) => format!("refused: {why}"),
    }
}

/// The command that would have done the same.
pub fn command(tracker: &Tracker, decided: &Decided) -> Vec<String> {
    let plain = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    // It has a number once it is stored, and is still a new issue. Nothing else decided here has a title.
    let Some(name) = decided.issue.filter(|_| !is_new(decided)).map(|number| tracker.name(number)) else {
        let text = |field: &str| decided.row.get(field).and_then(Value::as_str);
        let mut command = format!("trk new {}", quoted(text("title").unwrap_or_default()));
        command.extend(text("description").map(|text| format!(" --description {}", quoted(text))));
        let points = decided.row.get("criteria").and_then(Value::as_array).into_iter().flatten();
        command.extend(points.map(|point| format!(" --criterion {}", quoted(&plain(point)))));
        for (field, option) in
            [("state", "state"), ("priority", "priority"), ("labels", "label"), ("milestone", "milestone"), ("project", "project"), ("due", "due")]
        {
            let value = decided.row.get(field);
            let value = value.map(|value| value.as_array().map_or_else(|| plain(value), |list| list.iter().map(plain).collect::<Vec<_>>().join(",")));
            command.extend(value.map(|value| format!(" --{option} {}", quoted(&value))));
        }
        return vec![command];
    };
    let mut commands = Vec::new();
    for (question, answer) in decided.row.get("answers").and_then(Value::as_object).into_iter().flatten() {
        let version = |field: &str| answer.get(field).map(|version| format!(" --{field} {version}"));
        let text = answer.get("text").unwrap_or(answer);
        let text = text.as_str().map(|text| format!(" {}", quoted(text))).unwrap_or_default();
        let version = version("confirm").or_else(|| version("revise")).unwrap_or_default();
        commands.push(format!("trk answer {name} --question {question}{version}{text}"));
    }
    const OPTIONS: [(&str, &str); 20] = [
        ("title", "title"),
        ("description", "description"),
        ("state", "state"),
        ("duplicate_of", "duplicate-of"),
        ("snooze", "snooze"),
        ("met", "met"),
        ("despite", "despite"),
        ("comment", "comment"),
        ("priority", "priority"),
        ("milestone", "milestone"),
        ("sprint", "sprint"),
        ("project", "project"),
        ("assignee", "assignee"),
        ("add_labels", "label"),
        ("remove_labels", "not-label"),
        ("blocked_by", "blocked-by"),
        ("not_blocked_by", "not-blocked-by"),
        ("before", "before"),
        ("after", "after"),
        ("within", "within"),
    ];
    if let (1, Some(comment)) = (decided.row.len(), decided.row.get("comment")) {
        return vec![format!("trk comment {name} {}", quoted(&plain(comment)))];
    }
    let options = OPTIONS.into_iter().filter_map(|(field, option)| Some((option, decided.row.get(field)?)));
    let options: String = options
        .map(|(option, value)| {
            let value = value.as_array().map_or_else(|| plain(value), |list| list.iter().map(plain).collect::<Vec<_>>().join(","));
            format!(" --{option} {}", quoted(&value))
        })
        .collect();
    if !options.is_empty() {
        commands.push(format!("trk set {name}{options}"));
    }
    commands
}

/// As a shell reads it back.
fn quoted(text: &str) -> String {
    if !text.is_empty() && text.chars().all(|c| c.is_ascii_alphanumeric() || "-_,./:".contains(c)) {
        return text.to_owned();
    }
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Changes the text as shells and most programs do.
pub fn write(input: &mut Input, key: KeyEvent) {
    use InputRequest as Do;
    let word = key.modifiers == KeyModifiers::ALT || key.modifiers == KeyModifiers::CONTROL;
    let request = match key.code {
        KeyCode::Char(c) if key.modifiers.difference(KeyModifiers::SHIFT).is_empty() => Do::InsertChar(c),
        KeyCode::Char(c) if key.modifiers == KeyModifiers::CONTROL => match c {
            'a' => Do::GoToStart,
            'e' => Do::GoToEnd,
            'w' => Do::DeletePrevWord,
            'u' => Do::DeleteFromStart,
            'k' => Do::DeleteTillEnd,
            _ => return,
        },
        KeyCode::Backspace if word => Do::DeletePrevWord,
        KeyCode::Backspace => Do::DeletePrevChar,
        KeyCode::Delete => Do::DeleteNextChar,
        KeyCode::Left if word => Do::GoToPrevWord,
        KeyCode::Right if word => Do::GoToNextWord,
        KeyCode::Left => Do::GoToPrevChar,
        KeyCode::Right => Do::GoToNextChar,
        KeyCode::Home => Do::GoToStart,
        KeyCode::End => Do::GoToEnd,
        _ => return,
    };
    input.handle(request);
}

/// To the row above or below, as the text is drawn in this width. False if there is none.
pub fn along_rows(input: &mut Input, width: usize, down: bool) -> bool {
    let rows = super::page::laid(input.value(), width);
    let cursor = input.cursor();
    let here = rows.iter().rposition(|row| row.start <= cursor).unwrap_or_default();
    let Some(next) = (if down { Some(here + 1) } else { here.checked_sub(1) }).filter(|next| *next < rows.len()) else { return false };
    // The place after the last letter of a row is the beginning of the next one, unless a line ends there.
    let last = rows.get(next + 1).map_or(rows[next].end, |after| after.start - 1);
    input.handle(InputRequest::SetCursor((rows[next].start + cursor - rows[here].start).min(last)));
    true
}

/// Everything that was pasted, with its lines and without signs that steer a terminal.
pub fn paste(input: &mut Input, text: &str) {
    for c in text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    ").chars().filter(|c| *c == '\n' || !c.is_control()) {
        input.handle(InputRequest::InsertChar(c));
    }
}
