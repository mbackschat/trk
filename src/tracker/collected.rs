//! Decisions that a person has made and that are not stored in the tracker yet, `docs/specs/screen.md#several-decisions-one-push` (UI-04).
//!
//! Each step is written down before the next one begins. What is about to be sent is frozen together with its key, so whoever continues after a
//! crash repeats the same request, and the rules recognize one that has arrived already.
use super::copy::{describe, open_file, stamp};
use crate::{
    rules::{self, Time},
    storage::{Error, Result},
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use serde_json::{Map, Value};
use std::{
    collections::BTreeMap,
    fs::{self, File, TryLockError},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const FILE: &str = "decisions.db";

/// A request is here from the moment before it is sent until it is known whether it has arrived.
///
/// A number is never given twice, so a key pressed late cannot take back another decision.
const SCHEMA: &str = "
    CREATE TABLE requests (number INTEGER PRIMARY KEY AUTOINCREMENT, member TEXT NOT NULL, key TEXT NOT NULL, body TEXT NOT NULL);
    CREATE TABLE decisions (number INTEGER PRIMARY KEY AUTOINCREMENT, member TEXT NOT NULL, screen TEXT NOT NULL, at INTEGER NOT NULL,
        issue INTEGER, row TEXT NOT NULL, refused TEXT, request INTEGER REFERENCES requests);
    PRAGMA user_version = 1;
";
const VERSION: i64 = 1;

/// Texts that nobody has finished writing, by what they are for. Added later, and a version that does not know them needs none of them.
const DRAFTS: &str = "CREATE TABLE IF NOT EXISTS drafts (member TEXT NOT NULL, place TEXT NOT NULL, text TEXT NOT NULL, PRIMARY KEY (member, place))";

/// One decision as a row of [`trk set-many`](rules::Edits): about an existing issue, or a new one.
#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    /// None for a new issue.
    pub issue: Option<u64>,
    /// The fields without the ID. What the person has seen of them is in `was`.
    pub row: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Standing {
    /// It can be taken back without a trace.
    Waiting,
    /// Nobody knows yet whether it has arrived.
    Sent,
    /// Nothing of its request was stored, and this is why.
    Refused(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Collected {
    pub number: u64,
    /// Which screen it was made on. Another one sends it only when asked to.
    pub screen: String,
    pub at: Time,
    pub decision: Decision,
    pub standing: Standing,
}

impl Collected {
    /// How a request names a new issue.
    pub fn local(&self) -> String {
        local(self.number)
    }
}

fn local(decision: u64) -> String {
    format!("new{decision}")
}

/// How sending has ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Sent {
    /// With the numbers of the new issues, each for the decision that created it.
    Stored(Vec<(u64, u64)>),
    /// By the rules on the present state, so nothing was stored. With the entries at fault by number, if it lies in some of them.
    Refused(String, Vec<(u64, String)>),
    /// Certainly nothing was stored.
    NotSent(String),
    /// It may have arrived.
    Unknown(String),
}

pub struct Decisions {
    file: Connection,
    path: PathBuf,
    member: String,
}

impl Decisions {
    pub fn open(folder: &Path, member: &str) -> Result<Self> {
        let path = folder.join(FILE);
        let file = open_file(folder, &path, SCHEMA)?;
        let decisions = Self { file, path, member: member.into() };
        // They can hold what nobody else is to read before it is stored, and must survive a power failure like a note.
        fs::set_permissions(&decisions.path, fs::Permissions::from_mode(0o600)).map_err(|e| Error::Denied(format!("{}: {e}", decisions.path.display())))?;
        decisions.checked(decisions.file.execute_batch("PRAGMA synchronous = FULL; PRAGMA fullfsync = ON;"))?;
        match decisions.checked(decisions.file.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0)))? {
            VERSION => {
                decisions.checked(decisions.file.execute_batch(DRAFTS))?;
                Ok(decisions)
            }
            _ => Err(Error::Denied("collected decisions need another version of trk. Keep this clone".into())),
        }
    }

    /// Whose decisions are kept here, without creating anything.
    pub fn outstanding(folder: &Path) -> Result<Vec<String>> {
        let path = folder.join(FILE);
        if !path.exists() {
            return Ok(Vec::new());
        }
        let read = || {
            let file = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            file.prepare("SELECT DISTINCT member FROM decisions ORDER BY member")?.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<_>>>()
        };
        read().map_err(|e| describe(&path, &e, ADVICE))
    }

    fn checked<T>(&self, result: rusqlite::Result<T>) -> Result<T> {
        result.map_err(|e| describe(&self.path, &e, ADVICE))
    }

    /// Another number after another screen has collected or sent something.
    pub fn stamp(&self) -> Result<i64> {
        self.checked(stamp(&self.file))
    }

    /// One step that either happens or does not, also for another screen that looks at the same moment.
    fn step<T>(&self, change: impl FnOnce(&Transaction) -> rusqlite::Result<T>) -> Result<T> {
        self.checked((|| {
            let step = Transaction::new_unchecked(&self.file, TransactionBehavior::Immediate)?;
            let result = change(&step)?;
            step.commit()?;
            Ok(result)
        })())
    }

    pub fn add(&self, screen: &str, at: Time, decision: &Decision) -> Result<u64> {
        self.step(|step| self.insert(step, screen, at, decision))
    }

    fn insert(&self, step: &Transaction, screen: &str, at: Time, decision: &Decision) -> rusqlite::Result<u64> {
        let row = Value::Object(decision.row.clone()).to_string();
        step.execute(
            "INSERT INTO decisions (member, screen, at, issue, row) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![self.member, screen, at.0.cast_signed(), decision.issue.map(u64::cast_signed), row],
        )?;
        Ok(step.last_insert_rowid().cast_unsigned())
    }

    /// Keeps the new ones and removes the others, except for those that are on their way by now.
    /// The texts they were made of are no longer unfinished in the same step, so a crash neither loses a text nor offers it a second time.
    pub fn replace(&self, screen: &str, at: Time, others: &[u64], decided: &[Decision], texts: &[String]) -> Result<()> {
        self.step(|step| {
            for place in texts {
                self.forget(step, place)?;
            }
            for number in others {
                self.remove(step, *number)?;
            }
            decided.iter().try_for_each(|decision| self.insert(step, screen, at, decision).map(|_| ()))
        })
    }

    /// Keeps a text that is not finished, or forgets it if it is empty.
    pub fn draft(&self, place: &str, text: &str) -> Result<()> {
        self.step(|step| {
            if text.is_empty() {
                return self.forget(step, place);
            }
            step.execute("INSERT OR REPLACE INTO drafts (member, place, text) VALUES (?1, ?2, ?3)", params![self.member, place, text]).map(|_| ())
        })
    }

    fn forget(&self, step: &Transaction, place: &str) -> rusqlite::Result<()> {
        step.execute("DELETE FROM drafts WHERE member = ?1 AND place = ?2", params![self.member, place]).map(|_| ())
    }

    pub fn drafts(&self) -> Result<BTreeMap<String, String>> {
        self.checked((|| {
            let mut query = self.file.prepare("SELECT place, text FROM drafts WHERE member = ?1")?;
            query.query_map([&self.member], |row| Ok((row.get(0)?, row.get(1)?)))?.collect()
        })())
    }

    pub fn all(&self) -> Result<Vec<Collected>> {
        self.checked(read(&self.file, &self.member, "1"))
    }

    /// Removes a decision, unless it is on its way or may have arrived. Then a change of its own takes it back.
    pub fn take_back(&self, number: u64) -> Result<bool> {
        self.step(|step| self.remove(step, number))
    }

    fn remove(&self, step: &Transaction, number: u64) -> rusqlite::Result<bool> {
        let free = "DELETE FROM decisions WHERE number = ?1 AND member = ?2 AND request IS NULL";
        Ok(step.execute(free, params![number.cast_signed(), self.member])? == 1)
    }

    /// What is to be sent now: first a request that was begun before, else what this screen has collected, or with None everything. Nobody else
    /// sends at the same time. None if there is nothing to do or somebody else is at it.
    pub fn begin(&self, screen: Option<&str>) -> Result<Option<Sending<'_>>> {
        let path = self.path.with_extension("sending");
        let failed = |e: std::io::Error| Error::Denied(format!("{}: {e}", path.display()));
        // The system releases it when its holder dies.
        let lock = Lock(File::options().create(true).truncate(false).write(true).open(&path).map_err(failed)?);
        match lock.0.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(e)) => return Err(failed(e)),
        }
        let begun = self.step(|step| {
            let earlier = "SELECT number, body FROM requests WHERE member = ?1 ORDER BY number LIMIT 1";
            let found = step.query_row(earlier, [&self.member], |row| Ok((row.get(0)?, row.get(1)?))).optional()?;
            let (request, body, repeated): (i64, String, bool) = match found {
                Some((request, body)) => (request, body, true),
                None => {
                    let chosen = read(step, &self.member, "request IS NULL AND refused IS NULL")?;
                    // As many as one request takes. The rest follows.
                    let chosen: Vec<_> = chosen.into_iter().filter(|one| screen.is_none_or(|screen| one.screen == screen)).take(rules::MOST_EDITS).collect();
                    if chosen.is_empty() {
                        return Ok(None);
                    }
                    let key = format!("screen-{}", uuid::Uuid::new_v4().simple());
                    let body = rules::joined(&key, &chosen.iter().map(|one| (one.local(), one.decision.issue, &one.decision.row)).collect::<Vec<_>>());
                    step.execute("INSERT INTO requests (member, key, body) VALUES (?1, ?2, ?3)", params![self.member, key, body])?;
                    let request = step.last_insert_rowid();
                    for one in &chosen {
                        step.execute("UPDATE decisions SET request = ?1 WHERE number = ?2", params![request, one.number.cast_signed()])?;
                    }
                    (request, body, false)
                }
            };
            // From here on it may arrive, whatever becomes of this process.
            Ok(Some((request, body, repeated)))
        })?;
        Ok(begun.map(|(request, body, repeated)| Sending { decisions: self, request, body, repeated, _lock: lock }))
    }
}

const ADVICE: &str = "It holds decisions that were not sent yet";

/// A request on its way. If this is dropped or its process dies, the next one repeats it.
pub struct Sending<'a> {
    decisions: &'a Decisions,
    request: i64,
    pub body: String,
    /// An earlier attempt may have arrived.
    repeated: bool,
    _lock: Lock,
}

/// Released by name and not only by closing: a process that another thread starts at this moment holds the same open file until it runs its own
/// program, and the next request would take that for another screen.
struct Lock(File);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

impl Sending<'_> {
    pub fn end(self, sent: &Sent) -> Result<()> {
        let (request, repeated) = (self.request, self.repeated);
        self.decisions.step(|step| match sent {
            Sent::Stored(created) => {
                // What was decided meanwhile can name an issue that had no number yet.
                for (decision, issue) in created {
                    let (local, number) = (format!("\"@{}\"", local(*decision)), format!("\"{issue}\""));
                    step.execute("UPDATE decisions SET row = replace(row, ?1, ?2) WHERE member = ?3", params![local, number, self.decisions.member])?;
                }
                step.execute("DELETE FROM decisions WHERE request = ?1", [request])?;
                step.execute("DELETE FROM requests WHERE number = ?1", [request]).map(|_| ())
            }
            Sent::Refused(_, at_fault) => {
                for (number, why) in at_fault {
                    step.execute("UPDATE decisions SET refused = ?1 WHERE number = ?2 AND request = ?3", params![why, number.cast_signed(), request])?;
                }
                dissolve(step, request)
            }
            Sent::NotSent(_) if !repeated => dissolve(step, request),
            // That nothing was sent now says nothing about the time before.
            Sent::NotSent(_) | Sent::Unknown(_) => Ok(()),
        })
    }
}

/// What was in it is as free as before. The next request has another key, because it can have other decisions.
fn dissolve(step: &Transaction, request: i64) -> rusqlite::Result<()> {
    step.execute("UPDATE decisions SET request = NULL WHERE request = ?1", [request])?;
    step.execute("DELETE FROM requests WHERE number = ?1", [request]).map(|_| ())
}

fn read(file: &Connection, member: &str, which: &str) -> rusqlite::Result<Vec<Collected>> {
    let sql = format!("SELECT number, screen, at, issue, row, refused, request IS NOT NULL FROM decisions WHERE member = ?1 AND {which} ORDER BY number");
    let mut query = file.prepare(&sql)?;
    let rows = query.query_map([member], |row| {
        let text: String = row.get(4)?;
        let fields = serde_json::from_str(&text).map_err(|e| rusqlite::Error::FromSqlConversionFailure(4, rusqlite::types::Type::Text, Box::new(e)))?;
        Ok(Collected {
            number: row.get::<_, i64>(0)?.cast_unsigned(),
            screen: row.get(1)?,
            at: Time(row.get::<_, i64>(2)?.cast_unsigned()),
            decision: Decision { issue: row.get::<_, Option<i64>>(3)?.map(i64::cast_unsigned), row: fields },
            standing: match (row.get::<_, Option<String>>(5)?, row.get(6)?) {
                (Some(why), _) => Standing::Refused(why),
                (None, true) => Standing::Sent,
                (None, false) => Standing::Waiting,
            },
        })
    })?;
    rows.collect()
}
