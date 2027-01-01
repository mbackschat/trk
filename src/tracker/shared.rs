//! What several repositories of one computer share of a tracker, `docs/specs/storage.md#several-repositories-on-one-computer`.
//!
//! Each repository has a folder of its own. As soon as a second one has a tracker with the same address, what they share moves to a folder that
//! belongs to the address and to none of them, so that whatever happens to one repository takes nothing away from the others.

use super::{Attempt, Pending};
use crate::storage::{self, Place};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

const CARD: &str = "place.json";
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
    /// The name of the shared folder that it uses instead of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    joined: Option<String>,
    /// What the address was read from, so that it is asked for again only after a change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    address: Option<String>,
}

pub struct Shared {
    /// Where claims, waiting notes and interrupted commands lie.
    pub folder: PathBuf,
    /// Why a claim of another repository with the same tracker may not count here yet.
    pub waits: Option<String>,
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

/// Another repository with a tracker of the same key.
struct Other {
    folder: PathBuf,
    card: Card,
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

    /// Asks the backend only after a change, because that can start processes. An answer that did not come is asked for again.
    fn address(&mut self, folder: &Path, data: &Path) -> Option<String> {
        let stamp = self.stamp();
        if self.stamp.as_ref() != Some(&stamp) {
            let directory = if self.worktree.exists() { &self.worktree } else { &self.root };
            let address = storage::whereabouts(&self.settings, &Place { tracker: "place".into(), directory: directory.clone(), data: data.to_owned() })?;
            (self.address, self.stamp) = (Some(address), Some(stamp));
            drop(self.write(folder));
        }
        self.address.clone()
    }
}

/// The folders of the other repositories that are still there and have a tracker of this key.
fn beside(own: &Path) -> Vec<Other> {
    let Some((name, parent)) = own.file_name().and_then(|name| name.to_str()).zip(own.parent()) else { return Vec::new() };
    let Some((key, _)) = name.rsplit_once('-') else { return Vec::new() };
    let Ok(entries) = fs::read_dir(parent) else { return Vec::new() };
    let others = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
    let others = others.filter(|other| other != name && other.rsplit_once('-').is_some_and(|(of, _)| of == key));
    // A folder that became a Git repository later has left a card of its former self.
    let place = |root: &Path| storage::common_folder(root).and_then(|git| git.canonicalize().ok()).unwrap_or_else(|| root.to_owned());
    let myself = Card::read(own).map(|card| place(&card.root));
    others
        .filter_map(|other| {
            let folder = parent.join(other);
            let card = Card::read(&folder)?;
            (card.root.exists() && Some(place(&card.root)) != myself).then_some(Other { folder, card })
        })
        .collect()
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

fn clear(folder: &Path) -> std::io::Result<()> {
    parts(folder).iter().try_for_each(fs::remove_file)
}

/// What waits in the folder of one repository and has to be settled there before its claims can go along.
fn waiting(folder: &Path) -> Result<Option<&'static str>, String> {
    match Attempt::waiting(folder).map_err(|error| error.to_string())? {
        Some(why) => Ok(Some(why)),
        None => Ok((!Pending::quiet(folder, None).map_err(|error| error.to_string())?).then_some("a note waits there. Deliver it with trk flush")),
    }
}

impl Shared {
    fn alone(own: &Path, used: Option<File>) -> Self {
        Self { folder: own.to_owned(), waits: None, others: false, own: own.to_owned(), used: used.into_iter().collect() }
    }

    /// Finds the folder that counts for a repository. Whatever goes wrong here only means that it works alone, as if it were the only one.
    pub fn of(own: &Path, (root, worktree): (&Path, &Path), settings: &Map<String, Value>, data: &Path) -> Self {
        let Ok(lock) = in_use(own) else { return Self::alone(own, None) };
        let before = Card::read(own);
        let mut card = before.clone().unwrap_or_else(|| Card {
            root: root.to_owned(),
            worktree: worktree.to_owned(),
            settings: settings.clone(),
            joined: None,
            stamp: None,
            address: None,
        });
        if card.settings != *settings {
            card.settings = settings.clone();
            card.worktree = worktree.to_owned();
        }
        if before.as_ref() != Some(&card) && card.write(own).is_err() {
            return Self::alone(own, Some(lock));
        }
        let mut others = beside(own);
        if card.joined.is_none() && others.is_empty() {
            return Self::alone(own, Some(lock));
        }
        let Some(address) = card.address(own, data) else { return Self::alone(own, Some(lock)) };
        let key = own.file_name().and_then(|name| name.to_str()).and_then(|name| name.rsplit_once('-')).map_or("", |(key, _)| key);
        let name = format!("{key}-{}", hash(&address));
        let all = data.join("shared");
        others.retain_mut(|other| other.card.address(&other.folder, data).as_ref() == Some(&address));
        let settled = card.joined.as_ref() == Some(&name) && all.join(&name).join("pending.db").exists();
        if settled && others.iter().all(|other| other.card.joined.as_ref() == Some(&name)) {
            return Self::enter(own, all.join(&name), lock);
        }
        if others.is_empty() && card.joined.is_none() {
            return Self::alone(own, Some(lock));
        }
        drop(lock);
        let problems = Self::settle(own, &all, &name, &others);
        let Ok(lock) = in_use(own) else { return Self::alone(own, None) };
        let joined = Card::read(own).and_then(|card| card.joined);
        let mut shared = if joined.as_ref() == Some(&name) { Self::enter(own, all.join(&name), lock) } else { Self::alone(own, Some(lock)) };
        shared.others = !others.is_empty();
        shared.waits = match problems {
            Ok(why) => why,
            Err(error) => Some(format!("The claims of the repositories on this computer could not be joined: {error}")),
        };
        shared
    }

    fn enter(own: &Path, folder: PathBuf, lock: File) -> Self {
        match in_use(&folder) {
            Ok(other) => Self { folder, waits: None, others: true, own: own.to_owned(), used: vec![lock, other] },
            Err(_) => Self::alone(own, Some(lock)),
        }
    }

    /// Leaves another shared folder and brings every repository with this address into the one named here, one process at a time. Each step can
    /// be interrupted and is then done again. Returns what still keeps a repository out.
    fn settle(own: &Path, all: &Path, name: &str, others: &[Other]) -> Result<Option<String>, String> {
        let failed = |error: std::io::Error| error.to_string();
        fs::create_dir_all(all).map_err(failed)?;
        let gate = File::options().create(true).truncate(false).write(true).open(all.join("gate.lock")).map_err(failed)?;
        gate.lock().map_err(failed)?;
        let home = all.join(name);
        let called =
            |folder: &Path| if folder == own { "this repository".into() } else { Card::read(folder).map_or_else(String::new, |card| called(&card.root)) };
        let busy = |folder: &Path| format!("Another trk command is running in {}. Repeat this one", called(folder));
        let mut problem = None;
        let mut open = Vec::new();
        for folder in std::iter::once(own).chain(others.iter().map(|other| other.folder.as_path())) {
            let card = Card::read(folder).ok_or("its place is not known")?;
            if card.joined.as_deref() == Some(name) && home.join("pending.db").exists() {
                continue;
            }
            let Some(lock) = unused(folder).map_err(failed)? else {
                problem.get_or_insert_with(|| busy(folder));
                continue;
            };
            if folder == own && card.joined.as_deref().is_some_and(|old| old != name) && !Self::leave(own, all).map_err(failed)? {
                return Ok(Some(busy(own)));
            }
            open.push((folder, lock));
        }
        // The first one brings all that it has, so that a note that waits there is no obstacle.
        if !home.join("pending.db").exists() {
            let mut first = None;
            for (at, (folder, _)) in open.iter().enumerate() {
                if folder.join("pending.db").exists() && (first.is_none() || waiting(folder)?.is_some()) {
                    first = Some(at);
                    if waiting(folder)?.is_some() {
                        break;
                    }
                }
            }
            let draft = all.join(format!("{name}.{}", uuid::Uuid::new_v4()));
            match first {
                Some(at) => {
                    copy(open[at].0, &draft).map_err(failed)?;
                    Self::join(open[at].0, name).map_err(failed)?;
                }
                None => drop(Pending::open(&draft).map_err(|error| error.to_string())?),
            }
            if home.exists() {
                fs::remove_dir_all(&home).map_err(failed)?;
            }
            fs::rename(&draft, &home).map_err(failed)?;
            if let Some(at) = first {
                clear(open[at].0).map_err(failed)?;
                open.remove(at);
            }
        }
        for (folder, _lock) in &open {
            if let Some(why) = waiting(folder)? {
                problem.get_or_insert_with(|| format!("{} does not share its claims yet: {why}", called(folder)));
                continue;
            }
            Pending::hand_over(folder, &home).map_err(|error| error.to_string())?;
            Self::join(folder, name).map_err(failed)?;
            clear(folder).map_err(failed)?;
        }
        Ok(problem)
    }

    fn join(folder: &Path, name: &str) -> std::io::Result<()> {
        let mut card = Card::read(folder).ok_or_else(|| std::io::Error::other("its place is not known"))?;
        card.joined = Some(name.into());
        card.write(folder)
    }

    /// Nothing goes along to another address as long as others use the folder: their claims and notes belong to the tracker that they still
    /// have. The last one takes everything, as a repository alone does when its tracker has moved. Returns whether it could be done now.
    fn leave(own: &Path, all: &Path) -> std::io::Result<bool> {
        let mut card = Card::read(own).ok_or_else(|| std::io::Error::other("its place is not known"))?;
        let Some(old) = card.joined.take() else { return Ok(true) };
        let folder = all.join(&old);
        // What a step that was interrupted has left here is in the shared folder too.
        clear(own)?;
        let last = folder.exists() && !beside(own).iter().any(|other| other.card.joined.as_ref() == Some(&old));
        let lock = if last { unused(&folder)? } else { None };
        if last && lock.is_none() {
            return Ok(false);
        }
        if last {
            copy(&folder, own)?;
        }
        card.write(own)?;
        if last {
            fs::remove_dir_all(folder)?;
        }
        Ok(true)
    }

    /// The screen stays open for hours and only reads in between. Nobody else shall wait for it.
    pub fn release(&mut self) {
        self.used.clear();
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
        let joined = Card::read(own)?.joined?;
        // Beside the folder with those of all repositories.
        Some(own.parent()?.with_file_name("shared").join(joined))
    }

    /// The other repositories that share the folder of this one, by name.
    pub fn repositories(own: &Path) -> Vec<Repository> {
        let Some(joined) = Card::read(own).and_then(|card| card.joined) else { return Vec::new() };
        let others = beside(own).into_iter().map(|other| other.card).filter(|card| card.joined.as_ref() == Some(&joined));
        let mut found: Vec<_> = others.map(|card| Repository { name: called(&card.root), root: card.root }).collect();
        found.sort_by(|a, b| (&a.name, &a.root).cmp(&(&b.name, &b.root)));
        // Two clones are often called the same, so the folder around them tells which one is meant.
        let own = Card::read(own).map(|card| called(&card.root));
        let names: Vec<_> = found.iter().map(|one| one.name.clone()).chain(own).collect();
        for one in &mut found {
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
