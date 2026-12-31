//! What only a tracker in the checkout promises. IDs refer to `docs/specs/folder-backend.md`.

use crate::cli::{Desk, World};
use std::fs;

fn world() -> (World, Desk) {
    let (world, anna) = World::new("git-folder");
    git(&anna, &["config", "user.name", "Anna"]);
    git(&anna, &["config", "user.email", "anna@example.invalid"]);
    (world, anna)
}

fn git(desk: &Desk, arguments: &[&str]) -> String {
    crate::kit::git(&desk.folder, arguments)
}

fn commit(desk: &Desk) {
    git(desk, &["add", "-A"]);
    git(desk, &["commit", "--quiet", "-m", "work"]);
}

fn stored(desk: &Desk) -> std::path::PathBuf {
    desk.folder.join(".trk/records/PAY")
}

/// The four commands of a solo developer, with the same replies as from one file.
#[test]
fn fb_01_a_solo_journey_needs_no_git_and_says_the_same_as_sqlite() {
    let journey = |desk: &Desk| {
        [&["new", "Test", "--state", "todo"][..], &["next", "1"], &["note", "1", "first"], &["finish", "1", "Checked"]].map(|words| desk.ok(words)).join("")
    };
    let (_folder, anna) = world();
    let (_file, ben) = World::new("sqlite");
    assert_eq!(journey(&anna), journey(&ben));
    let shown = fs::read_to_string(stored(&anna).join("issues/1.md")).unwrap();
    assert!(shown.contains("title: Test") && shown.contains("first") && shown.contains("Checked"), "{shown}");
    assert_eq!(git(&anna, &["status", "--porcelain", "--untracked-files=all"]).lines().filter(|line| !line.starts_with("??")).count(), 0, "nothing is staged");
    // Attachments travel with the commit too.
    fs::write(anna.folder.join("log.txt"), "trace").unwrap();
    anna.ok(&["comment", "1", "see it", "--attach", "log.txt"]);
    assert_eq!(fs::read_dir(stored(&anna).join("files")).unwrap().count(), 1);
}

/// Somebody finishes an issue on a branch and goes back to a base that still shows it as Todo.
#[test]
fn fb_02_an_older_branch_can_be_read_and_not_changed() {
    let (_world, anna) = world();
    anna.ok(&["new", "Refund", "--state", "todo"]);
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "-b", "feature"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["finish", "1", "Done"]);
    anna.ok(&["new", "Found on the way"]);
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "main"]);
    // At once, although a copy of the newer state was read a moment ago.
    let shown = anna.ok(&["show", "1"]);
    assert!(shown.starts_with("(PAY is at revision ") && shown.contains("PAY-1 Todo") && !shown.contains("Done"), "{shown}");
    anna.fails(1, &["show", "1", "--json", "number"], &["last seen on feature"]);
    for change in [&["next"][..], &["new", "Hotfix"], &["comment", "1", "x"], &["set", "1", "--priority", "high"], &["note", "1", "late"]] {
        let (code, reply) = anna.run(change);
        assert!(code == 1 && reply.len() <= 240 + "error: ".len(), "{change:?}: {} {reply}", reply.len());
        assert!(change[0] == "note" || reply.contains("last seen on feature") && reply.contains("trk doctor --repair"), "{change:?}: {reply}");
    }
    assert_eq!(git(&anna, &["status", "--porcelain"]), "", "a refusal and a read leave the files alone");
    // One command brings only the issues. What was here is an older state that the repository knows, so nothing has to be kept.
    let said = anna.ok(&["doctor", "--repair"]);
    assert!(said.starts_with("wrote revision ") && !said.contains("before"), "{said}");
    assert!(anna.ok(&["show", "1"]).starts_with("PAY-1 Review"));
    assert_eq!(anna.ok(&["new", "Hotfix"]), "PAY-3 Backlog  Hotfix\n", "numbers go on");
    // Now feature is the older one.
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "feature"]);
    anna.fails(1, &["next"], &["last seen on main"]);
    // Both sides wrote the list of files, and only one of them is right.
    let merge = std::process::Command::new("git").args(["merge", "--quiet", "main"]).current_dir(&anna.folder).output().unwrap();
    assert!(!merge.status.success());
    anna.fails(1, &["show", "1"], &["is not one complete state", "snapshot"]);
    git(&anna, &["checkout", "main", "--", ".trk/records/PAY"]);
    commit(&anna);
    assert!(anna.ok(&["ls", "--all"]).contains("Hotfix"));
    anna.ok(&["comment", "3", "merged"]);
}

#[test]
fn fb_02_a_claim_and_its_notes_wait_on_their_branch() {
    let (_world, anna) = world();
    anna.ok(&["new", "Refund", "--state", "todo"]);
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "-b", "feature"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["note", "1", "kept for later"]);
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "main"]);
    anna.fails(1, &["finish", "1", "Done"], &["last seen on feature"]);
    assert!(!anna.ok(&["show", "1"]).contains("kept for later"));
    git(&anna, &["checkout", "--quiet", "feature"]);
    anna.ok(&["finish", "1", "Done"]);
    let shown = anna.ok(&["show", "1"]);
    assert!(shown.contains("PAY-1 Review") && shown.contains("kept for later"), "{shown}");
}

#[test]
fn fb_02_files_of_several_states_are_refused_and_can_be_written_again() {
    let (_world, anna) = world();
    anna.ok(&["new", "Refund", "--description", "Half cents"]);
    anna.ok(&["new", "Other"]);
    commit(&anna);
    let issue = stored(&anna).join("issues/1.md");
    let good = fs::read_to_string(&issue).unwrap();
    let broken = |what: &str, named: &str| {
        for command in [&["show", "1"][..], &["new", "x"]] {
            let (code, reply) = anna.run(command);
            assert!(code == 1 && reply.contains(named) && reply.contains("trk doctor --repair") && reply.len() <= 280, "{what}: {} {reply}", reply.len());
        }
    };
    fs::write(&issue, good.replace("Half", "Whole")).unwrap();
    broken("changed by hand", "issues/1.md");
    fs::remove_file(&issue).unwrap();
    broken("missing", "issues/1.md");
    std::os::unix::fs::symlink("/etc/hosts", &issue).unwrap();
    broken("a link", "issues/1.md");
    fs::remove_file(&issue).unwrap();
    fs::write(&issue, &good).unwrap();
    assert!(anna.ok(&["show", "1"]).contains("Half cents"), "the same content is the same file");
    fs::write(stored(&anna).join("issues/9.json"), "{}").unwrap();
    broken("not in the list", "issues/9.json");
    // What was there is kept, and only the newest state counts.
    let said = anna.ok(&["doctor", "--repair"]);
    let kept = said.trim().rsplit(' ').next().unwrap();
    assert!(std::path::Path::new(kept).join("issues/9.json").exists(), "{said}");
    assert_eq!(anna.ok(&["new", "Third"]), "PAY-3 Backlog  Third\n");
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
}

/// Two branches change different issues, and Git could join their files without a word.
#[test]
fn fb_02_a_merge_of_two_states_is_a_conflict() {
    let (_world, anna) = world();
    anna.ok(&["new", "One"]);
    commit(&anna);
    git(&anna, &["branch", "old"]);
    anna.ok(&["new", "Two"]);
    commit(&anna);
    // A copied repository has the right to write as well, which cannot be noticed. Its changes still do not mix.
    let copy = anna.folder.with_file_name("copy");
    assert!(std::process::Command::new("cp").args(["-R", anna.folder.to_str().unwrap(), copy.to_str().unwrap()]).status().unwrap().success());
    let elsewhere = anna.at(copy.clone(), anna.home.clone());
    elsewhere.fails(1, &["new", "Three"], &["PAY is changed only in"]);
    assert!(elsewhere.ok(&["ls", "--all"]).contains("Two"));
    // A folder with another name is the same checkout.
    fs::remove_dir_all(&copy).unwrap();
    fs::rename(&anna.folder, &copy).unwrap();
    assert_eq!(elsewhere.ok(&["new", "Three"]), "PAY-3 Backlog  Three\n");
}

#[test]
fn fb_02_a_clone_and_a_branch_without_the_tracker_cannot_begin_it_again() {
    let (world, anna) = world();
    git(&anna, &["commit", "--quiet", "--allow-empty", "-m", "before"]);
    anna.ok(&["new", "One"]);
    commit(&anna);
    let clone = world.root.0.join("clone");
    git(&anna, &["clone", "--quiet", ".", clone.to_str().unwrap()]);
    let ben = anna.at(clone, world.root.0.join("home-ben"));
    assert!(ben.ok(&["show", "1"]).contains("PAY-1 Backlog  One"));
    ben.fails(1, &["new", "Two"], &["can only be read in this clone", "trk move"]);
    git(&anna, &["checkout", "--quiet", "HEAD~1"]);
    for backend in ["git-folder", "sqlite"] {
        anna.fails(1, &["init", "--key", "PAY", "--backend", backend], &["PAY belongs to a tracker in this repository", "last seen on main", "--existing"]);
    }
    git(&anna, &["checkout", "--quiet", "main"]);
}

/// The command ends after the change is accepted and before the files have it.
#[test]
fn fb_01_an_interrupted_change_is_completed_by_the_next_command() {
    let (_world, anna) = world();
    anna.ok(&["new", "One"]);
    let read = |name: &str| fs::read(anna.folder.join(name)).unwrap();
    let files = [".git/trk/pay.written", ".trk/records/PAY/snapshot", ".trk/records/PAY/tracker.json", ".trk/records/PAY/tracker.json"];
    for complete in 0..files.len() {
        let before: Vec<_> = files.iter().map(|name| read(name)).collect();
        let title = format!("Issue {complete}");
        anna.ok(&["new", &title]);
        for (name, content) in files.iter().zip(&before).take(files.len() - complete) {
            fs::write(anna.folder.join(name), content).unwrap();
        }
        assert!(anna.ok(&["ls", "--all"]).contains(&title), "{complete}");
        assert!(anna.ok(&["new", &format!("Next {complete}")]).contains("Backlog"));
    }
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
}

/// Changed on main, committed on a branch made afterwards.
#[test]
fn fb_02_a_state_that_was_never_committed_here_is_not_said_to_be_here() {
    let (_world, anna) = world();
    anna.ok(&["new", "One"]);
    commit(&anna);
    anna.ok(&["new", "Two"]);
    git(&anna, &["checkout", "--quiet", "-b", "fix;id"]);
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "main"]);
    anna.fails(1, &["new", "Three"], &["which main no longer has", "trk doctor --repair"]);
    git(&anna, &["checkout", "--quiet", "fix;id"]);
    anna.ok(&["ls"]);
    git(&anna, &["checkout", "--quiet", "main"]);
    anna.fails(1, &["new", "Three"], &["last seen on fix;id", "trk doctor --repair"]);
    anna.ok(&["doctor", "--repair"]);
    assert_eq!(anna.ok(&["new", "Three"]), "PAY-3 Backlog  Three\n");
}

#[test]
fn fb_02_a_second_working_copy_only_reads() {
    let (world, anna) = world();
    anna.ok(&["new", "One", "--state", "todo"]);
    commit(&anna);
    let tree = world.root.0.join("tree");
    git(&anna, &["worktree", "add", "--quiet", "-b", "other", tree.to_str().unwrap()]);
    let second = anna.at(tree, anna.home.clone());
    assert!(second.ok(&["show", "1"]).contains("PAY-1 Todo"));
    second.fails(1, &["next"], &["PAY is changed only in"]);
    second.fails(1, &["doctor", "--repair"], &["PAY is changed only in"]);
    anna.ok(&["next"]);
}

/// A team repository beside the code, and a tracker with a bit of everything.
fn populated() -> (World, Desk, [&'static str; 8]) {
    let (world, anna) = world();
    crate::kit::git(&world.root.0, &["init", "--quiet", "--bare", "team.git"]);
    git(&anna, &["remote", "add", "origin", &format!("file://{}/team.git", world.root.0.display())]);
    fs::write(anna.folder.join("log.txt"), "trace").unwrap();
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "Half cents"]);
    anna.ok(&["comment", "1", "see it", "--attach", "log.txt"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["finish", "1", "Done"]);
    commit(&anna);
    git(&anna, &["branch", "early"]);
    anna.ok(&["new", "Part", "--parent", "1", "--state", "todo"]);
    (world, anna, ["move", "main", "team", "--backend", "git", "--remote", "origin", "--preview"])
}

fn approval(preview: &str) -> &str {
    preview.trim_end().rsplit_once("--apply ").unwrap().1
}

/// The code repository and the tracker's own one are the same here. `gb_10` covers a separate one.
#[test]
fn fb_03_a_move_shows_what_it_does_and_does_only_that() {
    let (world, anna, preview) = populated();
    let plain = &preview[..7];
    anna.fails(2, plain, &["look at it first", "--preview"]);
    anna.fails(1, &preview, &["nothing was changed", "not committed: .trk/records/PAY/"]);
    commit(&anna);
    let shown = anna.ok(&preview);
    assert!(shown.contains("2 issues (0 closed), last number 2, 1 attachment") && shown.contains("team.git, branch trk"), "{shown}");
    let old = [plain, &["--apply", approval(&shown)]].concat();
    // Another issue since then.
    anna.ok(&["new", "Later"]);
    commit(&anna);
    anna.fails(1, &old, &["changed since that preview"]);
    anna.ok(&["next", "2"]);
    anna.fails(1, &preview, &["PAY-2 by anna", "not committed"]);
    anna.ok(&["finish", "2", "Done"]);
    commit(&anna);
    let shown = anna.ok(&preview);
    let apply = [plain, &["--apply", approval(&shown)]].concat();
    let before = anna.ok(&["show", "1", "--history"]);
    // The same name for another repository.
    crate::kit::git(&world.root.0, &["init", "--quiet", "--bare", "other.git"]);
    let (team, other) = (format!("file://{}/team.git", world.root.0.display()), format!("file://{}/other.git", world.root.0.display()));
    git(&anna, &["remote", "set-url", "origin", &other]);
    anna.fails(1, &apply, &["changed since that preview"]);
    git(&anna, &["remote", "set-url", "origin", &team]);
    let moved = anna.ok(&apply);
    // Without the address, whose length is not ours.
    let size = shown.replace(&team, "").len() + moved.replace(&team, "").len();
    assert!(moved.starts_with("moved \"main\" to \"team\"") && size <= 700, "{size}\n{shown}\n{moved}");
    // The reply was lost, and then somebody has deleted the archive.
    let again = anna.ok(&apply);
    let (archive, aside) = (stored(&anna), world.root.0.join("aside"));
    fs::rename(&archive, &aside).unwrap();
    assert_eq!(anna.ok(&apply), again);
    fs::rename(&aside, &archive).unwrap();
    assert!(again.contains("already. Nothing was changed") && again.len() <= 160, "{again}");
    assert_eq!(anna.ok(&["show", "1", "--history"]), before);
    let name = anna.ok(&["files", "1", "A1", "--get"]);
    assert_eq!(fs::read_to_string(anna.folder.join(name.trim())).unwrap(), "trace");
    assert_eq!(anna.ok(&["new", "In the team"]), "PAY-4 Backlog  In the team\n");
    assert!(anna.ok(&apply).contains("already"), "a later change does not matter");
    commit(&anna);
    git(&anna, &["push", "--quiet", "origin", "main"]);
    let clone = world.root.0.join("clone");
    git(&anna, &["clone", "--quiet", "--branch", "main", &team, clone.to_str().unwrap()]);
    // A clone does not take the name of its author along.
    crate::kit::git(&clone, &["config", "user.name", "ben"]);
    crate::kit::git(&clone, &["config", "user.email", "ben@example.org"]);
    let ben = anna.at(clone, world.root.0.join("home-ben"));
    assert_eq!(ben.ok(&["show", "1", "--history"]), before);
    assert_eq!(ben.ok(&["new", "From a clone"]), "PAY-5 Backlog  From a clone\n");
}

#[test]
fn fb_04_no_old_checkout_opens_the_moved_tracker_again() {
    let (_world, anna, preview) = populated();
    commit(&anna);
    let shown = anna.ok(&preview);
    let apply = [&preview[..7], &["--apply", approval(&shown)]].concat();
    anna.ok(&apply);
    let files = stored(&anna);
    let closed = fs::read(files.join("tracker.json")).unwrap();
    // The configuration from before, with the files as they are now, and then both from before.
    git(&anna, &["checkout", "HEAD", "--", ".trk/config.toml"]);
    for change in [&["new", "x"][..], &["next", "1"], &["doctor", "--repair"]] {
        let (_, reply) = anna.run(change);
        assert!(reply.contains("team") || change[0] == "doctor", "{change:?}: {reply}");
    }
    assert_eq!(fs::read(files.join("tracker.json")).unwrap(), closed);
    git(&anna, &["checkout", "--quiet", "--force", "early"]);
    let read = anna.ok(&["show", "1"]);
    assert!(read.contains("has moved to \"team\"") && read.contains("PAY-1 Review"), "{read}");
    anna.fails(1, &["new", "x"], &["has moved to \"team\"", "Get the current .trk/config.toml"]);
    anna.fails(1, &preview, &["has moved to \"team\""]);
    // What the store says counts, also after the files of an earlier commit were taken over.
    anna.ok(&["doctor", "--repair"]);
    anna.fails(1, &["new", "x"], &["moved to \"team\""]);
    git(&anna, &["checkout", "--quiet", "--force", "--orphan", "empty"]);
    git(&anna, &["rm", "-r", "--quiet", "--force", "."]);
    let _ = fs::remove_dir_all(anna.folder.join(".trk"));
    anna.fails(1, &["init", "--key", "PAY", "--backend", "git-folder"], &["PAY belongs to a tracker"]);
}

/// The newest work is lost, and an older state must not become the tracker of a team.
#[test]
fn fb_04_an_older_state_cannot_be_moved() {
    let (_world, anna, preview) = populated();
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "early"]);
    anna.fails(1, &preview, &["nothing was changed", "last seen on main"]);
    // Another copy of the repository has gone on by itself.
    git(&anna, &["checkout", "--quiet", "main"]);
    git(&anna, &["checkout", "--quiet", "-b", "foreign"]);
    let list = stored(&anna).join("snapshot");
    let text = fs::read_to_string(&list).unwrap();
    let revision = text.lines().find_map(|line| line.strip_prefix("revision ")).unwrap().to_owned();
    fs::write(&list, text.replace(&revision, "99-foreign")).unwrap();
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "main"]);
    anna.fails(1, &preview, &["foreign has other changes to PAY"]);
}

/// Between closing and copying, and between copying and the new configuration.
#[test]
fn fb_03_an_interrupted_move_goes_on_with_the_same_approval() {
    let (world, anna, preview) = populated();
    commit(&anna);
    let config = fs::read(anna.folder.join(".trk/config.toml")).unwrap();
    let shown = anna.ok(&preview);
    let apply = [&preview[..7], &["--apply", approval(&shown)]].concat();
    let team = world.root.0.join("team.git");
    // The host takes the connection and refuses the new branch without saying why: nobody knows whether it was stored.
    let hook = team.join("hooks/pre-receive");
    fs::create_dir_all(team.join("hooks")).unwrap();
    crate::kit::program(&hook, "#!/bin/sh\nkill -9 $PPID\n");
    let (code, reply) = anna.run(&apply);
    fs::remove_file(&hook).unwrap();
    assert_ne!(code, 0, "{reply}");
    if reply.contains("stays closed") {
        anna.fails(1, &["new", "x"], &["moved to \"team\""]);
        anna.fails(1, &preview, &["this move has begun", "--apply"]);
        anna.fails(1, &[&preview[..7], &["--apply", "000000000000"]].concat(), &["another approval"]);
    } else {
        assert!(reply.contains("open again"), "{reply}");
        commit(&anna);
    }
    let shown = if reply.contains("stays closed") { shown } else { anna.ok(&preview) };
    let apply = [&preview[..7], &["--apply", approval(&shown)]].concat();
    anna.ok(&apply);
    // Everything is there, and only the entry in the project is old.
    fs::write(anna.folder.join(".trk/config.toml"), &config).unwrap();
    assert!(anna.ok(&apply).starts_with("moved"));
    assert_eq!(anna.ok(&["new", "Next"]), "PAY-3 Backlog  Next\n");
}

fn copy_of(from: &std::path::Path, to: &std::path::Path) {
    assert!(std::process::Command::new("cp").args(["-R", from.to_str().unwrap(), to.to_str().unwrap()]).status().unwrap().success());
}

/// The right to change comes from last night's backup, and the files are of today. Going on would give numbers a second time.
#[test]
fn fb_02_an_old_right_cannot_change_newer_files() {
    let (world, anna) = world();
    anna.ok(&["new", "One"]);
    commit(&anna);
    git(&anna, &["branch", "old"]);
    let (right, backup) = (anna.folder.join(".git/trk"), world.root.0.join("backup"));
    copy_of(&right, &backup);
    anna.ok(&["new", "Two"]);
    commit(&anna);
    let whole = anna.folder.join(".git/trk/pay.written");
    let written = fs::read(&whole).unwrap();
    // All of it, and only the store as after restoring a daily copy.
    for with_written in [true, false] {
        fs::remove_dir_all(&right).unwrap();
        copy_of(&backup, &right);
        if !with_written {
            fs::write(&whole, &written).unwrap();
        }
        assert!(anna.ok(&["show", "2"]).contains("does not know"), "{with_written}");
        for change in [&["new", "Again"][..], &["doctor", "--repair"]] {
            anna.fails(1, change, &["does not know", "can only be read"]);
        }
        assert_eq!(git(&anna, &["status", "--porcelain"]), "");
    }
    // Only the store is old. On a branch as old as it, nothing would look wrong.
    git(&anna, &["checkout", "--quiet", "old"]);
    for change in [&["new", "Again"][..], &["doctor", "--repair"]] {
        anna.fails(1, change, &["is an old backup"]);
    }
}

/// Both copies of a repository have changed something, and one is merged into the other.
#[test]
fn fb_02_a_repair_does_not_choose_between_two_copies() {
    let (world, anna) = world();
    anna.ok(&["new", "One"]);
    commit(&anna);
    let copy = world.root.0.join("copy");
    copy_of(&anna.folder, &copy);
    // As on a second computer, where the first folder does not exist.
    let written = copy.join(".git/trk/pay.written");
    fs::write(&written, fs::read_to_string(&written).unwrap().replace("/work\"", "/nowhere\"")).unwrap();
    let ben = anna.at(copy, world.root.0.join("home-ben"));
    ben.ok(&["new", "Theirs"]);
    commit(&ben);
    anna.ok(&["new", "Ours"]);
    anna.ok(&["new", "Ours too"]);
    commit(&anna);
    git(&anna, &["fetch", "--quiet", ben.folder.to_str().unwrap(), "main:theirs"]);
    // Also before a move, although the other one has made fewer changes.
    crate::kit::git(&world.root.0, &["init", "--quiet", "--bare", "team.git"]);
    git(&anna, &["remote", "add", "origin", &format!("file://{}/team.git", world.root.0.display())]);
    anna.fails(1, &["move", "main", "team", "--remote", "origin", "--preview"], &["theirs has other changes to PAY"]);
    // What each side has, before and during the merge, and also seen from the other copy.
    let compare = ["doctor", "--compare", "theirs"];
    let shown = anna.ok(&compare);
    let lines: Vec<_> = shown.lines().skip(1).collect();
    assert!(shown.starts_with("theirs has revision 3 from another copy") && shown.contains("--ours"), "{shown}");
    assert_eq!(lines, ["PAY-2 is another issue there: \"Ours\" here, \"Theirs\" there", "only here: PAY-3", "the settings or issued numbers differ"]);
    let merge = std::process::Command::new("git").args(["merge", "--quiet", "theirs"]).current_dir(&anna.folder).output().unwrap();
    assert!(!merge.status.success());
    anna.fails(1, &["doctor", "--repair"], &["Decide which side counts", "--ours", "trk doctor --compare"]);
    assert_eq!(anna.ok(&compare), shown);
    git(&anna, &["checkout", "--ours", "--", ".trk/records/PAY"]);
    assert!(anna.ok(&["ls", "--all"]).contains("Ours too"));
}

/// Reading another version changes nothing and never passes for an answer when that version could not be read.
#[test]
fn fb_05_two_versions_are_compared_by_field() {
    let (_world, anna) = world();
    git(&anna, &["commit", "--quiet", "--allow-empty", "-m", "before"]);
    git(&anna, &["branch", "before"]);
    anna.ok(&["label", "api", "web"]);
    anna.ok(&["new", "One", "--state", "todo", "--priority", "high", "--label", "api"]);
    anna.ok(&["new", "Two"]);
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "-b", "feature"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["set", "1", "--priority", "low", "--description", "More", "--label", "web"]);
    anna.ok(&["comment", "1", "Seen"]);
    anna.ok(&["new", "Three"]);
    commit(&anna);
    let compare = |other: &str| anna.ok(&["doctor", "--compare", other]);
    assert_eq!(compare("feature").lines().count(), 1);
    let from_feature = compare("main");
    assert_eq!(
        from_feature.lines().skip(1).collect::<Vec<_>>(),
        [
            "PAY-1 state: In Progress here, Todo there; priority: Low here, High there; assignee: anna here, none there; labels: api, web here, api there; description; comments (1 here, 0 there); claimed by anna here, nobody there",
            "only here: PAY-3",
            "the settings or issued numbers differ"
        ]
    );
    git(&anna, &["checkout", "--quiet", "main"]);
    let from_main = compare("feature");
    assert!(from_main.contains("PAY-1 state: Todo here, In Progress there") && from_main.contains("only there: PAY-3"), "{from_main}");
    // Four different reasons, and none looks like "no difference".
    anna.fails(1, &["doctor", "--compare", "gone"], &["no branch or commit \"gone\"", "fetches nothing"]);
    anna.fails(1, &["doctor", "--compare", "before"], &["before has no files of PAY"]);
    git(&anna, &["checkout", "--quiet", "-b", "broken"]);
    fs::remove_file(stored(&anna).join("issues/2.json")).unwrap();
    commit(&anna);
    git(&anna, &["checkout", "--quiet", "main"]);
    anna.fails(1, &["doctor", "--compare", "broken"], &["not one complete state"]);
    assert_eq!(git(&anna, &["status", "--porcelain"]), "");
}

#[test]
fn fb_02_a_renamed_folder_stays_the_same_with_another_one_in_its_place() {
    let (_world, anna) = world();
    anna.ok(&["new", "One"]);
    commit(&anna);
    let moved = anna.folder.with_file_name("renamed");
    fs::rename(&anna.folder, &moved).unwrap();
    let renamed = anna.at(moved.clone(), anna.home.clone());
    git(&renamed, &["clone", "--quiet", ".", anna.folder.to_str().unwrap()]);
    anna.fails(1, &["new", "x"], &["can only be read in this clone"]);
    assert_eq!(renamed.ok(&["new", "Two"]), "PAY-2 Backlog  Two\n");
    // What a person has put there is kept.
    fs::write(moved.join(".trk/records/PAY/.notes"), "mine").unwrap();
    git(&renamed, &["stash", "--quiet", "--include-untracked"]);
    git(&renamed, &["stash", "drop", "--quiet"]);
    fs::write(moved.join(".trk/records/PAY/.notes"), "mine").unwrap();
    let said = renamed.ok(&["doctor", "--repair"]);
    let kept = said.trim().rsplit(' ').next().unwrap();
    assert_eq!(fs::read_to_string(std::path::Path::new(kept).join(".notes")).unwrap(), "mine", "{said}");
}

/// A fork is often read from one repository and written to another.
#[test]
fn fb_03_a_remote_with_two_places_is_refused_before_anything_closes() {
    let (world, anna, preview) = populated();
    commit(&anna);
    crate::kit::git(&world.root.0, &["init", "--quiet", "--bare", "fork.git"]);
    let approved = anna.ok(&preview);
    let fork = format!("file://{}/fork.git", world.root.0.display());
    git(&anna, &["remote", "set-url", "--push", "origin", &fork]);
    anna.fails(1, &preview, &["is read from", "fork.git", "A tracker needs one repository"]);
    git(&anna, &["remote", "set-url", "--push", "origin", &format!("file://{}/team.git", world.root.0.display())]);
    git(&anna, &["remote", "set-url", "--add", "--push", "origin", &fork]);
    anna.fails(1, &[&preview[..7], &["--apply", approval(&approved)]].concat(), &["A tracker needs one repository"]);
    anna.ok(&["new", "Still open"]);
}

#[test]
fn fb_01_an_interrupted_creation_can_be_repeated() {
    let (_world, anna) = world();
    // `world` has created one. This is another.
    let init = ["init", "second", "--key", "TWO", "--backend", "git-folder"];
    anna.ok(&init);
    let config = anna.folder.join(".trk/config.toml");
    let entry = fs::read_to_string(&config).unwrap();
    let without = entry.split("[trackers.second]").next().unwrap().to_owned();
    // Killed before the first complete write.
    fs::write(&config, &without).unwrap();
    let path = anna.folder.join(".git/trk/two.written");
    let mut written: serde_json::Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    written["revision"] = "".into();
    written["files"] = serde_json::json!({});
    fs::write(&path, written.to_string()).unwrap();
    fs::remove_file(anna.folder.join(".trk/records/TWO/snapshot")).unwrap();
    anna.ok(&init);
    anna.ok(&["use", "second"]);
    assert_eq!(anna.ok(&["new", "x"]), "TWO-1 Backlog  x\n");
    // Killed before the entry, or everything uncommitted was cleaned away.
    fs::write(&config, &without).unwrap();
    anna.fails(1, &init, &["--existing"]);
    fs::remove_dir_all(anna.folder.join(".trk/records/TWO")).unwrap();
    anna.ok(&[&init[..], &["--existing"]].concat());
    assert_eq!(anna.ok(&["new", "y"]), "TWO-2 Backlog  y\n");
}

/// The original is on a branch without the tracker, so its files are not there.
#[test]
fn fb_02_a_copy_does_not_take_over_while_the_original_exists() {
    let (_world, anna) = world();
    git(&anna, &["add", ".trk/config.toml"]);
    git(&anna, &["commit", "--quiet", "-m", "before"]);
    git(&anna, &["branch", "before"]);
    anna.ok(&["new", "One", "--state", "todo"]);
    commit(&anna);
    let copy = anna.folder.with_file_name("copy");
    copy_of(&anna.folder, &copy);
    git(&anna, &["checkout", "--quiet", "before"]);
    anna.at(copy, anna.home.clone()).fails(1, &["next"], &["PAY is changed only in"]);
}

#[test]
fn fb_02_leftovers_of_a_reset_and_a_forged_list_are_refused() {
    let (_world, anna) = world();
    anna.ok(&["new", "One", "--description", "Half"]);
    commit(&anna);
    anna.ok(&["new", "Two"]);
    git(&anna, &["reset", "--quiet", "--hard"]);
    anna.fails(1, &["ls"], &["issues/2.", "trk doctor --repair"]);
    anna.ok(&["doctor", "--repair"]);
    assert!(anna.ok(&["ls", "--all"]).contains("Two"));
    // A text changed by hand, with the list made to fit.
    let (issue, list) = (stored(&anna).join("issues/1.md"), stored(&anna).join("snapshot"));
    let text = fs::read_to_string(&issue).unwrap().replace("Half", "Whole");
    fs::write(&issue, &text).unwrap();
    let digest = |text: &str| <sha2::Sha256 as sha2::Digest>::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>();
    let line = |digest: &str| format!("{digest} issues/1.md\n");
    let before = fs::read_to_string(&list).unwrap();
    let old = before.lines().find(|line| line.ends_with(" issues/1.md")).unwrap().to_owned() + "\n";
    fs::write(&list, before.replace(&old, &line(&digest(&text)))).unwrap();
    anna.fails(1, &["show", "1"], &["issues/1.md"]);
    let said = anna.ok(&["doctor", "--repair"]);
    assert!(said.contains("The files before are in"), "{said}");
    assert!(anna.ok(&["show", "1"]).contains("Half"));
}

/// Stopped after an attachment nobody needs was deleted and before the list knew.
#[test]
fn fb_01_an_interrupted_cleanup_is_completed() {
    let (world, anna) = world();
    let anna = anna.person();
    fs::write(anna.folder.join("log.txt"), "trace").unwrap();
    anna.ok(&["new", "One"]);
    anna.ok(&["comment", "1", "see it", "--attach", "log.txt"]);
    anna.ok(&["files", "1", "A1", "--remove"]);
    let names = [".git/trk/pay.written", ".trk/records/PAY/snapshot"].map(|name| anna.folder.join(name));
    let before = names.clone().map(|name| fs::read(name).unwrap());
    let files = stored(&anna).join("files");
    assert_eq!(fs::read_dir(&files).unwrap().count(), 1);
    world.age_files();
    anna.ok(&["compact"]);
    assert_eq!(fs::read_dir(&files).unwrap().count(), 0);
    for (name, content) in names.iter().zip(before) {
        fs::write(name, content).unwrap();
    }
    anna.ok(&["new", "Two"]);
    assert!(anna.ok(&["ls", "--all"]).contains("Two"));
}

#[test]
fn fb_02_a_damaged_store_or_a_link_changes_nothing() {
    let (world, anna) = world();
    anna.ok(&["new", "One"]);
    commit(&anna);
    let store = anna.folder.join(".git/trk/pay.db");
    let good = fs::read(&store).unwrap();
    for end in ["-wal", "-shm"] {
        let _ = fs::remove_file(anna.folder.join(format!(".git/trk/pay.db{end}")));
    }
    fs::write(&store, "no database at all, and long enough to be read as one").unwrap();
    anna.fails(1, &["doctor", "--repair"], &["not a database"]);
    assert_eq!(git(&anna, &["status", "--porcelain"]), "");
    fs::write(&store, good).unwrap();
    let outside = world.root.0.join("outside");
    fs::rename(anna.folder.join(".trk/records"), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, anna.folder.join(".trk/records")).unwrap();
    for command in [&["ls"][..], &["doctor", "--repair"]] {
        anna.fails(1, command, &["is a link"]);
    }
    assert!(outside.join("PAY/snapshot").exists());
}
