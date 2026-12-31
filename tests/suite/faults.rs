//! What can go wrong around git itself: killed or silent processes, unclear answers, unusual clones. A script takes git's place where a real git cannot be made to fail on demand.

use crate::kit::*;
use serde_json::json;
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    time::{Duration, Instant, SystemTime},
};
use trk::{
    rules::View,
    storage::{self, Backend, Change, Error, Outcome, Place},
    tracker::{Copy, Failure},
};

fn script(path: &Path, body: &str) {
    crate::kit::program(path, &format!("#!/bin/sh\n{body}\n"));
}

/// Writes issues with a `git` that runs `body` first. There, `$real` is the real git, and `has <word>` tells whether an argument is `<word>`.
fn write_with(team: &Team, body: &str, count: usize) -> Child {
    let folder = team.root.0.join("bin");
    fs::create_dir_all(&folder).unwrap();
    let real = String::from_utf8(std::process::Command::new("sh").args(["-c", "command -v git"]).output().unwrap().stdout).unwrap();
    script(
        &folder.join("git"),
        &format!("real={}\nargs=\" $* \"\nhas() {{ case \"$args\" in *\" $1 \"*) return 0;; esac; return 1; }}\n{body}\nexec \"$real\" \"$@\"", real.trim()),
    );
    let path = format!("{}:{}", folder.display(), std::env::var("PATH").unwrap());
    writer_command(team, 1, "w", count, None).env("PATH", path).stderr(Stdio::null()).spawn().unwrap()
}

fn numbers(mut child: Child) -> Vec<u64> {
    let numbers = acknowledged(child.stdout.take().unwrap());
    child.wait().unwrap();
    numbers
}

fn with_timeout(directory: &Path, seconds: u64) -> storage::Result<Box<dyn Backend>> {
    let place = Place { tracker: "product".into(), directory: directory.into(), data: directory.into() };
    storage::open(json!({"backend": "git", "branch": "tasks", "timeout_seconds": seconds}).as_object().unwrap(), &place)
}

/// A clone whose remote is reached through `ssh`, for which the script `body` stands in. There, `serve` runs what the real ssh would run on the host.
fn over_ssh(team: &Team, body: &str) -> PathBuf {
    machine_over_ssh(team, 3, body)
}

fn machine_over_ssh(team: &Team, machine: usize, body: &str) -> PathBuf {
    let directory = team.settings(machine).1.directory;
    let ssh = team.root.0.join(format!("ssh-{machine}.sh"));
    script(&ssh, &format!("serve() {{ for last; do :; done; eval \"$last\"; }}\n{body}"));
    git(&directory, &["config", "core.sshCommand", &ssh.to_string_lossy()]);
    git(&directory, &["config", "ssh.variant", "simple"]);
    let url = format!("ssh://host.invalid{}", team.root.0.join("remote.git").display());
    git(&directory, &["remote", "set-url", "origin", &url]);
    directory
}

/// GB-07 for the command that replaces a branch.
#[test]
fn compacting_a_code_branch_is_refused() {
    let team = Team::new("git");
    let directory = team.settings(0).1.directory;
    fs::write(directory.join("more.txt"), "more").unwrap();
    git(&directory, &["add", "more.txt"]);
    git(&directory, &["commit", "-q", "--no-gpg-sign", "-m", "more"]);
    git(&directory, &["push", "-q", "origin", "main"]);
    let before = git(&team.root.0.join("remote.git"), &["rev-parse", "main"]);
    let place = team.settings(0).1;
    let backend = storage::open(json!({"backend": "git", "branch": "main"}).as_object().unwrap(), &place).unwrap();
    assert!(matches!(backend.compact(), Err(Error::Denied(reason)) if reason.contains("no tracker")));
    assert_eq!(git(&team.root.0.join("remote.git"), &["rev-parse", "main"]), before);
}

/// A killed `trk` can leave a git behind that finishes later. Here it does so at the worst moment, right after our own commit was built.
#[test]
fn a_leftover_git_cannot_replace_our_commit() {
    let team = Team::new("git");
    let directory = team.settings(1).1.directory;
    let tree = git(&directory, &["rev-parse", "origin/HEAD^{tree}"]);
    let foreign = git(&directory, &["commit-tree", "--no-gpg-sign", &tree, "-m", "left over"]);
    let body = format!(
        "if has fast-import; then \"$real\" \"$@\"; code=$?; \"$real\" -C '{}' update-ref refs/trk/product/next {foreign}; exit $code; fi",
        directory.display()
    );
    assert_eq!(numbers(write_with(&team, &body, 2)), [1, 2]);
    let state = team.state();
    assert_eq!(state.record("issues/2").unwrap().unwrap()["id"], "w-1");
    assert_eq!(git(&directory, &["for-each-ref", "--format=%(refname)", "refs/trk"]), "refs/trk/product/known\nrefs/trk/product/next");
}

#[test]
fn lock_files_of_a_killed_git_do_not_turn_success_into_failure() {
    let team = Team::new("git");
    let backend = team.open(1);
    let base = backend.sync(None).unwrap().revision;
    let folder = team.settings(1).1.directory.join(".git/refs/trk/product");
    let lock = |name: &str| File::create(folder.join(name)).unwrap();
    lock("next.lock");
    let known = lock("known.lock");
    let change = command("while locked");
    let outcome = backend.commit(&base, &[Change::put("issues/1", json!({"number": 1}))], &change).unwrap();
    assert!(matches!(outcome, Outcome::Accepted(_)), "{outcome:?}");
    known.set_modified(SystemTime::now() - Duration::from_secs(120)).unwrap();
    assert!(backend.find(&change.id).unwrap().is_some());
    assert!(!folder.join("known.lock").exists());
}

#[test]
fn gb_08_a_silent_connection_ends_with_its_helpers() {
    let team = Team::new("git");
    // The helper of the helper keeps the pipes open, like a password dialog or a stuck proxy.
    let directory = over_ssh(&team, "sleep 30 & sleep 30");
    let start = Instant::now();
    let result = with_timeout(&directory, 1).unwrap().sync(None);
    assert!(matches!(result, Err(Error::Unreachable(ref reason)) if reason.contains("in time")), "{result:?}");
    assert!(start.elapsed() < Duration::from_secs(20), "took {:?}", start.elapsed());
}

/// Like ssh with `ControlPersist`, where a process stays for the next connection.
#[test]
fn a_helper_that_stays_does_not_hold_up_a_success() {
    let team = Team::new("git");
    let directory = over_ssh(&team, "sleep 40 & serve \"$@\"");
    let start = Instant::now();
    with_timeout(&directory, 30).unwrap().sync(None).unwrap();
    assert!(start.elapsed() < Duration::from_secs(30), "took {:?}", start.elapsed());
}

#[test]
fn a_slow_download_that_moves_is_not_cut_off() {
    let team = Team::new("git");
    let directory = over_ssh(&team, "for i in 1 2 3 4 5 6 7 8; do echo \"remote: still counting $i\" >&2; sleep 0.5; done; serve \"$@\"");
    with_timeout(&directory, 3).unwrap().sync(None).unwrap();
}

#[test]
fn missing_rights_are_refused_at_once() {
    let team = Team::new("git");
    let directory = over_ssh(&team, "case \"$*\" in *receive-pack*) echo 'ERROR: Permission to host/product denied to ben.' >&2; exit 1;; esac; serve \"$@\"");
    let backend = with_timeout(&directory, 30).unwrap();
    let mut copy = Copy::in_memory();
    let result = add_issue(&*backend, &mut copy, "a");
    assert!(matches!(result, Err(Failure::Denied(ref reason)) if reason.contains("Permission")), "{result:?}");
}

/// The host stores the change, but its report is missing or incomplete.
#[test]
fn gb_08_an_unclear_answer_to_a_push_is_looked_up() {
    for answer in ["", "printf 'To x\\n!\\t%s:refs/heads/tasks\\t[remote failure] (remote failed to report status)\\nDone\\n' 1234"] {
        let team = Team::new("git");
        let marker = team.root.0.join("once");
        let body = format!("if has push && [ ! -e '{0}' ]; then touch '{0}'; \"$real\" \"$@\" >/dev/null 2>&1; {answer}\nexit 1; fi", marker.display());
        assert_eq!(numbers(write_with(&team, &body, 2)), [1, 2]);
        assert!(marker.exists());
        assert_eq!(team.state().record("tracker").unwrap().unwrap()["next"], 3, "stored twice");
    }
}

#[test]
fn a_clone_without_the_whole_history_does_not_compact() {
    let team = Team::new("git");
    let mut copy = Copy::in_memory();
    for id in ["a", "b"] {
        add_issue(&*team.open(0), &mut copy, id).unwrap();
    }
    let shallow = clone(&team.root.0, "shallow", &["--depth", "1", "--no-single-branch"]);
    let before = git(&team.root.0.join("remote.git"), &["rev-parse", "tasks"]);
    let result = with_timeout(&shallow, 30).unwrap().compact();
    assert!(matches!(result, Err(Error::Denied(ref reason)) if reason.contains("full clone")), "{result:?}");
    assert_eq!(git(&team.root.0.join("remote.git"), &["rev-parse", "tasks"]), before);
    assert!(team.open(0).compact().unwrap().is_some());
}

/// Before version 2.31, git printed the unknown option back and reported success.
#[test]
fn an_old_git_is_refused_without_leaving_files() {
    let team = Team::new("git");
    // Only where the repository lies elsewhere, as in a worktree, git is asked for it.
    let folder = team.settings(1).1.directory;
    let elsewhere = team.root.0.join("elsewhere.git");
    fs::rename(folder.join(".git"), &elsewhere).unwrap();
    fs::write(folder.join(".git"), format!("gitdir: {}\n", elsewhere.display())).unwrap();
    let before = fs::read_dir(&folder).unwrap().count();
    let body = "if has --path-format=absolute; then echo --path-format=absolute; echo .git; exit 0; fi";
    assert_eq!(numbers(write_with(&team, body, 1)), [0u64; 0]);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), before);
    let here = fs::read_dir(".").unwrap().filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with("--path")).count();
    assert_eq!(here, 0);
}

/// GB-01: with a distant host, many more commits meet a tip that has moved. Three simulated machines, each connection delayed on both ways.
#[test]
fn gb_01_writers_with_a_distant_host_lose_nothing_and_claim_once() {
    const EACH: u64 = 2;
    let team = Team::new("git");
    for machine in 0..3 {
        machine_over_ssh(&team, machine, "sleep 0.2; serve \"$@\"; code=$?; sleep 0.2; exit $code");
    }
    let writers: Vec<_> = (0..3).map(|m| writer(&team, m, &format!("w{m}"), EACH as usize)).collect();
    let mut stored: Vec<_> = writers.into_iter().flat_map(numbers).collect();
    stored.sort_unstable();
    assert_eq!(stored, (1..=3 * EACH).collect::<Vec<_>>());
    let winners: usize = std::thread::scope(|scope| {
        let team = &team;
        let claims: Vec<_> = (0..3)
            .map(|m| {
                scope.spawn(move || {
                    let backend = team.open(m);
                    let mut copy = Copy::in_memory();
                    copy.sync(&*backend).unwrap();
                    usize::from(claim(&*backend, &mut copy, 1, &format!("agent-{m}")).unwrap())
                })
            })
            .collect();
        claims.into_iter().map(|c| c.join().unwrap()).sum()
    });
    assert_eq!(winners, 1);
}
