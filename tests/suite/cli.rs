//! The program as agents and people use it, started as its own process.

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
            "CODEX_THREAD_ID",
            "CODEX_SANDBOX",
            "CODEX_SANDBOX_NETWORK_DISABLED",
            "AI_AGENT",
            "GEMINI_CLI",
            "CURSOR_AGENT",
            "OPENCODE",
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
fn cl_03_repeating_a_killed_command_changes_nothing_twice() {
    let (world, anna) = World::new("git");
    let new = ["new", "Refund lacks currency", "--state", "todo", "--criterion", "Builds"];
    killed_before_the_reply(&world, &anna, &new);
    assert_eq!(anna.ok(&new), "PAY-1 Todo  Refund lacks currency\n1 \"done when\" point\n");
    assert_eq!(anna.ok(&["ls", "--fresh"]), "PAY-1 Todo  Refund lacks currency\n");
    // The result is known now, so the same words are a new wish.
    let again =
        "PAY-2 Todo  Refund lacks currency\n1 \"done when\" point\nsimilar: PAY-1 Todo  Refund lacks currency. If it is the same: trk set 2 --duplicate-of 1\n";
    assert_eq!(anna.ok(&new), again);

    killed_before_the_reply(&world, &anna, &["next"]);
    assert!(anna.ok(&["next"]).starts_with("PAY-1 In Progress anna"));
    anna.ok(&["note", "1", "it is mine"]);
    assert!(anna.ok(&["next"]).starts_with("PAY-2 In Progress anna"));
}

/// IS-03 for agents that share one clone, where all of them say the same words at the same moment.
#[test]
fn agents_in_one_clone_get_different_issues() {
    let (_world, anna) = World::new("sqlite");
    for _ in 0..3 {
        anna.ok(&["new", "same", "--state", "todo"]);
    }
    let running: Vec<_> = (0..3).map(|_| anna.command(&["next"]).spawn().unwrap()).collect();
    let mut names: Vec<_> = running
        .into_iter()
        .map(|child| {
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            String::from_utf8(output.stdout).unwrap().split(' ').next().unwrap().to_owned()
        })
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 3, "{names:?}");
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
fn tr_16_a_misspelled_setting_is_refused_before_anything_is_read() {
    let (world, anna) = World::new("sqlite");
    let own = world.root.0.join("home/config/trk/config.toml");
    let (shared, local) = (anna.folder.join(".trk/config.toml"), anna.folder.join(".trk/local.toml"));
    let text = |file: &Path| fs::read_to_string(file).unwrap_or_default();
    let tracker = text(&local);
    for (file, change, told) in [
        (&shared, "defualt = \"x\"\n".to_owned(), ["\"defualt\" in .trk/config.toml", "Valid: default, trackers"]),
        (&local, format!("issue_file = false\n{tracker}"), ["\"issue_file\" in .trk/local.toml", "issue_files"]),
        (&local, tracker.replace("backend", "pth = \"x\"\nbackend"), ["\"pth\" in tracker", "Valid: key, backend, queue, path"]),
        // Known, but this backend would not read it.
        (&local, tracker.replace("backend", "remote = \"x\"\nbackend"), ["\"remote\" in tracker", "Valid: key, backend, queue, path"]),
        (&own, "membr = \"x\"\n".into(), ["\"membr\" in", "Valid: member, tokens"]),
    ] {
        let before = text(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, change).unwrap();
        let mut command = anna.command(&["new", "Lost"]);
        let reply = command.env_remove("TRK_MEMBER").output().unwrap();
        let error = String::from_utf8_lossy(&reply.stderr).into_owned();
        assert!(!reply.status.success() && told.iter().all(|part| error.contains(part)), "{error}");
        fs::write(file, before).unwrap();
    }
    assert!(!anna.ok(&["ls", "--all"]).contains("Lost"));
}

/// A run that goes on while its issue is Done or somebody else's would work for nothing.
#[test]
fn is_21_an_agent_moves_no_issue_that_another_run_holds() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "codex");
    anna.ok(&["new", "Held", "--state", "todo", "--criterion", "It works"]);
    anna.ok(&["new", "Free", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    let state = |number| ben.ok(&["show", number, "--fresh", "--json", "state,assignee"]);
    let before = state("1");
    ben.ok(&["show", "1"]);
    for change in [["--state", "done"], ["--state", "backlog"], ["--assignee", "ben"], ["--duplicate-of", "2"], ["--met", "1"], ["--not-met", "1"]] {
        ben.fails(1, &["set", "1", change[0], change[1]], &["anna works on PAY-1", "trk release PAY-1"]);
    }
    // With a free one in the same call, neither changes.
    ben.fails(1, &["set", "2", "1", "--state", "backlog"], &["anna works on PAY-1"]);
    fs::write(ben.folder.join("edits.json"), r#"{"request":"r","edits":[{"id":2,"state":"done"},{"id":1,"state":"done"}]}"#).unwrap();
    ben.fails(1, &["set-many", "edits.json"], &["anna works on PAY-1"]);
    assert_eq!((state("1"), state("2").contains("Todo")), (before, true));
    // Everything else stays open to others, and the run itself and a person may move the issue.
    ben.ok(&["set", "1", "--priority", "high", "--comment", "Seen too"]);
    anna.ok(&["set", "1", "--state", "backlog"]);
    anna.ok(&["set", "1", "--state", "todo"]);
    // Another session of the same member takes nothing back either, but the run itself does.
    let session = |name: &str, args: &[&str]| anna.command(args).env("TRK_SESSION", name).output().unwrap();
    assert!(session("one", &["next", "1"]).status.success());
    assert!(session("one", &["set", "1", "--met", "1"]).status.success());
    let refused = session("another", &["undo", "1"]);
    let error = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(!refused.status.success() && error.contains("anna works on PAY-1"), "{error}");
    assert!(session("one", &["undo", "1"]).status.success());
    ben.person().ok(&["set", "1", "--state", "canceled"]);
}

#[test]
fn is_21_a_part_of_a_held_batch_names_the_batch_and_common_points_count_too() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "codex");
    world.joins(&anna, "nora", "").ok(&["points", "--add", "Notes written"]);
    for title in ["One", "Two"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["batch", "Both", "1", "2"]);
    anna.ok(&["set", "3", "--state", "todo"]);
    anna.ok(&["next", "3"]);
    for change in [["--met", "P1"], ["--state", "backlog"]] {
        ben.fails(1, &["set", "1", change[0], change[1]], &["anna works on PAY-1 as part of PAY-3", "trk next PAY-3 --take-over", "trk release PAY-3"]);
    }
    // Without a change there is nothing to say about an issue, also for whoever holds one.
    anna.fails(2, &["set", "1"], &["nothing to change"]);
}

/// Every later command would refuse the entry, and after a move the old tracker is closed.
#[test]
fn tr_16_a_setting_of_another_backend_is_refused_before_anything_is_created() {
    let (_world, anna) = World::new("sqlite");
    let before = fs::read_to_string(anna.folder.join(".trk/local.toml")).unwrap();
    anna.fails(2, &["init", "other", "--key", "OTH", "--backend", "sqlite", "--branch", "foo"], &["branch", "--backend sqlite"]);
    anna.fails(2, &["init", "other", "--key", "OTH", "--backend", "git", "--allow-http"], &["allow_http", "--backend git"]);
    anna.fails(2, &["move", "main", "other", "--backend", "sqlite", "--branch", "zz"], &["branch"]);
    assert_eq!(fs::read_to_string(anna.folder.join(".trk/local.toml")).unwrap(), before);
    anna.ok(&["new", "Still open"]);
}

#[test]
fn is_06_an_agent_learns_that_it_lost_its_claim_and_its_notes_survive() {
    for kind in ["git", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "codex");
        anna.ok(&["new", "a", "--state", "todo"]);
        anna.ok(&["next"]);
        anna.ok(&["note", "1", "half of it works"]);
        ben.ok(&["release", "1"]);
        assert!(ben.ok(&["next"]).starts_with("PAY-1 In Progress ben"));
        anna.fails(1, &["finish", "1", "done"], &["no longer holds PAY-1", "ben", "Stop working"]);
        let shown = ben.ok(&["show", "1", "--fresh"]);
        assert!(shown.contains("anna (claude): Note that arrived after the run had ended: half of it works"), "{shown}");
        // Nobody can write for a run on another machine.
        anna.fails(1, &["note", "1", "again"], &["no longer holds"]);
        world.joins(&anna, "carl", "").fails(1, &["stuck", "1", "x"], &["held by ben"]);
    }
}

#[test]
fn a_description_changed_by_somebody_else_is_not_overwritten() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--description", "first"]);
    anna.ok(&["show", "1"]);
    ben.ok(&["show", "1"]);
    ben.ok(&["set", "1", "--description", "by ben"]);
    // The copy knows the new text by now, but Anna was never shown it.
    anna.ok(&["ls", "--all", "--fresh"]);
    anna.fails(1, &["set", "1", "--description", "by anna"], &["is not the one you have read", "by ben"]);
    // The refusal has shown it, so no further reading is needed.
    anna.ok(&["set", "1", "--description", "by both"]);
    anna.ok(&["set", "1", "--description", "by both again"]);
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

/// TR-01, TR-03 and the first tracker as default.
#[test]
fn tr_01_tr_03_trackers_do_not_touch_each_other() {
    let (_world, anna) = World::new("git");
    anna.ok(&["init", "experiments", "--key", "EXP", "--branch", "trk-experiments"]);
    anna.ok(&["init", "private", "--key", "MY", "--backend", "sqlite"]);
    anna.ok(&["new", "in main", "--state", "todo"]);
    anna.fails(1, &["show", "EXP-1"], &["EXP-1 is in \"experiments\", active is \"main\""]);
    anna.fails(1, &["show", "ABC-1"], &["not in this tracker", "PAY-1"]);
    for (name, key) in [("experiments", "EXP"), ("private", "MY")] {
        assert!(anna.ok(&["use", name]).starts_with(&format!("active: {name}\n")));
        assert_eq!(anna.ok(&["ls", "--all"]), "no issue matches\n");
        assert_eq!(anna.ok(&["new", "other", "--state", "todo", "--criterion", "Builds"]), format!("{key}-1 Todo  other\n1 \"done when\" point\n"));
    }
    anna.ok(&["next"]);
    let left = anna.ok(&["use", "main"]);
    assert!(left.contains("still claimed from here in \"private\": MY-1"), "{left}");
    assert_eq!(anna.ok(&["ls", "--all"]), "PAY-1 Todo  in main\n");
    assert_eq!(anna.ok(&["use"]), "  experiments EXP\n* main PAY\n  private MY  this working copy only\n");
    // Nothing of this belongs to the code.
    assert_eq!(git(&anna.folder, &["status", "--short", "-uall"]), "?? .trk/.gitignore\n?? .trk/config.toml");
}

#[test]
fn tr_02_the_active_tracker_is_chosen_in_order_and_never_guessed() {
    let (_world, anna) = World::new("git");
    anna.ok(&["init", "experiments", "--key", "EXP", "--branch", "trk-experiments"]);
    let active = |tracker: Option<&str>| {
        let mut command = anna.command(&["use"]);
        if let Some(name) = tracker {
            command.env("TRK_TRACKER", name);
        }
        let output = command.output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    assert!(active(None).contains("* main"));
    anna.ok(&["use", "experiments"]);
    assert!(active(None).contains("* experiments"));
    assert!(active(Some("main")).contains("* main"));
    let before = files(&anna.folder.join(".trk")).iter().map(|f| fs::read(f).unwrap()).collect::<Vec<_>>();
    let output = anna.command(&["new", "a"]).env("TRK_TRACKER", "mian").output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(output.status.code() == Some(1) && text.contains("no tracker \"mian\". Available: experiments, main"), "{text}");
    anna.fails(1, &["use", "mian"], &["experiments, main"]);
    assert_eq!(files(&anna.folder.join(".trk")).iter().map(|f| fs::read(f).unwrap()).collect::<Vec<_>>(), before);
}

#[test]
fn tr_05_working_copies_of_one_clone_can_use_different_trackers() {
    let (world, anna) = World::new("git");
    anna.ok(&["init", "experiments", "--key", "EXP", "--branch", "trk-experiments"]);
    let second = world.root.0.join("second");
    git(&anna.folder, &["worktree", "add", "-q", "--detach", second.to_str().unwrap()]);
    fs::create_dir(second.join(".trk")).unwrap();
    fs::copy(anna.folder.join(".trk/config.toml"), second.join(".trk/config.toml")).unwrap();
    let other = Desk { folder: second, home: anna.home.clone(), ..anna };
    other.ok(&["use", "experiments"]);
    assert_eq!(other.ok(&["new", "b"]), "EXP-1 Backlog  b\n");
    assert_eq!(anna.ok(&["new", "a"]), "PAY-1 Backlog  a\n");
    // A claim belongs to the clone, so an agent may move to another working copy of it.
    anna.ok(&["set", "1", "--state", "todo"]);
    anna.ok(&["next"]);
    other.ok(&["use", "main"]);
    assert!(other.ok(&["note", "1", "from there"]).starts_with("PAY-1 noted"));
}

/// TR-06 and SQ-05: there and back again with everything in place.
#[test]
fn tr_06_sq_05_a_moved_tracker_keeps_everything_and_closes_the_old_one() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["label", "bug"]);
    anna.ok(&["new", "a", "--state", "todo", "--label", "bug", "--description", "text"]);
    anna.ok(&["next"]);
    anna.fails(1, &["move", "main", "elsewhere", "--backend", "sqlite", "--path", "b.db"], &["PAY-1 by anna"]);
    anna.ok(&["note", "1", "kept"]);
    anna.ok(&["finish", "1", "done"]);
    let seen = anna.ok(&["show", "1", "--history"]);
    let old = fs::read_to_string(anna.folder.join(".trk/local.toml")).unwrap();
    let reply = anna.ok(&["move", "main", "elsewhere", "--backend", "sqlite", "--path", "b.db"]);
    assert!(reply.starts_with("moved \"main\" to \"elsewhere\""), "{reply}");
    // The recent copy is of the closed place.
    anna.ok(&["ls", "--ready"]);
    assert_eq!(anna.ok(&["show", "1", "--history"]), seen);
    assert_eq!(anna.ok(&["new", "b"]), "PAY-2 Backlog  b\n");
    let new = fs::read_to_string(anna.folder.join(".trk/local.toml")).unwrap();
    fs::write(anna.folder.join(".trk/local.toml"), old).unwrap();
    anna.fails(1, &["new", "c"], &["has moved to \"elsewhere\"", "closed"]);
    fs::write(anna.folder.join(".trk/local.toml"), new).unwrap();
    // A target that exists already must not cost the source anything.
    anna.fails(1, &["move", "elsewhere", "again", "--backend", "sqlite", "--path", "b.db"], &["a tracker in that place already", "still open"]);
    assert_eq!(anna.ok(&["new", "c"]), "PAY-3 Backlog  c\n");
}

#[test]
fn gb_10_cl_25_tracker_placement_keeps_the_same_project_view() {
    for separate in [false, true] {
        let world = World { kind: "git", server: None, root: Folder::new() };
        let anna = world.desk("anna", "");
        let code = world.root.0.join("remote.git");
        let remote = if separate { "tasks" } else { "origin" };
        let branch = if separate { "board" } else { "trk" };
        let store = if separate { world.root.0.join("tasks.git") } else { code.clone() };
        let add_remote = |desk: &Desk| {
            git(&desk.folder, &["remote", "add", "tasks", &format!("file://{}", store.display())]);
        };
        let main = git(&code, &["rev-parse", "main"]);
        let init = if separate {
            git(&world.root.0, &["init", "--bare", "-q", "tasks.git"]);
            add_remote(&anna);
            anna.ok(&["init", "--key", "PAY", "--remote", remote, "--branch", branch])
        } else {
            anna.ok(&["init", "--key", "PAY"])
        };
        let created = anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "Builds"]);
        assert_eq!(created, "PAY-1 Todo  Refund\n1 \"done when\" point\n");
        let ben = world.joins(&anna, "ben", "codex");
        if separate {
            let (code, error) = ben.run(&["next"]);
            assert_eq!(code, 1, "{error}");
            assert!(error.contains("tasks") && error.contains("git remote add") && error.len() <= 180, "{error}");
            add_remote(&ben);
        }
        let status = git(&ben.folder, &["status", "--short"]);
        let claim = ben.ok(&["next"]);
        assert_eq!(claim, "PAY-1 In Progress ben  Refund\ndone when: [ ]1 Builds\n");
        let rendered = ben.folder.join(".trk/issues/PAY-1-refund.md");
        assert!(fs::read_to_string(&rendered).unwrap().contains("assignee: ben"));
        assert!(rendered.metadata().unwrap().permissions().readonly());
        assert_eq!(git(&ben.folder, &["status", "--short"]), status);
        assert!(anna.ok(&["show", "1", "--fresh"]).contains("PAY-1 In Progress ben"));
        assert_eq!(git(&code, &["rev-parse", "main"]), main);
        assert_eq!(git(&store, &["rev-list", "--count", branch]), "3");
        if separate {
            assert_eq!(git(&code, &["for-each-ref", "--format=%(refname)", "refs/heads"]), "refs/heads/main");
        }
        let access = init.lines().nth(1).unwrap();
        assert!(access.contains(&format!("{remote}/{branch}")) && access.contains("tracker repository") && access.len() <= 190, "{access}");
    }
}

#[test]
fn an_existing_tracker_is_added_only_on_request_and_with_the_right_key() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "a"]);
    let ben = world.desk("ben", "");
    ben.fails(1, &["ls"], &["no tracker here", "trk init"]);
    ben.fails(1, &["init", "--key", "PAY"], &["--existing"]);
    ben.fails(1, &["init", "--key", "OTHER", "--existing"], &["has the key PAY, not OTHER"]);
    ben.ok(&["init", "--key", "PAY", "--existing"]);
    assert_eq!(ben.ok(&["ls", "--all"]), "PAY-1 Backlog  a\n");
    // A configuration that names another key points at somebody else's tracker.
    let config = ben.folder.join(".trk/config.toml");
    fs::write(&config, fs::read_to_string(&config).unwrap().replace("PAY", "OTHER")).unwrap();
    ben.fails(1, &["new", "b"], &["expects a tracker with the key OTHER", "PAY"]);
}

/// A token in the versioned file would reach everybody, and a changed address there must not get the token of another one.
#[test]
fn tokens_come_only_from_the_users_own_configuration() {
    let (world, anna) = World::new("server");
    let config = anna.folder.join(".trk/config.toml");
    let good = fs::read_to_string(&config).unwrap();
    assert!(!good.contains("token"), "{good}");
    fs::write(&config, good.replace("/product", "/other")).unwrap();
    anna.fails(1, &["ls"], &["no token for", "/other", "[tokens]"]);
    fs::write(&config, format!("{good}token = \"trk_x\"\n")).unwrap();
    anna.fails(1, &["ls"], &["remove the token"]);
    drop(world);
}

#[test]
fn nothing_is_left_behind_after_commands_with_a_known_result() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["next"]);
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.fails(1, &["next", "1"], &["held by anna"]);
    anna.fails(1, &["new", "b", "--label", "none"], &["unknown label"]);
    assert_eq!(files(&anna.data()).iter().filter(|f| f.parent().unwrap().ends_with("attempts")).count(), 0);
}

/// The commands that no other test runs on all three.
#[test]
fn managing_works_with_every_backend() {
    for kind in BACKENDS {
        let (world, anna) = World::new(kind);
        assert_eq!(anna.ok(&["label", "bug", "Docs"]), "Docs\nbug\n", "{kind}");
        for title in ["a", "b", "c", "d"] {
            anna.ok(&["new", title, "--state", "todo"]);
        }
        anna.ok(&["set", "1", "--title", "A", "--label", "bug,docs", "--not-label", "docs", "--blocked-by", "2", "--link", "https://example.invalid/x"]);
        anna.ok(&["set", "2", "--criteria", "one\ntwo", "--priority", "2", "--relates", "3"]);
        anna.fails(1, &["next", "1"], &["PAY-1 is blocked by PAY-2"]);
        assert_eq!(anna.ok(&["ls", "--ready", "--fresh"]), "PAY-2 Todo High  b\nPAY-3 Todo  c\nPAY-4 Todo  d\n", "{kind}");
        assert_eq!(anna.ok(&["set", "4", "--duplicate-of", "3"]), "PAY-4 Duplicate  d\nduplicate of PAY-3 Todo\n");
        assert!(anna.ok(&["next", "3"]).starts_with("PAY-3 In Progress anna"));
        assert_eq!(anna.ok(&["release", "3"]), "PAY-3 Todo\n");
        let shown = anna.ok(&["show", "1"]);
        assert!(shown.contains("blocked by PAY-2 Todo; labels bug\nother https://example.invalid/x\n"), "{kind}: {shown}");
        assert_eq!(anna.ok(&["ls", "a"]), "PAY-1 Todo  A (waits for PAY-2)\n");
        let before = anna.ok(&["ls", "--all", "--json", "number,title,state,labels,history"]);
        anna.ok(&["compact"]);
        assert_eq!(anna.ok(&["ls", "--all", "--fresh", "--json", "number,title,state,labels,history"]), before, "{kind}");
        drop(world);
    }
}

/// SQ-05 between different kinds of storage, and that the others get to the new place with the project's configuration.
#[test]
fn sq_05_a_tracker_moves_from_git_to_a_server_to_a_file_and_back() {
    let (_first, anna) = World::new("git");
    anna.ok(&["new", "a", "--state", "todo", "--criterion", "x"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "kept", "--met", "1"]);
    anna.ok(&["finish", "1", "done"]);
    let seen = anna.ok(&["show", "1", "--history"]);
    let data = anna.home.join("server");
    let server = serve(&data, "127.0.0.1:0");
    let url = format!("{}/team", server.address);
    fs::write(anna.home.join("config/trk/config.toml"), format!("[tokens]\n\"{url}\" = \"{}\"\n", add_member(&data, "anna"))).unwrap();
    anna.ok(&["move", "main", "team", "--backend", "server", "--url", &url, "--timeout-seconds", "300"]);
    assert_eq!(anna.ok(&["show", "1", "--history"]), seen);
    anna.ok(&["move", "team", "alone", "--backend", "sqlite"]);
    assert_eq!(anna.ok(&["show", "1", "--history"]), seen);
    anna.ok(&["move", "alone", "again", "--branch", "trk-again"]);
    assert_eq!(anna.ok(&["show", "1", "--history"]), seen);
    assert_eq!(anna.ok(&["use"]), "* again PAY\n");
}

/// The findings of the review on 2026-12-27, each as the sequence that went wrong.
fn session(desk: &Desk, id: &str, arguments: &[&str]) -> (i32, String) {
    let output = desk.command(arguments).env("TRK_SESSION", id).output().unwrap();
    (output.status.code().unwrap(), String::from_utf8(output.stdout).unwrap())
}

#[test]
fn cl_03_a_failed_repetition_does_not_forget_the_first_attempt() {
    let (world, anna) = World::new("git");
    let (remote, gone) = (world.root.0.join("remote.git"), world.root.0.join("gone.git"));
    for command in [&["new", "Refund", "--state", "todo"][..], &["next"]] {
        killed_before_the_reply(&world, &anna, command);
        fs::rename(&remote, &gone).unwrap();
        let (code, text) = anna.run(command);
        assert!(code != 0 && text.contains("not known whether"), "{code} {text}");
        fs::rename(&gone, &remote).unwrap();
        assert!(anna.ok(command).starts_with("PAY-1 "));
    }
    assert_eq!(anna.ok(&["ls", "--fresh"]).lines().count(), 1);
    assert!(anna.ok(&["note", "1", "mine"]).starts_with("PAY-1 noted"));
}

/// Kills `trk next` at many moments. Whatever the agent did not get to read must be what it gets next.
#[test]
fn cl_03_no_moment_of_a_kill_loses_a_claim() {
    let (_world, anna) = World::new("sqlite");
    for title in 0..12 {
        anna.ok(&["new", &title.to_string(), "--state", "todo"]);
    }
    let mut told = Vec::new();
    for delay in 0..6 {
        let mut child = anna.command(&["next"]).spawn().unwrap();
        // The attempt appears first and goes last, so this covers the whole claim.
        let start = Instant::now();
        while files(&anna.data()).iter().all(|f| !f.parent().unwrap().ends_with("attempts"))
            && start.elapsed() < Duration::from_secs(5)
            && child.try_wait().unwrap().is_none()
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(delay * 6));
        let _ = child.kill();
        told.extend(String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap().split(' ').next().filter(|n| !n.is_empty()).map(str::to_owned));
        told.push(anna.ok(&["next"]).split(' ').next().unwrap().to_owned());
    }
    told.sort();
    let claimed = anna.ok(&["ls", "--state", "in progress", "--json", "name"]).matches("PAY-").count();
    told.dedup();
    assert_eq!(told.len(), claimed, "claimed but never told: only {told:?}");
}

/// Subagents of Claude Code have the session ID of their parent (2.1.358, seen on 2026-12-30).
#[test]
fn is_03_is_06_subagents_with_one_session_id_never_claim_the_same_issue() {
    for kind in ["git", "sqlite"] {
        let (_world, desk) = World::new(kind);
        for title in ["One", "Two", "Three"] {
            desk.ok(&["new", title, "--state", "todo"]);
        }
        let next = || desk.command(&["next", "--json", "name"]).env("TRK_SESSION", "parent").stdout(std::process::Stdio::piped()).spawn().unwrap();
        let both = [next(), next()].map(|child| String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap());
        assert!(both.iter().all(|reply| reply.contains("PAY-")) && both[0] != both[1], "{both:?}");
        let run = |session: &str, args: &[&str]| desk.command(args).env("TRK_SESSION", session).output().unwrap();
        let again = run("parent", &["next", "1"]);
        assert!(!again.status.success(), "{again:?}");
        // One with a session of its own is protected from its siblings and its parent.
        assert!(run("child", &["next", "3"]).status.success());
        assert!(!run("parent", &["finish", "3", "Not mine"]).status.success());
        assert!(run("child", &["finish", "3", "Mine"]).status.success());
    }
}

#[test]
fn is_06_sessions_in_one_clone_do_not_write_into_each_others_runs() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    assert_eq!(session(&anna, "A", &["next"]).0, 0);
    // A person beside the agent: reading must not take away the agent's news.
    anna.ok(&["comment", "1", "stop, use the other API"]);
    anna.ok(&["show", "1"]);
    let (_, reply) = session(&anna, "A", &["note", "1", "going on"]);
    assert!(reply.contains("stop, use the other API"), "{reply}");
    anna.ok(&["release", "1"]);
    assert_eq!(session(&anna, "B", &["next"]).0, 0);
    for command in [&["note", "1", "x"][..], &["finish", "1", "done by A"], &["stuck", "1", "why"]] {
        let (code, reply) = session(&anna, "A", command);
        assert!(code == 1 && (reply.contains("no longer holds PAY-1") || reply.contains("another session")), "{reply}");
    }
    let (code, reply) = session(&anna, "C", &["finish", "1", "done by C"]);
    assert!(code == 1 && reply.contains("another session") && reply.contains("trk next PAY-1 --take-over"), "{reply}");
    // The person at the terminal may.
    assert_eq!(anna.ok(&["finish", "1", "done by hand"]), "PAY-1 Review\n");
    assert!(!anna.ok(&["show", "1"]).contains("done by A"));
}

#[test]
fn cl_07_repeating_a_command_does_not_undo_what_others_did_since() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    for command in [&["release", "1"][..], &["set", "1", "--state", "todo", "--assignee", "none"], &["answer", "1", "use the new one"]] {
        if command[0] == "answer" {
            anna.ok(&["next"]);
            anna.ok(&["stuck", "1", "which API?"]);
        } else {
            anna.ok(&["next"]);
        }
        killed_before_the_reply(&world, &anna, command);
        ben.ok(&["set", "1", "--assignee", "none"]);
        assert!(ben.ok(&["next"]).starts_with("PAY-1 In Progress ben"));
        let reply = anna.ok(command);
        assert!(reply.starts_with("PAY-1 In Progress") && reply.contains("was already stored"), "{command:?}: {reply}");
        ben.ok(&["note", "1", "still mine"]);
        ben.ok(&["release", "1"]);
    }
    // A program can name the run, and that of another one is something else.
    let run = || {
        serde_json::from_str::<serde_json::Value>(&anna.ok(&["show", "1", "--json", "runs"])).unwrap()["runs"].as_array().unwrap().last().unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    anna.ok(&["next"]);
    killed_before_the_reply(&world, &anna, &["release", "1", "--run", &run()]);
    anna.ok(&["next"]);
    let reply = anna.ok(&["release", "1", "--run", &run()]);
    assert!(reply.starts_with("PAY-1 Todo"), "{reply}");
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
fn notes_without_a_text_also_survive_a_lost_claim() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo", "--criterion", "covers JPY"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--plan", "reproduce", "--plan", "fix", "--tick", "1", "--met", "1"]);
    ben.ok(&["release", "1"]);
    anna.fails(1, &["finish", "1", "x"], &["no longer holds"]);
    let shown = anna.ok(&["show", "1"]);
    assert!(shown.contains("plan: [x]1 reproduce  [ ]2 fix") && shown.contains("met: covers JPY"), "{shown}");
}

#[test]
fn a_move_is_never_undone_by_repeating_it() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    ben.ok(&["next"]);
    ben.ok(&["note", "1", "written before the move"]);
    anna.ok(&["release", "1"]);
    let to = ["move", "main", "second", "--branch", "trk-two"];
    anna.ok(&to);
    anna.ok(&["new", "b", "--state", "todo"]);
    ben.fails(1, &["next"], &["has moved to \"second\""]);
    // Ben does not wait for the new configuration and repeats the move.
    assert!(ben.ok(&to).contains("second"));
    assert_eq!(ben.ok(&["ls", "--fresh"]), "PAY-1 Todo  a\nPAY-2 Todo  b\n");
    ben.ok(&["comment", "2", "hello"]);
    assert!(anna.ok(&["show", "1", "--fresh"]).contains("written before the move"));
    // Another target than the one it has moved to does not open it either.
    let carl = world.desk("carl", "");
    carl.ok(&["init", "--key", "PAY", "--existing"]);
    carl.fails(1, &["move", "main", "second", "--branch", "trk-three-is-code"], &["has moved"]);
    carl.fails(1, &["new", "c"], &["has moved to \"second\""]);
}

#[test]
fn a_killed_move_is_continued_by_the_same_command() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "a"]);
    let to = ["move", "main", "second", "--branch", "trk-two"];
    killed_before_the_reply(&world, &anna, &to);
    anna.fails(1, &["new", "b"], &["has moved to \"second\"", "repeat"]);
    anna.ok(&to);
    assert_eq!(anna.ok(&["ls", "--all"]), "PAY-1 Backlog  a\n");
    anna.ok(&["new", "b"]);
}

#[test]
fn a_move_keeps_what_is_active_and_what_is_the_default() {
    let (_world, anna) = World::new("git");
    anna.ok(&["init", "private", "--key", "MY", "--backend", "sqlite"]);
    anna.ok(&["use", "private"]);
    anna.ok(&["move", "private", "private2", "--backend", "sqlite", "--path", "p2.db"]);
    assert_eq!(anna.ok(&["use"]), "  main PAY\n* private2 MY  this working copy only\n");
    anna.ok(&["move", "main", "main2", "--branch", "trk-two"]);
    assert!(anna.ok(&["use"]).contains("* private2"));
    assert!(fs::read_to_string(anna.folder.join(".trk/config.toml")).unwrap().starts_with("default = \"main2\"\n"));
}

#[test]
fn a_batch_keeps_its_parts_while_it_is_worked_on() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b", "c"] {
        anna.ok(&["new", title]);
    }
    anna.ok(&["set", "3", "--blocked-by", "2"]);
    anna.ok(&["set", "2", "--blocked-by", "1"]);
    anna.ok(&["batch", "all", "1", "2", "3", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.fails(1, &["set", "1", "--parent", "none"], &["PAY-4", "anna", "trk release PAY-4"]);
    anna.fails(1, &["set", "4", "--batch", "false"], &["trk release PAY-4"]);
    // PAY-3 waits for PAY-2 and cannot be done in this batch either.
    let reply = anna.ok(&["stuck", "2", "which one?"]);
    assert!(reply.contains("PAY-2 Needs Attention\nPAY-3 Todo\n"), "{reply}");
    anna.ok(&["release", "4"]);
    anna.ok(&["answer", "2", "the first"]);
    assert_eq!(anna.ok(&["ls", "--ready"]), "PAY-4 Todo batch  all\n");
    // Dropped and wanted again: the work must be in it.
    anna.ok(&["set", "4", "--state", "canceled"]);
    anna.ok(&["set", "4", "--state", "todo"]);
    assert!(anna.ok(&["show", "4"]).contains("PAY-1 Todo  a\n"));
    // A part of a closed batch is an ordinary issue.
    anna.ok(&["set", "4", "--state", "canceled"]);
    anna.ok(&["set", "1", "--state", "todo", "--priority", "urgent"]);
    assert!(anna.ok(&["next"]).starts_with("PAY-1 In Progress"));
    anna.ok(&["set", "1", "--priority", "low"]);
}

#[test]
fn names_from_the_project_cannot_leave_the_data_folder() {
    let (world, anna) = World::new("sqlite");
    let config = anna.folder.join(".trk/config.toml");
    let before = files(&world.root.0).len();
    for text in ["[trackers.\"../../../outside/x\"]\nkey = \"OUT\"\n", "[trackers.x]\nkey = \"../../out\"\nbackend = \"sqlite\"\n"] {
        fs::write(&config, format!("default = \"x\"\n{text}")).unwrap();
        anna.fails(1, &["ls"], &["configuration", "is not a"]);
    }
    assert_eq!(files(&world.root.0).len(), before + 1);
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

/// CL-03 without luck: the reply cannot be delivered, so the agent never hears of the claim.
#[test]
fn cl_03_a_claim_nobody_could_read_is_given_again() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    let mut child = anna.command(&["next"]).spawn().unwrap();
    drop(child.stdout.take());
    child.wait().unwrap();
    assert!(anna.ok(&["next"]).starts_with("PAY-1 In Progress"));
    assert!(anna.ok(&["next"]).starts_with("PAY-2 In Progress"));
}

/// The host accepts changes to the old tracker but refuses the new one.
#[test]
fn a_failed_move_opens_the_old_tracker_only_if_it_closed_it() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "a"]);
    let hook = world.root.0.join("remote.git/hooks/pre-receive");
    let refuse = || {
        program(&hook, "#!/bin/sh\nwhile read -r old new ref; do case \"$ref\" in */trk-two) echo 'no new branches here' >&2; exit 1;; esac; done\n");
    };
    let to = ["move", "main", "second", "--branch", "trk-two"];
    refuse();
    anna.fails(1, &to, &["no new branches here", "the old tracker is open again"]);
    assert_eq!(anna.ok(&["new", "b"]), "PAY-2 Backlog  b\n");
    fs::remove_file(&hook).unwrap();
    // Closed by a command that was interrupted: somebody else may be continuing it at this moment.
    killed_before_the_reply(&world, &anna, &to);
    refuse();
    anna.fails(1, &to, &["no new branches here", "stays closed"]);
    anna.fails(1, &["new", "c"], &["has moved to \"second\""]);
    fs::remove_file(&hook).unwrap();
    anna.ok(&to);
    assert_eq!(anna.ok(&["ls", "--all"]).lines().count(), 2);
}

#[test]
fn cl_24_a_note_refreshes_an_old_copy_and_confirms_new_numbers() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo", "--criterion", "one"]);
    anna.ok(&["next"]);
    ben.ok(&["set", "1", "--criterion", "two"]);
    anna.fails(1, &["note", "1", "--met", "1,2"], &["2 was not in the list", "[ ]2 two"]);
    assert_eq!(anna.ok(&["note", "1", "--met", "1,2"]), "PAY-1 done when 2/2\n");
    ben.ok(&["set", "1", "--criterion", "three"]);
    anna.ok(&["note", "1", "--met", "2"]);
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

/// Whoever sets a project up gets the few lines that save every later agent the help.
#[test]
fn the_first_tracker_comes_with_instructions_for_agents() {
    let (_world, anna) = World::new("sqlite");
    let second = anna.ok(&["init", "other", "--key", "EXP", "--backend", "sqlite"]);
    assert!(!second.contains("trk finish"), "{second}");
    let instructions = include_str!("../../src/cli/agent-instructions.md");
    // 1,000 until the owner preferred a complete rule to a shorter one (2026-12-31). 1,200 until two agents in Codex recorded what was asked for
    // and were refused when they wanted to start it (2027-01-01): 40 tokens in each session are less than one refused call.
    assert!(instructions.len() < 1_350 && instructions.contains("--state todo"), "{} bytes, paid for in every session", instructions.len());
    for command in ["trk next", "--take-over", "trk finish ID", "--met", "trk stuck ID", "trk note ID", "trk ls", "trk new", "trk show", "trk create-many"] {
        assert!(instructions.contains(command), "{command}");
    }
}

/// Found by an agent on 2026-12-27: it could not see that a dead session still held the issue, and between `release` and `next` anybody could have claimed it.
#[test]
fn is_06_a_session_takes_over_from_a_dead_one_in_one_step() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    session(&anna, "old", &["next"]);
    session(&anna, "old", &["note", "1", "half done", "--plan", "one", "--plan", "two", "--tick", "1", "--next", "do two"]);
    let (_, seen) = session(&anna, "new", &["show", "1"]);
    assert!(seen.ends_with("claimed by another session in this clone. If it has ended: trk next PAY-1 --take-over\n"), "{seen}");
    assert!(!session(&anna, "old", &["show", "1"]).1.contains("another session"));
    let (code, refused) = session(&anna, "new", &["finish", "1", "done"]);
    assert!(code == 1 && refused.contains("trk next PAY-1 --take-over"), "{refused}");
    let (code, taken) = session(&anna, "new", &["next", "1", "--take-over"]);
    assert!(
        code == 0 && taken.contains("half done") && taken.contains("plan 1/2") && taken.contains("next: do two") && !taken.contains("another session"),
        "{taken}"
    );
    let (code, late) = session(&anna, "old", &["finish", "1", "done"]);
    assert!(code == 1 && late.contains("Stop working on it"), "{late}");
    // On another machine nobody can know whether that session has ended.
    assert!(ben.ok(&["show", "1", "--fresh"]).contains("claimed by anna on "));
    ben.fails(1, &["next", "1", "--take-over"], &["held by anna", "trk release PAY-1"]);
    assert_eq!(session(&anna, "new", &["finish", "1", "done"]).0, 0);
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
    for text in [&help, include_str!("../../src/cli/agent-instructions.md")] {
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

/// A run that has ended says nothing about who holds the issue now.
#[test]
fn is_03_a_repeated_claim_does_not_hand_out_what_somebody_else_holds() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    killed_before_the_reply(&world, &anna, &["next"]);
    ben.ok(&["release", "1"]);
    ben.ok(&["next", "1"]);
    let reply = anna.ok(&["next"]);
    assert!(reply.starts_with("nothing is ready"), "{reply}");
}

#[test]
fn cl_33_cl_27_only_the_criteria_in_the_delivered_projection_set_the_order() {
    for source in [&["show", "2", "1"][..], &["ls", "--all"]] {
        let (_world, anna) = World::new("sqlite");
        anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "EUR"]);
        anna.ok(&["new", "Another"]);
        let selected = [source, &["--json", "name,criteria"]].concat();
        assert!(session(&anna, "observer", &selected).1.contains("EUR"));
        anna.ok(&["set", "1", "--criteria", "EUR\nUSD"]);
        assert_eq!(session(&anna, "observer", &["show", "2", "1", "--json", "title"]).0, 0);
        let (code, reply) = session(&anna, "observer", &["set", "1", "--not-criterion", "1"]);
        assert_eq!(code, 0, "{reply}");
        let remaining: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "criteria"])).unwrap();
        assert_eq!(remaining["criteria"][0]["text"], "EUR", "{source:?}: {remaining}");
    }
}

#[test]
fn cl_24_cl_27_cl_33_bu_16_terminal_members_keep_separate_orders_and_descriptions() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    let anna = anna.person();
    anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "EUR", "--description", "USD only"]);
    anna.ok(&["new", "Other"]);
    let read = anna.ok(&["show", "2", "1", "--json", "number,criteria,description"]);
    ben.ok(&["show", "1"]);
    ben.ok(&["set", "1", "--criteria", "EUR\nUSD", "--description", "Both"]);
    let edit = anna.ok(&["set", "1", "--met", "1"]);
    assert!(edit.contains("[ ]1 EUR  [x]2 USD"), "{edit}");
    assert!(read.len() + edit.len() <= 300, "{read}{edit}");
    anna.fails(1, &["set", "1", "--description", "Checked"], &["Both"]);
    anna.ok(&["set", "1", "--description", "Checked"]);
    ben.fails(1, &["set", "1", "--description", "Revised"], &["Checked"]);
}

#[test]
fn cl_24_cl_33_an_older_terminal_read_invalidates_only_terminal_evidence() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "EUR"]);
    ben.ok(&["show", "1"]);
    assert_eq!(session(&anna, "worker", &["show", "1"]).0, 0);
    let db = pending_db(&anna);
    db.execute_batch(r#"INSERT INTO shown VALUES (1,'','',NULL,'["EUR","USD"]',unixepoch());"#).unwrap();
    for desk in [&anna, &ben] {
        desk.fails(1, &["set", "1", "--met", "1"], &["[ ]1 USD"]);
    }
    assert_eq!(session(&anna, "worker", &["set", "1", "--met", "1"]).0, 0);
    db.execute_batch("UPDATE shown SET at=unixepoch() WHERE issue=1").unwrap();
    anna.fails(1, &["set", "1", "--met", "1"], &["[x]1 USD"]);
    db.execute_batch("INSERT INTO receipts (issue, session, criteria, at) VALUES (1,'','[]',unixepoch());").unwrap();
    anna.fails(1, &["set", "1", "--met", "2"], &["[ ]2 EUR"]);
    db.execute_batch("UPDATE receipts SET at=unixepoch() WHERE issue=1 AND session=''").unwrap();
    anna.fails(1, &["set", "1", "--met", "2"], &["[ ]2 EUR"]);
}

#[test]
fn cl_33_explicit_selection_includes_closed_tasks_without_the_list_limit() {
    let (_world, anna) = World::new("sqlite");
    let issues: Vec<_> = (1..=51).map(|id| json!({"number":id,"state":"done","title":"Closed"})).collect();
    fs::write(anna.folder.join("issues.json"), json!({"issues":issues}).to_string()).unwrap();
    anna.ok(&["import", "issues.json"]);
    let ids = (1..=51).rev().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let selected: Vec<Value> = serde_json::from_str(&anna.ok(&["show", &ids, "--json", "number"])).unwrap();
    assert_eq!(selected, (1..=51).rev().map(|n| json!({"number":n})).collect::<Vec<_>>());
    let docs = anna.ok(&["show", "51", "50", "--markdown"]);
    assert!(docs.starts_with("# PAY-51 Closed") && docs.contains("\n# PAY-50 Closed") && !docs.contains("PAY-49"), "{docs}");
    let versions = anna.ok(&["show", "51", "50", "--versions"]);
    assert_eq!(versions, "PAY-51 has no earlier descriptions\nPAY-50 has no earlier descriptions\n");
}

#[test]
fn cl_33_cl_27_only_a_delivered_selection_counts_as_seen() {
    let (_world, anna) = World::new("sqlite");
    for id in ["One", "Two"] {
        anna.ok(&["new", id, "--state", "todo", "--description", "Use EUR"]);
    }
    let worker = |args: &[&str]| session(&anna, "worker", args);
    assert_eq!(worker(&["next", "1", "--json", "name"]).0, 0);
    assert_eq!(worker(&["next", "2", "--json", "name"]).0, 0);
    assert_eq!(worker(&["show", "1", "2", "--json", "number,criteria"]).0, 0);
    let writer = crate::kit::unreadable();
    let read = ["show", "1", "2", "--json", "description"];
    let lost = anna.command(&read).env("TRK_SESSION", "worker").stdout(writer).output().unwrap();
    assert!(lost.status.success());
    assert_eq!(worker(&["show", "1", "9", "--json", "description"]).0, 1);
    let check = ["finish", "1", "Checked"];
    let (code, refusal) = worker(&check);
    assert!(code == 1 && refusal.contains("Use EUR"), "{refusal}");
    assert_eq!(worker(&read).0, 0);
    assert_eq!(worker(&["finish", "2", "Checked"]).0, 0);
}

#[test]
fn cl_24_cl_32_a_concurrent_change_before_delivery_cannot_redirect_a_corrective_retry() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "USD"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "In progress"]);
    ben.ok(&["set", "1", "--criterion", "EUR"]);

    // The correction exists before the queued note is shared. Let a rival edit win that publication.
    let remote = world.root.0.join("remote.git");
    let hook = remote.join("hooks/pre-receive");
    let gate = remote.join("awaited");
    let release = remote.join("continue");
    program(&hook, "#!/bin/sh\nif mkdir awaited 2>/dev/null; then\n i=0\n while [ ! -f continue ] && [ $i -lt 600 ]; do sleep 0.05; i=$((i+1)); done\nfi\n");
    let mut child = anna.command(&["finish", "1", "Verified", "--met", "1"]).spawn().unwrap();
    let start = Instant::now();
    while !gate.exists() {
        assert!(start.elapsed() < Duration::from_secs(30) && child.try_wait().unwrap().is_none(), "the waiting note was not shared");
        std::thread::sleep(Duration::from_millis(20));
    }
    ben.ok(&["set", "1", "--criteria", "USD\nJPY"]);
    fs::write(release, "").unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let reply = String::from_utf8(output.stdout).unwrap();
    assert!(reply.contains("EUR") && reply.contains("--met 1,2") && !reply.contains("JPY"), "{reply}");
    anna.fails(1, &["finish", "1", "Verified", "--met", "1,2"], &["EUR", "gone", "JPY"]);
    let stored = ben.ok(&["show", "1", "--fresh"]);
    assert!(stored.contains("[ ]1 USD") && stored.contains("[ ]2 JPY") && stored.contains("In progress"), "{stored}");
    anna.ok(&["finish", "1", "Verified JPY", "--met", "1,2"]);
}

#[test]
fn cl_24_cl_32_a_lost_refusal_cannot_approve_a_later_addition() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "USD"]);
    anna.ok(&["next"]);
    let attempt = ["finish", "1", "Verified", "--met", "1,2"];
    let writer = crate::kit::unreadable();
    let status = anna.command(&attempt).stderr(writer.try_clone().unwrap()).stdout(writer).status().unwrap();
    assert_eq!(status.code(), Some(1));
    ben.ok(&["set", "1", "--criterion", "JPY"]);
    anna.fails(1, &attempt, &["2", "JPY"]);
    assert_eq!(ben.ok(&["show", "1", "--fresh"]).matches("[ ]").count(), 2);
    anna.ok(&attempt);
}

#[test]
fn cl_24_cl_32_bu_15_an_undelivered_first_order_cannot_approve_a_later_addition() {
    for verb in ["finish", "note", "set"] {
        let (_world, anna) = World::new("sqlite");
        anna.ok(&["new", "Refund", "--state", "todo"]);
        let work = |args: &[&str]| session(&anna, "worker", args);
        assert_eq!(work(&["next", "1", "--json", "name"]).0, 0);
        let mut attempt = vec![verb, "1"];
        if verb == "finish" {
            attempt.push("Checked");
        }
        attempt.extend(["--met", "1"]);
        let writer = crate::kit::unreadable();
        let status = anna.command(&attempt).env("TRK_SESSION", "worker").stderr(writer.try_clone().unwrap()).stdout(writer).status().unwrap();
        assert_eq!(status.code(), Some(1));
        anna.ok(&["set", "1", "--criterion", "JPY"]);
        let (code, refusal) = work(&attempt);
        assert!(code == 1 && refusal.contains("1 JPY") && refusal.len() <= 150, "{verb} {refusal}");
        let before = anna.ok(&["show", "1", "--fresh"]);
        assert!(before.contains("In Progress") && before.contains("[ ]1 JPY"), "{before}");
        assert_eq!(work(&attempt).0, 0);
        assert!(work(&["show", "1"]).1.contains("[x]1 JPY"));
    }
}

#[test]
fn cl_24_cl_33_new_part_news_is_a_read_only_on_delivery() {
    for lost in [false, true] {
        let (_world, anna) = World::new("sqlite");
        anna.ok(&["new", "Print", "--state", "todo", "--criterion", "USD", "--criterion", "EUR"]);
        anna.ok(&["batch", "Currency", "1", "--state", "todo"]);
        let work = |args: &[&str]| session(&anna, "worker", args);
        assert_eq!(work(&["show", "1"]).0, 0);
        anna.ok(&["set", "1", "--criteria", "EUR\nUSD", "--description", "New instructions"]);
        assert_eq!(work(&["next", "2", "--json", "name"]).0, 0);
        let note = ["note", "2", "Working"];
        if lost {
            let writer = crate::kit::unreadable();
            assert!(anna.command(&note).env("TRK_SESSION", "worker").stdout(writer).status().unwrap().success());
        }
        let (code, news) = work(&note);
        assert!(code == 0 && news.contains("new in this batch: PAY-1") && news.contains("1 EUR"), "{lost} {news}");
        assert_eq!(work(&["note", "1", "--met", "1"]).0, 0);
        let seen = anna.ok(&["show", "1"]);
        assert!(seen.contains("[x]1 EUR  [ ]2 USD"), "{seen}");
        assert_eq!(work(&["finish", "1", "Printed", "--met", "2"]).0, 0);
    }
}

#[test]
fn cl_24_a_plan_number_error_cannot_change_criterion_order() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "USD", "--criterion", "JPY"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--plan", "JPY", "--plan", "USD"]);
    ben.ok(&["set", "1", "--criteria", "JPY\nUSD"]);
    anna.fails(1, &["note", "1", "--tick", "3"], &["plan", "1 JPY"]);
    anna.ok(&["note", "1", "--met", "1"]);
    let stored = anna.ok(&["show", "1"]);
    assert!(stored.contains("done when: [ ]1 JPY  [x]2 USD"), "{stored}");
}

#[test]
fn cl_33_an_offline_miss_cannot_be_reported_as_absent() {
    let (mut world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Cached"]);
    ben.ok(&["new", "Unseen"]);
    drop(world.server.take());
    for args in [&["show", "2"][..], &["show", "2", "--fresh", "--json", "name"], &["show", "1", "2"], &["show", "2", "1", "--fresh"], &["impact", "2"]] {
        let (exit, reply) = anna.run(args);
        assert!(exit == 3 && !reply.contains("does not exist") && !reply.contains("Cached"), "{args:?} {exit} {reply}");
    }
    assert!(anna.ok(&["show", "1", "--fresh"]).contains("not reachable"));
}

#[test]
fn is_06_cl_33_a_lost_show_cannot_acknowledge_a_new_holder_or_comments() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    assert_eq!(session(&anna, "a", &["next"]).0, 0);
    assert_eq!(session(&anna, "c", &["show", "1"]).0, 0);
    let take = ["next", "1", "--take-over"];
    assert_eq!(session(&anna, "b", &take).0, 0);
    anna.ok(&["comment", "1", "New information"]);
    for who in ["b", "c"] {
        let writer = crate::kit::unreadable();
        let lost = anna.command(&["show", "1"]).env("TRK_SESSION", who).stdout(writer).output().unwrap();
        assert!(lost.status.success());
    }
    let (_, news) = session(&anna, "b", &["note", "1", "Work"]);
    assert!(news.contains("New information"), "{news}");
    assert_eq!(session(&anna, "c", &take).0, 1);
}

#[test]
fn ew_09_tr_08_st_13_neither_inspection_nor_publication_consumes_a_newer_pending_format() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Local only", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["note", "1", "Keep this"]);
    let db = pending_db(&anna);
    let count = || db.query_row("SELECT COUNT(*) FROM notes", [], |row| row.get::<_, i64>(0)).unwrap();
    assert_eq!(count(), 1);
    db.execute_batch("PRAGMA user_version=99").unwrap();
    for cmd in [&["upgrade"][..], &["comment", "1", "Deliver"], &["note", "1", "More"]] {
        anna.fails(1, cmd, &["pending", "another version", "Keep"]);
        assert_eq!(count(), 1);
    }
    db.execute_batch("PRAGMA user_version=2").unwrap();
    anna.ok(&["comment", "1", "Deliver"]);
    assert_eq!(count(), 0);
    assert_eq!(anna.ok(&["show", "1", "--notes", "--fresh"]).matches("Keep this").count(), 1);
}

pub(super) fn pending_db(desk: &Desk) -> rusqlite::Connection {
    let copies = desk.home.join("data/trk/copies");
    let folder = fs::read_dir(&copies).unwrap().next().unwrap().unwrap().path();
    rusqlite::Connection::open(folder.join("pending.db")).unwrap()
}

#[test]
fn cl_31_cl_24_cl_27_legacy_rows_cannot_approve_an_unseen_description_or_point() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "Use EUR"]);
    anna.ok(&["new", "Second", "--criterion", "USD", "--criterion", "JPY"]);
    let worker = |args: &[&str]| session(&anna, "worker", args);
    assert_eq!(worker(&["next", "1", "--json", "name"]).0, 0);
    assert_eq!(worker(&["show", "2"]).0, 0);
    anna.ok(&["set", "2", "--criteria", "JPY\nUSD"]);
    let db = pending_db(&anna);
    // Previous clients stored all requirements for a projected claim and also before writing a numbered edit to a closed pipe.
    db.execute_batch(
        r#"INSERT INTO shown VALUES (1,'worker','Use EUR',NULL,'[]',unixepoch());
        INSERT INTO shown VALUES (2,'worker','',NULL,'["JPY","USD"]',unixepoch());"#,
    )
    .unwrap();
    let (code, refusal) = worker(&["finish", "1", "Checked"]);
    assert!(code == 1 && refusal.contains("Use EUR"), "{refusal}");
    assert_eq!(worker(&["finish", "1", "Checked"]).0, 0);
    let (code, refusal) = worker(&["set", "2", "--not-criterion", "1"]);
    assert!(code == 1 && refusal.contains("JPY") && refusal.contains("USD"), "{refusal}");
    assert_eq!(worker(&["set", "2", "--not-criterion", "2"]).0, 0);
    let issue: Value = serde_json::from_str(&anna.ok(&["show", "2", "--json", "criteria"])).unwrap();
    assert_eq!(issue["criteria"], json!([{"text":"JPY","done":false}]));
}

#[test]
fn cl_33_cl_24_unconfirmed_output_requires_a_new_read_for_the_whole_selection() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "JPY"]);
    anna.ok(&["new", "Second", "--criterion", "A"]);
    let worker = |args: &[&str]| session(&anna, "worker", args);
    let read = ["show", "1", "2", "--json", "criteria"];
    assert_eq!(worker(&read).0, 0);
    anna.ok(&["set", "1", "--criteria", "JPY\nUSD"]);
    let db = pending_db(&anna);
    db.execute_batch(
        "CREATE TRIGGER lost_receipt BEFORE UPDATE ON receipts WHEN NEW.issue=2 AND NEW.ticket IS NULL BEGIN SELECT RAISE(FAIL,'confirmation failed'); END;",
    )
    .unwrap();
    let (code, reply) = worker(&read);
    assert!(code != 0 && reply.contains("JPY"), "{code} {reply}");
    db.execute_batch("DROP TRIGGER lost_receipt").unwrap();
    let status = anna.ok(&["upgrade", "--details"]);
    assert!(status.contains("2 interrupted replies") && !status.contains("JPY"), "{status}");
    for issue in ["1", "2"] {
        let (code, reason) = worker(&["set", issue, "--not-criterion", "1"]);
        assert!(code == 1 && reason.contains("trk show"), "{code} {reason}");
    }
    assert_eq!(worker(&read).0, 0);
    assert_eq!(worker(&["set", "1", "--not-criterion", "1"]).0, 0);
    let left: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "criteria"])).unwrap();
    assert_eq!(left["criteria"], json!([{"text":"USD","done":false}]));
}

#[test]
fn cl_33_cl_24_unwritable_evidence_must_not_approve_an_old_numbering() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "EUR"]);
    anna.ok(&["new", "Other"]);
    let selection = ["show", "1", "2", "--json", "criteria"];
    assert_eq!(session(&anna, "observer", &selection).0, 0);
    anna.ok(&["set", "1", "--criteria", "EUR\nUSD"]);
    let db = pending_db(&anna);
    db.execute_batch("CREATE TRIGGER reject_read BEFORE INSERT ON receipts WHEN NEW.issue=2 BEGIN SELECT RAISE(FAIL,'cannot record selection'); END;").unwrap();
    let output = anna.command(&selection).env("TRK_SESSION", "observer").output().unwrap();
    assert!(!output.status.success() && output.stdout.is_empty(), "{output:?}");
    db.execute_batch("DROP TRIGGER reject_read").unwrap();
    assert_eq!(session(&anna, "observer", &["set", "1", "--not-criterion", "1"]).0, 0);
    let left: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "criteria"])).unwrap();
    assert_eq!(left["criteria"][0]["text"], "EUR");
}

#[test]
fn is_06_cl_33_bu_16_a_partial_legacy_read_cannot_hide_a_later_claim() {
    for legacy in
        ["INSERT INTO shown VALUES (1,'',NULL,NULL,'[]',unixepoch())", "INSERT INTO receipts (issue,session,criteria,at) VALUES (1,'','[]',unixepoch())"]
    {
        let (_world, anna) = World::new("sqlite");
        let anna = anna.person();
        anna.ok(&["new", "Refund", "--state", "todo"]);
        assert_eq!(session(&anna, "first", &["next"]).0, 0);
        assert!(anna.ok(&["impact", "1"]).contains("anna"));
        assert_eq!(session(&anna, "second", &["next", "1", "--take-over"]).0, 0);
        pending_db(&anna).execute_batch(legacy).unwrap();
        let (code, reply) = anna.run(&["next", "1", "--take-over"]);
        assert!(code == 1 && reply.contains("another session has claimed PAY-1"), "{reply}");
        assert!(reply.len() <= 256, "{reply}");
        assert_eq!(session(&anna, "second", &["note", "1", "Still working"]).0, 0);
        anna.ok(&["next", "1", "--take-over"]);
    }
}

/// SQL used by 92d6ce5. A second reservation following an interrupted reply drops the previous description.
fn old_partial_reply(db: &rusqlite::Connection) {
    for ticket in ["lost", "partial"] {
        db.execute(
            "INSERT INTO receipts (issue,session,run,criteria,at,ticket) VALUES (1,'worker',NULL,NULL,unixepoch(),?1)
             ON CONFLICT DO UPDATE SET
               description=CASE WHEN ticket IS NULL THEN description END,
               criteria=CASE WHEN ticket IS NULL THEN criteria ELSE '[]' END,
               run=CASE WHEN ticket IS NULL THEN run ELSE '' END, at=excluded.at, ticket=excluded.ticket
             WHERE ticket IS NOT excluded.ticket",
            [ticket],
        )
        .unwrap();
    }
    db.execute_batch(
        "UPDATE receipts SET description=coalesce(NULL,description), run=coalesce('r',run), criteria=coalesce(NULL,criteria)
             WHERE issue=1 AND session='worker' AND ticket='partial';
        UPDATE receipts SET ticket=NULL WHERE session='worker' AND ticket='partial';",
    )
    .unwrap();
}

fn old_receipt(stage: &str) {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    let worker = |args: &[&str]| session(&anna, "worker", args);
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "USD"]);
    if stage == "mixed projection" {
        assert_eq!(worker(&["next", "--json", "name"]).0, 0);
    } else {
        assert!(worker(&["next"]).1.contains("USD"));
    }
    let db = pending_db(&anna);
    if stage == "mixed projection" {
        db.execute_batch("INSERT INTO receipts (issue, session, at, ticket, pending_text) VALUES (1,'worker',unixepoch(),'projection',0);").unwrap();
    }
    if stage == "original" {
        db.execute_batch("DROP TABLE receipts;
              CREATE TABLE receipts (issue INTEGER, session TEXT, description TEXT, run TEXT, criteria TEXT, at INTEGER NOT NULL, ticket TEXT, PRIMARY KEY (issue, session));
              INSERT INTO receipts VALUES (1,'worker','USD',NULL,'[]',unixepoch(),NULL);
              PRAGMA user_version=1;").unwrap();
    } else if stage == "intermediate" {
        db.execute_batch("DROP TRIGGER IF EXISTS interrupted_text; PRAGMA user_version=2;").unwrap();
    }
    old_partial_reply(&db);
    drop(db);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--description", ""]);
    let (code, refusal) = worker(&["finish", "1", "Paid"]);
    assert!(code == 1 && refusal.contains("empty") && refusal.len() <= 256, "{stage}: {code} {refusal}");
    assert!(ben.ok(&["show", "1", "--fresh", "--json", "state"]).contains("In Progress"));
    assert_eq!(worker(&["finish", "1", "Verified removal"]).0, 0);
}
#[test]
fn cl_27_bu_16_st_13_old_full_confirmation_retains_the_original_handover_budget() {
    let (_world, anna) = World::new("sqlite");
    let worker = |args: &[&str]| session(&anna, "worker", args);
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "USD"]);
    assert!(worker(&["next"]).1.contains("USD"));
    let db = pending_db(&anna);
    old_partial_reply(&db);
    // A delivered full read by 92d6ce5 writes the description but knows no uncertainty column.
    db.execute_batch(
        "UPDATE receipts SET ticket='another' WHERE issue=1 AND session='worker';
        UPDATE receipts SET description='USD', criteria='[]' WHERE issue=1 AND session='worker' AND ticket='another';
        UPDATE receipts SET ticket=NULL WHERE session='worker' AND ticket='another';",
    )
    .unwrap();
    let (code, reply) = worker(&["finish", "1", "Checked"]);
    assert_eq!((code, reply.trim()), (0, "PAY-1 Review"));
}

#[test]
fn cl_27_bu_16_st_13_old_partial_reply_original() {
    old_receipt("original");
}

#[test]
fn cl_27_bu_16_st_13_old_partial_reply_intermediate() {
    old_receipt("intermediate");
}

#[test]
fn cl_27_bu_16_st_13_old_partial_reply_mixed() {
    old_receipt("mixed");
    old_receipt("mixed projection");
}

#[test]
fn cl_27_cl_33_bu_16_an_interrupted_description_cannot_approve_an_unseen_removal() {
    for field in ["runs", "criteria"] {
        let (_world, anna) = World::new("sqlite");
        let worker = |args: &[&str]| session(&anna, "worker", args);
        anna.ok(&["new", "Refund", "--state", "todo", "--description", "USD"]);
        assert!(worker(&["next"]).1.contains("USD"));
        let db = pending_db(&anna);
        db.execute("UPDATE receipts SET ticket=?1 WHERE issue=1 AND session='worker'", [uuid::Uuid::new_v4().to_string()]).unwrap();
        anna.ok(&["set", "1", "--description", ""]);
        assert_eq!(worker(&["show", "1", "--json", field]).0, 0);
        let (code, refusal) = worker(&["finish", "1", "Paid"]);
        assert!(code == 1 && refusal.contains("empty") && refusal.len() <= 256, "{field}: {code} {refusal}");
        assert!(anna.ok(&["show", "1", "--json", "state"]).contains("In Progress"));
        assert_eq!(worker(&["finish", "1", "Reviewed the removal"]).0, 0);
    }
}

#[test]
fn cl_03_is_07_bu_16_repeating_an_expired_claim_records_the_end_before_reporting_it() {
    let (world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    let next = ["next", "--run", "original", "--hours", "4"];
    anna.ok(&next);
    crate::repair::tamper(&world, "issues/1", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        issue["runs"][0]["started"] = json!("2020-01-01T00:00:00Z");
        issue["runs"][0]["deadline"] = json!("2020-01-01T04:00:00Z");
        Some(issue.to_string())
    });
    for _ in 0..2 {
        let (code, reply) = anna.run(&next);
        assert!(code == 1 && reply.contains("PAY-1") && reply.contains("ended") && reply.len() <= 128, "{code} {reply}");
        let issue: Value = serde_json::from_str(&anna.ok(&["show", "1", "--fresh", "--json", "state,runs,comments"])).unwrap();
        assert_eq!(issue["state"], "Needs Attention", "{issue}");
        assert_eq!(issue["runs"][0]["end"], "expired");
        assert_eq!(issue["comments"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn cl_03_is_03_an_interrupted_claim_keeps_its_identity_after_closure() {
    for explicit in [false, true] {
        let (_world, anna) = World::new("sqlite");
        for title in ["a", "b"] {
            anna.ok(&["new", title, "--state", "todo"]);
        }
        let next = if explicit { &["next", "--run", "original"][..] } else { &["next"] };
        crate::retry::unread(&anna, next);
        anna.ok(&["release", "1"]);
        anna.ok(&["set", "1", "--state", "done"]);
        if explicit {
            anna.fails(1, next, &["PAY-1", "ended"]);
            anna.fails(1, next, &["PAY-1", "ended"]);
            anna.ok(&["next", "2"]);
        } else {
            assert!(anna.ok(next).starts_with("PAY-2 In Progress"));
        }
        let rows: Value = serde_json::from_str(&anna.ok(&["show", "1", "2", "--json", "runs"])).unwrap();
        let runs = |i: usize| rows[i]["runs"].as_array().unwrap();
        assert_eq!((runs(0).len(), runs(1).len()), (1, 1));
        assert_ne!(runs(0)[0]["id"], runs(1)[0]["id"]);
    }
}

#[test]
fn cl_31_st_12_an_empty_guard_cannot_consume_a_legacy_release() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    anna.ok(&["new", "Refund", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    crate::retry::unread(&anna, &["release", "1"]);
    let copies = anna.home.join("data/trk/copies");
    let folder = fs::read_dir(&copies).unwrap().next().unwrap().unwrap().path().join("attempts");
    let pending = fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
    let (_, id) = pending.file_name().unwrap().to_str().unwrap().split_once('_').unwrap();
    // Captured with the earlier executable for the terminal member anna (ST-12).
    let previous = folder.join(format!("00d47db603a5824c_{id}"));
    fs::rename(pending, &previous).unwrap();
    fs::write(&previous, "main").unwrap();
    anna.ok(&["next", "1"]);
    anna.fails(2, &["release", "1", "--run", ""], &["--run needs an ID"]);
    assert!(previous.exists());
    assert!(anna.ok(&["release", "1"]).contains("already stored"));
    anna.ok(&["note", "1", "Still here"]);
    assert!(!previous.exists());
}

#[test]
fn is_06_cl_30_only_the_last_claim_a_session_saw_can_be_replaced() {
    for read in [&["impact", "1"][..], &["impact", "1", "--json"], &["show", "1", "--json", "runs"], &["next", "1"]] {
        let (_world, anna) = World::new("sqlite");
        anna.ok(&["new", "Refund", "--state", "todo"]);
        assert_eq!(session(&anna, "first", &["next"]).0, 0);
        let (code, receipt) = session(&anna, "observer", read);
        assert!(code == i32::from(read[0] == "next") && receipt.contains("anna"), "{read:?} {receipt}");
        assert_eq!(session(&anna, "second", &["next", "1", "--take-over"]).0, 0);
        let (code, refused) = session(&anna, "observer", &["next", "1", "--take-over"]);
        assert!(code == 1 && refused.contains("another session has claimed PAY-1 since"), "{read:?} {refused}");
        assert_eq!(session(&anna, "second", &["note", "1", "Still working"]).0, 0);
    }
}

#[test]
fn is_06_cl_27_a_lost_takeover_refusal_cannot_authorize_the_repeat() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    assert_eq!(session(&anna, "a", &["next"]).0, 0);
    assert_eq!(session(&anna, "c", &["show", "1"]).0, 0);
    let take = ["next", "1", "--take-over"];
    assert_eq!(session(&anna, "b", &take).0, 0);
    let writer = crate::kit::unreadable();
    let lost = anna.command(&take).env("TRK_SESSION", "c").stderr(writer.try_clone().unwrap()).stdout(writer).output().unwrap();
    assert_eq!(lost.status.code(), Some(1));
    let (code, refused) = session(&anna, "c", &take);
    assert!(code == 1 && refused.contains("another session has claimed PAY-1 since"), "{refused}");
    assert_eq!(session(&anna, "b", &["note", "1", "Still working"]).0, 0);
    assert_eq!(session(&anna, "c", &take).0, 0);
}

#[test]
fn is_06_only_the_session_one_was_told_about_is_replaced() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    session(&anna, "A", &["next"]);
    for id in ["B", "C"] {
        assert!(session(&anna, id, &["show", "1"]).1.contains("--take-over"));
    }
    let (code, reply) = session(&anna, "B", &["next", "1", "--take-over"]);
    assert!(code == 0 && reply.contains("taken over from the session that claimed it"), "{reply}");
    let (code, reply) = session(&anna, "C", &["next", "1", "--take-over"]);
    assert!(code == 1 && reply.contains("another session has claimed PAY-1 since") && reply.contains("repeat"), "{reply}");
    assert_eq!(session(&anna, "B", &["note", "1", "still mine"]).0, 0);
    // B itself broke off and goes on. It was told about A, but the claim is its own.
    let (code, reply) = session(&anna, "B", &["next", "1", "--take-over"]);
    assert!(code == 0 && reply.contains("still mine"), "{reply}");
    // C knows about B's claim now, but not about its latest.
    assert_eq!(session(&anna, "C", &["next", "1", "--take-over"]).0, 1);
    assert_eq!(session(&anna, "C", &["next", "1", "--take-over"]).0, 0);
}

/// Whoever starts the command and does not get the reply, here because of a closed pipe, will repeat it.
#[test]
fn cl_03_a_change_whose_reply_nobody_could_read_is_not_doubled() {
    let (_world, anna) = World::new("sqlite");
    let unread = |arguments: &[&str]| {
        let mut child = anna.command(arguments).spawn().unwrap();
        drop(child.stdout.take());
        child.wait().unwrap();
    };
    unread(&["new", "a"]);
    assert_eq!(anna.ok(&["new", "a"]), "PAY-1 Backlog  a\n");
    unread(&["comment", "1", "any news?"]);
    anna.ok(&["comment", "1", "something else"]);
    let reply = anna.ok(&["comment", "1", "any news?"]);
    assert!(reply.contains("has this comment already") && !reply.contains("added"), "{reply}");
    assert_eq!(anna.ok(&["show", "1"]).matches("any news?").count(), 1);
    // The reply said so, and now it is meant.
    assert_eq!(anna.ok(&["comment", "1", "any news?"]), "PAY-1/C3 added\n");
    assert_eq!(anna.ok(&["show", "1", "--comments"]).matches("any news?").count(), 2);
    unread(&["batch", "b", "1"]);
    assert!(anna.ok(&["batch", "b", "1"]).starts_with("PAY-2"));
    assert_eq!(anna.ok(&["ls", "--all"]).lines().count(), 2);
}

#[test]
fn cl_03_a_repeated_command_is_recognized_after_the_tracker_has_moved() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    killed_before_the_reply(&world, &anna, &["new", "a"]);
    ben.ok(&["move", "main", "second", "--branch", "trk-second"]);
    anna.fails(1, &["new", "a"], &["has moved"]);
    fs::copy(ben.folder.join(".trk/config.toml"), anna.folder.join(".trk/config.toml")).unwrap();
    assert_eq!(anna.ok(&["new", "a"]), "PAY-1 Backlog  a\n");
    assert_eq!(anna.ok(&["ls", "--all", "--fresh"]).lines().count(), 1);
}

#[test]
fn is_09_cl_07_cl_32_reopened_review_points_block_new_part_and_parent_handover() {
    for retry_part in [false, true] {
        let (world, anna) = World::new("sqlite");
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Tax", "--criterion", "Posted", "--criterion", "Rounded"]);
        anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
        anna.ok(&["next"]);
        let finish = ["finish", "1", "Delivered", "--met", "1,2"];
        anna.ok(&finish);
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--not-met", "2"]);
        let states = ["show", "1", "2", "--fresh", "--json", "criteria,comments,history,state"];
        let before = ben.ok(&states);
        anna.ok(&finish);
        assert_eq!(anna.ok(&states), before);
        let target = if retry_part { "1" } else { "2" };
        let (code, refusal) = anna.run(&["finish", target, "Corrected"]);
        let hint = if retry_part { "retry with --met 2" } else { "trk note PAY-1 --met 2" };
        assert!(code == 1 && refusal.contains("PAY-1") && refusal.contains("Rounded") && refusal.contains(hint) && refusal.len() <= 224, "{code} {refusal}");
        assert_eq!(ben.ok(&states), before);
        if retry_part {
            anna.ok(&["finish", "1", "Corrected", "--met", "2"]);
        } else {
            anna.ok(&["note", "1", "--met", "2"]);
        }
        assert!(anna.ok(&["finish", "2", "All checked"]).contains("PAY-2 Review"));
        let final_state: Value = serde_json::from_str(&ben.ok(&states)).unwrap();
        assert_eq!(final_state[0]["criteria"][1]["done"], true);
        assert_eq!(final_state[0]["comments"].as_array().unwrap().len(), 1 + usize::from(retry_part));
    }
}

#[test]
fn cl_24_cl_27_bu_09_an_interrupted_finish_can_deliver_its_own_correction() {
    for plain_note in [false, true] {
        let (world, anna) = World::new("sqlite");
        let ben = world.joins(&anna, "ben", "");
        let worker = |args: &[&str]| session(&anna, "worker", args);
        anna.ok(&["new", "Tax", "--state", "todo", "--description", "USD", "--criterion", "First"]);
        assert!(worker(&["next"]).1.contains("USD"));
        let db = pending_db(&anna);
        db.execute("UPDATE receipts SET ticket=?1 WHERE issue=1 AND session='worker'", [uuid::Uuid::new_v4().to_string()]).unwrap();
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--description", "", "--criteria", "Second"]);
        if plain_note {
            let (code, noted) = worker(&["note", "1", "Kept progress"]);
            assert!(code == 0 && noted.contains("noted") && noted.len() <= 40, "{code} {noted}");
        }
        let (code, refusal) = worker(&["finish", "1", "Done", "--met", "1"]);
        assert!(
            code == 1 && refusal.contains("empty") && refusal.contains("Second") && !refusal.contains("trk show") && refusal.len() <= 200,
            "{code} {refusal}"
        );
        assert!(ben.ok(&["show", "1", "--fresh"]).contains("In Progress"));
        assert_eq!(worker(&["finish", "1", "Corrected", "--met", "1"]).0, 0);
        if plain_note {
            assert_eq!(ben.ok(&["show", "1", "--fresh", "--notes"]).matches("Kept progress").count(), 1);
        }
    }
}

#[test]
fn cl_24_bu_09_plain_progress_needs_no_read_after_an_interrupted_reply() {
    let (_world, anna) = World::new("sqlite");
    let worker = |args: &[&str]| session(&anna, "worker", args);
    anna.ok(&["new", "Tax", "--state", "todo", "--criterion", "USD"]);
    assert_eq!(worker(&["next"]).0, 0);
    pending_db(&anna).execute("UPDATE receipts SET ticket=?1 WHERE issue=1 AND session='worker'", [uuid::Uuid::new_v4().to_string()]).unwrap();
    let (code, noted) = worker(&["note", "1", "Progress"]);
    assert!(code == 0 && noted.trim() == "PAY-1 noted", "{code} {noted}");
    let (code, wrong) = worker(&["note", "1", "--met", "1"]);
    assert!(code == 1 && wrong.contains("USD") && wrong.contains("(empty)") && !wrong.contains("trk show") && wrong.len() <= 160, "{code} {wrong}");
    assert_eq!(worker(&["note", "1", "--met", "1"]).0, 0);
    assert_eq!(worker(&["finish", "1", "Verified"]).0, 0);
}

#[test]
fn is_09_cl_07_bu_15_a_run_survives_a_change_of_agent_display_name() {
    let (world, mut anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "Verified"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    assert_eq!(session(&anna, "worker", &["next"]).0, 0);
    let finish = ["finish", "1", "Delivered", "--met", "1"];
    assert_eq!(session(&anna, "worker", &finish).0, 0);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--not-met", "1"]);
    let read = ["show", "1", "--fresh", "--json", "criteria,history,comments"];
    let before = ben.ok(&read);
    anna.agent = "other";
    let (code, receipt) = session(&anna, "worker", &finish);
    assert!(code == 0 && receipt.len() <= 32, "{code} {receipt}");
    assert_eq!(ben.ok(&read), before);
}

#[test]
fn cl_07_bu_15_retrying_a_part_handover_keeps_a_reviewers_checkbox_decision() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "Verified"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next"]);
    let finish = ["finish", "1", "Delivered", "--met", "1"];
    crate::retry::unread(&anna, &finish);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--not-met", "1"]);
    let before = ben.ok(&["show", "1", "--json", "criteria,history,comments"]);
    let comments = ben.ok(&["show", "1", "--json", "comments"]);
    assert!(!comments.contains("handover_run") && comments.len() <= 128, "{comments}");
    assert!(anna.ok(&finish).len() <= 32);
    assert_eq!(anna.ok(&["show", "1", "--fresh", "--json", "criteria,history,comments"]), before);
}

#[test]
fn is_09_cl_07_bu_15_review_history_preserves_marks_after_a_legacy_deduplication() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "Test USD"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["comment", "1", "Verified"]);
    anna.ok(&["finish", "1", "Legacy result", "--met", "1"]);
    // The older client moved the part to Review but skipped appending a summary equal to its last comment.
    crate::repair::tamper(&world, "issues/1", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        let comments = issue["comments"].as_array_mut().unwrap();
        assert_eq!(comments.pop().unwrap()["text"], "Legacy result");
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0]["text"], "Verified");
        assert_eq!(comments[0].get("handover_run"), Some(&Value::Null));
        Some(issue.to_string())
    });
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--not-met", "1"]);
    let read = ["show", "1", "--fresh", "--json", "state,criteria,comments,history"];
    let before = ben.ok(&read);
    let issue: Value = serde_json::from_str(&before).unwrap();
    assert_eq!(issue["state"], "Review");
    assert_eq!(issue["criteria"][0]["done"], false);

    let (code, refusal) = anna.run(&["finish", "1", "Verified", "--met", "1"]);
    assert!(code == 1 && refusal.contains("PAY-1") && refusal.contains("new summary") && 2 * refusal.len() <= 150, "{code} {refusal}");
    assert_eq!(ben.ok(&read), before);
}

#[test]
fn is_09_cl_07_bu_15_review_history_accepts_a_summary_already_used_before_attachment() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Receipts"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next", "2"]);
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "Test USD"]);
    anna.ok(&["comment", "3", "Verified"]);
    ben.ok(&["set", "3", "--parent", "2"]);
    assert!(anna.ok(&["finish", "3", "Delivered", "--met", "1"]).starts_with("PAY-3 Review\n"));
    ben.ok(&["show", "3", "--fresh"]);
    ben.ok(&["set", "3", "--not-met", "1"]);

    let finish = ["finish", "3", "Verified", "--met", "1"];
    assert_eq!(anna.ok(&finish), "PAY-3 Review\n");
    let read = ["show", "3", "--fresh", "--json", "state,criteria,comments,history"];
    let issue: Value = serde_json::from_str(&ben.ok(&read)).unwrap();
    assert_eq!(issue["state"], "Review");
    assert_eq!(issue["criteria"][0]["done"], true);
    let comments: Vec<_> = issue["comments"].as_array().unwrap().iter().map(|comment| comment["text"].as_str().unwrap()).collect();
    assert_eq!(comments, ["Verified", "Delivered", "Verified"]);

    ben.ok(&["set", "3", "--not-met", "1"]);
    let before = ben.ok(&read);
    let receipt = anna.ok(&finish);
    assert!(receipt.starts_with("PAY-3 Review\n") && receipt.len() <= 32, "{receipt}");
    assert_eq!(ben.ok(&read), before);
}

#[test]
fn is_09_cl_07_bu_15_review_history_refuses_combined_replay_after_a_part_comes_back() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "Test USD"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--met", "1"]);
    let finish = ["finish", "1", "2", "Delivered"];
    assert_eq!(anna.ok(&finish), "PAY-1 Review\nPAY-2 Review\n");
    ben.ok(&["answer", "1", "fix X"]);
    let read = ["show", "1", "2", "--fresh", "--json", "state,criteria,comments,history,runs"];
    let before = ben.ok(&read);
    let issues: Value = serde_json::from_str(&before).unwrap();
    assert_eq!(issues[0]["state"], "Todo");
    assert_eq!(issues[1]["state"], "Review");
    assert_eq!(issues[0]["comments"][1]["text"], "fix X");

    let (code, refusal) = anna.run(&finish);
    let guidance = refusal.contains("trk answer PAY-2") || refusal.contains("return PAY-2 to Todo");
    assert!(code == 1 && refusal.contains("PAY-1") && guidance && 2 * refusal.len() <= 150, "{code} {refusal}");
    assert_eq!(ben.ok(&read), before);
}

#[test]
fn cl_26_numbered_edits_use_only_the_last_delivered_order() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "A", "--criterion", "B"]);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--criteria", "B\nA"]);
    let mark = ["set", "1", "--met", "1"];
    crate::retry::unread(&anna, &mark);
    let receipt = anna.ok(&mark);
    assert!(receipt.contains("already stored") && !receipt.contains("]1 B"), "{receipt}");
    anna.ok(&["set", "1", "--not-criterion", "1"]);
    let stored = anna.ok(&["show", "1", "--json", "criteria"]);
    let left: Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(left["criteria"][0]["text"], "B", "{stored}");
    assert_eq!(left["criteria"].as_array().unwrap().len(), 1);
}

#[test]
fn cl_07_repeating_finish_does_not_undo_a_reviewers_answer_to_a_part() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    for title in ["a", "b"] {
        anna.ok(&["new", title]);
    }
    anna.ok(&["batch", "all", "1", "2", "--state", "todo"]);
    anna.ok(&["next"]);
    killed_before_the_reply(&world, &anna, &["finish", "1", "did a"]);
    ben.ok(&["answer", "1", "wrong, also handle X"]);
    anna.fails(1, &["finish", "1", "did a"], &["PAY-1", "wrong, also handle X", "new summary"]);
    assert!(anna.ok(&["show", "1"]).starts_with("PAY-1 Todo"));
    assert!(anna.ok(&["finish", "1", "did a and X"]).starts_with("PAY-1 Review"));
    // The part is still in review, so only the comment could be doubled.
    ben.ok(&["comment", "1", "looks good"]);
    anna.ok(&["finish", "1", "did a and X"]);
    assert_eq!(anna.ok(&["show", "1", "--comments"]).matches("did a and X").count(), 1);
    // A text that was a comment before is no repetition.
    anna.ok(&["comment", "2", "did b"]);
    assert!(anna.ok(&["finish", "2", "did b"]).starts_with("PAY-2 Review"));
}

#[test]
fn a_description_another_session_was_shown_does_not_count_as_read() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--description", "v1"]);
    session(&anna, "A", &["show", "1"]);
    ben.ok(&["show", "1"]);
    ben.ok(&["set", "1", "--description", "v1 and ben's"]);
    session(&anna, "B", &["show", "1", "--fresh"]);
    // C has never seen any.
    for id in ["A", "C"] {
        let (code, reply) = session(&anna, id, &["set", "1", "--description", "v1 and more"]);
        assert!(code == 1 && reply.ends_with("v1 and ben's\n"), "{id}: {reply}");
    }
    assert_eq!(session(&anna, "A", &["set", "1", "--description", "all of it"]).0, 0);
    // Whoever writes an issue knows what it says.
    session(&anna, "C", &["new", "b", "--description", "one"]);
    assert_eq!(session(&anna, "C", &["set", "2", "--description", "two"]).0, 0);
}

#[test]
fn is_06_an_interrupted_claim_can_be_taken_over_in_the_same_clone() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "a", "--state", "todo"]);
    let mut next = anna.command(&["next"]);
    next.env("TRK_SESSION", "A");
    killed(&world, next);
    let (_, shown) = session(&anna, "B", &["show", "1", "--fresh"]);
    assert!(shown.contains("trk next PAY-1 --take-over"), "{shown}");
    let (code, reply) = session(&anna, "B", &["next", "1", "--take-over"]);
    assert_eq!(code, 0, "{reply}");
    assert!(session(&anna, "A", &["next"]).1.starts_with("nothing is ready"));
    assert_eq!(session(&anna, "B", &["finish", "1", "done"]).0, 0);
}

#[test]
fn notes_reach_the_issue_before_it_is_released() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "found it", "--plan", "one", "--plan", "two", "--tick", "1", "--next", "do two"]);
    anna.ok(&["release", "1"]);
    let shown = anna.ok(&["next"]);
    assert!(shown.contains("plan 1/2") && shown.contains("next: do two") && !shown.contains("arrived after"), "{shown}");
}

#[test]
fn cl_27_an_unread_claim_does_not_authorize_handover() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["new", "Refunds", "--state", "todo", "--description", "Use JPY"]);
    crate::retry::unread(&anna, &["next", "1"]);
    anna.fails(1, &["finish", "1", "Sent"], &["Use JPY"]);
}

#[test]
fn cl_27_a_selected_claim_field_does_not_read_an_omitted_description() {
    let (_world, anna) = World::new("sqlite");
    let call = |args: &[&str]| anna.command(args).env("TRK_SESSION", "worker").output().unwrap();
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "Use USD"]);
    let claim = call(&["next", "--json", "name"]);
    assert!(claim.status.success() && !String::from_utf8_lossy(&claim.stdout).contains("USD"));
    let refused = call(&["finish", "1", "Sent"]);
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    assert!(String::from_utf8_lossy(&refused.stdout).contains("Use USD"));
    anna.ok(&["set", "1", "--description", ""]);
    let removed = call(&["finish", "1", "Sent USD"]);
    assert_eq!(removed.status.code(), Some(1), "{removed:?}");
    assert!(String::from_utf8_lossy(&removed.stdout).contains("empty"), "{removed:?}");
    assert!(call(&["finish", "1", "Confirmed removal"]).status.success());
}

#[test]
fn cl_27_a_lost_refusal_never_acknowledges_changed_work() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    anna.ok(&["next"]);
    ben.ok(&["set", "1", "--description", "Only EUR"]);
    let finish = ["finish", "1", "USD"];
    let failed = anna.command(&finish).stdout(crate::kit::unreadable()).stderr(crate::kit::unreadable()).status().unwrap();
    assert_eq!(failed.code(), Some(1));
    anna.fails(1, &finish, &["Only EUR"]);
    assert!(anna.ok(&["finish", "1", "EUR"]).contains("Review"));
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

/// Records move, the IDs of commands do not. So nobody can tell whether the change was stored before, and doing it again might undo Ben's claim.
#[test]
fn cl_07_a_repeated_command_does_no_harm_after_the_tracker_has_moved() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    killed_before_the_reply(&world, &anna, &["release", "1"]);
    ben.ok(&["move", "main", "second", "--branch", "trk-second"]);
    ben.ok(&["next"]);
    fs::copy(ben.folder.join(".trk/config.toml"), anna.folder.join(".trk/config.toml")).unwrap();
    anna.fails(1, &["release", "1"], &["the tracker has moved", "trk show PAY-1", "repeat"]);
    ben.ok(&["finish", "1", "done"]);
}

/// The evaluation of 0.2.0 on 2027-01-01 could not tell whether an issue with a finished blocker may start.
#[test]
fn cl_81_a_finished_blocker_blocks_no_longer_and_several_claims_come_with_their_whole_handover() {
    let (_world, claude) = World::new("sqlite");
    claude.ok(&["new", "a", "--state", "todo", "--criterion", "x", "--criterion", "y"]);
    claude.ok(&["new", "b", "--state", "todo", "--blocked-by", "1"]);
    claude.ok(&["new", "c", "--state", "todo", "--blocked-by", "1", "--criterion", "z"]);
    assert!(claude.ok(&["show", "2"]).contains("\nblocked by PAY-1 Todo\n"));
    claude.ok(&["new", "d", "--state", "todo"]);
    claude.ok(&["set", "2", "--blocked-by", "4"]);
    claude.ok(&["set", "1", "--state", "done", "--met", "1,2"]);
    assert!(claude.ok(&["show", "2"]).contains("\nblocked by PAY-4 Todo; was blocked by PAY-1 Done\n"), "{}", claude.ok(&["show", "2"]));
    claude.ok(&["set", "4", "--state", "done"]);
    assert!(claude.ok(&["impact", "2"]).starts_with("PAY-2 ready"));
    let claimed = claude.ok(&["next", "2", "3"]);
    assert!(claimed.contains("\nwas blocked by PAY-1 Done, PAY-4 Done\n") && !claimed.contains("\nblocked by"), "{claimed}");
    assert!(claimed.contains(r#"[{"id":2,"summary":"..."},{"id":3,"summary":"...","met":[1]}]"#), "{claimed}");
    // Whoever has checked everything can send it as it is, also with points that every issue has to meet.
    claude.at(claude.folder.clone(), claude.home.clone()).person().ok(&["points", "--add", "Tests pass"]);
    let claimed = claude.ok(&["next", "2", "3"]);
    let (request, _) = claimed.split_once("echo '").unwrap().1.split_once('\'').unwrap();
    fs::write(claude.folder.join("done.json"), request).unwrap();
    assert_eq!(claude.ok(&["finish-many", "done.json"]), "PAY-2 Review\nPAY-3 Review\n", "{request}");
}

/// Two agents in Codex recorded what a person had asked for and were refused when they wanted to start it (2027-01-01).
#[test]
fn cl_74_an_idea_that_a_person_wants_now_starts_with_the_command_from_the_refusal() {
    let (_world, claude) = World::new("sqlite");
    claude.ok(&["new", "a", "--criterion", "b"]);
    claude.fails(1, &["next", "1"], &["PAY-1 is in Backlog, for later", "trk set PAY-1 --state todo && trk next PAY-1"]);
    claude.ok(&["set", "PAY-1", "--state", "todo"]);
    assert!(claude.ok(&["next", "PAY-1"]).starts_with("PAY-1 In Progress"));
}

/// An agent that is taken for a person could decide what only a person may.
#[test]
fn cl_79_an_agent_that_names_itself_is_no_person() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a"]);
    let cases: &[(&[(&str, &str)], &str)] = &[
        (&[("CLAUDECODE", "1"), ("AI_AGENT", "claude-code_2-1-358_agent")], "anna (claude)"),
        (&[("CODEX_THREAD_ID", "t1")], "anna (codex)"),
        (&[("GEMINI_CLI", "1")], "anna (gemini)"),
        (&[("CURSOR_AGENT", "1")], "anna (cursor)"),
        (&[("OPENCODE", "1")], "anna (opencode)"),
        (&[("COPILOT_CLI", "1")], "anna (copilot)"),
        (&[("AI_AGENT", "amp")], "anna (amp)"),
        (&[("AI_AGENT", "my-tool_1.2")], "anna (my-tool)"),
        (&[("AI_AGENT", "0")], "anna"),
        (&[("AI_AGENT", "off")], "anna"),
        (&[("AI_AGENT", "None")], "anna"),
        // It says that it is one, and not which.
        (&[("AI_AGENT", "1")], "anna (agent)"),
        (&[("AI_AGENT", "true"), ("GEMINI_CLI", "1")], "anna (gemini)"),
        (&[], "anna"),
        // Whoever sets TRK_AGENT decides, also that it is a person.
        (&[("TRK_AGENT", "aider"), ("GEMINI_CLI", "1")], "anna (aider)"),
        (&[("TRK_AGENT", ""), ("GEMINI_CLI", "1")], "anna"),
    ];
    for (i, (variables, _)) in cases.iter().enumerate() {
        let mut command = anna.command(&["comment", "1", &format!("case {i}")]);
        assert!(command.env_remove("TRK_AGENT").envs(variables.iter().copied()).output().unwrap().status.success());
    }
    let said: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "comments"])).unwrap();
    for (comment, (variables, by)) in said["comments"].as_array().unwrap().iter().zip(cases) {
        assert_eq!(comment["by"], *by, "{variables:?}");
    }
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

/// CL-25. The files follow whatever happens to the issues, with every backend, and never get in the way.
#[test]
fn cl_25_issues_as_files_follow_the_tracker() {
    for kind in BACKENDS {
        let (world, anna) = World::new(kind);
        let folder = anna.folder.join(".trk/issues");
        let files = |folder: &std::path::Path| {
            let names = fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.filter(|n| n.starts_with("PAY-")).collect();
            names.sort();
            names
        };
        anna.ok(&["new", "Größe: too / small?", "--description", "Read me"]);
        anna.ok(&["new", "Second"]);
        assert_eq!(files(&folder), ["PAY-1-größe-too-small.md", "PAY-2-second.md"], "{kind}");
        let text = fs::read_to_string(folder.join("PAY-1-größe-too-small.md")).unwrap();
        assert!(text.contains("Read me") && text.contains("state: backlog"), "{text}");
        anna.ok(&["set", "1", "--title", "Renamed", "--state", "done"]);
        assert_eq!((files(&folder), files(&folder.join("closed"))), (vec!["PAY-2-second.md".to_owned()], vec!["PAY-1-renamed.md".to_owned()]), "{kind}");
        // What somebody else does arrives with the next look.
        let ben = world.joins(&anna, "ben", "");
        ben.ok(&["comment", "2", "From Ben"]);
        anna.ok(&["ls", "--fresh"]);
        assert!(fs::read_to_string(folder.join("PAY-2-second.md")).unwrap().contains("From Ben"), "{kind}");
        fs::remove_dir_all(&folder).unwrap();
        anna.ok(&["ls"]);
        assert_eq!(files(&folder), ["PAY-2-second.md"], "{kind}");
        if kind == "git" {
            assert!(!git(&anna.folder, &["status", "--porcelain", "--untracked-files=all"]).contains("issues"));
        }
        // Names that the file system takes for the same.
        anna.ok(&["set", "2", "--title", "Straße"]);
        anna.ok(&["set", "2", "--title", "Strasse"]);
        assert!(fs::read_to_string(folder.join("PAY-2-strasse.md")).unwrap().contains("title: Strasse"), "{kind}");
        // What people put there is theirs, also under a name like ours.
        let own = [folder.join("notes.md"), folder.join("PAY-2-my-notes.md")];
        for file in &own {
            fs::write(file, "mine").unwrap();
        }
        anna.ok(&["init", "other", "--key", "OTH", "--backend", "sqlite"]);
        anna.ok(&["set", "2", "--priority", "high"]);
        assert!(anna.command(&["new", "Elsewhere"]).env("TRK_TRACKER", "other").output().unwrap().status.success());
        assert!(folder.join("PAY-2-strasse.md").exists() && !folder.join("OTH-1-elsewhere.md").exists(), "one command elsewhere changes nothing here");
        anna.ok(&["use", "other"]);
        assert!(folder.join("OTH-1-elsewhere.md").exists() && !folder.join("PAY-2-strasse.md").exists(), "{kind}");
        anna.ok(&["use", "main"]);
        for file in &own {
            assert_eq!(fs::read_to_string(file).unwrap(), "mine", "{kind}");
            fs::remove_file(file).unwrap();
        }
        // A copy of one of our files is read-only like it, and some editors change a read-only file and leave it so.
        let ours = folder.join("PAY-2-strasse.md");
        let copied = folder.join("PAY-2-copy.md");
        fs::copy(&ours, &copied).unwrap();
        for (n, text) in ["first", "second"].iter().enumerate() {
            fs::set_permissions(&ours, fs::Permissions::from_mode(0o644)).unwrap();
            fs::write(&ours, text).unwrap();
            fs::set_permissions(&ours, fs::Permissions::from_mode(0o444)).unwrap();
            anna.ok(&["set", "2", "--priority", ["low", "medium"][n]]);
            assert!(fs::read_to_string(&ours).unwrap().contains("title: Strasse"), "{kind}");
        }
        for (file, text) in [("PAY-2-strasse.changed.md", "first"), ("PAY-2-strasse.changed-2.md", "second")] {
            assert_eq!(fs::read_to_string(folder.join(file)).unwrap(), text, "{kind}");
            fs::remove_file(folder.join(file)).unwrap();
        }
        assert!(fs::read_to_string(&copied).unwrap().contains("title: Strasse"), "{kind}");
        fs::remove_file(&copied).unwrap();
        // As a shell does it, which leaves out hidden files.
        for entry in fs::read_dir(&folder).unwrap().map(|e| e.unwrap()).filter(|e| !e.file_name().to_string_lossy().starts_with('.')) {
            if entry.path().is_dir() { fs::remove_dir_all(entry.path()).unwrap() } else { fs::remove_file(entry.path()).unwrap() }
        }
        anna.ok(&["ls"]);
        assert_eq!((files(&folder), files(&folder.join("closed"))), (vec!["PAY-2-strasse.md".to_owned()], vec!["PAY-1-renamed.md".to_owned()]), "{kind}");
        // Interrupted before it could note whose folder it is.
        fs::remove_file(folder.join(".tracker")).unwrap();
        anna.ok(&["set", "2", "--title", "Again"]);
        assert_eq!(files(&folder), ["PAY-2-again.md"], "{kind}");
        fs::remove_dir_all(&folder).unwrap();
        fs::write(&folder, "somebody's file").unwrap();
        anna.ok(&["ls"]);
        assert_eq!(fs::read_to_string(&folder).unwrap(), "somebody's file");
        fs::remove_file(&folder).unwrap();
        anna.ok(&["ls"]);
        assert!(folder.join("PAY-2-again.md").exists());
        let local = anna.folder.join(".trk/local.toml");
        let before = fs::read_to_string(&local).unwrap_or_default();
        fs::write(&local, format!("issue_files = false\n{before}")).unwrap();
        let plan = folder.join("milestones.md");
        fs::set_permissions(&plan, fs::Permissions::from_mode(0o644)).unwrap();
        fs::write(&plan, "my plan").unwrap();
        anna.ok(&["ls"]);
        assert!(files(&folder).is_empty(), "{kind}");
        assert_eq!(fs::read_to_string(folder.join("milestones.changed.md")).unwrap(), "my plan");
        fs::remove_dir_all(&folder).unwrap();
        fs::write(&local, &before).unwrap();
        anna.ok(&["ls"]);
        assert!(folder.join("PAY-2-again.md").exists(), "{kind}");
        fs::write(&local, format!("issue_files = false\n{before}")).unwrap();
        anna.ok(&["ls"]);
        assert!(!folder.exists(), "{kind}");
    }
}

/// TR-07
#[test]
fn tr_07_issues_come_in_with_their_numbers() {
    let file = json!({
        "milestones": [{"number": 23, "title": "Large models", "description": "Goal"}, {"number": 22, "title": "Old", "closed": "2026-12-01T00:00:00Z"}],
        "issues": [
            {"number": 117, "title": "Currency", "state": "Todo", "description": "Read me", "priority": 2, "estimate": 5, "due": "2027-01-15", "labels": ["api"], "milestone": 23,
             "links": [{"kind": "other", "url": "docs/a.md", "title": "Design"}],
             "criteria": [{"text": "shown", "done": true}, {"text": "tested"}], "blocked_by": [116], "related": [9], "created": "2026-12-20T08:00:00Z",
             "comments": [{"at": "2026-12-21T08:00:00Z", "by": "carl", "text": "Old comment"}]},
            {"number": 116, "title": "First", "state": "todo", "assignee": "Carl"},
            {"number": 9, "title": "Long ago", "state": "done", "milestone": 22, "completed": "2026-11-30T08:00:00Z"},
        ],
    });
    for kind in BACKENDS {
        let (mut world, anna) = World::new(kind);
        anna.ok(&["new", "Here before"]);
        let import = |file: &Value, options: &[&str]| {
            fs::write(anna.folder.join("tasks.json"), file.to_string()).unwrap();
            anna.run(&[&["import", "tasks.json"], options].concat())
        };
        let (code, text) = import(&file, &["--check"]);
        assert!(code == 0 && text.contains("3 issues and 2 milestones can be imported") && text.contains("api") && text.contains("Carl"), "{text}");
        assert!(!anna.ok(&["ls", "--all"]).contains("Currency"));
        assert!(import(&file, &[]).1.starts_with("3 issues and 2 milestones imported"));
        let shown = anna.ok(&["show", "117", "--comments"]);
        for part in
            ["Read me", "estimate 5; due 2027-01-15", "Design", "[x]1 shown", "[ ]2 tested", "M23", "PAY-116", "PAY-9", "carl: Old comment", "2026-12-21"]
        {
            assert!(shown.contains(part), "{kind}: {part} is missing in {shown}");
        }
        assert_eq!(anna.ok(&["show", "9", "--json", "completed,related"]).trim(), "{\"completed\":\"2026-11-30T08:00:00Z\",\"related\":[117]}");
        assert!(anna.ok(&["doctor"]).starts_with("no problems"), "{}", anna.ok(&["doctor"]));
        anna.ok(&["set", "117", "--state", "backlog"]);
        assert!(import(&file, &[]).1.starts_with("0 issues and 0 milestones imported, 3 issues and 2 milestones were here already and stay as they are"));
        // It cannot have been created after it was completed.
        import(&json!({"issues": [{"number": 8, "title": "No date", "state": "done", "completed": "2026-11-30T08:00:00Z"}]}), &[]);
        assert_eq!(anna.ok(&["show", "8", "--json", "created"]).trim(), "{\"created\":\"2026-11-30T08:00:00Z\"}");
        assert!(anna.ok(&["show", "117"]).contains("Backlog"));
        assert!(anna.ok(&["new", "Next"]).starts_with("PAY-118 "));
        // One wrong issue keeps all of them out, and the reason names it.
        let good = json!({"number": 200, "title": "Good", "state": "todo"});
        for (wrong, reason) in [
            (json!({"number": 1, "title": "Other", "state": "todo"}), "PAY-1 exists already"),
            (json!({"number": 117, "title": "Other", "state": "todo"}), "PAY-117 exists already"),
            (json!({"number": 200, "title": "Twice", "state": "todo"}), "twice"),
            (json!({"number": 201, "title": "a", "state": "todo", "due": "x"}), "PAY-201: due: no date"),
            (json!({"number": 201, "title": "a", "state": "In Progress"}), "PAY-201"),
            (json!({"number": 201, "title": "a", "state": "open"}), "Valid: Backlog"),
            (json!({"number": 201, "title": "a", "state": "todo", "milestone": 5}), "M5"),
            (json!({"number": 201, "title": "a", "state": "todo", "milestone": 22}), "closed"),
            (json!({"number": 201, "title": "a", "state": "todo", "blocked_by": [500]}), "PAY-500"),
            (json!({"number": 201, "title": "a", "state": "todo", "blocked_by": [201]}), "itself"),
            (json!({"number": 201, "title": "a", "state": "todo", "completed": "2026-11-30T08:00:00Z"}), "PAY-201"),
            (json!({"title": "a", "state": "todo"}), "number"),
            (json!({"number": 9_223_372_036_854_775_806_u64, "title": "a", "state": "todo"}), "number"),
            (json!({"number": 201, "title": "a", "state": "todo", "criteria": [{"text": "b", "checked": true}]}), "issues[1].criteria[0].checked"),
            (json!({"number": 201, "title": "a", "state": "todo", "comments": [{"at": "2026-12-21T08:00:00Z", "by": "c", "text": "d", "to": "e"}]}), "to"),
            (json!({"number": 201, "title": "a", "state": "todo", "links": [{"kind": "pr", "url": "u", "label": "b"}]}), "links[0].label"),
            (json!({"number": 201, "title": "a", "state": "todo", "progress": {"plan": [{"text": "b", "by": "c"}]}}), "progress.plan[0].by"),
        ] {
            let (code, text) = import(&json!({"issues": [good, wrong]}), &[]);
            assert!(code == 1 && text.contains(reason), "{kind}: {code} {text}, expected {reason}");
        }
        assert!(!anna.ok(&["ls", "--all"]).contains("Good"));
        assert!(import(&json!({"milestones": [{"number": 30, "title": "Later", "due": "soon"}]}), &[]).1.contains("milestone M30: due: no date"));
        assert!(import(&json!({"milestones": [{"number": 30, "title": "Later", "goal": "a"}]}), &[]).1.contains("milestones[0].goal"));
        assert_eq!(import(&json!({}), &[]).0, 1, "an empty file is a mistake");
        if kind == "server" {
            drop(world.server.take());
            let (code, text) = import(&json!({"issues": [good]}), &["--check"]);
            assert!(code == 0 && text.contains("not reachable") && text.contains("can be imported"), "{code} {text}");
        }
    }
}

/// What the script cannot take over, it names instead of dropping it.
#[test]
fn tr_07_the_script_for_backlog_md_drops_nothing_silently() {
    let (_world, anna) = World::new("sqlite");
    let folder = anna.folder.join("backlog");
    fs::create_dir_all(folder.join("tasks")).unwrap();
    fs::create_dir_all(folder.join("drafts")).unwrap();
    fs::create_dir_all(folder.join("archive/tasks")).unwrap();
    let script = |options: &[&str]| {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/from-backlog.py");
        let output = Command::new("python3").arg("-B").arg(script).arg(&folder).args(options).output().unwrap();
        (output.status.success(), output.stdout, String::from_utf8(output.stderr).unwrap())
    };
    assert!(!script(&[]).0, "a folder without tasks is the wrong one");
    let head = |number: u32, status: &str, more: &str| {
        format!(
            "---\nid: T-{number}\ntitle: Task {number}\nstatus: {status}\nassignee:\n  - '@carl'\ncreated_date: '2026-12-01T08:00:00Z'\nupdated_date: '2026-12-09T08:00:00Z'\n{more}---\n\n## Description\n\nText\n"
        )
    };
    let task = |number: u32, text: String| fs::write(folder.join(format!("tasks/t-{number}.md")), text).unwrap();
    let history = "workflow_history:\n  - at: '2026-12-01T08:00:00Z'\n    status: To Do\n  - at: '2026-12-05T08:00:00Z'\n    from: To Do\n    status: Done\n    checked: {ac: [1]}\n";
    task(1, head(1, "Done", &format!("type: bug\n{history}")) + "\n## Acceptance Criteria\n\n<!-- AC:BEGIN -->\n- [X] #1 Works\n<!-- AC:END -->\n");
    task(2, head(2, "In Progress", "parent_task_id: T-3\n"));
    task(3, head(3, "To Do", ""));
    fs::write(folder.join("archive/tasks/t-7.md"), head(7, "Done", "")).unwrap();
    fs::write(folder.join("drafts/draft-1.md"), head(1, "Draft", "").replace("id: T-1", "id: DRAFT-1").replace("Task 1", "Idea")).unwrap();
    let (fine, tasks, left_out) = script(&["--include-drafts"]);
    assert!(fine && left_out.contains("T-7"), "{left_out}");
    fs::write(anna.folder.join("tasks.json"), tasks).unwrap();
    anna.ok(&["import", "tasks.json"]);
    assert_eq!(
        anna.ok(&["show", "1", "--json", "completed,criteria,labels"]).trim(),
        r#"{"completed":"2026-12-05T08:00:00Z","criteria":[{"done":true,"text":"Works"}],"labels":["bug"]}"#
    );
    // Somebody was at it elsewhere, so no agent may simply claim it.
    let second = anna.ok(&["show", "2", "--comments"]);
    assert!(second.contains("Needs Attention") && second.contains("@carl") && second.contains("PAY-3"), "{second}");
    assert!(anna.ok(&["show", "8"]).contains("Idea"), "7 belongs to the archived one");
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    for (text, reason) in [
        (head(3, "To Do", "references:\n  - docs/a.md\n"), "references"),
        (head(3, "To Do", "priority: Urgent\n"), "priority"),
        (head(3, "To Do", "priority: critical\n"), "priority"),
        (head(3, "To Do", "") + "\n## Acceptance Criteria\n\n- [ ] #1 First line\n  second line\n", "second line"),
        (head(3, "To Do", "") + "\n## Definition of Done\n\n- [ ] #1 Tested\n", "Definition of Done"),
        (head(3, "To Do", "") + "\n## Description\n\nTwice\n", "Description"),
    ] {
        task(3, text);
        let (fine, partial, said) = script(&[]);
        assert!(partial.is_empty());
        assert!(!fine && said.contains(reason), "{said}, expected {reason}");
        if reason == "priority" {
            assert!(said.contains("t-3.md") && said.contains("high, medium or low") && said.len() < 320, "{said}");
        }
    }
    for (field, expected) in [("", 0), ("priority: High\n", 2), ("priority: medium\n", 3), ("priority: low\n", 4)] {
        task(3, head(3, "To Do", field));
        let (fine, tasks, said) = script(&[]);
        assert!(fine, "{said}");
        let records: Value = serde_json::from_slice(&tasks).unwrap();
        assert_eq!(records["issues"][2]["priority"], expected);
    }
}

#[test]
fn tr_15_bu_42_backlog_snapshot_maps_links_and_reports_one_correction() {
    let temp = Folder::new();
    let folder = temp.0.join("backlog");
    for subfolder in ["tasks", "drafts", "archive/tasks", "archive/drafts", "completed"] {
        fs::create_dir_all(folder.join(subfolder)).unwrap();
    }
    let write = |path: &str, id: &str, title: &str, other: &str| {
        fs::write(folder.join(path), format!("---\nid: {id}\ntitle: {title}\nstatus: To Do\n{other}---\n\n## Description\n\n{title} body\n")).unwrap();
    };
    let convert = |options: &[&str]| {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/from-backlog.py");
        // Check the script entry point in a fresh process that cannot launch tracker commands.
        Command::new("python3")
            .arg("-I")
            .arg("-S")
            .arg("-B")
            .arg("-c")
            .arg(concat!(
                "import os, runpy, sys\n",
                "os.environ.clear()\n",
                "def deny_launch(event, args):\n",
                "    if event in ('os.exec', 'os.fork', 'os.forkpty', 'os.posix_spawn', 'os.spawn', 'os.system', 'subprocess.Popen'):\n",
                "        os._exit(99)\n",
                "sys.addaudithook(deny_launch)\n",
                "sys.argv.pop(0)\n",
                "runpy.run_path(sys.argv[0], run_name='__main__')\n",
            ))
            .arg(script)
            .arg(&folder)
            .args(options)
            .output()
            .unwrap()
    };

    write("tasks/task-1.md", "TASK-1", "Parent", "reporter: '@jules'\n");
    write("tasks/task-1.10.md", "TASK-1.10", "Sibling", "parent_task_id: task-1\ndependencies:\n  - TASK-1.2.1\n");
    write("tasks/task-1.2.md", "TASK-1.2", "Child", "parent_task_id: task-1\n");
    write("tasks/task-1.2.1.md", "TASK-1.2.1", "Grandchild", "parent_task_id: TASK-1.2\n");
    write("archive/tasks/task-7.md", "TASK-7", "Archived", "");
    write("completed/task-11.md", "TASK-11", "Previously completed", "");
    write("drafts/draft-10.md", "DRAFT-10", "Private later", "dependencies:\n  - DRAFT-2\n");
    write("drafts/draft-2 - Private first.md", "DRAFT-2", "Private first", "parent_task_id: TASK-1.2\n");
    fs::write(folder.join("archive/drafts/draft-99 - Private archive.md"), [0xff]).unwrap();

    let show = |output: Output| {
        let diagnostic = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "{diagnostic}");
        (serde_json::from_slice::<Value>(&output.stdout).unwrap(), diagnostic)
    };
    let (file, diagnostic) = show(convert(&[]));
    assert!(diagnostic.contains("2 drafts") && diagnostic.contains("TASK-7") && diagnostic.contains("TASK-11"), "{diagnostic}");
    assert!(!format!("{file}{diagnostic}").contains("Private"));
    let issues: Vec<_> = file["issues"].as_array().unwrap().iter().map(|issue| (issue["number"].as_u64().unwrap(), issue)).collect();
    assert_eq!(issues.iter().map(|(number, _)| *number).collect::<Vec<_>>(), [1, 12, 13, 14]);
    let parent = issues[0].1;
    assert!(parent["description"].as_str().unwrap().contains("Backlog.md reporter: @jules"));
    assert_eq!(parent["links"], json!([{"kind":"other","url":"backlog:TASK-1"}]));
    assert!(parent["assignee"].is_null() && parent["comments"] == json!([]));
    assert_eq!(issues[1].1["links"], json!([{"kind": "other", "url": "backlog:TASK-1.2"}]));
    assert_eq!(issues[1].1["parent"], 1);
    assert_eq!(issues[2].1["parent"], 12);
    assert_eq!(issues[3].1["blocked_by"], json!([13]));

    let (opted_in, _) = show(convert(&["--include-drafts"]));
    assert_eq!(opted_in["issues"][4]["number"], 15);
    assert_eq!(opted_in["issues"][4]["state"], "backlog");
    assert_eq!(opted_in["issues"][4]["labels"], json!(["postponed"]));
    assert_eq!(opted_in["issues"][4]["parent"], 12);
    assert_eq!(opted_in["issues"][4]["links"], json!([{"kind": "other", "url": "backlog:DRAFT-2"}]));
    assert_eq!(opted_in["issues"][5]["number"], 16);
    assert_eq!(opted_in["issues"][5]["blocked_by"], json!([15]));
    let (_world, anna) = World::new("sqlite");
    fs::write(anna.folder.join("tasks.json"), opted_in.to_string()).unwrap();
    let checked = anna.ok(&["import", "tasks.json", "--check"]);
    assert!(checked.contains("6 issues"), "{checked}");
    assert_eq!(anna.ok(&["ls", "--all", "--json", "number"]).trim(), "[]");
    anna.ok(&["import", "tasks.json"]);
    let imported: Value = serde_json::from_str(&anna.ok(&["show", "13", "14", "15", "16", "--json", "number,parent,blocked_by,links"])).unwrap();
    assert_eq!(imported[0]["parent"], 12);
    assert_eq!(imported[1]["blocked_by"], json!([13]));
    assert_eq!(imported[2]["links"], json!([{"kind": "other", "url": "backlog:DRAFT-2", "source": true}]));
    assert_eq!(imported[3]["blocked_by"], json!([15]));

    // A malformed draft must be invisible to the default conversion, including its diagnostics.
    fs::write(folder.join("drafts/draft-10.md"), [0xff]).unwrap();
    assert_eq!(show(convert(&[])).0, file);

    let refuse = |reason: &str, action: &str| {
        let output = convert(&[]);
        let diagnostic = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(1), "{diagnostic}");
        assert!(output.stdout.is_empty());
        assert!(diagnostic.len() <= 320 && diagnostic.lines().count() == 1, "{diagnostic}");
        assert!(diagnostic.contains(reason) && diagnostic.contains(action), "{diagnostic}");
        assert!(!diagnostic.contains("Traceback") && !diagnostic.contains("Private"), "{diagnostic}");
    };
    for (other, reason, action) in [
        ("parent_task_id: TASK-90\n", "TASK-90", "correct"),
        ("milestone: wrong-2\n", "wrong-2", "correct"),
        ("dependencies:\n  - TASK-7\n", "TASK-7", "restore"),
        ("parent_task_id: DRAFT-2\n", "DRAFT-2", "--include-drafts"),
        ("parent_task_id: TASK-1..2\n", "parent_task_id", "correct"),
        ("dependencies:\n  - TASK-1\n    - TASK-1.2\n", "dependencies", "correct"),
        ("id: TASK-1\n", "duplicate", "correct"),
    ] {
        write("tasks/task-1.10.md", "TASK-1.10", "Sibling", other);
        refuse(reason, action);
    }
    write("tasks/task-1.10.md", "TASK-1.20", "Sibling", "");
    refuse("filename", "correct");
    write("tasks/task-1.10.md", "TASK-1.10", "Sibling", "parent_task_id: task-1\ndependencies:\n  - TASK-1.2.1\n");
    write("archive/tasks/other-1.md", "OTHER-1", "Clash", "");
    refuse("OTHER-1", "correct");
    fs::remove_file(folder.join("archive/tasks/other-1.md")).unwrap();
    assert_eq!(show(convert(&[])).0, file);
    let source = folder.join("tasks/task-1.10.md");
    let original = fs::read_to_string(&source).unwrap();
    fs::write(source, original + "\n<!-- financial decision -->\n").unwrap();
    assert!(show(convert(&[])).0["issues"][3]["description"].as_str().unwrap().contains("<!-- financial decision -->"));
}

#[test]
fn bu_24_reporting_cannot_reassign_or_damage_a_claim() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Check", "--state", "todo"]);
    let claim = ["next", "--run", "manual", "--hours", "4", "--json", "name"];
    let receipt = anna.ok(&claim);
    let before = anna.ok(&["show", "1", "--json", "runs"]);
    let report = |facts: &str| anna.run(&["record", "1", "--run", "manual", "--facts", facts, "--minutes-left", "30"]);
    let (code, bad) = report(r#"{"id":"other","model":"small"}"#);
    assert!(code == 1 && bad.contains("id") && bad.contains("--facts") && bad.len() <= 128, "{code}: {bad}");
    assert_eq!(anna.ok(&["show", "1", "--fresh", "--json", "runs"]), before);
    for changes in [
        r#"{"added":["x"]}"#,
        r#"{"since":"1","added":"x"}"#,
        r#"{"since":"1","renamed":[["x"]]}"#,
        r#"{"since":"1","planned":[]}"#,
        r#"{"unknown":"x","added":[]}"#,
    ] {
        let (code, bad) = report(&format!(r#"{{"changes":{changes}}}"#));
        assert!(code == 1 && bad.contains("--facts changes"), "{code}: {bad}");
    }
    assert_eq!(anna.ok(&["show", "1", "--fresh", "--json", "runs"]), before);
    let (code, good) = report(r#"{"model":"small","messages":1}"#);
    assert!(code == 0 && good == "1 run recorded\n", "{code}: {good}");
    assert_eq!(anna.ok(&claim), receipt);
    let after: Value = serde_json::from_str(&anna.ok(&["show", "1", "--fresh", "--json", "runs"])).unwrap();
    assert_eq!(after["runs"].as_array().unwrap().len(), 1);
    assert_eq!(after["runs"][0]["id"], "manual");
    assert_eq!(after["runs"][0]["messages"], 1);
    assert_ne!(after["runs"][0]["deadline"], serde_json::from_str::<Value>(&before).unwrap()["runs"][0]["deadline"]);
}

#[test]
fn bu_24_out_of_range_claims_and_extensions_have_no_side_effects() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Check", "--state", "todo"]);
    for hours in ["100000000", "18446744073709551615"] {
        anna.fails(2, &["next", "--run", "manual", "--hours", hours], &["--hours", "9999"]);
    }
    assert!(anna.ok(&["ls", "--ready"]).contains("PAY-1 Todo"));
    let claim = ["next", "--run", "manual", "--hours", "4", "--json", "name"];
    let receipt = anna.ok(&claim);
    let before = anna.ok(&["show", "1", "--json", "runs"]);
    for minutes in ["6000000000", "18446744073709551615"] {
        let (code, reply) = anna.run(&["record", "1", "--run", "manual", "--minutes-left", minutes]);
        assert!(code == 2 && reply.contains("--minutes-left") && reply.contains("9999") && reply.len() <= 128, "{code}: {reply}");
    }
    assert_eq!(anna.ok(&["show", "1", "--fresh", "--json", "runs"]), before);
    assert_eq!(anna.ok(&claim), receipt);
}

#[test]
fn sc_04_bu_25_a_lost_claim_can_be_recovered_after_a_different_selection() {
    let (world, anna) = World::new("git");
    anna.ok(&["label", "db", "ui", "cli"]);
    for labels in ["db,cli", "db,cli", "ui"] {
        anna.ok(&["new", labels, "--state", "todo", "--label", labels]);
    }
    killed_before_the_reply(&world, &anna, &["next", "--label", "db,cli"]);
    assert!(anna.ok(&["next", "--label", "ui"]).starts_with("PAY-3 In Progress"));
    let recovered = anna.ok(&["next", "--label", "CLI", "--label", "db,cli", "--json", "name"]);
    assert_eq!(recovered.trim(), r#"{"name":"PAY-1"}"#);
    assert_eq!(anna.ok(&["ls", "--ready", "--json", "name"]).trim(), r#"[{"name":"PAY-2"}]"#);
}

#[test]
fn bu_27_totals_keep_the_exact_limit_and_do_not_wrap_an_overflowing_dimension() {
    let (_w, d) = World::new("sqlite");
    let stats = || {
        let text = d.ok(&["stats", "--json"]);
        assert!(text.len() <= 320, "{text}");
        serde_json::from_str::<Value>(&text).unwrap()
    };
    d.ok(&["label", "one", "two"]);
    for (n, label, input) in [("1", "one", u64::MAX), ("2", "two", 2)] {
        d.ok(&["new", label, "--label", label, "--state", "todo"]);
        d.ok(&["next", "--run", label, "--hours", "1"]);
        let counts = json!({"tokens":{"input":input,"cached":1_u64<<63,"output":5}});
        d.ok(&["record", n, "--run", label, "--facts", &counts.to_string()]);
        d.ok(&["finish", n, "Recorded"]);
        if n == "1" {
            assert_eq!(stats()["tokens"], counts["tokens"]);
        }
    }
    d.ok(&["new", "Unreported", "--state", "todo"]);
    d.ok(&["next"]);
    d.ok(&["finish", "3", "No report"]);
    let sum = stats();
    assert_eq!(sum["tokens"], json!({"input":"overflow","cached":"overflow","output":10}));
    assert_eq!(sum["runs_without_tokens"], 1);
    let response = d.ok(&["stats"]);
    assert!(
        response.contains("overflow input, overflow cached input, 10 output") && response.contains("unknown for 1 of 3 runs") && response.len() <= 340,
        "{response}"
    );
    assert!(d.ok(&["stats", "--markdown"]).contains("overflow input"));
    let groups: Value = serde_json::from_str(&d.ok(&["stats", "--by", "label", "--json"])).unwrap();
    let first = groups.as_array().unwrap().iter().find(|row| row["name"] == "one").unwrap();
    assert_eq!(first["tokens"]["input"], u64::MAX);
}

/// A new session goes on with everything an ended one held. It knows the issues, so they are not printed again.
#[test]
fn cl_49_bu_56_several_named_issues_are_claimed_together_or_not_at_all() {
    for kind in ["git", "sqlite"] {
        let (world, anna) = World::new(kind);
        let publications =
            || if kind == "git" { git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap() } else { 0 };
        for title in ["Refund", "Export", "Receipt", "Later"] {
            anna.ok(&["new", title, "--state", "todo", "--criterion", "Shows EUR"]);
        }
        // What waits only for another one of them is no obstacle.
        anna.ok(&["set", "2", "--blocked-by", "1"]);
        anna.ok(&["set", "4", "--blocked-by", "3"]);
        let runs = |id: &str| serde_json::from_str::<Value>(&anna.ok(&["show", id, "--json", "runs"])).unwrap()["runs"].as_array().unwrap().len();
        let before = publications();
        anna.fails(1, &["next", "1", "2", "4"], &["nothing was claimed", "PAY-4", "PAY-3"]);
        assert_eq!((runs("1"), runs("2"), publications()), (0, 0, before));
        let reply = anna.ok(&["next", "1", "2", "3", "2"]);
        assert!(["Refund", "Export", "Receipt"].iter().all(|title| reply.matches(title).count() == 1), "{reply}");
        assert!(reply.contains("trk finish-many -"), "{reply}");
        anna.fails(2, &["next", "1", "2", "--json", "name"], &["trk show 1 2 --json name"]);
        assert_eq!(publications(), before + u32::from(kind == "git"));
        // Said again it shows them again and claims nothing new.
        anna.ok(&["next", "1", "2", "3"]);
        assert_eq!((runs("1"), runs("3"), publications()), (1, 1, before + u32::from(kind == "git")));
        // They count as read, so the handover needs no further look.
        let entries = [1, 2, 3].map(|n| json!({"id": n, "summary": "Done", "met": [1]}));
        let handover = json!({ "issues": entries });
        fs::write(anna.folder.join("handover.json"), handover.to_string()).unwrap();
        anna.ok(&["finish-many", "handover.json"]);
        anna.fails(2, &["next", "1", "2", "--json", "name"], &["several IDs"]);
    }
}

#[test]
fn cl_39_bu_45_several_claims_are_taken_over_together_or_not_at_all() {
    for kind in ["git", "sqlite"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        for title in ["One", "Two", "Three", "Four", "Five"] {
            anna.ok(&["new", title, "--description", "Print EUR", "--criterion", "EUR", "--state", "todo"]);
        }
        for id in ["1", "2", "3"] {
            assert_eq!(session(&anna, "old", &["next", id]).0, 0);
        }
        session(&ben, "ben", &["next", "4"]);
        let runs = || anna.ok(&["show", "1", "2", "3", "--fresh", "--json", "number,state,runs"]);
        let before = runs();
        // On one machine everybody shares the clone, so this is then the claim of another session.
        let foreign = if kind == "git" { "held by ben" } else { "claimed by other sessions" };
        for (last, reason) in [("4", foreign), ("5", "PAY-5 is not claimed")] {
            let (code, refusal) = session(&anna, "new", &["next", "1", "2", last, "--take-over"]);
            assert!(code == 1 && refusal.contains(reason) && refusal.len() <= 224, "{} {refusal}", refusal.len());
        }
        assert_eq!(runs(), before);

        session(&anna, "new", &["show", "1"]);
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--description", "Print USD"]);
        let take = ["next", "1", "2,3", "--take-over"];
        let output = anna.command(&take).env("TRK_SESSION", "new").stdout(std::process::Stdio::null()).output().unwrap();
        assert!(output.status.success());
        let after = runs();
        assert_ne!(after, before);
        assert_eq!(session(&anna, "new", &take), (0, "PAY-1, PAY-2, PAY-3 taken over\n".into()));
        assert_eq!(runs(), after, "a repetition takes nothing again");
        assert_eq!(session(&anna, "old", &["note", "2", "Late"]).0, 1);
        assert_eq!(session(&anna, "new", &["finish", "1", "Prints EUR", "--met", "1"]).0, 1, "the description has changed since it was read");
        assert!(anna.ok(&["ls", "--state", "in-progress"]).contains("PAY-1 "));
        assert_eq!(session(&anna, "new", &["note", "2", "Goes on"]).0, 0);
    }
}

/// Of several sessions one may still be at work, so its claims are named once before anybody can call them ended.
#[test]
fn cl_39_claims_of_different_sessions_are_named_before_they_are_replaced() {
    let (_world, anna) = World::new("sqlite");
    for title in ["One", "Two", "Three"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    for id in ["1", "2", "3"] {
        assert_eq!(session(&anna, "old", &["next", id]).0, 0);
    }
    assert_eq!(session(&anna, "busy", &["next", "1", "--take-over"]).0, 0);
    let take = ["next", "1", "2", "3", "--take-over"];
    let (code, refusal) = session(&anna, "new", &take);
    assert!(code == 1 && ["PAY-1 at", "PAY-2 at", "PAY-3 at"].iter().all(|part| refusal.contains(part)) && refusal.len() <= 224, "{refusal}");
    assert_eq!(session(&anna, "busy", &["note", "1", "Still here"]).0, 0);
    // A claim made since then is again unknown, and the others are not taken without it.
    assert_eq!(session(&anna, "third", &["next", "1", "--take-over"]).0, 0);
    let (code, refusal) = session(&anna, "new", &take);
    assert!(code == 1 && refusal.contains("PAY-1 at") && !refusal.contains("PAY-2"), "{refusal}");
    assert_eq!(session(&anna, "new", &take), (0, "PAY-1, PAY-2, PAY-3 taken over\n".into()));
    // An earlier single take-over by somebody else and back again never reuses a run.
    assert_eq!(session(&anna, "busy", &["next", "1", "--take-over"]).0, 0);
    let (code, _) = session(&anna, "new", &take);
    assert_eq!((code, session(&anna, "new", &take).0), (1, 0));
    assert_eq!(session(&anna, "new", &["note", "1", "Goes on"]).0, 0);
    anna.ok(&["set", "1", "--state", "done"]);
    let (code, refusal) = session(&anna, "new", &take);
    assert!(code == 1 && refusal.contains("PAY-1 is in Done") && refusal.contains("Nothing was changed"), "{refusal}");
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

/// TASK-1.1 has no number of its own. A new TASK-2 with the same title once took its place, and its content was lost.
#[test]
fn tr_07_a_second_import_never_takes_one_source_task_for_another() {
    let (_world, anna) = World::new("sqlite");
    let folder = anna.folder.join("backlog");
    fs::create_dir_all(folder.join("tasks")).unwrap();
    let write = |id: &str, title: &str| {
        fs::write(folder.join(format!("tasks/{id}.md")), format!("---\nid: {id}\n{title}\nstatus: To Do\n---\n\n## Description\n\nBody of {id}\n")).unwrap();
    };
    let convert = || {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/from-backlog.py");
        let output = Command::new("python3").arg("-B").arg(script).arg(&folder).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        fs::write(anna.folder.join("import.json"), output.stdout).unwrap();
    };
    write("TASK-1", "title: >-\n  Handle issue\n  #123 crash and more");
    write("TASK-1.1", "title: Write tests");
    convert();
    anna.ok(&["import", "import.json"]);
    assert!(anna.ok(&["show", "1"]).contains("Handle issue #123 crash and more"));
    anna.ok(&["import", "import.json"]);
    write("TASK-2", "title: Write tests");
    convert();
    let before = anna.ok(&["ls", "--all", "--json", "number,title,description,links"]);
    anna.fails(1, &["import", "import.json"], &["PAY-2 came from backlog:TASK-1.1", "backlog:TASK-2"]);
    assert_eq!(anna.ok(&["ls", "--all", "--json", "number,title,description,links"]), before);
    anna.ok(&["import", "import.json", "--renumber"]);
    assert!(anna.ok(&["show", "2"]).contains("Body of TASK-1.1") && anna.ok(&["show", "3"]).contains("Body of TASK-2"));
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

/// Whoever is asked for work now needed `trk new` and `trk next`, two calls and two pushes (evaluation of 0.2.0, 2027-01-01).
#[test]
fn cl_82_bu_81_an_issue_is_created_and_claimed_in_one_change() {
    let (_world, desk) = World::new("sqlite");
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["points", "--add", "Tests pass"]);
    let (_, reply) = desk.run(&["new", "Refund", "--claim", "--description", "Discounts", "--criterion", "EUR", "--criterion", "USD"]);
    // What the agent has just written is not repeated, and what it cannot know is said.
    assert!(reply.starts_with("PAY-1 In Progress anna  Refund\n") && reply.contains("2 \"done when\" points") && reply.contains("P1 Tests pass"), "{reply}");
    assert!(!reply.contains("EUR") && !reply.contains("Discounts") && reply.len() <= 130, "{} {reply}", reply.len());
    let issue: Value = serde_json::from_str(&desk.ok(&["show", "1", "--json", "state,runs,history"])).unwrap();
    assert_eq!((issue["state"].as_str(), issue["runs"].as_array().map(Vec::len)), (Some("In Progress"), Some(1)), "{issue}");
    assert_eq!(desk.ok(&["finish", "1", "Done", "--met", "1,2,P1"]).lines().next(), Some("PAY-1 Review"));
    // The same with --state todo, which the instructions have shown until now.
    assert!(desk.ok(&["new", "Export", "--state", "todo", "--claim", "--criterion", "CSV"]).starts_with("PAY-2 In Progress"));
    assert!(desk.ok(&["new", "No point", "--claim"]).contains("No \"done when\" point yet"));
    // What a template brings has to be read before it can be confirmed.
    std::fs::write(desk.folder.join("bug.json"), r#"{"issue":{"description":"Say what happens","criteria":["A test fails without the fix"]}}"#).unwrap();
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["template", "bug", "--define", "bug.json"]);
    let reply = desk.ok(&["new", "Crash", "--claim", "--template", "bug"]);
    assert!(reply.contains("In Progress") && reply.contains("Say what happens") && reply.contains("[ ]1 A test fails without the fix"), "{reply}");
    desk.ok(&["doctor"]);
}

#[test]
fn cl_82_what_cannot_be_claimed_is_not_created_either() {
    let (_world, desk) = World::new("sqlite");
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    person.ok(&["settings", "--add-member", "ben"]);
    desk.ok(&["new", "First", "--state", "todo"]);
    for (options, reason) in
        [(&["--blocked-by", "1"][..], "blocked by PAY-1"), (&["--assignee", "ben"], "assigned to ben"), (&["--state", "backlog"], "in Backlog")]
    {
        let words: Vec<&str> = ["new", "Second", "--claim"].iter().chain(options).copied().collect();
        // No advice with the number of an issue that does not exist.
        let (code, reply) = desk.run(&words);
        assert!(code == 1 && reply.contains(reason) && reply.contains("nothing was created") && !reply.contains("PAY-2"), "{reply}");
    }
    desk.fails(2, &["new", "Second", "--claim", "--draft"], &["--draft"]);
    desk.fails(2, &["new", "Second", "--claim", "--children", "1"], &["--children"]);
    // Where somebody decides first what agents find, no option goes round that.
    person.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents"]);
    for state in [&[][..], &["--state", "todo"]] {
        let words: Vec<&str> = ["new", "Second", "--claim"].iter().chain(state).copied().collect();
        desk.fails(1, &words, &["nothing was created", "Triage", "without --claim"]);
    }
    assert_eq!(serde_json::from_str::<Value>(&desk.ok(&["ls", "--all", "--json", "number"])).unwrap(), serde_json::json!([{"number": 1}]));
    assert!(person.ok(&["new", "By hand", "--claim"]).starts_with("PAY-2 In Progress"));
}

#[test]
fn cl_82_a_lost_reply_neither_creates_nor_claims_twice() {
    let (_world, desk) = World::new("sqlite");
    let words = ["new", "Refund", "--claim", "--criterion", "EUR"];
    // Nobody reads the reply, so the command does not know that it has arrived.
    for _ in 0..2 {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        desk.command(&words).stdout(writer).status().unwrap();
    }
    assert!(desk.ok(&words).starts_with("PAY-1 In Progress anna  Refund"));
    let rows: Value = serde_json::from_str(&desk.ok(&["ls", "--all", "--json", "number,runs"])).unwrap();
    assert_eq!((rows.as_array().unwrap().len(), rows[0]["runs"].as_array().unwrap().len()), (1, 1), "{rows}");
    // Once it has arrived, the same words are a new wish.
    assert!(desk.ok(&words).starts_with("PAY-2 In Progress"));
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
