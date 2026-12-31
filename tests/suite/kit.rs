//! Throwaway stores and the small set of rules the storage tests need.

use serde_json::{Map, Value, json};
use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, Command as Process, Stdio},
    sync::{Mutex, OnceLock},
    time::Duration,
};
use trk::{
    rules::View,
    storage::{self, Backend, Change, Command, Delta, Error, Outcome, Place, Revision},
    tracker::{Copy, Decision, Failure, run},
};

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        let path = std::env::temp_dir().join(format!("trk-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn git(directory: &Path, arguments: &[&str]) -> String {
    let output = Process::new("git").arg("-C").arg(directory).args(arguments).output().unwrap();
    assert!(output.status.success(), "git {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

const NAME: &str = "user.name=Test";
const EMAIL: &str = "user.email=test@example.invalid";

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let (path, target) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

/// A remote with one code commit on `main` and a clone of it. Git makes both once, and every test copies them: about 500 tests start here, and
/// each took 20 processes before (measured on 2026-12-30).
fn original() -> &'static Path {
    static ORIGINAL: OnceLock<PathBuf> = OnceLock::new();
    ORIGINAL.get_or_init(|| {
        let place = Path::new(env!("CARGO_TARGET_TMPDIR")).join("original-2");
        if !place.exists() {
            let root = place.with_extension(uuid::Uuid::new_v4().to_string());
            let first = root.join("first");
            fs::create_dir_all(&first).unwrap();
            git(&first, &["init", "-q", "-b", "main"]);
            fs::write(first.join("code.txt"), "code\n").unwrap();
            git(&first, &["add", "code.txt"]);
            git(&first, &["-c", NAME, "-c", EMAIL, "commit", "-q", "--no-gpg-sign", "-m", "code"]);
            git(&root, &["clone", "-q", "--bare", "first", "remote.git"]);
            // Every push would start it, and no test lives long enough to need it.
            git(&root.join("remote.git"), &["config", "receive.autogc", "false"]);
            git(&root, &["clone", "-q", "--config", NAME, "--config", EMAIL, "remote.git", "clone"]);
            // Another process may have been faster, and its folder is as good.
            if fs::rename(&root, &place).is_err() {
                let _ = fs::remove_dir_all(&root);
            }
        }
        place
    })
}

/// The commit of `main`, loose or packed.
fn main_of(remote: &Path) -> String {
    let packed = || fs::read_to_string(remote.join("packed-refs")).unwrap_or_default();
    let packed = || packed().lines().find_map(|line| line.strip_suffix(" refs/heads/main").map(str::to_owned)).unwrap_or_default();
    fs::read_to_string(remote.join("refs/heads/main")).map_or_else(|_| packed(), |id| id.trim().to_owned())
}

/// The same remote for all, cloned once per machine.
pub fn clone(root: &Path, name: &str, options: &[&str]) -> PathBuf {
    cloned(root, name, options, !root.join("remote.git/refs/heads/tasks").exists())
}

/// A checkout for the program, which fetches the tracker by itself. So it can be a copy from before the tracker existed.
pub fn checkout(root: &Path, name: &str) -> PathBuf {
    cloned(root, name, &[], true)
}

fn cloned(root: &Path, name: &str, options: &[&str], copied: bool) -> PathBuf {
    let remote = root.join("remote.git");
    if !remote.exists() {
        copy_folder(&original().join("first"), &root.join("first"));
        copy_folder(&original().join("remote.git"), &remote);
    }
    let path = root.join(name);
    if !path.exists() {
        let url = format!("file://{}", remote.display());
        if copied && options.is_empty() && main_of(&remote) == main_of(&original().join("remote.git")) {
            copy_folder(&original().join("clone"), &path);
            git_config(&path, &url);
        } else {
            git(root, &[&["clone", "-q", "--config", NAME, "--config", EMAIL], options, &[&url, name]].concat());
        }
    }
    path
}

fn git_config(clone: &Path, url: &str) {
    let config = clone.join(".git/config");
    let text = fs::read_to_string(&config).unwrap();
    let lines = text.lines().map(|line| if line.trim_start().starts_with("url = ") { format!("\turl = {url}\n") } else { format!("{line}\n") });
    fs::write(&config, lines.collect::<String>()).unwrap();
}

pub struct Process_ {
    pub child: Child,
    pub address: String,
}

impl Drop for Process_ {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub fn serve(data: &Path, listen: &str) -> Process_ {
    let mut child = Process::new(env!("CARGO_BIN_EXE_trk")).args(["serve", "--listen", listen, "--data"]).arg(data).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let address = line.trim().rsplit(' ').next().unwrap_or_default().to_owned();
    assert!(address.starts_with("http://"), "server did not start: {line:?}");
    Process_ { child, address }
}

pub fn add_member(data: &Path, name: &str) -> String {
    let output = Process::new(env!("CARGO_BIN_EXE_trk")).args(["serve", "--add-member", name, "--data"]).arg(data).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().split_whitespace().last().unwrap().to_owned()
}

/// Several machines sharing one tracker.
pub struct Team {
    pub kind: &'static str,
    pub root: Folder,
    pub server: Mutex<Option<Process_>>,
    token: String,
}

impl Team {
    /// An existing tracker with an empty issue list.
    pub fn new(kind: &'static str) -> Self {
        let team = Self::empty(kind);
        team.open(0).create(&start(), &command("create")).unwrap();
        team
    }

    pub fn empty(kind: &'static str) -> Self {
        let root = Folder::new();
        let mut token = String::new();
        let mut server = None;
        if kind == "server" {
            token = add_member(&root.0.join("server"), "anna");
            server = Some(serve(&root.0.join("server"), "127.0.0.1:0"));
        }
        Self { kind, root, server: Mutex::new(server), token }
    }

    pub fn settings(&self, machine: usize) -> (Map<String, Value>, Place) {
        let root = &self.root.0;
        let (settings, directory) = match self.kind {
            "git" => (json!({"backend": "git", "branch": "tasks"}), clone(root, &format!("m{machine}"), &[])),
            "sqlite" => (json!({"backend": "sqlite", "key": "PAY"}), root.clone()),
            // There is only one checkout, and every process works in it.
            "git-folder" => {
                fs::create_dir_all(root.join("work/.git")).unwrap();
                (json!({"backend": "git-folder", "key": "PAY"}), root.join("work"))
            }
            "server" => {
                let address = &self.server.lock().unwrap().as_ref().unwrap().address.clone();
                (json!({"backend": "server", "url": format!("{address}/product"), "token": self.token, "timeout_seconds": 300}), root.clone())
            }
            _ => unreachable!(),
        };
        let place = Place { tracker: "product".into(), directory, data: root.join("data") };
        (settings.as_object().unwrap().clone(), place)
    }

    pub fn open(&self, machine: usize) -> Box<dyn Backend> {
        let (settings, place) = self.settings(machine);
        storage::open(&settings, &place).unwrap()
    }

    /// Contents that no record names are only removed after a while. Git decides by the revision and does not wait.
    pub fn age_files(&self) {
        let folder = match self.kind {
            "sqlite" => self.root.0.join("data/pay.db.files"),
            "git-folder" => self.root.0.join("work/.git/trk/pay.db.files"),
            "server" => self.root.0.join("server/product.db.files"),
            _ => return,
        };
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let file = fs::File::options().write(true).open(entry.path()).unwrap();
            file.set_modified(std::time::SystemTime::now() - Duration::from_secs(2 * 60 * 60)).unwrap();
        }
    }

    pub fn state(&self) -> Copy {
        let mut copy = Copy::in_memory();
        copy.sync(&*self.open(0)).unwrap();
        copy
    }
}

pub fn start() -> Vec<Change> {
    vec![Change::put("tracker", json!({"format": 2, "key": "PAY", "next": 1}))]
}

pub fn command(summary: &str) -> Command {
    Command { id: uuid::Uuid::new_v4().to_string(), summary: summary.into() }
}

/// Generous, because these tests check that nothing is lost, not how fast it is. A Mac busy with other builds needed over a minute (2026-12-27).
pub const LIMIT: Duration = Duration::from_secs(600);

/// Creates an issue with the next number. Repeating it with the same ID returns the existing one.
pub fn add_issue(backend: &dyn Backend, copy: &mut Copy, id: &str) -> Result<u64, Failure> {
    run(backend, copy, &command("new issue"), LIMIT, |copy| {
        for record in copy.open_issues()? {
            if record["id"] == id {
                return Ok(Decision::Nothing(record["number"].as_u64().unwrap()));
            }
        }
        let mut tracker = copy.record("tracker")?.unwrap();
        let number = tracker["next"].as_u64().unwrap();
        tracker["next"] = json!(number + 1);
        let issue = json!({"id": id, "number": number, "title": format!("Größe \"{id}\"\nzweite Zeile"), "holder": null});
        Ok(Decision::Change(vec![Change::put("tracker", tracker), Change::put(format!("issues/{number}"), issue)], number))
    })
}

/// Claims an issue. Returns whether `who` holds it afterwards.
pub fn claim(backend: &dyn Backend, copy: &mut Copy, number: u64, who: &str) -> Result<bool, Failure> {
    let path = format!("issues/{number}");
    run(backend, copy, &command("claim"), LIMIT, |copy| {
        let mut issue = copy.record(&path)?.unwrap();
        match issue["holder"].as_str() {
            Some(holder) => Ok(Decision::Nothing(holder == who)),
            None => {
                issue["holder"] = json!(who);
                Ok(Decision::Change(vec![Change::put(&path, issue)], true))
            }
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fault {
    Stale,
    Unreachable,
    Denied,
    /// The change is stored, but the reply does not arrive.
    ReplyLost,
    /// The connection breaks before the change is stored.
    RequestLost,
}

/// Any backend with failures on demand, one per commit, in the given order.
pub struct Faulty {
    pub inner: Box<dyn Backend>,
    pub faults: Mutex<Vec<Fault>>,
}

impl Backend for Faulty {
    fn create(&self, records: &[Change], command: &Command) -> storage::Result<Revision> {
        self.inner.create(records, command)
    }

    fn sync(&self, since: Option<&Revision>) -> storage::Result<Delta> {
        self.inner.sync(since)
    }

    fn commit(&self, base: &Revision, changes: &[Change], command: &Command) -> storage::Result<Outcome> {
        let fault = self.faults.lock().unwrap().pop();
        match fault {
            None => self.inner.commit(base, changes, command),
            Some(Fault::Stale) => Ok(Outcome::Stale),
            Some(Fault::Unreachable) => Err(Error::Unreachable("injected".into())),
            Some(Fault::Denied) => Err(Error::Denied("injected".into())),
            Some(Fault::RequestLost) => Ok(Outcome::Unknown),
            Some(Fault::ReplyLost) => self.inner.commit(base, changes, command).map(|_| Outcome::Unknown),
        }
    }

    fn find(&self, command_id: &str) -> storage::Result<Option<Revision>> {
        self.inner.find(command_id)
    }

    fn lookup(&self, id: &str, since: Option<&Revision>, at: &Revision) -> storage::Result<storage::Lookup> {
        self.inner.lookup(id, since, at)
    }

    fn compact(&self) -> storage::Result<Option<String>> {
        self.inner.compact()
    }
}

/// Any backend with an interruption: `then` runs once, after the first sync got its answer and before the caller sees it.
pub struct Interrupted<'a> {
    pub inner: Box<dyn Backend>,
    pub then: Mutex<Option<Box<dyn FnOnce() + Send + 'a>>>,
}

impl Backend for Interrupted<'_> {
    fn create(&self, records: &[Change], command: &Command) -> storage::Result<Revision> {
        self.inner.create(records, command)
    }

    fn sync(&self, since: Option<&Revision>) -> storage::Result<Delta> {
        let answer = self.inner.sync(since);
        if let Some(then) = self.then.lock().unwrap().take() {
            then();
        }
        answer
    }

    fn commit(&self, base: &Revision, changes: &[Change], command: &Command) -> storage::Result<Outcome> {
        self.inner.commit(base, changes, command)
    }

    fn find(&self, command_id: &str) -> storage::Result<Option<Revision>> {
        self.inner.find(command_id)
    }

    fn lookup(&self, id: &str, since: Option<&Revision>, at: &Revision) -> storage::Result<storage::Lookup> {
        self.inner.lookup(id, since, at)
    }

    fn compact(&self) -> storage::Result<Option<String>> {
        self.inner.compact()
    }
}

/// Starts this test binary again as a separate writer. It prints `ACK <number>` after each stored issue.
pub fn writer(team: &Team, machine: usize, who: &str, count: usize) -> Child {
    writer_with(team, machine, who, count, None)
}

/// `copy` names a folder for a copy that several writers share.
pub fn writer_with(team: &Team, machine: usize, who: &str, count: usize, copy: Option<&Path>) -> Child {
    writer_command(team, machine, who, count, copy).spawn().unwrap()
}

pub fn writer_command(team: &Team, machine: usize, who: &str, count: usize, copy: Option<&Path>) -> Process {
    let (settings, place) = team.settings(machine);
    let task =
        json!({"settings": settings, "tracker": place.tracker, "directory": place.directory, "data": place.data, "who": who, "count": count, "copy": copy});
    let mut process = Process::new(std::env::current_exe().unwrap());
    process.args(["--exact", "kit::writer_process", "--ignored", "--nocapture"]).env("TRK_TEST_WRITER", task.to_string()).stdout(Stdio::piped());
    process
}

#[test]
#[ignore = "started by other tests as a separate process"]
fn writer_process() {
    let Ok(task) = std::env::var("TRK_TEST_WRITER") else { return };
    let task: Value = serde_json::from_str(&task).unwrap();
    let text = |name: &str| task[name].as_str().unwrap().to_owned();
    let place = Place { tracker: text("tracker"), directory: text("directory").into(), data: text("data").into() };
    let backend = storage::open(task["settings"].as_object().unwrap(), &place).unwrap();
    let mut copy = task["copy"].as_str().map_or_else(Copy::in_memory, |folder| Copy::open(Path::new(folder)).unwrap());
    copy.sync(&*backend).unwrap();
    for i in 0..task["count"].as_u64().unwrap() {
        let number = add_issue(&*backend, &mut copy, &format!("{}-{i}", text("who"))).unwrap();
        // A command must see what an earlier command of the same person stored, even if another process has updated the copy since.
        copy.refresh(&*backend, Duration::from_secs(3600)).unwrap();
        assert!(copy.record(&format!("issues/{number}")).unwrap().is_some(), "own issue {number} is not visible");
        println!("\nACK {number}");
    }
}

pub fn acknowledged(output: impl std::io::Read) -> Vec<u64> {
    let mut numbers = Vec::new();
    each_acknowledged(output, |number| numbers.push(number));
    numbers
}

/// Reports each stored issue as soon as the writer has printed it.
pub fn each_acknowledged(output: impl std::io::Read, mut report: impl FnMut(u64)) {
    for line in BufReader::new(output).lines().map_while(Result::ok) {
        if let Some(number) = line.strip_prefix("ACK ").and_then(|n| n.parse().ok()) {
            report(number);
        }
    }
}

/// A hook, or a program that stands in for a real one. macOS scans every new executable file before its first start, which takes about 140 ms and
/// loads the machine (measured 2026-12-30). So all of them are links to one small file that was scanned long ago and reads the text next to it.
pub fn program(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    let shared = Path::new(env!("CARGO_TARGET_TMPDIR")).join("program-2");
    if !shared.exists() {
        let new = shared.with_extension(uuid::Uuid::new_v4().to_string());
        fs::write(&new, "#!/bin/sh\n. \"$0.text\"\n").unwrap();
        fs::set_permissions(&new, fs::Permissions::from_mode(0o555)).unwrap();
        fs::rename(new, &shared).unwrap();
    }
    fs::write(format!("{}.text", path.display()), text).unwrap();
    // Never written through, because that would change it for all. It can only be read, so a test that tries fails.
    let _ = fs::remove_file(path);
    if fs::hard_link(&shared, path).is_err() {
        fs::copy(shared, path).unwrap();
    }
}

/// An output that nobody can read, for a reply that gets lost.
///
/// Not a pipe with its reading end closed: on macOS a process that another test starts in between can inherit that end, and the reply then
/// arrives (the likely cause of one failure in a complete run on 2026-12-31). A connection that is shut down refuses every write, whoever still holds an end.
pub fn unreadable() -> std::os::fd::OwnedFd {
    // The other end lives until then, because a connection without one cannot be shut down.
    let (writer, _other) = std::os::unix::net::UnixStream::pair().unwrap();
    writer.shutdown(std::net::Shutdown::Both).unwrap();
    writer.into()
}
