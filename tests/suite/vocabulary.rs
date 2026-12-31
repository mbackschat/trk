//! Names, descriptions and retirement of labels, `docs/specs/labels.md#change-the-vocabulary`.

use crate::{
    cli::{Desk, World},
    repair::tamper,
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

fn read(desk: &Desk, command: &[&str], fields: &str) -> Value {
    serde_json::from_str(&desk.ok(&[command, &["--fresh", "--json", fields]].concat())).unwrap()
}

fn catalog(desk: &Desk) -> Value {
    serde_json::from_str(&desk.ok(&["label", "--json"])).unwrap()
}

fn preview(desk: &Desk, arguments: &[&str]) -> Value {
    serde_json::from_str(&desk.ok(&[&["label"], arguments, &["--json"]].concat())).unwrap()
}

fn person(desk: &Desk, arguments: &[&str]) -> (i32, String) {
    let output = desk.command(arguments).env("TRK_AGENT", "").output().unwrap();
    (output.status.code().unwrap(), String::from_utf8([output.stdout, output.stderr].concat()).unwrap())
}

#[test]
fn lg_05_a_rename_changes_no_issue_and_earlier_names_still_lead_there() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = World::new(kind);
        desk.ok(&["label", "--group", "component", "--mode", "multi", "cli", "database"]);
        desk.ok(&["new", "Index", "--state", "todo", "--label", "cli,database"]);
        let before = read(&desk, &["show", "1"], "updated,history,revision");
        assert_eq!(desk.ok(&["label", "component", "--rename", "Area", "--description", "What changes"]), "Area (multi): cli, database  What changes\n");
        assert_eq!(desk.ok(&["label", "database", "--rename", "storage"]), "storage\n");
        assert_eq!(read(&desk, &["show", "1"], "updated,history,revision"), before);
        assert_eq!(read(&desk, &["show", "1"], "labels,label_groups"), json!({"labels": ["cli", "storage"], "label_groups": {"Area": ["cli", "storage"]}}));
        assert!(desk.ok(&["show", "1"]).contains("labels cli, storage"));
        for selection in ["component,database", " Area , STORAGE "] {
            assert_eq!(read(&desk, &["ls", "--ready", "--label", selection], "number"), json!([{"number": 1}]));
        }
        assert_eq!(read(&desk, &["ls", "--not", "label=database"], "number"), json!([]));
        assert_eq!(
            catalog(&desk),
            json!({
                "free": [], "label_groups": {"Area": {"mode": "multi", "labels": ["cli", "storage"]}},
                "details": {"Area": {"description": "What changes", "former": ["component"]}, "storage": {"former": ["database"]}},
            })
        );
        // The earlier name cannot come to mean something else.
        desk.fails(1, &["label", "database"], &["an earlier name of storage"]);
        desk.fails(1, &["label", "cli", "--rename", "DATABASE"], &["an earlier name of storage"]);
        desk.fails(1, &["label", "--group", "component", "--mode", "single"], &["1 issue has multiple labels"]);
        // And back again.
        desk.ok(&["label", "storage", "--rename", "database"]);
        assert_eq!(read(&desk, &["ls", "--label", "storage"], "labels"), json!([{"labels": ["cli", "database"]}]));
        desk.ok(&["set", "1", "--was", "labels=storage,cli", "--not-label", "storage"]);
        assert_eq!(read(&desk, &["show", "1"], "labels"), json!({"labels": ["cli"]}));
        assert!(desk.ok(&["doctor"]).starts_with("no problems"));
    }
}

#[test]
fn lg_05_a_lost_claim_recovers_by_the_names_of_then() {
    let (world, worker) = World::new("sqlite");
    let editor = world.joins(&worker, "bob", "codex");
    worker.ok(&["label", "--group", "component", "database"]);
    worker.ok(&["new", "Index", "--state", "todo", "--label", "database", "--priority", "urgent"]);
    worker.ok(&["new", "Query", "--state", "todo", "--label", "database"]);
    let claim = ["next", "--label", "component,database", "--json", "number,state"];
    unread(&worker, &claim);
    editor.ok(&["label", "database", "--rename", "storage"]);
    editor.ok(&["label", "component", "--rename", "Area"]);
    assert_eq!(serde_json::from_str::<Value>(&worker.ok(&claim)).unwrap(), json!({"number": 1, "state": "In Progress"}));
    assert_eq!(read(&editor, &["show", "2"], "state,runs"), json!({"state": "Todo", "runs": []}));
}

#[test]
fn lg_06_an_archived_label_stays_where_it_is_and_comes_to_no_other_issue() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["label", "--group", "component", "--mode", "multi", "database", "cli"]);
    desk.ok(&["new", "Index", "--state", "todo", "--label", "database,cli"]);
    desk.ok(&["new", "Other", "--state", "todo"]);
    assert_eq!(desk.ok(&["label", "database", "--archive"]), "database (archived)\n");
    assert_eq!(read(&desk, &["ls", "--label", "database"], "number"), json!([{"number": 1}]));
    let refused = ["database cannot be assigned", "--restore"];
    desk.fails(1, &["new", "Extra", "--label", "database"], &refused);
    desk.fails(1, &["set", "2", "--title", "Changed", "--labels", "database"], &refused);
    fs::write(desk.folder.join("plan.json"), json!({"request": "a", "issues": [{"ref": "x", "title": "Query", "labels": ["database"]}]}).to_string()).unwrap();
    desk.fails(1, &["create-many", "plan.json"], &refused);
    fs::write(desk.folder.join("in.json"), json!({"issues": [{"number": 9, "title": "Query", "state": "todo", "labels": ["database"]}]}).to_string()).unwrap();
    desk.fails(1, &["import", "in.json"], &["PAY-9", "archived"]);
    // Whoever has it can say so again, and give it away.
    desk.ok(&["set", "1", "--labels", "database"]);
    assert!(!desk.ok(&["show", "1", "--as-plan"]).contains("database"));
    desk.ok(&["set", "1", "--not-label", "database"]);
    desk.ok(&["label", "component", "--archive"]);
    desk.fails(1, &["set", "1", "--label", "cli"], &["cli cannot be assigned, because component is archived"]);
    desk.ok(&["label", "component", "--restore"]);
    desk.ok(&["set", "1", "--label", "cli"]);
    assert_eq!(read(&desk, &["show", "1", "2"], "title,labels"), json!([{"title": "Index", "labels": ["cli"]}, {"title": "Other", "labels": []}]));
}

#[test]
fn lg_07_a_merge_reaches_closed_issues_and_says_so_before() {
    let (_world, desk) = World::new("git");
    desk.ok(&["label", "--group", "Component", "legacy"]);
    desk.ok(&["label", "database"]);
    desk.ok(&["new", "Open", "--state", "todo", "--label", "database,legacy"]);
    desk.ok(&["new", "Closed", "--state", "done", "--label", "legacy"]);
    fs::write(
        desk.folder.join(".trk/config.toml"),
        fs::read_to_string(desk.folder.join(".trk/config.toml")).unwrap() + "\n[views]\nold = [\"--label\", \"legacy\"]\nnew = [\"--label=database\"]\n",
    )
    .unwrap();
    let before = read(&desk, &["show", "1", "2"], "labels,updated,history");
    let shown = desk.ok(&["label", "legacy", "--merge-into", "database"]);
    for part in [
        "legacy into database, nothing is changed yet: 2 issues (1 closed), 1 had both, and the label group Component ends",
        "refused: old. Change",
        "trk label legacy --merge-into database --apply ",
    ] {
        assert!(shown.contains(part), "{part}\n{shown}");
    }
    assert_eq!(read(&desk, &["show", "1", "2"], "labels,updated,history"), before);
    let approval = shown.trim_end().rsplit(' ').next().unwrap();
    let apply = ["label", "legacy", "--merge-into", "database", "--apply", approval];
    desk.fails(1, &apply, &["only a person"]);
    let (code, text) = person(&desk, &apply);
    assert!(code == 0 && text.starts_with("legacy into database, merged: 2 issues (1 closed)"), "{text}");
    assert_eq!(read(&desk, &["show", "1", "2"], "labels,state"), json!([{"labels": ["database"], "state": "Todo"}, {"labels": ["database"], "state": "Done"}]));
    assert_eq!(catalog(&desk), json!({"free": ["database"], "label_groups": {}}));
    // What named the old one must not silently select more.
    for command in [["ls", "--label", "legacy"], ["next", "--label", "legacy"], ["ls", "--view", "old"], ["label", "legacy", "cli"]] {
        desk.fails(1, &command, &["legacy was merged into database"]);
    }
    assert!(desk.ok(&["doctor"]).starts_with("no problems"));
}

#[test]
fn lg_07_an_approval_stands_for_exactly_what_was_shown() {
    let (world, desk) = World::new("sqlite");
    let editor = world.joins(&desk, "bob", "codex");
    desk.ok(&["label", "legacy", "storage"]);
    desk.ok(&["new", "One", "--label", "legacy"]);
    desk.ok(&["new", "Two"]);
    let first = preview(&desk, &["legacy", "--merge-into", "storage"]);
    let approval = first["approval"].as_str().unwrap();
    assert_eq!(person(&desk, &["label", "legacy", "--delete", "--apply", approval]).0, 1);
    editor.ok(&["set", "1", "--not-label", "legacy"]);
    editor.ok(&["set", "2", "--label", "legacy"]);
    let (code, text) = person(&desk, &["label", "legacy", "--merge-into", "storage", "--apply", approval]);
    assert!(code == 1 && text.contains("not those of the preview"), "{text}");
    let second = preview(&desk, &["legacy", "--merge-into", "storage"]);
    assert_eq!((&second["issues"], &second["issues"]), (&first["issues"], &json!(1)));
    let (code, text) = person(&desk, &["label", "legacy", "--merge-into", "storage", "--apply", second["approval"].as_str().unwrap()]);
    assert_eq!(code, 0, "{text}");
    // Its own copy is from before the merge and still has the label.
    editor.fails(1, &["set", "1", "--title", "Changed", "--label", "legacy"], &["legacy was merged into storage"]);
    assert_eq!(read(&editor, &["show", "1", "2"], "title,labels"), json!([{"title": "One", "labels": []}, {"title": "Two", "labels": ["storage"]}]));
}

#[test]
fn lg_07_what_would_break_a_choice_or_a_run_is_named_and_cannot_be_approved() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["label", "triage"]);
    desk.ok(&["label", "--group", "Risk", "--mode", "single", "High", "Low"]);
    desk.ok(&["new", "Has a choice", "--label", "triage,Low"]);
    desk.ok(&["new", "Worked on", "--state", "todo", "--label", "Low"]);
    let conflict = preview(&desk, &["triage", "--merge-into", "High"]);
    assert!(conflict["approval"].is_null() && conflict["obstacles"][0].as_str().unwrap().contains("PAY-1 would have several labels of Risk"), "{conflict}");
    desk.ok(&["next", "--label", "low"]);
    assert!(desk.ok(&["label", "Low", "--delete"]).contains("not possible: the run of PAY-2 has selected its work by this label"));
    assert!(person(&desk, &["label", "Low", "--delete", "--apply", "guess"]).1.contains("the run of PAY-2"));
    desk.fails(2, &["label", "Low", "High", "--delete"], &["name one label"]);
    desk.fails(1, &["label", "Risk", "--delete"], &["Risk is a label group"]);
}

#[test]
fn lg_07_a_deletion_whose_reply_was_lost_happens_once_and_cannot_be_undone() {
    let (world, desk) = World::new("sqlite");
    let ben = world.joins(&desk, "ben", "");
    desk.ok(&["label", "legacy", "keep"]);
    desk.ok(&["new", "One", "--label", "legacy"]);
    desk.ok(&["label", "legacy", "--rename", "obsolete"]);
    let approval = preview(&desk, &["obsolete", "--delete"]);
    let apply = ["label", "obsolete", "--delete", "--apply", approval["approval"].as_str().unwrap()];
    unread(&ben, &apply);
    let before = read(&desk, &["show", "1"], "labels,updated,history");
    assert!(ben.ok(&apply).contains("already"));
    assert_eq!(read(&desk, &["show", "1"], "labels,updated,history"), before);
    for name in ["legacy", "obsolete"] {
        desk.fails(1, &["set", "1", "--title", "Changed", "--label", name], &["obsolete was deleted"]);
    }
    let (code, text) = ben.run(&["undo", "1"]);
    assert!(code == 1 && text.contains("the earlier label obsolete of PAY-1 does not exist any more"), "{text}");
    assert_eq!(read(&desk, &["show", "1"], "title,labels"), json!({"title": "One", "labels": []}));
}

#[test]
fn bu_58_one_read_gives_names_descriptions_and_rules_in_few_bytes() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["label", "ui", "cli", "database"]);
    let plain = desk.ok(&["label", "--json"]);
    assert_eq!(plain, "{\"free\":[\"cli\",\"database\",\"ui\"],\"label_groups\":{}}\n", "nothing more for whoever does not use it");
    // Name, meaning and state in one change.
    desk.ok(&["label", "database", "--rename", "storage", "--description", "What survives a restart", "--archive"]);
    let text = desk.ok(&["label"]);
    assert_eq!(text, "cli\nstorage (archived)  What survives a restart\nui\n");
    // Two things of one name are damage, not a choice.
    tamper(&world, "tracker", |text| {
        let twice = text.replacen("\"name\":\"storage\"", "\"name\":\"ui\"", 1);
        assert_ne!(twice, text);
        Some(twice)
    });
    let (code, text) = desk.run(&["ls", "--fresh"]);
    assert!(code == 1 && text.contains("the tracker's settings"), "{code} {text}");
}
