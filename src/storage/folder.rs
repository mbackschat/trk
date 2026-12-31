//! A tracker in the files of one checkout, `docs/specs/folder-backend.md`.
//!
//! Git moves these files back and forth with the code, so they cannot say which state is the newest. A store in the repository's own folder does. It
//! holds every accepted state, and after each change the files are brought to the same state. A checkout whose files say something else can be
//! read and not changed.

use super::{
    Backend, Change, Command, Delta, Error, Local, Outcome, Place, Result, Revision, Versions, check_path, document_files, file_name, git::Git, record_of, text,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{ErrorKind, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Mutex,
};
use uuid::Uuid;

/// Lists all other files. Two branches that both changed something always differ in it, so Git cannot mix them without a conflict.
const LIST: &str = "snapshot";
const HEAD: &str = "# Written by trk. Change issues with trk and commit this folder completely.";
const FILES: &str = "files/";
/// How many files a message names.
const MOST: usize = 3;
/// Line endings must arrive in another checkout as they were.
const ATTRIBUTES: &str = "* -text\n";

pub struct Folder {
    key: String,
    /// The working copy, without links.
    checkout: PathBuf,
    /// `.trk/records/PAY` in it.
    records: PathBuf,
    /// The Git folder that all working copies of a clone share.
    common: PathBuf,
    store: Local,
    remark: Mutex<Option<String>>,
}

/// What the files were like when the last change was complete.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Written {
    /// Tells this tracker from another one with the same key.
    tracker: String,
    checkout: PathBuf,
    branch: String,
    /// Empty until the tracker has been created completely.
    revision: String,
    /// The name of the tracker that has taken over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    successor: Option<String>,
    files: BTreeMap<String, Seen>,
}

/// The digest of a file, and by what to notice that it was changed.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
struct Seen(String, u64, i64, u64);

/// A complete state as the files describe it.
struct Snapshot {
    tracker: String,
    revision: String,
    files: BTreeMap<String, String>,
}

enum State {
    /// The files are at the newest revision and may be changed.
    Current(Box<Written>),
    /// Complete, but not to be changed here, and why.
    Older(Snapshot, String),
    /// The same, and the store has never had this state. It must not be replaced: a restored backup of the store would undo what came later.
    Unknown(Snapshot, String),
}

impl Folder {
    pub fn open(settings: &Map<String, Value>, place: &Place) -> Result<Self> {
        let key = text(settings, "key")?.ok_or_else(|| Error::Denied("the tracker needs a \"key\"".into()))?.to_uppercase();
        let common = common_folder(&place.directory).ok_or_else(|| Error::Denied("git-folder needs a Git checkout. Use git init first, or sqlite".into()))?;
        let checkout = place.directory.canonicalize().map_err(|e| failed(&place.directory, &e))?;
        let store = Local::at(authority(&common, &key));
        Ok(Self { records: checkout.join(".trk/records").join(&key), key, checkout, common, store, remark: Mutex::new(None) })
    }

    fn beside(&self, end: &str) -> PathBuf {
        self.common.join("trk").join(format!("{}.{end}", self.key.to_lowercase()))
    }

    /// Held for one operation, so that nobody reads or changes files that are being written.
    fn locked(&self) -> Result<File> {
        let path = self.beside("lock");
        fs::create_dir_all(self.common.join("trk")).map_err(|e| failed(&path, &e))?;
        let file = File::options().create(true).truncate(false).write(true).open(&path).map_err(|e| failed(&path, &e))?;
        file.lock().map_err(|e| Error::Unreachable(format!("{}: {e}", path.display())))?;
        Ok(file)
    }

    fn written(&self) -> Result<Option<Written>> {
        let path = self.beside("written");
        match fs::read_to_string(&path) {
            Ok(text) => {
                serde_json::from_str(&text).map(Some).map_err(|e| Error::Denied(format!("{}: {e}. Keep it and restore .git/trk from a backup", path.display())))
            }
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(&path, &error)),
        }
    }

    fn remember(&self, written: &Written) -> Result<()> {
        let path = self.beside("written");
        replace(&path, serde_json::to_string(written).map_err(|e| Error::Denied(e.to_string()))?.as_bytes())
    }

    /// The branch or commit that is checked out.
    fn branch(&self) -> String {
        let git = self.checkout.join(".git");
        let own = fs::read_to_string(&git).ok().and_then(|text| Some(self.checkout.join(text.strip_prefix("gitdir:")?.trim()))).unwrap_or(git);
        let head = fs::read_to_string(own.join("HEAD")).unwrap_or_default();
        match head.trim().strip_prefix("ref: refs/heads/") {
            // Repositories in the newer reference format keep the name elsewhere.
            Some(".invalid") => "another branch".into(),
            Some(name) => name.to_owned(),
            None => head.trim().chars().take(12).collect(),
        }
    }

    /// The other folder that may change this tracker. One that was renamed is the same, whatever lies in the old place now.
    fn elsewhere<'a>(&self, written: &'a Written) -> Option<&'a Path> {
        if written.checkout == self.checkout {
            return None;
        }
        let there = authority(&common_folder(&written.checkout)?, &self.key);
        let other: Written = serde_json::from_str(&fs::read_to_string(there.with_extension("written")).ok()?).ok()?;
        (there.exists() && other.tracker == written.tracker).then_some(&written.checkout)
    }

    /// What the store says about the last complete change, if this repository may change the tracker.
    fn authority(&self) -> Result<Option<Written>> {
        if self.beside("db").exists() { self.written() } else { Ok(None) }
    }

    fn shown(&self) -> String {
        format!(".trk/records/{}", self.key)
    }

    /// Compares the files with the newest state, after completing a change that was interrupted.
    fn state(&self) -> Result<State> {
        let snapshot = self.snapshot()?;
        let Some(mut written) = self.authority()? else {
            let why =
                format!("{} can only be read in this clone. Changes are made in the checkout where it was created. To share it, use trk move there", self.key);
            return match snapshot {
                Some(snapshot) => Ok(State::Older(self.checked(snapshot)?, why)),
                None => Err(Error::Denied(format!("no tracker files in {}. {}", self.shown(), super::MISSING))),
            };
        };
        if written.revision.is_empty() {
            return Err(Error::Denied(format!("the creation of {} was interrupted. Repeat the command that began it", self.key)));
        }
        let newest = self.store.sync(Some(&Revision(written.revision.clone())))?;
        let (branch, revision) = (self.branch(), number(&newest.revision.0));
        let at = match &written.successor {
            // What can still be seen here is an archive.
            Some(name) => format!("{} has moved to \"{name}\" and is closed. Get the current .trk/config.toml. ", self.key),
            // Seen here last and gone: it was never committed, or only on a branch that was made afterwards.
            None if written.branch == branch => format!("{} is at revision {revision}, which {branch} no longer has. ", self.key),
            None => format!("{} is at revision {revision}, last seen on {}. ", self.key, written.branch),
        };
        let take = if written.successor.is_some() { "" } else { ". Merge that branch, or bring only the issues here: trk doctor --repair" };
        // Also on a branch as old as the store: what was given out in between must not be given out again.
        let behind = newest.complete.then(|| {
            let known = number(&written.revision);
            format!(
                "{0} was at revision {known} here, which .git/trk at revision {revision} does not know. It is an old backup. {0} can only be read",
                self.key
            )
        });
        if let (Some(why), None) = (&behind, &snapshot) {
            return Err(Error::Denied(why.clone()));
        }
        let Some(snapshot) = snapshot else {
            return Err(Error::Denied(format!("{at}This checkout has no files of it{take}")));
        };
        if snapshot.tracker != written.tracker {
            return Err(self.stranger());
        }
        if let Some(other) = self.elsewhere(&written) {
            let why = format!("{} is changed only in {}. Here it can be read", self.key, other.display());
            return Ok(State::Older(self.checked(snapshot)?, why));
        }
        written.checkout.clone_from(&self.checkout);
        if let Some(why) = behind {
            return Ok(State::Unknown(self.checked(snapshot)?, why));
        }
        if snapshot.revision == written.revision && snapshot.files == digests(&written.files) {
            let interrupted = newest.revision.0 != written.revision;
            self.unchanged(&mut written, if interrupted { &newest.changes } else { &[] })?;
            if interrupted {
                self.write(&mut written, &newest)?;
            } else if written.branch != branch {
                written.branch = branch;
                self.remember(&written)?;
            }
            return Ok(State::Current(Box::new(written)));
        }
        if snapshot.revision == newest.revision.0 {
            // Its list could have been put together by hand, so the store says what belongs into it.
            let snapshot = self.genuine(snapshot)?;
            written.files = snapshot.files.keys().map(|name| Ok((name.clone(), self.seen(name)?))).collect::<Result<_>>()?;
            written.revision.clone_from(&snapshot.revision);
            written.branch = branch;
            self.remember(&written)?;
            return Ok(State::Current(Box::new(written)));
        }
        let here = number(&snapshot.revision).to_owned();
        if self.is_unknown(&snapshot.revision)? {
            let why = format!(
                "{} has revision {here} in these files, which .git/trk at revision {revision} does not know. It is an old backup, or another copy of this repository went on. Here it can only be read",
                self.key
            );
            return Ok(State::Unknown(self.checked(snapshot)?, why));
        }
        Ok(State::Older(self.checked(snapshot)?, format!("{at}This checkout has revision {here} and can only be read{take}")))
    }

    /// The store remembers every revision it has ever had.
    fn is_unknown(&self, revision: &str) -> Result<bool> {
        Ok(self.store.sync(Some(&Revision(revision.to_owned())))?.complete)
    }

    /// Whether the list, also one with both sides of a conflict in it, names a state that the store has never had.
    fn names_unknown(&self) -> bool {
        let text = fs::read(self.records.join(LIST)).unwrap_or_default();
        String::from_utf8_lossy(&text).lines().filter_map(|line| line.strip_prefix("revision ")).any(|revision| self.is_unknown(revision).unwrap_or(true))
    }

    fn stranger(&self) -> Error {
        Error::Denied(format!("the files in {} belong to another tracker with the key {}. Nothing was changed", self.shown(), self.key))
    }

    /// Refuses files or a list that differ from the newest state in the store.
    fn genuine(&self, snapshot: Snapshot) -> Result<Snapshot> {
        let mut wanted = BTreeMap::new();
        for change in self.store.sync(None)?.changes {
            wanted.extend(contents(&change)?.into_iter().filter_map(|(name, content)| Some((name, file_name(content?.as_bytes())))));
        }
        let kept = self.store.file_names()?;
        let listed = |name: &String| match name.strip_prefix(FILES) {
            Some(content) => kept.contains(content) && snapshot.files.get(name).is_some_and(|digest| digest == content),
            None => wanted.get(name) == snapshot.files.get(name),
        };
        let wrong: Vec<_> = snapshot.files.keys().chain(wanted.keys()).filter(|name| !listed(name)).cloned().collect();
        if wrong.is_empty() { self.checked(snapshot) } else { Err(self.mixed(&wrong)) }
    }

    fn current(&self) -> Result<Written> {
        match self.state()? {
            State::Current(written) => Ok(*written),
            State::Older(_, why) | State::Unknown(_, why) => Err(Error::Denied(why)),
        }
    }

    /// Reads the list of files. `None` if there is none.
    fn snapshot(&self) -> Result<Option<Snapshot>> {
        self.unlinked()?;
        let text = match fs::read_to_string(self.records.join(LIST)) {
            Ok(text) => text,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(failed(&self.records.join(LIST), &error)),
        };
        Snapshot::read(&text).map(Some).ok_or_else(|| self.mixed(&[LIST.to_owned()]))
    }

    /// Through a link, files outside the checkout would be changed.
    fn unlinked(&self) -> Result<()> {
        for part in [".trk", ".trk/records"].map(|part| self.checkout.join(part)).iter().chain([&self.records]) {
            if fs::symlink_metadata(part).is_ok_and(|m| m.is_symlink()) {
                return Err(Error::Denied(format!("{} is a link. The files of a tracker have to lie in the checkout itself", part.display())));
            }
        }
        Ok(())
    }

    /// Several states in one folder, for example after a merge. What to do does not depend on how it came about.
    fn mixed(&self, paths: &[String]) -> Error {
        let more = if paths.len() > MOST { format!(" and {} more", paths.len() - MOST) } else { String::new() };
        let shown = paths.iter().take(MOST).cloned().collect::<Vec<_>>().join(", ");
        let way = match self.authority() {
            Ok(Some(written)) if self.elsewhere(&written).is_none() => "Write the newest state again: trk doctor --repair".to_owned(),
            _ => format!("Delete the folder and take it from one commit: git checkout COMMIT -- {}", self.shown()),
        };
        Error::Denied(format!("{} is not one complete state: {shown}{more}. {way}", self.shown()))
    }

    fn names(&self) -> Result<BTreeSet<String>> {
        let mut names = BTreeSet::new();
        let mut folders = vec![String::new()];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(self.records.join(&folder)).map_err(|e| failed(&self.records, &e))? {
                let entry = entry.map_err(|e| failed(&self.records, &e))?;
                let name = format!("{folder}{}", entry.file_name().to_string_lossy());
                let kind = entry.file_type().map_err(|e| failed(&entry.path(), &e))?;
                // Such as .gitattributes or what a file manager leaves behind.
                if name.rsplit('/').next().is_some_and(|name| name.starts_with('.')) || name == LIST {
                    continue;
                }
                if kind.is_dir() {
                    folders.push(name + "/");
                } else {
                    names.insert(name);
                }
            }
        }
        Ok(names)
    }

    fn seen(&self, name: &str) -> Result<Seen> {
        let path = self.records.join(name);
        let found = fs::symlink_metadata(&path).map_err(|e| failed(&path, &e))?;
        if !found.is_file() {
            return Err(self.mixed(&[name.to_owned()]));
        }
        let content = fs::read(&path).map_err(|e| failed(&path, &e))?;
        Ok(Seen(file_name(&content), found.len(), found.mtime() * 1_000_000_000 + found.mtime_nsec(), found.ino()))
    }

    /// Refuses if a file is not as `written` says. Files that an interrupted change brings may have their new content already.
    fn unchanged(&self, written: &mut Written, interrupted: &[Change]) -> Result<()> {
        let mut coming = BTreeMap::new();
        for change in interrupted {
            coming.extend(contents(change)?.into_iter().map(|(name, content)| (name, content.map(|c| file_name(c.as_bytes())))));
        }
        let found = self.names()?;
        let kept = self.store.file_names()?;
        let mut wrong: Vec<String> = Vec::new();
        let gone: Vec<String> = written.files.keys().filter(|name| !found.contains(*name)).cloned().collect();
        for name in found.iter().chain(&gone) {
            let old = written.files.get(name);
            let place = self.records.join(name);
            let now = match fs::symlink_metadata(&place) {
                Ok(m) if m.is_file() && old.is_some_and(|old| (old.1, old.2, old.3) == (m.len(), m.mtime() * 1_000_000_000 + m.mtime_nsec(), m.ino())) => {
                    continue;
                }
                Ok(m) if m.is_file() => Some(self.seen(name)?),
                Ok(_) => {
                    wrong.push(name.clone());
                    continue;
                }
                Err(_) => None,
            };
            let digest = now.as_ref().map(|now| &now.0);
            // An attachment is copied before the list has it, and deleted while the list still has it.
            let interrupted_file = name.strip_prefix(FILES).is_some_and(|content| match digest {
                Some(digest) => kept.contains(content) && digest == content,
                None => !kept.contains(content),
            });
            let fits = digest == old.map(|old| &old.0) || coming.get(name).is_some_and(|new| new.as_ref() == digest) || interrupted_file;
            match now {
                _ if !fits => wrong.push(name.clone()),
                // Only its time is new, as after a switch there and back.
                None => drop(written.files.remove(name)),
                Some(now) if old.is_some() => drop(written.files.insert(name.clone(), now)),
                _ => {}
            }
        }
        if wrong.is_empty() { Ok(()) } else { Err(self.mixed(&wrong)) }
    }

    /// Refuses files that do not fit their own list.
    fn checked(&self, snapshot: Snapshot) -> Result<Snapshot> {
        let found = self.names()?;
        let mut wrong: Vec<String> = snapshot.files.keys().filter(|name| !found.contains(*name)).cloned().collect();
        for name in &found {
            if snapshot.files.get(name).is_none_or(|digest| self.seen(name).map_or(true, |seen| seen.0 != *digest)) {
                wrong.push(name.clone());
            }
        }
        if wrong.is_empty() { Ok(snapshot) } else { Err(self.mixed(&wrong)) }
    }

    /// Brings the files from the state in `written` to the newest one.
    fn write(&self, written: &mut Written, newest: &Delta) -> Result<()> {
        let mut wanted = BTreeMap::new();
        for change in &newest.changes {
            wanted.extend(contents(change)?);
            if change.path == "tracker" {
                let successor = change.record.as_ref().and_then(|record| record["moved_to"]["name"].as_str());
                written.successor = successor.map(str::to_owned);
            }
        }
        for (name, content) in wanted {
            self.put(written, &name, content.as_ref().map(String::as_bytes))?;
        }
        // The contents of attachments never change under their name.
        let kept = self.store.file_names()?;
        let gone: Vec<_> = written.files.keys().filter_map(|name| name.strip_prefix(FILES)).filter(|name| !kept.contains(*name)).map(str::to_owned).collect();
        for name in gone {
            self.put(written, &format!("{FILES}{name}"), None)?;
        }
        for name in kept.into_iter().filter(|name| !written.files.contains_key(&format!("{FILES}{name}"))).collect::<Vec<_>>() {
            let content = self.store.get_files(std::slice::from_ref(&name))?.pop().flatten();
            self.put(written, &format!("{FILES}{name}"), content.as_deref())?;
        }
        written.revision.clone_from(&newest.revision.0);
        written.branch = self.branch();
        let list = Snapshot { tracker: written.tracker.clone(), revision: written.revision.clone(), files: digests(&written.files) };
        replace(&self.records.join(LIST), list.text().as_bytes())?;
        self.remember(written)
    }

    fn put(&self, written: &mut Written, name: &str, content: Option<&[u8]>) -> Result<()> {
        let path = self.records.join(name);
        let Some(content) = content else {
            written.files.remove(name);
            return match fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(failed(&path, &error)),
                _ => Ok(()),
            };
        };
        fs::create_dir_all(path.parent().unwrap_or(&self.records)).map_err(|e| failed(&path, &e))?;
        replace(&path, content)?;
        written.files.insert(name.to_owned(), self.seen(name)?);
        Ok(())
    }

    fn read(&self, snapshot: &Snapshot) -> Result<Vec<Change>> {
        Self::records_of(snapshot, &|name| fs::read(self.records.join(name)).ok())
    }

    fn records_of(snapshot: &Snapshot, read: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Vec<Change>> {
        let paths: BTreeSet<&str> = snapshot.files.keys().filter(|name| !name.starts_with(FILES)).filter_map(|name| Some(name.rsplit_once('.')?.0)).collect();
        let valid = paths.into_iter().filter(|path| check_path(path).is_ok());
        Ok(valid.filter_map(|path| Some(Change::put(path, record_of(&read(&format!("{path}.md")), &read(&format!("{path}.json")))?))).collect())
    }
}

impl Snapshot {
    fn text(&self) -> String {
        let files: String = self.files.iter().map(|(name, digest)| format!("{digest} {name}\n")).collect();
        format!("{HEAD}\ntracker {}\nrevision {}\n{files}", self.tracker, self.revision)
    }

    fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines().filter(|line| !line.starts_with('#'));
        let tracker = lines.next()?.strip_prefix("tracker ")?.to_owned();
        let revision = lines.next()?.strip_prefix("revision ")?.to_owned();
        let files = lines.map(|line| line.split_once(' ').map(|(digest, name)| (name.to_owned(), digest.to_owned()))).collect::<Option<BTreeMap<_, _>>>()?;
        let list = Self { tracker, revision, files };
        // Anything that a person or a merge has left in it.
        (list.text() == text).then_some(list)
    }
}

impl Backend for Folder {
    fn notice(&self) -> Option<String> {
        Some(format!("The issues are in {}. Commit that folder with your code. trk never commits or pushes it\n", self.shown()))
    }

    fn place(&self) -> Result<String> {
        Ok(self.records.display().to_string())
    }

    fn unsettled(&self) -> Result<Vec<String>> {
        let _lock = self.locked()?;
        let State::Current(written) = self.state()? else { return Ok(Vec::new()) };
        let (missing, branches) = Git::committed(&self.checkout, &self.shown(), LIST)?;
        let mut problems = Vec::new();
        if !missing.is_empty() {
            let shown = missing.iter().take(MOST).cloned().collect::<Vec<_>>().join(", ");
            let more = if missing.len() > MOST { format!(" and {} more", missing.len() - MOST) } else { String::new() };
            problems.push(format!("not committed: {shown}{more}. Commit {} completely", self.shown()));
        }
        for (branch, text) in branches {
            let Some(other) = Snapshot::read(&text) else { continue };
            // Only a copy of the whole repository could have written that, however few changes it has.
            if other.tracker == written.tracker && self.is_unknown(&other.revision)? {
                problems.push(format!("{branch} has other changes to {} from another copy of this repository. Decide which of the two counts", self.key));
            }
        }
        Ok(problems)
    }

    fn versions(&self, other: &str) -> Result<Versions> {
        let _lock = self.locked()?;
        let files = Git::files_at(&self.checkout, other, &self.shown())?;
        let files = files.ok_or_else(|| Error::Denied(format!("{other} has no files of {}. It is from before this tracker, or without it", self.key)))?;
        let list = files.get(LIST).and_then(|text| Snapshot::read(&String::from_utf8_lossy(text)));
        let whole = |list: &Snapshot| list.files.iter().all(|(name, digest)| files.get(name).is_some_and(|content| file_name(content) == *digest));
        let theirs = list.filter(whole).ok_or_else(|| Error::Denied(format!("{} on {other} is not one complete state, so it says nothing", self.shown())))?;
        let records = |changes: Vec<Change>| changes.into_iter().filter_map(|change| Some((change.path, change.record?))).collect::<BTreeMap<_, _>>();
        let there = records(Self::records_of(&theirs, &|name| files.get(name).cloned())?);
        let revision = number(&theirs.revision);
        // The files here can be in the middle of a merge, and then the store has the state that the owner knows.
        let (tracker, newest, here) = match (self.authority()?, self.state()) {
            (_, Ok(State::Older(own, _) | State::Unknown(own, _))) => (own.tracker.clone(), own.revision.clone(), records(self.read(&own)?)),
            (Some(written), _) => {
                let newest = self.store.sync(None)?;
                (written.tracker, newest.revision.0, records(newest.changes))
            }
            (None, Err(error)) => return Err(error),
            (None, Ok(State::Current(_))) => return Err(Error::Denied(format!("{} is incomplete", self.shown()))),
        };
        if theirs.tracker != tracker {
            return Err(Error::Denied(format!("{other} has another tracker with the key {}. Their issues have nothing in common", self.key)));
        }
        let known = self.beside("db").exists();
        let relation = if theirs.revision == newest {
            format!("{other} has the same state, revision {revision}")
        } else if known && self.is_unknown(&theirs.revision)? {
            format!(
                "{other} has revision {revision} from another copy of this repository. Only one side can count: merge it, then git checkout --ours -- {0} and repeat with trk what is missing. With --theirs, only the other copy can go on",
                self.shown()
            )
        } else if known {
            format!(
                "{other} has revision {revision} and this checkout has {}, both from here. Merge the older version of the code with the newer one",
                number(&newest)
            )
        } else {
            format!("{other} has revision {revision} and this checkout has {}. This copy cannot tell whether one follows from the other", number(&newest))
        };
        Ok(Versions { here, there, relation })
    }

    fn moves_with_checkout(&self) -> bool {
        true
    }

    fn remark(&self) -> Option<String> {
        self.remark.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    fn create(&self, records: &[Change], command: &Command) -> Result<Revision> {
        let _lock = self.locked()?;
        self.unlinked()?;
        match self.written()? {
            // Nobody has used it yet, because the first complete write ends the creation.
            Some(begun) if begun.revision.is_empty() => {
                for end in ["db", "db-wal", "db-shm"] {
                    let path = self.beside(end);
                    if let Err(error) = fs::remove_file(&path)
                        && error.kind() != ErrorKind::NotFound
                    {
                        return Err(failed(&path, &error));
                    }
                }
                self.put_aside()?;
            }
            _ if self.beside("db").exists() => {
                return Err(Error::Denied(format!("{} belongs to a tracker in this repository already", self.key)));
            }
            _ => {}
        }
        if self.records.exists() {
            return Err(Error::Denied(format!("there are already files of a tracker in {}", self.shown())));
        }
        let mut written = Written { tracker: Uuid::new_v4().to_string(), checkout: self.checkout.clone(), ..Written::default() };
        self.remember(&written)?;
        let revision = self.store.create(records, command)?;
        self.begin()?;
        self.write(&mut written, &self.store.sync(None)?)?;
        Ok(revision)
    }

    fn sync(&self, since: Option<&Revision>) -> Result<Delta> {
        let _lock = self.locked()?;
        let (delta, remark) = match self.state()? {
            State::Current(_) => (self.store.sync(since)?, None),
            State::Older(snapshot, why) | State::Unknown(snapshot, why) => {
                // Another tracker or another state never has the same list.
                let revision = Revision(format!("read-{}", file_name(snapshot.text().as_bytes())));
                let known = since == Some(&revision);
                let changes = if known { Vec::new() } else { self.read(&snapshot)? };
                (Delta { revision, complete: !known, changes }, Some(why))
            }
        };
        *self.remark.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = remark;
        Ok(delta)
    }

    fn commit(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome> {
        let _lock = self.locked()?;
        let mut written = self.current()?;
        let outcome = self.store.commit(base, changes, command)?;
        self.publish(&mut written, outcome)
    }

    fn republish(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome> {
        let _lock = self.locked()?;
        let mut written = self.current()?;
        let outcome = self.store.republish(base, changes, command)?;
        self.publish(&mut written, outcome)
    }

    fn find(&self, command_id: &str) -> Result<Option<Revision>> {
        let _lock = self.locked()?;
        // Completes what was interrupted: a change counts once the files have it.
        self.current()?;
        self.store.find(command_id)
    }

    fn removed(&self) -> Result<BTreeMap<String, Value>> {
        if self.beside("db").exists() { self.store.removed() } else { Ok(BTreeMap::new()) }
    }

    fn put_files(&self, files: &[(String, Vec<u8>)], now: bool) -> Result<()> {
        let _lock = self.locked()?;
        let mut written = self.current()?;
        self.store.put_files(files, now)?;
        if !now {
            return Ok(());
        }
        let newest = self.store.sync(Some(&Revision(written.revision.clone())))?;
        self.write(&mut written, &newest)
    }

    fn get_files(&self, names: &[String]) -> Result<Vec<Option<Vec<u8>>>> {
        let own = self.store.get_files(names)?;
        Ok(own.into_iter().zip(names).map(|(content, name)| content.or_else(|| fs::read(self.records.join(FILES).join(name)).ok())).collect())
    }

    fn missing_files(&self, names: &BTreeSet<String>) -> Result<BTreeSet<String>> {
        let missing = self.store.missing_files(names)?;
        Ok(missing.into_iter().filter(|name| !self.records.join(FILES).join(name).is_file()).collect())
    }

    fn keep_files(&self, base: &Revision, names: &BTreeSet<String>) -> Result<Option<usize>> {
        let _lock = self.locked()?;
        let mut written = self.current()?;
        let gone = self.store.keep_files(base, names)?;
        if gone.is_some_and(|gone| gone > 0) {
            let newest = self.store.sync(Some(&Revision(written.revision.clone())))?;
            self.write(&mut written, &newest)?;
        }
        Ok(gone)
    }

    fn compact(&self) -> Result<Option<String>> {
        let _lock = self.locked()?;
        self.current()?;
        self.store.compact()
    }

    /// Puts the newest state into this checkout. Files that are no state of this tracker are kept beside the store.
    fn rewrite(&self) -> Result<Option<String>> {
        let _lock = self.locked()?;
        self.unlinked()?;
        let Some(written) = self.authority()?.filter(|written| !written.revision.is_empty()) else { return Ok(None) };
        if let Some(other) = self.elsewhere(&written) {
            return Err(Error::Denied(format!("{} is changed only in {}", self.key, other.display())));
        }
        let snapshot = self.snapshot().ok().flatten();
        if snapshot.as_ref().is_some_and(|snapshot| snapshot.tracker != written.tracker) {
            return Err(self.stranger());
        }
        // Read before anything is touched, in case the store is damaged.
        let newest = self.store.sync(None)?;
        let behind = self.is_unknown(&written.revision)?;
        let known = match self.state() {
            Ok(State::Current(_)) => return Ok(None),
            Ok(State::Unknown(_, why)) => return Err(Error::Denied(why)),
            Ok(State::Older(..)) => true,
            Err(error @ Error::Unreachable(_)) => return Err(error),
            Err(Error::Denied(why)) if behind => return Err(Error::Denied(why)),
            Err(Error::Denied(_)) if self.names_unknown() => {
                return Err(Error::Denied(format!(
                    "the files in {0} have changes that .git/trk does not know, from another copy or after an old backup. See them with trk doctor --compare BRANCH. Decide which side counts: git checkout --ours -- {0}, or --theirs",
                    self.shown()
                )));
            }
            Err(Error::Denied(_)) => false,
        };
        let aside = self.put_aside()?;
        let mut fresh = Written { tracker: written.tracker, checkout: self.checkout.clone(), ..Written::default() };
        if let Err(error) = self.begin().and_then(|()| self.write(&mut fresh, &newest)) {
            if let Some(aside) = aside {
                let _ = fs::remove_dir_all(&self.records);
                let _ = fs::rename(aside, &self.records);
            }
            return Err(error);
        }
        let mut said = format!("wrote revision {} into {}", number(&fresh.revision), self.shown());
        if let Some(aside) = aside
            && !(known && discard(&aside, snapshot.as_ref()))
        {
            said += &format!(". The files before are in {}", aside.display());
        }
        Ok(Some(said + "\n"))
    }

    fn adopt(&self) -> Result<()> {
        if self.snapshot()?.is_none() {
            self.rewrite()?;
        }
        Ok(())
    }
}

impl Folder {
    /// Moves the files out of the checkout and returns where they are.
    fn put_aside(&self) -> Result<Option<PathBuf>> {
        if !self.records.exists() {
            return Ok(None);
        }
        let name = format!("replaced-{}", &Uuid::new_v4().simple().to_string()[..8]);
        let aside = self.beside(&name);
        if fs::rename(&self.records, &aside).is_ok() {
            return Ok(Some(aside));
        }
        // The repository can be on another disk than the checkout.
        let aside = self.records.with_file_name(format!("{}.{name}", self.key));
        fs::rename(&self.records, &aside).map_err(|e| failed(&self.records, &e))?;
        Ok(Some(aside))
    }

    fn begin(&self) -> Result<()> {
        fs::create_dir_all(&self.records).map_err(|e| failed(&self.records, &e))?;
        replace(&self.records.join(".gitattributes"), ATTRIBUTES.as_bytes())
    }
}

impl Folder {
    fn publish(&self, written: &mut Written, outcome: Outcome) -> Result<Outcome> {
        if outcome == Outcome::Stale {
            return Ok(outcome);
        }
        // Not known to be complete as long as a file is missing. The next command completes it, or says why it cannot.
        let stored = self.store.sync(Some(&Revision(written.revision.clone()))).and_then(|newest| self.write(written, &newest));
        Ok(if stored.is_ok() { outcome } else { Outcome::Unknown })
    }
}

/// Why `key` cannot be used for a new tracker in this repository: it has one already, although this branch may not have its files.
pub fn reserved(directory: &Path, key: &str) -> Option<String> {
    let path = authority(&common_folder(directory)?, key).with_extension("written");
    let written: Written = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
    if written.revision.is_empty() {
        return None;
    }
    Some(match written.successor {
        Some(name) => format!("{key} belongs to a tracker that has moved to \"{name}\". Get the current .trk/config.toml, or choose another key"),
        None => format!(
            "{key} belongs to a tracker in this repository, last seen on {}. Go to that branch, bring it here with --backend git-folder --existing, or choose another key",
            written.branch
        ),
    })
}

/// What this repository knows about a tracker of its own with this key, also if the project does not name it any more.
pub fn left_here(directory: &Path, key: &str) -> Option<Box<dyn Backend>> {
    let path = authority(&common_folder(directory)?, key);
    // Straight from the store, because the files can be gone or older.
    (reserved(directory, key).is_some() && path.exists()).then(|| Box::new(Local::at(path)) as Box<dyn Backend>)
}

/// Deletes the files of a state that the store has too. `false` if something else was there, which stays.
fn discard(aside: &Path, snapshot: Option<&Snapshot>) -> bool {
    let own = snapshot.iter().flat_map(|snapshot| snapshot.files.keys().map(String::as_str)).chain([LIST, ".gitattributes"]);
    own.for_each(|name| drop(fs::remove_file(aside.join(name))));
    // Only empty folders go.
    ["issues", "files", ""].iter().for_each(|folder| drop(fs::remove_dir(aside.join(folder))));
    !aside.exists()
}

fn authority(common: &Path, key: &str) -> PathBuf {
    common.join("trk").join(format!("{}.db", key.to_lowercase()))
}

/// The Git folder shared by all working copies of a clone, found without starting Git.
pub fn common_folder(root: &Path) -> Option<PathBuf> {
    let git = root.join(".git");
    if git.is_dir() {
        return Some(git);
    }
    let pointer = fs::read_to_string(&git).ok()?;
    let own = root.join(pointer.strip_prefix("gitdir:")?.trim());
    match fs::read_to_string(own.join("commondir")) {
        Ok(common) => Some(own.join(common.trim())),
        Err(_) => Some(own),
    }
}

/// The files of a record with their content, `None` for one that must not be there.
fn contents(change: &Change) -> Result<BTreeMap<String, Option<String>>> {
    let [text, rest] = document_files(change)?;
    Ok(BTreeMap::from([(format!("{}.md", change.path), text), (format!("{}.json", change.path), rest)]))
}

fn digests(files: &BTreeMap<String, Seen>) -> BTreeMap<String, String> {
    files.iter().map(|(name, seen)| (name.clone(), seen.0.clone())).collect()
}

/// `12` of `12-0af31c`, which is what a person can compare.
fn number(revision: &str) -> &str {
    revision.split('-').next().unwrap_or(revision)
}

/// Complete or not at all, also when the power fails.
fn replace(path: &Path, content: &[u8]) -> Result<()> {
    let folder = path.parent().unwrap_or(Path::new("."));
    let partial = folder.join(format!(".{}.new", Uuid::new_v4().simple()));
    let write = || {
        let mut file = File::create(&partial)?;
        file.write_all(content)?;
        file.sync_all()?;
        fs::rename(&partial, path)?;
        File::open(folder)?.sync_all()
    };
    write().map_err(|e| {
        let _ = fs::remove_file(&partial);
        failed(path, &e)
    })
}

fn failed(path: &Path, error: &std::io::Error) -> Error {
    Error::Denied(format!("{}: {error}", path.display()))
}
