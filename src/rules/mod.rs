//! What a command does to the issues, `docs/specs/issues.md` and `docs/specs/batches.md`.
//!
//! Everything here is a pure function of the stored records and a [`Context`]. Clock, random IDs, files and network belong to the caller, because a command may be applied again to a newer state.

mod acceptance;
mod agent;
mod alike;
mod allocation;
mod bulk;
mod common;
mod compare;
mod decide;
mod discussion;
mod families;
mod files;
mod guard;
mod import;
mod input;
mod join;
mod labels;
mod mentions;
mod merges;
mod milestones;
mod mine;
mod naming;
mod obstacle;
mod originals;
mod overlap;
mod overlay;
mod overview;
mod people;
mod places;
mod planning;
mod problems;
pub(crate) mod progress;
mod projects;
mod questions;
mod records;
mod repair;
mod repeats;
mod selection;
mod settings;
mod sprints;
mod states;
mod stats;
mod steps;
mod templates;
mod undo;
pub(crate) mod upgrade;
mod visits;
mod vocabulary;
mod work;

pub use crate::time::Time;
pub use agent::{
    Claimed, Following, Handover, Note, NoteInput, Part, Selecting, Waiting, Which, claim, claim_all, claim_from_attempt, claim_matching, claimed_with,
    ended_claim, expire, finish, finish_and_claim, finish_many, later, note, numbered, points, record, share, stuck, take_over, texts,
};
pub use alike::{Alike, alike};
pub use bulk::{Changed, Created, Edits, Finished, Handovers, MAX as MOST_EDITS, Plan, create_many, set_many};
pub use common::{CommonEdit, CommonPoint, Confirm, Confirmations, Mark, edit_common};
pub use compare::compare;
pub use discussion::{Reactions, Remark, Said, comment_with, react};
pub use families::Families;
pub use files::{Attachment, FileEdit, NO_FILES, NewFile, needed as needed_files};
pub use guard::revision;
pub use import::{Foreign, HERE, Import, Imported, Withdrawn, arrivals, import, read as read_import, withdraw};
pub use join::joined;
pub use work::confirmed;

/// The event for who has filed an imported issue elsewhere. "created" would say that it had its present state since then.
pub(crate) const FILED: &str = "filed";
pub use decide::{Item as ToDecide, Kind as Waits, Proposed, Totals, to_decide};
pub use labels::{LabelBasis, LabelGroup, LabelMode, define_labels};
pub use mentions::mentions;
pub use merges::Taken;
pub use milestones::{MilestoneEdit, Removal, carried, create_milestone, edit_milestone, milestone_number, milestone_progress, named, to_close};
pub use mine::{Concern, Mine, Read, mine, news};
pub use naming::{Edge, Named, OWN_WORDS, Relates, RelationEdit, RelationName, edit_relation};
pub use obstacle::{Action, Obstacle, OpenPoints, Possible, Reason, possible};
pub use overlap::{Overlap, Unmerged, begun, overlaps};
pub(crate) use overlay::Overlay;
pub use overview::{Availability, Impact, availability, impact};
pub use people::{
    Description, Edit, New, Points, answer, close, comment, create, create_and_claim, create_from_attempt, edit, edit_all, find, ready, ready_matching,
    release, set_finish_state, state_key, states_named, waiting, without_effect,
};
pub use people::{PRIORITIES, priority};
pub use places::{Move, Place, Places, Side, Within, placed};
pub use planning::{Planning, SCALES, days_after, days_until, distance, due, estimated, overdue};
pub use problems::{KINDS as PROBLEMS, Problems, Quiet, problems, quiet_claims};
pub use projects::{Project, ProjectEdit, edit_project, project_progress};
pub use questions::{Answer, Asking, Decisions, Journal, Question, Receipt, Reply, Voice, answer_question, ask};
pub use records::*;
pub use repair::{Found, Traces, accept_lost, damaged, missing_issues, repair, unreadable, without_original_id};
pub use repeats::{Again, Every, Repeat, RepeatEdit, Standing, change_repeat, create_due, original, start_repeat};
pub use selection::{LabelScope, Left, Queue, Resolved as ResolvedLabels};
pub use settings::{Settings, set_settings, unless_changed};
pub use sprints::{Amount, Capacity, Sprint, SprintEdit, SprintReport, Sprints, edit_sprints, sprint_days, sprint_report};
pub use states::{Arrivals, StateEdit, StateInfo, actor_word, begins, category_word, edit_state, stage};
pub use stats::{Stats, Tokens, stats};
pub use steps::{Loose, Order, SCHEDULED, Step, WAITS, by_state, by_turn, files_of, loose, order, together};
pub use templates::{Asked, Form, Origin, Template, define_template};
pub use undo::{Moment, Undone, undo};
pub use visits::{Visit, entered, undecided, visits};
pub use vocabulary::{LabelEdit, LabelInfo, Retirement, edit_label, label_impact, retire_label, word};
pub use work::{ANOTHER_VERSION, missing, of_another_version, settings};

use crate::storage::{Change, Error, Result};
use serde_json::Value;

/// The records a command is applied to.
pub trait View {
    fn record(&self, path: &str) -> Result<Option<Value>>;
    /// All issues that are neither completed nor canceled.
    fn open_issues(&self) -> Result<Vec<Value>>;
    fn all_issues(&self) -> Result<Vec<Value>>;
    /// A reset legacy counter cannot make a gap below a surviving record available (RP-15).
    fn highest_number(&self) -> Result<u64> {
        Ok(self.all_issues()?.iter().filter_map(|i| i["number"].as_u64()).max().unwrap_or(0))
    }
    /// A surviving record outside the issued ranges is evidence of stale settings, even below the counter.
    fn allocations_match(&self, tracker: &Tracker) -> Result<bool> {
        Ok(self.all_issues()?.iter().all(|i| i["number"].as_u64().is_some_and(|n| tracker.was_issued(n))))
    }
    /// Plausible targets with no surviving record, including links on closed issues.
    fn missing_references(&self) -> Result<Vec<u64>> {
        let records = self.all_issues()?;
        let known: std::collections::BTreeSet<_> = records.iter().filter_map(|i| i["number"].as_u64()).collect();
        Ok(records.iter().flat_map(allocation::references).filter(|n| !known.contains(n)).collect())
    }
    /// A run keeps its identity after closure, when the issue leaves the open set.
    fn with_run(&self, id: &str) -> Result<Vec<Value>> {
        Ok(self.all_issues()?.into_iter().filter(|i| i["runs"].as_array().is_some_and(|runs| runs.iter().any(|r| r["id"] == id))).collect())
    }
    fn children(&self, parent: u64) -> Result<Vec<Value>>;
    /// Return all matches so that a damaged duplicate cannot stand in for the original.
    fn with_id(&self, id: &str) -> Result<Vec<Value>>;
    /// Match each possible position as well as a stamp whose issue ID was damaged (BC-03).
    fn creation_records(&self, key: &str, ids: &[String]) -> Result<Vec<Value>> {
        Ok(self
            .all_issues()?
            .into_iter()
            .filter(|r| r["creation_plan"]["key"] == key || r["id"].as_str().is_some_and(|id| ids.iter().any(|known| known == id)))
            .collect())
    }
    /// The digest of the edits that were stored under this request (BE-03).
    fn accepted_request(&self, request: &str) -> Result<Option<String>> {
        let records = self.all_issues()?;
        let mut events = records.iter().filter_map(|r| r["history"].as_array()).flatten();
        let event = events.find(|e| e["request"] == request).map(|e| e["edits"].as_str().unwrap_or_default().to_owned());
        // Answers and comments leave no event, so they carry the request themselves.
        let questions = records.iter().filter_map(|r| r["tracker_questions"]["entries"].as_array()).flatten();
        let answers = questions.filter_map(|q| q["answers"].as_array()).flatten().map(|answer| &answer["command"]);
        let comments = records.iter().filter_map(|r| r["comments"].as_array()).flatten().map(|comment| &comment[Comment::REQUEST]);
        let mut carried = answers.chain(comments).filter_map(|text| text.as_str()?.split_once(':'));
        Ok(event.or_else(|| carried.find(|(known, _)| *known == request).map(|(_, digest)| digest.to_owned())))
    }
    /// Could a missing or damaged record hide an earlier creation or claim? A projection can avoid loading bodies here.
    fn identities_complete(&self, tracker: &Tracker) -> Result<bool> {
        let records = self.all_issues()?;
        if tracker.last_issued() + 1 != tracker.next || records.len() as u64 != tracker.issued_count() {
            return Ok(false);
        }
        let mut ids = std::collections::BTreeSet::new();
        for issue in &records {
            let (Some(n), Some(id)) = (issue["number"].as_u64(), issue["id"].as_str()) else { return Ok(false) };
            if !tracker.was_issued(n) || !known_id(id, n) || !ids.insert(id) || self.record(&format!("issues/{n}"))?.as_ref() != Some(issue) {
                return Ok(false);
            }
        }
        Ok(self.missing_references()?.is_empty())
    }
}

/// Which issue keeps `identities_complete` from being true, and what helps. It loads every issue, so ask only for a refusal (BC-03).
pub(crate) fn uncertain_identity(view: &dyn View, tracker: &Tracker) -> Result<(String, String)> {
    let unknown = || ("a damaged or missing issue".into(), "Run trk doctor".into());
    // An unreadable issue stops this lookup, and that is exactly what doctor names. It must not hide the refusal.
    let Ok(records) = view.all_issues() else { return Ok(unknown()) };
    let numbers: std::collections::BTreeSet<u64> = records.iter().filter_map(|i| i["number"].as_u64()).collect();
    // First, because doctor has nothing left to repair there and would send the caller in a circle.
    if let Some(n) = numbers.iter().find(|n| records.iter().any(|i| i["id"] == format!("repaired-{n}"))) {
        return Ok((format!("{}, whose original ID is lost,", tracker.name(*n)), "Run trk doctor".into()));
    }
    let Some(first) = tracker.issued_numbers().find(|n| !numbers.contains(n)) else {
        return Ok(unknown());
    };
    if tracker.policy.is_some() {
        return Ok((format!("{}, which is missing,", tracker.name(first)), "Run trk doctor --repair".into()));
    }
    // Ranges can span nearly all numbers, so the end is not searched one by one.
    let last = numbers.range(first..).next().map_or(tracker.next, |n| *n) - 1;
    let gap = if first == last { tracker.name(first) } else { format!("{} to {}", tracker.name(first), tracker.name(last)) };
    Ok((format!("an issue lost at {gap}"), "Restore it, or confirm unused numbers with trk upgrade --map".into()))
}

pub(crate) fn known_id(id: &str, number: u64) -> bool {
    if id.starts_with("imported-") {
        return id == format!("imported-{number}");
    }
    new_id(id)
}

fn new_id(id: &str) -> bool {
    uuid::Uuid::try_parse(id).is_ok_and(|value| !value.is_nil() && value.hyphenated().to_string() == id)
}

/// What the rules decided for one command on one state.
#[derive(Clone, Debug, PartialEq)]
pub enum Decision<T> {
    Change(Vec<Change>, T),
    /// The command is already fulfilled, so nothing needs storing.
    Nothing(T),
    Refuse(Refusal),
}

impl<T> Decision<T> {
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Decision<U> {
        match self {
            Self::Change(changes, found) => Decision::Change(changes, change(found)),
            Self::Nothing(found) => Decision::Nothing(change(found)),
            Self::Refuse(refusal) => Decision::Refuse(refusal),
        }
    }
}

/// Exact values included in a refusal. A later sync can change the record before the reply reaches the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Correction {
    Claim(u64, String),
    Description(u64, String),
    Criteria(u64, Vec<String>),
    Answers(u64, Decisions),
    Milestone(u64, String),
    /// By the key of the project, with its goal.
    Project(String, String),
    /// The conflicting choice is in the refusal. Only delivery lets a new command start with the updated basis.
    Labels,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub reason: String,
    pub shown: Vec<Correction>,
    /// The entries at fault of a request with several, each with its own reason.
    pub entries: Vec<(String, String)>,
}

impl From<String> for Refusal {
    fn from(reason: String) -> Self {
        Self { reason, shown: Vec::new(), entries: Vec::new() }
    }
}

impl From<&str> for Refusal {
    fn from(reason: &str) -> Self {
        reason.to_owned().into()
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.reason)
    }
}

/// The same actor on every attempt, with the time this revision was evaluated.
#[derive(Clone, Debug)]
pub struct Context {
    pub now: Time,
    pub member: String,
    pub agent: Option<String>,
    pub machine: String,
    /// What runs of this machine have used, as far as it was counted from their beginning (BU-80). A run takes it along when it ends.
    pub used: std::collections::BTreeMap<String, crate::usage::Tokens>,
}

impl Context {
    /// How this person or agent appears in history and comments.
    pub fn by(&self) -> String {
        match &self.agent {
            Some(agent) => format!("{} ({agent})", self.member),
            None => self.member.clone(),
        }
    }
}

/// Whether `by` is this member or an agent of theirs. A name can hold spaces. It says who spoke and gives nobody a right.
pub fn is_from(by: &str, member: &str) -> bool {
    by.strip_prefix(member).is_some_and(|rest| rest.is_empty() || rest.starts_with(" (") && rest.ends_with(')'))
}

/// Names a run together with the issue or batch it has claimed.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRef {
    pub id: String,
    pub issue: u64,
}

/// Why a command ends early.
enum Stop {
    Refused(Refusal),
    Storage(Error),
}

impl From<String> for Stop {
    fn from(reason: String) -> Self {
        Self::Refused(reason.into())
    }
}

impl From<Refusal> for Stop {
    fn from(reason: Refusal) -> Self {
        Self::Refused(reason)
    }
}

impl From<Error> for Stop {
    fn from(error: Error) -> Self {
        Self::Storage(error)
    }
}

type Rule<T> = std::result::Result<T, Stop>;

fn refuse<T>(reason: impl Into<String>) -> Rule<T> {
    Err(Stop::Refused(reason.into().into()))
}

fn correct<T>(reason: String, shown: impl IntoIterator<Item = Correction>) -> Rule<T> {
    Err(Stop::Refused(Refusal { shown: shown.into_iter().collect(), ..reason.into() }))
}

/// Runs a rule on a work area and turns what it changed into a decision.
fn decide<T>(view: &dyn View, context: &Context, rule: impl FnOnce(&mut work::Work) -> Rule<T>) -> Result<Decision<T>> {
    let attempt = || {
        let mut work = work::Work::new(view, context)?;
        let result = rule(&mut work)?;
        families::settle(&mut work, false)?;
        projects::settle(&mut work);
        acceptance::check(&mut work)?;
        Ok((work.changes()?, result))
    };
    match attempt() {
        Ok((changes, result)) if changes.is_empty() => Ok(Decision::Nothing(result)),
        Ok((changes, result)) => Ok(Decision::Change(changes, result)),
        Err(Stop::Refused(reason)) => Ok(Decision::Refuse(reason)),
        Err(Stop::Storage(error)) => Err(error),
    }
}
