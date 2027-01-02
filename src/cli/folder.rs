//! The issues as Markdown files in `.trk/issues`, for people who like to read and search them there, `docs/specs/cli.md#issues-as-files`. They
//! only follow the local copy: nothing reads them, and deleting them loses nothing.

use crate::{document, project::Project, tracker::Copy};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File, Permissions},
    io::{self, Read, Seek, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

const FOLDER: &str = ".trk/issues";
/// Closed issues become ever more, and nobody likes to open a folder with thousands of files. So this one has others with up to 100 issues each,
/// by number as in the Git storage, and whoever knows the number knows the folder.
const CLOSED: &str = "closed";
const MILESTONES: &str = "milestones.md";
/// Says whose issues these are. After `trk use` they are replaced.
const OWNER: &str = ".tracker";
/// Says which files are ours, see [`Files`].
const LIST: &str = ".files";
/// In the list, in place of a hash: the file has been removed.
const GONE: &str = "-";
const DRAFT: &str = ".draft";
const IGNORE: &str = "*\n";

/// Brings the files up to date with the local copy. Trouble here must not make a command fail that has done its work, and whatever could not be
/// written is tried again after the next one.
pub fn follow() {
    let _ = env::current_dir().map_err(|e| e.to_string()).and_then(|here| update(&Project::find(&here)?).map_err(|e| e.to_string()));
}

fn failed(error: crate::storage::Error) -> io::Error {
    io::Error::other(error.to_string())
}

fn update(project: &Project) -> io::Result<()> {
    // Linked worktrees share the local copy with the main one, which has the files.
    if project.root.join(".git").is_file() {
        return Ok(());
    }
    let folder = project.root.join(FOLDER);
    if project.option("issue_files") == Some(Value::Bool(false)) {
        return clear(&folder);
    }
    let only_open = project.option("issue_files").is_some_and(|choice| choice.as_str() == Some("open"));
    let Some(entry) = project.usual().and_then(|name| project.trackers.get(&name)) else { return Ok(()) };
    let (key, copies) = (entry.key.clone(), project.copy_folder(entry));
    if !Copy::exists(&copies) {
        return Ok(());
    }
    let mut copy = Copy::open(&copies).map_err(failed)?;
    // Fails if somebody has put something else there, which is theirs.
    fs::create_dir_all(folder.join(CLOSED))?;
    if !folder.join(".gitignore").exists() {
        fs::write(folder.join(".gitignore"), IGNORE)?;
    }
    let mut owner = File::options().read(true).write(true).create(true).truncate(false).open(folder.join(OWNER))?;
    // Another command may be about to fill the folder for another tracker.
    owner.lock()?;
    let mut before = String::new();
    owner.read_to_string(&mut before)?;
    let mut files = Files::open(&folder)?;
    let owned = if only_open { format!("{key} open") } else { key.clone() };
    // Until 2027-01-02 all closed ones lay directly in their folder.
    let flat = format!("{CLOSED}/{key}-");
    let is_other = before != owned || files.known.range(flat.clone()..).next().is_some_and(|(name, _)| name.starts_with(&flat));
    // The second is always there, so somebody has emptied the folder.
    if is_other || !folder.join(MILESTONES).exists() {
        if is_other {
            files.remove_all()?;
        }
        copy.mark_all().map_err(failed)?;
        owner.set_len(0)?;
        owner.rewind()?;
        owner.write_all(owned.as_bytes())?;
    }
    copy.follow(|path, record| write(&mut files, (&key, only_open), path, record)).map_err(failed)?;
    files.shorten_list()
}

/// Removes what is ours after somebody has switched the files off. Old ones would only mislead.
fn clear(folder: &Path) -> io::Result<()> {
    if !folder.join(OWNER).exists() {
        return Ok(());
    }
    Files::open(folder)?.remove_all()?;
    for name in [LIST, OWNER] {
        fs::remove_file(folder.join(name))?;
    }
    // They stay if somebody has put something there.
    let _ = fs::remove_dir(folder.join(CLOSED));
    let ignore = folder.join(".gitignore");
    if fs::read_dir(folder)?.count() == 1 && fs::read_to_string(&ignore).is_ok_and(|text| text == IGNORE) {
        fs::remove_file(ignore)?;
        fs::remove_dir(folder)?;
    }
    Ok(())
}

/// The files in the folder that are ours. A list with their hashes tells them from those of people, because names and permissions do not: a
/// copy of a file has both, and editors change a read-only file on request.
struct Files {
    folder: PathBuf,
    /// Hashes by name. There are two if a command broke off, and either can be the file's.
    known: BTreeMap<String, Vec<String>>,
    list: File,
    lines: usize,
}

impl Files {
    fn open(folder: &Path) -> io::Result<Self> {
        let mut list = File::options().read(true).append(true).create(true).open(folder.join(LIST))?;
        let mut text = String::new();
        list.read_to_string(&mut text)?;
        if !text.is_empty() && !text.ends_with('\n') {
            list.write_all(b"\n")?;
        }
        let mut known: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (hash, name) in text.lines().filter_map(|line| line.split_once("  ")) {
            if hash == GONE {
                known.remove(name);
            } else {
                known.entry(name.to_owned()).or_default().push(hash.to_owned());
            }
        }
        Ok(Self { folder: folder.to_owned(), known, list, lines: text.lines().count() })
    }

    fn is_ours(&self, name: &str) -> bool {
        let file = self.folder.join(name);
        let regular = fs::symlink_metadata(&file).is_ok_and(|found| found.is_file());
        regular && self.known.get(name).is_some_and(|hashes| fs::read(&file).is_ok_and(|content| hashes.contains(&hash(&content))))
    }

    /// The names of an issue's files. There can be an old one from before a change of its title or state.
    fn of(&self, key: &str, number: &str) -> Vec<String> {
        let mut found = Vec::new();
        for start in [String::new(), closed(number)].iter().flat_map(|place| ["-", "."].map(|end| format!("{place}{key}-{number}{end}"))) {
            found.extend(self.known.range(start.clone()..).map(|(name, _)| name).take_while(|name| name.starts_with(&start)).cloned());
        }
        found
    }

    fn remove(&mut self, name: &str) -> io::Result<()> {
        let file = self.folder.join(name);
        if self.is_ours(name) {
            fs::remove_file(file)?;
        } else if fs::symlink_metadata(&file).is_ok() {
            set_aside(&file)?;
        }
        // A folder without issues goes as well. One with anything in it stays.
        if let Some((folder, _)) = name.rsplit_once('/').filter(|(folder, _)| *folder != CLOSED) {
            let _ = fs::remove_dir(self.folder.join(folder));
        }
        // The file system may take a later name for the same.
        self.note(GONE, name)?;
        self.known.remove(name);
        Ok(())
    }

    fn note(&mut self, hash: &str, name: &str) -> io::Result<()> {
        self.lines += 1;
        self.list.write_all(format!("{hash}  {name}\n").as_bytes())
    }

    fn remove_all(&mut self) -> io::Result<()> {
        let names: Vec<_> = self.known.keys().cloned().collect();
        names.iter().try_for_each(|name| self.remove(name))
    }

    /// Read-only, so that an editor warns whoever tries to change an issue here.
    fn put(&mut self, name: &str, text: &str) -> io::Result<()> {
        let file = self.folder.join(name);
        let ours = self.is_ours(name);
        // Before the file, so that it is known if this breaks off.
        let hash = hash(text.as_bytes());
        self.note(&hash, name)?;
        let same = fs::read(&file).is_ok_and(|content| content == text.as_bytes());
        if !ours && !same && fs::symlink_metadata(&file).is_ok() {
            set_aside(&file)?;
        }
        if let Some(parent) = file.parent() {
            fs::create_dir_all(parent)?;
        }
        let draft = self.folder.join(DRAFT);
        // One that an interrupted command has left is read-only.
        let _ = fs::remove_file(&draft);
        fs::write(&draft, text)?;
        fs::set_permissions(&draft, Permissions::from_mode(0o444))?;
        fs::rename(&draft, file)?;
        self.known.insert(name.to_owned(), vec![hash]);
        Ok(())
    }

    /// The list only grows while files are written.
    fn shorten_list(&self) -> io::Result<()> {
        if self.lines <= 2 * self.known.len() + 100 {
            return Ok(());
        }
        let lines = self.known.iter().flat_map(|(name, hashes)| hashes.iter().map(move |hash| format!("{hash}  {name}\n")));
        let draft = self.folder.join(DRAFT);
        let _ = fs::remove_file(&draft);
        fs::write(&draft, lines.collect::<String>())?;
        fs::rename(draft, self.folder.join(LIST))
    }
}

fn hash(content: &[u8]) -> String {
    Sha256::digest(content).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Somebody has written this. That changes no issue, but they may want to keep it.
fn set_aside(file: &Path) -> io::Result<()> {
    let mut names = (1..).map(|n| file.with_extension(if n == 1 { "changed.md".into() } else { format!("changed-{n}.md") }));
    let free = names.find(|name| fs::symlink_metadata(name).is_err()).expect("there is always another number");
    fs::rename(file, free)
}

/// Where a closed issue lies, with the stroke behind it.
fn closed(number: &str) -> String {
    let from = number.parse::<u64>().unwrap_or_default() / 100 * 100;
    format!("{CLOSED}/{from:04}-{:04}/", from + 99)
}

fn write(files: &mut Files, (key, only_open): (&str, bool), path: &str, record: Option<&Value>) -> io::Result<()> {
    let Some(number) = path.strip_prefix("issues/") else {
        return match record.filter(|_| path == "tracker") {
            Some(tracker) => files.put(MILESTONES, &milestones(tracker)),
            None => Ok(()),
        };
    };
    let is_closed = |record: &Value| !(record["completed"].is_null() && record["canceled"].is_null());
    let new = record.filter(|record| !(only_open && is_closed(record))).map(|record| {
        let text = document::write(record).map_or_else(|| record.as_str().map_or_else(|| record.to_string(), str::to_owned), |(text, _)| text);
        let title = short(record["title"].as_str().unwrap_or_default());
        let name = format!("{key}-{number}{}{title}.md", if title.is_empty() { "" } else { "-" });
        (if is_closed(record) { closed(number) + &name } else { name }, text)
    });
    // Before the new one is written, because the file system may take both names for the same. If this breaks off, it is done again.
    for old in files.of(key, number).iter().filter(|old| new.as_ref().is_none_or(|(new, _)| new != *old)) {
        files.remove(old)?;
    }
    new.map_or(Ok(()), |(name, text)| files.put(&name, &text))
}

/// The words of a title, as far as they fit into a file name.
fn short(title: &str) -> String {
    let words = title.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty());
    let mut out = String::new();
    for word in words {
        if out.len() + word.len() > 60 {
            break;
        }
        out += if out.is_empty() { "" } else { "-" };
        out += &word.to_lowercase();
    }
    out
}

fn milestones(tracker: &Value) -> String {
    let mut out = String::from("# Milestones\n");
    for milestone in tracker["milestones"].as_array().into_iter().flatten() {
        let text = |name: &str| milestone[name].as_str().unwrap_or_default();
        if !milestone["archived"].is_null() || !milestone["removed"].is_null() {
            continue;
        }
        let closed = if milestone["closed"].is_null() { "" } else { " (closed)" };
        out += &format!("\n## M{} {}{closed}\n", milestone["number"], text("title"));
        if !text("due").is_empty() {
            out += &format!("\nDue {}\n", text("due"));
        }
        if !text("description").is_empty() {
            out += &format!("\n{}\n", text("description").trim_end());
        }
    }
    out
}
