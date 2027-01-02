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
    pub reach: Reach,
}

/// Who has an entry of the configuration, by the file it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Versioned with the project.
    Everybody,
    /// This clone with all its worktrees. It lies in Git's own folder, so that nothing has to be committed.
    Clone,
    WorkingCopy,
}

impl Reach {
    pub fn file(self) -> &'static str {
        match self {
            Self::Everybody => ".trk/config.toml",
            Self::Clone => ".git/trk/config.toml",
            Self::WorkingCopy => ".trk/local.toml",
        }
    }
}

pub struct Project {
    /// The top folder of the working copy.
    pub root: PathBuf,
    shared: DocumentMut,
    clone: DocumentMut,
    local: DocumentMut,
    pub trackers: BTreeMap<String, Entry>,
}

const SHARED: &str = "config.toml";
const LOCAL: &str = "local.toml";
const QUEUE: &str = "queue";
/// All keys above the tables. `docs/settings.md` explains each (AI-04).
pub const TOP: [&str; 6] = ["default", "active", "trackers", "views", "issue_files", "closing_words"];
/// All keys of a person's own file.
pub const PERSONAL: [&str; 3] = ["member", "tokens", "colors"];

impl Project {
    /// Finds the working copy around a folder. Without a configuration it has no trackers.
    pub fn find(from: &Path) -> Result<Self> {
        let root = top(from).to_owned();
        let shared = read(&root.join(".trk").join(SHARED))?;
        let local = read(&root.join(".trk").join(LOCAL))?;
        let mut trackers: BTreeMap<String, Entry> = BTreeMap::new();
        let clone = of_clone(&root).map_or_else(|| Ok(DocumentMut::new()), |file| read(&file))?;
        for (document, reach) in [(&shared, Reach::Everybody), (&clone, Reach::Clone), (&local, Reach::WorkingCopy)] {
            let (file, chosen) = (reach.file(), if reach == Reach::Everybody { "default" } else { "active" });
            let names = document.iter().map(|(name, _)| name);
            known(file, names, &TOP.into_iter().filter(|key| *key == chosen || !["default", "active"].contains(key)).collect::<Vec<_>>())?;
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
                known_settings(&format!("tracker \"{name}\" of {file}"), &settings, &[QUEUE])?;
                let queue = match settings.remove(QUEUE) {
                    None => None,
                    Some(Value::String(view)) if !view.trim().is_empty() => Some(view),
                    Some(_) => return Err(format!("\"{QUEUE}\" of tracker \"{name}\" must be the name of a view, such as \"web\"")),
                };
                // A person chooses only what they work on, never another place under the name of a shared tracker (MR-06).
                if let (true, true, Some(view), Some(entry)) = (reach != Reach::Everybody, settings.is_empty(), &queue, trackers.get_mut(name)) {
                    entry.queue = Some(view.clone());
                    continue;
                }
                let key = settings.get("key").and_then(Value::as_str).ok_or(format!("tracker \"{name}\" in the configuration has no key"))?.to_owned();
                // Both become parts of file names, and this file may come from anybody who can change the project.
                check_name(name).and_then(|()| check_key(&key)).map_err(|e| format!("in the configuration, {e}"))?;
                // Whoever has connected a clone also gets to versions of the project that name the same tracker by now, and there the project counts.
                if reach == Reach::Clone
                    && let Some(entry) = trackers.values_mut().find(|entry| entry.key == key)
                {
                    entry.queue = entry.queue.take().or(queue);
                    continue;
                }
                if reach == Reach::Everybody && storage::is_local(&settings) {
                    return Err(format!("tracker \"{name}\" is a file on one machine, so its entry belongs into {}", Reach::WorkingCopy.file()));
                }
                if let Some((other, _)) = trackers.iter().find(|(_, e): &(_, &Entry)| e.key == key) {
                    return Err(format!("trackers \"{other}\" and \"{name}\" have the same key {key}"));
                }
                if trackers.insert(name.to_owned(), Entry { key, settings, queue, reach }).is_some() {
                    return Err(format!("tracker \"{name}\" is configured twice"));
                }
            }
        }
        Ok(Self { root, shared, clone, local, trackers })
    }

    /// The tracker that is active unless a single command chooses another.
    pub fn usual(&self) -> Option<String> {
        let set = |document: &DocumentMut, name: &str| document.get(name).and_then(Item::as_str).map(str::to_owned);
        let of_clone = || {
            let name = set(&self.clone, "active")?;
            // The project can have another name for it.
            let key = self.clone.get("trackers").and_then(|trackers| trackers.get(&name)?.get("key")?.as_str());
            let same = self.trackers.iter().find(|(_, entry)| Some(entry.key.as_str()) == key).map(|(name, _)| name.clone());
            Some(same.filter(|_| !self.trackers.contains_key(&name)).unwrap_or(name))
        };
        set(&self.local, "active").or_else(|| set(&self.shared, "default")).or_else(of_clone)
    }

    /// What the versioned configuration says to everybody: its trackers, the usual one first, each with its queue.
    pub fn for_everybody(&self) -> Vec<(String, Option<String>)> {
        let Some(tables) = self.shared.get("trackers").and_then(Item::as_table_like) else { return Vec::new() };
        let usual = self.shared.get("default").and_then(Item::as_str);
        let entry = |(name, item): (&str, &Item)| (name.to_owned(), item.get(QUEUE).and_then(Item::as_str).map(str::to_owned));
        let mut found: Vec<_> = tables.iter().map(entry).collect();
        found.sort_by_key(|(name, _)| Some(name.as_str()) != usual);
        found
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
        [&self.local, &self.clone, &self.shared].into_iter().find_map(|document| json(document.get(table)?.as_table_like()?.get(name)?))
    }

    /// A list of texts in a table. The outer `None` means that there is no such setting, the inner one that it is something else.
    pub fn list(&self, table: &str, name: &str) -> Option<Option<Vec<String>>> {
        let item = [&self.local, &self.clone, &self.shared].into_iter().find_map(|document| document.get(table)?.as_table_like()?.get(name))?;
        Some(item.as_array().and_then(|list| list.iter().map(|value| value.as_str().map(str::to_owned)).collect()))
    }

    /// A setting outside all tables.
    pub fn option(&self, name: &str) -> Option<Value> {
        [&self.local, &self.clone, &self.shared].into_iter().find_map(|document| json(document.get(name)?))
    }

    /// The names of all settings in a table.
    pub fn settings(&self, table: &str) -> Vec<String> {
        let tables = [&self.local, &self.clone, &self.shared].into_iter().filter_map(|document| document.get(table)?.as_table_like());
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
    pub fn add(&mut self, name: &str, key: &str, settings: &Map<String, Value>, reach: Reach) -> Result<()> {
        let document = self.document(reach);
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
        let nothing_chosen = self.local.get("active").is_none() && self.shared.get("default").is_none() && self.clone.get("active").is_none();
        if nothing_chosen {
            first(self.document(reach), if reach == Reach::Everybody { "default" } else { "active" }, name);
        }
        self.write()
    }

    fn document(&mut self, reach: Reach) -> &mut DocumentMut {
        match reach {
            Reach::Everybody => &mut self.shared,
            Reach::Clone => &mut self.clone,
            Reach::WorkingCopy => &mut self.local,
        }
    }

    /// Replaces an entry by another one, for a tracker that has moved.
    pub fn replace(&mut self, old: &str, name: &str, key: &str, settings: &Map<String, Value>, reach: Reach) -> Result<()> {
        let local = reach != Reach::Everybody;
        let was = |document: &DocumentMut, setting: &str| document.get(setting).and_then(Item::as_str) == Some(old);
        let (default, active, of_clone) = (was(&self.shared, "default"), was(&self.local, "active"), was(&self.clone, "active"));
        let queue = |document: &DocumentMut| Some(document.get("trackers")?.get(old)?.get(QUEUE)?.as_str()?.to_owned());
        let (of_project, own) = (queue(&self.shared).or(queue(&self.clone)), queue(&self.local));
        for document in [&mut self.shared, &mut self.clone, &mut self.local] {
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
        if of_clone {
            first(&mut self.clone, "active", name);
        }
        let mut settings = settings.clone();
        if let Some(queue) = if local {
            own.clone().or(of_project)
        } else {
            of_project.or(own.clone().filter(|_| self.trackers.get(old).is_some_and(|e| e.reach != Reach::Everybody)))
        } {
            settings.insert(QUEUE.into(), queue.into());
        }
        // What one person has chosen is not for the others.
        if let Some(queue) = own.filter(|_| !local && self.trackers.get(old).is_some_and(|entry| entry.reach == Reach::Everybody)) {
            let mut table = Table::new();
            table.insert(QUEUE, value(queue));
            self.local["trackers"].as_table_like_mut().ok_or("\"trackers\" in the configuration must be a table")?.insert(name, Item::Table(table));
        }
        self.add(name, key, &settings, reach)
    }

    pub fn choose(&mut self, name: &str) -> Result<()> {
        if !self.trackers.contains_key(name) {
            return Err(format!("there is no tracker \"{name}\". Available: {}", self.names()));
        }
        // Where only the clone is connected, a choice leaves no file in the project either.
        let of_clone = self.shared.is_empty() && self.local.is_empty() && !self.clone.is_empty();
        first(if of_clone { &mut self.clone } else { &mut self.local }, "active", name);
        self.write()
    }

    fn write(&self) -> Result<()> {
        let folder = self.root.join(".trk");
        let write = |path: &Path, text: &str| {
            fs::create_dir_all(path.parent().unwrap_or(path)).and_then(|()| fs::write(path, text)).map_err(|e| format!("{}: {e}", path.display()))
        };
        let of_project = [(folder.join(SHARED), &self.shared), (folder.join(LOCAL), &self.local)];
        for (path, document) in of_project.into_iter().chain(of_clone(&self.root).map(|path| (path, &self.clone))) {
            let text = document.to_string();
            if fs::read_to_string(&path).unwrap_or_default() == text {
                continue;
            }
            let ignore = folder.join(".gitignore");
            if path.starts_with(&folder) && !ignore.exists() {
                write(&ignore, &format!("{LOCAL}\n"))?;
            }
            write(&path, &text)?;
        }
        Ok(())
    }
}

/// The top folder of the working copy.
fn top(from: &Path) -> &Path {
    from.ancestors().find(|p| p.join(".trk").is_dir() || p.join(".git").exists()).unwrap_or(from)
}

/// The configuration of a clone. Every worktree reads the same one, and Git never shows it.
fn of_clone(root: &Path) -> Option<PathBuf> {
    Some(storage::common_folder(root)?.join("trk").join(SHARED))
}

/// The tracker that a versioned configuration elsewhere uses, with its settings. Nothing if this program would refuse it.
pub fn named_in(config: &str) -> Option<(String, Map<String, Value>)> {
    let document: DocumentMut = config.parse().ok()?;
    let trackers = document.get("trackers")?.as_table_like()?;
    let default = document.get("default").and_then(Item::as_str);
    let (name, item) = trackers.iter().find(|(name, _)| default.is_none_or(|default| default == *name))?;
    let Some(Value::Object(mut settings)) = json(item) else { return None };
    settings.remove(QUEUE);
    check_name(name).ok()?;
    check_key(settings.get("key")?.as_str()?).ok()?;
    known_settings(name, &settings, &[]).ok()?;
    Some((name.to_owned(), settings))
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

/// The files with settings that hold here, also those that are not there yet, each with who reads it. None is the person.
pub fn files() -> Vec<(Option<Reach>, PathBuf)> {
    let root = env::current_dir().map(|folder| top(&folder).to_owned()).unwrap_or_default();
    let of_clone = of_clone(&root).map(|path| (Some(Reach::Clone), path));
    let own = [(Some(Reach::Everybody), root.join(Reach::Everybody.file())), (Some(Reach::WorkingCopy), root.join(Reach::WorkingCopy.file()))];
    std::iter::once((None, user_file())).chain(own).chain(of_clone).collect()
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

/// The colors that this person has chosen for everything that they read, if they have.
pub fn colors() -> Result<Option<String>> {
    Ok(user()?.get("colors").map(|item| item.as_str().map_or_else(|| item.to_string().trim().to_owned(), str::to_owned)))
}

pub fn choose_colors(name: &str) -> Result<()> {
    let (path, mut document) = (user_file(), user()?);
    document["colors"] = value(name);
    let folder = path.parent().unwrap_or(&path);
    // It can hold tokens, so it is replaced as a whole and keeps who may read it.
    let draft = path.with_extension(format!("{}.draft", std::process::id()));
    let store = || {
        fs::create_dir_all(folder)?;
        if path.exists() {
            fs::copy(&path, &draft)?;
        }
        fs::write(&draft, document.to_string())?;
        // Another file can lead to it, as with a folder for all settings.
        fs::rename(&draft, path.canonicalize().unwrap_or_else(|_| path.clone()))
    };
    store().map_err(|error| format!("{}: {error}", path.display()))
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
    // In a subagent of Codex the thread is its own and the session that of its parent, for which it works.
    const NAMES: [&str; 5] = ["TRK_SESSION", "CLAUDE_CODE_SESSION_ID", "CODEX_SESSION_ID", "CODEX_THREAD_ID", "OPENCODE_SESSION_ID"];
    NAMES.iter().find_map(|name| env::var(name).ok().filter(|v| !v.is_empty()))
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
