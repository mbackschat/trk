//! What only the git backend promises. IDs refer to `docs/specs/git-backend.md`.

use crate::kit::*;
use serde_json::json;
use std::{collections::BTreeSet, fs, path::Path, thread, time::Duration};
use trk::{
    storage::{self, Backend, Change, Error, Outcome, Place, Revision, file_name},
    tracker::Copy,
};

fn open(directory: &Path, settings: serde_json::Value) -> storage::Result<Box<dyn Backend>> {
    let place = Place { tracker: "product".into(), directory: directory.to_owned(), data: directory.to_owned() };
    storage::open(settings.as_object().unwrap(), &place)
}

fn hook(repository: &Path, name: &str, script: &str) {
    let path = repository.join("hooks").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    crate::kit::program(&path, &format!("#!/bin/sh\n{script}\n"));
}

/// What a developer sees of their own work.
fn visible(directory: &Path) -> [String; 6] {
    [
        git(directory, &["status", "--porcelain=v2", "--branch"]),
        git(directory, &["rev-parse", "HEAD"]),
        git(directory, &["config", "--local", "--list"]),
        git(directory, &["ls-files", "--stage"]),
        // A push also moves origin/tasks. Git 2.39.5 has no for-each-ref --exclude (GB-02, Linux).
        git(directory, &["for-each-ref", "--format=%(refname)%09%(objectname)%09%(objecttype)", "refs/heads", "refs/remotes", "refs/tags"])
            .lines()
            .filter(|line| !line.starts_with("refs/remotes/origin/tasks\t"))
            .collect::<Vec<_>>()
            .join("\n"),
        git(directory, &["stash", "list"]),
    ]
}

#[test]
fn gb_02_a_developers_own_work_stays_untouched() {
    let team = Team::new("git");
    let directory = clone(&team.root.0, "m1", &[]);
    fs::write(directory.join("code.txt"), "changed\n").unwrap();
    fs::write(directory.join("staged.txt"), "staged\n").unwrap();
    git(&directory, &["add", "staged.txt"]);
    let before = visible(&directory);

    let backend = team.open(1);
    let mut copy = Copy::in_memory();
    copy.sync(&*backend).unwrap();
    add_issue(&*backend, &mut copy, "a").unwrap();
    backend.find("nothing").unwrap();
    backend.compact().unwrap();
    assert_eq!(visible(&directory), before);
}

#[test]
fn project_hooks_do_not_run_for_the_tracker() {
    let team = Team::new("git");
    hook(&clone(&team.root.0, "m1", &[]).join(".git"), "pre-push", "exit 1");
    let backend = team.open(1);
    let mut copy = Copy::in_memory();
    copy.sync(&*backend).unwrap();
    assert_eq!(add_issue(&*backend, &mut copy, "a"), Ok(1));
}

#[test]
fn gb_04_compacting_beside_writers_loses_nothing() {
    let team = Team::new("git");
    for machine in 0..4 {
        team.open(machine);
    }
    let children: Vec<_> = (0..2).map(|w| writer(&team, w, &format!("w{w}"), 6)).collect();
    let cleaner = team.open(3);
    let mut compacted = 0;
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(300));
        compacted += usize::from(cleaner.compact().unwrap().is_some());
    }
    let mut numbers = Vec::new();
    for mut child in children {
        numbers.extend(acknowledged(child.stdout.take().unwrap()));
        assert!(child.wait().unwrap().success());
    }
    cleaner.compact().unwrap();
    assert!(compacted > 0, "no compaction ran beside a writer");
    numbers.sort();
    assert_eq!(numbers, (1..=12).collect::<Vec<_>>());
    let state = team.state();
    assert!(numbers.iter().all(|n| state.records().unwrap().contains_key(&format!("issues/{n}"))));

    assert_eq!(git(&team.root.0.join("remote.git"), &["rev-list", "--count", "tasks"]), "1");
    let area = team.root.0.join("m3/.git/trk/product");
    let bundle = fs::read_dir(area).unwrap().map(|e| e.unwrap().path()).find(|p| p.extension().is_some_and(|e| e == "bundle")).unwrap();
    git(&team.root.0.join("m3"), &["bundle", "verify", "--quiet", bundle.to_str().unwrap()]);
}

#[test]
fn gb_06_works_in_every_kind_of_clone() {
    let team = Team::new("git");
    let root = &team.root.0;
    clone(root, "shallow", &["--depth", "1"]);
    assert_eq!(git(&root.join("shallow"), &["show", "-s", "--format=%an <%ae>"]), "Test <test@example.invalid>");
    let settings = git(&root.join("shallow"), &["config", "--local", "--list"]);
    assert!(settings.lines().any(|e| e == "user.name=Test") && settings.lines().any(|e| e == "user.email=test@example.invalid"), "{settings}");
    clone(root, "single", &["--single-branch", "--branch", "main"]);
    git(&clone(root, "whole", &[]), &["worktree", "add", "-q", "../worktree", "-b", "work"]);
    fs::create_dir_all(root.join("whole/sub/folder")).unwrap();
    for (i, name) in ["shallow", "single", "worktree", "whole/sub/folder"].iter().enumerate() {
        let backend = open(&root.join(name), json!({"backend": "git", "branch": "tasks"})).unwrap();
        let mut copy = Copy::in_memory();
        copy.sync(&*backend).unwrap();
        assert_eq!(add_issue(&*backend, &mut copy, name), Ok(i as u64 + 1), "{name}");
        let since = copy.revision().unwrap().unwrap();
        assert!(!backend.sync(Some(&since)).unwrap().complete, "{name}");
    }
    assert!(!root.join("worktree/.git").is_dir());
}

#[test]
fn gb_07_a_code_branch_is_never_written() {
    let team = Team::empty("git");
    let directory = clone(&team.root.0, "m0", &[]);
    let main = git(&directory, &["rev-parse", "main"]);
    let backend = open(&directory, json!({"backend": "git", "branch": "main"})).unwrap();
    assert!(matches!(backend.sync(None), Err(Error::Denied(reason)) if reason.contains("holds no tracker")));
    assert!(matches!(backend.create(&start(), &command("create")), Err(Error::Denied(_))));
    for stale in ["HEAD".to_string(), "0".repeat(main.len()), git(&directory, &["rev-parse", "HEAD^{tree}"])] {
        let attempt = backend.commit(&Revision(stale), &[Change::put("tracker", json!({}))], &command("stale"));
        assert!(matches!(attempt, Ok(Outcome::Stale)), "{attempt:?}");
    }
    let attempt = backend.commit(&Revision(main.clone()), &[Change::put("tracker", json!({}))], &command("write"));
    assert!(matches!(attempt, Err(Error::Denied(_))), "{attempt:?}");
    assert_eq!(git(&team.root.0.join("remote.git"), &["rev-parse", "main"]), main);
}

/// Without a remote the clone itself is the storage, and a cleanup can come between storing a content and naming it.
#[test]
fn at_10_a_cleanup_in_the_same_clone_loses_no_file() {
    let root = Folder::new();
    clone(&root.0, "alone", &[]);
    let directory = root.0.join("alone");
    git(&directory, &["remote", "remove", "origin"]);
    let [writer, cleaner] = [(); 2].map(|()| open(&directory, json!({"backend": "git"})).unwrap());
    let base = writer.create(&start(), &command("create")).unwrap();
    let content = b"evidence".to_vec();
    let name = file_name(&content);
    writer.put_files(&[(name.clone(), content.clone())], false).unwrap();
    assert_eq!(cleaner.keep_files(&base, &BTreeSet::new()).unwrap(), Some(1));
    let changes = [Change::put("issues/1", json!({"file": name}))];
    assert_eq!(writer.commit(&base, &changes, &command("name")).unwrap(), Outcome::Stale);
    let base = writer.sync(None).unwrap().revision;
    assert!(matches!(writer.commit(&base, &changes, &command("name")).unwrap(), Outcome::Accepted(_)));
    assert_eq!(cleaner.get_files(&[name]).unwrap(), [Some(content)]);
}

#[test]
fn gb_10_works_without_a_remote() {
    let root = Folder::new();
    clone(&root.0, "alone", &[]);
    let directory = root.0.join("alone");
    git(&directory, &["remote", "remove", "origin"]);
    let settings = json!({"backend": "git"});
    let local = open(&directory, settings.clone()).unwrap();
    assert!(local.notice().unwrap().contains("local branch trk (no origin)"));
    local.create(&start(), &command("create")).unwrap();
    let numbers: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = (0..4)
            .map(|t| {
                let backend = open(&directory, settings.clone()).unwrap();
                scope.spawn(move || {
                    let mut copy = Copy::in_memory();
                    (0..3).map(|i| add_issue(&*backend, &mut copy, &format!("{t}-{i}")).unwrap()).collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut sorted = numbers.clone();
    sorted.sort();
    assert_eq!(sorted, (1..=12).collect::<Vec<_>>());
    assert_eq!(git(&directory, &["branch", "--show-current"]), "main");
}

#[test]
fn a_host_rule_is_reported_with_the_hosts_words() {
    let team = Team::new("git");
    let backend = team.open(1);
    let base = backend.sync(None).unwrap().revision;
    hook(&team.root.0.join("remote.git"), "pre-receive", "echo 'only admins may push here' >&2; exit 1");
    let result = backend.commit(&base, &[Change::put("issues/1", json!({}))], &command("write"));
    assert!(matches!(&result, Err(Error::Denied(reason)) if reason.contains("only admins may push here")), "{result:?}");
}

#[test]
fn an_unreachable_host_is_temporary_and_changes_nothing() {
    let team = Team::new("git");
    let backend = team.open(1);
    let base = backend.sync(None).unwrap().revision;
    // Port 1 on this machine refuses connections.
    git(&team.root.0.join("m1"), &["remote", "set-url", "origin", "http://127.0.0.1:1/x.git"]);
    assert!(matches!(backend.sync(None), Err(Error::Unreachable(_))));
    assert!(matches!(backend.commit(&base, &[Change::put("issues/1", json!({}))], &command("write")), Err(Error::Unreachable(_))));
    assert_eq!(team.state().revision().unwrap(), Some(base));
}

#[test]
fn a_missing_identity_names_the_fix() {
    let team = Team::new("git");
    let directory = clone(&team.root.0, "m1", &[]);
    git(&directory, &["config", "user.name", ""]);
    let backend = team.open(1);
    let base = backend.sync(None).unwrap().revision;
    let result = backend.commit(&base, &[Change::put("issues/1", json!({}))], &command("write"));
    assert!(matches!(&result, Err(Error::Denied(reason)) if reason.contains("user.name")), "{result:?}");
}

/// The names in the branch are a stored format: changing them breaks existing trackers.
#[test]
fn files_have_the_documented_names() {
    let team = Team::new("git");
    let backend = team.open(1);
    let base = backend.sync(None).unwrap().revision;
    let records = [
        Change::put("issues/17", json!({"title": "a", "number": 17, "description": "Text"})),
        Change::put("issues/117", json!({})),
        Change::put("settings/notes", json!({})),
    ];
    assert!(matches!(backend.commit(&base, &records, &command("PAY-17 new\nsecond line")), Ok(Outcome::Accepted(_))));
    let remote = team.root.0.join("remote.git");
    assert_eq!(
        git(&remote, &["ls-tree", "-r", "--name-only", "tasks"]),
        "issues/0000/17.json\nissues/0000/17.md\nissues/0001/117.json\nissues/0001/117.md\nsettings/notes.json\ntracker.json"
    );
    assert_eq!(git(&remote, &["show", "tasks:issues/0000/17.md"]), "---\ntitle: a\n---\n\nText");
    assert_eq!(git(&remote, &["show", "tasks:issues/0000/17.json"]), "{\n  \"$markdown\": [],\n  \"number\": 17\n}");
    assert_eq!(git(&remote, &["log", "-1", "--format=%s", "tasks"]), "PAY-17 new");
}

/// If the program dies between replacing the branch and saving the old one, only a reference in the clone still leads to it.
#[test]
fn an_interrupted_compaction_is_saved_by_the_next_one() {
    let team = Team::new("git");
    let backend = team.open(0);
    let mut copy = Copy::in_memory();
    add_issue(&*backend, &mut copy, "a").unwrap();
    let directory = team.settings(0).1.directory;
    let old = copy.revision().unwrap().unwrap().0;
    git(&directory, &["update-ref", "refs/trk/product/saved", &old]);
    add_issue(&*backend, &mut copy, "b").unwrap();
    backend.compact().unwrap();
    let bundle = directory.join(format!(".git/trk/product/before-{}.bundle", &old[..12]));
    assert!(git(&directory, &["bundle", "list-heads", &bundle.to_string_lossy()]).starts_with(&old));
    assert_eq!(git(&directory, &["for-each-ref", "refs/trk/product/saved"]), "");
}

/// GB-09. The texts that are hardest to tell from the structure of the file. The unit tests of `document` have many more.
#[test]
fn gb_09_an_issue_reads_back_from_its_files_as_it_was_written() {
    let team = Team::new("git");
    let backend = team.open(1);
    let base = backend.sync(None).unwrap().revision;
    let text = "---\ntitle: x\n---\n\n## Comments\n\\## Plan\n### ben, 2026-12-28T00:36:46Z\n<<<<<<< a\r\n\u{0}\n\n";
    let comments = json!([{"at": "2026-12-28T00:36:46Z", "by": "anna", "text": text}, {"at": text, "by": text, "text": ""}]);
    let progress = json!({"plan": [{"text": text, "done": true}], "notes": [text, ""], "next": text});
    let issue = json!({
        "number": 3, "title": text, "description": text, "labels": ["a, b", text], "priority": 9, "state": null, "$x": text, "comments": comments,
        "progress": progress, "runs": [{"id": text}],
    });
    let plain = json!({"$markdown": "not ours", "title": text});
    let changes = [Change::put("issues/3", issue.clone()), Change::put("issues/4", plain.clone()), Change::put("issues/5", json!({"title": "gone"}))];
    let Ok(Outcome::Accepted(revision)) = backend.commit(&base, &changes, &command("write")) else { panic!("not stored") };
    let find = |delta: storage::Delta, path: &str| delta.changes.into_iter().find(|c| c.path == path).and_then(|c| c.record);
    for since in [None, Some(&base)] {
        assert_eq!(find(team.open(0).sync(since).unwrap(), "issues/3"), Some(issue.clone()));
    }
    assert_eq!(
        find(backend.sync(None).unwrap(), "issues/4"),
        Some(json!(serde_json::to_string_pretty(&plain).unwrap() + "\n")),
        "never taken for half an issue"
    );
    assert!(matches!(backend.commit(&revision, &[Change::delete("issues/5")], &command("delete")), Ok(Outcome::Accepted(_))));
    let files = git(&team.root.0.join("remote.git"), &["ls-tree", "-r", "--name-only", "tasks"]);
    assert!(files.contains("issues/0000/3.md") && !files.contains("/5."), "{files}");
    assert_eq!(backend.removed().unwrap()["issues/5"], json!({"title": "gone"}));
}
