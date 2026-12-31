//! Recovery after a publication whose CLI reply was lost.

use crate::{
    cli::{Desk, World},
    kit::git,
};

pub(super) fn unread(desk: &Desk, args: &[&str]) {
    let writer = crate::kit::unreadable();
    let output = desk.command(args).stdout(writer).output().unwrap();
    assert!(output.status.success(), "{args:?} {output:?}");
}

#[test]
fn cl_31_st_12_bu_14_old_and_versioned_attempts_recover_the_same_eight_operations() {
    // The short keys were captured on 2026-12-28 and 2026-12-29 with the pre-versioned client. The v1 vectors come from the specified JSON values.
    let (_world, anna) = World::new("sqlite");
    let copies = anna.home.join("data/trk/copies");
    let repeat = |args: &[&str], previous: &str, stable: &str| {
        unread(&anna, args);
        let folder = std::fs::read_dir(&copies).unwrap().next().unwrap().unwrap().path().join("attempts");
        let files = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>();
        assert_eq!(files.len(), 1, "{args:?}");
        let (key, id) = files[0].file_name().unwrap().to_str().unwrap().split_once('_').unwrap();
        assert_eq!(key, stable, "{args:?}");
        let legacy = folder.join(format!("{previous}_{id}"));
        std::fs::rename(&files[0], &legacy).unwrap();
        std::fs::write(&legacy, "main").unwrap();
        let reply = anna.ok(args);
        assert!(reply.len() <= 128 && !legacy.exists(), "{args:?} {reply}");
        reply
    };
    let create = ["new", "Refund", "--state", "todo", "--priority", "high", "--description", "USD", "--criterion", "A", "--criterion", "B"];
    assert!(repeat(&create, "0b0d39a89b2c16f8", "v1-e1b8e70237b4af11b16b58beaae7c359").starts_with("PAY-1 "));
    anna.ok(&["show", "1"]);
    assert!(repeat(&["set", "1", "--met", "1"], "681ae66b822b5ef3", "v1-b6be726b5da72915ec55281ff6ea67af").contains("already stored"));
    assert!(repeat(&["edit", "1", "--old", "USD", "--new", "EUR"], "e2faf89ebe24f36e", "v1-72c7643de6b40676a695ec39e8ef8d7c").contains("already stored"));
    anna.ok(&["milestone", "Sprint"]);
    assert!(repeat(&["milestone", "1", "--title", "Payment"], "dedb6dbb51127091", "v1-dcc0de509ad61170734c66511c8693d6").contains("Payment"));
    anna.ok(&["new", "Task"]);
    assert!(repeat(&["batch", "Shared", "2"], "f13c3d90e562ea60", "v1-c3f589590096c9951e0c4c1310dba095").starts_with("PAY-3 "));
    assert!(repeat(&["next", "1"], "2a6436a3c96c4d39", "v1-f4418565b33625056c16b6d215c5b983").starts_with("PAY-1 "));
    let issue: serde_json::Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "runs,description,criteria"])).unwrap();
    assert_eq!(issue["runs"].as_array().unwrap().len(), 1);
    assert_eq!(issue["criteria"][0]["done"], true);
    assert_eq!(issue["description"], "EUR");
    assert_eq!(anna.ok(&["ls", "--all"]).lines().count(), 3);
    anna.ok(&["finish", "1", "Checked", "--met", "2"]);
    let url = "https://example.invalid/a";
    assert!(repeat(&["new", "Receipt", "--link", url], "4b2cb469680ad68b", "v1-bc8d93217ad63cdfbea8de6294701d54").starts_with("PAY-4 "));
    assert!(repeat(&["set", "1", "--pr", url], "86224865311d7ac3", "v1-2f2efe73f85ef68625e6cc60e5a26c71").contains("already stored"));
    assert_eq!(anna.ok(&["ls", "--all"]).lines().count(), 4);
}

#[test]
fn cl_31_st_12_bu_14_ambiguous_legacy_comment_cannot_claim_another_members_reply() {
    for (verb, old_key) in [("comment", "10ca25fa090cc3fd"), ("answer", "bdcb66370d9c4203")] {
        let (_world, anna) = World::new("sqlite");
        let bob = anna.person();
        bob.ok(&["new", "Main"]);
        let old = [verb, "1", "Ready"];
        let writer = crate::kit::unreadable();
        assert!(bob.command(&old).env("TRK_MEMBER", "Bob Smith").stdout(writer).status().unwrap().success());
        let folder = std::fs::read_dir(bob.home.join("data/trk/copies")).unwrap().next().unwrap().unwrap().path().join("attempts");
        let pending = std::fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
        let (_, id) = pending.file_name().unwrap().to_str().unwrap().split_once('_').unwrap();
        // Captured with the preceding executable. Both word sequences joined the text and author as "Ready Bob Smith".
        let previous = folder.join(format!("{old_key}_{id}"));
        std::fs::rename(pending, &previous).unwrap();
        std::fs::write(&previous, "main").unwrap();
        for (member, text) in [("Smith", "Ready Bob"), ("Bob Smith", "Ready")] {
            let result = bob.command(&[verb, "1", text]).env("TRK_MEMBER", member).output().unwrap();
            let diagnostic = String::from_utf8(result.stderr).unwrap();
            assert!(
                result.status.code() == Some(1) && diagnostic.contains("trk show PAY-1 --comments --fresh") && diagnostic.len() <= 192,
                "{member}: {diagnostic}"
            );
            assert!(previous.exists());
        }
        let comments: serde_json::Value = serde_json::from_str(&bob.ok(&["show", "1", "--json", "comments"])).unwrap();
        assert_eq!(comments["comments"].as_array().unwrap().len(), 1);
        assert_eq!(comments["comments"][0]["by"], "Bob Smith");
        assert_eq!(comments["comments"][0]["text"], "Ready");
    }
}

#[test]
fn cl_31_st_12_an_explicit_clear_and_an_omission_cannot_recover_each_other() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Parent", "--priority", "high"]);
    let inherited = ["new", "Child", "--parent", "1"];
    unread(&anna, &inherited);
    assert!(anna.ok(&["new", "Child", "--parent", "1", "--priority", "none"]).starts_with("PAY-3 Backlog  "));
    assert!(anna.ok(&inherited).starts_with("PAY-2 Backlog High"));
    let clear = ["set", "2", "--title", "Payment", "--assignee", "none"];
    unread(&anna, &clear);
    anna.ok(&["set", "2", "--title", "New", "--assignee", "anna"]);
    let renamed = anna.ok(&["set", "2", "--title", "Payment"]);
    assert!(!renamed.contains("already stored"), "{renamed}");
    assert!(anna.ok(&clear).contains("already stored"));
    assert!(anna.ok(&["show", "2", "--json", "assignee"]).contains("anna"));
}

#[test]
fn cl_31_st_12_a_different_actor_or_claim_session_starts_its_own_attempt() {
    let (_world, anna) = World::new("sqlite");
    let new = ["new", "Refund", "--state", "todo"];
    unread(&anna, &new);
    let other = anna.command(&new).env("TRK_MEMBER", "ben").output().unwrap();
    assert!(other.status.success() && other.stdout.starts_with(b"PAY-2 "), "{other:?}");
    assert!(anna.ok(&new).starts_with("PAY-1 "));
    assert!(anna.ok(&new).starts_with("PAY-3 "));
    unread(&anna, &["next"]);
    let second = anna.command(&["next"]).env("TRK_SESSION", "other").output().unwrap();
    assert!(second.status.success() && second.stdout.starts_with(b"PAY-2 "), "{second:?}");
    assert!(anna.ok(&["next"]).starts_with("PAY-1 "));
    assert_eq!(anna.ok(&["ls", "--state", "in-progress"]).lines().count(), 2);
}

/// One prior compaction can contribute hundreds of trailers. Simulate those IDs without hundreds of writes.
pub(super) fn advance(world: &World, newer: usize) {
    let repository = world.root.0.join("remote.git");
    let tip = git(&repository, &["rev-parse", "trk"]);
    let mut message = String::from("Other commands\n\n");
    for i in 0..newer {
        message.push_str(&format!("Trk-Command: other-{i}\n"));
    }
    let next = git(
        &repository,
        &["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit-tree", "--no-gpg-sign", "trk^{tree}", "-p", &tip, "-m", &message],
    );
    git(&repository, &["update-ref", "refs/heads/trk", &next, &tip]);
}

#[test]
fn cl_26_only_delivered_reads_can_authorize_changes() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["new", "Refunds", "--description", "EUR", "--criterion", "Test EUR"]);
    unread(&anna, &["show", "1", "--json", "description", "--fresh"]);
    anna.fails(1, &["set", "1", "--description", "USD"], &["EUR"]);
    anna.ok(&["show", "1", "--json", "criteria"]);
    ben.ok(&["set", "1", "--criteria", "Test JPY"]);
    unread(&anna, &["show", "1", "--json", "criteria", "--fresh"]);
    anna.fails(1, &["set", "1", "--met", "1"], &["Test JPY"]);
    ben.ok(&["milestone", "Refunds", "--description", "EUR"]);
    unread(&anna, &["milestone", "1"]);
    anna.fails(1, &["milestone", "1", "--description", "USD"], &["EUR"]);
}

#[test]
fn cl_26_closed_outputs_do_not_acknowledge_unseen_edit_conflicts() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refunds"]);
    anna.ok(&["milestone", "Refunds"]);
    for command in ["set", "milestone"] {
        ben.ok(&[command, "1", "--description", "EUR"]);
        let edit = [command, "1", "--description", "USD"];
        let writer = crate::kit::unreadable();
        let lost = anna.command(&edit).stdout(writer.try_clone().unwrap()).stderr(writer).status().unwrap();
        assert_eq!(lost.code(), Some(1));
        anna.fails(1, &edit, &["EUR"]);
        anna.ok(&edit);
    }
}

#[test]
fn cl_07_st_11_bu_14_a_move_warning_is_only_consumed_after_delivery() {
    let (_w, d) = World::new("sqlite");
    d.ok(&["new", "Issue"]);
    let comment = ["comment", "1", "Keep this once"];
    unread(&d, &comment);
    d.ok(&["move", "main", "other", "--backend", "sqlite", "--path", "other.db"]);
    d.ok(&["comment", "1", "Later reply"]);
    let writer = crate::kit::unreadable();
    let status = d.command(&comment).stdout(writer.try_clone().unwrap()).stderr(writer).status().unwrap();
    assert_eq!(status.code(), Some(1));
    let (code, why) = d.run(&comment);
    assert_eq!(code, 1, "{why}");
    assert!(why.contains("moved") && why.contains("trk show PAY-1") && why.len() <= 192, "{why}");
    assert_eq!(d.ok(&["show", "1", "--comments", "--fresh"]).matches("Keep this once").count(), 1);
    d.ok(&comment);
    assert_eq!(d.ok(&["show", "1", "--comments", "--fresh"]).matches("Keep this once").count(), 2);
}

#[test]
fn cl_07_st_11_bu_14_manual_history_cannot_displace_one_of_the_last_five_hundred_receipts() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let (world, d) = World::new("git");
    d.ok(&["new", "Issue"]);
    let comment = ["comment", "1", "Keep this once"];
    unread(&d, &comment);
    advance(&world, 499);
    let repository = world.root.0.join("remote.git");
    let tip = git(&repository, &["rev-parse", "trk"]);
    // The boundary is in receipts, not revisions. One import builds the intervening history without a loop of client or Git calls.
    let mut import = Command::new("git").arg("-C").arg(&repository).args(["fast-import", "--quiet"]).stdin(Stdio::piped()).spawn().unwrap();
    let mut input = import.stdin.take().unwrap();
    for n in 0..499 {
        writeln!(input, "commit refs/heads/trk\ncommitter Test <test@example.invalid> 1700000000 +0000\ndata 6\nmanual").unwrap();
        if n == 0 {
            writeln!(input, "from {tip}").unwrap();
        }
        writeln!(input).unwrap();
    }
    writeln!(input, "done").unwrap();
    drop(input);
    assert!(import.wait().unwrap().success());
    d.ok(&["compact"]);
    let text = d.ok(&comment);
    assert!(text.contains("already") && text.len() <= 128, "{text}");
    assert_eq!(d.ok(&["show", "1", "--comments", "--fresh"]).matches("Keep this once").count(), 1);
}

#[test]
fn cl_07_st_11_a_release_that_needed_no_change_stays_finished() {
    for kind in ["sqlite", "server", "git"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Refund", "--state", "todo"]);
        let release = ["release", "1"];
        unread(&anna, &release);
        assert!(ben.ok(&["next"]).contains("In Progress ben"));
        let current = anna.ok(&release);
        assert!(current.contains("In Progress") && current.contains("needed no change") && current.len() <= 150, "{current}");
        assert!(ben.ok(&["show", "1", "--fresh"]).contains("In Progress ben"));
        ben.ok(&["finish", "1", "Verified"]);
    }
}

#[test]
fn cl_07_st_11_a_forgotten_release_cannot_end_the_next_claim() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    anna.ok(&["next"]);
    let release = ["release", "1"];
    unread(&anna, &release);
    assert!(ben.ok(&["next"]).contains("In Progress ben"));
    advance(&world, 499);
    ben.ok(&["compact"]);
    let (code, message) = anna.run(&release);
    let current = ben.ok(&["show", "1", "--fresh"]);
    assert!(current.contains("In Progress ben"), "{current}: {message}");
    assert_eq!(code, 1, "{message}");
    assert!(message.contains("history") && message.contains("trk show PAY-1") && message.len() <= 240, "{message}");
    ben.ok(&["finish", "1", "Verified"]);
}

#[test]
fn cl_07_st_11_a_lost_comment_is_recognized_at_the_history_boundary_and_refused_beyond_it() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "Refund"]);
    let comment = ["comment", "1", "Keep this once"];
    unread(&anna, &comment);
    advance(&world, 499);
    anna.ok(&["compact"]);
    unread(&anna, &comment);
    anna.ok(&["comment", "1", "Intervening comment"]);
    anna.ok(&["compact"]);
    let (code, message) = anna.run(&comment);
    let actual = anna.ok(&["show", "1", "--comments", "--fresh"]);
    assert_eq!(actual.matches("Keep this once").count(), 1, "{actual}: {message}");
    assert_eq!(code, 1, "{message}");
    assert!(message.contains("history") && message.contains("trk show PAY-1") && message.len() <= 240, "{message}");
}
