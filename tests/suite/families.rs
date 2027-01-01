//! Parents and sub-issues that close each other, `docs/specs/issues.md#closing-a-family`.

use crate::cli::{Desk, World};
use serde_json::{Value, json};
use std::fs;

fn person(desk: &Desk, arguments: &[&str]) -> (i32, String) {
    let output = desk.command(arguments).env("TRK_AGENT", "").output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code().unwrap(), String::from_utf8(text).unwrap())
}

/// PAY-1 with PAY-2 and PAY-3 below it, and PAY-4 below PAY-3.
fn family(kind: &'static str, rules: &[&str]) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    for (title, parent) in [("Top", "none"), ("Left", "1"), ("Right", "1"), ("Leaf", "3")] {
        desk.ok(&["new", title, "--state", "todo", "--parent", parent]);
    }
    assert_eq!(person(&desk, &[&["settings"], rules].concat()).0, 0);
    (world, desk)
}

fn states(desk: &Desk) -> Vec<String> {
    let all: Value = serde_json::from_str(&desk.ok(&["ls", "--all", "--sort", "number", "--json", "state"])).unwrap();
    all.as_array().unwrap().iter().map(|issue| issue["state"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn fa_01_nothing_closes_by_itself_until_a_person_wants_it() {
    let (_world, desk) = family("sqlite", &[]);
    desk.ok(&["set", "2", "4", "3", "--state", "done"]);
    assert_eq!(states(&desk)[0], "Todo");
    desk.fails(1, &["settings", "--close-parents", "true"], &["only a person"]);
    assert!(desk.ok(&["settings"]).contains("the last sub-issue does not close its parent"));
    let (code, text) = person(&desk, &["settings", "--close-parents", "true"]);
    assert!(code == 0 && text.contains("the last sub-issue closes its parent") && text.contains("Done does not close its sub-issues"), "{text}");
}

#[test]
fn fa_01_the_last_sub_issue_closes_its_parents_and_the_reply_names_them() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = family(kind, &["--close-parents", "true"]);
        desk.ok(&["set", "2", "--state", "done"]);
        assert_eq!(states(&desk), ["Todo", "Done", "Todo", "Todo"]);
        // Up to the top in one change. Nothing below 3 is done, so 3 is canceled, but 2 is done.
        let reply = desk.ok(&["set", "4", "--state", "canceled"]);
        assert_eq!(states(&desk), ["Done", "Done", "Canceled", "Canceled"], "{reply}");
        assert!(["PAY-4 Canceled", "PAY-3 Canceled", "PAY-1 Done"].iter().all(|line| reply.contains(line)), "{reply}");
        let history: Value = serde_json::from_str(&desk.ok(&["show", "1", "--json", "history"])).unwrap();
        let last = history["history"].as_array().unwrap().iter().rfind(|event| event["field"] == "state").unwrap().clone();
        assert_eq!((&last["to"], &last["because"]), (&json!("done"), &json!(3)));
        // Said again and reopened, nothing else moves.
        desk.ok(&["set", "4", "--state", "canceled"]);
        desk.ok(&["set", "4", "--state", "todo"]);
        assert_eq!(states(&desk), ["Done", "Done", "Canceled", "Todo"]);
    }
}

#[test]
fn fa_02_a_parent_that_still_needs_somebody_stays_open() {
    let (_world, desk) = family("sqlite", &["--close-parents", "true"]);
    desk.ok(&["set", "3", "--criterion", "Reads well"]);
    desk.ok(&["set", "2", "4", "--state", "done"]);
    assert_eq!(states(&desk), ["Todo", "Done", "Todo", "Done"]);
    // It can be claimed now, like any other issue.
    assert!(desk.ok(&["next", "3"]).contains("Right"));
    desk.ok(&["finish", "3", "Read it", "--met", "1"]);
    assert_eq!(states(&desk)[0], "Todo", "work in Review is not closed");
    desk.ok(&["set", "3", "--state", "done"]);
    assert_eq!(states(&desk)[0], "Done");
}

#[test]
fn fa_02_a_batch_keeps_its_own_rules() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "One"]);
    desk.ok(&["new", "Two"]);
    desk.ok(&["batch", "Both", "1", "2", "--state", "todo"]);
    person(&desk, &["settings", "--close-parents", "true", "--close-children", "true"]);
    desk.ok(&["set", "1", "2", "--state", "done"]);
    assert_eq!(states(&desk)[2], "Todo");
}

#[test]
fn fa_03_a_parent_closes_what_is_below_it_or_nothing_is_closed() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = family(kind, &["--close-children", "true"]);
        desk.ok(&["set", "4", "--criterion", "Reads well"]);
        desk.ok(&["next", "2"]);
        let (code, text) = person(&desk, &["set", "1", "--state", "done"]);
        assert!(code == 1 && text.contains("anna works on PAY-2"), "{text}");
        desk.ok(&["release", "2"]);
        // The obstacle can be further below.
        let (code, text) = person(&desk, &["set", "1", "--state", "done"]);
        assert!(code == 1 && text.contains("PAY-4 has \"done when\" points"), "{text}");
        assert_eq!(states(&desk), ["Todo", "Todo", "Todo", "Todo"]);
        desk.ok(&["show", "4"]);
        desk.ok(&["set", "4", "--met", "1"]);
        // What waits only for another one below closes with it.
        desk.ok(&["set", "3", "--blocked-by", "2"]);
        let (code, text) = person(&desk, &["set", "1", "--state", "done"]);
        assert!(code == 0 && text.contains("PAY-4 Done"), "{text}");
        assert_eq!(states(&desk), ["Done", "Done", "Done", "Done"]);
    }
    let (_world, desk) = family("sqlite", &["--close-children", "true"]);
    desk.ok(&["set", "3", "--state", "canceled"]);
    assert_eq!(states(&desk), ["Todo", "Todo", "Canceled", "Todo"], "only a parent that is done closes what is below");
    desk.ok(&["set", "1", "--state", "done"]);
    assert_eq!(states(&desk), ["Done", "Done", "Canceled", "Todo"], "a closed one keeps its outcome, and what is below it");
}

#[test]
fn fa_01_two_people_who_close_the_last_two_at_once_close_the_parent() {
    let (world, anna) = family("server", &["--close-parents", "true"]);
    let ben = world.joins(&anna, "ben", "");
    // What waits for the parent is ready as soon as it closes, whoever was last.
    anna.ok(&["new", "After it", "--state", "todo", "--blocked-by", "1"]);
    let first = anna.command(&["set", "2", "--state", "done"]).spawn().unwrap();
    let second = ben.command(&["set", "4", "--state", "done"]).spawn().unwrap();
    for child in [first, second] {
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
    assert_eq!(states(&ben), ["Done", "Done", "Done", "Done", "Todo"]);
    assert!(ben.ok(&["next"]).contains("After it"));
}

#[test]
fn fa_02_a_common_point_that_nobody_has_confirmed_keeps_a_family_open_too() {
    let (_world, desk) = family("sqlite", &["--close-parents", "true", "--close-children", "true"]);
    person(&desk, &["points", "--add", "Notes are written"]);
    desk.ok(&["new", "Whole", "--state", "todo"]);
    let whole = desk.ok(&["ls", "Whole", "--json", "number"]);
    let number = serde_json::from_str::<serde_json::Value>(&whole).unwrap()[0]["number"].to_string();
    desk.ok(&["new", "Piece", "--state", "todo", "--parent", &number]);
    let (code, text) = person(&desk, &["set", &number, "--state", "done", "--met", "P1"]);
    assert!(code == 1 && text.contains("points that are not met"), "{text}");
}

/// Unfinished work that looks finished is found by nobody.
#[test]
fn fa_04_an_agent_closes_no_parent_over_open_parts_and_a_person_is_told() {
    let (_world, desk) = family("sqlite", &[]);
    desk.ok(&["set", "4", "--state", "backlog"]);
    let parts = "PAY-1 still has open parts: PAY-2, PAY-3";
    desk.fails(1, &["set", "1", "--state", "done"], &[parts, "--parent none", "Only a person"]);
    let edits = r#"{"request":"close","edits":[{"id":3,"state":"done"},{"id":4,"state":"todo"}]}"#;
    fs::write(desk.folder.join("edits.json"), edits).unwrap();
    desk.fails(1, &["set-many", "edits.json"], &["PAY-3 still has open parts: PAY-4"]);
    assert_eq!(states(&desk), ["Todo", "Todo", "Todo", "Backlog"]);
    // Only what can be claimed is offered.
    desk.fails(1, &["next", "1"], &["Claim one of PAY-2\n"]);
    desk.fails(1, &["next", "3"], &["none of the open ones can be claimed now: PAY-4"]);
    let (code, text) = person(&desk, &["set", "3", "--state", "done"]);
    assert!(code == 0 && text.ends_with("still open below PAY-3: PAY-4 Backlog\n"), "{text}");
    // What does not belong to it any more, what is canceled and what is closed in the same change do not count.
    desk.ok(&["set", "4", "--parent", "none"]);
    desk.ok(&["set", "1", "2", "--state", "done"]);
    assert_eq!(states(&desk), ["Done", "Done", "Done", "Backlog"]);
    desk.ok(&["new", "Part"]);
    desk.ok(&["batch", "Both", "4", "5", "--state", "todo"]);
    desk.fails(1, &["set", "6", "--state", "done"], &["PAY-6 still has open parts: PAY-4, PAY-5"]);
}
