//! What several repositories of one computer share of a tracker, `docs/specs/storage.md#several-repositories-on-one-computer`.

use super::{Attempt, Pending};
use crate::storage::{self, Place};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const CARD: &str = "place.json";
/// Which repository has changed the tracker last, and when.
const CHANGED: &str = "changed";

/// Whose folder this is. Nothing in it decides about a claim, so a damaged one is written anew.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Card {
    /// The repository, the same for all its worktrees.
    root: PathBuf,
    /// The worktree that was used first. An address can be relative to it.
    worktree: PathBuf,
    /// Who has used it first. Another member has claims of their own.
    member: String,
    /// The first use in microseconds. The earliest one keeps what is shared.
    since: u64,
    settings: Map<String, Value>,
    /// The folder that it uses instead of its own.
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
    /// Why this repository still works alone although another one has the same tracker.
    pub waits: Option<String>,
    /// Whether another repository has the same tracker.
    others: bool,
    /// The name of its own folder.
    own: String,
    /// Held while the command runs, so that no other one takes away what it is about to write.
    _used: Option<File>,
}

/// A repository of this computer, by the name that people know and its place.
#[derive(Clone, Debug, PartialEq)]
pub struct Repository {
    pub name: String,
    pub root: PathBuf,
}

impl Card {
    fn read(folder: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(folder.join(CARD)).ok()?).ok()
    }

    /// Replaces the file as a whole, because others read it at any time.
    fn write(&self, folder: &Path) -> std::io::Result<()> {
        let draft = folder.join(format!("{CARD}.{}", uuid::Uuid::new_v4()));
        fs::write(&draft, serde_json::to_vec(self).expect("a card can be encoded"))?;
        fs::rename(draft, folder.join(CARD))
    }

    fn stamp(&self) -> String {
        let config = storage::common_folder(&self.root).and_then(|git| fs::metadata(git.join("config")).ok());
        let written = config.map(|file| (file.len(), file.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).map(|at| at.as_nanos())));
        Sha256::digest(format!("{}\n{written:?}", Value::Object(self.settings.clone()))).iter().take(8).map(|b| format!("{b:02x}")).collect()
    }

    /// Asks the backend only after a change, because that can start processes.
    fn address(&mut self, folder: &Path, data: &Path) -> Option<String> {
        // A deleted repository can have left claims that others still share.
        if !self.root.exists() {
            return self.address.clone();
        }
        let stamp = self.stamp();
        if self.stamp.as_ref() != Some(&stamp) {
            self.address =
                storage::whereabouts(&self.settings, &Place { tracker: "place".into(), directory: self.directory().to_owned(), data: data.to_owned() });
            self.stamp = Some(stamp);
            drop(self.write(folder));
        }
        self.address.clone()
    }

    fn directory(&self) -> &Path {
        if self.worktree.exists() { &self.worktree } else { &self.root }
    }
}

fn beside(own: &Path) -> Vec<(String, PathBuf, Card)> {
    let Some((name, parent)) = own.file_name().and_then(|name| name.to_str()).zip(own.parent()) else { return Vec::new() };
    let Some((key, _)) = name.rsplit_once('-') else { return Vec::new() };
    let Ok(entries) = fs::read_dir(parent) else { return Vec::new() };
    let others = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
    let others = others.filter(|other| other != name && other.rsplit_once('-').is_some_and(|(of, _)| of == key));
    others
        .filter_map(|other| {
            let path = parent.join(&other);
            let card = Card::read(&path)?;
            Some((other, path, card))
        })
        .collect()
}

impl Shared {
    fn alone(own: &Path, used: Option<File>, waits: Option<String>) -> Self {
        Self {
            folder: own.to_owned(),
            waits,
            others: false,
            own: own.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
            _used: used,
        }
    }

    /// The same with others beside it.
    fn first(own: &Path, used: Option<File>, waits: Option<String>) -> Self {
        Self { others: true, ..Self::alone(own, used, waits) }
    }

    /// Tells the other repositories that their copies miss something. Each has its own, and a session that goes from one to the next would
    /// otherwise not see for a while what it has just done.
    pub fn changed(&self) {
        if self.others {
            // Only a hint. Without it they see the change with their next look at the tracker.
            drop(fs::write(self.folder.join(CHANGED), &self.own));
        }
    }

    /// Whether another repository has changed something after a copy of this age was fetched.
    pub fn is_overtaken(&self, age: Duration) -> bool {
        let file = self.folder.join(CHANGED);
        self.others
            && fs::read_to_string(&file).is_ok_and(|by| by != self.own)
            && fs::metadata(&file).and_then(|file| file.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|since| since <= age))
    }

    /// Finds the folder that counts for a repository. Whatever goes wrong here only means that it works alone, as if it were the only one.
    pub fn of(own: &Path, (root, worktree): (&Path, &Path), settings: &Map<String, Value>, member: &str, data: &Path) -> Self {
        let Ok(lock) = fs::create_dir_all(own).and_then(|()| File::options().create(true).truncate(false).write(true).open(own.join("used.lock"))) else {
            return Self::alone(own, None, None);
        };
        if lock.lock_shared().is_err() {
            return Self::alone(own, None, None);
        }
        let others = beside(own);
        let mine = Card::read(own);
        let now = || SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |at| u64::try_from(at.as_micros()).unwrap_or(u64::MAX));
        let mut card = mine.clone().unwrap_or_else(|| Card {
            root: root.to_owned(),
            worktree: worktree.to_owned(),
            member: member.to_owned(),
            since: now(),
            settings: settings.clone(),
            joined: None,
            stamp: None,
            address: None,
        });
        if card.root != root || card.settings != *settings {
            card = Card { root: root.to_owned(), worktree: worktree.to_owned(), settings: settings.clone(), joined: None, stamp: None, address: None, ..card };
        }
        if mine.as_ref() != Some(&card) && card.write(own).is_err() || others.is_empty() {
            return Self::alone(own, Some(lock), None);
        }
        let Some(address) = card.address(own, data) else { return Self::alone(own, Some(lock), None) };
        let same = others.into_iter().filter(|(_, _, other)| other.member == member);
        let same = same.filter_map(|(name, path, mut other)| (other.address(&path, data)? == address).then_some((other.since, name, path)));
        let Some((since, name, home)) = same.min() else { return Self::alone(own, Some(lock), None) };
        let myself = own.file_name().and_then(|name| name.to_str()).unwrap_or_default();
        if card.member == member && (card.since, myself) < (since, name.as_str()) {
            return Self::first(own, Some(lock), None);
        }
        if card.joined.as_ref() == Some(&name) {
            return Self { folder: home, ..Self::first(own, None, None) };
        }
        let waits = |why: &str| Some(format!("This repository does not share the claims of the others yet: {why}"));
        // Whoever holds this lock as well may just be storing a claim or a note.
        if lock.unlock().is_err() || lock.try_lock().is_err() {
            let used = lock.lock_shared().is_ok().then_some(lock);
            return Self::first(own, used, waits("another trk command is running here. Repeat this one"));
        }
        let why = match Attempt::waiting(own).map_err(|error| error.to_string()).and_then(|waiting| match waiting {
            Some(why) => Ok(Some(why)),
            None => Pending::hand_over(own, &home).map_err(|error| error.to_string()),
        }) {
            Ok(None) => {
                card.joined = Some(name);
                match card.write(own) {
                    Ok(()) => return Self { folder: home, ..Self::first(own, None, None) },
                    Err(error) => error.to_string(),
                }
            }
            Ok(Some(why)) => why.into(),
            Err(error) => error,
        };
        let used = lock.unlock().and_then(|()| lock.lock_shared()).is_ok().then_some(lock);
        Self::first(own, used, waits(&why))
    }

    /// The folder that counted last, for a quick look that asks nobody.
    pub fn last(own: &Path) -> Option<PathBuf> {
        Some(own.with_file_name(Card::read(own)?.joined?))
    }

    /// The other repositories, as far as known without asking anybody.
    pub fn known(own: &Path) -> Vec<Repository> {
        Self::repositories(own, &Self::last(own).unwrap_or_else(|| own.to_owned()))
    }

    /// The other repositories that use the same folder, by name.
    pub fn repositories(own: &Path, folder: &Path) -> Vec<Repository> {
        let home = folder.file_name().and_then(|name| name.to_str());
        // A folder that became a Git repository later has left a card of its former self.
        let place = |root: &Path| storage::common_folder(root).and_then(|git| git.canonicalize().ok()).unwrap_or_else(|| root.to_owned());
        let myself = Card::read(own).map(|card| place(&card.root));
        let others = beside(own).into_iter().filter(|(name, _, card)| card.joined.as_deref() == home || Some(name.as_str()) == home);
        let mut found: Vec<_> = others
            .filter(|(_, _, card)| card.root.exists() && Some(place(&card.root)) != myself)
            .map(|(.., card)| Repository { name: called(&card.root), root: card.root })
            .collect();
        found.sort_by(|a, b| (&a.name, &a.root).cmp(&(&b.name, &b.root)));
        found
    }
}

/// The folder of a repository as people call it. All worktrees of a clone have the same.
pub fn called(root: &Path) -> String {
    let place = if root.file_name().is_some_and(|name| name == ".git") { root.parent().unwrap_or(root) } else { root };
    place.file_name().map_or_else(|| place.display().to_string(), |name| name.to_string_lossy().into_owned())
}
