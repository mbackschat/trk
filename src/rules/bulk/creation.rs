//! Several new issues in one change, recognized when the request comes again.
use super::{Fields, MAX, Problems, Row, existing, hash, valid_ref};
use crate::{
    rules::{
        Context, Decision, Edit, Issue, Rule, Stop, Tracker, View, decide, people, refuse,
        work::{Work, path_between},
    },
    storage::Result,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const STAMP: &str = "creation_plan";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    #[serde(default)]
    pub request: String,
    issues: Vec<Row>,
}

/// A single row outside a plan, with everything that is wrong in it.
pub fn draft(work: &mut Work, row: &Row) -> Rule<(Edit, Vec<String>)> {
    let mut problems = Problems::new(true);
    let (edit, _) = Fields { row, name: String::new(), problems: &mut problems }.read(work, &BTreeMap::new())?;
    let choices = problems.choices.into_iter().map(|(kind, (_, values))| format!("valid {kind} values: {values}"));
    Ok((edit, problems.causes.into_iter().map(|(text, _)| text).chain(choices).collect()))
}

/// One result per entry, in submission order, even when parents follow their children.
#[derive(Clone, Debug)]
pub struct Created {
    pub tracker: Tracker,
    pub replayed: bool,
    pub issues: Vec<(String, Issue)>,
}

impl Plan {
    pub(crate) fn missing_request(&self) -> bool {
        self.request.trim().is_empty() || self.request.contains(char::is_control)
    }

    pub fn read(text: &str) -> std::result::Result<Self, String> {
        let plan = serde_json::from_str::<crate::rules::input::Object<Self>>(text)
            .map_err(|e| {
                let elsewhere = if e.to_string().starts_with("unknown field `edits`") { ". Changes to existing issues go to trk set-many" } else { "" };
                format!("no issues created. {e}{elsewhere}")
            })?
            .0;
        existing(&plan.issues, "no issues created", "is changed with trk set-many")?;
        if !(1..=MAX).contains(&plan.issues.len()) {
            return Err(format!("give 1 to {MAX} issues in one plan"));
        }
        Ok(plan)
    }
}

// Positions, unlike refs and their contents, are known before validating a retry with a different payload.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stamp {
    version: u8,
    key: String,
    digest: String,
    position: usize,
    count: usize,
    local: String,
}

pub fn identifier(key: &str, position: usize) -> String {
    let digest = Sha256::digest(format!("{key}:{position}"));
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&digest[..16]);
    uuid::Builder::from_custom_bytes(bytes).into_uuid().to_string()
}

/// "me" is somebody else in the request of another member.
pub(super) fn personal<'a>(rows: impl IntoIterator<Item = &'a Row>, member: &str, digest: String) -> String {
    let me = |row: &Row| ["assignee", "lead"].iter().any(|field| row.0.get(*field).and_then(Value::as_str).is_some_and(|name| name.eq_ignore_ascii_case("me")));
    if rows.into_iter().any(me) { hash(&(digest, member)) } else { digest }
}

pub(super) struct Identity {
    pub(super) key: String,
    pub(super) digest: String,
    pub(super) ids: Vec<String>,
}

impl Identity {
    pub(super) fn new(command: &str, request: &str, digest: String) -> Self {
        // The empty place belongs to the key of every stored request.
        let key = hash(&(command, 1, None::<&str>, request));
        let ids = (0..MAX).map(|pos| identifier(&key, pos)).collect();
        Self { key, digest, ids }
    }

    /// The names and numbers that this request has created, if it was accepted before.
    pub(super) fn recover(&self, work: &mut Work, request: &str, rows: &[Row]) -> Rule<Option<Vec<(String, u64)>>> {
        let damaged = || format!("incomplete or conflicting records for request {request:?}. Run trk doctor and reconcile the original issues");
        let mut found = BTreeMap::new();
        let mut proof = None;
        let mut names = BTreeSet::new();
        for record in work.view.creation_records(&self.key, &self.ids)? {
            let stamp: Stamp = serde_json::from_value(record[STAMP].clone()).map_err(|_| damaged())?;
            let n = record["number"].as_u64().ok_or_else(damaged)?;
            let issue = work.issue(n)?;
            if issue.id == format!("repaired-{n}") {
                return refuse(format!("{} was created by request {request:?} and has lost its original ID. Run trk doctor", work.name(n)));
            }
            let evidence = (stamp.count, stamp.digest);
            if stamp.version != 1
                || stamp.key != self.key
                || !valid_ref(&stamp.local)
                || !names.insert(stamp.local.clone())
                || self.ids.get(stamp.position) != Some(&issue.id)
                || !work.tracker.was_issued(n)
                || proof.get_or_insert_with(|| evidence.clone()) != &evidence
                || found.insert(stamp.position, (stamp.local, n)).is_some()
            {
                return refuse(damaged());
            }
        }
        let Some((count, digest)) = proof else {
            if !work.view.identities_complete(&work.tracker)? {
                let (cause, remedy) = crate::rules::uncertain_identity(work.view, &work.tracker)?;
                return refuse(format!(
                    "{cause} could hide request {request:?}. {remedy}. Or look for its titles with trk ls --all TEXT and add what is missing with trk new"
                ));
            }
            return Ok(None);
        };
        if count != found.len() || !found.keys().copied().eq(0..count) || digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) {
            return refuse(damaged());
        }
        if digest != self.digest {
            let mut reason = format!("request {request:?} already created a different plan. Repeat the original input or use a new key for separate work");
            for (name, n) in found.values() {
                reason += &format!("\n{} {name}", work.name(*n));
            }
            return refuse(reason);
        }
        if count != rows.len() || found.values().zip(rows).any(|((name, _), row)| Some(name.as_str()) != row.local()) {
            return refuse(damaged());
        }
        Ok(Some(found.into_values().collect()))
    }
}

/// A parent supplies defaults only on first creation. Blockers can point in either direction (BC-01).
fn parent_order(entries: &BTreeMap<u64, (String, Edit)>, problems: &mut Problems) -> Vec<u64> {
    let mut order = Vec::new();
    for &start in entries.keys() {
        let mut path = Vec::new();
        let mut n = start;
        while let Some((_, edit)) = entries.get(&n) {
            if order.contains(&n) {
                break;
            }
            if let Some(i) = path.iter().position(|k| *k == n) {
                path.push(n);
                problems.cycle("parent loop", &path[i..], entries);
                break;
            }
            path.push(n);
            let Some(parent) = edit.parent.flatten() else { break };
            n = parent;
        }
        order.extend(path.into_iter().rev());
    }
    order
}

/// Open children hold their ordinary parent, just as in Work::waits. No new row is itself a batch.
/// Use one witness per uncovered blocker edge. Listing every possible loop can take exponential space.
fn local_waits(entries: &BTreeMap<u64, (String, Edit)>, open: &BTreeSet<u64>, problems: &mut Problems) {
    let mut waits = BTreeMap::<u64, BTreeSet<u64>>::new();
    let mut blockers = BTreeSet::new();
    for &n in open {
        let edit = &entries[&n].1;
        if let Some(parent) = edit.parent.flatten().filter(|p| open.contains(p)) {
            waits.entry(parent).or_default().insert(n);
        }
        for &b in edit.blocked_by.iter().filter(|b| open.contains(b)) {
            waits.entry(n).or_default().insert(b);
            blockers.insert((n, b));
        }
    }
    while let Some((n, b)) = blockers.pop_first() {
        let mut path = vec![n];
        if b == n {
            path.push(n);
        } else if let Some(rest) = path_between(&waits, b, n) {
            for pair in rest.windows(2) {
                blockers.remove(&(pair[0], pair[1]));
            }
            path.extend(rest);
        } else {
            continue;
        }
        problems.cycle("blocker loop", &path, entries);
    }
}

/// The new issues of one request while it is judged.
pub(super) struct Arriving<'a> {
    rows: &'a [Row],
    numbers: Vec<u64>,
    /// By the name that only this request uses.
    pub(super) locals: BTreeMap<&'a str, u64>,
}

impl<'a> Arriving<'a> {
    /// All of them exist before the first one is read, because references can point in either direction.
    pub(super) fn reserve(work: &mut Work, rows: &'a [Row], identity: &Identity) -> Rule<Self> {
        let (mut numbers, mut locals) = (Vec::new(), BTreeMap::new());
        for (i, row) in rows.iter().enumerate() {
            let name = row.local().unwrap_or_default();
            let stamp = Stamp { version: 1, key: identity.key.clone(), digest: identity.digest.clone(), position: i, count: rows.len(), local: name.into() };
            let mut issue = Issue { id: identity.ids[i].clone(), state: work.tracker.first_state(work.context), ..Issue::default() };
            issue.other.insert(STAMP.into(), json!(stamp));
            let n = work.add(issue)?;
            if !name.is_empty() {
                locals.insert(name, n);
            }
            numbers.push(n);
        }
        Ok(Self { rows, numbers, locals })
    }

    /// Reads all of them and fills them in, unless something is wrong with one.
    pub(super) fn settle(&self, work: &mut Work, problems: &mut Problems) -> Rule<Vec<(String, u64)>> {
        let known = problems.rows();
        let mut entries = BTreeMap::new();
        let mut open_rows = BTreeSet::new();
        let mut filled = BTreeMap::new();
        for (i, (row, &n)) in self.rows.iter().zip(&self.numbers).enumerate() {
            let place = format!("row {}", i + 1);
            let local = match row.local() {
                None => {
                    problems.add(&place, "give a nonempty ref without whitespace or a leading @");
                    None
                }
                Some(local) if self.rows.iter().filter(|row| row.local() == Some(local)).count() > 1 => {
                    problems.add(&place, format!("duplicate ref {local:?}"));
                    None
                }
                valid => valid,
            };
            let mut fields = Fields { row, name: local.map_or(place, str::to_owned), problems };
            let (mut edit, open) = fields.read(work, &self.locals)?;
            let mut faults = Vec::new();
            if let Some(more) = crate::rules::templates::fill(work, &mut edit, &mut faults)? {
                filled.insert(n, more);
            }
            faults.into_iter().for_each(|why| fields.error(why));
            // Leave ambiguous rows out of both graphs. A refusal discards every provisional issue.
            if local.is_some() {
                if open {
                    open_rows.insert(n);
                }
                entries.insert(n, (fields.name, edit));
            }
        }
        let order = parent_order(&entries, problems);
        local_waits(&entries, &open_rows, problems);
        if problems.rows() == known {
            for n in order {
                let (local, edit) = &entries[&n];
                let more = filled.remove(&n);
                let done = people::apply(work, n, edit)
                    .and_then(|()| people::inherit(work, n, edit))
                    .and_then(|()| crate::rules::templates::complete(work, n, more))
                    .and_then(|()| crate::rules::states::arrive(work, n, None));
                match done {
                    // What comes after it may only be wrong because of it.
                    Err(Stop::Refused(problem)) => {
                        problems.correct(local, problem);
                        break;
                    }
                    result => result?,
                }
            }
        }
        Ok(entries.into_iter().map(|(n, (local, _))| (local, n)).collect())
    }

    pub(super) fn provisional(&self, work: &Work) -> BTreeMap<String, String> {
        self.locals.iter().map(|(local, n)| (work.name(*n), format!("@{local}"))).collect()
    }
}

pub(super) fn with_issues(work: &mut Work, named: Vec<(String, u64)>) -> Rule<Vec<(String, Issue)>> {
    named.into_iter().map(|(name, n)| Ok((name, work.issue(n)?.clone()))).collect()
}

/// Validate and prepare exactly one change. Preview discards the change and never binds the key.
pub fn create_many(view: &dyn View, context: &Context, plan: &Plan, all_errors: bool) -> Result<Decision<Created>> {
    decide(view, context, |work| {
        let identity = Identity::new("create-many", &plan.request, personal(&plan.issues, &context.member, hash(&(1, &plan.issues))));
        let mut problems = Problems::new(true);
        if plan.missing_request() {
            problems.add("request", r#"give a nonempty single-line key. Expected {"request":"key","issues":[{"ref":"a","title":"Task"}]}"#);
        } else if let Some(found) = identity.recover(work, &plan.request, &plan.issues)? {
            return Ok(Created { tracker: work.tracker.clone(), replayed: true, issues: with_issues(work, found)? });
        }
        let arriving = Arriving::reserve(work, &plan.issues, &identity)?;
        problems.provisional = arriving.provisional(work);
        let made = arriving.settle(work, &mut problems)?;
        problems.result(all_errors)?;
        Ok(Created { tracker: work.tracker.clone(), replayed: false, issues: with_issues(work, made)? })
    })
}
