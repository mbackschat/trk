//! Different changes of several issues in one change.
use super::{
    Fields, MAX, Problems, Row,
    creation::{Arriving, Identity, personal, with_issues},
    existing, hash,
};
use crate::{
    rules::{Context, Decision, Edit, Issue, Reply, Rule, Stop, Tracker, View, decide, people, refuse, state_key, work::Work},
    storage::Result,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub(super) fn handovers(nothing: &str) -> String {
    format!(r#"{nothing}. Handovers go to trk finish-many: {{"issues":[{{"id":17,"summary":"what changed and how you checked it"}}]}}"#)
}

/// Different changes to several existing issues, stored together (BE-01 to BE-04).
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Edits {
    #[serde(default)]
    pub request: String,
    /// New ones, as in a [`Plan`]. The edits can name them as `@ref`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    issues: Vec<Row>,
    #[serde(default)]
    edits: Vec<Row>,
    /// See [`Edit::held`]. No part of the request.
    #[serde(skip)]
    pub held: Vec<String>,
    /// These are rules of the project, so a lead whose turn it was in a queue gives way (TG-03).
    #[serde(skip)]
    pub by_rule: bool,
    /// The points of each issue as this session has read them, for `met`. No part of the request.
    #[serde(skip)]
    pub seen: BTreeMap<u64, Vec<String>>,
    /// The descriptions as this session has read them, for a new one.
    #[serde(skip)]
    pub read: BTreeMap<u64, String>,
}

/// Several handovers, each with evidence of its own (HM-01). Without a request key: the claim and the summary identify a repetition.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handovers {
    pub issues: Vec<Finished>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finished {
    id: Value,
    pub summary: String,
    #[serde(default)]
    pub met: Vec<crate::rules::Mark>,
    pub pr: Option<String>,
}

impl Finished {
    pub fn id(&self) -> String {
        self.id.as_str().map_or_else(|| self.id.to_string(), str::to_owned)
    }
}

impl Handovers {
    pub fn read(text: &str) -> std::result::Result<Self, String> {
        let example = r#"{"issues":[{"id":17,"summary":"what changed and how you checked it","met":[1,2]}]}"#;
        // Nothing else is in the request, so the list alone says the same.
        let list = text.trim_start().starts_with('[').then(|| format!(r#"{{"issues":{text}}}"#));
        let read = serde_json::from_str::<crate::rules::input::Object<Self>>(list.as_deref().unwrap_or(text))
            .map_err(|e| {
                // The form alone would turn a change of the priority into a handover.
                let edits = serde_json::from_str::<Value>(text).is_ok_and(|body| body.get("edits").is_some());
                let why = if edits { "\"edits\" are for trk set-many. For a handover:".into() } else { format!("{e}. Expected") };
                format!("nothing handed over. {why} {example}")
            })?
            .0;
        if !(1..=MAX).contains(&read.issues.len()) {
            return Err(format!("nothing handed over. Give 1 to {MAX} issues in one request"));
        }
        Ok(read)
    }
}

pub(super) const NO_CHANGE: &str = "nothing changed";

#[derive(Clone, Debug)]
pub struct Changed {
    pub tracker: Tracker,
    pub replayed: bool,
    /// New ones by their names in the request.
    pub created: Vec<(String, Issue)>,
    /// Those with a new description from this caller.
    pub rewritten: Vec<u64>,
    pub issues: Vec<Issue>,
}

impl Edits {
    pub fn read(text: &str) -> std::result::Result<Self, String> {
        let mut edits = serde_json::from_str::<crate::rules::input::Object<Self>>(text).map_err(|e| format!("{NO_CHANGE}. {e}"))?.0;
        // The other two commands call their rows issues, and one that exists can only be edited. As the same request, whichever name it has.
        let (known, new): (Vec<Row>, Vec<Row>) = std::mem::take(&mut edits.issues).into_iter().partition(|row| row.has("id") && !row.has("ref"));
        edits.issues = new;
        edits.edits.splice(0..0, known);
        existing(&edits.issues, NO_CHANGE, "belongs under \"edits\"")?;
        if edits.edits.iter().any(|row| row.has("summary")) {
            return Err(handovers(NO_CHANGE));
        }
        if !(1..=MAX).contains(&(edits.edits.len() + edits.issues.len())) {
            return Err(format!("give 1 to {MAX} edits in one request"));
        }
        Ok(edits)
    }

    /// The issues whose points are confirmed or whose text is replaced, as the request names them.
    pub fn reading(&self) -> impl Iterator<Item = String> {
        self.edits.iter().filter(|row| row.has("met") || row.has("description")).filter_map(|row| Some(name_of(row.0.get("id")?)))
    }

    /// The points that each issue gets, as the request names it.
    pub fn added(&self) -> impl Iterator<Item = (String, Vec<String>)> {
        let texts = |row: &Row| Some(row.0.get("add_criteria")?.as_array()?.iter().filter_map(|text| Some(text.as_str()?.to_owned())).collect());
        self.edits.iter().filter_map(move |row| Some((name_of(row.0.get("id")?), texts(row)?)))
    }

    fn receipt(&self, member: &str) -> crate::rules::work::Receipt {
        let digest = match self.issues.is_empty() {
            true => personal(&self.edits, member, hash(&(1, &self.edits))),
            false => self.identity(member).digest,
        };
        crate::rules::work::Receipt { request: hash(&("set-many", 1, &self.request))[..16].into(), digest: digest[..16].into() }
    }

    fn identity(&self, member: &str) -> Identity {
        let digest = personal(self.issues.iter().chain(&self.edits), member, hash(&(2, &self.issues, &self.edits)));
        Identity::new("set-many", &self.request, digest)
    }
}

/// Numbers and names are both allowed.
pub(super) fn name_of(id: &Value) -> String {
    id.as_str().map_or_else(|| id.to_string(), str::to_owned)
}

/// Validates all edits against one state and stores all or none. An accepted request is recognized by its events, from any clone.
pub fn set_many(view: &dyn View, context: &Context, edits: &Edits, all_errors: bool) -> Result<Decision<Changed>> {
    decide(view, context, |work| {
        let mut problems = Problems::new(false);
        let receipt = edits.receipt(&context.member);
        if edits.request.trim().is_empty() || edits.request.contains(char::is_control) {
            problems.add("request", r#"give a nonempty single-line key. Expected {"request":"key","edits":[{"id":17,"priority":"high"}]}"#);
        }
        let accepted = work.view.accepted_request(&receipt.request)?;
        let identity = edits.identity(&context.member);
        // Without new issues, a stamp can only come from another request with this key.
        let made = match edits.issues.is_empty() {
            true => !work.view.creation_records(&identity.key, &identity.ids)?.is_empty(),
            false => false,
        };
        if made || accepted.as_ref().is_some_and(|digest| *digest != receipt.digest) {
            return refuse(format!("{NO_CHANGE}. Request {:?} was accepted with other edits. Use a new key", edits.request));
        }
        let found = if edits.issues.is_empty() || problems.rows() > 0 { None } else { identity.recover(work, &edits.request, &edits.issues)? };
        let replayed = accepted.is_some() || found.is_some();
        let arriving = if replayed { None } else { Some(Arriving::reserve(work, &edits.issues, &identity)?) };
        let locals = arriving.as_ref().map(|arriving| arriving.locals.clone()).unwrap_or_default();
        if let Some(arriving) = arriving.as_ref().filter(|_| !edits.issues.is_empty()) {
            problems.refs = true;
            problems.provisional = arriving.provisional(work);
        }
        let mut changes: BTreeMap<u64, Asked> = BTreeMap::new();
        let mut order = Vec::new();
        for (i, row) in edits.edits.iter().enumerate() {
            let place = if edits.issues.is_empty() { format!("row {}", i + 1) } else { format!("edit {}", i + 1) };
            let mut fields = Fields { row, name: place, problems: &mut problems };
            let Some(id) = row.0.get("id").map(name_of) else {
                fields.error("give the id of an existing issue");
                continue;
            };
            let Some(number) = fields.target(work, &BTreeMap::new(), "id", &id)? else { continue };
            order.push(number);
            if replayed {
                continue;
            }
            fields.name = work.name(number);
            let known = fields.problems.rows();
            let edit = fields.change(work, &locals, number, edits)?;
            let answers = fields.answers();
            if order.iter().filter(|n| **n == number).count() > 1 {
                fields.error("is given twice. Join its changes in one entry");
            }
            // Applying a faulty edit would only name the same fault again in other words.
            if fields.problems.rows() == known {
                changes.insert(number, Asked { name: work.name(number), edit, answers });
            }
        }
        // They depend on what the other edits make of priorities and parents, and on each other as they were written.
        let mut moves = Vec::new();
        for number in &order {
            moves.extend(changes.get_mut(number).and_then(|asked| Some((*number, asked.name.clone(), asked.edit.place.take()?))));
        }
        let mut created = found.unwrap_or_default();
        if let Some(arriving) = arriving {
            // Removals first, or two edits that turn a dependency around would look like a loop in between.
            for (&number, Asked { edit, .. }) in &mut changes {
                crate::rules::naming::take_away(work, number, edit)?;
                for gone in [&mut edit.not_blocked_by, &mut edit.not_relates, &mut edit.not_blocks] {
                    gone.clear();
                }
                edit.not_names.clear();
            }
            // Answers and comments carry the request, as events do in the end.
            work.receipt = Some(receipt);
            // Parts before what they belong to, because accepting a batch asks for the points of its parts.
            let mut turns = Vec::new();
            for &number in changes.keys() {
                turns.push((std::cmp::Reverse(work.depth(number)?), number));
            }
            turns.sort_unstable();
            for (_, number) in turns {
                let Asked { name, edit, answers } = &changes[&number];
                match apply(work, number, edit, answers) {
                    Err(Stop::Refused(problem)) => problems.correct(name, problem),
                    result => result?,
                }
            }
            // After the edits, because a sub-issue takes over what its parent has then.
            created = arriving.settle(work, &mut problems)?;
            for (number, name, place) in moves.iter().filter(|_| problems.rows() == 0).collect::<Vec<_>>() {
                match crate::rules::places::put(work, *number, place) {
                    Err(Stop::Refused(problem)) => problems.correct(name, problem),
                    result => result?,
                }
            }
            // A batch takes its parts along, and a project can let parents and parts close each other. One entry can so undo another, and nobody
            // may be told that both have happened (BE-07).
            if problems.rows() == 0 {
                crate::rules::families::settle(work, false)?;
            }
            for (&number, Asked { name, edit, .. }) in changes.iter().filter(|(_, asked)| asked.edit.state.is_some()) {
                let now = work.issue(number)?.state.clone();
                let wanted = edit.state.as_deref().map(|state| state_key(&work.tracker, state));
                if problems.rows() == 0 && wanted.is_some_and(|wanted| wanted.is_ok_and(|wanted| wanted != now)) {
                    let now = work.tracker.state_name(&now).to_owned();
                    problems.add(name, format!("would end in {now} because of another entry. Leave out the state of one of them"));
                }
            }
            problems.result(all_errors)?;
        }
        let rewritten = changes.iter().filter(|(_, asked)| asked.edit.description.is_some()).map(|(number, _)| *number).collect();
        let issues = order.into_iter().map(|n| work.issue(n).cloned()).collect::<Rule<_>>()?;
        Ok(Changed { tracker: work.tracker.clone(), replayed, created: with_issues(work, created)?, rewritten, issues })
    })
}

/// What one entry wants for an existing issue.
struct Asked {
    name: String,
    edit: Edit,
    answers: Vec<(usize, Reply)>,
}

pub(super) fn apply(work: &mut Work, number: u64, edit: &Edit, answers: &[(usize, Reply)]) -> Rule<()> {
    let command = work.receipt.as_ref().expect("a request with several edits").command();
    for (question, reply) in answers {
        crate::rules::questions::answered(work, number, *question, reply, &command)?;
    }
    people::apply(work, number, edit)
}
