//! `trk files` and `--attach`, `docs/specs/issues.md#attachments`.
use super::{
    Exit,
    issues::{READ, current},
    session::Session,
    show,
};
use crate::{
    rules::{self, Attachment, Context, Decision, Edit, FileEdit, Issue, NewFile, View},
    storage::{Backend, LARGEST_FILE, file_name},
};
use clap::Args;
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

#[derive(Args)]
#[command(after_help = "Attach with --attach PATH or --attach NAME=PATH on trk new, set, comment and finish.")]
pub struct Files {
    /// The issue, for example 17
    pub(super) id: String,
    /// Only these, for example A1 A3
    #[arg(value_name = "FILE")]
    pub(super) files: Vec<String>,
    /// Write them below .trk/files and print the paths
    #[arg(long)]
    get: bool,
    /// Write them to this folder instead
    #[arg(long, value_name = "DIR", conflicts_with_all = ["remove", "restore"])]
    to: Option<PathBuf>,
    /// Take them off the issue. trk compact deletes the contents nobody needs
    #[arg(long, requires = "files", conflicts_with_all = ["get", "restore"])]
    remove: bool,
    /// Bring removed ones back
    #[arg(long, requires = "files", conflicts_with = "get")]
    restore: bool,
    /// As JSON
    #[arg(long)]
    json: bool,
}

/// What `--attach` names: the file, and what it is called on the issue.
fn named(given: &str) -> Result<(String, PathBuf), Exit> {
    let own = |path: &Path| path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
    let (name, path) = match given.split_once('=') {
        Some((name, path)) if !Path::new(given).exists() => (name.trim().to_owned(), PathBuf::from(path)),
        _ => (own(Path::new(given)), PathBuf::from(given)),
    };
    if name.is_empty() || name.len() > 200 || name.chars().any(|c| c.is_control() || "/\\<>()[]".contains(c)) {
        return Err(Exit::usage(format!("{given:?} gives no usable name for the attachment. Name it: --attach error.png=PATH")));
    }
    Ok((name, path))
}

pub fn read(given: &str) -> Result<(String, Vec<u8>), Exit> {
    let (name, path) = named(given)?;
    let failed = |e: std::io::Error| Exit::from(format!("{}: {e}", path.display()));
    let file = fs::File::open(&path).map_err(failed)?;
    if !file.metadata().map_err(failed)?.is_file() {
        return Err(format!("{} is not a file", path.display()).into());
    }
    let mut content = Vec::new();
    file.take(LARGEST_FILE as u64 + 1).read_to_end(&mut content).map_err(failed)?;
    if content.len() > LARGEST_FILE {
        return Err(format!("{} is larger than {}. Link to it instead: --link", path.display(), size(LARGEST_FILE as u64)).into());
    }
    Ok((name, content))
}

/// Reads all files before anything is stored, and stores the contents so that they are published together with the change that names them.
pub fn attach(s: &Session, given: &[String]) -> Result<FileEdit, Exit> {
    let (mut add, mut contents) = (Vec::new(), Vec::new());
    let mut wrong = Vec::new();
    for path in given {
        match read(path) {
            Ok((name, content)) => {
                let file = NewFile { kind: kind(&name).into(), size: content.len() as u64, sha256: file_name(&content), name };
                if !add.contains(&file) {
                    contents.push((file.sha256.clone(), content));
                    add.push(file);
                }
            }
            Err(problem) => wrong.push(problem.reason),
        }
    }
    if !wrong.is_empty() {
        return Err(format!("nothing was attached. {}", wrong.join("\n")).into());
    }
    if !contents.is_empty() {
        s.backend.put_files(&contents, false)?;
    }
    Ok(FileEdit { add, ..FileEdit::default() })
}

/// By the ending. Whoever reads the file sees what it really is.
fn kind(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, end)| end.to_lowercase()).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("pdf") => "application/pdf",
        Some("json") => "application/json",
        Some("md" | "markdown") => "text/markdown",
        Some("html" | "htm") => "text/html",
        Some("csv") => "text/csv",
        Some("txt" | "log" | "patch" | "diff" | "toml" | "yaml" | "yml") => "text/plain",
        Some("zip") => "application/zip",
        Some("gz" | "tgz") => "application/gzip",
        Some("mp4") => "video/mp4",
        Some("mov") => "video/quicktime",
        _ => "application/octet-stream",
    }
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} B"),
        1024..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

/// The file it becomes. The number keeps two of the same name apart, and the name can come from anybody.
pub fn target(file: &Attachment) -> String {
    let safe: String = file.name.chars().map(|c| if c.is_control() || "/\\:".contains(c) { '_' } else { c }).take(120).collect();
    let id: String = file.id.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("{id}-{safe}")
}

/// The given ones, or all that are not removed.
fn chosen<'a>(issue: &'a Issue, name: &str, ids: &[String]) -> Result<Vec<&'a Attachment>, Exit> {
    if ids.is_empty() {
        return Ok(issue.files().collect());
    }
    let find = |id: &String| {
        let file = issue.file(id)?;
        if file.removed.is_some() {
            Err(format!("{} {} was removed. Bring it back with trk files {name} {} --restore", file.id, file.name, file.id))
        } else {
            Ok(file)
        }
    };
    ids.iter().map(find).collect::<Result<_, _>>().map_err(|why: String| format!("{name}: {why}").into())
}

/// The contents that arrived as they were handed in, and a line on each of the others.
type Fetched<'a> = (Vec<(&'a Attachment, Vec<u8>)>, Vec<String>);

fn fetch<'a>(backend: &dyn Backend, files: &[&'a Attachment]) -> Result<Fetched<'a>, Exit> {
    let names: Vec<_> = files.iter().map(|f| f.sha256.clone()).collect::<BTreeSet<_>>().into_iter().collect();
    let found = backend.get_files(&names)?;
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for file in files {
        let content = names.iter().position(|name| *name == file.sha256).and_then(|i| found[i].as_ref());
        match content {
            Some(content) if file_name(content) == file.sha256 => good.push((*file, content.clone())),
            Some(_) => bad.push(format!("{} {}: the stored content is damaged", file.id, file.name)),
            None => bad.push(format!("{} {}: the content is not in the tracker's storage. Whoever has attached it can attach it again", file.id, file.name)),
        }
    }
    Ok((good, bad))
}

/// Never replaces a file with another content, because it could be somebody's own.
pub fn write(folder: &Path, name: &str, content: &[u8]) -> Result<PathBuf, String> {
    let path = folder.join(name);
    let failed = |e: std::io::Error| format!("{}: {e}", path.display());
    if fs::symlink_metadata(&path).is_ok() {
        return match fs::read(&path) {
            Ok(there) if there == content => Ok(path),
            _ => Err(format!("{} exists already with another content", path.display())),
        };
    }
    let partial = folder.join(format!(".{}.new", uuid::Uuid::new_v4().simple()));
    let stored = fs::write(&partial, content).and_then(|()| match fs::hard_link(&partial, &path) {
        // Not every file system has links. Then the check above has to do.
        Err(e) if e.kind() != ErrorKind::AlreadyExists => fs::rename(&partial, &path),
        done => done,
    });
    let _ = fs::remove_file(&partial);
    stored.map(|()| path.clone()).map_err(failed)
}

/// A new file, whole or not at all. `false` if there is one already.
pub fn create(path: &Path, content: &[u8]) -> std::io::Result<bool> {
    if fs::symlink_metadata(path).is_ok() {
        return Ok(false);
    }
    let partial = path.with_file_name(format!(".{}.new", uuid::Uuid::new_v4().simple()));
    let stored = fs::write(&partial, content).and_then(|()| match fs::hard_link(&partial, path) {
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        // Not every file system has links. Then the check above has to do.
        Err(_) => fs::rename(&partial, path).map(|()| true),
        Ok(()) => Ok(true),
    });
    let _ = fs::remove_file(&partial);
    stored
}

/// From here, if it lies below. A run can know this place under another name, such as /var for /private/var.
fn short(path: &Path) -> String {
    let below = || Some(path.canonicalize().ok()?.strip_prefix(std::env::current_dir().ok()?.canonicalize().ok()?).ok()?.to_owned());
    below().unwrap_or_else(|| path.to_owned()).display().to_string()
}

fn save(folder: &Path, own: bool, files: impl Iterator<Item = (String, Vec<u8>)>) -> Result<(Vec<String>, Vec<String>), Exit> {
    let failed = |e: std::io::Error| Exit::from(format!("{}: {e}", folder.display()));
    fs::create_dir_all(folder).map_err(failed)?;
    if let Some(above) = folder.parent().filter(|_| own) {
        // They are copies and never belong into a commit.
        fs::write(above.join(".gitignore"), "*\n").map_err(failed)?;
    }
    let (mut paths, mut wrong) = (Vec::new(), Vec::new());
    for (name, content) in files {
        match write(folder, &name, &content) {
            Ok(path) => paths.push(short(&path)),
            Err(why) => wrong.push(why),
        }
    }
    Ok((paths, wrong))
}

/// All attachments of the issues, each in the folder named for it, for an export. One that is missing or in the way refuses the whole, so that
/// the export is what it says.
pub fn bundle(backend: &dyn Backend, issues: &[(&Issue, PathBuf)]) -> Result<(), Exit> {
    let mut all = Vec::new();
    let mut wrong = Vec::new();
    for (issue, folder) in issues {
        let (good, bad) = fetch(backend, &issue.files().collect::<Vec<_>>())?;
        wrong.extend(bad);
        for (file, content) in good {
            let place = folder.join(target(file));
            if fs::symlink_metadata(&place).is_ok() && !fs::read(&place).is_ok_and(|there| there == content) {
                wrong.push(format!("{} exists already with another content", place.display()));
            }
            all.push((folder, target(file), content));
        }
    }
    if !wrong.is_empty() {
        return Err(format!("nothing was exported\n{}", wrong.join("\n")).into());
    }
    for (folder, name, content) in all {
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        write(folder, &name, &content)?;
    }
    Ok(())
}

fn report(paths: &[String], wrong: Vec<String>) -> Result<String, Exit> {
    let done: String = paths.iter().map(|path| format!("{path}\n")).collect();
    if wrong.is_empty() {
        Ok(done)
    } else {
        Err(format!("{}{}", if done.is_empty() { done } else { format!("only these were written:\n{done}") }, wrong.join("\n")).into())
    }
}

impl Files {
    pub fn fetching(&self) -> bool {
        self.get || self.to.is_some()
    }

    pub fn run(self) -> Result<String, Exit> {
        let mut s = Session::open()?;
        let number = s.number(&self.id)?;
        let name = s.issue_name(number);
        if self.remove || self.restore {
            return self.change(&mut s, number);
        }
        let age = s.refresh(READ)?;
        let issue = s.issue(number)?;
        if self.fetching() {
            let files = chosen(&issue, &name, &self.files)?;
            if files.is_empty() {
                return Err(format!("{name} has no attachments").into());
            }
            let own = self.to.is_none();
            let folder = self.to.clone().unwrap_or_else(|| s.project.root.join(".trk/files").join(&name));
            // One that is there already needs no transfer.
            let (there, wanted): (Vec<_>, Vec<_>) =
                files.into_iter().partition(|file| fs::read(folder.join(target(file))).is_ok_and(|content| file_name(&content) == file.sha256));
            let (good, bad) = if wanted.is_empty() { Default::default() } else { fetch(&*s.backend, &wanted)? };
            let (mut paths, mut wrong) = save(&folder, own, good.into_iter().map(|(file, content)| (target(file), content)))?;
            paths.extend(there.iter().map(|file| folder.join(target(file))).map(|path| short(&path)));
            paths.sort();
            wrong.extend(bad);
            return report(&paths, wrong);
        }
        if self.json {
            current(&age)?;
            let listed: Vec<_> = if self.files.is_empty() { issue.attachments.iter().collect() } else { chosen(&issue, &name, &self.files)? };
            return Ok(json!(listed).to_string());
        }
        Ok(age + &list(&issue, &name))
    }

    fn change(&self, s: &mut Session, number: u64) -> Result<String, Exit> {
        let mut files = FileEdit::default();
        let mut needed: Vec<Attachment> = Vec::new();
        if self.restore {
            s.copy.sync(&*s.backend)?;
            let issue = s.issue(number)?;
            let wanted = self.files.iter().map(|id| issue.file(id)).collect::<Result<Vec<_>, _>>()?;
            needed = wanted.into_iter().cloned().collect();
            files.restore.clone_from(&self.files);
        } else {
            files.remove.clone_from(&self.files);
        }
        let edit = Edit { files, ..Edit::default() };
        let key = super::intent::set(&[number], &edit, &s.context.by());
        let name = s.issue_name(number);
        let (backend, wanted) = (s.backend.clone(), needed.iter().map(|file| file.sha256.clone()).collect());
        let decision = |copy: &dyn View, context: &Context| {
            // Once for every try, because another clone can delete it until the change is stored.
            let missing = backend.missing_files(&wanted)?;
            Ok(match needed.iter().find(|file| missing.contains(&file.sha256)) {
                Some(gone) => {
                    Decision::Refuse(format!("the content of {} {} has been deleted by trk compact. Attach the file again", gone.id, gone.name).into())
                }
                None => rules::edit(copy, context, number, &edit)?,
            })
        };
        let (_, attempt) = s.once(number, &key, decision, |_| format!("{name} files"))?;
        let issue = s.issue(number)?;
        Ok(super::reply(&list(&issue, &name), attempt))
    }
}

fn list(issue: &Issue, name: &str) -> String {
    let mut out = String::new();
    for file in &issue.attachments {
        let from = file.from.as_ref().map(|from| format!("  from {from}")).unwrap_or_default();
        out += &match file.removed {
            Some(at) => format!("{} {}  removed {}\n", file.id, file.name, show::moment(at)),
            None => format!("{} {}  {}  {}  {} {}{from}\n", file.id, file.name, file.kind, size(file.size), file.by, show::moment(file.at)),
        };
    }
    if out.is_empty() { format!("{name} has no attachments\n") } else { out }
}

/// One line for whoever reads the issue. Contents come only on demand.
pub fn line(issue: &Issue, name: &str) -> String {
    let files: Vec<_> = issue.files().map(|file| format!("{} {} {}", file.id, file.name, size(file.size))).collect();
    if files.is_empty() { String::new() } else { format!("files {} (trk files {name} --get)\n", files.join(", ")) }
}
