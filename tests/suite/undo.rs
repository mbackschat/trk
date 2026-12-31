//! Taking a change back, `docs/specs/issues.md#taking-a-change-back`.

use crate::{
    cli::{Desk, World},
    retry::unread,
};
use serde_json::{Value, json};

const FIELDS: &str = "title,state,priority,labels,milestone,blocked_by,related,links,criteria,description,assignee";

fn issue(desk: &Desk, number: &str) -> Value {
    serde_json::from_str(&desk.ok(&["show", number, "--fresh", "--json", FIELDS])).unwrap()
}

fn scene(kind: &'static str) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    desk.ok(&["label", "api"]);
    desk.ok(&["label", "docs"]);
    desk.ok(&["new", "One", "--priority", "medium", "--criterion", "Builds", "--criterion", "Reads well", "--label", "docs", "--link", "a.md"]);
    desk.ok(&["new", "Two"]);
    (world, desk)
}

#[test]
fn un_01_everything_one_change_did_is_taken_back() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = scene(kind);
        let before = ["1", "2"].map(|n| issue(&desk, n));
        desk.ok(&["show", "1"]);
        let set = ["set", "1", "--title", "Uno", "--state", "todo", "--priority", "low", "--label", "api", "--not-label", "docs", "--blocked-by", "2"];
        let more =
            ["--relates", "2", "--link", "b.md", "--not-link", "a.md", "--criterion", "New", "--met", "1", "--not-criterion", "2", "--description", "Text"];
        // Related is a change of the other one too, but that needs no undo of its own.
        desk.ok(&[&set[..], &more[..], &["--assignee", "me"]].concat());
        let reply = desk.ok(&["undo", "1"]);
        assert!(reply.contains("PAY-1 Backlog Medium  One\n") && reply.contains("taken back: title, state, priority"), "{reply}");
        assert_eq!(["1", "2"].map(|n| issue(&desk, n)), before, "{kind}");
        // Exactly one inverse. The next one would be the creation.
        desk.fails(1, &["undo", "1"], &["PAY-1 has no change of anna (claude) that could be taken back"]);
    }
}

#[test]
fn un_01_several_issues_go_back_together_or_not_at_all() {
    let (world, anna) = scene("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["set", "1", "2", "--state", "canceled"]);
    assert_eq!(anna.ok(&["undo", "1", "2"]).matches("Backlog").count(), 2, "although a list does not show them any more");
    anna.ok(&["set", "1", "2", "--priority", "high"]);
    ben.ok(&["set", "2", "--priority", "low"]);
    anna.fails(1, &["undo", "1", "2"], &["priority of PAY-2 was changed again by ben"]);
    assert_eq!(issue(&anna, "1")["priority"], 2);
    anna.ok(&["undo", "1"]);
    assert_eq!((&issue(&anna, "1")["priority"], &issue(&anna, "2")["priority"]), (&json!(3), &json!(4)));
}

#[test]
fn un_02_what_others_have_added_stays() {
    let (world, anna) = scene("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["set", "1", "--link", "b.md", "--criterion", "New"]);
    ben.ok(&["set", "1", "--link", "c.md", "--priority", "high", "--criterion", "Bens"]);
    anna.ok(&["undo", "1"]);
    let now = issue(&anna, "1");
    let links: Vec<_> = now["links"].as_array().unwrap().iter().map(|l| l["url"].as_str().unwrap()).collect();
    let points: Vec<_> = now["criteria"].as_array().unwrap().iter().map(|c| c["text"].as_str().unwrap()).collect();
    assert_eq!((links, points, &now["priority"]), (vec!["a.md", "c.md"], vec!["Builds", "Reads well", "Bens"], &json!(2)));
}

#[test]
fn un_02_a_claim_and_a_change_stored_elsewhere_are_not_taken_back_by_mistake() {
    let (_world, desk) = scene("sqlite");
    desk.ok(&["set", "1", "--priority", "low"]);
    desk.ok(&["set", "1", "--blocks", "2"]);
    desk.fails(1, &["undo", "1"], &["is stored with PAY-2", "trk undo PAY-2"]);
    desk.ok(&["undo", "2"]);
    desk.ok(&["undo", "1"]);
    assert_eq!(issue(&desk, "1")["priority"], 3);
    desk.ok(&["set", "1", "--state", "todo"]);
    desk.ok(&["next", "1"]);
    desk.fails(1, &["undo", "1"], &["began or ended a claim", "trk release PAY-1"]);
}

#[test]
fn un_01_an_undo_whose_reply_was_lost_happens_once() {
    let (_world, desk) = scene("sqlite");
    for priority in ["high", "low"] {
        desk.ok(&["set", "1", "--priority", priority]);
    }
    unread(&desk, &["undo", "1"]);
    desk.ok(&["undo", "1"]);
    assert_eq!(issue(&desk, "1")["priority"], 2, "the change to High stays");
}

/// Times are whole seconds, and an agent runs several commands in one.
#[test]
fn un_01_changes_of_the_same_second_are_taken_back_one_by_one() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "One", "--priority", "low"]);
    for priority in ["medium", "high", "urgent"] {
        desk.ok(&["set", "1", "--priority", priority]);
    }
    for priority in [2, 3, 4] {
        desk.ok(&["undo", "1"]);
        assert_eq!(issue(&desk, "1")["priority"], priority);
    }
    desk.fails(1, &["undo", "1"], &["no change of"]);
}

/// Otherwise two agents work on the same part. A person has to release the batch first, as with any other way out of it.
#[test]
fn un_02_an_undo_takes_nothing_out_of_a_running_batch() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "codex");
    let nora = world.joins(&anna, "nora", "");
    for title in ["One", "Two", "Both"] {
        ben.ok(&["new", title, "--state", "todo"]);
    }
    ben.ok(&["set", "2", "--parent", "3"]);
    nora.ok(&["set", "3", "--batch", "true"]);
    ben.ok(&["set", "1", "--parent", "3"]);
    anna.ok(&["next", "3"]);
    ben.fails(1, &["undo", "1"], &["anna is working on batch PAY-3", "trk release PAY-3"]);
    nora.fails(1, &["undo", "3"], &["anna is working on batch PAY-3"]);
    ben.fails(1, &["next", "1"], &["PAY-3"]);
    // A reaction is not in the way of an earlier change.
    ben.ok(&["comment", "1", "Seen"]);
    ben.ok(&["set", "1", "--priority", "low"]);
    ben.ok(&["comment", "1/C1", "--react", "👍"]);
    ben.ok(&["undo", "1"]);
    assert!(!ben.ok(&["show", "1"]).contains("Low"));
}
