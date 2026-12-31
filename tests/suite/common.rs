//! Points that every issue has to meet, `docs/specs/issues.md#common-points`.

use crate::{
    cli::{Desk, World},
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

/// Two points for everything and one for a label, defined by a person in one change.
fn start(kind: &'static str) -> (World, Desk, Desk) {
    let (world, anna) = World::new(kind);
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["label", "UI", "api"]);
    assert_eq!(
        ben.ok(&["points", "--add", "Release notes are written", "--add", "No secret is logged"]),
        "P1 Release notes are written\nP2 No secret is logged\n"
    );
    assert!(ben.ok(&["points", "--add", "A screen reader works", "--label", "ui"]).ends_with("P3 A screen reader works  (only UI)\n"));
    (world, anna, ben)
}

fn points(desk: &Desk, number: &str) -> Value {
    serde_json::from_str::<Value>(&desk.ok(&["show", number, "--fresh", "--json", "common_points"])).unwrap()["common_points"].clone()
}

#[test]
fn cp_01_a_handover_needs_both_lists_and_one_correction_answers_the_refusal() {
    for kind in ["sqlite", "server"] {
        let (_world, anna, _ben) = start(kind);
        anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "EUR is shown", "--label", "api"]);
        let claim = anna.ok(&["next"]);
        assert!(claim.contains("done when: [ ]1 EUR is shown\nalso done when: [ ]P1 Release notes are written  [ ]P2 No secret is logged\n"), "{claim}");
        anna.fails(1, &["note", "1", "--met", "P1"], &["trk finish 1 \"summary\" --met P1"]);
        // One list is not the other.
        let part = ["finish", "1", "done", "--met", "1,P2"];
        anna.fails(1, &part, &["PAY-1 is not done: P1 Release notes are written", "retry with --met 1,P1,P2"]);
        assert_eq!(points(&anna, "1")[1]["done"], false, "a refusal stores nothing");
        assert!(anna.ok(&["finish", "1", "done", "--met", "1,P1,P2"]).starts_with("PAY-1 Review"));
        let stored = points(&anna, "1");
        assert!(stored[0]["by"].as_str().unwrap().starts_with("anna") && stored[1]["done"] == true && stored.as_array().unwrap().len() == 2, "{stored}");
        assert!(anna.ok(&["show", "1", "--history"]).contains("confirmed P1, P2 met"));
        assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    }
}

#[test]
fn cp_01_without_common_points_nothing_changes() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    assert!(!anna.ok(&["next"]).contains("also done when"));
    assert!(anna.ok(&["points"]).starts_with("no common points"));
    anna.fails(1, &["finish", "1", "done", "--met", "P1"], &["no common point P1", "none yet"]);
    anna.ok(&["finish", "1", "done"]);
}

#[test]
fn cp_01_parts_are_confirmed_once_with_their_batch() {
    let (_world, anna, _ben) = start("sqlite");
    for title in ["One", "Two"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["batch", "Both", "1", "2", "--state", "todo"]);
    anna.ok(&["next", "3"]);
    fs::write(
        anna.folder.join("done.json"),
        json!({"issues": [{"id": 1, "summary": "a"}, {"id": 2, "summary": "b"}, {"id": 3, "summary": "c", "met": ["P1"]}]}).to_string(),
    )
    .unwrap();
    anna.fails(1, &["finish-many", "done.json"], &["PAY-3 is not done: P2 No secret is logged"]);
    fs::write(
        anna.folder.join("done.json"),
        json!({"issues": [{"id": 1, "summary": "a"}, {"id": 2, "summary": "b"}, {"id": 3, "summary": "c", "met": ["P1", "p2"]}]}).to_string(),
    )
    .unwrap();
    anna.ok(&["finish-many", "done.json"]);
    assert!(anna.ok(&["show", "3"]).contains("[x]P1") && !anna.ok(&["show", "1"]).contains("also done when"));
}

#[test]
fn cp_02_another_wording_is_another_point_and_only_a_person_decides_about_them() {
    let (_world, anna, ben) = start("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["set", "1", "--met", "P1,P2"]);
    for wrong in [&["points", "--remove", "P2"][..], &["points", "--add", "Another"], &["points", "--replace", "P1=Nothing"]] {
        anna.fails(1, wrong, &["only a person"]);
    }
    let changed = ["points", "--replace", "P1=Release notes name the issue", "--order", "P2", "--remove", "P3"];
    let list = "P2 No secret is logged\nP4 Release notes name the issue\n";
    assert_eq!((ben.ok(&changed).as_str(), ben.ok(&changed).as_str()), (list, list), "a repetition changes nothing");
    // What was confirmed is not what is asked now, and the earlier evidence stays.
    anna.fails(1, &["finish", "1", "done"], &["PAY-1 is not done: P4 Release notes name the issue", "--met P4"]);
    anna.fails(1, &["finish", "1", "done", "--met", "P1"], &["P1 has another wording now. Check P4 Release notes name the issue"]);
    anna.fails(1, &["finish", "1", "done", "--met", "P3"], &["P3 does not apply any more"]);
    assert!(ben.ok(&["show", "1", "--history"]).contains("confirmed P1, P2 met"));
    // The points of a label end with a decision, not by a deletion.
    anna.fails(1, &["set", "1", "--exempt", "P4=no notes"], &["only a person"]);
    ben.fails(1, &["set", "1", "--exempt", "P4= "], &["say why"]);
    ben.fails(2, &["set", "1", "--exempt", "4=no"], &["--exempt P1="]);
    ben.ok(&["set", "1", "--exempt", "P4=internal only"]);
    assert_eq!(points(&ben, "1")[1]["exempt"], "internal only");
    assert!(anna.ok(&["show", "1", "--fresh"]).contains("[x]P4 Release notes name the issue (exempt)"));
    anna.ok(&["finish", "1", "done"]);
}

#[test]
fn cp_02_a_point_for_a_label_follows_it() {
    let (_world, anna, ben) = start("sqlite");
    anna.ok(&["new", "Screen", "--state", "todo", "--label", "UI"]);
    assert!(ben.ok(&["label", "UI", "--delete"]).contains("not possible: the common point P3 is only for this label"));
    ben.ok(&["label", "UI", "--rename", "Interface"]);
    assert!(ben.ok(&["points"]).contains("P3 A screen reader works  (only Interface)"));
    let preview: Value = serde_json::from_str(&ben.ok(&["label", "Interface", "--merge-into", "api", "--json"])).unwrap();
    ben.ok(&["label", "Interface", "--merge-into", "api", "--apply", preview["approval"].as_str().unwrap()]);
    assert!(ben.ok(&["points"]).contains("(only api)") && points(&anna, "1").as_array().unwrap().len() == 3);
}

#[test]
fn cp_03_work_that_waits_for_its_review_is_accepted_by_the_points_of_now() {
    let (_world, anna, ben) = start("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["finish", "1", "done", "--met", "P1,P2"]);
    ben.ok(&["points", "--add", "The migration was rehearsed"]);
    ben.fails(1, &["set", "1", "--state", "done"], &["nobody has confirmed: P4 The migration was rehearsed", "repeat with --met P4", "--despite"]);
    // The reviewer decided by a list that has changed again.
    ben.ok(&["points", "--replace", "P4=The migration was rehearsed twice"]);
    ben.fails(1, &["set", "1", "--state", "done", "--met", "P4"], &["Check P5 The migration was rehearsed twice"]);
    let accept = ["set", "1", "--state", "done", "--met", "P5"];
    unread(&ben, &accept);
    let before = ben.ok(&["show", "1", "--fresh", "--json", "history,updated"]);
    assert!(ben.ok(&accept).contains("PAY-1 Done"));
    assert_eq!(ben.ok(&["show", "1", "--fresh", "--json", "history,updated"]), before);
    // Without a confirmation the reason stays with the issue, and no mark is made up.
    anna.ok(&["new", "Other", "--state", "review"]);
    ben.ok(&["set", "2", "--state", "done", "--despite", "a trial"]);
    assert!(ben.ok(&["show", "2", "--comments"]).contains("Accepted although not confirmed: P1 Release notes are written; P2"));
    assert_eq!(points(&ben, "2")[0]["done"], false);
}

#[test]
fn bu_60_a_session_reads_the_wording_once_and_confirms_with_the_handover() {
    let (_world, anna, _ben) = start("sqlite");
    for title in ["One", "Two", "Three"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    let claims: Vec<_> = (0..3)
        .map(|_| {
            let claim = anna.ok(&["next"]);
            let number = claim[4..5].to_owned();
            anna.ok(&["finish", &number, "done", "--met", "P1,P2"]);
            claim
        })
        .collect();
    assert!(claims[0].contains("[ ]P1 Release notes are written"));
    for later in &claims[1..] {
        assert!(later.contains("also done when: [ ]P1  [ ]P2\n") && !later.contains("Release notes"), "{later}");
    }
    assert!(claims[0].len() - claims[1].len() <= 60);
}

#[test]
fn cp_03_confirmations_and_their_wording_survive_a_change_of_storage() {
    let (_world, anna, ben) = start("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["finish", "1", "done", "--met", "P1,P2"]);
    ben.ok(&["points", "--replace", "P2=No secret is stored"]);
    ben.ok(&["set", "1", "--exempt", "P4=only text"]);
    let fields = ["show", "1", "--fresh", "--json", "common_points,history,template"];
    let before = ben.ok(&fields);
    ben.ok(&["move", "main", "elsewhere", "--backend", "sqlite", "--path", "b.db"]);
    assert!(ben.ok(&["use"]).contains("elsewhere"));
    assert_eq!(ben.ok(&fields), before);
    assert!(ben.ok(&["points"]).contains("P4 No secret is stored") && before.contains("\"exempt\":\"only text\""));
    assert!(ben.ok(&["doctor"]).starts_with("no problems"));
}
