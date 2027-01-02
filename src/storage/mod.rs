//! The storage contract, `docs/specs/storage.md`. Nothing outside a backend's own module may depend on how it stores data.

mod branches;
mod folder;
mod git;
pub mod serve;
mod server;
mod sqlite;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

/// For a program that ends while something is still being read. What is being stored goes on to its end.
pub fn stop_reading() {
    git::stop_reading();
}

/// Names one accepted state. Only the backend that issued it can interpret it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Revision(pub String);

/// A record to write, or to delete when `record` is `None`. See [`check_path`] for valid paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub path: String,
    pub record: Option<Value>,
}

impl Change {
    pub fn put(path: impl Into<String>, record: Value) -> Self {
        Self { path: path.into(), record: Some(record) }
    }

    pub fn delete(path: impl Into<String>) -> Self {
        Self { path: path.into(), record: None }
    }
}

/// What to do to a local copy to reach `revision`. When `complete`, the changes replace the copy instead of adding to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    pub revision: Revision,
    pub complete: bool,
    pub changes: Vec<Change>,
}

/// Identifies a command across retries. The summary is for people reading the store's own log.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Command {
    pub id: String,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Accepted(Revision),
    /// Somebody else changed the shared state since the base revision. Nothing was stored.
    Stale,
    /// The change may or may not be stored. [`Backend::lookup`] checks before retrying.
    Unknown,
}

/// Whether reapplying a command to a particular synchronized state is safe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lookup {
    /// Some stores can only query live history. The reply may then be newer than the copy.
    Stored {
        refresh: bool,
    },
    Absent,
    /// Lost history could have contained the command.
    Uncertain,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Error {
    /// Temporary. Nothing was changed, and repeating may help.
    Unreachable(String),
    /// Permanent until a person changes something. Nothing was changed.
    Denied(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Unreachable(reason) => write!(f, "tracker not reachable: {reason}"),
            Self::Denied(reason) => f.write_str(reason),
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Two complete states of one tracker.
pub struct Versions {
    pub here: BTreeMap<String, Value>,
    pub there: BTreeMap<String, Value>,
    /// What the other one is, and how to go on with it.
    pub relation: String,
}

pub trait Backend: Send + Sync {
    /// What a person should know about access to the chosen storage after setup.
    fn notice(&self) -> Option<String> {
        None
    }

    /// Whether another state can be there from one command to the next, because Git changes the files. A copy is then never recent enough.
    fn moves_with_checkout(&self) -> bool {
        false
    }

    /// Why what the last synchronization brought can only be read.
    fn remark(&self) -> Option<String> {
        None
    }

    /// Called when a project begins to use this tracker, which exists already.
    fn adopt(&self) -> Result<()> {
        Ok(())
    }

    /// Where the records are, for a person who decides about it: with the resolved address and without what gives access.
    fn place(&self) -> Result<String> {
        Err(Error::Denied("this storage does not say where it is".into()))
    }

    /// What has to be settled before the records may leave this place for good, each with the way out.
    fn unsettled(&self) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// This tracker beside the one in another version of the project, by the name that people give to that version.
    fn versions(&self, _other: &str) -> Result<Versions> {
        Err(Error::Denied("this tracker is the same in every version of the project, so there is nothing to compare".into()))
    }

    /// Brings the place where people see the records back to the newest state. `None` if it is there already.
    fn rewrite(&self) -> Result<Option<String>> {
        Ok(None)
    }

    /// Sets up empty storage with the given records. Refuses if there is something already.
    fn create(&self, records: &[Change], command: &Command) -> Result<Revision>;

    /// Returns what changed since a revision, or everything if it is `None` or no longer known. Content that somebody has changed so that it
    /// is not JSON any more arrives as a text, because one such record must not hide all others.
    fn sync(&self, since: Option<&Revision>) -> Result<Delta>;

    /// Stores all changes or none, and only if the shared state still is at `base`.
    fn commit(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome>;

    /// ST-14. Announce records that may have changed without a new revision. For immutable snapshots ordinary publication suffices.
    fn republish(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome> {
        self.commit(base, changes, command)
    }

    /// Finds a retained receipt. A miss alone does not prove that the command was never stored.
    fn find(&self, command_id: &str) -> Result<Option<Revision>>;

    /// Stores retaining all receipts can prove continuity via incremental sync. Restoring only the records starts a new history.
    fn lookup(&self, command_id: &str, since: Option<&Revision>, at: &Revision) -> Result<Lookup> {
        Ok(match self.find(command_id)? {
            Some(found) => Lookup::Stored { refresh: found != *at },
            None if since == Some(at) => Lookup::Absent,
            None if since.is_some() && !self.sync(since)?.complete => Lookup::Absent,
            None => Lookup::Uncertain,
        })
    }

    /// Older versions of a record, the newest first, as far as this backend has them. Versions without fields are left out.
    fn earlier(&self, _path: &str) -> Result<Vec<Value>> {
        Ok(Vec::new())
    }

    /// The last version of each deleted record, including unreadable ones. Null preserves a deletion when the old contents are unavailable.
    fn removed(&self) -> Result<BTreeMap<String, Value>> {
        Ok(BTreeMap::new())
    }

    /// ST-17. Stores contents under their [`file_name`], apart from the records, so that no reading of issues carries them. Whoever has them
    /// already changes nothing. Unless `now` is set, a backend may publish them only with the next accepted command, so that one push carries both.
    fn put_files(&self, _files: &[(String, Vec<u8>)], _now: bool) -> Result<()> {
        Err(Error::Denied("this storage keeps no files".into()))
    }

    /// Contents by name, unchecked. Those that are not there are `None`.
    fn get_files(&self, names: &[String]) -> Result<Vec<Option<Vec<u8>>>> {
        Ok(vec![None; names.len()])
    }

    /// Which of these the shared storage does not have.
    fn missing_files(&self, names: &BTreeSet<String>) -> Result<BTreeSet<String>> {
        Ok(names.clone())
    }

    /// Deletes all contents but these, if the shared state still is at `base`. Says how many, or `None` if somebody was faster.
    fn keep_files(&self, _base: &Revision, _names: &BTreeSet<String>) -> Result<Option<usize>> {
        Ok(Some(0))
    }

    /// Validate the state before housekeeping. A backend replacing shared history must repeat this on each publication candidate.
    fn compact_checked(&self, check: &dyn Fn(Value) -> Result<()>) -> Result<Option<String>> {
        let fresh = self.sync(None)?;
        let record =
            fresh.changes.into_iter().find(|c| c.path == "tracker").and_then(|c| c.record).ok_or_else(|| Error::Denied("no tracker settings".into()))?;
        check(record)?;
        self.compact()
    }

    /// Cleans up without changing any record. `None` means there was nothing to do for this backend.
    fn compact(&self) -> Result<Option<String>>;
}

/// The largest file. A server takes 64 MiB with one request and Git hosts warn above 50 MiB.
pub const LARGEST_FILE: usize = 20 * 1024 * 1024;

pub use branches::other_versions;
pub use folder::{common_folder, left_here, reserved};
pub use git::own_commit;
use git::{contents as document_files, record as record_of};

/// What a content is called: its SHA-256 in lower-case hex.
pub fn file_name(content: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(content).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Names come from records and requests, and they become paths and references.
fn check_files<'a>(names: impl IntoIterator<Item = &'a String>) -> Result<()> {
    match names.into_iter().find(|name| name.len() != 64 || !name.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))) {
        Some(name) => Err(Error::Denied(format!("not the name of a file content: {name:?}"))),
        None => Ok(()),
    }
}

/// Facts about this machine that a backend may need to find its storage.
#[derive(Clone, Debug)]
pub struct Place {
    /// The tracker's name in the configuration.
    pub tracker: String,
    /// The working copy `trk` was started in.
    pub directory: PathBuf,
    /// Where this user's data is kept.
    pub data: PathBuf,
}

/// Said by a backend that finds nothing in its place.
const MISSING: &str = "If somebody has deleted it, trk doctor helps. For a new one: trk init";

/// The first one is used if a tracker does not name its backend.
pub const BACKENDS: [&str; 4] = ["git", "server", "sqlite", "git-folder"];
/// The one that needs nothing but a path, for a tracker to practice in.
pub const ONE_FILE: &str = "sqlite";

/// Opens the storage named by `backend` in a tracker's settings. Each backend checks its own settings.
pub fn open(settings: &Map<String, Value>, place: &Place) -> Result<Box<dyn Backend>> {
    match kind(settings) {
        "git" => Ok(Box::new(git::Git::open(settings, place)?)),
        "git-folder" => Ok(Box::new(folder::Folder::open(settings, place)?)),
        "server" => Ok(Box::new(server::Server::open(settings)?)),
        "sqlite" => Ok(Box::new(sqlite::Sqlite::open(settings, place)?)),
        other => Err(Error::Denied(format!("unknown backend \"{other}\". Backends: {}", BACKENDS.join(", ")))),
    }
}

/// A setting that a backend understands in a tracker's configuration.
pub struct Setting {
    /// As on the command line. The configuration has underscores instead of dashes.
    pub name: &'static str,
    pub help: &'static str,
    pub example: Value,
}

/// All settings of all backends, for help and for reading the command line. The type of the example is the type of the setting.
pub fn settings() -> Vec<Setting> {
    let setting = |name, help, example: Value| Setting { name, help, example };
    vec![
        setting("branch", "git: branch that holds the tracker, \"trk\" by default", "trk".into()),
        setting("remote", "git: remote of a dedicated tracker repository or the project (default: origin if present, otherwise local)", "origin".into()),
        setting("timeout-seconds", "git, server: how long the network may be silent, 30 by default", 30.into()),
        setting("url", "server: address of the tracker, such as https://trk.example.invalid/product", "https://".into()),
        setting("allow-http", "server: send the token without encryption, only inside a VPN", true.into()),
        setting("path", "sqlite: the file, in your data folder by default", "".into()),
    ]
}

/// The names of the settings that the chosen backend reads, as in the configuration. The help of a setting starts with its backends.
pub fn names(settings: &Map<String, Value>) -> Vec<String> {
    let chosen = kind(settings);
    let reads = |setting: &Setting| setting.help.split(':').next().is_some_and(|backends| backends.split(", ").any(|name| name == chosen));
    self::settings().iter().filter(|setting| reads(setting)).map(|setting| setting.name.replace('-', "_")).collect()
}

/// Whether the issues lie in the files of one checkout, which is also the only one to change them.
pub fn is_in_checkout(settings: &Map<String, Value>) -> bool {
    kind(settings) == "git-folder"
}

/// An address without what differs between two ways to the same place: how it is read, who reads it and the ending.
fn plain(url: &str) -> String {
    let url = address(url);
    let rest = match url.split_once("://") {
        Some((_, rest)) => rest.to_owned(),
        // As ssh writes it: git@host:path
        None => url.rsplit_once('@').map_or(url.as_str(), |(_, rest)| rest).replacen(':', "/", 1),
    };
    rest.trim_end_matches('/').trim_end_matches(".git").trim_start_matches('/').to_owned()
}

/// The same for two addresses that differ in more: the port of ssh, `/scm/` with which a Bitbucket server begins its paths over https, and
/// capitals in the name of the host. Capitals in the path count, because they can mean another repository.
fn host_and_path(url: &str) -> String {
    let secure = url.starts_with("ssh://");
    let plain = plain(url);
    let Some((host, path)) = plain.split_once('/') else { return plain };
    let host = if secure { host.split(':').next().unwrap_or(host) } else { host };
    format!("{}/{}", host.to_lowercase(), path.strip_prefix("scm/").unwrap_or(path))
}

/// Where a tracker lies, in a form that two repositories can compare. Nothing for one that belongs to a single checkout, or if it cannot be told.
pub fn whereabouts(settings: &Map<String, Value>, place: &Place) -> Option<String> {
    match kind(settings) {
        "git-folder" => None,
        // Opening it would need the token.
        "server" => settings.get("url").and_then(Value::as_str).map(host_and_path),
        _ => {
            let said = open(settings, place).ok()?.place().ok()?;
            let (address, branch) = said.rsplit_once(", branch ").unwrap_or((&said, ""));
            // Git understands a path from the repository, wherever somebody stands.
            let path = place.directory.join(address).canonicalize();
            let address = path.map_or_else(|_| host_and_path(address), |path| path.display().to_string());
            Some(format!("{address}\n{branch}"))
        }
    }
}

/// The words of a command, if one is needed first, and the settings.
pub type Way = (Option<Vec<String>>, Map<String, Value>);

/// How another repository of this computer gets to the tracker that the one in `there` uses: a command that it needs first, if any, and its
/// settings. Nothing for a tracker that no other repository can have.
pub fn reached_from(settings: &Map<String, Value>, there: &Place, here: &Path) -> Option<Way> {
    match kind(settings) {
        "git" => git::Git::reached_from(settings, there, here),
        "server" => Some((None, settings.clone())),
        "sqlite" if settings.get("path").and_then(Value::as_str).is_none_or(|path| Path::new(path).is_absolute()) => Some((None, settings.clone())),
        _ => None,
    }
}

/// An address without a password or token in it.
fn address(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_owned() };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let host = host.rsplit('@').next().unwrap_or(host);
    let path = path.split(['?', '#']).next().unwrap_or(path);
    format!("{scheme}://{host}{path}")
}

/// Whether the storage can only be reached from this machine.
pub fn is_local(settings: &Map<String, Value>) -> bool {
    kind(settings) == "sqlite"
}

fn kind(settings: &Map<String, Value>) -> &str {
    settings.get("backend").and_then(Value::as_str).unwrap_or(BACKENDS[0])
}

/// A server keeps its trackers in the same kind of file as a tracker on one machine.
pub(crate) use sqlite::Sqlite as Local;

/// What a stored text says. JSON's `null` stays a text, because as a record it would mean that there is none.
fn content(text: &str) -> Value {
    serde_json::from_str(text).ok().filter(|value: &Value| !value.is_null()).unwrap_or_else(|| text.into())
}

/// Accepts `tracker` and paths such as `issues/17` with lower-case letters, digits and dashes between slashes.
pub(crate) fn check_path(path: &str) -> Result<()> {
    let valid = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if path.split('/').all(valid) { Ok(()) } else { Err(Error::Denied(format!("invalid record path \"{path}\""))) }
}

/// How long the network may be silent, if the tracker says so.
fn timeout(settings: &Map<String, Value>) -> Result<Option<Duration>> {
    match settings.get("timeout_seconds").map(Value::as_u64) {
        None => Ok(None),
        Some(Some(seconds @ 1..=3600)) => Ok(Some(Duration::from_secs(seconds))),
        Some(_) => Err(Error::Denied("the tracker setting \"timeout_seconds\" must be a number from 1 to 3600".into())),
    }
}

/// Reads an optional text setting and refuses other types.
fn text<'a>(settings: &'a Map<String, Value>, name: &str) -> Result<Option<&'a str>> {
    match settings.get(name) {
        None => Ok(None),
        Some(Value::String(value)) if !value.is_empty() => Ok(Some(value)),
        Some(_) => Err(Error::Denied(format!("the tracker setting \"{name}\" must be a text"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mr_08_two_ways_to_the_same_repository_are_one_place() {
        let one = host_and_path("ssh://git@Git.example.invalid:7999/shop/issues.git");
        assert_eq!(one, "git.example.invalid/shop/issues");
        for other in
            ["https://git.example.invalid/scm/shop/issues.git", "git@git.example.invalid:shop/issues.git", "https://anna@git.example.invalid/shop/issues/"]
        {
            assert_eq!(host_and_path(other), one, "{other}");
        }
        for other in ["https://git.example.invalid:8443/shop/issues", "git@git.example.invalid:shop/Issues.git", "git@example.invalid:shop/issues.git"] {
            assert_ne!(host_and_path(other), one, "{other}");
        }
    }

    /// A tracker in the checkout has no address to share, and what waits for the other tracker is neither used for it nor lost.
    #[test]
    fn mr_08_a_tracker_in_the_checkout_keeps_its_notes_apart() {
        use crate::tracker::{Pending, Shared};
        use serde_json::json;
        use std::fs;
        let root = std::env::temp_dir().join(format!("trk-shared-{}", uuid::Uuid::new_v4()));
        let data = root.join("data");
        let settings = |value: Value| value.as_object().unwrap().clone();
        let common = settings(json!({"backend": "sqlite", "path": root.join("pay.db")}));
        let inside = settings(json!({"backend": "git-folder"}));
        let of = |name: &str, settings: &Map<String, Value>| {
            let (repository, own) = (root.join(name), data.join("copies").join(format!("pay-{name}")));
            fs::create_dir_all(&repository).unwrap();
            let shared = Shared::of(&own, (&repository, &repository), settings, &data).unwrap();
            drop(Pending::open(&shared.folder).unwrap());
            shared.folder.clone()
        };
        let own = of("a", &common);
        let together = of("b", &common);
        assert!(own != together && of("a", &common) == together);
        fs::create_dir_all(together.join("drafts")).unwrap();
        fs::write(together.join("drafts/1"), "text").unwrap();
        let apart = of("b", &inside);
        assert!(apart != together && apart != data.join("copies/pay-b") && of("b", &inside) == apart);
        fs::write(apart.join("drafts/2"), "only here").unwrap();
        assert_eq!(of("b", &common), together);
        assert!(together.join("drafts/1").exists() && !together.join("drafts/2").exists());
        assert!(of("b", &inside) == apart && apart.join("drafts/2").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
