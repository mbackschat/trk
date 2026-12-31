//! An order by hand, `docs/specs/issues.md#an-order-by-hand`.

use crate::cli::{Desk, World};
use serde_json::{Value, json};
use std::fs;

/// Six issues in Todo. 1 to 4 have the priority medium, 5 and 6 are high.
fn six(kind: &'static str) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    for n in 1..=6 {
        desk.ok(&["new", &format!("Work {n}"), "--state", "todo", "--priority", if n < 5 { "medium" } else { "high" }]);
    }
    (world, desk)
}

fn numbers(desk: &Desk, options: &[&str]) -> Vec<u64> {
    let all: Vec<Value> = serde_json::from_str(&desk.ok(&[&["ls", "--json", "number"], options].concat())).unwrap();
    all.iter().map(|one| one["number"].as_u64().unwrap()).collect()
}

fn manual(desk: &Desk) -> Vec<u64> {
    numbers(desk, &["--fresh", "--all", "--sort", "manual"])
}

fn edits(desk: &Desk, request: &str, edits: &Value) -> (i32, String) {
    fs::write(desk.folder.join("edits.json"), json!({"request": request, "edits": edits}).to_string()).unwrap();
    desk.run(&["set-many", "edits.json"])
}

#[test]
fn po_01_a_move_changes_one_issue_and_keeps_every_other_place() {
    let (_world, desk) = six("sqlite");
    assert_eq!(manual(&desk), [1, 2, 3, 4, 5, 6]);
    // Closed work and Backlog keep their places among the others, although the reply does not name them.
    desk.ok(&["set", "2", "--state", "canceled"]);
    desk.ok(&["set", "3", "--state", "backlog"]);
    let reply = desk.ok(&["set", "6", "--before", "3"]);
    assert!(reply.contains("\nmanual order: PAY-1, PAY-6, PAY-3 … (trk next does not follow it)\n"), "{reply}");
    assert_eq!(manual(&desk), [1, 2, 6, 3, 4, 5]);
    desk.ok(&["set", "5", "4", "--after", "1"]);
    assert_eq!(manual(&desk), [1, 5, 4, 2, 6, 3]);
    desk.ok(&["set", "4", "2", "--before", "5"]);
    assert_eq!(manual(&desk), [1, 4, 2, 5, 6, 3]);
    desk.ok(&["set", "3", "6", "--before", "all"]);
    desk.ok(&["set", "1", "--after", "all"]);
    assert_eq!(manual(&desk), [3, 6, 4, 2, 5, 1]);
    // What comes later stands behind the last one.
    desk.ok(&["new", "Later"]);
    assert_eq!(manual(&desk), [3, 6, 4, 2, 5, 1, 7]);
    let history = desk.ok(&["show", "2", "--history"]);
    assert_eq!(history.matches(": places ").count(), 1, "only its own move: {history}");
    for i in 0..30 {
        desk.ok(&["set", if i % 2 == 0 { "4" } else { "2" }, "--before", "5"]);
    }
    assert_eq!(manual(&desk), [3, 6, 4, 2, 5, 1, 7]);
}

/// Several issues can come to the same place, where their numbers put them in the right order.
#[test]
fn po_01_equal_places_are_taken_apart_by_the_next_move() {
    let (_world, desk) = six("sqlite");
    let place = |n: u64| {
        let shown: Value = serde_json::from_str(&desk.ok(&["show", &n.to_string(), "--json", "places"])).unwrap();
        shown["places"]["manual"].as_str().unwrap().to_owned()
    };
    desk.ok(&["set", "4", "--before", "2"]);
    desk.ok(&["set", "3", "4", "--before", "2"]);
    assert_eq!((manual(&desk), place(3)), (vec![1, 3, 4, 2, 5, 6], place(4)));
    desk.ok(&["set", "6", "--after", "3"]);
    assert_eq!(manual(&desk), [1, 3, 6, 4, 2, 5]);
    assert_ne!(place(3), place(4));
}

#[test]
fn po_02_the_three_orders_do_not_change_each_other() {
    let (world, anna) = six("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Whole"]);
    anna.ok(&["set", "1", "2", "3", "5", "--parent", "7"]);
    anna.ok(&["set", "4", "--before", "1"]);
    let reply = anna.ok(&["set", "3", "--before", "1", "--within", "priority"]);
    assert!(reply.contains("order within medium: PAY-3, PAY-1 … (trk next does not follow it: trk settings --priorities-in-order)\n"), "{reply}");
    let reply = anna.ok(&["set", "5", "--before", "2", "--within", "parent"]);
    assert!(reply.contains("order within PAY-7: PAY-1, PAY-5, PAY-2 …\n"), "{reply}");
    let all = |desk: &Desk| [manual(desk), numbers(desk, &["--sort", "priority", "--state", "todo"]), numbers(desk, &["--parent", "7", "--sort", "parent"])];
    let expected = [vec![4, 1, 2, 3, 5, 6, 7], vec![5, 6, 3, 1, 2, 4], vec![1, 5, 2, 3]];
    assert_eq!(all(&anna), expected);
    let whole = anna.ok(&["show", "7"]);
    let at = |name: &str| whole.find(name).unwrap_or_else(|| panic!("{name} in {whole}"));
    assert!(at("PAY-1") < at("PAY-5") && at("PAY-5") < at("PAY-2") && at("PAY-2") < at("PAY-3"), "{whole}");
    anna.ok(&["set", "3", "5", "--state", "backlog"]);
    anna.ok(&["milestone", "First"]);
    anna.ok(&["set", "3", "5", "4", "--milestone", "M1"]);
    anna.ok(&["set", "3", "5", "--state", "todo"]);
    assert_eq!(all(&ben), expected);
    // Ben's copy still shows 4 at the beginning. It stands beside 4, wherever that is by now.
    anna.ok(&["set", "4", "--after", "2"]);
    ben.ok(&["set", "6", "--before", "4"]);
    assert_eq!(manual(&anna), [1, 2, 6, 4, 3, 5, 7]);
    // Among others it was put there for no reason.
    anna.ok(&["set", "3", "--priority", "high", "--parent", "none"]);
    assert_eq!(numbers(&anna, &["--sort", "priority", "--state", "todo"]), [3, 5, 6, 1, 2, 4]);
    let places = serde_json::from_str::<Value>(&anna.ok(&["show", "3", "5", "--json", "places"])).unwrap();
    assert_eq!(places, json!([{"places": null}, {"places": {"parent": "1.5"}}]));
}

#[test]
fn po_03_a_place_is_stored_with_the_other_changes_or_not_at_all() {
    let (_world, desk) = six("sqlite");
    desk.ok(&["milestone", "First"]);
    desk.ok(&["set", "5", "2", "--milestone", "M1", "--state", "backlog", "--after", "3"]);
    assert_eq!(manual(&desk), [1, 3, 5, 2, 4, 6]);
    assert_eq!(numbers(&desk, &["--milestone", "M1", "--state", "backlog", "--sort", "manual"]), [5, 2]);
    // The priority of the same call counts, and a refused part of it stores nothing.
    desk.fails(1, &["set", "6", "--state", "nowhere", "--before", "1"], &["nowhere"]);
    desk.fails(1, &["set", "6", "--before", "1", "--within", "priority"], &["PAY-6 and PAY-1 have different priorities"]);
    assert_eq!(manual(&desk), [1, 3, 5, 2, 4, 6]);
    desk.ok(&["set", "6", "--priority", "medium", "--before", "1", "--within", "priority"]);
    assert_eq!(numbers(&desk, &["--priority", "medium", "--all", "--sort", "priority"]), [6, 1, 2, 3, 4]);
    let reply = desk.ok(&["new", "Begins second", "--parent", "4", "--priority", "medium", "--after", "6", "--within", "priority"]);
    assert!(reply.contains("order within medium: PAY-6, PAY-7, PAY-1 …"), "{reply}");
    // In one request the moves follow the other edits, as they are written.
    let (code, reply) = edits(&desk, "a", &json!([{"id": 6, "before": 5}, {"id": 1, "after": "all"}, {"id": 3, "after": 1, "priority": "low"}]));
    assert_eq!((code, manual(&desk)), (0, vec![6, 5, 2, 4, 7, 1, 3]), "{reply}");
    let refused = json!([{"id": 6, "after": 3}, {"id": 2, "before": 4, "within": "parent"}, {"id": 3, "title": "New"}]);
    let (code, reply) = edits(&desk, "b", &refused);
    assert!(code == 1 && reply.contains("PAY-2 is not a sub-issue"), "{reply}");
    assert_eq!(manual(&desk), [6, 5, 2, 4, 7, 1, 3]);
    for (row, reason) in [
        (json!({"id": 1, "before": 2, "after": 3}), "not both"),
        (json!({"id": 1, "within": "priority"}), "within needs"),
        (json!({"id": 1, "before": 2, "within": "milestone"}), "Valid: manual"),
        (json!({"id": 1, "before": 99}), "unknown before"),
    ] {
        let (code, reply) = edits(&desk, "c", &json!([row]));
        assert!(code == 1 && reply.contains(reason), "{reply}");
    }
}

#[test]
fn po_04_what_an_order_cannot_express_is_refused_and_a_repetition_changes_nothing() {
    let (world, desk) = six("sqlite");
    desk.ok(&["new", "Part", "--parent", "1"]);
    desk.ok(&["new", "Other part", "--parent", "2"]);
    desk.fails(1, &["set", "3", "--before", "3"], &["PAY-3 cannot stand before itself"]);
    // In a block the target would have to stand beside itself.
    desk.fails(1, &["set", "5", "2", "--before", "2"], &["PAY-2 cannot stand before itself"]);
    desk.fails(1, &["set", "2", "5", "--after", "2"], &["PAY-2 cannot stand after itself"]);
    assert_eq!(manual(&desk), [1, 2, 3, 4, 5, 6, 7, 8]);
    desk.fails(1, &["set", "3", "--after", "all", "--within", "parent"], &["PAY-3 is not a sub-issue"]);
    desk.fails(1, &["set", "7", "--after", "8", "--within", "parent"], &["not sub-issues of the same issue"]);
    desk.fails(2, &["set", "7", "--within", "parent"], &["Add one of them"]);
    desk.fails(2, &["set", "7", "--before", "1", "--within", "milestone"], &["Valid: manual, priority, parent"]);
    desk.fails(2, &["new", "x", "--draft", "--before", "1"], &["a draft has no place"]);
    desk.ok(&["set", "3", "--before", "2"]);
    desk.ok(&["set", "5", "4", "--before", "3"]);
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let revision = |n: &str| desk.ok(&["show", n, "--json", "updated,places,history"]);
    let before = ["3", "4", "5"].map(revision);
    // Not a repeated command, but the same wish: from another place in the list and as a block.
    desk.ok(&["set", "5", "4", "--before", "3"]);
    desk.ok(&["set", "4", "3", "--after", "5"]);
    desk.ok(&["set", "4", "--after", "5"]);
    assert_eq!(["3", "4", "5"].map(revision), before);
    assert_eq!(manual(&desk), [1, 5, 4, 3, 2, 6, 7, 8]);
    assert!(store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap() > 0);
    desk.ok(&["set", "5", "--after", "all"]);
    assert_eq!(manual(&desk), [1, 4, 3, 2, 6, 7, 8, 5]);
    assert!(desk.ok(&["undo", "5"]).contains("places"));
    assert_eq!(manual(&desk), [1, 5, 4, 3, 2, 6, 7, 8]);
    // With the priority comes back what the priority took away.
    desk.ok(&["set", "2", "--before", "1", "--within", "priority"]);
    desk.ok(&["set", "2", "--priority", "low"]);
    desk.ok(&["undo", "2"]);
    assert_eq!(numbers(&desk, &["--priority", "medium", "--sort", "priority"]), [2, 1, 3, 4]);
}

#[test]
fn po_05_claims_follow_the_order_within_a_priority_only_if_a_person_wants_it() {
    for kind in ["sqlite", "server"] {
        let (world, person) = six(kind);
        let person = person.person();
        let agent = world.joins(&person, "ben", "codex");
        let ready = |desk: &Desk| numbers(desk, &["--ready", "--fresh"]);
        person.ok(&["set", "3", "--before", "1", "--within", "priority"]);
        person.ok(&["set", "4", "--before", "1"]);
        assert_eq!(ready(&agent), [5, 6, 1, 2, 3, 4]);
        agent.fails(1, &["settings", "--priorities-in-order", "true"], &["only a person"]);
        let reply = person.ok(&["settings", "--priorities-in-order", "true"]);
        assert!(reply.contains("and follows an order by hand within a priority"), "{reply}");
        assert_eq!(ready(&agent), [5, 6, 3, 1, 2, 4]);
        assert_eq!(numbers(&agent, &["--state", "todo"]), [5, 6, 3, 1, 2, 4]);
        assert_eq!(person.ok(&["set", "6", "--before", "5", "--within", "priority"]).lines().last(), Some("order within high: PAY-6, PAY-5"));
        // What is stored decides, not what this clone knew.
        assert!(agent.ok(&["next"]).starts_with("PAY-6"));
        assert!(agent.ok(&["ls", "--steps"]).contains("start with PAY-5"));
    }
}

/// The agent works through the parts as they are listed.
#[test]
fn po_05_a_batch_names_its_parts_in_their_order() {
    let (_world, desk) = six("sqlite");
    desk.ok(&["batch", "Together", "1", "2", "3", "--state", "todo"]);
    desk.ok(&["set", "3", "--before", "all", "--within", "parent"]);
    let text = desk.ok(&["next", "7"]);
    let at = |name: &str| text.find(name).unwrap_or_else(|| panic!("{name} in {text}"));
    assert!(at("PAY-3") < at("PAY-1") && at("PAY-1") < at("PAY-2"), "{text}");
}

#[test]
fn bu_77_a_move_names_its_neighbors_and_twelve_take_one_publication() {
    let (world, desk) = World::new("sqlite");
    for n in 1..=12 {
        desk.ok(&["new", &format!("Work {n}"), "--state", "todo"]);
    }
    let reply = desk.ok(&["set", "9", "--before", "4"]);
    let order = reply.lines().last().unwrap();
    assert!(order == "manual order: … PAY-3, PAY-9, PAY-4 … (trk next does not follow it)" && order.len() <= 100, "{reply}");
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let stored = || store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = stored();
    let turned: Vec<String> = (1..=12).rev().map(|n| n.to_string()).collect();
    let words = [&["set"], &turned.iter().map(String::as_str).collect::<Vec<_>>()[..], &["--before", "all"]].concat();
    desk.ok(&words);
    assert_eq!((manual(&desk), stored() - before), ((1..=12).rev().collect(), 1));
}
