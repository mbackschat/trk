//! Which tracker a command uses, and who uses it: `docs/specs/trackers.md`.

use crate::storage::{self, Backend, Place};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
};
use toml_edit::{DocumentMut, Item, Table, value};

type Result<T> = std::result::Result<T, String>;

/// One entry of the configuration.
#[derive(Clone, Debug)]
pub struct Entry {
    pub key: String,
    pub settings: Map<String, Value>,
    /// The view that says which part of a shared tracker is the work of this repository.
    pub queue: Option<String>,
    /// From the file that only this working copy has.
    pub local: bool,
}

pub struct Project {
    /// The top folder of the working copy.
    pub root: PathBuf,
    shared: DocumentMut,
    local: DocumentMut,
    pub trackers: BTreeMap<String, Entry>,
}

const SHARED: &str = "config.toml";
const LOCAL: &str = "local.toml";
const QUEUE: &str = "queue";
/// All keys above the tables. `docs/settings.md` explains each (AI-04).
pub const TOP: [&str; 6] = ["default", "active", "trackers", "views", "issue_files", "closing_words"];
/// All keys of a person's own file.
pub const PERSONAL: [&str; 2] = ["member", "tokens"];

impl Project {
    /// Finds the working copy around a folder. Without a configuration it has no trackers.
    pub fn find(from: &Path) -> Result<Self> {
        let root = from.ancestors().find(|p| p.join(".trk").is_dir() || p.join(".git").exists()).unwrap_or(from).to_owned();
        let shared = read(&root.join(".trk").join(SHARED))?;
        let local = read(&root.join(".trk").join(LOCAL))?;
        let mut trackers: BTreeMap<String, Entry> = BTreeMap::new();
        for (document, is_local) in [(&shared, false), (&local, true)] {
            let (file, chosen) = if is_local { (LOCAL, "active") } else { (SHARED, "default") };
            let names = document.iter().map(|(name, _)| name);
            known(&format!(".trk/{file}"), names, &TOP.into_iter().filter(|key| *key == chosen || !["default", "active"].contains(key)).collect::<Vec<_>>())?;
            let Some(tables) = document.get("trackers") else { continue };
            let tables = tables.as_table_like().ok_or("\"trackers\" in the configuration must be a table")?;
            for (name, item) in tables.iter() {
                let mut settings = match json(item) {
                    Some(Value::Object(settings)) => settings,
                    _ => return Err(format!("tracker \"{name}\" in the configuration must be a table")),
                };
                if settings.remove("token").is_some() {
                    return Err(format!("remove the token of tracker \"{name}\" from the project's configuration. It belongs into {}", user_file().display()));
                }
                known_settings(&format!("tracker \"{name}\" of .trk/{file}"), &settings, &[QUEUE])?;
                let queue = match settings.remove(QUEUE) {
                    None => None,
                    Some(Value::String(view)) if !view.trim().is_empty() => Some(view),
                    Some(_) => return Err(format!("\"{QUEUE}\" of tracker \"{name}\" must be the name of a view, such as \"web\"")),
                };
                // A person chooses only what they work on, never another place under the name of a shared tracker (MR-06).
                if let (true, true, Some(view), Some(entry)) = (is_local, settings.is_empty(), &queue, trackers.get_mut(name)) {
                    entry.queue = Some(view.clone());
                    continue;
                }
                let key = settings.get("key").and_then(Value::as_str).ok_or(format!("tracker \"{name}\" in the configuration has no key"))?.to_owned();
                // Both become parts of file names, and this file may come from anybody who can change the project.
                check_name(name).and_then(|()| check_key(&key)).map_err(|e| format!("in the configuration, {e}"))?;
                if !is_local && storage::is_local(&settings) {
                    return Err(format!("tracker \"{name}\" is a file on one machine, so its entry belongs into .trk/{LOCAL}"));
                }
                if let Some((other, _)) = trackers.iter().find(|(_, e): &(_, &Entry)| e.key == key) {
                    return Err(format!("trackers \"{other}\" and \"{name}\" have the same key {key}"));
                }
                if trackers.insert(name.to_owned(), Entry { key, settings, queue, local: is_local }).is_some() {
                    return Err(format!("tracker \"{name}\" is configured twice"));
                }
            }
        }
        Ok(Self { root, shared, local, trackers })
    }

    /// The tracker that is active unless a single command chooses another.
    pub fn usual(&self) -> Option<String> {
        let set = |document: &DocumentMut, name: &str| document.get(name).and_then(Item::as_str).map(str::to_owned);
        set(&self.local, "active").or_else(|| set(&self.shared, "default"))
    }

    /// The name of the one tracker every command uses.
    pub fn active(&self) -> Result<&str> {
        let chosen = env::var("TRK_TRACKER").ok().filter(|name| !name.is_empty());
        let Some(name) = chosen.or_else(|| self.usual()) else {
            return Err(if self.trackers.is_empty() {
                "there is no tracker here yet. Create one with trk init --key KEY".into()
            } else {
                format!("no tracker is active. Choose one with trk use: {}", self.names())
            });
        };
        match self.trackers.get_key_value(&name) {
            Some((name, _)) => Ok(name),
            None => Err(format!("there is no tracker \"{name}\". Available: {}", self.names())),
        }
    }

    /// A setting of a table other than the trackers. What this working copy says goes before what the project says.
    pub fn setting(&self, table: &str, name: &str) -> Option<Value> {
        [&self.local, &self.shared].into_iter().find_map(|document| json(document.get(table)?.as_table_like()?.get(name)?))
    }

    /// A list of texts in a table. The outer `None` means that there is no such setting, the inner one that it is something else.
    pub fn list(&self, table: &str, name: &str) -> Option<Option<Vec<String>>> {
        let item = [&self.local, &self.shared].into_iter().find_map(|document| document.get(table)?.as_table_like()?.get(name))?;
        Some(item.as_array().and_then(|list| list.iter().map(|value| value.as_str().map(str::to_owned)).collect()))
    }

    /// A setting outside all tables.
    pub fn option(&self, name: &str) -> Option<Value> {
        [&self.local, &self.shared].into_iter().find_map(|document| json(document.get(name)?))
    }

    /// The names of all settings in a table.
    pub fn settings(&self, table: &str) -> Vec<String> {
        let tables = [&self.local, &self.shared].into_iter().filter_map(|document| document.get(table)?.as_table_like());
        tables.flat_map(|table| table.iter().map(|(name, _)| name.to_owned())).collect()
    }

    pub fn names(&self) -> String {
        if self.trackers.is_empty() { "none".into() } else { self.trackers.keys().cloned().collect::<Vec<_>>().join(", ") }
    }

    pub fn open(&self, name: &str, settings: &Map<String, Value>) -> Result<Box<dyn Backend>> {
        let place = Place { tracker: name.into(), directory: self.root.clone(), data: data_folder() };
        let mut settings = settings.clone();
        if let Some(token) = token(settings.get("url").and_then(Value::as_str))? {
            settings.insert("token".into(), token.into());
        }
        storage::open(&settings, &place).map_err(|e| e.to_string())
    }

    /// The same for all worktrees of a clone.
    pub fn clone_folder(&self) -> PathBuf {
        let clone = storage::common_folder(&self.root).unwrap_or_else(|| self.root.clone());
        clone.canonicalize().unwrap_or(clone)
    }

    /// Where the local copy and the waiting notes of a tracker lie. All worktrees of a clone share it. It depends on the key and not on the
    /// name, so that notes still arrive after the tracker has moved.
    pub fn local_folder(&self, key: &str) -> PathBuf {
        let clone = self.clone_folder();
        let hash: String = Sha256::digest(format!("{}\n{key}", clone.display())).iter().take(6).map(|b| format!("{b:02x}")).collect();
        data_folder().join("copies").join(format!("{}-{hash}", key.to_lowercase()))
    }

    /// Where the copy of what was read last lies. Beside the notes, except if each checkout shows a state of its own.
    pub fn copy_folder(&self, entry: &Entry) -> PathBuf {
        let folder = self.local_folder(&entry.key);
        if !storage::is_in_checkout(&entry.settings) {
            return folder;
        }
        let hash: String = Sha256::digest(self.root.display().to_string()).iter().take(6).map(|b| format!("{b:02x}")).collect();
        folder.join(format!("checkout-{hash}"))
    }

    /// Adds or replaces an entry. The first shared tracker becomes the default, the first local one the active one.
    pub fn add(&mut self, name: &str, key: &str, settings: &Map<String, Value>, local: bool) -> Result<()> {
        let document = if local { &mut self.local } else { &mut self.shared };
        if document.get("trackers").is_none() {
            let mut trackers = Table::new();
            trackers.set_implicit(true);
            document.insert("trackers", Item::Table(trackers));
        }
        let mut table = Table::new();
        table.insert("key", value(key));
        for (setting, content) in settings {
            table.insert(setting, item(content)?);
        }
        document["trackers"].as_table_like_mut().ok_or("\"trackers\" in the configuration must be a table")?.insert(name, Item::Table(table));
        let nothing_chosen = self.local.get("active").is_none() && self.shared.get("default").is_none();
        if nothing_chosen {
            let (document, setting) = if local { (&mut self.local, "active") } else { (&mut self.shared, "default") };
            first(document, setting, name);
        }
        self.write()
    }

    /// Replaces an entry by another one, for a tracker that has moved.
    pub fn replace(&mut self, old: &str, name: &str, key: &str, settings: &Map<String, Value>, local: bool) -> Result<()> {
        let was = |document: &DocumentMut, setting: &str| document.get(setting).and_then(Item::as_str) == Some(old);
        let (default, active) = (was(&self.shared, "default"), was(&self.local, "active"));
        let queue = |document: &DocumentMut| Some(document.get("trackers")?.get(old)?.get(QUEUE)?.as_str()?.to_owned());
        let (of_project, own) = (queue(&self.shared), queue(&self.local));
        for document in [&mut self.shared, &mut self.local] {
            if let Some(trackers) = document.get_mut("trackers").and_then(Item::as_table_like_mut) {
                trackers.remove(old);
            }
        }
        if default && local {
            // The others cannot reach it, so for them it is no default. Here it stays the one in use.
            self.shared.remove("default");
        } else if default {
            first(&mut self.shared, "default", name);
        }
        if active || default && local && self.local.get("active").is_none() {
            first(&mut self.local, "active", name);
        }
        let mut settings = settings.clone();
        if let Some(queue) =
            if local { own.clone().or(of_project) } else { of_project.or(own.clone().filter(|_| self.trackers.get(old).is_some_and(|e| e.local))) }
        {
            settings.insert(QUEUE.into(), queue.into());
        }
        // What one person has chosen is not for the others.
        if let Some(queue) = own.filter(|_| !local && self.trackers.get(old).is_some_and(|entry| !entry.local)) {
            let mut table = Table::new();
            table.insert(QUEUE, value(queue));
            self.local["trackers"].as_table_like_mut().ok_or("\"trackers\" in the configuration must be a table")?.insert(name, Item::Table(table));
        }
        self.add(name, key, &settings, local)
    }

    pub fn choose(&mut self, name: &str) -> Result<()> {
        if !self.trackers.contains_key(name) {
            return Err(format!("there is no tracker \"{name}\". Available: {}", self.names()));
        }
        first(&mut self.local, "active", name);
        self.write()
    }

    fn write(&self) -> Result<()> {
        let folder = self.root.join(".trk");
        let failed = |e: std::io::Error| format!("{}: {e}", folder.display());
        fs::create_dir_all(&folder).map_err(failed)?;
        let ignore = folder.join(".gitignore");
        if !ignore.exists() {
            fs::write(&ignore, format!("{LOCAL}\n")).map_err(failed)?;
        }
        for (name, document) in [(SHARED, &self.shared), (LOCAL, &self.local)] {
            let (path, text) = (folder.join(name), document.to_string());
            if fs::read_to_string(&path).unwrap_or_default() != text {
                fs::write(&path, text).map_err(failed)?;
            }
        }
        Ok(())
    }
}

/// Sets a value above the tables, where TOML needs it.
fn first(document: &mut DocumentMut, setting: &str, name: &str) {
    document.insert(setting, value(name));
}

fn read(path: &Path) -> Result<DocumentMut> {
    match fs::read_to_string(path) {
        Ok(text) => text.parse().map_err(|e| format!("{}: {e}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// A misspelled setting would otherwise be ignored, and `remot` would silently mean the usual remote.
fn known<'a>(place: &str, mut names: impl Iterator<Item = &'a str>, valid: &[&str]) -> Result<()> {
    match names.find(|name| !valid.contains(name)) {
        Some(name) => Err(format!("unknown setting \"{name}\" in {place}. Valid: {}", valid.join(", "))),
        None => Ok(()),
    }
}

/// Refuses what the backend of a tracker would ignore. An unknown backend is reported when it is opened.
pub fn known_settings(place: &str, settings: &Map<String, Value>, more: &[&str]) -> Result<()> {
    if !storage::BACKENDS.contains(&settings.get("backend").and_then(Value::as_str).unwrap_or(storage::BACKENDS[0])) {
        return Ok(());
    }
    let own = storage::names(settings);
    let valid: Vec<&str> = ["key", "backend"].into_iter().chain(more.iter().copied()).chain(own.iter().map(String::as_str)).collect();
    known(place, settings.keys().map(String::as_str), &valid)
}

/// What this person has set for all projects.
fn user() -> Result<DocumentMut> {
    let document = read(&user_file())?;
    known(&user_file().display().to_string(), document.iter().map(|(name, _)| name), &PERSONAL)?;
    Ok(document)
}

fn json(item: &Item) -> Option<Value> {
    if let Some(table) = item.as_table_like() {
        return table.iter().map(|(name, item)| Some((name.to_owned(), json(item)?))).collect::<Option<Map<_, _>>>().map(Value::Object);
    }
    item.as_str().map(Value::from).or_else(|| item.as_integer().map(Value::from)).or_else(|| item.as_bool().map(Value::from))
}

fn item(content: &Value) -> Result<Item> {
    match content {
        Value::String(text) => Ok(value(text)),
        Value::Bool(on) => Ok(value(*on)),
        Value::Number(number) if number.is_i64() => Ok(value(number.as_i64().unwrap_or_default())),
        other => Err(format!("cannot write the setting {other}")),
    }
}

fn user_folder(variable: &str, default: &str) -> PathBuf {
    let set = env::var_os(variable).map(PathBuf::from).filter(|p| p.is_absolute());
    set.unwrap_or_else(|| env::home_dir().unwrap_or_default().join(default)).join("trk")
}

pub fn data_folder() -> PathBuf {
    user_folder("XDG_DATA_HOME", ".local/share")
}

fn user_file() -> PathBuf {
    user_folder("XDG_CONFIG_HOME", ".config").join("config.toml")
}

/// The token for an address. It is looked up by the address, so that a changed project configuration cannot send it elsewhere.
fn token(url: Option<&str>) -> Result<Option<String>> {
    let Some(url) = url else { return Ok(None) };
    if let Ok(token) = env::var("TRK_TOKEN") {
        return Ok(Some(token));
    }
    let user = user()?;
    let same = |other: &str| other.trim_end_matches('/') == url.trim_end_matches('/');
    let tokens = user.get("tokens").and_then(Item::as_table_like);
    let found = tokens.and_then(|t| t.iter().find(|(address, _)| same(address)).and_then(|(_, token)| token.as_str().map(str::to_owned)));
    match found {
        Some(token) => Ok(Some(token)),
        None => Err(format!("no token for {url}. Add it to {}:\n[tokens]\n\"{url}\" = \"trk_…\"", user_file().display())),
    }
}

/// The name under which this person appears in the tracker.
pub fn member(root: &Path) -> Result<String> {
    let configured = user()?.get("member").and_then(Item::as_str).map(str::to_owned);
    let from_git = || {
        let output = Command::new(git()).arg("-C").arg(root).args(["config", "user.name"]).output().ok()?;
        String::from_utf8(output.stdout).ok()
    };
    let name = env::var("TRK_MEMBER").ok().or(configured).or_else(from_git).map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
    name.or_else(|| env::var("USER").ok()).ok_or_else(|| format!("who are you? Add member = \"name\" to {}", user_file().display()))
}

/// The coding agent that started this command, if it can be recognized.
pub fn agent() -> Option<String> {
    let set = |name: &str| env::var_os(name).is_some_and(|v| !v.is_empty());
    if let Ok(name) = env::var("TRK_AGENT") {
        return Some(name).filter(|n| !n.is_empty());
    }
    if set("CLAUDECODE") {
        return Some("claude".into());
    }
    if set("CODEX_SANDBOX") || set("CODEX_THREAD_ID") || set("CODEX_SANDBOX_NETWORK_DISABLED") {
        return Some("codex".into());
    }
    // `AI_AGENT` is what tools without a variable of their own are asked to set, and some add their version: `my-tool_1.2`. The others are what
    // these agents set for the commands they run (docs/research/agent-sandboxes.md#how-agents-name-themselves).
    let said = env::var("AI_AGENT").unwrap_or_default().to_lowercase();
    let is_agent = !["", "0", "false", "no", "off", "none"].contains(&said.as_str());
    let name: String = said.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').take(30).collect();
    if is_agent && name.starts_with(|c: char| c.is_ascii_alphabetic()) && !["true", "yes", "on"].contains(&name.as_str()) {
        return Some(name);
    }
    let known = [("GEMINI_CLI", "gemini"), ("CURSOR_AGENT", "cursor"), ("OPENCODE", "opencode"), ("COPILOT_CLI", "copilot")];
    let known = known.iter().find(|(variable, _)| set(variable)).map(|(_, name)| (*name).into());
    // Whoever says only that it is an agent must not count as a person.
    known.or_else(|| is_agent.then(|| "agent".into()))
}

/// Tells agent sessions apart that work in the same clone. A person at a terminal has none.
pub fn session() -> Option<String> {
    ["TRK_SESSION", "CLAUDE_CODE_SESSION_ID", "CODEX_THREAD_ID"].iter().find_map(|name| env::var(name).ok().filter(|v| !v.is_empty()))
}

/// The editor a person has chosen: `$VISUAL`, `$EDITOR` or what git uses.
pub fn editor() -> String {
    let set = ["VISUAL", "EDITOR"].iter().find_map(|name| env::var(name).ok());
    let git = || String::from_utf8(Command::new(git()).args(["var", "GIT_EDITOR"]).output().ok()?.stdout).ok();
    set.or_else(git).map(|e| e.trim().to_owned()).filter(|e| !e.is_empty()).unwrap_or_else(|| "vi".into())
}

pub fn check_name(name: &str) -> Result<()> {
    let valid = !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if valid { Ok(()) } else { Err(format!("\"{name}\" is not a tracker name. Use lower-case letters, digits and dashes")) }
}

pub fn check_key(key: &str) -> Result<()> {
    let valid = key.starts_with(|c: char| c.is_ascii_alphabetic()) && key.bytes().all(|b| b.is_ascii_alphanumeric());
    if valid { Ok(()) } else { Err(format!("\"{key}\" is not a key. Use letters and digits, such as PAY")) }
}

/// The git to start. On macOS `/usr/bin/git` only looks up the real one and starts it, which took as much processor time again as git
/// needed for a small question (13.0 instead of 6.9 ms, 2026-12-29). A git that comes earlier in PATH stays the chosen one.
pub fn git() -> &'static OsString {
    static GIT: OnceLock<OsString> = OnceLock::new();
    GIT.get_or_init(|| {
        let launcher = Path::new("/usr/bin/git");
        let first = env::var_os("PATH").and_then(|path| env::split_paths(&path).map(|folder| folder.join("git")).find(|file| file.is_file()));
        if !cfg!(target_os = "macos") || first.as_deref() != Some(launcher) || env::var_os("DEVELOPER_DIR").is_some() {
            return "git".into();
        }
        // Without a choice by xcode-select, the launcher takes the first of the two usual places.
        let chosen = fs::canonicalize("/var/db/xcode_select_link").map_or_else(|_| usual(), |developer| vec![developer]);
        chosen.into_iter().map(|developer| developer.join("usr/bin/git")).find(|file| file.is_file()).map_or_else(|| "git".into(), Into::into)
    })
}

fn usual() -> Vec<PathBuf> {
    ["/Applications/Xcode.app/Contents/Developer", "/Library/Developer/CommandLineTools"].map(PathBuf::from).into()
}

/// The short name of this machine, as `hostname -s` prints it.
pub fn machine() -> String {
    let mut name = [0u8; 256];
    // SAFETY: the pointer and the length describe the same array, whose last byte stays zero.
    let failed = unsafe { libc::gethostname(name.as_mut_ptr().cast(), name.len() - 1) } != 0;
    let name = name.split(|b| *b == 0 || *b == b'.').next().filter(|_| !failed).unwrap_or_default();
    Some(String::from_utf8_lossy(name).trim().to_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| "unknown".into())
}
