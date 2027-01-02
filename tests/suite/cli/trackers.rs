//! Trackers of a project: which one is meant, moving and importing them, and where they are kept.
use super::*;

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

/// Whoever sets a project up gets the few lines that save every later agent the help.
#[test]
fn the_first_tracker_comes_with_instructions_for_agents() {
    let (_world, anna) = World::new("sqlite");
    let second = anna.ok(&["init", "other", "--key", "EXP", "--backend", "sqlite"]);
    assert!(!second.contains("trk finish"), "{second}");
    let instructions = include_str!("../../../src/cli/guide-agents.md");
    // 1,000 until the owner preferred a complete rule to a shorter one (2026-12-31). 1,200 until two agents in Codex recorded what was asked for
    // and were refused when they wanted to start it (2027-01-01): 40 tokens in each session are less than one refused call. 1,350 until the lines
    // said where a decision belongs (2027-01-02): a rule in a comment is not found by whoever needs it next.
    assert!(instructions.len() <= 1_540 && instructions.contains("--claim"), "{} bytes, paid for in every session", instructions.len());
    for command in [
        "trk next",
        "--take-over",
        "trk finish ID",
        "--met",
        "trk stuck ID",
        "trk note ID",
        "trk ls",
        "trk new",
        "trk show",
        "trk create-many",
        "trk ask ID",
        "--told",
    ] {
        assert!(instructions.contains(command), "{command}");
    }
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
        assert_eq!(
            (files(&folder), files(&folder.join("closed/0000-0099"))),
            (vec!["PAY-2-second.md".to_owned()], vec!["PAY-1-renamed.md".to_owned()]),
            "{kind}"
        );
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
        assert_eq!(
            (files(&folder), files(&folder.join("closed/0000-0099"))),
            (vec!["PAY-2-strasse.md".to_owned()], vec!["PAY-1-renamed.md".to_owned()]),
            "{kind}"
        );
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
        // As they lay until TRK-342: they move by themselves, and what somebody has changed or put there stays.
        let (old, new) = (folder.join("closed/PAY-1-renamed.md"), folder.join("closed/0000-0099/PAY-1-renamed.md"));
        let list = folder.join(".files");
        let move_back = || {
            fs::rename(&new, &old).unwrap();
            fs::write(&list, fs::read_to_string(&list).unwrap().replace("closed/0000-0099/", "closed/")).unwrap();
        };
        move_back();
        fs::write(folder.join("closed/mine.md"), "mine").unwrap();
        anna.ok(&["ls"]);
        assert!(new.exists() && !old.exists() && folder.join("closed/mine.md").exists(), "{kind}");
        move_back();
        fs::set_permissions(&old, fs::Permissions::from_mode(0o644)).unwrap();
        fs::write(&old, "my words").unwrap();
        anna.ok(&["ls"]);
        assert!(new.exists() && fs::read_to_string(folder.join("closed/PAY-1-renamed.changed.md")).unwrap() == "my words", "{kind}");
        for file in ["mine.md", "PAY-1-renamed.changed.md"] {
            fs::remove_file(folder.join("closed").join(file)).unwrap();
        }
        // Only the open ones, if somebody wants it so, and a closed one that is open again leaves no empty folder.
        fs::write(&local, format!("issue_files = \"open\"\n{before}")).unwrap();
        anna.ok(&["ls"]);
        assert!(!new.parent().unwrap().exists() && files(&folder) == ["PAY-2-again.md"], "{kind}");
        fs::write(&local, &before).unwrap();
        anna.ok(&["ls"]);
        assert!(new.exists(), "{kind}");
        anna.ok(&["set", "1", "--state", "backlog"]);
        assert!(!new.parent().unwrap().exists() && files(&folder).len() == 2, "{kind}");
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
