//! Runs commands against the shared state: sync, apply rules, commit, repeat. See `docs/specs/storage.md#running-a-command`.

mod attempt;
mod collected;
mod copy;
mod drafts;
mod focus;
mod pending;
mod shared;
pub mod upgrade;

pub use crate::rules::Decision;
pub use attempt::{Attempt, AttemptKey, DraftRecovery, attempted};
pub use collected::{Collected, Decision as Decided, Decisions, Sending, Sent, Standing};
pub use copy::Copy;
pub use drafts::{Draft, Drafts};
pub use focus::{Focus, Followed, Seen};
pub(crate) use pending::Checkpoint;
pub use pending::{Held, Note, Pending, Shown};
pub use shared::{Near, Repository, Shared, called, in_use_here};

use crate::storage::{self, Backend, Command, Error, Lookup, Outcome};
use std::{
    thread,
    time::{Duration, Instant},
};

/// Stable evidence for a reviewed change, independent of JSON object insertion order.
pub(crate) fn digest(value: &impl serde::Serialize) -> String {
    use sha2::{Digest, Sha256};
    let mut canonical = serde_json::to_value(value).expect("serializable record values");
    canonical.sort_all_objects();
    format!("{:x}", Sha256::digest(serde_json::to_vec(&canonical).expect("only JSON data")))
}

#[derive(Debug, PartialEq)]
pub enum Failure {
    /// By a rule, on the current state.
    Refused(crate::rules::Refusal),
    /// The storage does not accept this from us. This attempt changed nothing.
    Denied(String),
    /// Nothing was changed.
    Unreachable(String),
    /// The change may be stored. Repeating the command is safe.
    Unknown(String),
    /// There is no longer enough history to establish the result. Inspect the records before deciding what to do.
    History,
}

/// A durable attempt can recover even if the earlier process died after sending its change.
#[derive(Clone, Copy)]
pub enum Request<'a> {
    New(&'a str),
    Recorded(&'a Attempt),
}

/// Applies `rules` until the result is stored or refused. `rules` may run several times and must depend only on its input.
pub fn run<T>(
    backend: &dyn Backend,
    copy: &mut Copy,
    command: &Command,
    limit: Duration,
    rules: impl FnMut(&Copy) -> storage::Result<Decision<T>>,
) -> Result<T, Failure> {
    run_described(backend, copy, &command.id, limit, rules, |_| command.summary.clone())
}

/// Like [`run`], for commands that know only from the result what to write into the store's own log.
pub fn run_described<T>(
    backend: &dyn Backend,
    copy: &mut Copy,
    id: &str,
    limit: Duration,
    rules: impl FnMut(&Copy) -> storage::Result<Decision<T>>,
    describe: impl Fn(&T) -> String,
) -> Result<T, Failure> {
    execute(backend, copy, Request::New(id), limit, rules, describe).map(|result| result.expect("no earlier process"))
}

/// Keep the actor fixed and sample the clock inside every snapshot, including after a stale publication (IS-07).
pub fn at_revision<T>(
    context: &crate::rules::Context,
    mut clock: impl FnMut() -> Result<crate::rules::Time, String>,
    mut decide: impl FnMut(&Copy, &crate::rules::Context) -> storage::Result<Decision<T>>,
) -> impl FnMut(&Copy) -> storage::Result<Decision<T>> {
    let mut current = context.clone();
    move |copy| {
        current.now = clock().map_err(Error::Denied)?;
        decide(copy, &current)
    }
}

/// Returns `None` if an earlier process fulfilled the command and only the receipt is known.
pub fn execute<T>(
    backend: &dyn Backend,
    copy: &mut Copy,
    request: Request<'_>,
    limit: Duration,
    mut rules: impl FnMut(&Copy) -> storage::Result<Decision<T>>,
    describe: impl Fn(&T) -> String,
) -> Result<Option<T>, Failure> {
    let deadline = Instant::now() + limit;
    let (id, mut anchor, mut checking) = match request {
        Request::New(id) => (id, None, false),
        Request::Recorded(attempt) => (attempt.id.as_str(), attempt.base.clone(), attempt.repeated),
    };
    // A previous process can leave a receipt but no in-memory result.
    let mut uncertain: Option<T> = None;
    let mut wait = Duration::from_millis(20);
    let fail = |error: Error, uncertain: bool| match error {
        _ if uncertain => Failure::Unknown(error.to_string()),
        Error::Unreachable(reason) => Failure::Unreachable(reason),
        Error::Denied(reason) => Failure::Denied(reason),
    };
    let mut current = checking || backend.moves_with_checkout() || copy.revision().map_err(|e| fail(e, false))?.is_none();
    if current {
        copy.sync(backend).map_err(|e| fail(e, checking))?;
    }
    // Before any rule judges by an older state. Nothing has been sent yet, so this is no uncertain result.
    if let Some(why) = backend.remark() {
        return Err(Failure::Denied(why));
    }
    if matches!(request, Request::Recorded(attempt) if attempt.no_change) {
        return Ok(None);
    }
    loop {
        // Never hold a snapshot during a network lookup. A late original can win between lookup and publication,
        // so bind the negative result to one revision and check again after any advance, including by a local sibling.
        let checked = if checking {
            let at = copy.revision().map_err(|e| fail(e, true))?.expect("synchronized above");
            match backend.lookup(id, anchor.as_ref(), &at).map_err(|e| fail(e, true))? {
                Lookup::Stored { refresh } => {
                    if refresh {
                        copy.sync(backend).map_err(|e| fail(e, true))?;
                    }
                    return Ok(uncertain);
                }
                Lookup::Uncertain => return Err(Failure::History),
                Lookup::Absent => Some(at),
            }
        } else {
            None
        };
        let snapshot = copy.snapshot(|copy| {
            let base = copy.revision()?.expect("synchronized above");
            if checked.as_ref().is_some_and(|at| *at != base) {
                return Ok(None);
            }
            // LG-04. The first evaluation can already save a comparison point, even when it finds a no-op on a stale copy.
            if anchor.is_none()
                && !checking
                && let Request::Recorded(attempt) = request
            {
                attempt.remember(&base)?;
                anchor = Some(base.clone());
            }
            Ok(Some((base, rules(copy)?)))
        });
        let Some((base, decision)) = snapshot.map_err(|e| fail(e, checking))? else {
            if Instant::now() >= deadline {
                return Err(Failure::Unknown("others kept changing the tracker".into()));
            }
            continue;
        };
        let (changes, result) = match decision {
            Decision::Change(changes, result) => (changes, result),
            // An old copy may be the reason, so these answers count only on the current state.
            _ if !current => {
                copy.sync(backend).map_err(|e| fail(e, false))?;
                current = true;
                continue;
            }
            Decision::Nothing(result) => {
                if let Request::Recorded(attempt) = request {
                    attempt.fulfilled().map_err(|e| fail(e, checking))?;
                }
                return Ok(Some(result));
            }
            Decision::Refuse(reason) => return Err(Failure::Refused(reason)),
        };
        let command = Command { id: id.into(), summary: describe(&result) };
        match backend.commit(&base, &changes, &command) {
            Ok(Outcome::Accepted(revision)) => {
                // The change is stored, so trouble with the copy must not turn it into a failure. The next command reports it.
                let _ = copy.accepted(&base, &changes, &revision);
                return Ok(Some(result));
            }
            Ok(Outcome::Stale) => {}
            Ok(Outcome::Unknown) => {
                if !checking {
                    anchor.get_or_insert(base);
                }
                checking = true;
                uncertain = Some(result);
            }
            Err(error) => return Err(fail(error, checking)),
        }
        if Instant::now() + wait > deadline {
            let reason = "gave up because others kept changing the tracker".to_owned();
            return Err(if checking { Failure::Unknown(reason) } else { Failure::Unreachable(reason) });
        }
        // Random waiting keeps competing writers from meeting again at the same moment.
        thread::sleep(wait.mul_f64(f64::from(uuid::Uuid::new_v4().as_bytes()[0]) / 255.0));
        wait = (wait * 2).min(Duration::from_secs(1));
        copy.sync(backend).map_err(|e| fail(e, checking))?;
        current = true;
    }
}
