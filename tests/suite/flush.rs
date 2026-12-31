//! Explicit confirmation of waiting notes, `docs/specs/cli.md#confirming-progress-before-handoff`.

use crate::{
    cli::{Desk, World},
    kit::git,
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

fn ready(desk: &Desk, titles: &[&str]) {
    for title in titles {
        desk.ok(&["new", title, "--criterion", "Tested", "--state", "todo"]);
    }
}

fn notes(desk: &Desk, id: &str) -> Value {
    serde_json::from_str::<Value>(&desk.ok(&["show", id, "--fresh", "--json", "progress"])).unwrap()["progress"]["notes"].clone()
}

#[test]
fn nf_01_bu_37_one_call_saves_and_confirms_only_the_run_of_its_issue() {
    for kind in ["git", "sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        ready(&anna, &["Refund", "Export"]);
        anna.ok(&["next", "1"]);
        anna.ok(&["next", "2"]);
        anna.ok(&["note", "2", "Another run"]);
        let reply = anna.ok(&["note", "1", "Reproduced", "--next", "Test USD", "--flush"]);
        assert_eq!(reply, "PAY-1 noted, confirmed\n");
        assert_eq!(notes(&ben, "1"), json!(["Reproduced"]), "{kind}");
        // On one machine everybody shares the clone and sees what waits in it.
        if kind != "sqlite" {
            assert!(notes(&ben, "2").as_array().is_none_or(Vec::is_empty), "{kind}: the other run was not asked for");
        }
        assert_eq!(anna.ok(&["note", "1", "--met", "1", "--flush"]), "PAY-1 done when 1/1, confirmed\n");
        assert_eq!(anna.ok(&["flush"]), "1 confirmed\n");
        assert_eq!(notes(&ben, "2"), json!(["Another run"]), "{kind}");
        // Nothing was saved, so nobody may be told to deliver it.
        ready(&ben, &["Unclaimed"]);
        let (code, refusal) = anna.run(&["note", "3", "Lost", "--flush"]);
        assert!(code == 1 && refusal.contains("note not saved by this call"), "{refusal}");
        assert_eq!(anna.ok(&["flush"]), "No pending notes\n");
    }
}

#[test]
fn nf_02_bu_37_an_empty_queue_needs_neither_git_nor_the_remote() {
    let (world, anna) = World::new("git");
    ready(&anna, &["Refund"]);
    fs::rename(world.root.0.join("remote.git"), world.root.0.join("gone.git")).unwrap();
    let trace = world.root.0.join("trace");
    for _ in 0..2 {
        let output = anna.command(&["flush"]).env_remove("GIT_TRACE2_PARENT_SID").env("GIT_TRACE2_EVENT", &trace).output().unwrap();
        assert_eq!((output.status.code(), output.stdout.as_slice()), (Some(0), b"No pending notes\n".as_slice()));
    }
    assert!(!trace.exists(), "{}", fs::read_to_string(&trace).unwrap());
}

#[test]
fn nf_03_bu_37_waiting_notes_of_two_runs_need_one_publication() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    ready(&anna, &["Refund", "Export"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["next", "2"]);
    for (id, text) in [("1", "First"), ("2", "Other"), ("1", "Second")] {
        anna.ok(&["note", id, text]);
    }
    let count = || git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap();
    let before = count();
    let reply = anna.ok(&["flush"]);
    assert_eq!(reply, "3 confirmed\n");
    assert_eq!(count(), before + 1);
    assert_eq!((notes(&ben, "1"), notes(&ben, "2")), (json!(["First", "Second"]), json!(["Other"])));
}

#[test]
fn nf_04_a_lost_reply_is_recovered_without_the_notes_that_came_later() {
    for kind in ["git", "sqlite"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        ready(&anna, &["Refund"]);
        anna.ok(&["next"]);
        anna.ok(&["note", "1", "First"]);
        unread(&anna, &["flush"]);
        anna.ok(&["note", "1", "Second"]);
        assert_eq!(anna.ok(&["flush"]), "1 confirmed\n", "{kind}: the first selection");
        if kind == "git" {
            assert_eq!(notes(&ben, "1"), json!(["First"]));
        }
        assert_eq!(anna.ok(&["flush"]), "1 confirmed\n", "{kind}: the later note");
        assert_eq!(anna.ok(&["flush"]), "No pending notes\n");

        // An ordinary command delivers the later note before the repetition.
        let note = ["note", "1", "Third", "--flush"];
        unread(&anna, &note);
        anna.ok(&["note", "1", "Fourth"]);
        anna.ok(&["comment", "1", "Meanwhile"]);
        assert!(anna.ok(&note).starts_with("PAY-1 noted, confirmed\n"), "{kind}");
        assert_eq!(notes(&ben, "1"), json!(["First", "Second", "Third", "Fourth"]), "{kind}");
    }
}

#[test]
fn nf_04_a_mark_without_its_point_is_reported_and_kept_as_a_comment() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    ready(&anna, &["Refund"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "USD shown", "--met", "1"]);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--not-criterion", "1", "--criterion", "Reviewed"]);
    let reply = anna.ok(&["flush"]);
    assert!(reply.starts_with("1 confirmed, PAY-1 saved as comment, ") && reply.lines().next().unwrap().ends_with(" skipped"), "{reply}");
    let issue: Value = serde_json::from_str(&ben.ok(&["show", "1", "--fresh", "--json", "criteria,comments"])).unwrap();
    assert_eq!(issue["criteria"], json!([{ "text": "Reviewed", "done": false }]));
    assert!(issue["comments"][0]["text"].as_str().unwrap().contains("Tested"), "{issue}");
}
