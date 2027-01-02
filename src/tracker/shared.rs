//! What several repositories of one computer share of a tracker, `docs/specs/storage.md#several-repositories-on-one-computer`.
//!
//! Each repository has a folder of its own. As soon as a second one has a tracker with the same address, what they share moves to a folder that
//! belongs to the address and to none of them. Nothing ever leaves that folder: a repository that gets another address goes to the folder of that
//! one, and finds everything again when it comes back.

use super::{Attempt, Pending};
use crate::storage::{self, Place};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

const CARD: &str = "place.json";
const ADDRESS: &str = "address.json";
/// The name of the shared folder that a repository uses instead of its own. In a file of its own, which is only written by whoever holds the
/// gate, because somebody else may write the others with what they have read before.
const JOINED: &str = "joined";
/// The folder that it has used before, if something may still wait there.
const FORMER: &str = "former";
/// The same once everything from there has come along. A command that began before can still write something there.
const FOLLOWED: &str = "followed";
/// In a shared folder: from which one it was copied, and the number of the last note there at that time.
const COPIED: &str = "copied";
/// The copied claims, until somebody has asked the tracker which of them it knows, each with the number of its last copied note.
const UNCHECKED: &str = "unchecked";
/// A folder that is being filled. Only whoever holds the gate has one.
const DRAFT: &str = "draft-";
/// Which repository has changed the tracker last, and when.
const CHANGED: &str = "changed";
/// Every command holds it while it runs, so that no other one moves what it is about to write.
const USED: &str = "used.lock";

/// Whose folder this is. A damaged one is written anew.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Card {
    /// The repository, the same for all its worktrees. For Git its .git folder.
    root: PathBuf,
    /// The worktree that was used first. An address can be relative to it.
    worktree: PathBuf,
    settings: Map<String, Value>,
}

/// Where the tracker of a repository is, and what that was read from, so that it is asked for again only after a change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Address {
    stamp: Option<String>,
    address: Option<String>,
    /// When it could not be read, in seconds. Asking costs processes, and a strange configuration stays strange.
    #[serde(default)]
    failed: Option<u64>,
}

pub struct Shared {
    /// Where claims, waiting notes and interrupted commands lie.
    pub folder: PathBuf,
    /// Why a claim of another repository with the same tracker may not count here yet.
    pub waits: Option<String>,
    /// Whether the tracker was somewhere else when this repository was used last.
    pub moved: bool,
    /// Whether another repository has the same tracker.
    others: bool,
    own: PathBuf,
    used: Vec<File>,
}

/// A repository of this computer, by the name that people know and its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Repository {
    pub name: String,
    pub root: PathBuf,
}

/// Another repository of this computer that has the same tracker.
pub struct Near {
    pub repository: Repository,
    /// A checkout of it, which has its settings.
    pub worktree: PathBuf,
    /// Why its claims do not count here yet.
    pub waits: Option<String>,
}

/// Another repository with a tracker of the same key.
struct Other {
    folder: PathBuf,
    card: Card,
    joined: Option<String>,
}

fn hash(text: &str) -> String {
    Sha256::digest(text).iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Replaces a file as a whole, because others read it at any time.
fn replace(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let draft = path.with_extension(uuid::Uuid::new_v4().to_string());
    fs::write(&draft, content)?;
    fs::rename(draft, path)
}

fn lock_file(folder: &Path) -> std::io::Result<File> {
    fs::create_dir_all(folder)?;
    File::options().create(true).truncate(false).write(true).open(folder.join(USED))
}

fn in_use(folder: &Path) -> std::io::Result<File> {
    let file = lock_file(folder)?;
    file.lock_shared()?;
    Ok(file)
}

/// The folder alone, if no command uses it at this moment.
fn unused(folder: &Path) -> std::io::Result<Option<File>> {
    let file = lock_file(folder)?;
    Ok(file.try_lock().is_ok().then_some(file))
}

impl Card {
    fn read(folder: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(folder.join(CARD)).ok()?).ok()
    }

    fn write(&self, folder: &Path) -> std::io::Result<()> {
        replace(&folder.join(CARD), &serde_json::to_vec(self).expect("a card can be encoded"))
    }

    fn stamp(&self) -> String {
        let config = fs::metadata(self.root.join("config")).ok();
        let written = config.map(|file| (file.len(), file.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map(|at| at.as_nanos())));
        hash(&format!("{}\n{written:?}", Value::Object(self.settings.clone())))
    }

    /// Asks the backend, which can start processes. A tracker in a checkout belongs to this repository alone.
    fn ask(&self, data: &Path) -> Option<String> {
        if storage::is_in_checkout(&self.settings) {
            return Some(format!("checkout {}", self.root.display()));
        }
        let directory = if self.worktree.exists() { &self.worktree } else { &self.root };
        storage::whereabouts(&self.settings, &Place { tracker: "place".into(), directory: directory.clone(), data: data.to_owned() })
    }

    /// The address of another repository, which is asked for again only after a change.
    fn address(&self, folder: &Path, data: &Path) -> Option<String> {
        let (known, stamp) = (Address::read(folder), self.stamp());
        if known.holds(&stamp) {
            return known.address;
        }
        let address = self.ask(data);
        drop(Address::new(stamp, address.clone()).write(folder));
        address
    }
}

impl Address {
    fn read(folder: &Path) -> Self {
        fs::read(folder.join(ADDRESS)).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
    }

    fn new(stamp: String, address: Option<String>) -> Self {
        let failed = address.is_none().then(seconds);
        Self { stamp: Some(stamp), address, failed }
    }

    /// Whether it still says something. What could not be read is tried again after some minutes.
    fn holds(&self, stamp: &String) -> bool {
        const AGAIN: u64 = 600;
        self.stamp.as_ref() == Some(stamp) && (self.address.is_some() || self.failed.is_some_and(|at| seconds().saturating_sub(at) < AGAIN))
    }

    fn write(&self, folder: &Path) -> std::io::Result<()> {
        replace(&folder.join(ADDRESS), &serde_json::to_vec(self).expect("an address can be encoded"))
    }
}

fn seconds() -> u64 {
    UNIX_EPOCH.elapsed().map_or(0, |since| since.as_secs())
}

/// The folder of this name, if it is complete.
fn there(all: &Path, name: &str) -> Option<PathBuf> {
    Some(all.join(name)).filter(|folder| folder.join("pending.db").exists())
}

/// Beside the folder with those of all repositories.
fn shared_folders(own: &Path) -> Option<PathBuf> {
    Some(own.parent()?.with_file_name("shared"))
}

/// The shared folder that a repository uses. Its own counts as long as this one is not there, which is so if joining was interrupted.
fn joined(own: &Path) -> Option<String> {
    let name = fs::read_to_string(own.join(JOINED)).ok()?;
    there(&shared_folders(own)?, &name).map(|_| name)
}

/// The repository itself, because a folder that became one only later has left a card of its former self.
fn place(root: &Path) -> PathBuf {
    storage::common_folder(root).and_then(|git| git.canonicalize().ok()).unwrap_or_else(|| root.to_owned())
}

/// The folders of the other repositories that are still there and have a tracker of this key.
fn beside(own: &Path) -> Vec<Other> {
    let Some((name, parent)) = own.file_name().and_then(|name| name.to_str()).zip(own.parent()) else { return Vec::new() };
    let Some((key, _)) = name.rsplit_once('-') else { return Vec::new() };
    let Ok(entries) = fs::read_dir(parent) else { return Vec::new() };
    let others = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
    let others = others.filter(|other| other != name && other.rsplit_once('-').is_some_and(|(of, _)| of == key));
    let myself = Card::read(own).map(|card| place(&card.root));
    others
        .filter_map(|other| {
            let folder = parent.join(other);
            let card = Card::read(&folder)?;
            (card.root.exists() && Some(place(&card.root)) != myself).then(|| Other { joined: joined(&folder), folder, card })
        })
        .collect()
}

/// Every repository of this computer that has used a tracker: where it is, a worktree of it and the settings of the tracker.
pub fn in_use_here(data: &Path) -> Vec<(PathBuf, PathBuf, Map<String, Value>)> {
    let folders = fs::read_dir(data.join("copies")).into_iter().flatten().flatten();
    let cards = folders.filter_map(|folder| Card::read(&folder.path())).filter(|card| card.worktree.exists());
    let mut found: Vec<_> = cards.map(|card| (place(&card.root), card.worktree, card.settings)).collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The same, after the commands that run at this moment.
fn unused_soon(folder: &Path) -> std::io::Result<Option<File>> {
    for _ in 0..100 {
        if let Some(file) = unused(folder)? {
            return Ok(Some(file));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(None)
}

/// Everything that is shared and lies in a folder of its own. What belongs to one repository alone stays.
fn parts(folder: &Path) -> Vec<PathBuf> {
    let listed = |folder: PathBuf| fs::read_dir(folder).into_iter().flatten().filter_map(|entry| Some(entry.ok()?.path())).filter(|path| path.is_file());
    let edited = listed(folder.join("drafts")).filter(|path| path.extension().is_none_or(|x| x != "lock"));
    let files = ["pending.db", "pending.db-wal", "pending.db-shm"].map(|name| folder.join(name)).into_iter().filter(|path| path.exists());
    files.chain(listed(folder.join("attempts"))).chain(edited).collect()
}

/// Copies what is shared. Nobody may use either folder.
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for path in parts(from) {
        let target = to.join(path.strip_prefix(from).expect("it lies there"));
        fs::create_dir_all(target.parent().unwrap_or(to))?;
        let written = fs::metadata(&path)?.modified()?;
        fs::copy(&path, &target)?;
        // The age of an interrupted command decides whether the same words still mean it.
        File::options().write(true).open(&target)?.set_modified(written)?;
        File::open(&target)?.sync_all()?;
    }
    Ok(())
}

/// Takes interrupted commands and unfinished texts along to a folder that has some already.
fn add_files(from: &Path, to: &Path) -> std::io::Result<()> {
    for path in parts(from).into_iter().filter(|path| path.parent() != Some(from)) {
        let target = to.join(path.strip_prefix(from).expect("it lies there"));
        if target.exists() && fs::read(&target)? != fs::read(&path)? {
            let name = path.file_name().unwrap_or_default().display();
            return Err(std::io::Error::other(format!(
                "the address of the tracker has changed, and the text {name} of trk edit waits here and with the former address. Go back to that address and finish it"
            )));
        }
        fs::create_dir_all(target.parent().unwrap_or(to))?;
        let written = fs::metadata(&path)?.modified()?;
        fs::copy(&path, &target)?;
        File::options().write(true).open(&target)?.set_modified(written)?;
        File::open(&target)?.sync_all()?;
    }
    Ok(())
}

fn clear(folder: &Path) -> std::io::Result<()> {
    parts(folder).iter().try_for_each(fs::remove_file)
}

/// What waits in the folder of one repository and has to be settled there before its claims can go along.
fn waiting(folder: &Path) -> Result<Option<&'static str>, String> {
    match Attempt::waiting(folder).map_err(|error| error.to_string())? {
        Some(why) => Ok(Some(why)),
        None => Ok((!Pending::quiet(folder, None).map_err(|error| error.to_string())?).then_some("a note waits there")),
    }
}

/// Whether anything would be missed without this folder.
fn holds(folder: &Path) -> bool {
    folder.join("pending.db").exists()
        && (waiting(folder).map_or(true, |why| why.is_some()) || Pending::open(folder).and_then(|own| own.held()).is_ok_and(|held| !held.is_empty()))
}

/// One process at a time decides what lies where. Each step can be interrupted and is then done again.
struct Gate {
    _lock: File,
    all: PathBuf,
}

impl Gate {
    fn enter(all: &Path) -> std::io::Result<Self> {
        fs::create_dir_all(all)?;
        let lock = File::options().create(true).truncate(false).write(true).open(all.join("gate.lock"))?;
        lock.lock()?;
        for entry in fs::read_dir(all)?.flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with(DRAFT)) {
            fs::remove_dir_all(entry.path())?;
        }
        Ok(Self { _lock: lock, all: all.to_owned() })
    }

    fn draft(&self) -> PathBuf {
        self.all.join(format!("{DRAFT}{}", uuid::Uuid::new_v4()))
    }

    /// Makes a folder of this name from all that a repository has. Nobody may use its own.
    fn found(&self, own: &Path, name: &str) -> std::io::Result<()> {
        let draft = self.draft();
        copy(own, &draft)?;
        // Before the folder is there, so that from its first moment on only one of the two counts.
        replace(&own.join(JOINED), name.as_bytes())?;
        self.put(&draft, name)?;
        clear(own)
    }

    fn put(&self, draft: &Path, name: &str) -> std::io::Result<()> {
        let home = self.all.join(name);
        if home.exists() {
            fs::remove_dir_all(&home)?;
        }
        fs::rename(draft, home)
    }
}

/// Every copied claim with the number of the last copied note, for a later look at what the tracker knows.
fn remember(from: &Path, home: &Path) -> Result<(), String> {
    let failed = |error: crate::storage::Error| error.to_string();
    let path = home.join(UNCHECKED);
    let mut all: Vec<(String, i64)> = fs::read(&path).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
    let newest = Pending::newest(home).map_err(failed)?;
    all.extend(Pending::open(from).and_then(|from| from.held()).map_err(failed)?.into_iter().map(|held| (held.run, newest)));
    replace(&path, &serde_json::to_vec(&all).expect("names can be encoded")).map_err(|error| error.to_string())
}

fn name_of(own: &Path, address: &str) -> String {
    let key = own.file_name().and_then(|name| name.to_str()).and_then(|name| name.rsplit_once('-')).map_or("", |(key, _)| key);
    format!("{key}-{}", hash(address))
}

impl Shared {
    fn alone(own: &Path, used: Option<File>) -> Self {
        Self { folder: own.to_owned(), waits: None, moved: false, others: false, own: own.to_owned(), used: used.into_iter().collect() }
    }

    /// Finds the folder that counts for a repository. Whatever goes wrong before it shares anything only means that it works alone, as if it
    /// were the only one. Afterwards that would hide what it has stored, so the command is refused.
    pub fn of(own: &Path, (root, worktree): (&Path, &Path), settings: &Map<String, Value>, data: &Path) -> Result<Self, String> {
        let Ok(lock) = in_use(own) else { return Ok(Self::alone(own, None)) };
        let before = Card::read(own);
        let mut card = before.clone().unwrap_or_else(|| Card { root: root.to_owned(), worktree: worktree.to_owned(), settings: settings.clone() });
        if card.settings != *settings {
            card.settings = settings.clone();
            card.worktree = worktree.to_owned();
        }
        let (known, stamp) = (Address::read(own), card.stamp());
        let mut address = known.address.clone();
        let mut moved = false;
        if !known.holds(&stamp) {
            address = card.ask(data);
            match (&known.address, &address) {
                (Some(old), Some(new)) if old != new => {
                    moved = true;
                    Self::file_away(own, &data.join("shared"), &name_of(own, old), lock)?;
                }
                // With the folder of the former address, its notes would go to another tracker.
                (Some(_), None) => return Err("the address of the tracker has changed and cannot be read. Check its remote, or repeat the command".into()),
                _ => drop(lock),
            }
            if before.as_ref() != Some(&card) && card.write(own).is_err() || Address::new(stamp, address.clone()).write(own).is_err() {
                return Ok(Self::alone(own, None));
            }
        } else {
            drop(lock);
        }
        Self::found(own, &card, address.as_deref(), data).map(|shared| Self { moved, ..shared })
    }

    /// Before a repository alone goes to another address, what it has gets the folder of the former one, where it is found again.
    fn file_away(own: &Path, all: &Path, name: &str, lock: File) -> Result<(), String> {
        let failed = |error: std::io::Error| error.to_string();
        drop(lock);
        if joined(own).is_some() || !holds(own) {
            return Ok(());
        }
        let gate = Gate::enter(all).map_err(failed)?;
        let Some(_lock) = unused_soon(own).map_err(failed)? else { return Err("another trk command is running in this repository. Repeat this one".into()) };
        match there(all, name) {
            _ if joined(own).is_some() => Ok(()),
            None => gate.found(own, name).map_err(failed),
            Some(home) => {
                add_files(own, &home).map_err(failed)?;
                Pending::follow(own, &home, 0).map_err(|error| error.to_string())?;
                replace(&own.join(JOINED), name.as_bytes()).and_then(|()| clear(own)).map_err(failed)
            }
        }
    }

    fn found(own: &Path, card: &Card, address: Option<&str>, data: &Path) -> Result<Self, String> {
        let Ok(lock) = in_use(own) else { return Ok(Self::alone(own, None)) };
        let (mine, mut others, all) = (joined(own), beside(own), data.join("shared"));
        let Some(address) = address.filter(|_| mine.is_some() || !others.is_empty()) else { return Ok(Self::alone(own, Some(lock))) };
        let name = name_of(own, address);
        others.retain(|other| other.card.address(&other.folder, data).as_deref() == Some(address));
        // One that shares elsewhere comes along with its own next command.
        if mine.as_ref() == Some(&name) && others.iter().all(|other| other.joined.is_some()) {
            return Self::enter(own, all.join(&name), lock);
        }
        if others.is_empty() && mine.is_none() {
            return Ok(Self::alone(own, Some(lock)));
        }
        drop(lock);
        let problems = Self::settle(own, &all, &name, &others, card);
        let Ok(lock) = in_use(own) else { return Ok(Self::alone(own, None)) };
        let why = match problems {
            Ok(why) => why,
            Err(error) => Some(format!("The claims of the repositories on this computer could not be joined: {error}")),
        };
        match joined(own) {
            Some(now) if now == name => Self::enter(own, all.join(&name), lock).map(|shared| Self { waits: why.or(shared.waits), ..shared }),
            Some(_) => Err(why.unwrap_or_else(|| "the address of the tracker has just changed. Repeat the command".into())),
            None => Ok(Self { waits: why, others: !others.is_empty(), ..Self::alone(own, Some(lock)) }),
        }
    }

    fn enter(own: &Path, folder: PathBuf, lock: File) -> Result<Self, String> {
        let other = in_use(&folder).map_err(|error| format!("cannot use {}: {error}", folder.display()))?;
        Self::catch_up(own, &folder)?;
        Ok(Self { folder, waits: Self::left_behind(own), moved: false, others: true, own: own.to_owned(), used: vec![lock, other] })
    }

    /// Brings what a command has written into the folder of the former address after this repository had left it, because it began before that.
    fn catch_up(own: &Path, home: &Path) -> Result<(), String> {
        let Ok(former) = fs::read_to_string(own.join(FOLLOWED)) else { return Ok(()) };
        let Some(from) = shared_folders(own).and_then(|all| there(&all, &former)).filter(|from| from != home) else { return Ok(()) };
        let failed = |error: crate::storage::Error| error.to_string();
        if Some(Pending::newest(&from).map_err(failed)?) > Pending::brought(home, &former).map_err(failed)? {
            remember(&from, home)?;
            Pending::follow(&from, home, 0).map_err(failed)?;
            remember(&from, home)?;
        }
        Ok(())
    }

    /// Whether the folder that counted last still counts, as far as that can be told without asking anybody.
    pub fn is_settled(own: &Path, settings: &Map<String, Value>) -> bool {
        Card::read(own).is_none_or(|card| card.settings == *settings && Address::read(own).stamp == Some(card.stamp()))
    }

    /// What waits for the address that this repository had before.
    pub fn left_behind(own: &Path) -> Option<String> {
        let name = fs::read_to_string(own.join(FORMER)).ok()?;
        let why = waiting(&there(&shared_folders(own)?, &name)?).ok()??;
        let why = why.split(". ").next().unwrap_or(why).replace(" there", "");
        Some(format!("For the former address of this tracker {why}. It is there again as soon as this repository has that address"))
    }

    /// Brings every repository with this address into the folder named here. Returns what still keeps a repository out.
    fn settle(own: &Path, all: &Path, name: &str, others: &[Other], card: &Card) -> Result<Option<String>, String> {
        let failed = |error: std::io::Error| error.to_string();
        let stored = |error: crate::storage::Error| error.to_string();
        let gate = Gate::enter(all).map_err(failed)?;
        let home = all.join(name);
        let called = |other: Option<&Other>| other.map_or_else(|| called(&card.root), |other| called(&other.card.root));
        if there(all, name).is_none() {
            // Left by somebody who was interrupted. It would count from the moment when the folder is there, with all that is missing in it.
            for folder in fs::read_dir(own.parent().unwrap_or(own)).map_err(failed)?.flatten().map(|entry| entry.path().join(JOINED)) {
                if fs::read_to_string(&folder).is_ok_and(|other| other == name) {
                    fs::remove_file(folder).map_err(failed)?;
                }
            }
        }
        let mut problem = None;
        let (mut open, mut former) = (Vec::new(), None);
        for (folder, other) in std::iter::once((own, None)).chain(others.iter().map(|other| (other.folder.as_path(), Some(other)))) {
            match joined(folder) {
                Some(now) if now == name => {}
                Some(now) if folder == own => former = Some(now),
                // It comes here with its own next command.
                Some(_) => {}
                None => match unused(folder).map_err(failed)? {
                    Some(lock) => open.push((folder, other, lock)),
                    None => drop(problem.get_or_insert_with(|| format!("Another trk command is running in {}. Repeat this one", called(other)))),
                },
            }
        }
        if there(all, name).is_none() {
            if let Some(at) = open.iter().position(|(folder, ..)| holds(folder)) {
                // The first one brings all that it has, also an interrupted command.
                gate.found(open[at].0, name).map_err(failed)?;
                open.remove(at);
            } else {
                let draft = gate.draft();
                // A tracker that moves and a copy of it for a trial look the same here. A copy of what waits is right for both: it goes along
                // with the first and is still there after the second.
                if let Some(former) = &former {
                    let from = all.join(former);
                    let Some(_lock) = unused_soon(&from).map_err(failed)? else {
                        return Err("another trk command is running with the former address. Repeat this one".into());
                    };
                    copy(&from, &draft).map_err(failed)?;
                    remember(&from, &draft)?;
                    fs::write(draft.join(COPIED), format!("{former} {}", Pending::newest(&from).map_err(stored)?)).map_err(failed)?;
                } else {
                    drop(Pending::open(&draft).map_err(stored)?);
                }
                gate.put(&draft, name).map_err(failed)?;
            }
        }
        if let Some(former) = former {
            let copied = fs::read_to_string(home.join(COPIED)).ok();
            let after = copied.as_deref().and_then(|text| text.split_once(' ')).filter(|(from, _)| *from == former).and_then(|(_, newest)| newest.parse().ok());
            // What came after the copy follows with whoever comes later. Anything else belongs to a tracker that nobody has copied from.
            let along = match after {
                Some(after) => {
                    remember(&all.join(&former), &home)?;
                    Pending::follow(&all.join(&former), &home, after).map_err(stored)?;
                    remember(&all.join(&former), &home)?;
                    true
                }
                None => false,
            };
            if along {
                replace(&own.join(FOLLOWED), former.as_bytes()).map_err(failed)?;
                drop(fs::remove_file(own.join(FORMER)))
            } else {
                replace(&own.join(FORMER), former.as_bytes()).map_err(failed)?
            }
            // Commands that run here at this moment began with the former address and end there.
            replace(&own.join(JOINED), name.as_bytes()).map_err(failed)?;
        }
        for (folder, other, _lock) in &open {
            let why = match Attempt::waiting(folder).map_err(failed)? {
                Some(why) => Some(why),
                None => Pending::bring(folder, &home, 0).map_err(stored)?,
            };
            if let Some(why) = why {
                problem.get_or_insert_with(|| format!("{} does not share its claims yet: {why}", called(*other)));
                continue;
            }
            replace(&folder.join(JOINED), name.as_bytes()).map_err(failed)?;
            clear(folder).map_err(failed)?;
        }
        Ok(problem)
    }

    /// The screen stays open for hours and only reads in between. Nobody else shall wait for it.
    pub fn release(&mut self) {
        self.used.clear();
    }

    /// The claims that were copied from a former address, as long as nobody has checked which of them belong here.
    pub fn unchecked(&self) -> Option<Vec<(String, i64)>> {
        serde_json::from_slice(&fs::read(self.folder.join(UNCHECKED)).ok()?).ok()
    }

    pub fn checked(&self) {
        drop(fs::remove_file(self.folder.join(UNCHECKED)));
    }

    /// Whether the folder has changed since, because another command has joined the repository or left.
    pub fn is_outdated(&self) -> bool {
        Self::last(&self.own).as_ref().unwrap_or(&self.own) != &self.folder
    }

    /// Tells the other repositories that their copies miss something. Each has its own, and a session that goes from one to the next would
    /// otherwise not see for a while what it has just done.
    pub fn changed(&self) {
        if self.others {
            // Only a hint. Without it they see the change with their next look at the tracker.
            drop(replace(&self.folder.join(CHANGED), self.own.as_os_str().as_encoded_bytes()));
        }
    }

    /// Whether another repository has changed something after a copy of this age was fetched.
    pub fn is_overtaken(&self, age: Duration) -> bool {
        let file = self.folder.join(CHANGED);
        self.others
            && fs::read(&file).is_ok_and(|by| by != self.own.as_os_str().as_encoded_bytes())
            && fs::metadata(&file).and_then(|file| file.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|since| since <= age))
    }

    /// The shared folder that counted last, for a quick look that asks nobody.
    pub fn last(own: &Path) -> Option<PathBuf> {
        Some(shared_folders(own)?.join(joined(own)?))
    }

    /// The other repositories that share the folder of this one, by name.
    pub fn repositories(own: &Path) -> Vec<Repository> {
        Self::near(own).into_iter().filter(|near| near.waits.is_none()).map(|near| near.repository).collect()
    }

    /// The other repositories with the same tracker, as far as the files say it. Asks nobody and brings none of them in.
    pub fn near(own: &Path) -> Vec<Near> {
        const UNUSED: &str = "no command has run there since. The next one there or here changes that";
        let (joined, address) = (joined(own), Address::read(own).address);
        let mut found: BTreeMap<PathBuf, Near> = BTreeMap::new();
        for other in beside(own) {
            let shares = joined.is_some() && other.joined == joined;
            if !shares && (address.is_none() || Address::read(&other.folder).address != address) {
                continue;
            }
            let why = || Attempt::waiting(&other.folder).ok().flatten().unwrap_or(UNUSED);
            let root = place(&other.card.root);
            let near = Near {
                waits: (!shares).then(|| why().replace(" here", " there")),
                repository: Repository { name: called(&root), root: root.clone() },
                worktree: other.card.worktree,
            };
            // A folder that is left from before says less than the one that is used.
            if shares || !found.contains_key(&root) {
                found.insert(root, near);
            }
        }
        let mut found: Vec<_> = found.into_values().collect();
        found.sort_by(|a, b| (&a.repository.name, &a.repository.root).cmp(&(&b.repository.name, &b.repository.root)));
        // Two clones are often called the same, so the folder around them tells which one is meant.
        let own = Card::read(own).map(|card| called(&card.root));
        let names: Vec<_> = found.iter().map(|one| one.repository.name.clone()).chain(own).collect();
        for one in found.iter_mut().map(|near| &mut near.repository) {
            if names.iter().filter(|name| **name == one.name).count() > 1 {
                one.name = longer(&one.root);
            }
        }
        found
    }
}

/// The folder of a repository as people call it. All worktrees of a clone have the same.
pub fn called(root: &Path) -> String {
    let place = if root.file_name().is_some_and(|name| name == ".git") { root.parent().unwrap_or(root) } else { root };
    place.file_name().map_or_else(|| place.display().to_string(), |name| name.to_string_lossy().into_owned())
}

fn longer(root: &Path) -> String {
    let place = if root.file_name().is_some_and(|name| name == ".git") { root.parent().unwrap_or(root) } else { root };
    let around = place.parent().and_then(Path::file_name).map(|name| format!("{}/", name.to_string_lossy())).unwrap_or_default();
    format!("{around}{}", called(root))
}
