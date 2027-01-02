//! The shape of the stored records, `docs/specs/issues.md`.

use super::{
    Families, Planning, Time,
    allocation::{FORMAT, Policy},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Keys of the states every tracker has. Records and rules use keys; people see names, which each tracker can change.
pub mod state {
    pub const BACKLOG: &str = "backlog";
    pub const TODO: &str = "todo";
    pub const IN_PROGRESS: &str = "in-progress";
    pub const NEEDS_ATTENTION: &str = "needs-attention";
    pub const REVIEW: &str = "review";
    pub const MERGING: &str = "merging";
    pub const DONE: &str = "done";
    pub const CANCELED: &str = "canceled";
    pub const DUPLICATE: &str = "duplicate";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Backlog,
    Unstarted,
    Started,
    Completed,
    Canceled,
    Duplicate,
}

impl Category {
    pub fn closed(self) -> bool {
        matches!(self, Self::Completed | Self::Canceled | Self::Duplicate)
    }
}

/// Who has to act next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Actor {
    Nobody,
    Agent,
    /// Also what an unknown word of another version stands for: a person looks at it, and no agent claims it.
    #[serde(other)]
    Person,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub key: String,
    pub name: String,
    pub category: Category,
    pub actor: Actor,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// Numbers stay below this. The local copy cannot hold larger ones.
pub const HIGHEST: u64 = i64::MAX as u64;

/// The record `tracker`. Fields unknown to this version are kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tracker {
    pub format: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) policy: Option<Policy>,
    pub key: String,
    /// The number of the next issue.
    pub next: u64,
    pub states: Vec<State>,
    /// Where finished work goes: `review` or `merging`.
    pub finish_state: String,
    #[serde(default, skip_serializing_if = "Families::is_usual")]
    pub families: Families,
    /// An agent records no answer of a person to a question that stops the work.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub answers_at_terminal: bool,
    #[serde(default, skip_serializing_if = "Planning::is_usual")]
    pub planning: Planning,
    #[serde(default)]
    pub labels: BTreeSet<String>,
    #[serde(default)]
    pub members: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub milestones: Vec<Milestone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub repeats: Vec<super::Repeat>,
    /// Set when everything was copied to another tracker. This one is closed for changes then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved_to: Option<Moved>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A goal that several issues reach together.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Milestone {
    pub number: u64,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<Time>,
    /// The key of the [`Project`](super::Project) it belongs to with all its issues.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// A calendar date, as with an issue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// Closed and out of the way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<Time>,
    /// Closed for good, also with open issues. The record stays, so that its number never means another one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<Time>,
    /// Who proposed its end, closed it and opened it again, each with their words in `to` (MI-13). Earlier versions keep it and add nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<Event>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Milestone {
    pub(super) fn tell(&mut self, context: &super::Context, field: &str, words: &str) {
        let to = if words.is_empty() { Value::Null } else { Value::from(words) };
        self.history.push(Event { at: context.now, by: context.by(), field: field.into(), from: Value::Null, to, other: Map::new() });
    }

    /// Whoever has proposed to close it, with the evidence. Anything that was open in it since then makes it old.
    pub fn proposed<'a>(&self, issues: impl IntoIterator<Item = &'a Issue>) -> Option<&Event> {
        let last = self.history.last().filter(|event| self.closed.is_none() && event.field == "proposed")?;
        let settled = |issue: &Issue| issue.completed.or(issue.canceled).is_some_and(|at| at <= last.at);
        // What was open in it and has left it since then counts too, or an old proposal would come back by itself.
        let left = |event: &Event| event.field == "milestone" && event.at > last.at && event.from.as_u64() == Some(self.number);
        let own = |issue: &&Issue| issue.milestone == Some(self.number) || issue.history.iter().any(left);
        issues.into_iter().filter(own).all(settled).then_some(last)
    }

    /// Whether it is among those that people look at.
    pub fn is_listed(&self) -> bool {
        self.archived.is_none() && self.removed.is_none()
    }

    pub fn name(&self) -> String {
        format!("M{}", self.number)
    }
}

/// Where a tracker has gone. The settings tell an interrupted move from a second one to another place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    pub name: String,
    pub settings: Map<String, Value>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Tracker {
    pub fn new(key: &str) -> Self {
        use {Actor as A, Category as C};
        let states = [
            (state::BACKLOG, "Backlog", C::Backlog, A::Nobody),
            (state::TODO, "Todo", C::Unstarted, A::Agent),
            (state::IN_PROGRESS, "In Progress", C::Started, A::Agent),
            (state::NEEDS_ATTENTION, "Needs Attention", C::Started, A::Person),
            (state::REVIEW, "Review", C::Started, A::Person),
            (state::MERGING, "Merging", C::Started, A::Person),
            (state::DONE, "Done", C::Completed, A::Nobody),
            (state::CANCELED, "Canceled", C::Canceled, A::Nobody),
            (state::DUPLICATE, "Duplicate", C::Duplicate, A::Nobody),
        ];
        Self {
            format: FORMAT,
            policy: Some(Policy::default()),
            key: key.into(),
            next: 1,
            states: states.map(|(key, name, category, actor)| State { key: key.into(), name: name.into(), category, actor, other: Map::new() }).into(),
            finish_state: state::REVIEW.into(),
            answers_at_terminal: false,
            families: Families::default(),
            planning: Planning::default(),
            repeats: Vec::new(),
            labels: BTreeSet::new(),
            members: BTreeSet::new(),
            milestones: Vec::new(),
            moved_to: None,
            other: Map::new(),
        }
    }

    /// Whether the rules can work with these settings. They name the usual states by their keys, so all of them have to be there.
    pub fn is_sound(&self) -> bool {
        let usual = Self::new("").states;
        let has = |wanted: &State| self.state(&wanted.key).is_some_and(|s| s.category == wanted.category);
        self.valid_policy()
            && usual.iter().all(has)
            && [state::REVIEW, state::MERGING].contains(&self.finish_state.as_str())
            && (1..HIGHEST).contains(&self.next)
    }

    pub fn planned(&self, state: &str) -> bool {
        self.state(state).is_some_and(|s| s.category == Category::Unstarted && s.actor == Actor::Agent)
    }

    pub fn state(&self, key: &str) -> Option<&State> {
        self.states.iter().find(|s| s.key == key)
    }

    /// Sorts what is given out: urgent work, then that of the current sprint, then by milestone if the tracker follows their order, then by
    /// priority. 0 means none and comes after 4.
    pub fn turn(&self, issue: &Issue, now: Time) -> (bool, bool, usize, u8) {
        let priority = issue.priority.wrapping_sub(1);
        if priority == 0 {
            return (false, false, 0, priority);
        }
        let mut open = self.milestones.iter().filter(|m| self.planning.in_order && m.closed.is_none() && m.is_listed());
        let place = issue.milestone.and_then(|number| open.position(|m| m.number == number)).unwrap_or(usize::MAX);
        (true, !self.is_current(issue, now), place, priority)
    }

    pub fn milestone(&self, number: u64) -> Option<&Milestone> {
        self.milestones.iter().find(|m| m.number == number)
    }

    /// The displayed name of a state.
    pub fn state_name<'a>(&'a self, key: &'a str) -> &'a str {
        self.state(key).map_or(key, |s| &s.name)
    }

    /// Issue 17 as `PAY-17`.
    pub fn name(&self, number: u64) -> String {
        format!("{}-{number}", self.key)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Issue {
    pub id: String,
    pub number: u64,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub criteria: Vec<Item>,
    /// The common points that somebody has confirmed or exempted here.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub confirmed: super::Confirmations,
    /// Only tells where it came from. Nothing is looked up there again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<super::Origin>,
    /// The key of the [`super::Repeat`] it began or came from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    /// A key from [`Tracker::states`].
    pub state: String,
    /// 0 none, 1 urgent, 2 high, 3 medium, 4 low.
    pub priority: u8,
    /// How much work it is, on the tracker's scale. `None` is unknown, 0 is nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate: Option<u32>,
    /// A calendar date like 2026-12-31.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// Until then it waits for nobody, although its state says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snoozed: Option<Time>,
    /// The member who answers for the issue, whoever works on it. No claim, release or handover changes it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub labels: BTreeSet<String>,
    /// Number of a [`Milestone`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub milestone: Option<u64>,
    /// The key of a project, only without a milestone. [`Tracker::project_of`] knows both ways.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The number of the [`Sprint`](super::Sprint) somebody has put it into. [`Tracker::sprint_of`] knows in which one it is by now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sprint: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,
    /// Where people have put it among others. See [`super::placed`].
    #[serde(skip_serializing_if = "super::Places::is_empty")]
    pub places: super::Places,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub batch: bool,
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub blocked_by: BTreeSet<u64>,
    /// Stored on both issues.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub related: BTreeSet<u64>,
    /// What the project calls some of these edges.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub named: BTreeSet<super::Named>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplicate_of: Option<u64>,
    /// From its duplicates.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub taken: Vec<super::Taken>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<super::Attachment>,
    #[serde(skip_serializing_if = "Progress::is_empty")]
    pub progress: Progress,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Comment>,
    /// The issue that was made from a comment, by the comment's name, such as `C3`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub became: BTreeMap<String, u64>,
    /// Who has reacted with which sign and when, to a comment by its name or to the `issue`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub reactions: super::Reactions,
    /// Decoded only under its policy marker, otherwise preserved in other (ST-15).
    #[serde(skip_deserializing, rename = "tracker_questions", skip_serializing_if = "super::Journal::is_empty")]
    pub journal: super::Journal,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<Run>,
    pub history: Vec<Event>,
    pub created: Time,
    pub updated: Time,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<Time>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completed: Option<Time>,
    /// Also set for duplicates.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canceled: Option<Time>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Issue {
    /// Until when it is put off, if that is still to come, and why if that was said with it.
    pub fn put_off(&self, now: Time) -> Option<(Time, Option<String>)> {
        let until = self.snoozed.filter(|until| *until > now)?;
        let since = self.history.iter().rfind(|event| event.field == "snoozed").map(|event| (event.at, &event.by));
        let why = self.comments.iter().rfind(|comment| Some((comment.at, &comment.by)) == since).map(|comment| comment.text.clone());
        Some((until, why))
    }

    /// The files that runs of this issue have changed, also under former names. Not what somebody plans or says.
    pub fn touched(&self) -> impl Iterator<Item = String> + '_ {
        let lists = self
            .runs
            .iter()
            .filter_map(|run| run.other.get("changes"))
            .flat_map(|changes| ["added", "edited", "deleted", "renamed"].map(|name| &changes[name]));
        // A renamed one is a pair.
        let paths = lists.filter_map(Value::as_array).flatten().flat_map(|path| path.as_array().map_or_else(|| vec![path], |pair| pair.iter().collect()));
        paths.filter_map(Value::as_str).map(str::to_owned)
    }

    /// Done, and neither canceled nor a duplicate.
    pub fn is_completed(&self) -> bool {
        self.completed.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.completed.is_none() && self.canceled.is_none()
    }

    /// The run working on this issue now. Sub-issues of a batch have none of their own.
    pub fn run(&self) -> Option<&Run> {
        self.runs.last().filter(|run| run.ended.is_none())
    }
}

/// An entry of a checklist.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub text: String,
    #[serde(default)]
    pub done: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub kind: String,
    pub url: String,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plan: Vec<Item>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub next: String,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Progress {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Issue {
    /// The earlier descriptions, oldest first, with the change that replaced each.
    pub fn versions(&self) -> Vec<(&Event, &str)> {
        self.history.iter().filter(|e| e.field == "description").filter_map(|e| Some((e, e.from.as_str()?))).collect()
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Comment {
    pub at: Time,
    pub by: String,
    pub text: String,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Comment {
    /// IS-09. Internal replay evidence survives ordinary edits and stays out of projected comments.
    pub(crate) const HANDOVER: &str = "handover_run";
    pub(crate) const DEPARTURE: &str = "departure";
    pub(crate) const PROGRESS: &str = "progress_receipt";
    /// The request with several edits that it came with, by which a repetition is recognized (BE-03).
    pub(crate) const REQUEST: &str = "request";
    /// Marks what is shown before it is confirmed. It has no number yet, and this is never stored.
    pub(crate) const PREVIEW: &str = "preview";
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub id: String,
    pub member: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    pub machine: String,
    pub started: Time,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<Time>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
    /// Legacy senders used a local sequence as a watermark. New deliveries use exact receipts (NF-03).
    #[serde(default)]
    pub notes_through: u64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Finished,
    Stuck,
    /// Taken away by a person.
    Released,
    /// Past its deadline without a sign of life.
    Expired,
}

/// Description changes retain nonempty old text. A criteria change retains the points that differ. Older events have the field alone (HI-01).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub at: Time,
    pub by: String,
    pub field: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub from: Value,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub to: Value,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Item {
    pub fn new(text: String, done: bool) -> Self {
        Self { text, done, other: Map::new() }
    }
}

impl Link {
    const TITLE: &str = "title";
    /// A file that somebody says they have changed. What runs have changed is with the runs.
    pub const CHANGED: &str = "changed";
    /// A document in the repository that comes from an answer. `Q1` holds the version of the answer it names.
    pub const DECISION: &str = "decision";

    pub fn new(kind: &str, url: String) -> Self {
        Self { kind: kind.into(), url, other: Map::new() }
    }

    pub fn matches(&self, kind: &str, url: &str) -> bool {
        self.kind == kind && self.url == url
    }

    /// Reads a reference, or `[Title](reference)` as in Markdown, also with `<…>` around one that has spaces.
    pub fn named(text: &str) -> Result<Self, String> {
        let named = text.trim().strip_prefix('[').and_then(|rest| rest.strip_suffix(')')).and_then(|rest| rest.split_once("]("));
        let Some((title, url)) = named else {
            return if text.trim().is_empty() { Err("a reference must not be empty".into()) } else { Ok(Self::new("other", text.into())) };
        };
        let (title, url) = (title.trim(), url.trim());
        let url = url.strip_prefix('<').and_then(|url| url.strip_suffix('>')).unwrap_or(url);
        if title.is_empty() || url.is_empty() || title.contains('\n') {
            return Err(format!("{text:?} needs a title and a reference: [Title](reference)"));
        }
        let mut link = Self::new("other", url.into());
        link.other.insert(Self::TITLE.into(), title.into());
        Ok(link)
    }

    pub fn title(&self) -> Option<&str> {
        self.other.get(Self::TITLE).and_then(Value::as_str)
    }

    /// As somebody would write it.
    pub fn text(&self) -> String {
        self.title().map_or_else(|| self.url.clone(), |title| format!("[{title}]({})", self.url))
    }
}

// ST-12. The previous CLI formatted nested editor snapshots and submitted links with Debug. An empty extension
// map must not change the lookup spelling of an interrupted command. New keys use the serialized values.
macro_rules! compatible_debug {
    ($name:ident { $($field:ident),+ }) => {
        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                let Self { $($field,)* other } = self;
                let mut out = f.debug_struct(stringify!($name));
                $(out.field(stringify!($field), $field);)*
                if !other.is_empty() {
                    out.field("other", other);
                }
                out.finish()
            }
        }
    };
}

compatible_debug!(Item { text, done });
compatible_debug!(Link { kind, url });
compatible_debug!(Progress { plan, notes, next });
compatible_debug!(Comment { at, by, text });
compatible_debug!(Event { at, by, field, from, to });
