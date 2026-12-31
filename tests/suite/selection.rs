//! Specialist selection, docs/specs/selection.md.
use crate::cli::{Desk, World};
use serde_json::{Value, json};

fn request(desk: &Desk, words: &[&str], fields: &str) -> Value {
    let response = desk.ok(&[words, &["--json", fields]].concat());
    serde_json::from_str(&response).unwrap_or_else(|_| panic!("{words:?} {response}"))
}

#[test]
fn sc_01_bu_25_a_specialist_claims_the_highest_priority_match_in_one_call() {
    let (world, anna) = World::new("sqlite");
    anna.ok(&["label", "DB", "CLI", "UI", "QA"]);
    anna.ok(&["new", "Browser", "--state", "todo", "--priority", "urgent", "--label", "ui"]);
    anna.ok(&["new", "Index", "--state", "todo", "--label", "db"]);
    anna.ok(&[
        "new",
        "Migration",
        "--state",
        "todo",
        "--label",
        "db,cli,qa",
        "--priority",
        "high",
        "--description",
        "Preserve names",
        "--criterion",
        "round trip",
    ]);
    anna.ok(&["new", "Blocked", "--state", "todo", "--label", "db,cli", "--priority", "urgent", "--blocked-by", "1"]);
    anna.ok(&["new", "General", "--state", "todo"]);
    assert_eq!(request(&anna, &["ls", "--ready", "--label", " Db ", "--label", "CLI,db"], "number"), json!([{"number":3}]));
    assert_eq!(request(&anna, &["ls", "--ready", "--any-label", "UI,db", "--any-label", "cli"], "number"), json!([{"number":1},{"number":3},{"number":2}]));
    assert_eq!(request(&anna, &["ls", "--ready", "--unlabeled"], "number"), json!([{"number":5}]));
    let specialist = world.joins(&anna, "sam", "codex");
    let command = ["next", "--label", "db,CLI"];
    let claim = specialist.ok(&command);
    assert!(claim.starts_with("PAY-3 In Progress") && claim.contains("Preserve names") && claim.contains("round trip"), "{claim}");
    let handover = specialist.ok(&["finish", "3", "Names kept", "--met", "1"]);
    assert_eq!(handover, "PAY-3 Review\n");
    let bytes = "trk next --label db,CLI".len() + claim.len() + handover.len() + r#"trk finish 3 "Names kept" --met 1"#.len();
    assert!(bytes <= 300, "two commands and replies cost {bytes} B: {claim}");
    let stored = request(&anna, &["show", "3", "--fresh"], "state,criteria");
    assert_eq!(stored["state"], "Review");
    assert_eq!(stored["criteria"][0]["done"], true);
    let nothing = request(&specialist, &command, "name,state");
    assert!(nothing["nothing_ready"].as_str().is_some_and(|s| s.contains("selection")) && nothing.to_string().len() < 104, "{nothing}");
    assert_eq!(request(&anna, &["next", "--any-label", "db,cli"], "name,state"), json!({"name":"PAY-2","state":"In Progress"}));
    assert_eq!(request(&anna, &["next", "--unlabeled"], "number"), json!({"number":5}));
    assert_eq!(request(&anna, &["next"], "number"), json!({"number":1}));
}

#[test]
fn sc_01_bu_25_bad_or_empty_label_selections_do_not_widen_a_query() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["label", "db"]);
    anna.ok(&["new", "Other", "--state", "todo"]);
    for cmd in [&["ls", "--ready"][..], &["ls"], &["next"]] {
        for flags in [&["--label", ""][..], &["--any-label", "db,,x"], &["--unlabeled", "--any-label", "db"]] {
            let (code, refusal) = anna.run(&[cmd, flags].concat());
            assert!(code == 2 && refusal.contains("label") && refusal.len() <= 250, "{cmd:?} {flags:?} {code} {refusal}");
        }
        anna.fails(1, &[cmd, &["--any-label", "db,typo"]].concat(), &["unknown label", "typo", "db"]);
    }
    assert_eq!(request(&anna, &["ls", "--ready"], "number"), json!([{"number":1}]));
}

#[test]
fn sc_02_an_explicit_id_and_a_takeover_must_also_match() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["label", "db", "ui"]);
    anna.ok(&["new", "Index", "--state", "todo", "--label", "db"]);
    anna.fails(1, &["next", "1", "--unlabeled"], &["PAY-1", "label"]);
    anna.ok(&["next", "1", "--label", "db"]);
    let held = request(&anna, &["show", "1"], "runs");
    anna.fails(1, &["next", "1", "--take-over", "--label", "ui"], &["PAY-1", "label"]);
    assert_eq!(request(&anna, &["show", "1"], "runs"), held);
    anna.ok(&["next", "1", "--take-over", "--label", "db"]);
    assert_eq!(request(&anna, &["show", "1"], "runs")["runs"].as_array().unwrap().len(), 2);
}

#[test]
fn sc_02_a_batch_is_routed_as_the_work_that_will_be_given_to_the_agent() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["label", "db", "cli", "ui"]);
    anna.ok(&["new", "Index", "--label", "db", "--state", "todo"]);
    anna.ok(&["new", "Command", "--label", "cli", "--state", "todo"]);
    anna.ok(&["batch", "Migration", "1", "2", "--state", "todo", "--label", "db"]);
    assert_eq!(request(&anna, &["ls", "--ready", "--label", "db"], "number"), json!([]));
    let plain = request(&anna, &["ls", "--label", "db"], "number");
    assert!(plain.as_array().unwrap().contains(&json!({"number":3})), "{plain}");
    anna.fails(1, &["next", "3", "--label", "db"], &["PAY-2", "PAY-3"]);
    assert_eq!(request(&anna, &["ls", "--ready"], "number"), json!([{"number":3}]));
    assert_eq!(request(&anna, &["ls", "--ready", "--any-label", "cli,db"], "number"), json!([{"number":3}]));
    assert_eq!(request(&anna, &["next", "--any-label", "db,cli"], "number"), json!({"number":3}));
}

#[test]
fn sc_04_the_run_id_recovers_the_same_work_and_refuses_a_different_selection() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["label", "db", "cli", "ui"]);
    anna.ok(&["new", "Index", "--label", "db,cli", "--state", "todo"]);
    anna.ok(&["new", "Command", "--label", "cli", "--state", "todo"]);
    let id = uuid::Uuid::new_v4().to_string();
    let invoke = |labels: &str| anna.run(&["next", "--run", &id, "--hours", "4", "--label", labels]);
    assert_eq!(invoke("db,cli").0, 0);
    anna.ok(&["set", "1", "--not-label", "db"]);
    let recovered = invoke(" CLI,db,db");
    assert!(recovered.0 == 0 && recovered.1.starts_with("PAY-1 In Progress"), "{recovered:?}");
    let rejected = invoke("cli");
    assert!(rejected.0 == 1 && rejected.1.contains("different label"), "{rejected:?}");
    assert_eq!(request(&anna, &["show", "1"], "runs")["runs"].as_array().unwrap().len(), 1);
    assert_eq!(request(&anna, &["show", "2"], "state"), json!({"state":"Todo"}));
}

/// Two components, a group for the kind of work, and one issue that nobody has classified.
fn classified(kind: &'static str) -> (World, Desk) {
    let (world, anna) = World::new(kind);
    anna.ok(&["label", "Database", "CLI", "Bug", "Security"]);
    anna.ok(&["label", "--group", "Component", "--mode", "multi", "Database", "CLI"]);
    for (title, labels) in [("Secret", "database,security"), ("Both", "database,cli"), ("Unsorted", "bug"), ("Command", "cli,bug")] {
        anna.ok(&["new", title, "--state", "todo", "--label", labels]);
    }
    (world, anna)
}

#[test]
fn sc_06_a_queue_can_combine_conditions_and_ask_for_what_is_not_classified() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = classified(kind);
        let numbers = |flags: &[&str]| {
            let list = request(&anna, &[&["ls", "--fresh"], flags].concat(), "number");
            assert_eq!(request(&anna, &[&["ls", "--ready"], flags].concat(), "number"), list, "{flags:?}");
            list.as_array().unwrap().iter().map(|i| i["number"].as_u64().unwrap()).collect::<Vec<_>>()
        };
        // Both components include the second one, and it is there once.
        assert_eq!(numbers(&["--any-label", "database,cli", "--not", "label=security"]), [2, 4]);
        assert_eq!(numbers(&["--any-label", "database,cli", "--label", "bug"]), [4]);
        assert_eq!(numbers(&["--not", "label=component"]), [3]);
        anna.fails(1, &["next", "--not", "label=Componnet"], &["unknown label", "componnet"]);
        anna.fails(2, &["next", "--not", "state=todo"], &["--not label=NAME"]);
        // The same words claim, also under a new name of the group, and one worker gets it.
        anna.ok(&["label", "Component", "--rename", "Area"]);
        let ben = world.joins(&anna, "ben", "claude");
        let claim = ["next", "--not", "label=component"];
        assert!(ben.ok(&claim).starts_with("PAY-3 In Progress"));
        assert!(anna.ok(&claim).contains("nothing is ready for this selection"));
        assert!(anna.ok(&["next", "--any-label", "database,cli", "--not", "label=security", "--json", "number"]).contains("2"));
        anna.fails(1, &["next", "1", "--not", "label=security"], &["PAY-1"]);
    }
}

#[test]
fn sc_06_an_excluded_part_keeps_the_whole_batch_out_and_a_lost_reply_finds_the_same_claim() {
    let (_world, anna) = classified("sqlite");
    anna.ok(&["batch", "Together", "2", "3", "--state", "todo", "--label", "cli"]);
    assert_eq!(request(&anna, &["ls", "--ready", "--not", "label=bug"], "number"), json!([{"number":1}]));
    anna.fails(1, &["next", "5", "--not", "label=bug"], &["PAY-3", "PAY-5"]);
    let claim = ["next", "--any-label", "database,cli", "--not", "label=security"];
    crate::retry::unread(&anna, &claim);
    let again = anna.ok(&claim);
    assert!(again.starts_with("PAY-4 In Progress"), "{again}");
    // What follows is another issue only if somebody asks with other words.
    assert_eq!(request(&anna, &["ls", "--state", "in-progress"], "number"), json!([{"number":4}]));
    assert_eq!(request(&anna, &["show", "4"], "runs")["runs"][0]["label_scope"], json!({"mixed": {"any": ["cli", "database"], "without": ["security"]}}));
}
