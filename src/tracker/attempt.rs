//! Lets a repeated command continue an attempt whose result is unknown, `docs/specs/cli.md#success-failure-and-repeating`.

use super::Failure;
use crate::storage::{self, Backend, Error, Lookup, Revision};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, TryLockError},
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

/// After this time, the same words are taken as a new wish and not as a repetition.
const KEPT: Duration = Duration::from_secs(24 * 3600);

/// An interrupted command can span a client upgrade. Lookup also accepts an earlier key, but only the current one is written.
pub struct AttemptKey {
    current: String,
    previous: Vec<String>,
    previous_refusal: Option<String>,
    draft: bool,
}

pub enum DraftRecovery {
    Unsent,
    Pending,
    Stored(Attempt),
}

impl AttemptKey {
    /// An editor can still have an undelivered submission after the ordinary one-day retry window (CL-20).
    pub fn for_draft(mut self) -> Self {
        self.draft = true;
        self
    }

    /// Version 1 hashes the actor and semantic arguments in canonical JSON. See ST-12.
    pub fn v1(by: &str, command: serde_json::Value, previous: Option<&str>) -> Self {
        let mut input = serde_json::json!([1, by, command]);
        input.sort_all_objects();
        let encoded = serde_json::to_vec(&input).expect("a JSON value can be encoded");
        let digest: String = Sha256::digest(encoded).iter().take(16).map(|b| format!("{b:02x}")).collect();
        Self { current: format!("v1-{digest}"), previous: previous.into_iter().map(kind).collect(), previous_refusal: None, draft: false }
    }

    /// Keep a potentially matching marker without treating a lossy spelling as evidence of equal intent.
    pub fn refuse_previous(mut self, reason: String) -> Self {
        self.previous_refusal = Some(reason);
        self
    }

    /// An editor retry is a read until the person closes the editor. Do not silently publish an unsent draft (CL-19).
    pub fn recover_draft(&self, folder: &Path, tracker: &str, backend: &dyn Backend, copy: &mut super::Copy) -> storage::Result<DraftRecovery> {
        let Some(attempt) = Attempt::resume(folder, self, tracker)? else { return Ok(DraftRecovery::Unsent) };
        let unknown = || Error::Denied("cannot confirm the earlier edit. Check the tracker and saved draft before using --discard".into());
        if attempt.tracker != tracker {
            return Err(unknown());
        }
        if !attempt.no_change {
            let at = copy.revision()?.ok_or_else(unknown)?;
            match backend.lookup(&attempt.id, attempt.base.as_ref(), &at)? {
                Lookup::Stored { refresh: true } => copy.sync(backend)?,
                Lookup::Stored { refresh: false } => (),
                Lookup::Uncertain => return Err(unknown()),
                // The anchor predates the first proposal. A later one against this revision can still win (ST-11).
                Lookup::Absent => return Ok(DraftRecovery::Pending),
            }
        }
        Ok(DraftRecovery::Stored(attempt))
    }

    fn matches(&self, key: &str) -> bool {
        key == self.current || self.previous.iter().any(|old| old == key)
    }
}

/// The ID under which a command creates something. It stays on disk until the result is known, so that the same command finds it after a lost
/// reply, and also after the agent's time limit has killed `trk`.
#[derive(Debug)]
pub struct Attempt {
    pub id: String,
    /// An earlier command may already have stored something under this ID.
    pub repeated: bool,
    /// Name of the tracker that the first of these commands was meant for.
    pub tracker: String,
    /// State before the first possible publication. Older attempts contain only the tracker name.
    pub(super) base: Option<Revision>,
    /// The original execution found the requested result already in place. There is no shared receipt.
    pub no_change: bool,
    /// A durable reference for a no-op that found an existing item (IS-14).
    pub(crate) reference: std::cell::Cell<Option<usize>>,
    /// The original decision input, when a retry must compare against it.
    input: Option<String>,
    path: PathBuf,
    /// Locked while the command runs, so that a second agent with the same words gets an ID of its own.
    file: File,
}

fn saved(folder: &Path, drafts: bool) -> std::io::Result<bool> {
    let entries = match fs::read_dir(folder) {
        Ok(all) => all,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let path = entry?.path();
        // Texts of trk edit. Private drafts have rules of their own.
        let edit = || path.extension().is_none_or(|x| x != "lock") && path.file_name().is_none_or(|name| name != super::drafts::FOLDER);
        if !drafts || edit() {
            return Ok(true);
        }
    }
    Ok(false)
}

impl Attempt {
    /// Local recovery that must be settled before a migration (TR-08).
    pub fn outstanding(folder: &Path) -> std::io::Result<(bool, bool)> {
        Ok((saved(&folder.join("attempts"), false)?, saved(&folder.join("drafts"), true)? || super::drafts::unpublished(folder)?))
    }

    /// What keeps a repository from joining another one: a command that could still be repeated, or a text whose author is not done.
    pub(super) fn waiting(folder: &Path) -> std::io::Result<Option<&'static str>> {
        let recent = |path: &Path| fs::metadata(path).and_then(|file| file.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age <= KEPT));
        let attempts = match fs::read_dir(folder.join("attempts")) {
            Ok(all) => all.filter_map(Result::ok).any(|entry| recent(&entry.path())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => return Err(error),
        };
        Ok(match () {
            () if attempts => Some("an interrupted command waits here. Repeat it"),
            () if saved(&folder.join("drafts"), true)? => Some("a text of trk edit waits here. Finish it"),
            () => None,
        })
    }

    /// `words` describes everything the command was asked to do.
    pub fn start(folder: &Path, words: &str, tracker: &str) -> storage::Result<Self> {
        Self::start_key(folder, &AttemptKey { current: kind(words), previous: Vec::new(), previous_refusal: None, draft: false }, tracker)
    }

    /// Resuming keeps the original marker name, ID, lock and receipt evidence until the reply is delivered.
    pub fn start_key(folder: &Path, key: &AttemptKey, tracker: &str) -> storage::Result<Self> {
        if let Some(attempt) = Self::resume(folder, key, tracker)? {
            return Ok(attempt);
        }
        let folder = folder.join("attempts");
        let failed = |e: std::io::Error| Error::Denied(format!("cannot write to {}: {e}", folder.display()));
        let kind = &key.current;
        loop {
            let id = uuid::Uuid::new_v4().to_string();
            let path = folder.join(format!("{kind}_{id}"));
            File::create_new(&path).map_err(failed)?;
            // Even the creator may arrive second. Only the lock holder can decide whether this ID is new.
            if let Some(file) = lock(&path).map_err(failed)? {
                return Self::locked(id, path, file, tracker).map_err(failed);
            }
        }
    }

    pub(crate) fn resume(folder: &Path, key: &AttemptKey, tracker: &str) -> storage::Result<Option<Self>> {
        let draft = key.draft;
        // CL-20. Earlier markers contain only a digest. Defer unrelated housekeeping while a
        // saved draft could own one. An expired ordinary command with matching words still starts anew.
        let retained = std::cell::LazyCell::new(|| saved(&folder.join("drafts"), true).unwrap_or(true));
        let folder = folder.join("attempts");
        let failed = |e: std::io::Error| Error::Denied(format!("cannot write to {}: {e}", folder.display()));
        fs::create_dir_all(&folder).map_err(failed)?;
        let kind = &key.current;
        for entry in fs::read_dir(&folder).map_err(failed)? {
            let path = entry.map_err(failed)?.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            let old = fs::metadata(&path).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|age| age > KEPT));
            let same = name.split_once('_').filter(|(other, _)| key.matches(other));
            if same.is_none() && (!old || draft || *retained) {
                continue;
            }
            let Some(file) = lock(&path).map_err(failed)? else {
                if draft {
                    return Err(Error::Denied("the draft is already being submitted. Check the other editor".into()));
                }
                continue;
            };
            match same {
                Some((other, id)) if !old || draft => {
                    if other != kind
                        && let Some(reason) = &key.previous_refusal
                    {
                        return Err(Error::Denied(reason.clone()));
                    }
                    return Self::locked(id.into(), path.clone(), file, tracker).map(Some).map_err(failed);
                }
                _ => drop(fs::remove_file(&path)),
            }
        }
        Ok(None)
    }

    fn locked(id: String, path: PathBuf, mut file: File, tracker: &str) -> std::io::Result<Self> {
        let known = fs::read_to_string(&path)?;
        let repeated = !known.is_empty();
        let no_change = known.ends_with("\nfulfilled");
        let known = known.strip_suffix("\nfulfilled").unwrap_or(&known);
        let mut lines = known.split('\n');
        let name = if repeated {
            lines.next().expect("nonempty marker")
        } else {
            file.write_all(tracker.as_bytes())?;
            tracker
        };
        let (mut base, mut input, mut reference) = (None, None, None);
        for line in lines.filter(|line| !line.is_empty()) {
            let duplicate = if let Some(value) = line.strip_prefix("input ") {
                input.replace(value.to_owned()).is_some()
            } else if let Some(value) = line.strip_prefix("reference ") {
                let n = value.parse::<usize>().map_err(|_| std::io::Error::other("invalid interrupted command reference"))?;
                reference.replace(n).is_some()
            } else {
                base.replace(Revision(line.into())).is_some()
            };
            if duplicate {
                return Err(std::io::Error::other("ambiguous interrupted command record"));
            }
        }
        Ok(Self { id, repeated, tracker: name.into(), base, no_change, reference: reference.into(), input, path, file })
    }

    /// Keep a complete comparison point before the first possible write, even on a stale no-op (LG-04).
    pub fn original<T: serde::Serialize + serde::de::DeserializeOwned>(
        &self,
        read: impl FnOnce() -> storage::Result<T>,
        complete: impl FnOnce(&T) -> bool,
    ) -> storage::Result<T> {
        if let Some(raw) = &self.input {
            return serde_json::from_str(raw).map_err(|_| Error::Denied("cannot read the original input of this interrupted command".into()));
        }
        let value = read()?;
        if !complete(&value) {
            return Ok(value);
        }
        let data = serde_json::to_string(&value).map_err(|e| Error::Denied(e.to_string()))?;
        self.append(&format!("input {data}"))?;
        Ok(value)
    }

    /// Written once under the attempt lock, before the first change can reach the backend.
    pub(super) fn remember(&self, base: &Revision) -> storage::Result<()> {
        self.append(&base.0)
    }

    /// No shared mutation means no command ID to find later. Record the terminal outcome before printing the reply.
    pub(super) fn fulfilled(&self) -> storage::Result<()> {
        match self.reference.get() {
            Some(n) => self.append(&format!("reference {n}\nfulfilled")),
            None => self.append("fulfilled"),
        }
    }

    fn append(&self, value: &str) -> storage::Result<()> {
        write!(&self.file, "\n{value}").map_err(|e| Error::Denied(format!("cannot record the command in {}: {e}", self.path.display())))
    }

    /// Forgets the attempt if nothing was stored, and makes the failure say so if that is not known. After a success it is given back, because
    /// whoever does not get the reply will repeat the command: call [`Self::done`] once the reply is out.
    pub fn settle<T>(self, result: Result<T, Failure>) -> Result<(T, Self), Failure> {
        match result {
            // This time nothing was stored. That says nothing about the time before.
            Err(Failure::Unreachable(reason) | Failure::Denied(reason)) if self.repeated => Err(Failure::Unknown(reason)),
            Err(Failure::Unknown(reason)) => Err(Failure::Unknown(reason)),
            Err(Failure::History) => Err(Failure::History),
            // Nor does a refusal: the tracker may have moved or closed in between.
            Err(failure) if self.repeated => Err(failure),
            Err(failure) => {
                self.done();
                Err(failure)
            }
            Ok(result) => Ok((result, self)),
        }
    }

    /// The result is known, so the same command would be a new wish. Without this call the attempt stays on disk. Returns whether it is gone.
    pub fn done(self) -> bool {
        let _ = fs::remove_file(&self.path);
        !self.path.exists()
    }
}

/// Whether an interrupted command in this clone used this ID, and if so whether its intent matches the supplied key.
pub fn attempted(folder: &Path, id: &str, key: Option<&AttemptKey>) -> Option<bool> {
    let names = fs::read_dir(folder.join("attempts")).ok()?.filter_map(|e| e.ok()?.file_name().into_string().ok());
    names.filter_map(|name| name.split_once('_').filter(|(_, other)| *other == id).map(|(other, _)| key.is_some_and(|k| k.matches(other)))).next()
}

fn kind(words: &str) -> String {
    Sha256::digest(words).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// `None` if the owner is still running, or finished in the meantime.
fn lock(path: &Path) -> std::io::Result<Option<File>> {
    let file = match File::options().read(true).append(true).open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    match file.try_lock() {
        // The owner removes the file before it lets go of the lock.
        Ok(()) => Ok(path.exists().then_some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}
