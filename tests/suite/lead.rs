//! Who answers for an issue, who is to work on it and who does, `docs/specs/issues.md#who-answers-and-who-works`.

use crate::{
    cli::{Desk, World},
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

fn issue(desk: &Desk, fields: &str) -> Value {
    serde_json::from_str(&desk.ok(&["show", "1", "--fresh", "--json", fields])).unwrap()
}

/// Lead, assignee and whether a run is active.
fn roles(desk: &Desk) -> (Value, Value, bool) {
    let found = issue(desk, "lead,assignee,runs");
    let active = found["runs"].as_array().is_some_and(|runs| runs.last().is_some_and(|run| run["ended"].is_null()));
    (found["lead"].clone(), found["assignee"].clone(), active)
}

#[test]
fn rs_01_the_lead_stays_through_claim_release_reassignment_review_and_retry() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "codex");
        let cleo = world.joins(&anna, "cleo", "");
        cleo.ok(&["new", "Backfill the index", "--state", "todo", "--lead", "me"]);
        assert_eq!(roles(&anna), (json!("cleo"), Value::Null, false));
        // Naming who is to work on it starts nothing, and nobody else can take it.
        ben.ok(&["set", "1", "--assignee", "me"]);
        assert_eq!(roles(&anna), (json!("cleo"), json!("ben"), false));
        anna.fails(1, &["next", "1"], &["ben"]);
        ben.ok(&["next", "1"]);
        assert_eq!(roles(&anna), (json!("cleo"), json!("ben"), true));
        ben.ok(&["release", "1"]);
        assert_eq!(roles(&anna), (json!("cleo"), Value::Null, false));
        unread(&anna, &["next", "1"]);
        assert!(anna.ok(&["next", "1"]).contains("lead cleo"));
        anna.ok(&["finish", "1", "Backfilled"]);
        assert_eq!((roles(&cleo).0, issue(&cleo, "contributors")["contributors"].clone()), (json!("cleo"), json!(["ben (codex)", "anna (claude)"])));
        // Sent back and accepted, it still has the same lead.
        cleo.ok(&["answer", "1", "The CLI prints the old name"]);
        assert_eq!(roles(&cleo).0, "cleo");
        ben.fails(1, &["next", "1"], &["anna"]);
        anna.ok(&["next", "1"]);
        anna.ok(&["finish", "1", "Prints the new one"]);
        cleo.ok(&["set", "1", "--state", "done"]);
        assert_eq!(roles(&cleo).0, "cleo");
        assert!(cleo.ok(&["doctor"]).starts_with("no problems"));
    }
}

#[test]
fn rs_02_only_a_person_gives_the_lead_away_and_it_opens_nothing() {
    let (world, anna) = World::new("sqlite");
    let cleo = world.joins(&anna, "cleo", "");
    anna.fails(1, &["new", "First", "--lead", "cleo"], &["unknown member"]);
    cleo.ok(&["new", "First", "--state", "todo", "--assignee", "me"]);
    cleo.ok(&["set", "1", "--assignee", "none"]);
    anna.ok(&["new", "Second", "--state", "todo", "--blocked-by", "1"]);
    // An agent can name somebody where nobody is named.
    anna.ok(&["set", "1", "2", "--lead", "cleo"]);
    anna.fails(1, &["next", "2"], &["PAY-1"]);
    for lead in ["anna", "none"] {
        anna.fails(1, &["set", "1", "--lead", lead], &["cleo answers for PAY-1", "trk ask"]);
    }
    anna.ok(&["set", "1", "--lead", "CLEO", "--priority", "high"]);
    anna.fails(1, &["set", "1", "--lead", "nobody"], &["unknown member", "cleo"]);
    // What was asked for and refused stays with the issue, and so does each change.
    anna.ok(&["ask", "1", "Should I lead this instead?"]);
    cleo.ok(&["answer", "1", "--question", "Q1", "No, I keep it"]);
    cleo.fails(1, &["set", "1", "--lead", "anna", "--was", "lead=anna"], &["lead", "cleo"]);
    cleo.ok(&["set", "1", "--lead", "anna", "--was", "lead=cleo"]);
    assert!(anna.ok(&["show", "1", "--history"]).contains("lead cleo → anna"));
    assert!(anna.ok(&["questions", "1", "--all"]).contains("No, I keep it"));
    cleo.ok(&["undo", "1"]);
    assert_eq!(issue(&cleo, "lead")["lead"], "cleo");
}

#[test]
fn rs_03_bu_62_lead_and_worker_are_found_apart_in_one_short_read() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "codex");
    // One claim makes a member, and so does naming oneself.
    ben.ok(&["new", "Zero", "--lead", "me"]);
    ben.ok(&["set", "1", "--state", "canceled"]);
    let plan = json!({"request": "r", "issues": [
        {"ref": "a", "title": "Index", "state": "todo", "lead": "anna", "assignee": "ben"}, {"ref": "b", "title": "Command", "state": "todo", "lead": "me"},
        {"ref": "c", "title": "Nobody yet", "state": "todo"}]});
    fs::write(anna.folder.join("plan.json"), plan.to_string()).unwrap();
    anna.ok(&["create-many", "plan.json"]);
    let numbers = |flags: &[&str]| -> Value { serde_json::from_str(&anna.ok(&[&["ls", "--json", "number"], flags].concat())).unwrap() };
    assert_eq!(numbers(&["--lead", "anna", "--assignee", "ben"]), json!([{"number": 2}]));
    assert_eq!(numbers(&["--lead", "me", "--assignee", "none"]), json!([{"number": 3}]));
    assert_eq!((numbers(&["--no", "lead"]), numbers(&["--lead", "none"])), (json!([{"number": 4}]), json!([{"number": 4}])));
    assert_eq!(numbers(&["--not", "lead=anna"]), json!([{"number": 4}]));
    anna.fails(1, &["ls", "--lead", "anan"], &["unknown member"]);
    // Readiness follows the worker and never the lead.
    assert_eq!(numbers(&["--ready"]), json!([{"number": 3}, {"number": 4}]));
    fs::write(anna.folder.join("template.json"), r#"{"require":["lead"]}"#).unwrap();
    anna.ok(&["template", "own", "--define", "template.json"]);
    anna.fails(1, &["new", "x", "--template", "own"], &["name who answers for it as lead"]);
    let edits = json!({"request": "e", "edits": [{"id": 4, "lead": "ben"}]});
    fs::write(anna.folder.join("edits.json"), edits.to_string()).unwrap();
    anna.ok(&["set-many", "edits.json"]);
    let (with, without) = (anna.ok(&["show", "4"]), anna.ok(&["show", "4", "--json", "title"]));
    assert!(with.contains("lead ben") && with.len() < 60 && !without.contains("lead"), "{with}");
    // Issues without a lead cost nothing more.
    anna.ok(&["new", "Plain"]);
    assert_eq!(anna.ok(&["show", "5"]), "PAY-5 Backlog  Plain\n");
}

/// RS-04. A colleague is known as soon as anything of theirs is stored, or when a person has added them.
#[test]
fn rs_04_whoever_has_written_can_be_named_and_a_person_adds_the_others() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        anna.ok(&["new", "First"]);
        for (name, words) in [
            ("ben", vec!["new", "Second"]),
            ("cleo", vec!["comment", "1", "I can take this"]),
            ("dora", vec!["set", "1", "--priority", "low"]),
            ("hugo", vec!["milestone", "Export"]),
        ] {
            anna.fails(1, &["set", "1", "--lead", name], &["unknown member", "trk settings --add-member"]);
            world.joins(&anna, name, "").ok(&words);
            anna.ok(&["ls", "--fresh", "--assignee", name]);
            assert!(anna.ok(&["new", "For somebody", "--lead", name, "--assignee", name]).contains(name));
        }
        // Reading and a refused change add nobody.
        let eve = world.joins(&anna, "eve", "");
        eve.ok(&["ls"]);
        eve.fails(1, &["set", "1", "--lead", "nobody"], &["unknown member"]);
        anna.fails(1, &["ls", "--fresh", "--assignee", "eve"], &["unknown member"]);
        // In a rule too, whoever has only written a comment.
        crate::triage::write(&anna, &crate::triage::rule("all", "Backlog", &["--no", "lead"], "state = \"Todo\", lead = \"cleo\""));
        assert!(anna.ok(&["triage"]).contains("PAY-1 Backlog → Todo by all"));
        assert_eq!(roles(&anna).0, json!("cleo"));
        // An agent cannot make somebody known, a person can, and takes back a typing error.
        let person = anna.at(anna.folder.clone(), anna.home.clone()).person();
        world.joins(&anna, "ben", "codex").fails(1, &["settings", "--add-member", "finn"], &["only a person"]);
        assert!(person.ok(&["settings", "--add-member", "finn,Gret"]).contains("members: Gret, anna, ben, cleo, dora, finn, hugo"));
        person.ok(&["set", "1", "--lead", "finn"]);
        person.fails(1, &["settings", "--remove-member", "finn"], &["PAY-1"]);
        person.fails(1, &["settings", "--remove-member", "me"], &["unknown member"]);
        person.fails(1, &["settings", "--remove-member", "anna"], &["your own name"]);
        assert!(!person.ok(&["settings", "--remove-member", "gret"]).contains("Gret"));
    }
}
