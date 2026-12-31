//! Issues that nobody else sees yet, `docs/specs/drafts.md`. Each is a file outside the repository that only its owner can read.
use crate::time::Time;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    fs::{self, DirBuilder, File, OpenOptions, TryLockError},
    io::{ErrorKind, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

/// Beside the texts of `trk edit`.
pub(super) const FOLDER: &str = "new";

/// How long a draft can be brought back after it was published or discarded.
const KEPT: u64 = 30 * 86_400;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Draft {
    #[serde(skip)]
    pub number: u64,
    pub member: String,
    /// The member, or an agent of theirs.
    pub by: String,
    pub changed: Time,
    /// Under this key a repeated publication is recognized.
    pub request: String,
    /// Kept by itself because the text was refused, and not because somebody asked for it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refused: bool,
    /// Since when it is no draft any more, and what became of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<(Time, String)>,
    /// What the last publication with `--keep` has created.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<String>,
    /// As in a plan of `trk create-many`.
    pub issues: Vec<Map<String, Value>>,
}

impl Draft {
    pub fn name(&self) -> String {
        format!("D{}", self.number)
    }

    pub fn title(&self) -> &str {
        self.issues.first().and_then(|row| row.get("title")).and_then(Value::as_str).unwrap_or_default()
    }

    pub fn new_request() -> String {
        format!("draft-{}", uuid::Uuid::new_v4().simple())
    }
}

/// The drafts of one member for one tracker on this computer.
pub struct Drafts {
    folder: PathBuf,
    member: String,
}

type Kept<T> = std::result::Result<T, String>;

impl Drafts {
    pub fn at(folder: &Path, member: &str) -> Self {
        Self { folder: folder.join("drafts").join(FOLDER), member: member.into() }
    }

    /// Where a text lies while it is edited.
    pub fn text(&self, number: u64) -> PathBuf {
        self.folder.join(format!("D{number}.md"))
    }

    fn path(&self, number: u64) -> PathBuf {
        self.folder.join(format!("D{number}.json"))
    }

    fn problem(path: &Path, why: impl std::fmt::Display) -> String {
        format!("{}: {why}", path.display())
    }

    fn numbers(&self) -> Kept<Vec<u64>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(Self::problem(&self.folder, error)),
        };
        let mut numbers: Vec<u64> =
            entries.flatten().filter_map(|entry| entry.file_name().to_str()?.strip_prefix('D')?.strip_suffix(".json")?.parse().ok()).collect();
        numbers.sort_unstable();
        Ok(numbers)
    }

    fn read(&self, number: u64) -> Kept<Option<Draft>> {
        let path = self.path(number);
        match fs::read_to_string(&path) {
            // Only its number was taken before the computer stopped.
            Ok(text) if text.is_empty() => Ok(None),
            Ok(text) => serde_json::from_str(&text).map(|draft| Some(Draft { number, ..draft })).map_err(|why| Self::problem(&path, why)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Self::problem(&path, error)),
        }
    }

    /// Own ones only, the oldest first. A file that cannot be read is an error and not a missing draft.
    pub fn list(&self) -> Kept<Vec<Draft>> {
        let mut found = Vec::new();
        for number in self.numbers()? {
            found.extend(self.read(number)?.filter(|draft| draft.member == self.member));
        }
        Ok(found)
    }

    pub fn find(&self, id: &str) -> Kept<Draft> {
        let number =
            id.strip_prefix(['D', 'd']).and_then(|n| n.parse().ok()).ok_or_else(|| format!("\"{id}\" is no draft. They are called D1, D2 and so on"))?;
        let own = self.read(number)?.filter(|draft| draft.member == self.member);
        own.ok_or_else(|| format!("you have no draft D{number} for this tracker on this computer. See trk draft"))
    }

    /// Stores it under the next number, or again under its own.
    pub fn save(&self, draft: &mut Draft) -> Kept<()> {
        DirBuilder::new().recursive(true).mode(0o700).create(&self.folder).map_err(|why| Self::problem(&self.folder, why))?;
        if draft.number == 0 {
            // Also those of other members on this computer, whose files lie here too.
            draft.number = self.numbers()?.last().copied().unwrap_or_default() + 1;
            while let Err(error) = private(&self.path(draft.number)) {
                if error.kind() != ErrorKind::AlreadyExists {
                    return Err(Self::problem(&self.path(draft.number), error));
                }
                draft.number += 1;
            }
        }
        let path = self.path(draft.number);
        let next = path.with_extension("next");
        let _ = fs::remove_file(&next);
        let write = || {
            let mut file = private(&next)?;
            file.write_all(serde_json::to_string_pretty(draft)?.as_bytes())?;
            file.sync_all()?;
            fs::rename(&next, &path)
        };
        write().map_err(|why| Self::problem(&path, why))
    }

    pub fn write_text(&self, number: u64, text: &str) -> Kept<()> {
        let path = self.text(number);
        let _ = fs::remove_file(&path);
        private(&path).and_then(|mut file| file.write_all(text.as_bytes())).map_err(|why| Self::problem(&path, why))
    }

    /// The right to change this draft, until the file is dropped. `None` while an editor or another command has it. The system takes it back from
    /// a program that has ended.
    pub fn hold(&self, number: u64) -> Kept<Option<File>> {
        let path = self.folder.with_file_name(format!("D{number}.lock"));
        let file = OpenOptions::new().append(true).create(true).mode(0o600).open(&path).map_err(|why| Self::problem(&path, why))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(why)) => Err(Self::problem(&path, why)),
        }
    }

    /// Those that ended long ago go for good.
    pub fn tidy(&self, now: Time) -> Kept<()> {
        for draft in self.list()? {
            if draft.ended.as_ref().is_some_and(|(at, _)| at.plus(KEPT) < now) {
                let _ = fs::remove_file(self.text(draft.number));
                fs::remove_file(self.path(draft.number)).map_err(|why| Self::problem(&self.path(draft.number), why))?;
            }
        }
        Ok(())
    }

    pub fn remove(&self, number: u64) {
        let _ = fs::remove_file(self.text(number));
        let _ = fs::remove_file(self.path(number));
    }
}

/// Whether anybody has a text here that a move of the tracker would leave behind.
pub(super) fn unpublished(folder: &Path) -> std::io::Result<bool> {
    let entries = match fs::read_dir(folder.join("drafts").join(FOLDER)) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(false),
        entries => entries?,
    };
    for entry in entries {
        let path = entry?.path();
        // One that cannot be read may be one.
        let ended =
            || fs::read_to_string(&path).is_ok_and(|text| text.is_empty() || serde_json::from_str::<Draft>(&text).is_ok_and(|draft| draft.ended.is_some()));
        if path.extension().is_some_and(|kind| kind == "json") && !ended() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn private(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}
