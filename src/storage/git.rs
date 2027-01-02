//! A tracker on a dedicated branch of the chosen repository, `docs/specs/git-backend.md`. A push that must match the expected tip decides who was first.

use super::{Backend, Change, Command, Delta, Error, Lookup, MISSING, Outcome, Place, Result, Revision, check_files, check_path, text, timeout};
use crate::document;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{Read, Write},
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Command as Process, Stdio},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant, SystemTime},
};

const LOCAL: Duration = Duration::from_secs(60);
const NETWORK: Duration = Duration::from_secs(30);
/// How long to wait for the lock of this clone. Its holder may be waiting for the network itself.
const LOCK: Duration = Duration::from_secs(120);
/// The commit that was last found to hold a tracker, in our own folder.
const CHECKED: &str = "checked";
const REMEMBERED_COMMANDS: usize = 500;
const TRAILER: &str = "Trk-Command: ";

/// Whether a commit with this message changed a tracker and not the project.
pub fn own_commit(message: &str) -> bool {
    message.lines().any(|line| line.starts_with(TRAILER))
}

pub struct Git {
    directory: PathBuf,
    /// The git directory that all worktrees of a clone share.
    common: PathBuf,
    /// Our own folder inside it.
    area: PathBuf,
    /// Our own references, outside the branches and tags people see.
    refs: String,
    /// As configured. Whether it exists is asked with [`Git::remote`], once something is to be exchanged with it.
    wanted: Option<String>,
    remote: OnceLock<Option<String>>,
    /// What this process has pushed since its last fetch.
    pushed: Mutex<Option<String>>,
    branch: String,
    /// References of contents to publish with the next accepted command.
    offered: Mutex<Vec<String>>,
    /// How long the network may be silent.
    network: Duration,
}

/// What git has written so far, and when.
struct Received {
    bytes: Vec<u8>,
    last: Instant,
    ended: bool,
}

/// Collects output in the background. Whoever waits decides for how long: git's helpers can keep a pipe open long after git has ended.
fn receive(mut from: impl Read + Send + 'static) -> Arc<Mutex<Received>> {
    let received = Arc::new(Mutex::new(Received { bytes: Vec::new(), last: Instant::now(), ended: false }));
    let shared = received.clone();
    thread::spawn(move || {
        let mut buffer = [0; 65_536];
        loop {
            let count = from.read(&mut buffer).unwrap_or(0);
            let mut received = shared.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            received.bytes.extend(&buffer[..count]);
            received.last = Instant::now();
            if count == 0 {
                received.ended = true;
                return;
            }
        }
    });
    received
}

struct Output {
    success: bool,
    stdout: Vec<u8>,
    stderr: String,
    timed_out: bool,
}

impl Output {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).trim().to_owned()
    }

    /// The lines git marks as important, without its advice.
    fn reason(&self) -> String {
        let lines: Vec<_> = self
            .stderr
            .lines()
            .filter_map(|l| match ["fatal: ", "error: ", "remote: ", "ERROR: "].iter().find_map(|p| l.strip_prefix(p)) {
                // What ssh says has no mark.
                None => REFUSED.iter().any(|sign| l.contains(sign)).then_some(l),
                marked => marked,
            })
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(4)
            .collect();
        match (self.timed_out, lines.is_empty()) {
            (true, _) => "git did not answer in time. If it asks for a password, set up an SSH agent or a credential helper".into(),
            (_, true) => self.stderr.trim().chars().take(300).collect(),
            _ => lines.join("; "),
        }
    }
}

impl Git {
    pub fn open(settings: &Map<String, Value>, place: &Place) -> Result<Self> {
        let mut git = Self {
            offered: Mutex::default(),
            directory: place.directory.clone(),
            common: PathBuf::new(),
            area: PathBuf::new(),
            refs: String::new(),
            wanted: text(settings, "remote")?.map(str::to_owned),
            remote: OnceLock::new(),
            pushed: Mutex::default(),
            branch: text(settings, "branch")?.unwrap_or("trk").to_owned(),
            network: timeout(settings)?.unwrap_or(NETWORK),
        };
        let common = git.common()?;
        check_path(&place.tracker)?;
        if !plain(&git.branch) && !git.run(&["check-ref-format", &git.reference()], &[], LOCAL)?.success {
            return Err(Error::Denied(format!("\"{}\" is not a valid branch name", git.branch)));
        }
        git.area = common.join("trk").join(&place.tracker);
        git.common = common;
        git.refs = format!("refs/trk/{}", place.tracker);
        Ok(git)
    }

    /// The one repository behind a remote. A tracker that is written to one place and read from another would never see its own changes.
    fn only_address(&self, remote: &str) -> Result<String> {
        let read = self.must(&["remote", "get-url", "--all", remote], &[])?.text();
        let written = self.must(&["remote", "get-url", "--all", "--push", remote], &[])?.text();
        let written: Vec<_> = written.lines().collect();
        let from = read.lines().next().unwrap_or_default();
        match written.as_slice() {
            [only] if same_place(only, from) => Ok(super::address(only)),
            all => Err(Error::Denied(format!(
                "the remote {remote:?} is read from {} and written to {}. A tracker needs one repository. Add a remote for it with git remote add, and name that",
                super::address(from),
                all.iter().map(|url| super::address(url)).collect::<Vec<_>>().join(" and ")
            ))),
        }
    }

    /// See [`super::reached_from`]. The remotes of two repositories have names of their own, so that the address counts.
    pub(super) fn reached_from(settings: &Map<String, Value>, there: &Place, here: &std::path::Path) -> Option<super::Way> {
        let source = Self::open(settings, there).ok()?;
        let address = source.only_address(source.remote().ok()??).ok()?;
        // Git understands a path from the repository, wherever somebody stands.
        let address = there.directory.join(&address).canonicalize().map_or(address, |path| path.display().to_string());
        let own = Self::open(&Map::new(), &Place { directory: here.to_owned(), ..there.clone() }).ok()?;
        let remotes = own.must(&["remote"], &[]).ok()?.text();
        let known = remotes.lines().find(|name| own.only_address(name).is_ok_and(|own| same_place(&own, &address)));
        let free = |name: &&str| *name != "origin" && !remotes.lines().any(|remote| remote == *name);
        let name = known.or_else(|| [source.wanted.as_deref().unwrap_or("issues"), "issues", "tracker"].into_iter().find(free))?;
        let mut settings = settings.clone();
        settings.insert("remote".into(), name.into());
        let first = known.is_none().then(|| ["git", "remote", "add", name, &address].map(str::to_owned).to_vec());
        Some((first, settings))
    }

    /// Which files under `path` the checked out commit does not have as they are here, and what `path/list` says on each branch.
    pub(super) fn committed(directory: &std::path::Path, path: &str, list: &str) -> Result<(Vec<String>, BTreeMap<String, String>)> {
        let place = Place { tracker: "folder".into(), directory: directory.to_owned(), data: PathBuf::new() };
        let git = Self::open(&Map::new(), &place)?;
        let status = git.must(&["--no-optional-locks", "status", "--porcelain", "-z", "--ignored", "--untracked-files=all", "--", path], &[])?;
        let missing = String::from_utf8_lossy(&status.stdout).split('\0').filter_map(|entry| entry.get(3..)).map(str::to_owned).collect();
        let branches = git.must(&["for-each-ref", "--format=%(refname:short)", "refs/heads", "refs/remotes"], &[])?.text();
        let branches: Vec<_> = branches.lines().map(str::to_owned).collect();
        let asked: String = branches.iter().map(|branch| format!("{branch}:{path}/{list}\n")).collect();
        let answer = git.must(&["cat-file", "--batch"], asked.as_bytes())?.stdout;
        let mut rest = answer.as_slice();
        let mut found = BTreeMap::new();
        for branch in branches {
            let Some(end) = rest.iter().position(|b| *b == b'\n') else { break };
            let head = String::from_utf8_lossy(&rest[..end]).into_owned();
            rest = &rest[end + 1..];
            // Such as "main:…/snapshot missing".
            let Some(size) = head.rsplit_once(" blob ").and_then(|(_, size)| size.parse::<usize>().ok()) else { continue };
            let Some(text) = rest.get(..size) else { break };
            found.insert(branch, String::from_utf8_lossy(text).into_owned());
            rest = rest.get(size + 1..).unwrap_or_default();
        }
        Ok((missing, found))
    }

    /// The files under `path` in a commit, or `None` if it has none. Nothing is fetched.
    pub(super) fn files_at(directory: &std::path::Path, source: &str, path: &str) -> Result<Option<BTreeMap<String, Vec<u8>>>> {
        let place = Place { tracker: "folder".into(), directory: directory.to_owned(), data: PathBuf::new() };
        let git = Self::open(&Map::new(), &place)?;
        let found = git.run(&["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{source}^{{commit}}")], &[], LOCAL)?;
        if !found.success {
            return Err(Error::Denied(format!(
                "there is no branch or commit {source:?} here. trk fetches nothing by itself, so it may be missing only on this computer"
            )));
        }
        let commit = found.text();
        let names = git.must(&["ls-tree", "-r", "-z", "--name-only", "--full-tree", &commit, "--", path], &[])?;
        let names: Vec<_> = String::from_utf8_lossy(&names.stdout).split('\0').filter(|name| !name.is_empty()).map(str::to_owned).collect();
        let contents = git.objects(&names.iter().map(|name| format!("{commit}:{name}")).collect::<Vec<_>>())?;
        let files: BTreeMap<_, _> =
            names.iter().zip(contents).filter_map(|(name, content)| Some((name.strip_prefix(path)?.trim_start_matches('/').to_owned(), content?))).collect();
        Ok((!files.is_empty()).then_some(files))
    }

    /// The directory that all worktrees of the clone share. Reading the local copy needs nothing else of the repository, so in the usual
    /// clone it starts no process at all (BU-50).
    fn common(&self) -> Result<PathBuf> {
        let usual = self.directory.join(".git");
        if usual.join("HEAD").is_file() && usual.join("objects").is_dir() && usual.join("refs").is_dir() {
            return usual.canonicalize().map_err(|e| Error::Denied(format!("{}: {e}", usual.display())));
        }
        let common = self.run(&["rev-parse", "--path-format=absolute", "--git-common-dir"], &[], LOCAL)?;
        if !common.success {
            return Err(Error::Denied(format!("{} is not in a git repository", self.directory.display())));
        }
        let common = PathBuf::from(common.text());
        // Git before 2.31 does not know --path-format and prints it back as if it were a path.
        if !common.is_absolute() || !common.is_dir() {
            return Err(Error::Denied("trk needs git 2.31 or newer".into()));
        }
        Ok(common)
    }

    /// Whether the clone's own configuration names this remote for certain. It can also come from another file, so git is asked otherwise.
    fn has_section(&self, remote: &str) -> bool {
        let section = format!("[remote \"{remote}\"]");
        plain(remote) && fs::read_to_string(self.common.join("config")).is_ok_and(|config| config.lines().any(|line| line.trim() == section))
    }

    fn remote(&self) -> Result<Option<&String>> {
        if self.remote.get().is_none() && self.has_section(self.wanted.as_deref().unwrap_or("origin")) {
            let _ = self.remote.set(Some(self.wanted.clone().unwrap_or_else(|| "origin".into())));
        }
        if self.remote.get().is_none() {
            // A failure must not look like a repository without a remote, whose branch would then be written here only.
            let remotes = self.must(&["remote"], &[])?.text();
            let has = |name: &str| remotes.lines().any(|remote| remote == name);
            let found = match &self.wanted {
                Some(name) if !has(name) => {
                    return Err(Error::Denied(format!("this repository has no remote {name:?}. Add the tracker repository with git remote add, then retry")));
                }
                Some(name) => Some(name.clone()),
                None => has("origin").then(|| "origin".to_owned()),
            };
            let _ = self.remote.set(found);
        }
        Ok(self.remote.get().expect("set above").as_ref())
    }

    fn reference(&self) -> String {
        format!("refs/heads/{}", self.branch)
    }

    /// Where the newest known state is kept in this clone. Without a remote, that is the branch itself.
    fn known(&self) -> Result<String> {
        Ok(if self.remote()?.is_some() { format!("{}/known", self.refs) } else { self.reference() })
    }

    /// Runs git until it ends or has been silent for `limit`.
    fn run(&self, arguments: &[&str], input: &[u8], limit: Duration) -> Result<Output> {
        let failed = |error: std::io::Error| Error::Denied(format!("cannot run git: {error}"));
        let mut child = Process::new(crate::project::git())
            // The project's hooks check code, and they would run on every claim.
            .args(["-c", "core.hooksPath=/dev/null", "-C"])
            .arg(&self.directory)
            .args(arguments)
            .env("LC_ALL", "C")
            .env("GIT_TERMINAL_PROMPT", "0")
            // Set when trk is started from a git hook, and they would point git to another place.
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // A group of its own, so that ssh and git's other helpers can be stopped together with it.
            .process_group(0)
            .spawn()
            .map_err(failed)?;
        let reading = Reading::of(&child, arguments);
        let (mut stdin, input) = (child.stdin.take().expect("piped"), input.to_vec());
        // In the background, because git may write before it has read everything.
        thread::spawn(move || {
            let _ = stdin.write_all(&input);
        });
        let (stdout, stderr) = (receive(child.stdout.take().expect("piped")), receive(child.stderr.take().expect("piped")));
        let streams = [&stdout, &stderr];
        let look = |stream: &Arc<Mutex<Received>>| {
            let received = stream.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            (received.last.elapsed(), received.ended)
        };
        let mut pause = Duration::from_micros(500);
        let (status, timed_out) = loop {
            if let Some(status) = child.try_wait().map_err(failed)? {
                break (status, false);
            }
            if streams.iter().all(|stream| look(stream).0 > limit) {
                stop(child.id());
                let _ = child.kill();
                break (child.wait().map_err(failed)?, true);
            }
            thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(20));
        };
        drop(reading);
        // Everything git wrote is already in the pipes, so this ends at once unless a helper keeps one open.
        while streams.iter().any(|stream| matches!(look(stream), (quiet, false) if quiet < Duration::from_secs(1))) {
            thread::sleep(Duration::from_millis(1));
        }
        let take = |stream: &Arc<Mutex<Received>>| std::mem::take(&mut stream.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).bytes);
        Ok(Output { success: status.success() && !timed_out, stdout: take(&stdout), stderr: String::from_utf8_lossy(&take(&stderr)).into_owned(), timed_out })
    }

    /// For steps on this machine that only fail when something is broken.
    fn must(&self, arguments: &[&str], input: &[u8]) -> Result<Output> {
        let output = self.run(arguments, input, LOCAL)?;
        if output.success { Ok(output) } else { Err(Error::Denied(format!("git {}: {}", arguments[0], output.reason()))) }
    }

    /// One process per clone and tracker at a time. The system releases the lock when its holder dies.
    fn lock(&self) -> Result<File> {
        let failed = |error: std::io::Error| Error::Denied(format!("{}: {error}", self.area.display()));
        fs::create_dir_all(&self.area).map_err(failed)?;
        let file = File::options().create(true).truncate(false).write(true).open(self.area.join("lock")).map_err(failed)?;
        let start = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(fs::TryLockError::Error(error)) => return Err(failed(error)),
                Err(fs::TryLockError::WouldBlock) if start.elapsed() > LOCK => {
                    return Err(Error::Unreachable("another trk command in this clone does not finish".into()));
                }
                Err(fs::TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(5)),
            }
        }
        self.remove_abandoned_locks();
        Ok(file)
    }

    /// Git leaves its lock files behind when it is killed, and then refuses to change the reference. Only our own references are touched, and git holds such a file for milliseconds.
    fn remove_abandoned_locks(&self) {
        let Some(common) = self.area.parent().and_then(|p| p.parent()) else { return };
        for entry in fs::read_dir(common.join(&self.refs)).into_iter().flatten().flatten() {
            let old = || SystemTime::now().duration_since(entry.metadata().ok()?.modified().ok()?).ok();
            if entry.path().extension().is_some_and(|e| e == "lock") && old().is_some_and(|age| age > LOCAL) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    /// Gets the newest state from the remote and returns its commit.
    fn fetch(&self) -> Result<String> {
        let missing = || Error::Denied(format!("there is no tracker on branch \"{}\". {MISSING}", self.branch));
        if let Some(remote) = self.remote()? {
            let refspec = format!("+{}:{}", self.reference(), self.known()?);
            let arguments = [
                "fetch",
                // Shows that a long download is still moving.
                "--progress",
                "--no-tags",
                "--no-prune",
                "--no-write-fetch-head",
                "--no-auto-maintenance",
                "--no-recurse-submodules",
                "--refmap=",
                remote,
                &refspec,
            ];
            let mut output = self.run(&arguments, &[], self.network)?;
            for _ in 0..5 {
                // The git of a killed command can still be finishing and move our reference at the same moment.
                if output.success || !(output.stderr.contains("cannot lock ref") && output.stderr.contains(&self.known()?)) {
                    break;
                }
                thread::sleep(Duration::from_millis(200));
                output = self.run(&arguments, &[], self.network)?;
            }
            if !output.success {
                return Err(if output.stderr.contains("couldn't find remote ref") { missing() } else { connection_error(&output) });
            }
        }
        *self.pushed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
        if let Some(tip) = self.loose(&self.known()?) {
            return Ok(tip);
        }
        let tip = self.run(&["rev-parse", "--verify", "--quiet", &format!("{}^{{commit}}", self.known()?)], &[], LOCAL)?;
        if tip.success { Ok(tip.text()) } else { Err(missing()) }
    }

    /// Protects a code branch that was configured by mistake.
    fn hash(commit: &str) -> bool {
        matches!(commit.len(), 40 | 64) && commit.bytes().all(|b| b.is_ascii_hexdigit())
    }

    /// Notes that this commit holds a tracker. Without the file, the next write asks git again.
    fn remember(&self, commit: &str) {
        let next = self.area.join(format!("{CHECKED}-{}", uuid::Uuid::new_v4().simple()));
        if fs::write(&next, commit).and_then(|()| fs::rename(&next, self.area.join(CHECKED))).is_err() {
            let _ = fs::remove_file(&next);
        }
    }

    /// The last state that this process has fetched or pushed.
    fn newest(&self) -> Result<String> {
        let pushed = self.pushed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        pushed.map_or_else(|| self.known(), Ok)
    }

    /// What a reference points to, if it has a file of its own. Git may also keep it elsewhere, so None says nothing.
    fn loose(&self, reference: &str) -> Option<String> {
        let content = fs::read_to_string(self.common.join(reference)).ok()?;
        Some(content.trim_end().to_owned()).filter(|commit| Self::hash(commit))
    }

    /// The commit selector prevents a tree with the same settings path from becoming a base (GB-07).
    fn tracker_base(&self, commit: &str) -> Result<bool> {
        if !Self::hash(commit) {
            return Ok(false);
        }
        // A commit never changes, so one look is enough. Our own reference proves nothing: it follows the branch, whatever that holds (GB-07).
        if fs::read_to_string(self.area.join(CHECKED)).is_ok_and(|checked| checked == commit) {
            return Ok(true);
        }
        let path = format!("{commit}^{{commit}}:{}", files("tracker").1);
        if self.run(&["cat-file", "-e", &path], &[], LOCAL)?.success {
            self.remember(commit);
            return Ok(true);
        }
        // Only a missing commit permits refreshing and retrying. A code branch must refuse the write.
        if self.has(commit)? {
            return Err(self.no_tracker());
        }
        Ok(false)
    }

    fn no_tracker(&self) -> Error {
        Error::Denied(format!(
            "branch \"{}\" holds no tracker. Check the tracker's settings. If they are right, somebody has overwritten the branch, and a person has to undo that with git",
            self.branch
        ))
    }

    /// Tells whether this clone has the commit. Other text, such as a revision of another backend, is simply unknown.
    fn has(&self, commit: &str) -> Result<bool> {
        Ok(Self::hash(commit) && self.run(&["cat-file", "-e", &format!("{commit}^{{commit}}")], &[], LOCAL)?.success)
    }

    /// ST-11. Manual commits can have no receipt and a prior compaction can have hundreds. Count distinct complete lines in the body.
    fn recent_receipts(&self, tip: &str) -> Result<String> {
        let mut ids = BTreeSet::new();
        let mut kept = String::new();
        let mut skip = 0;
        loop {
            let messages = self
                .must(
                    &["log", &format!("-{REMEMBERED_COMMANDS}"), &format!("--skip={skip}"), &format!("--grep=^{TRAILER}."), "--format=%b%x00", tip, "--"],
                    &[],
                )?
                .text();
            for body in messages.split('\0') {
                for id in body.lines().filter_map(|line| line.strip_prefix(TRAILER)).filter(|id| !id.is_empty()) {
                    if ids.insert(id.to_owned()) {
                        kept.push_str(TRAILER);
                        kept.push_str(id);
                        kept.push('\n');
                        if ids.len() == REMEMBERED_COMMANDS {
                            return Ok(kept);
                        }
                    }
                }
            }
            if messages.matches('\0').count() < REMEMBERED_COMMANDS {
                return Ok(kept);
            }
            skip += REMEMBERED_COMMANDS;
        }
    }

    /// Limit candidates with grep, then match whole receipt lines in the body. A subject or a longer ID is not a receipt.
    fn find_at(&self, command_id: &str, tip: &str) -> Result<Option<Revision>> {
        let line = format!("{TRAILER}{command_id}");
        let log = self.must(&["log", "--format=%H%x00%b%x00", "--fixed-strings", &format!("--grep={line}"), tip, "--"], &[])?.text();
        let mut fields = log.split_terminator('\0');
        while let (Some(hash), Some(body)) = (fields.next(), fields.next()) {
            if body.lines().any(|entry| entry == line) {
                return Ok(Some(Revision(hash.trim().into())));
            }
        }
        Ok(None)
    }

    /// Reads objects by name, such as `<commit>:<file>` or a hash. Those that do not exist are `None`.
    fn objects(&self, names: &[String]) -> Result<Vec<Option<Vec<u8>>>> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let wanted: String = names.iter().map(|name| format!("{name}\n")).collect();
        let output = self.must(&["cat-file", "--batch"], wanted.as_bytes())?;
        let damaged = |name: &str| Error::Denied(format!("{name} on branch \"{}\" cannot be read", self.branch));
        let mut rest = output.stdout.as_slice();
        let mut found = Vec::with_capacity(names.len());
        for name in names {
            // Each object is "<hash> blob <size>\n<content>\n", and a missing one "<name> missing\n".
            let end = rest.iter().position(|b| *b == b'\n').ok_or_else(|| damaged(name))?;
            let header = String::from_utf8_lossy(&rest[..end]).into_owned();
            rest = &rest[end + 1..];
            if header.ends_with(" missing") {
                found.push(None);
                continue;
            }
            let size: usize = header.rsplit(' ').next().and_then(|size| size.parse().ok()).ok_or_else(|| damaged(name))?;
            found.push(Some(rest.get(..size).ok_or_else(|| damaged(name))?.to_vec()));
            rest = rest.get(size + 1..).unwrap_or_default();
        }
        Ok(found)
    }

    /// Records as they are in a commit.
    fn read(&self, records: &[(String, String)]) -> Result<Vec<Change>> {
        let files = records.iter().flat_map(|(commit, path)| {
            let (text, rest) = files(path);
            [text.map_or_else(|| NO_OBJECT.into(), |file| format!("{commit}:{file}")), format!("{commit}:{rest}")]
        });
        let objects = self.objects(&files.collect::<Vec<_>>())?;
        Ok(records.iter().zip(objects.chunks(2)).map(|((_, path), files)| Change { path: path.clone(), record: record(&files[0], &files[1]) }).collect())
    }

    /// Builds a commit in this clone only. `base` is `None` for the first one.
    fn build(&self, base: Option<&str>, changes: &[Change], command: &Command) -> Result<String> {
        for change in changes {
            check_path(&change.path)?;
        }
        let who = self.run(&["var", "GIT_COMMITTER_IDENT"], &[], LOCAL)?;
        if !who.success {
            return Err(Error::Denied("git does not know who you are. Set user.name and user.email with git config".into()));
        }
        // A name of its own: git of a killed command may still be running and must not get in the way. It is removed again below.
        let next = format!("{}/next-{}", self.refs, uuid::Uuid::new_v4().simple());
        let message = format!("{}\n\n{TRAILER}{}\n", command.summary.lines().next().unwrap_or_default(), command.id);
        let mut stream = format!("commit {next}\nmark :1\ncommitter {}\ndata {}\n{message}\n", who.text(), message.len()).into_bytes();
        if let Some(base) = base {
            stream.extend(format!("from {base}\n").bytes());
        }
        for change in changes {
            let (text, rest) = files(&change.path);
            for (file, content) in [text, Some(rest)].into_iter().zip(contents(change)?).filter_map(|(file, content)| Some((file?, content))) {
                match content {
                    None => stream.extend(format!("D {file}\n").bytes()),
                    Some(content) => stream.extend(format!("M 100644 inline {file}\ndata {}\n{content}\n", content.len()).bytes()),
                }
            }
        }
        let nothing = "0".repeat(base.map_or(40, str::len));
        stream.extend(format!("\nget-mark :1\nreset {next}\nfrom {nothing}\n\n").bytes());
        Ok(self.must(&["fast-import", "--quiet", "--force", "--date-format=raw"], &stream)?.text())
    }

    /// In a shallow clone, the saved file would lack the beginning, and recent command IDs could be missing.
    fn check_complete(&self, tip: &str) -> Result<()> {
        let Some(common) = self.area.parent().and_then(|p| p.parent()) else { return Ok(()) };
        let Ok(cut) = fs::read_to_string(common.join("shallow")) else { return Ok(()) };
        let commits = self.must(&["rev-list", tip], &[])?.text();
        let commits: std::collections::HashSet<_> = commits.lines().collect();
        if cut.lines().any(|commit| commits.contains(commit)) {
            return Err(Error::Denied("this clone does not have the whole history of the tracker. Compact it from a full clone".into()));
        }
        Ok(())
    }

    /// Moves the marked old state into a file. There can also be one from an interrupted compaction.
    fn save_replaced(&self) -> Result<Option<PathBuf>> {
        let saved = format!("{}/saved", self.refs);
        let old = self.run(&["rev-parse", "--verify", "--quiet", &saved], &[], LOCAL)?;
        if !old.success {
            return Ok(None);
        }
        let bundle = self.area.join(format!("before-{}.bundle", &old.text()[..12]));
        self.must(&["bundle", "create", "--progress", &bundle.to_string_lossy(), &saved], &[])?;
        self.must(&["update-ref", "-d", &saved], &[])?;
        Ok(Some(bundle))
    }

    /// Each content has a commit without a parent and a reference of its own beside the branch, here and on the remote. A fetch or an ordinary clone
    /// of the branch does not bring it, and it is not lost when the branch is compacted.
    fn file_reference(&self, name: &str) -> String {
        format!("refs/trk-files/{}/{name}", self.branch)
    }

    /// The contents that the shared storage has.
    fn shared_files(&self) -> Result<BTreeSet<String>> {
        let pattern = self.file_reference("*");
        let output = match self.remote()? {
            Some(remote) => self.run(&["ls-remote", "--refs", remote, &pattern], &[], self.network)?,
            None => self.must(&["for-each-ref", "--format=%(objectname) %(refname)", pattern.trim_end_matches('*')], &[])?,
        };
        if !output.success {
            return Err(connection_error(&output));
        }
        Ok(output.text().lines().filter_map(|line| line.rsplit_once('/')).map(|(_, name)| name.to_owned()).collect())
    }

    /// Changes several references on the remote in one push, or none.
    fn push_files(&self, specs: &[String]) -> Result<()> {
        let (Some(remote), false) = (self.remote()?, specs.is_empty()) else { return Ok(()) };
        let mut arguments = vec!["push", "--porcelain", "--progress", "--no-verify", "--no-follow-tags", "--recurse-submodules=no", "--atomic", remote];
        arguments.extend(specs.iter().map(String::as_str));
        let output = self.run(&arguments, &[], self.network)?;
        if output.success { Ok(()) } else { Err(connection_error(&output)) }
    }

    /// Makes `new` the shared state if it still is `old`. An empty `old` means that there must be none.
    fn publish(&self, old: &str, new: &str) -> Result<Outcome> {
        let accepted = Outcome::Accepted(Revision(new.to_owned()));
        let Some(remote) = self.remote()? else {
            let zero = "0".repeat(new.len());
            // A cleanup in this clone can have removed what was offered. It comes back together with the change that names it, or not at all.
            let mut input = format!("update {} {new} {}\n", self.reference(), if old.is_empty() { &zero } else { old });
            for spec in self.offered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).iter() {
                input += &match spec.split_once(':') {
                    Some(("", gone)) => format!("delete {gone}\n"),
                    Some((commit, reference)) => format!("update {reference} {commit}\n"),
                    None => continue,
                };
            }
            let output = self.run(&["update-ref", "--stdin"], input.as_bytes(), LOCAL)?;
            if output.success {
                self.offered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
            }
            return Ok(if output.success { accepted } else { Outcome::Stale });
        };
        let (lease, branch) = (format!("--force-with-lease={}:{old}", self.reference()), format!("{new}:{}", self.reference()));
        let mut arguments = vec!["push", "--porcelain", "--progress", "--no-verify", "--no-follow-tags", "--recurse-submodules=no", &lease];
        let offered = self.offered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        // The branch must never name a content that has not arrived.
        arguments.extend((!offered.is_empty()).then_some("--atomic"));
        arguments.extend([remote.as_str(), &branch]);
        arguments.extend(offered.iter().map(String::as_str));
        let output = self.run(&arguments, &[], self.network)?;
        // The report has one line per branch: a flag, the names and a summary, separated by tabs.
        let report = output.text();
        let line = report.lines().find(|line| line.split('\t').nth(1).is_some_and(|names| names.ends_with(&self.reference())));
        match line {
            Some(line) if !line.starts_with('!') && output.success => {
                *self.pushed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(new.to_owned());
                self.offered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
                Ok(accepted)
            }
            // The first is git's own comparison, the others come from a server where somebody was faster by a moment.
            Some(line)
                if ["[rejected]", "cannot lock ref", "failed to update ref", "incorrect old value", "reference already exists"]
                    .iter()
                    .any(|sign| line.contains(sign)) =>
            {
                Ok(Outcome::Stale)
            }
            // With files in the same push only the host's messages tell which reference it was. Two clones can bring the same content at once.
            Some(line)
                if line.contains("atomic")
                    && ["but expected", "reference already exists", "incorrect old value", "File exists"].iter().any(|sign| output.stderr.contains(sign)) =>
            {
                Ok(Outcome::Stale)
            }
            // Without a report from the host nobody knows whether it has stored the change.
            Some(line) if line.starts_with('!') && !line.contains("[remote failure]") => Err(Error::Denied(format!(
                "the git host refused the change to branch \"{}\": {}",
                self.branch,
                [line.rsplit('\t').next().unwrap_or_default().to_owned(), output.reason()].join(" ")
            ))),
            None if refused(&output) => Err(Error::Denied(output.reason())),
            None if NOT_CONNECTED.iter().any(|sign| output.stderr.contains(sign)) => Err(Error::Unreachable(output.reason())),
            _ => Ok(Outcome::Unknown),
        }
    }
}

/// The same repository is often read over https and written over ssh.
fn same_place(a: &str, b: &str) -> bool {
    super::plain(a) == super::plain(b)
}

impl Backend for Git {
    fn place(&self) -> Result<String> {
        Ok(match self.remote()? {
            // The name of a remote can be given to another repository at any time.
            Some(remote) => format!("{}, branch {}", self.only_address(remote)?, self.branch),
            None => format!("{}, branch {}", self.common.display(), self.branch),
        })
    }

    fn notice(&self) -> Option<String> {
        let target = match self.remote().ok()? {
            Some(remote) => format!("{remote}/{}", self.branch),
            None => format!("local branch {} (no origin)", self.branch),
        };
        Some(format!(
            "Tracker on {target}. Anyone with read access to the tracker repository can see issues, notes and comments. Anyone who can push can change them. Names are unverified."
        ))
    }

    fn create(&self, records: &[Change], command: &Command) -> Result<Revision> {
        let _lock = self.lock()?;
        let exists = || Error::Denied(format!("the branch \"{}\" already exists", self.branch));
        let taken = match self.remote()? {
            Some(remote) => {
                self.only_address(remote)?;
                let output = self.run(&["ls-remote", remote, &self.reference()], &[], self.network)?;
                if !output.success {
                    return Err(connection_error(&output));
                }
                !output.stdout.is_empty()
            }
            None => self.run(&["show-ref", "--verify", "--quiet", &self.reference()], &[], LOCAL)?.success,
        };
        if taken {
            return Err(exists());
        }
        let commit = self.build(None, records, command)?;
        match self.publish("", &commit)? {
            Outcome::Accepted(revision) => Ok(revision),
            Outcome::Stale => Err(exists()),
            Outcome::Unknown => Err(Error::Unreachable("the connection broke while creating the tracker. Check whether it exists before trying again".into())),
        }
    }

    fn sync(&self, since: Option<&Revision>) -> Result<Delta> {
        let _lock = self.lock()?;
        let tip = self.fetch()?;
        // GB-01. The fetch still observes concurrent changes. Equal commits have identical tracker records.
        if since.is_some_and(|base| base.0 == tip) {
            return Ok(Delta { revision: Revision(tip), complete: false, changes: Vec::new() });
        }
        let known = match since {
            Some(since) if self.has(&since.0)? && self.run(&["merge-base", "--is-ancestor", &since.0, &tip], &[], LOCAL)?.success => Some(&since.0),
            _ => None,
        };
        let changed: BTreeSet<String> = match known {
            Some(since) => {
                let output = self.must(&["diff-tree", "-r", "-z", "--name-only", "--no-renames", since, &tip], &[])?;
                String::from_utf8_lossy(&output.stdout).split('\0').filter_map(record_path).collect()
            }
            None => {
                let output = self.must(&["ls-tree", "-r", "-z", "--full-tree", "--name-only", &tip], &[])?;
                String::from_utf8_lossy(&output.stdout).split('\0').filter_map(record_path).collect()
            }
        };
        let changes = self.read(&changed.into_iter().map(|path| (tip.clone(), path)).collect::<Vec<_>>())?;
        let settings = changes.iter().find(|change| change.path == "tracker").map(|change| change.record.is_some());
        if !settings.unwrap_or(known.is_some()) {
            return Err(self.no_tracker());
        }
        Ok(Delta { revision: Revision(tip), complete: known.is_none(), changes })
    }

    fn commit(&self, base: &Revision, changes: &[Change], command: &Command) -> Result<Outcome> {
        let _lock = self.lock()?;
        if !self.tracker_base(&base.0)? {
            return Ok(Outcome::Stale);
        }
        let commit = match self.build(Some(&base.0), changes, command) {
            // Git may have removed a commit that no reference held any more. The next synchronization brings it back.
            Err(_) if !self.has(&base.0)? => return Ok(Outcome::Stale),
            built => built?,
        };
        let outcome = self.publish(&base.0, &commit)?;
        if matches!(outcome, Outcome::Accepted(_)) {
            self.remember(&commit);
        }
        Ok(outcome)
    }

    fn find(&self, command_id: &str) -> Result<Option<Revision>> {
        let _lock = self.lock()?;
        self.find_at(command_id, &self.fetch()?)
    }

    fn lookup(&self, command_id: &str, since: Option<&Revision>, at: &Revision) -> Result<Lookup> {
        let _lock = self.lock()?;
        if !self.has(&at.0)? {
            return Ok(Lookup::Uncertain);
        }
        if self.find_at(command_id, &at.0)?.is_some() {
            return Ok(Lookup::Stored { refresh: false });
        }
        // After compaction the absence of a retained trailer alone says nothing about the discarded history.
        if let Some(base) = since
            && (base == at || self.has(&base.0)? && self.run(&["merge-base", "--is-ancestor", &base.0, &at.0], &[], LOCAL)?.success)
        {
            return Ok(Lookup::Absent);
        }
        Ok(Lookup::Uncertain)
    }

    fn earlier(&self, path: &str) -> Result<Vec<Value>> {
        check_path(path)?;
        let (text, rest) = files(path);
        // Merges count too: people resolve conflicts in them.
        let known = self.newest()?;
        let arguments: Vec<_> = ["log", "-50", "-m", "--format=%H", &known, "--", &rest].into_iter().chain(text.as_deref()).collect();
        let commits = self.must(&arguments, &[])?.text();
        let mut commits: Vec<_> = commits.lines().filter(|line| !line.is_empty()).map(|commit| (commit.to_owned(), path.to_owned())).collect();
        commits.dedup();
        let versions = self.read(&commits)?;
        // RP-09. Skip the deletion itself. Stop at an earlier absence so a re-created path never borrows a different lifetime's version.
        let history = versions.into_iter().map(|version| version.record).skip_while(Option::is_none);
        Ok(history.map_while(|r| r).filter(Value::is_object).collect())
    }

    fn removed(&self) -> Result<BTreeMap<String, Value>> {
        // RP-09. Markdown and JSON can disappear in separate commits, or be replaced by one whole record.
        // Look up both files at the same parent revision. Joining independent last deletions can invent a version.
        let log =
            self.must(&["log", "-m", "--topo-order", "--format=parents:%P", "--name-only", "--no-renames", "--diff-filter=D", &self.newest()?], &[])?.text();
        let mut parents = "";
        let mut seen = BTreeSet::new();
        let mut candidates = Vec::new();
        for line in log.lines() {
            if let Some(ids) = line.strip_prefix("parents:") {
                parents = ids;
            } else if let Some(path) = record_path(line) {
                for commit in parents.split_ascii_whitespace() {
                    if seen.insert((commit, path.clone())) {
                        candidates.push((commit.to_owned(), path.clone()));
                    }
                }
            }
        }
        let mut last = BTreeMap::new();
        for Change { path, record } in self.read(&candidates)? {
            // Even unreadable bytes prove that a record existed. Skipping them would choose a previous deletion's parent.
            if let Some(record) = record {
                last.entry(path).or_insert(record);
            }
        }
        Ok(last)
    }

    fn put_files(&self, files: &[(String, Vec<u8>)], now: bool) -> Result<()> {
        check_files(files.iter().map(|(name, _)| name))?;
        if files.is_empty() {
            return Ok(());
        }
        let _lock = self.lock()?;
        // One content under two names is one content. Twice in the stream, the second commit would get the first as its parent.
        let files: BTreeMap<_, _> = files.iter().map(|(name, content)| (name, content)).collect();
        let mut stream = Vec::new();
        for (n, (name, content)) in files.iter().enumerate() {
            // Always the same commit for the same content, so that whoever brings it a second time changes nothing.
            let reference = self.file_reference(name);
            stream.extend(
                format!("commit {reference}\nmark :{}\ncommitter trk <> 0 +0000\ndata 0\nM 100644 inline content\ndata {}\n", n + 1, content.len()).bytes(),
            );
            stream.extend(*content);
            stream.extend(format!("\n\nget-mark :{}\n", n + 1).bytes());
        }
        let commits = self.must(&["fast-import", "--quiet", "--force", "--date-format=raw"], &stream)?.text();
        // By its commit, because a cleanup in this clone can remove the reference before the push.
        let specs: Vec<_> = commits.lines().zip(files.keys()).map(|(commit, name)| format!("{commit}:{}", self.file_reference(name))).collect();
        if specs.len() != files.len() {
            return Err(Error::Denied("git fast-import did not name what it has stored".into()));
        }
        if now {
            return self.push_files(&specs);
        }
        self.offered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(specs);
        Ok(())
    }

    fn get_files(&self, names: &[String]) -> Result<Vec<Option<Vec<u8>>>> {
        check_files(names)?;
        let objects: Vec<_> = names.iter().map(|name| format!("{}:content", self.file_reference(name))).collect();
        let found = self.objects(&objects)?;
        let absent: Vec<_> = names.iter().zip(&found).filter(|(_, content)| content.is_none()).map(|(name, _)| name.clone()).collect();
        let Some(remote) = self.remote()?.filter(|_| !absent.is_empty()) else { return Ok(found) };
        let _lock = self.lock()?;
        let fetch = |names: &[String]| {
            let specs = names.iter().map(|name| self.file_reference(name)).map(|r| format!("+{r}:{r}")).collect::<Vec<_>>();
            let mut arguments =
                vec!["fetch", "--progress", "--no-tags", "--no-prune", "--no-write-fetch-head", "--no-auto-maintenance", "--no-recurse-submodules"];
            arguments.extend(["--refmap=", remote]);
            arguments.extend(specs.iter().map(String::as_str));
            self.run(&arguments, &[], self.network)
        };
        let mut output = fetch(&absent)?;
        if output.stderr.contains("couldn't find remote ref") {
            // One that is missing must not hold up the others.
            let shared = self.shared_files()?;
            let there: Vec<_> = absent.into_iter().filter(|name| shared.contains(name)).collect();
            if there.is_empty() {
                return Ok(found);
            }
            output = fetch(&there)?;
        }
        if output.success { self.objects(&objects) } else { Err(connection_error(&output)) }
    }

    fn missing_files(&self, names: &BTreeSet<String>) -> Result<BTreeSet<String>> {
        check_files(names)?;
        Ok(if names.is_empty() { BTreeSet::new() } else { names - &self.shared_files()? })
    }

    fn keep_files(&self, base: &Revision, names: &BTreeSet<String>) -> Result<Option<usize>> {
        let _lock = self.lock()?;
        let gone: Vec<_> = (&self.shared_files()? - names).into_iter().map(|name| self.file_reference(&name)).collect();
        if gone.is_empty() {
            return Ok(Some(0));
        }
        if !self.tracker_base(&base.0)? {
            return Ok(None);
        }
        // A commit of its own, so that the push fails if somebody has named one of them since `base`.
        let command = Command { id: uuid::Uuid::new_v4().to_string(), summary: format!("remove {} unused files", gone.len()) };
        let commit = self.build(Some(&base.0), &[], &command)?;
        self.offered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).extend(gone.iter().map(|r| format!(":{r}")));
        let outcome = self.publish(&base.0, &commit);
        self.offered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clear();
        match outcome? {
            Outcome::Accepted(_) => {
                self.remember(&commit);
                let input: String = gone.iter().map(|r| format!("delete {r}\n")).collect();
                self.must(&["update-ref", "--stdin"], input.as_bytes())?;
                Ok(Some(gone.len()))
            }
            Outcome::Stale => Ok(None),
            Outcome::Unknown => Err(Error::Unreachable("the connection broke. Trying again is safe".into())),
        }
    }

    fn compact(&self) -> Result<Option<String>> {
        self.compact_checked(&|_| Ok(()))
    }

    fn compact_checked(&self, check: &dyn Fn(Value) -> Result<()>) -> Result<Option<String>> {
        let _lock = self.lock()?;
        self.save_replaced()?;
        // Nothing slow may happen between reading the branch and replacing it, or busy writers always win. So the old state is only marked here and saved later.
        for _ in 0..20 {
            let tip = self.fetch()?;
            // The lease covers this tip alone. A competing writer can change the format before our next try (RP-07).
            let settings = self.run(&["cat-file", "blob", &format!("{tip}:{}", files("tracker").1)], &[], LOCAL)?;
            if !settings.success {
                return Err(self.no_tracker());
            }
            check(super::content(&settings.text()))?;
            self.check_complete(&tip)?;
            let count = self.must(&["rev-list", "--count", &tip], &[])?.text();
            if count == "1" {
                return Ok(None);
            }
            let message = format!("Compact {count} commits\n\n{}", self.recent_receipts(&tip)?);
            let new = self.must(&["commit-tree", "--no-gpg-sign", &format!("{tip}^{{tree}}"), "-F", "-"], message.as_bytes())?.text();
            self.must(&["update-ref", &format!("{}/saved", self.refs), &tip], &[])?;
            match self.publish(&tip, &new)? {
                Outcome::Accepted(_) => {
                    let bundle = self.save_replaced()?.unwrap_or_default();
                    return Ok(Some(format!("{count} commits replaced by one. The old branch is saved in {}", bundle.display())));
                }
                Outcome::Stale => {}
                Outcome::Unknown => return Err(Error::Unreachable("the connection broke. Trying again is safe".into())),
            }
        }
        Err(Error::Unreachable("others kept changing the tracker. Try again later".into()))
    }
}

/// Signs that git never reached the host, so nothing can be stored.
const NOT_CONNECTED: [&str; 7] =
    ["Could not resolve", "Connection refused", "Failed to connect", "Couldn't connect", "Network is unreachable", "No route to host", "ssh: connect to host"];

/// Signs that the host does not let this user in, which only a person can change.
const REFUSED: [&str; 11] = [
    "does not support --atomic",
    "Permission denied",
    "Permission to ",
    "Authentication failed",
    "could not read Username",
    "does not appear to be a git repository",
    "Repository not found",
    "repository not found",
    "returned error: 401",
    "returned error: 403",
    "Host key verification failed",
];

/// A name that git accepts for certain. About any other one git is asked.
fn plain(branch: &str) -> bool {
    branch.split('/').all(|part| !part.is_empty() && !part.starts_with('-') && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
}

fn refused(output: &Output) -> bool {
    REFUSED.iter().any(|sign| output.stderr.contains(sign))
}

fn connection_error(output: &Output) -> Error {
    if refused(output) { Error::Denied(output.reason()) } else { Error::Unreachable(output.reason()) }
}

/// No object has this name, and unlike a word it cannot be that of a branch.
const NO_OBJECT: &str = "0000000000000000000000000000000000000000";

/// The two files of a record: Markdown for people, and what that does not say. Only issues have the first one, so any other Markdown file is
/// somebody else's. Numbered records go into folders of 100, because git stores a changed folder again as a whole.
fn files(path: &str) -> (Option<String>, String) {
    let name = match path.rsplit_once('/').and_then(|(folder, name)| Some((folder, name.parse::<u64>().ok()?))) {
        Some((folder, number)) => format!("{folder}/{:04}/{number}", number / 100),
        None => path.to_owned(),
    };
    (path.starts_with("issues/").then(|| format!("{name}.md")), format!("{name}.json"))
}

/// The reverse of [`files`]. Files that are no records are ignored.
fn record_path(file: &str) -> Option<String> {
    let (name, _) = file.rsplit_once('.')?;
    let path = match name.split('/').collect::<Vec<_>>().as_slice() {
        // The local copy cannot hold larger numbers.
        [folder, _, number] if number.parse::<i64>().is_ok() => format!("{folder}/{number}"),
        [_] => name.to_owned(),
        _ => return None,
    };
    check_path(&path).ok()?;
    let (text, rest) = files(&path);
    (rest == file || text.as_deref() == Some(file)).then_some(path)
}

/// What to write into the two files. `None` deletes one.
pub(super) fn contents(change: &Change) -> Result<[Option<String>; 2]> {
    let Some(record) = &change.record else { return Ok([None, None]) };
    let pretty = |value: &Value| serde_json::to_string_pretty(value).map(|text| text + "\n").map_err(|e| Error::Denied(e.to_string()));
    match document::write(record).filter(|_| change.path.starts_with("issues/")) {
        Some((text, rest)) => Ok([Some(text), Some(pretty(&Value::Object(rest))?)]),
        None => Ok([None, Some(pretty(record)?)]),
    }
}

/// The record that two files stand for. If one of them is damaged or missing, it is a text: half an issue must not pass for a whole one.
pub(super) fn record(text: &Option<Vec<u8>>, rest: &Option<Vec<u8>>) -> Option<Value> {
    // Whoever saved it in another encoding would lose letters if it was read anyway.
    if let Some(broken) = [text, rest].into_iter().flatten().find(|file| std::str::from_utf8(file).is_err()) {
        return Some(String::from_utf8_lossy(broken).into());
    }
    let [text, rest] = [text, rest].map(|file| file.as_ref().map(|file| String::from_utf8_lossy(file).into_owned()));
    match (&text, &rest) {
        (None, None) => None,
        (None, Some(whole)) => Some(super::content(whole)).map(|record| if record.get(document::MARK).is_some() { whole.as_str().into() } else { record }),
        (Some(text), rest) => {
            let rest = rest.as_ref().and_then(|rest| serde_json::from_str(rest).ok());
            Some(rest.and_then(|rest| document::join(text, rest)).unwrap_or_else(|| text.as_str().into()))
        }
    }
}

/// The process groups of each Git that only reads. A screen fetches in one thread while the editor stores in another.
static READING: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());

fn reading() -> MutexGuard<'static, BTreeSet<u32>> {
    READING.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Reading(u32);

impl Reading {
    /// A push is not among them: what is being stored is not to be broken off.
    fn of(child: &std::process::Child, arguments: &[&str]) -> Option<Self> {
        (arguments.first() != Some(&"push")).then(|| {
            reading().insert(child.id());
            Self(child.id())
        })
    }
}

impl Drop for Reading {
    fn drop(&mut self) {
        reading().remove(&self.0);
    }
}

pub(super) fn stop_reading() {
    std::mem::take(&mut *reading()).into_iter().for_each(stop);
}

/// The standard library can only stop the process itself, and git has helpers such as ssh.
fn stop(group: u32) {
    let _ = Process::new("kill").args(["-KILL", "--", &format!("-{group}")]).stderr(Stdio::null()).status();
}
