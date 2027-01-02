//! The program as agents and people use it, started as its own process.

mod claims;
mod reading;
mod repeating;
mod trackers;

use crate::kit::{Folder, Process_, add_member, checkout, git, program, serve};
use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

const BACKENDS: [&str; 4] = ["git", "sqlite", "server", "git-folder"];

/// A person or agent at a machine, in one working copy.
pub struct Desk {
    pub folder: PathBuf,
    pub home: PathBuf,
    pub member: &'static str,
    agent: &'static str,
}

pub struct World {
    pub kind: &'static str,
    server: Option<Process_>,
    pub root: Folder,
}

impl World {
    /// Anna's agent in a project without a tracker.
    pub fn unset(kind: &'static str) -> (Self, Desk) {
        let root = Folder::new();
        let server = ["server", "office"].contains(&kind).then(|| serve(&root.0.join("server"), "127.0.0.1:0"));
        let world = Self { kind, server, root };
        let desk = world.desk("anna", "claude");
        (world, desk)
    }

    /// A project with an empty tracker, and Anna's agent in front of it. In an "office" the code is in Git and the tracker on a server, which
    /// is enough for whatever only commits and starts far fewer processes.
    pub fn new(kind: &'static str) -> (Self, Desk) {
        let (world, desk) = Self::unset(kind);
        let init = match &world.server {
            Some(server) => {
                desk.ok(&["init", "--key", "pay", "--backend", "server", "--url", &format!("{}/product", server.address), "--timeout-seconds", "300"])
            }
            None => desk.ok(&["init", "--key", "pay", "--backend", kind]),
        };
        assert!(init.contains("tracker \"main\" with key PAY is ready"), "{init}");
        (world, desk)
    }

    /// With git and the server everybody has a machine of their own, for the server without a Git repository. SQLite has only one.
    fn desk(&self, member: &'static str, agent: &'static str) -> Desk {
        let home = self.root.0.join(if ["sqlite", "git-folder"].contains(&self.kind) { "home".into() } else { format!("home-{member}") });
        fs::create_dir_all(home.join("config/trk")).unwrap();
        let folder = match self.kind {
            "sqlite" => self.root.0.join("work"),
            "git-folder" => {
                let work = self.root.0.join("work");
                if !work.exists() {
                    fs::create_dir_all(&work).unwrap();
                    crate::kit::git(&work, &["init", "--quiet", "--initial-branch", "main"]);
                }
                work
            }
            "server" => self.root.0.join(format!("work-{member}")),
            _ => checkout(&self.root.0, &format!("work-{member}")),
        };
        fs::create_dir_all(&folder).unwrap();
        if let Some(server) = &self.server {
            let token = add_member(&self.root.0.join("server"), member);
            fs::write(home.join("config/trk/config.toml"), format!("[tokens]\n\"{}/product\" = \"{token}\"\n", server.address)).unwrap();
        }
        Desk { folder, home, member, agent }
    }

    /// Contents that no record names are only removed after a while. Git decides by the revision and does not wait.
    pub fn age_files(&self) {
        let folder = match self.kind {
            "sqlite" => self.root.0.join("home/data/trk/pay.db.files"),
            "git-folder" => self.root.0.join("work/.git/trk/pay.db.files"),
            "server" | "office" => self.root.0.join("server/product.db.files"),
            _ => return,
        };
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let file = fs::File::options().write(true).open(entry.path()).unwrap();
            file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 60 * 60)).unwrap();
        }
    }

    /// Another member who has got the project's configuration.
    pub fn joins(&self, first: &Desk, member: &'static str, agent: &'static str) -> Desk {
        let desk = self.desk(member, agent);
        for file in ["config.toml", "local.toml"] {
            if let Ok(text) = fs::read(first.folder.join(".trk").join(file)) {
                fs::create_dir_all(desk.folder.join(".trk")).unwrap();
                fs::write(desk.folder.join(".trk").join(file), text).unwrap();
            }
        }
        desk
    }
}

impl Desk {
    /// The same member in another folder.
    pub fn at(&self, folder: PathBuf, home: PathBuf) -> Desk {
        Desk { folder, home, member: self.member, agent: self.agent }
    }

    /// The same place without an agent: a person at the keyboard.
    pub fn person(self) -> Self {
        Self { agent: "", ..self }
    }

    pub fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_trk"));
        command.args(arguments).current_dir(&self.folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command.env("XDG_DATA_HOME", self.home.join("data")).env("XDG_CONFIG_HOME", self.home.join("config"));
        command.env("TRK_MEMBER", self.member).env("TRK_AGENT", self.agent).env_remove("TRK_TRACKER").env_remove("TRK_TOKEN");
        // A test unsets TRK_AGENT to simulate a person. None of the host's fallback identities may leak in.
        for name in [
            "TRK_SESSION",
            "CLAUDE_CODE_SESSION_ID",
            "CLAUDECODE",
            "CODEX_SESSION_ID",
            "CODEX_THREAD_ID",
            "CODEX_SANDBOX",
            "CODEX_SANDBOX_NETWORK_DISABLED",
            "AI_AGENT",
            "GEMINI_CLI",
            "CURSOR_AGENT",
            "OPENCODE",
            "OPENCODE_SESSION_ID",
            "COPILOT_CLI",
        ] {
            command.env_remove(name);
        }
        command
    }

    pub fn run(&self, arguments: &[&str]) -> (i32, String) {
        let Output { status, stdout, stderr } = self.command(arguments).output().unwrap();
        let (stdout, stderr) = (String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap());
        // CL-14, for every command of every test.
        let expected = match status.success() {
            true => (stdout.as_str(), ""),
            false if arguments.contains(&"--json") => ("", stderr.as_str()),
            false => (stdout.as_str(), stdout.as_str()),
        };
        assert_eq!((stdout.as_str(), stderr.as_str()), expected, "{arguments:?}");
        (status.code().unwrap(), if stdout.is_empty() { stderr } else { stdout })
    }

    /// Runs a line of shell script in which `trk` is this program.
    pub fn sh(&self, script: &str) -> Output {
        let program = PathBuf::from(env!("CARGO_BIN_EXE_trk"));
        let path = format!("{}:{}", program.parent().unwrap().display(), std::env::var("PATH").unwrap());
        let trk = self.command(&[]);
        let mut shell = Command::new("sh");
        shell.args(["-c", script]).current_dir(&self.folder).stdin(Stdio::null());
        for (name, value) in trk.get_envs() {
            match value {
                Some(value) => shell.env(name, value),
                None => shell.env_remove(name),
            };
        }
        shell.env("PATH", path).output().unwrap()
    }

    pub fn ok(&self, arguments: &[&str]) -> String {
        let (code, text) = self.run(arguments);
        assert_eq!(code, 0, "{arguments:?}: {text}");
        text
    }

    pub fn fails(&self, code: i32, arguments: &[&str], parts: &[&str]) {
        let (found, text) = self.run(arguments);
        assert_eq!(found, code, "{arguments:?}: {text}");
        assert!(text.starts_with("error: ") && parts.iter().all(|p| text.contains(p)), "{arguments:?}: {text}");
    }

    fn data(&self) -> PathBuf {
        self.home.join("data/trk")
    }
}

/// Times differ between runs.
fn without_times(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_inclusive([' ', '\n']) {
        let time = word.len() > 5 && word.starts_with("20") && word.as_bytes()[4] == b'-' || word.trim_end().len() == 6 && word.as_bytes()[2] == b':';
        out += if time { "" } else { word };
    }
    out
}

/// The whole way of an issue. The replies must be the same with every backend.
#[test]
fn cl_04_an_issue_from_idea_to_done() {
    let mut replies = Vec::new();
    for kind in BACKENDS {
        let (world, anna) = World::new(kind);
        let mut log = String::new();
        let mut say = |desk: &Desk, arguments: &[&str]| {
            let reply = desk.ok(arguments);
            log += &format!("$ {}\n{}", arguments.join(" "), without_times(&reply));
            reply
        };
        say(&anna, &["next"]);
        say(
            &anna,
            &[
                "new",
                "Refund lacks currency",
                "--description",
                "The receipt omits it.",
                "--criterion",
                "shows it",
                "--criterion",
                "a test covers JPY",
                "--priority",
                "high",
                "--state",
                "todo",
            ],
        );
        say(&anna, &["new", "Tidy receipt.rs", "--relates", "1"]);
        say(&anna, &["ls"]);
        say(&anna, &["next"]);
        say(
            &anna,
            &["note", "17".replace("17", "1").as_str(), "reproduced with EUR", "--plan", "reproduce", "--plan", "fix", "--tick", "1", "--next", "fix it"],
        );
        say(&anna, &["show", "pay-1"]);
        anna.fails(1, &["finish", "1", "done"], &["PAY-1 is not done", "1 shows it", "--met"]);
        say(&anna, &["note", "PAY-1", "--met", "1,2"]);
        say(&anna, &["finish", "PAY-1", "Shows the currency", "--pr", "https://example.invalid/pr/52"]);
        // Repeating a command whose reply was lost.
        say(&anna, &["finish", "PAY-1", "Shows the currency", "--pr", "https://example.invalid/pr/52"]);

        let ben = world.joins(&anna, "ben", "");
        assert!(ben.ok(&["ls", "--waiting", "--fresh"]).starts_with("PAY-1 Review High anna  Refund lacks currency\n"));
        say(&ben, &["answer", "1", "JPY has no decimals"]);
        // Resuming takes one command: what was done, and the reviewer's comment as the next step.
        let resumed = say(&anna, &["next"]);
        for part in ["plan 2/2: [x]1 reproduce  [x]2 fix", "- reproduced with EUR", "ben: JPY has no decimals", "pr https://example.invalid/pr/52"] {
            assert!(resumed.contains(part), "{part} is missing: {resumed}");
        }
        say(&anna, &["finish", "1", "Whole yen now"]);
        say(&ben, &["set", "1", "--state", "done"]);
        say(&ben, &["ls", "--all"]);
        replies.push(log);
    }
    assert_eq!(replies[0], replies[1]);
    assert_eq!(replies[1], replies[2]);
}

/// CL-05: growth of what agents read must be noticed. The limit is the size measured on 2026-12-27 plus a little room.
#[test]
fn cl_05_replies_stay_small() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&[
        "new",
        "Refund lacks currency",
        "--description",
        "The receipt omits it.",
        "--criterion",
        "shows it",
        "--criterion",
        "a test covers JPY",
        "--state",
        "todo",
    ]);
    let mut size = anna.ok(&["next"]).len();
    for note in ["one", "two", "three", "four", "five"] {
        size += anna.ok(&["note", "1", note]).len();
    }
    size += anna.ok(&["note", "1", "--met", "1,2", "--next", "finish"]).len();
    size += anna.ok(&["show", "1"]).len();
    size += anna.ok(&["finish", "1", "done"]).len();
    size += anna.ok(&["-h"]).len();
    assert!(size <= 2_400, "{size} bytes");
}

#[test]
fn help_is_short_and_wrong_usage_ends_with_2() {
    let (_world, anna) = World::new("sqlite");
    let help = anna.ok(&["-h"]);
    assert!(help.lines().count() <= 20, "{} lines", help.lines().count());
    for wrong in [
        &["nxt"][..],
        &["show"],
        &["show", "abc"],
        &["finish", "1"],
        &["finish", "1", "2"],
        &["ls", "--json", "nmae"],
        &["new", "x", "--priority", "big"],
        &["note", "1", "a", "--file", "b"],
    ] {
        let (code, text) = anna.run(wrong);
        assert_eq!((code, text.is_empty()), (2, false), "{wrong:?}: {text}");
    }
    let (code, text) = anna.run(&[]);
    assert!(code == 2 && text.starts_with("trk: "), "{code} {text}");
}

#[test]
fn cl_01_unknown_names_are_refused_with_the_valid_ones() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["label", "bug"]);
    anna.ok(&["new", "a"]);
    for command in [&["set", "1"][..], &["ls"]] {
        let with = |more: &[&'static str]| [command, more].concat();
        anna.fails(1, &with(&["--state", "Dne"]), &["unknown state \"Dne\"", "In Progress", "Done"]);
        anna.fails(1, &with(&["--label", "bgu"]), &["unknown label \"bgu\"", "Valid: bug", "trk label"]);
        anna.fails(1, &with(&["--assignee", "zoe"]), &["unknown member \"zoe\"", "anna"]);
    }
    assert_eq!(anna.ok(&["set", "1", "--state", "TODO", "--label", "Bug", "--assignee", "ANNA"]), "PAY-1 Todo anna  a\n");
    assert_eq!(anna.ok(&["ls", "--label", "BUG", "--assignee", "me", "--state", "todo"]), "PAY-1 Todo anna  a\n");
}

#[test]
fn cl_02_shortened_output_says_so() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b", "c"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    assert_eq!(anna.ok(&["ls", "--limit", "2"]), "PAY-1 Todo  a\nPAY-2 Todo  b\n(2 of 3, all: add --limit 3)\n");
    anna.fails(2, &["ls", "--limit", "2", "--json", "number"], &["3 issues match"]);
    assert_eq!(anna.ok(&["ls", "--json", "name,state"]).lines().next(), Some(r#"[{"name":"PAY-1","state":"Todo"},"#));
    anna.ok(&["next"]);
    for note in ["n1", "n2", "n3", "n4"] {
        anna.ok(&["note", "1", note]);
    }
    for comment in ["c1", "c2", "c3"] {
        anna.ok(&["comment", "1", comment]);
    }
    let first = anna.ok(&["show", "1", "--notes"]);
    assert!(first.contains("notes\n- n1\n"), "{first}");
    // CL-35. Only the next read may shorten comments that arrived after the claim.
    for text in [": c1\n", ": c2\n", ": c3\n"] {
        assert!(first.contains(text), "{first}");
    }
    let shown = anna.ok(&["show", "1"]);
    assert!(shown.contains("notes (3 of 4, all: trk show PAY-1 --notes)\n- n2\n- n3\n- n4\n"), "{shown}");
    assert!(shown.contains("comments (2 of 3, all: trk show PAY-1 --comments)\n"), "{shown}");
    anna.ok(&["new", "later"]);
    let none = anna.ok(&["ls", "--state", "review"]);
    assert_eq!(none, "no issue matches\n");
    // What would not match anyway is not missing.
    assert_eq!(anna.ok(&["ls", "--parent", "1"]), "no issue matches\n");
}

/// Starts a command whose change arrives, kills it before it gets the reply, and lets the repository answer again.
pub(super) fn killed_before_the_reply(world: &World, desk: &Desk, arguments: &[&str]) {
    killed(world, desk.command(arguments));
}

fn killed(world: &World, mut command: Command) {
    let remote = world.root.0.join("remote.git");
    let (hook, arrived) = (remote.join("hooks/post-receive"), world.root.0.join("arrived"));
    program(&hook, &format!("#!/bin/sh\ntouch '{}'\nexec sleep 30\n", arrived.display()));
    let mut child = command.spawn().unwrap();
    let start = Instant::now();
    while !arrived.exists() {
        assert!(start.elapsed() < Duration::from_secs(60) && child.try_wait().unwrap().is_none(), "the change did not arrive");
        std::thread::sleep(Duration::from_millis(20));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    fs::remove_file(&hook).unwrap();
    fs::remove_file(&arrived).unwrap();
}

#[test]
fn cl_06_a_change_that_was_not_stored_is_a_failure() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "a", "--state", "todo"]);
    let remote = world.root.0.join("remote.git");
    let hook = remote.join("hooks/pre-receive");
    program(&hook, "#!/bin/sh\necho 'only admins may push here' >&2\nexit 1\n");
    anna.fails(1, &["next"], &["only admins may push here"]);
    fs::remove_file(&hook).unwrap();
    fs::rename(&remote, world.root.0.join("gone.git")).unwrap();
    for change in [&["next"][..], &["new", "b"], &["comment", "1", "text"]] {
        let (code, text) = anna.run(change);
        assert!(code != 0 && text.starts_with("error: "), "{change:?} {code} {text}");
    }
    fs::rename(world.root.0.join("gone.git"), &remote).unwrap();
    assert_eq!(anna.ok(&["ls", "--fresh"]), "PAY-1 Todo  a\n");
}

/// The note is safe on this machine, and the same command delivers it once the server is back.
#[test]
fn nf_04_an_unreachable_server_keeps_the_note_for_the_same_command() {
    let (mut world, anna) = World::new("server");
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    let address = world.server.take().unwrap().address.clone();
    let note = ["note", "1", "Reproduced", "--flush"];
    for _ in 0..2 {
        anna.fails(3, &note, &["Saved locally. Delivery unconfirmed. Repeat this command"]);
    }
    world.server = Some(serve(&world.root.0.join("server"), address.trim_start_matches("http://")));
    assert_eq!(anna.ok(&note), "PAY-1 noted, confirmed\n");
    let progress: serde_json::Value = serde_json::from_str(&anna.ok(&["show", "1", "--fresh", "--json", "progress"])).unwrap();
    assert_eq!(progress["progress"]["notes"], serde_json::json!(["Reproduced"]));
}

/// Reading still works without a connection and says how old the data is. Notes are kept.
#[test]
fn without_a_connection_reading_and_notes_still_work() {
    let (mut world, anna) = World::new("server");
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    let address = world.server.take().unwrap().address.clone();
    assert!(anna.ok(&["note", "1", "written offline"]).starts_with("PAY-1 noted\n"));
    let shown = anna.ok(&["show", "1", "--fresh"]);
    assert!(shown.starts_with("(data is ") && shown.contains("not reachable") && shown.contains("- written offline"), "{shown}");
    anna.fails(3, &["finish", "1", "done"], &["not reachable"]);
    world.server = Some(serve(&world.root.0.join("server"), address.trim_start_matches("http://")));
    assert_eq!(anna.ok(&["finish", "1", "done"]), "PAY-1 Review\n");
    let ben = world.joins(&anna, "ben", "");
    assert!(ben.ok(&["show", "1"]).contains("- written offline"));
}

#[test]
fn news_comes_with_the_next_reply_once() {
    for kind in BACKENDS {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "errors", "--state", "todo"]);
        anna.ok(&["new", "refund"]);
        anna.ok(&["batch", "messages", "2", "--state", "todo", "--priority", "urgent"]);
        assert!(anna.ok(&["next"]).starts_with("PAY-3 In Progress Urgent anna batch  messages\n"), "{kind}");
        ben.ok(&["comment", "3", "keep them short"]);
        ben.ok(&["new", "timeout", "--parent", "3", "--state", "todo", "--description", "say how long"]);
        // The agent sees it at the latest when it stores something.
        let reply = without_times(&anna.ok(&["finish", "2", "short now"]));
        assert_eq!(reply, "PAY-2 Review\nnew comment PAY-3/C1 ben: keep them short\nnew in this batch: PAY-4 timeout\nsay how long\n", "{kind}");
        assert_eq!(anna.ok(&["note", "3", "go on"]), "PAY-3 noted\n", "{kind}");
        anna.fails(1, &["finish", "3", "all"], &["PAY-3 still has open parts: PAY-4", "trk finish PAY-4 PAY-3"]);
        let reply = anna.ok(&["stuck", "4", "which limit?"]);
        assert!(reply.starts_with("PAY-4 Needs Attention\nit left the batch"), "{reply}");
        assert_eq!(anna.ok(&["finish", "3", "all"]), "PAY-3 Review\n");
    }
}

#[test]
fn long_text_comes_from_files_and_standard_input() {
    let (_world, anna) = World::new("sqlite");
    let text = "Say \"why\" & `how` $HOME\n\n- one\n";
    fs::write(anna.folder.join("text.md"), text).unwrap();
    anna.ok(&["new", "a", "--description-file", "text.md", "--state", "todo"]);
    let mut child = anna.command(&["new", "b", "--description", "-"]).stdin(Stdio::piped()).spawn().unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), text.as_bytes()).unwrap();
    assert!(child.wait().unwrap().success());
    for id in ["1", "2"] {
        assert!(anna.ok(&["show", id]).contains(text), "{id}");
    }
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--plan", "one\ntwo\n"]);
    anna.ok(&["note", "1", "--file", "text.md"]);
    anna.ok(&["finish", "1", "--file", "text.md"]);
    let shown = anna.ok(&["show", "1"]);
    assert!(shown.contains("plan 2/2: [x]1 one  [x]2 two") && shown.contains("notes\n- Say \"why\""), "{shown}");
}

#[test]
fn a_batch_over_the_limit_is_created_with_a_warning() {
    let (_world, anna) = World::new("sqlite");
    let ids: Vec<_> = (1..=9).map(|n| n.to_string()).collect();
    for id in &ids {
        anna.ok(&["new", id]);
    }
    let all: Vec<_> = ["batch", "all"].into_iter().chain(ids.iter().map(String::as_str)).collect();
    let reply = anna.ok(&all);
    assert!(reply.starts_with("PAY-10 Backlog batch  all\nbatch of 9. More than 8"), "{reply}");
    let shown = anna.ok(&["show", "10"]);
    assert_eq!(shown.lines().count(), 11, "{shown}");
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    entries.map(|e| e.unwrap().path()).flat_map(|p| if p.is_dir() { files(&p) } else { vec![p] }).collect()
}

/// The findings of the review on 2026-12-27, each as the sequence that went wrong.
fn session(desk: &Desk, id: &str, arguments: &[&str]) -> (i32, String) {
    let output = desk.command(arguments).env("TRK_SESSION", id).output().unwrap();
    (output.status.code().unwrap(), String::from_utf8(output.stdout).unwrap())
}

#[test]
fn cl_08_success_is_never_reported_for_a_dropped_text() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b", "idea"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["batch", "all", "1", "2", "3", "--state", "todo", "--priority", "urgent"]);
    anna.ok(&["set", "3", "--state", "backlog"]);
    anna.ok(&["next"]);
    anna.fails(1, &["finish", "3", "did it anyway"], &["PAY-3 is in Backlog"]);
    anna.ok(&["finish", "1", "first", "--pr", "https://example.invalid/1"]);
    assert!(anna.ok(&["show", "4"]).contains("pr https://example.invalid/1"));
    anna.ok(&["finish", "1", "second thoughts"]);
    let shown = anna.ok(&["show", "1", "--comments"]);
    assert!(shown.contains(": first\n") && shown.contains(": second thoughts\n"), "{shown}");
    anna.ok(&["stuck", "2", "needs a password"]);
    anna.ok(&["stuck", "2", "needs a password"]);
    anna.fails(1, &["stuck", "2", "needs two passwords"], &["PAY-2", "trk comment"]);
    anna.ok(&["finish", "4", "done"]);
    anna.fails(1, &["finish", "4", "done", "--pr", "https://example.invalid/2"], &["it was finished", "trk set"]);
}

#[test]
fn small_promises_are_kept() {
    let (mut world, anna) = World::new("server");
    anna.ok(&["new", "a", "--state", "todo", "--assignee", "anna"]);
    assert_eq!(anna.ok(&["release", "1"]), "PAY-1 Todo\n");
    assert_eq!(anna.ok(&["ls"]), "PAY-1 Todo  a\n");
    anna.ok(&["next"]);
    anna.fails(2, &["note", "1", "-", "--plan", "-"], &["standard input"]);
    drop(world.server.take());
    for command in [&["ls", "--fresh", "--json", "name"][..], &["show", "1", "--fresh", "--json", "name"]] {
        anna.fails(3, command, &["not reachable"]);
    }
}

/// Each further call makes the agent read its whole context again, so the usual way of an issue needs two.
#[test]
fn cl_09_an_issue_needs_only_a_claim_and_a_finish() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b"] {
        anna.ok(&["new", title, "--criterion", "one", "--criterion", "two", "--state", "todo"]);
    }
    anna.ok(&["next"]);
    anna.fails(1, &["finish", "1", "done", "--met", "1"], &["PAY-1 is not done: 2 two", "--met 1,2", "trk stuck"]);
    anna.fails(1, &["finish", "1", "done", "--met", "1,3"], &["PAY-1 has no number 3", "[ ]2 two"]);
    assert_eq!(anna.ok(&["finish", "1", "done", "--met", "1,2"]), "PAY-1 Review\n");
    // A repetition, for example after a time limit, leaves nothing behind.
    let before = anna.ok(&["show", "1", "--comments"]);
    assert_eq!(anna.ok(&["finish", "1", "done", "--met", "1,2"]), "PAY-1 Review\n");
    assert_eq!(anna.ok(&["show", "1", "--comments"]), before);
    // The numbers would mean something else in every issue.
    anna.ok(&["next"]);
    anna.fails(2, &["finish", "1", "2", "done", "--met", "1"], &["--met", "one issue"]);
}

#[test]
fn cl_09_a_mistake_costs_one_short_reply() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a"]);
    anna.fails(2, &["fnish", "1"], &["'fnish'", "finish"]);
    anna.fails(2, &["frobnicate"], &["next, show, note, finish, stuck, new"]);
    assert!(!anna.run(&["frobnicate"]).1.contains("record"), "only programs use it");
    let (code, response) = anna.run(&[&"ø".repeat(220)]);
    assert!(code == 2 && response.len() < 200 && response.contains("create-many"), "{response}");
    anna.fails(2, &["show"], &["Usage: trk show"]);
    for wrong in [&["fnish", "1"][..], &["frobnicate"], &["show"], &["show", "1", "--frobnicate"], &["new", "x", "--limit", "3"]] {
        let (_, text) = anna.run(wrong);
        assert!(text.len() < 200 && !text.contains("\n\n") && !text.contains("--help") && !text.contains("<COMMAND>"), "{wrong:?}: {text}");
    }
    // Words that other tools use for the same thing.
    assert_eq!(
        anna.ok(&["create", "b", "--related", "1", "--state", "todo", "--criterion", "Builds"]),
        "PAY-2 Todo  b\nrelated to PAY-1 Backlog; 1 \"done when\" point\n"
    );
    assert_eq!(anna.ok(&["list"]), anna.ok(&["ls"]));
    assert!(anna.ok(&["claim", "2"]).starts_with("PAY-2 In Progress"));
    // The number that the new issue itself is going to get.
    for command in [&["batch", "x", "1", "3"][..], &["new", "x", "--parent", "3"], &["new", "x", "--blocked-by", "3"], &["new", "x", "--related", "3"]] {
        anna.fails(1, command, &["PAY-3 does not exist"]);
    }
}

/// Found by an agent on 2026-12-27: new issues seemed to vanish, and an error proposed a command that could only fail.
#[test]
fn cl_02_backlog_is_never_left_out_silently() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "idea"]);
    anna.ok(&["new", "work", "--state", "todo"]);
    anna.ok(&["new", "mine", "--assignee", "me"]);
    assert_eq!(anna.ok(&["ls"]), "PAY-2 Todo  work\n(2 more in Backlog: --state backlog)\n");
    assert_eq!(anna.ok(&["ls", "--assignee", "me"]), "no issue matches. Not searched: 1 in Backlog (--state backlog), and closed ones (--all)\n");
    assert!(!anna.ok(&["ls", "--all"]).contains("more in"));
    let (_, text) = anna.run(&["stuck", "1", "which one?"]);
    assert!(text.contains("PAY-1 is in Backlog") && text.contains("trk set PAY-1 --description") && !text.contains("trk next"), "{text}");
    anna.fails(1, &["stuck", "2", "which one?"], &["Claim it with trk next PAY-2"]);
    anna.ok(&["next", "2"]);
    anna.ok(&["finish", "2", "done"]);
    anna.ok(&["compact"]);
    anna.fails(1, &["note", "2", "x"], &["trk comment"]);
}

/// Found by an agent on 2026-12-27: it read the issue twice after finishing and tried to correct a plan that still looked open.
#[test]
fn finishing_leaves_no_open_plan_and_relations_are_confirmed() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--plan", "one", "--plan", "two", "--tick", "1", "--next", "do two"]);
    anna.ok(&["finish", "1", "done"]);
    let shown = anna.ok(&["show", "1"]);
    assert!(shown.contains("plan 2/2") && !shown.contains("next:"), "{shown}");
    assert_eq!(anna.ok(&["new", "b", "--parent", "1", "--related", "1"]), "PAY-2 Backlog  b\npart of PAY-1 Review; related to PAY-1 Review\n");
    assert_eq!(anna.ok(&["new", "c"]), "PAY-3 Backlog  c\n");
    assert_eq!(anna.ok(&["set", "3", "--blocked-by", "2"]), "PAY-3 Backlog  c\nblocked by PAY-2 Backlog\n");
    assert_eq!(anna.ok(&["set", "3", "--priority", "low"]), "PAY-3 Backlog Low  c\n");
    // Whoever compares with git's times has to know the zone.
    assert!(shown.lines().last().unwrap().contains("Z anna (claude): done"), "{shown}");
}

/// Found by an agent on 2026-12-27: notes and comments on the parts of a batch were stored, but whoever resumed the batch never saw them.
#[test]
fn cl_04_resuming_a_batch_shows_what_is_known_about_its_parts() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b", "c"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["batch", "all", "1", "2", "--state", "todo"]);
    anna.ok(&["comment", "2", "mind the cache"]);
    anna.ok(&["set", "1", "--blocked-by", "2"]);
    session(&anna, "old", &["next", "4"]);
    session(&anna, "old", &["note", "1", "only money() formats", "--plan", "one", "--plan", "two", "--tick", "1", "--next", "do two"]);
    let (_, taken) = session(&anna, "new", &["next", "4", "--take-over"]);
    for part in ["plan 1/2", "next: do two", "- only money() formats", "mind the cache", "PAY-1 Todo  a\nblocked by PAY-2 Todo\n"] {
        assert!(taken.contains(part), "{part} is missing: {taken}");
    }
}

/// Found by an agent on 2026-12-27: that the issue had come back, and why, was only in the last line.
#[test]
fn an_answer_comes_before_the_task() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--description", "the task", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["finish", "1", "first try"]);
    assert!(!anna.ok(&["show", "1"]).contains("new comments"));
    ben.ok(&["answer", "1", "also for refunds"]);
    let again = anna.ok(&["next"]);
    let at = |part: &str| again.find(part).unwrap_or_else(|| panic!("{part} is missing: {again}"));
    assert!(
        at("new comments") < at("also for refunds") && at("also for refunds\ndescription\n") < at("the task") && at("the task") < at("first try"),
        "{again}"
    );
    assert_eq!(again.matches("also for refunds").count(), 1);
}

/// CL-10: whatever an agent can do wrong, the reply contains what it would otherwise have to look up, or the command that helps.
#[test]
fn cl_10_every_refusal_names_the_way_out() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b", "c", "d"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["set", "1", "--criterion", "one", "--criterion", "two"]);
    anna.ok(&["batch", "all", "2", "3", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    anna.fails(1, &["note", "1", "--tick", "1"], &["PAY-1 has no plan yet", "--plan"]);
    anna.ok(&["note", "1", "--plan", "read", "--plan", "write"]);
    anna.fails(1, &["note", "1", "--tick", "3"], &["no item 3", "[ ]1 read  [ ]2 write"]);
    anna.fails(1, &["note", "1", "--met", "3"], &["no number 3", "[ ]1 one  [ ]2 two"]);
    anna.ok(&["note", "1", "--tick", "1", "--met", "2"]);
    anna.fails(1, &["note", "1", "--tick", "3"], &["no item 3", "[x]1 read  [ ]2 write"]);
    anna.fails(1, &["note", "1", "--met", "3"], &["no number 3", "[ ]1 one  [x]2 two"]);
    anna.fails(1, &["show", "99"], &["PAY-99 does not exist", "trk ls \"text\""]);
    anna.fails(1, &["next", "2"], &["part of batch PAY-5", "trk next PAY-5"]);
    let batch = anna.ok(&["next", "5"]);
    assert!(batch.contains("trk finish PAY-2 \"summary\", and PAY-5 last") && batch.contains("trk stuck PAY-2"), "{batch}");
    anna.fails(1, &["finish", "2", "x", "--met", "1"], &["PAY-2 has no \"done when\" points", "leave out --met"]);
    anna.fails(1, &["finish", "5", "x"], &["PAY-2, PAY-3", "trk finish PAY-2 PAY-3 PAY-5 \"summary\"", "trk stuck"]);
    anna.fails(1, &["batch", "more", "2"], &["already in batch PAY-5", "trk set PAY-2 --parent none"]);
    anna.fails(1, &["next", "1"], &["PAY-1 is held by anna", "trk next claims another"]);
    anna.fails(2, &["comment", "1"], &["the text is missing", "trk comment 1 \"text\""]);
}

/// CL-11: agents take a success at its word, so a command without effect must say so. It is no failure, because it may be a repetition.
#[test]
fn cl_11_what_had_no_effect_is_said() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["label", "bug", "ui"]);
    anna.ok(&["new", "a", "--label", "bug"]);
    anna.ok(&["new", "b"]);
    anna.fails(2, &["set", "1"], &["nothing to change", "trk set --help"]);
    for (option, value, remark) in [
        ("--not-label", "ui", "PAY-1 had no label ui"),
        ("--not-blocked-by", "2", "PAY-1 was not blocked by PAY-2"),
        ("--not-blocks", "2", "PAY-1 did not block PAY-2"),
        ("--not-relates", "2", "PAY-1 was not related to PAY-2"),
    ] {
        assert_eq!(anna.ok(&["set", "1", option, value]), format!("PAY-1 Backlog  a\nno effect: {remark}\n"));
    }
    assert_eq!(anna.ok(&["set", "1", "--not-label", "bug"]), "PAY-1 Backlog  a\n");
}

/// Agents open `--help` and not `-h` (535 of 535 help calls recorded in the owner's project locmetry), so it carries the whole usual way.
#[test]
fn the_long_help_works_as_written() {
    let (_world, anna) = World::new("sqlite");
    let help = anna.ok(&["--help"]);
    assert!(help.len() < 2_700, "{} bytes", help.len());
    assert!(help.contains("Reading more help is optional"));
    anna.ok(&["new", "Refund lacks currency", "--criterion", "receipts show it", "--criterion", "a test covers it", "--state", "todo"]);
    let (_, example) = help.split_once("$ trk next\n").unwrap();
    let (claimed, rest) = example.split_once("\n  (").unwrap();
    let plain = |text: &str| text.lines().map(|l| l.trim().to_owned() + "\n").collect::<String>();
    assert_eq!(anna.ok(&["next"]), plain(claimed));
    let finish = rest.split_once("$ trk ").unwrap().1;
    let mut lines = finish.lines();
    let command = lines.next().unwrap();
    let quoted: Vec<_> = command.split('"').collect();
    let words: Vec<_> = quoted[0].split_whitespace().chain([quoted[1]]).chain(quoted[2].split_whitespace()).collect();
    assert_eq!(anna.ok(&words), plain(lines.next().unwrap()));
    // No command is named that does not exist.
    for text in [&help, include_str!("../../src/cli/guide-agents.md")] {
        for named in text.split("trk ").skip(1).filter_map(|t| t.split([' ', '\n', '`']).next()).filter(|n| n.starts_with(|c: char| c.is_ascii_lowercase())) {
            assert_eq!(anna.run(&[named, "--help"]).0, 0, "trk {named}");
        }
    }
}

/// Found by two agents on 2026-12-27: the answer stood on top and the question it belongs to far below, among older comments.
#[test]
fn an_answer_stands_next_to_its_question() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--description", "the task", "--state", "todo"]);
    anna.ok(&["comment", "1", "an old remark"]);
    anna.ok(&["next"]);
    anna.ok(&["stuck", "1", "up or to even?"]);
    assert!(!anna.ok(&["show", "1"]).contains("new comments"), "nobody has answered");
    ben.ok(&["answer", "1", "up"]);
    let shown = anna.ok(&["next"]);
    let at = |text: &str| shown.find(text).unwrap_or_else(|| panic!("{text} is missing in {shown}"));
    assert!(at("up or to even?") < at("ben: up\ndescription\n") && at("the task") < at("an old remark"), "{shown}");
    assert_eq!(shown.matches("up or to even?").count(), 1, "{shown}");
}

/// Found by an agent on 2026-12-27: it opened the new issue only to see whether all points had been stored.
#[test]
fn a_new_issue_confirms_its_criteria() {
    let (_world, anna) = World::new("sqlite");
    let reply = anna.ok(&["new", "a", "--criterion", "one", "--criterion", "two"]);
    assert_eq!(reply, "PAY-1 Backlog  a\n2 \"done when\" points\n");
    let reply = anna.ok(&["new", "b", "--criterion", "one", "--parent", "1"]);
    assert_eq!(reply, "PAY-2 Backlog  b\npart of PAY-1 Backlog; 1 \"done when\" point\n");
}

pub(super) fn pending_db(desk: &Desk) -> rusqlite::Connection {
    let copies = desk.home.join("data/trk/copies");
    let folder = fs::read_dir(&copies).unwrap().next().unwrap().unwrap().path();
    rusqlite::Connection::open(folder.join("pending.db")).unwrap()
}

#[test]
fn finishing_tells_what_somebody_wrote_in_the_meantime() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    for title in ["a", "b"] {
        anna.ok(&["new", title, "--state", "todo"]);
        anna.ok(&["next"]);
    }
    ben.ok(&["comment", "1", "please keep the old format"]);
    ben.ok(&["comment", "2", "use the new key"]);
    let reply = without_times(&anna.ok(&["finish", "1", "done"]));
    assert_eq!(reply, "PAY-1 Review\nnew comment PAY-1/C1 ben: please keep the old format\n");
    assert!(anna.ok(&["stuck", "2", "which key?"]).contains("use the new key"));
}

/// CL-10 for the sandboxes of Codex and Claude Code, tried with `codex sandbox` on 2026-12-27: by default not even `trk ls` can run there.
#[test]
fn cl_10_a_sandbox_that_blocks_names_the_way_out() {
    use std::os::unix::fs::PermissionsExt;
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    let copies = fs::read_dir(anna.data().join("copies")).unwrap().next().unwrap().unwrap().path();
    fs::remove_dir_all(&copies).unwrap();
    let writable = |mode| fs::set_permissions(anna.data().join("copies"), fs::Permissions::from_mode(mode)).unwrap();
    writable(0o500);
    let blocked = |agent: &str| {
        let output = anna.command(&["ls"]).env("TRK_AGENT", agent).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        String::from_utf8(output.stdout).unwrap()
    };
    let (codex, claude, person) = (blocked("codex"), blocked("claude"), blocked(""));
    writable(0o700);
    assert!(codex.contains("leave the sandbox") && codex.contains("~/.codex/rules/trk.rules") && codex.contains("prefix_rule"), "{codex}");
    // Without the path, Codex would let every program of that name out, and without the second rule a server could be opened unasked.
    assert!(codex.contains(concat!("host_executable(name = \"trk\", paths = [\"", env!("CARGO_BIN_EXE_trk"), "\"])")), "{codex}");
    assert!(codex.contains("\"serve\"") && codex.contains("decision = \"prompt\""), "{codex}");
    assert!(claude.contains("leave the sandbox") && claude.contains("excludedCommands") && claude.contains("without a pipe"), "{claude}");
    assert!(person.contains("ermission denied") && !person.contains("sandbox"), "{person}");
}

/// A handover must show that "works offline on iPad and iPhone" was weakened on the way, without anybody keeping whole checklists.
#[test]
fn hi_01_bu_46_history_names_the_points_that_were_changed() {
    for kind in ["git", "sqlite"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        let long = "Works offline on iPad and iPhone";
        anna.ok(&["new", "Sync", "--criterion", long, "--criterion", "Tested", "--criterion", "Documented", "--state", "todo"]);
        anna.ok(&["next"]);
        let events = |desk: &Desk| {
            let issue: serde_json::Value = serde_json::from_str(&desk.ok(&["show", "1", "--fresh", "--json", "history"])).unwrap();
            issue["history"].as_array().unwrap().iter().filter(|e| e["field"] == "criteria").cloned().collect::<Vec<_>>()
        };
        let point = |text: &str, done: bool| serde_json::json!({ "text": text, "done": done });

        let weaken = ["set", "1", "--not-criterion", "1", "--criterion", "Works offline", "--met", "2"];
        ben.ok(&["show", "1", "--fresh"]);
        crate::retry::unread(&ben, &weaken);
        ben.ok(&weaken);
        let found = events(&ben);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0]["by"], "ben");
        assert_eq!(
            found[0]["to"],
            serde_json::json!({ "removed": [point(long, false)], "added": [point("Works offline", false)], "marked": [point("Tested", true)] })
        );

        // The order alone, then nothing at all, then a refusal.
        ben.ok(&["show", "1"]);
        ben.ok(&["set", "1", "--criteria", "Works offline\nTested\nDocumented"]);
        let found = events(&ben);
        assert!(found.len() == 2 && found[1].get("to").is_none() && found[1]["by"] == "ben", "{found:?}");
        ben.ok(&["set", "1", "--met", "2"]);
        ben.fails(1, &["set", "1", "--met", "9"], &["9"]);
        assert_eq!(events(&ben).len(), 2);

        anna.ok(&["show", "1", "--fresh"]);
        anna.ok(&["note", "1", "Text written", "--tick", "1", "--plan", "Write"]);
        anna.ok(&["finish", "1", "Done", "--met", "1,3"]);
        let found = events(&anna);
        assert_eq!(found.len(), 3, "{found:?}");
        assert_eq!(found[2]["to"], serde_json::json!({ "marked": [point("Works offline", true), point("Documented", true)] }));
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--not-met", "1"]);
        assert_eq!(events(&ben)[3]["to"], serde_json::json!({ "marked": [point("Works offline", false)] }));

        let text = ben.ok(&["show", "1", "--history"]);
        assert!(text.contains("criteria 1 removed, 1 added, 1 met\n") && text.contains("criteria 1 no longer met\n"), "{text}");
        assert!(!text.contains(long) && !ben.ok(&["show", "1"]).contains("no longer met"), "{text}");
        let review = ben.ok(&["show", "1", "--json", "criteria,history"]);
        assert!(review.contains(long) && review.len() <= 1_300, "{} {review}", review.len());
    }
}

#[test]
fn bu_48_one_call_creates_an_issue_with_all_its_points_and_prerequisites() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Rates"]);
    desk.ok(&["new", "Print currency", "--criterion", "EUR shown", "--criterion", "USD shown", "--state", "todo", "--blocked-by", "1"]);
    let shown = desk.ok(&["show", "2"]);
    assert!(shown.contains("PAY-2 Todo") && shown.contains("[ ]1 EUR shown  [ ]2 USD shown") && shown.contains("PAY-1"), "{shown}");
    desk.ok(&["set", "2", "--criterion", "Test covers both", "--criterion", "Documented"]);
    assert!(desk.ok(&["show", "2"]).contains("[ ]3 Test covers both  [ ]4 Documented"));
}

/// CL-83: "What is open?" took a list of state names or a second call (TRK-280).
#[test]
fn cl_83_open_and_closed_choose_all_states_of_that_kind() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["state", "Waiting for release", "--category", "started", "--next", "person"]);
    for (title, state) in [("Ready", "todo"), ("Some day", "backlog"), ("Nearly", "waiting-for-release"), ("Finished", "done"), ("Dropped", "canceled")] {
        anna.ok(&["new", title, "--state", state]);
    }
    let lists = |arguments: &[&str], yes: &[&str], no: &[&str]| {
        let text = claude.ok(arguments);
        assert!(yes.iter().all(|title| text.contains(title)) && !no.iter().any(|title| text.contains(title)), "{arguments:?}: {text}");
    };
    lists(&["ls", "--state", "open"], &["Ready", "Some day", "Nearly"], &["Finished", "Dropped", "more in Backlog"]);
    lists(&["ls", "--state", "closed"], &["Finished", "Dropped"], &["Ready", "Some day", "Nearly"]);
    lists(&["ls", "--state", "open,done"], &["Ready", "Finished"], &["Dropped"]);
    lists(&["ls", "--all", "--not", "state=closed"], &["Ready", "Some day"], &["Finished", "Dropped"]);
    lists(&["ls", "--state", "all"], &["Ready", "Some day", "Finished", "Dropped"], &[]);
    claude.fails(1, &["ls", "--state", "opened"], &["Canceled, Duplicate, open, closed"]);
    // No issue can be put into either.
    anna.fails(1, &["set", "1", "--state", "closed"], &["unknown state \"closed\""]);
    // Today no state can have such a name. One that got it before, or in another program, keeps its own meaning.
    anna.fails(1, &["state", "Open", "--category", "unstarted"], &["not one of none, any, open, closed, all"]);
    super::screen::desk(&world, |desk, _| {
        let mut tracker = desk.tracker.clone();
        tracker.states.iter_mut().find(|state| state.key == "todo").unwrap().name = "Open".into();
        assert_eq!(trk::rules::states_named(&tracker, "open").unwrap().into_iter().collect::<Vec<_>>(), ["todo"]);
        assert!(trk::rules::states_named(&tracker, "closed").unwrap().contains("done"));
    });
}
