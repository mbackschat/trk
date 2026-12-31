//! Pending progress, NF-03/04 and BU-34. Only the fixtures have access to the private queue.

use crate::cli::{Desk, World, pending_db};
use crate::kit::git;
use serde_json::Value;

fn stored(desk: &Desk, id: &str) -> Value {
    serde_json::from_str(&desk.ok(&["show", id, "--fresh", "--json", "state,progress,comments,criteria,runs"])).unwrap()
}

#[test]
fn nf_03_moving_a_sealed_note_cannot_make_the_original_queue_look_empty() {
    let (_world, desk) = World::new("sqlite");
    claimed(&desk, "1");
    desk.ok(&["note", "1", "keep"]);
    let db = pending_db(&desk);
    db.execute("UPDATE notes SET run='wrong-run'", []).unwrap();
    desk.fails(1, &["show", "1"], &["pending"]);
    assert_eq!(db.query_row("SELECT COUNT(*) FROM note_seals", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
}

#[test]
fn nf_03_missing_delivery_evidence_cannot_be_reinitialized_as_a_new_queue() {
    let (_world, desk) = World::new("sqlite");
    claimed(&desk, "1");
    desk.ok(&["note", "1", "keep"]);
    let db = pending_db(&desk);
    db.execute_batch("DROP TABLE note_seals;").unwrap();
    desk.fails(1, &["show", "1"], &["pending"]);
    assert_eq!(db.query_row("SELECT COUNT(*) FROM sqlite_schema WHERE name='note_seals'", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
}

#[test]
fn nf_03_removing_an_open_clients_delete_guard_requires_recovery() {
    let (_world, desk) = World::new("sqlite");
    claimed(&desk, "1");
    desk.ok(&["note", "1", "keep"]);
    let db = pending_db(&desk);
    assert!(db.execute("DELETE FROM notes", []).is_err());
    db.execute_batch("DROP TRIGGER sealed_note; DELETE FROM notes;").unwrap();
    desk.fails(1, &["show", "1"], &["pending"]);
    assert_eq!(db.query_row("SELECT COUNT(*) FROM note_seals", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
}
fn claimed(desk: &Desk, id: &str) {
    desk.ok(&["new", "Refund", "--state", "todo", "--criterion", "Original"]);
    desk.ok(&["next", id, "--run", &format!("run-{id}")]);
}

#[test]
fn nf_03_a_later_delivery_from_a_second_clone_proves_nothing_about_the_first() {
    let (world, first) = World::new("git");
    let other = world.joins(&first, "second", "claude");
    claimed(&first, "1");
    let same = |args: &[&str]| {
        let out = other.command(args).env("TRK_MEMBER", "anna").output().unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    same(&["next", "1", "--run", "run-1"]);
    first.ok(&["note", "1", "first"]);
    same(&["note", "1", "second"]);
    same(&["comment", "1", "from the other clone"]);
    first.ok(&["comment", "1", "send mine"]);
    let record = stored(&other, "1");
    assert_eq!(record["progress"]["notes"], serde_json::json!(["second", "first"]));
    assert!(!record.to_string().contains("progress_receipts"));
}

#[test]
fn nf_04_a_refused_preview_keeps_the_rest_of_the_queue_and_explains_why() {
    let (world, desk) = World::new("git");
    let other = world.joins(&desk, "ben", "");
    claimed(&desk, "1");
    desk.ok(&["note", "1", "Tax", "--met", "1"]);
    other.ok(&["set", "1", "--criteria", "Replacement"]);
    let db = pending_db(&desk);
    db.execute_batch("CREATE TRIGGER lost_ack BEFORE DELETE ON notes BEGIN SELECT RAISE(FAIL,'unconfirmed'); END;").unwrap();
    desk.ok(&["comment", "1", "Send first note"]);
    db.execute_batch("DROP TRIGGER lost_ack;").unwrap();
    desk.ok(&["note", "1", "Keep second note"]);
    let count = || db.query_row("SELECT COUNT(*) FROM notes", [], |row| row.get::<_, i64>(0)).unwrap();
    assert_eq!(count(), 2);
    crate::repair::tamper(&world, "issues/1", |record| {
        let mut damaged: Value = serde_json::from_str(&record).unwrap();
        let fallback = damaged["comments"].as_array_mut().unwrap().iter_mut().find(|c| !c["progress_receipt"].is_null()).unwrap();
        fallback["text"] = "stale restoration".into();
        Some(damaged.to_string())
    });
    let (status, response) = desk.run(&["show", "1", "--fresh"]);
    assert_eq!(status, 1, "{response}");
    assert!(response.contains("receipt") && response.contains("PAY-1") && response.len() < 170, "{response}");
    assert_eq!(count(), 2);
}

#[test]
fn nf_04_cl_35_previewing_a_local_comment_cannot_hide_a_later_shared_comment() {
    let (world, desk) = World::new("git");
    let other = world.joins(&desk, "ben", "");
    claimed(&desk, "1");
    desk.ok(&["note", "1", "--met", "1"]);
    other.ok(&["set", "1", "--criteria", "Replacement"]);
    let seen = desk.ok(&["show", "1", "--fresh", "--comments"]);
    assert!(seen.contains("Original"), "{seen}");
    other.ok(&["comment", "1", "customer needs EUR"]);
    let confirmed = desk.ok(&["finish", "1", "tested", "--met", "1"]);
    assert_eq!(confirmed.matches("customer needs EUR").count(), 1, "{confirmed}");
    let visible = stored(&other, "1");
    assert!(!visible.to_string().contains("progress_receipt"), "{visible}");
}

#[test]
fn cl_35_bu_34_a_batch_read_delivers_every_new_comment_on_its_parts() {
    let (world, desk) = World::new("sqlite");
    let other = world.joins(&desk, "ben", "");
    desk.ok(&["new", "Refund", "--state", "todo"]);
    desk.ok(&["batch", "Print receipts", "1", "--state", "todo"]);
    desk.ok(&["next", "2"]);
    let messages = ["Use EUR", "Include the date", "Give a total"];
    for text in messages {
        other.ok(&["comment", "1", text]);
    }
    let shown = desk.ok(&["show", "2", "--fresh"]);
    let note = desk.ok(&["note", "2", "Read the requirements"]);
    for text in messages {
        assert_eq!(shown.matches(text).count(), 1, "{shown}");
        assert!(!note.contains(text), "{note}");
    }
    assert!(note.len() <= 16, "{note}");
}

#[test]
fn cl_35_two_previewed_fallbacks_cannot_acknowledge_an_unprinted_shared_comment() {
    let (world, desk) = World::new("git");
    let other = world.joins(&desk, "ben", "");
    claimed(&desk, "1");
    desk.ok(&["note", "1", "Checked tax", "--met", "1"]);
    desk.ok(&["note", "1", "Checked formatting", "--met", "1"]);
    other.ok(&["set", "1", "--criteria", "Replacement"]);
    let customer = "customer needs EUR";
    other.ok(&["comment", "1", customer]);

    let preview = desk.ok(&["show", "1", "--fresh"]);
    assert!(preview.contains("Replacement"), "{preview}");
    let progress = desk.ok(&["note", "1", "Checking replacement"]);
    assert_eq!(preview.matches(customer).count() + progress.matches(customer).count(), 1, "{preview}{progress}");
    let handover = desk.ok(&["finish", "1", "tested", "--met", "1"]);
    assert!(!handover.contains(customer), "{handover}");
}

#[test]
fn nf_04_a_removed_criterion_survives_as_evidence_without_marking_its_replacement() {
    let (world, first) = World::new("git");
    let other = world.joins(&first, "ben", "");
    claimed(&first, "1");
    first.ok(&["note", "1", "--met", "1"]);
    other.ok(&["set", "1", "--criteria", "Replacement"]);
    first.ok(&["comment", "1", "send"]);
    let record = stored(&other, "1");
    assert_eq!(record["criteria"][0]["done"], false);
    assert!(record["comments"].to_string().contains("Original"), "{record}");
}

#[test]
fn nf_04_late_ticks_keep_the_original_step_and_author_even_with_a_new_sender() {
    let (world, first) = World::new("git");
    let other = world.joins(&first, "ben", "codex");
    claimed(&first, "1");
    first.ok(&["note", "1", "--plan", "WorkerStep"]);
    first.ok(&["comment", "1", "send"]);
    first.ok(&["note", "1", "--tick", "1"]);
    other.ok(&["release", "1"]);
    other.ok(&["next", "1"]);
    other.ok(&["note", "1", "--plan", "SuccessorStep"]);
    other.ok(&["comment", "1", "new plan"]);
    first.person().ok(&["comment", "1", "send again"]);
    let record = stored(&other, "1");
    let comment =
        record["comments"].as_array().unwrap().iter().find(|c| c["text"].as_str().unwrap().contains("Note that arrived")).expect("late tick on original issue");
    assert_eq!(comment["by"], "anna (claude)");
    assert!(comment["text"].as_str().unwrap().contains("WorkerStep"), "{record}");
    assert!(!comment["text"].as_str().unwrap().contains("SuccessorStep"));
    assert_eq!(record["progress"]["plan"][0]["done"], false);
}

#[test]
fn bu_34_nf_03_notes_from_two_runs_need_only_one_incidental_publication() {
    let (world, first) = World::new("git");
    claimed(&first, "1");
    claimed(&first, "2");
    let count = || git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).parse::<usize>().unwrap();
    let before = count();
    for id in ["1", "2"] {
        let reply = first.ok(&["note", id, "local"]);
        assert!(reply.len() <= 16, "{reply}");
    }
    assert_eq!(count(), before);
    first.ok(&["comment", "1", "share"]);
    assert_eq!(count(), before + 1);
    let peer = world.joins(&first, "ben", "");
    for id in ["1", "2"] {
        assert_eq!(stored(&peer, id)["progress"]["notes"], serde_json::json!(["local"]));
    }
}

#[test]
fn nf_03_the_original_content_is_required_even_if_a_replacement_would_parse() {
    let (_world, first) = World::new("sqlite");
    claimed(&first, "1");
    first.ok(&["note", "1", "original"]);
    let db = pending_db(&first);
    db.execute("UPDATE notes SET note=replace(note,'original','tampered')", []).unwrap();
    first.ok(&["comment", "1", "shared"]);
    assert_eq!(db.query_row("SELECT COUNT(*) FROM notes", [], |row| row.get::<_, i64>(0)).unwrap(), 1);
    first.fails(1, &["show", "1"], &["pending"]);
}
