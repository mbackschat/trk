//! Merging a duplicate into its original and undoing that, `docs/specs/issues.md#merging-duplicates`.

use crate::cli::{Desk, World};
use serde_json::{Value, json};

fn issue(desk: &Desk, number: &str) -> Value {
    serde_json::from_str(&desk.ok(&["show", number, "--json", "state,links,related,blocked_by,duplicate_of"])).unwrap()
}

fn urls(issue: &Value) -> Vec<&str> {
    issue["links"].as_array().into_iter().flatten().map(|link| link["url"].as_str().unwrap()).collect()
}

/// 1 is the original, 2 the duplicate with a reference of its own, 3 is related to 2 and 4 waits for 2.
fn scene(kind: &'static str) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    desk.ok(&["new", "Original", "--state", "todo", "--link", "both.md"]);
    desk.ok(&["new", "Again", "--state", "todo", "--link", "both.md", "--link", "[Evidence](two.md)"]);
    desk.ok(&["new", "Near", "--relates", "2"]);
    desk.ok(&["new", "Later", "--state", "todo", "--blocked-by", "2"]);
    (world, desk)
}

#[test]
fn me_01_me_02_the_original_takes_over_and_gives_back() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = scene(kind);
        let before = ["1", "2", "3", "4"].map(|n| issue(&desk, n));
        let reply = desk.ok(&["set", "2", "--duplicate-of", "1"]);
        assert!(reply.contains("PAY-1 takes over: links two.md; related to PAY-3; blocks PAY-4"), "{reply}");
        assert_eq!(urls(&issue(&desk, "1")), ["both.md", "two.md"]);
        assert_eq!((&issue(&desk, "1")["related"], &issue(&desk, "4")["blocked_by"]), (&json!([3]), &json!([1, 2])));
        // The work that 4 waits for is not done.
        desk.fails(1, &["next", "4"], &["PAY-1"]);
        let after = ["1", "2", "3", "4"].map(|n| issue(&desk, n));
        desk.ok(&["set", "2", "--duplicate-of", "1"]);
        assert_eq!(["1", "2", "3", "4"].map(|n| issue(&desk, n)), after, "said again");
        assert!(desk.ok(&["show", "1"]).contains("PAY-2"), "listed under the original");
        desk.ok(&["set", "2", "--duplicate-of", "none"]);
        assert_eq!(["1", "2", "3", "4"].map(|n| issue(&desk, n)), before, "{kind}");
        desk.ok(&["set", "2", "--duplicate-of", "none"]);
        assert_eq!(issue(&desk, "2"), before[1]);
    }
}

#[test]
fn me_01_done_work_holds_nobody_up() {
    let (_world, desk) = scene("sqlite");
    desk.ok(&["set", "1", "--state", "done"]);
    desk.ok(&["set", "2", "--duplicate-of", "1"]);
    assert_eq!(issue(&desk, "4")["blocked_by"], json!([2]));
    assert!(desk.ok(&["next", "4"]).contains("Later"));
}

#[test]
fn me_02_undoing_revives_neither_a_claim_nor_an_approval() {
    for (state, then) in [("backlog", "Backlog"), ("merging", "Review"), ("review", "Review")] {
        let (_world, desk) = scene("sqlite");
        let moved = desk.command(&["set", "2", "--state", state]).env("TRK_AGENT", "").output().unwrap();
        assert!(moved.status.success());
        desk.ok(&["set", "2", "--duplicate-of", "1"]);
        desk.ok(&["set", "2", "--duplicate-of", "none"]);
        assert_eq!(issue(&desk, "2")["state"], then);
    }
    let (_world, desk) = scene("sqlite");
    desk.ok(&["next", "2"]);
    desk.ok(&["set", "2", "--duplicate-of", "1"]);
    desk.ok(&["set", "2", "--duplicate-of", "none"]);
    let runs: Value = serde_json::from_str(&desk.ok(&["show", "2", "--json", "runs"])).unwrap();
    assert!(issue(&desk, "2")["state"] == "Todo" && !runs["runs"][0]["ended"].is_null(), "{runs}");
}

#[test]
fn me_02_only_what_this_duplicate_alone_has_brought_goes_back() {
    let (_world, desk) = scene("sqlite");
    desk.ok(&["new", "Once more", "--state", "todo", "--link", "two.md", "--link", "five.md", "--relates", "3", "--blocks", "4"]);
    desk.ok(&["set", "2", "5", "--duplicate-of", "1"]);
    desk.ok(&["set", "2", "--duplicate-of", "none"]);
    assert_eq!(urls(&issue(&desk, "1")), ["both.md", "two.md", "five.md"], "5 has brought two.md as well");
    assert_eq!((&issue(&desk, "1")["related"], &issue(&desk, "4")["blocked_by"]), (&json!([3]), &json!([1, 2, 5])));
    // Somebody states one for the original itself and renames nothing else.
    desk.ok(&["set", "1", "--link", "five.md", "--relates", "3"]);
    desk.ok(&["set", "5", "--state", "todo"]);
    assert_eq!(urls(&issue(&desk, "1")), ["both.md", "five.md"]);
    assert_eq!((&issue(&desk, "1")["related"], &issue(&desk, "4")["blocked_by"]), (&json!([3]), &json!([2, 5])));
}

#[test]
fn me_02_another_original_and_a_chain_pass_everything_on_and_back() {
    let (_world, desk) = scene("sqlite");
    desk.ok(&["new", "Other", "--state", "todo"]);
    let untouched = issue(&desk, "1");
    desk.ok(&["set", "2", "--duplicate-of", "1"]);
    desk.ok(&["set", "2", "--duplicate-of", "5"]);
    assert_eq!(issue(&desk, "1"), untouched, "the first one gives everything back");
    assert_eq!((urls(&issue(&desk, "5")), &issue(&desk, "4")["blocked_by"]), (vec!["both.md", "two.md"], &json!([2, 5])));
    // 2 → 5 → 1
    desk.ok(&["set", "5", "--duplicate-of", "1"]);
    assert_eq!((urls(&issue(&desk, "1")), &issue(&desk, "4")["blocked_by"]), (vec!["both.md", "two.md"], &json!([1, 2, 5])));
    desk.fails(1, &["next", "4"], &["PAY-1"]);
    desk.ok(&["set", "2", "--duplicate-of", "none"]);
    assert_eq!(issue(&desk, "1"), untouched, "also where it was passed on to");
    assert_eq!((&issue(&desk, "2")["state"], &issue(&desk, "4")["blocked_by"]), (&json!("Todo"), &json!([2])));
}

#[test]
fn me_02_a_merge_that_would_close_a_loop_changes_nothing() {
    let (_world, desk) = scene("sqlite");
    desk.ok(&["set", "1", "--blocked-by", "4"]);
    let before = ["1", "2", "3", "4"].map(|n| issue(&desk, n));
    desk.fails(1, &["set", "2", "--duplicate-of", "1"], &["wait for each other", "PAY-1", "PAY-4"]);
    assert_eq!(["1", "2", "3", "4"].map(|n| issue(&desk, n)), before);
}

#[test]
fn me_01_two_merges_at_once_both_arrive() {
    let (world, anna) = scene("server");
    anna.ok(&["new", "Third", "--state", "todo", "--link", "five.md"]);
    let ben = world.joins(&anna, "ben", "");
    let first = anna.command(&["set", "2", "--duplicate-of", "1"]).spawn().unwrap();
    let second = ben.command(&["set", "5", "--duplicate-of", "1"]).spawn().unwrap();
    for child in [first, second] {
        assert!(child.wait_with_output().unwrap().status.success());
    }
    anna.ok(&["show", "1", "--fresh"]);
    let mut found = urls(&issue(&anna, "1")).into_iter().map(str::to_owned).collect::<Vec<_>>();
    found.sort();
    assert_eq!(found, ["both.md", "five.md", "two.md"]);
}
