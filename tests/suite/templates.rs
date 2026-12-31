//! Reusable forms for new issues, `docs/specs/creation.md#templates`.

use crate::{
    cli::{Desk, World},
    kit::git,
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

const BUG: &str = r#"{"issue":{"labels":["Bug","Desktop"],"criteria":["A test fails without the fix"],"priority":"medium","state":"todo","description":"Read the guide first."},
"require":["Component","estimate"],
"questions":[{"name":"Steps","required":true},{"name":"Browser","kind":"choice","options":["Chrome","Safari"]},{"name":"Regression","kind":"checkbox"},{"name":"Seen on","kind":"date"}],
"sub_issues":[{"title":"Write the release note","state":"todo","labels":["Docs"]}]}"#;

fn define(desk: &Desk, name: &str, text: &str) -> String {
    fs::write(desk.folder.join("template.json"), text).unwrap();
    desk.ok(&["template", name, "--define", "template.json"])
}

fn start(kind: &'static str) -> (World, Desk) {
    let (world, anna) = World::new(kind);
    anna.ok(&["label", "Bug", "Docs", "Desktop", "Mobile", "Audit", "Speed"]);
    anna.ok(&["label", "--group", "Component", "--mode", "single", "Desktop", "Mobile"]);
    let told = define(&anna, "bug", BUG);
    assert!(
        told.starts_with("bug, version 1\n") && told.contains("--answer \"Steps=...\"  text\n--answer \"Browser=...\"  Chrome, Safari, optional"),
        "{told}"
    );
    (world, anna)
}

fn issue(desk: &Desk, number: &str, fields: &str) -> Value {
    serde_json::from_str(&desk.ok(&["show", number, "--fresh", "--json", fields])).unwrap()
}

#[test]
fn tp_01_given_values_count_more_and_none_leaves_out() {
    for kind in ["sqlite", "server"] {
        let (_world, anna) = start(kind);
        let new = ["new", "Export fails", "--template", "BUG", "--estimate", "3", "--answer", "steps=Open it twice"];
        let told = anna.ok(&new);
        assert!(told.starts_with("PAY-1 Todo") && told.contains("sub-issues PAY-2"), "{told}");
        let first = issue(&anna, "1", "labels,criteria,priority,description,template,estimate");
        assert_eq!((&first["labels"], &first["priority"], &first["estimate"]), (&json!(["Bug", "Desktop"]), &json!(3), &json!(3)));
        assert_eq!(first["description"], "Read the guide first.\n\n## Steps\n\nOpen it twice");
        assert_eq!(first["template"], json!({"name": "bug", "version": 1}));
        assert_eq!(issue(&anna, "2", "parent,state,labels")["labels"], json!(["Docs"]));
        // The other choice of a single group replaces the one of the template, every other label is added.
        let given =
            [&new[..], &["--label", "Mobile,Audit", "--priority", "none", "--criterion", "EUR is shown", "--description", "Mine", "--state", "backlog"]]
                .concat();
        assert!(anna.ok(&given).starts_with("PAY-3 Backlog"));
        let given = issue(&anna, "3", "labels,criteria,priority,description");
        assert_eq!((&given["labels"], &given["priority"]), (&json!(["Audit", "Bug", "Mobile"]), &json!(0)));
        assert_eq!(
            given["criteria"].as_array().unwrap().iter().map(|c| c["text"].as_str().unwrap()).collect::<Vec<_>>(),
            ["A test fails without the fix", "EUR is shown"]
        );
        assert!(given["description"].as_str().unwrap().starts_with("Mine\n\n## Steps"));
        assert_eq!(issue(&anna, "4", "state")["state"], "Backlog", "a sub-issue waits with its parent");
        assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    }
}

#[test]
fn tp_01_an_explicit_none_can_leave_a_required_group_open() {
    let (_world, anna) = start("sqlite");
    let new = ["new", "Export fails", "--template", "bug", "--estimate", "3", "--answer", "Steps=x"];
    anna.fails(1, &[&new[..], &["--label", "none"]].concat(), &["choose one label of Component: Desktop, Mobile"]);
    define(&anna, "chore", r#"{"issue":{"labels":["Speed"],"criteria":["It is measured"]}}"#);
    anna.ok(&["new", "Tidy", "--template", "chore", "--label", "none", "--criterion", "none"]);
    let plain = issue(&anna, "1", "labels,criteria");
    assert_eq!((&plain["labels"], &plain["criteria"]), (&json!([]), &json!([])));
    // Without a template nothing is asked and nothing is set.
    anna.ok(&["new", "Plain"]);
    assert_eq!(issue(&anna, "2", "labels,template"), json!({"labels": [], "template": null}));
}

#[test]
fn tp_02_one_refusal_names_everything_and_stores_nothing() {
    let (_world, anna) = start("sqlite");
    let wrong = [
        "new",
        "Export fails",
        "--template",
        "bug",
        "--label",
        "Desktp",
        "--due",
        "soon",
        "--answer",
        "Browser=Opera",
        "--answer",
        "Seen on=May",
        "--answer",
        "Cause=?",
    ];
    let wanted = [
        "unknown label \"Desktp\"",
        "soon",
        "\"Browser\" is one of Chrome, Safari",
        "\"Seen on\" is a date",
        "does not ask for \"Cause\"",
        "answer \"Steps\": text",
        "give an estimate",
    ];
    anna.fails(1, &wrong, &wanted);
    anna.fails(1, &["new", "x", "--template", "bgu"], &["unknown template \"bgu\". Valid: bug"]);
    anna.fails(1, &["show", "1"], &["PAY-1 does not exist"]);
    // In a plan together with the faults of other rows.
    let plan = json!({"request": "r", "issues": [
        {"ref": "a", "title": "A", "template": "bug", "answers": {"Browser": "Opera"}}, {"ref": "b", "title": "B", "labels": ["Nope"]}, {"ref": "c", "title": "C", "answers": {}}]});
    fs::write(anna.folder.join("plan.json"), plan.to_string()).unwrap();
    anna.fails(
        1,
        &["create-many", "plan.json"],
        &["a: \"Browser\" is one of", "a: answer \"Steps\"", "a: give an estimate", "b: unknown label", "c: answers need a template"],
    );
    let right = json!({"request": "r", "issues": [
        {"ref": "a", "title": "A", "template": "bug", "estimate": 2, "answers": {"Steps": "x", "Regression": true}}, {"ref": "b", "title": "B", "template": "bug", "labels": ["Mobile"], "criteria": [], "estimate": 1, "answers": {"Steps": "y"}}]});
    fs::write(anna.folder.join("plan.json"), right.to_string()).unwrap();
    let told = anna.ok(&["create-many", "plan.json"]);
    assert_eq!(told, "PAY-1 Todo a\nsub-issues PAY-3\nPAY-2 Todo b\nsub-issues PAY-4\n");
    assert!(anna.ok(&["create-many", "plan.json"]).ends_with(&told), "a repetition finds the same issues");
    assert!(issue(&anna, "1", "description")["description"].as_str().unwrap().ends_with("## Regression\n\nyes"));
    assert_eq!(issue(&anna, "2", "criteria,labels"), json!({"criteria": [], "labels": ["Bug", "Mobile"]}));
}

#[test]
fn tp_03_a_changed_template_leaves_answers_and_a_lost_reply_makes_nothing_twice() {
    let (world, anna) = start("git");
    let new = ["new", "Export fails", "--template", "bug", "--estimate", "3", "--answer", "Steps=Open it twice"];
    unread(&anna, &new);
    let changed = r#"{"questions":[{"name":"Cause","required":true}]}"#;
    assert!(define(&anna, "bug", changed).starts_with("bug, version 2"));
    let before = git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]);
    assert!(define(&anna, "bug", changed).starts_with("bug, version 2"), "the same definition is no change");
    assert!(anna.ok(&new).starts_with("PAY-1 Todo"), "the repeated command is the first one");
    assert_eq!(git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]), before);
    let kept = issue(&anna, "1", "description,labels,template");
    assert!(
        kept["description"].as_str().unwrap().ends_with("Open it twice") && kept["labels"] == json!(["Bug", "Desktop"]) && kept["template"]["version"] == 1
    );
    anna.ok(&["template", "bug", "--remove"]);
    assert!(anna.ok(&["template"]).starts_with("no templates") && issue(&anna, "1", "template")["template"]["name"] == "bug");
    // Undo of a later change does not touch what came with the template.
    anna.ok(&["set", "1", "--label", "Speed"]);
    anna.ok(&["undo", "1"]);
    assert_eq!(issue(&anna, "1", "labels")["labels"], json!(["Bug", "Desktop"]));
}

#[test]
fn tp_04_a_definition_is_checked_as_a_whole_and_follows_renamed_labels() {
    let (_world, anna) = start("sqlite");
    let wrong = r#"{"issue":{"labels":["Nope"],"due":"2026-12-31","state":"done"},"require":["Size"],"questions":[{"name":"A=B"},{"name":"C","kind":"choice"}],"sub_issues":[{"labels":["Docs"]}]}"#;
    fs::write(anna.folder.join("template.json"), wrong).unwrap();
    let wanted = [
        "\"Nope\"",
        "leave out \"due\"",
        "a state that waits for work",
        "does not know \"Size\". Valid: Component, priority",
        "without =",
        "two or more options",
        "give a nonempty title",
    ];
    anna.fails(1, &["template", "bad", "--define", "template.json"], &wanted);
    fs::write(anna.folder.join("template.json"), r#"{"isue":{}}"#).unwrap();
    anna.fails(1, &["template", "bad", "--define", "template.json"], &["isue", "Expected {\"issue\""]);
    anna.ok(&["label", "Bug", "--rename", "Defect"]);
    anna.ok(&["label", "Component", "--rename", "Area"]);
    anna.ok(&["new", "Export fails", "--template", "bug", "--estimate", "3", "--answer", "Steps=x"]);
    assert_eq!(issue(&anna, "1", "labels")["labels"], json!(["Defect", "Desktop"]));
    // What `--json` prints can be stored again.
    let text = anna.ok(&["template", "bug", "--json"]);
    assert!(define(&anna, "bug", &text).starts_with("bug, version 1"));
}

#[test]
fn bu_61_a_form_with_its_corrections_costs_two_calls_and_one_publication() {
    let (world, anna) = start("git");
    let count = || git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap();
    let before = count();
    let refused = anna.run(&["new", "Export fails", "--template", "bug"]);
    assert!(refused.0 == 1 && refused.1.len() < 200, "{}", refused.1);
    let told = anna.ok(&["new", "Export fails", "--template", "bug", "--estimate", "3", "--answer", "Steps=x"]);
    assert!(count() == before + 1 && told.len() < 120, "{told}");
}
