//! Names a project gives to relations, `docs/specs/issues.md#named-relations`.

use crate::{
    cli::{Desk, World},
    kit::git,
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

const KINDS: [&str; 3] = ["git", "sqlite", "server"];

fn json_of(desk: &Desk, words: &[&str]) -> Value {
    serde_json::from_str(&desk.ok(words)).unwrap()
}

fn numbers(desk: &Desk, words: &[&str]) -> Vec<u64> {
    let found = json_of(desk, &[&["ls", "--json", "number"][..], if words == ["--ready"] { &[] } else { &["--all"][..] }, words].concat());
    let mut numbers: Vec<_> = found.as_array().unwrap().iter().map(|i| i["number"].as_u64().unwrap()).collect();
    numbers.sort_unstable();
    numbers
}

fn relations(desk: &Desk, id: &str) -> usize {
    json_of(desk, &["show", id, "--json", "relations"])["relations"].as_array().unwrap().len()
}

fn project(desk: &Desk) {
    desk.ok(&["relation", "implements", "--inverse", "implemented by"]);
    desk.ok(&["relation", "needs", "--inverse", "needed by", "--blocks"]);
    desk.ok(&["relation", "contrasts with"]);
    for title in ["Export as PDF", "Decide on the format", "Printing service", "Export as CSV"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
}

#[test]
fn rn_01_bu_67_both_ends_show_and_find_a_named_relation() {
    for kind in KINDS {
        let (world, anna) = World::new(kind);
        project(&anna);
        assert_eq!(
            anna.ok(&["relation"]),
            "contrasts with  (both ends)\nimplements / implemented by\nneeds / needed by  (blocks: the first waits for the second)\n"
        );
        let commits = || if kind == "git" { git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).parse::<u32>().unwrap() } else { 0 };
        let before = commits();
        let said = anna.ok(&["set", "1", "--relates", "implements=2,4", "--relates", "contrasts with=3"]);
        assert!(said.contains("implements PAY-2 Todo, PAY-4 Todo") && said.contains("contrasts with PAY-3 Todo") && !said.contains("related to"), "{said}");
        // One change, whatever it says.
        assert!(kind != "git" || commits() == before + 1);
        let ben = world.joins(&anna, "ben", "codex");
        assert!(ben.ok(&["show", "2"]).contains("implemented by PAY-1 Todo"));
        assert!(ben.ok(&["show", "3"]).contains("contrasts with PAY-1 Todo"));
        let ends = json_of(&ben, &["show", "2", "--json", "relations,related"]);
        assert_eq!(ends, json!({"relations": [{"name": "implemented by", "number": 1, "state": "Todo"}], "related": [1]}));
        assert_eq!(numbers(&ben, &["--related", "implements=2"]), [1]);
        assert_eq!(numbers(&ben, &["--related", "implemented by=1"]), [2, 4]);
        assert_eq!(numbers(&ben, &["--related", "contrasts with=1"]), [3]);
        assert_eq!(numbers(&ben, &["--related", "1"]), [2, 3, 4]);
        assert_eq!((numbers(&ben, &["--has", "Implements"]), numbers(&ben, &["--no", "implemented by"])), (vec![1], vec![1, 3]));
        ben.fails(2, &["ls", "--has", "tests"], &["open-children", "implements / implemented by"]);
        // From the other end it is the same relation, and saying it twice adds nothing.
        ben.ok(&["set", "2", "--relates", "implemented by=1"]);
        ben.ok(&["set", "3", "--relates", "contrasts with=1"]);
        assert_eq!(json_of(&ben, &["show", "3", "--json", "relations"])["relations"].as_array().unwrap().len(), 1);
        assert_eq!(json_of(&ben, &["show", "1", "--json", "relations"])["relations"].as_array().unwrap().len(), 3);
        assert!(ben.ok(&["doctor"]).starts_with("no problems"));
    }
}

#[test]
fn rn_02_only_a_relation_defined_to_block_holds_work_back() {
    let (_world, anna) = World::new("sqlite");
    project(&anna);
    anna.ok(&["set", "1", "--relates", "implements=2"]);
    assert_eq!(numbers(&anna, &["--ready"]), [1, 2, 3, 4]);
    let said = anna.ok(&["set", "1", "--relates", "needs=3"]);
    assert!(said.contains("blocked by PAY-3 Todo (needs)"), "{said}");
    assert_eq!(numbers(&anna, &["--ready"]), [2, 3, 4]);
    anna.fails(1, &["next", "1"], &["PAY-3"]);
    assert!(anna.ok(&["show", "3"]).contains("blocks PAY-1 Todo (needed by)"));
    // The rules for loops hold, whichever end says it.
    anna.fails(1, &["set", "1", "--relates", "needed by=3"], &["PAY-1", "PAY-3"]);
    // Taking off a name leaves the blocker, and the blocker takes its name along, from either end.
    anna.ok(&["set", "1", "--not-relates", "needs=3"]);
    assert!(anna.ok(&["show", "1"]).contains("blocked by PAY-3 Todo;"));
    assert!(anna.ok(&["set", "1", "--not-relates", "needs=3"]).contains("PAY-1 had no relation needs to PAY-3"));
    anna.ok(&["set", "3", "--relates", "needed by=1"]);
    anna.ok(&["set", "3", "--not-blocks", "1"]);
    assert_eq!((relations(&anna, "1"), relations(&anna, "3")), (1, 0));
    // One command replaces a relation, turns it round, or gives a plain one a name.
    anna.ok(&["set", "1", "--relates", "needs=3"]);
    anna.ok(&["set", "1", "--not-blocked-by", "3", "--relates", "needed by=3"]);
    assert_eq!(numbers(&anna, &["--ready"]), [1, 2, 4]);
    anna.ok(&["set", "1", "--not-blocks", "3", "--relates", "contrasts with=3"]);
    anna.ok(&["set", "1", "--not-relates", "3", "--relates", "implements=3"]);
    let shown = anna.ok(&["show", "3"]);
    assert!(shown.contains("implemented by PAY-1") && !shown.contains("contrasts"), "{shown}");
    // With both kinds between two issues, each says what it is.
    anna.ok(&["set", "1", "--relates", "needs=3"]);
    assert!(anna.ok(&["show", "1"]).contains("blocked by PAY-3 Todo (needs); implements PAY-2 Todo, PAY-3 Todo"));
    anna.ok(&["set", "1", "--not-blocked-by", "3"]);
    // Finished work holds nobody up, as with any blocker.
    anna.ok(&["set", "1", "--relates", "needs=2"]);
    anna.ok(&["set", "2", "--state", "canceled"]);
    assert!(numbers(&anna, &["--ready"]).contains(&1));
}

#[test]
fn rn_03_names_are_unambiguous_and_old_ones_still_lead_somewhere() {
    let (world, anna) = World::new("sqlite");
    let person = world.joins(&anna, "ben", "");
    project(&anna);
    anna.ok(&["set", "1", "--relates", "implements=2"]);
    for (wrong, why) in [
        (&["relation", "blocks", "--inverse", "waits for"][..], "a meaning of its own"),
        (&["relation", "realises", "--inverse", "Implemented By"], "belongs to the relation implements"),
        (&["relation", "is", "--inverse", "IS"], "both ends have the same name"),
        (&["relation", "a=b"], "without ,"),
        (&["relation", "17"], "without ,"),
        (&["relation", "implements", "--blocks", "--inverse", "implemented by"], "never made anybody wait"),
        (&["relation", "contrasts with", "--inverse", "other"], "the same at both ends"),
        (&["relation", "implements", "--inverse", "done by"], "trk relation \"implemented by\" --rename \"done by\""),
        (&["relation", "implements", "--rename", "implemented by"], "the name of the other end"),
        (&["relation", "links"], "a meaning of its own"),
        (&["set", "1", "--relates", "realises=2"], "implements / implemented by"),
    ] {
        anna.fails(1, wrong, &[why]);
    }
    anna.ok(&["relation", "implements", "--rename", "realises"]);
    // A repetition after a lost reply takes nothing back that came later.
    unread(&anna, &["relation", "contrasts with", "--rename", "differs from"]);
    person.ok(&["relation", "differs from", "--rename", "is unlike"]);
    anna.ok(&["relation", "contrasts with", "--rename", "differs from"]);
    assert!(person.ok(&["relation"]).contains("is unlike"));
    // The end that is named is the one that gets the new name.
    assert_eq!(anna.ok(&["relation", "implemented by", "--rename", "realised by"]), "realises / realised by\n");
    anna.fails(1, &["relation", "realises", "--rename", "implemented by"], &["or was the name of the other end"]);
    assert!(anna.ok(&["show", "2"]).contains("realised by PAY-1"));
    anna.ok(&["set", "4", "--relates", "implements=2"]);
    assert_eq!(numbers(&anna, &["--related", "realises=2"]), [1, 4]);
    // Nobody else gets the earlier name.
    anna.fails(1, &["relation", "covers", "--inverse", "implements"], &["belongs to the relation"]);
    anna.fails(1, &["relation", "realises", "--remove"], &["only a person"]);
    assert!(person.ok(&["relation", "realises", "--remove"]).contains("3 issues had it"));
    assert!(anna.ok(&["show", "2", "--fresh"]).contains("related to PAY-1 Todo, PAY-4 Todo"));
    anna.fails(1, &["set", "3", "--relates", "realises=2"], &["was removed", "--restore"]);
    anna.fails(1, &["relation", "realises", "--inverse", "realised by"], &["was removed"]);
    person.ok(&["relation", "realises", "--restore"]);
    assert!(anna.ok(&["show", "2", "--fresh"]).contains("realised by PAY-1 Todo, PAY-4 Todo"));
}

#[test]
fn rn_04_names_follow_their_edge_through_retry_undo_merge_and_edits() {
    let (_world, anna) = World::new("sqlite");
    project(&anna);
    unread(&anna, &["set", "1", "--relates", "implements=2"]);
    anna.ok(&["set", "1", "--relates", "implements=2"]);
    let relations = |id: &str| relations(&anna, id);
    assert_eq!((relations("1"), relations("2")), (1, 1));
    anna.ok(&["undo", "1"]);
    assert_eq!((relations("1"), json_of(&anna, &["show", "2", "--json", "related"])["related"].clone()), (0, json!([])));
    // The plain edge takes its names along, from either end.
    anna.ok(&["set", "1", "--relates", "implements=2"]);
    anna.ok(&["set", "2", "--not-relates", "1"]);
    assert_eq!((relations("1"), relations("2")), (0, 0));
    anna.ok(&["undo", "2"]);
    assert!(anna.ok(&["show", "1"]).contains("implements PAY-2"));
    anna.ok(&["set", "2", "--not-relates", "1"]);
    // Said at the other end, it is taken back there, and nothing older.
    anna.ok(&["set", "2", "--relates", "1"]);
    anna.ok(&["set", "2", "--relates", "implemented by=1"]);
    anna.ok(&["undo", "2"]);
    assert!(relations("1") == 0 && anna.ok(&["show", "1"]).contains("related to PAY-2"));
    anna.ok(&["set", "2", "--not-relates", "1"]);
    // A duplicate passes on what it is called, and takes it back.
    anna.ok(&["set", "4", "--relates", "implements=2", "--relates", "needed by=3"]);
    anna.ok(&["set", "4", "--duplicate-of", "1"]);
    let original = anna.ok(&["show", "1"]);
    assert!(original.contains("implements PAY-2") && original.contains("blocks PAY-3 Todo (needed by)"), "{original}");
    anna.ok(&["set", "4", "--duplicate-of", "none"]);
    assert_eq!(relations("1"), 0, "{}", anna.ok(&["show", "1"]));
    assert_eq!(relations("4"), 2);
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
}

#[test]
fn rn_04_nobody_loses_what_somebody_else_has_said() {
    let (world, anna) = World::new("server");
    project(&anna);
    let ben = world.joins(&anna, "ben", "codex");
    ben.ok(&["set", "1", "--blocked-by", "3"]);
    anna.ok(&["set", "1", "--relates", "needs=3"]);
    ben.fails(1, &["undo", "1"], &["\"needs\"", "would go too"]);
    assert!(anna.ok(&["show", "1", "--fresh"]).contains("blocked by PAY-3 Todo (needs)"));
    anna.ok(&["undo", "1"]);
    ben.ok(&["undo", "1"]);
    assert!(!ben.ok(&["show", "1"]).contains("blocked by"));

    // Advice is only about one's own name, and one that has been removed protects nothing.
    anna.ok(&["set", "1", "--relates", "implements=2"]);
    ben.ok(&["set", "1", "--relates", "contrasts with=2"]);
    anna.fails(1, &["undo", "1"], &["\"contrasts with\"", "--not-relates \"implements\"=PAY-2"]);
    world.joins(&anna, "carla", "").ok(&["relation", "contrasts with", "--remove"]);
    anna.ok(&["undo", "1"]);
    assert_eq!(relations(&anna, "2"), 0);

    // Two duplicates bring the same blocker, one of them with a name. It stays until both have left.
    anna.ok(&["set", "4", "--blocked-by", "3"]);
    anna.ok(&["set", "4", "--relates", "needs=2"]);
    anna.ok(&["set", "3", "--duplicate-of", "1"]);
    let said = anna.ok(&["set", "2", "--duplicate-of", "1"]);
    assert!(said.contains("needed by PAY-4"), "{said}");
    anna.ok(&["set", "4", "--not-relates", "needs=1"]);
    assert!(anna.ok(&["show", "4"]).contains("PAY-1 Todo"));
    anna.fails(1, &["next", "4"], &["PAY-1"]);
    anna.ok(&["set", "4", "--relates", "needs=1"]);
    // What somebody says about the original itself does not leave with the duplicate.
    anna.ok(&["set", "2", "--duplicate-of", "none"]);
    anna.ok(&["set", "3", "--duplicate-of", "none"]);
    assert!(anna.ok(&["show", "4"]).contains("PAY-1 Todo (needs)"));
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
}

#[test]
fn rn_04_a_name_leaves_with_the_duplicate_that_brought_it() {
    let (_world, anna) = World::new("sqlite");
    project(&anna);
    anna.ok(&["set", "2", "--relates", "implements=4"]);
    anna.ok(&["set", "3", "--relates", "4"]);
    anna.ok(&["set", "3", "--duplicate-of", "1"]);
    anna.ok(&["set", "2", "--duplicate-of", "1"]);
    assert!(anna.ok(&["show", "1"]).contains("implements PAY-4"));
    anna.ok(&["set", "2", "--duplicate-of", "none"]);
    assert!(anna.ok(&["show", "1"]).contains("related to PAY-4"));
    assert_eq!((relations(&anna, "1"), relations(&anna, "2"), relations(&anna, "4")), (0, 1, 1));
}

#[test]
fn rn_04_a_name_without_its_edge_or_its_other_end_is_found_and_repaired() {
    use crate::repair::{field, tamper};
    let (world, anna) = World::new("sqlite");
    project(&anna);
    anna.ok(&["set", "1", "--relates", "implements=2", "--relates", "needs=3"]);
    tamper(&world, "issues/2", field("named", json!([])));
    tamper(&world, "issues/1", field("blocked_by", json!([])));
    anna.fails(1, &["doctor"], &["PAY-1", "\"needs\"", "PAY-2 knows the name", "trk doctor --repair"]);
    anna.ok(&["doctor", "--repair"]);
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    assert!(anna.ok(&["show", "2"]).contains("implemented by PAY-1"));
    assert_eq!((relations(&anna, "1"), relations(&anna, "3")), (1, 0));
}

#[test]
fn rn_05_plans_copies_moves_and_imports_keep_the_names() {
    let (world, anna) = World::new("server");
    project(&anna);
    let plan = json!({"request": "r-1", "issues": [
        {"ref": "api", "title": "API", "related": ["implements=2", "4"]},
        {"ref": "ui", "title": "UI", "related": ["needs=@api"], "description": "x"}]});
    fs::write(anna.folder.join("plan.json"), plan.to_string()).unwrap();
    anna.ok(&["create-many", "plan.json"]);
    assert!(anna.ok(&["show", "5"]).contains("blocks PAY-6 Backlog (needed by)"));
    assert_eq!(json_of(&anna, &["show", "5", "--json", "related"])["related"], json!([2, 4]));
    let wrong = json!({"request": "r-2", "issues": [{"ref": "a", "title": "A", "related": ["covers=2"]}]});
    fs::write(anna.folder.join("plan.json"), wrong.to_string()).unwrap();
    anna.fails(1, &["create-many", "plan.json"], &["covers", "implements / implemented by"]);
    let edits = json!({"request": "r-3", "edits": [{"id": 5, "not_related": ["implements=2"]}, {"id": 1, "related": ["implements=2"]}]});
    fs::write(anna.folder.join("edits.json"), edits.to_string()).unwrap();
    anna.ok(&["set-many", "edits.json"]);
    assert_eq!(numbers(&anna, &["--has", "implements"]), [1]);
    // Removals of all rows come first, so the ends that the rows name do not matter.
    let edits = json!({"request": "r-5", "edits": [{"id": 1, "not_related": [2]}, {"id": 2, "related": ["implements=1"]}]});
    fs::write(anna.folder.join("edits.json"), edits.to_string()).unwrap();
    anna.ok(&["set-many", "edits.json"]);
    assert!(relations(&anna, "1") == 1 && anna.ok(&["show", "1"]).contains("implemented by PAY-2"));
    let edits = json!({"request": "r-6", "edits": [{"id": 1, "related": ["implements=2"]}, {"id": 2, "not_related": [1]}]});
    fs::write(anna.folder.join("edits.json"), edits.to_string()).unwrap();
    anna.ok(&["set-many", "edits.json"]);
    assert!(relations(&anna, "1") == 1 && anna.ok(&["show", "1"]).contains("implements PAY-2"));
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    // Edits turn a named blocker round, in either order.
    let edits = json!({"request": "r-4", "edits": [{"id": 5, "related": ["needs=6"]}, {"id": 6, "not_blocked_by": [5]}]});
    fs::write(anna.folder.join("edits.json"), edits.to_string()).unwrap();
    anna.ok(&["set-many", "edits.json"]);
    assert!(anna.ok(&["show", "5"]).contains("blocked by PAY-6 Backlog (needs)"));
    let copy = anna.ok(&["show", "5", "6", "--as-plan"]);
    fs::write(anna.folder.join("copy.json"), copy).unwrap();
    anna.ok(&["create-many", "copy.json"]);
    assert!(anna.ok(&["show", "7"]).contains("blocked by PAY-8 Backlog (needs)"));
    anna.ok(&["move", "main", "second", "--backend", "sqlite"]);
    assert!(anna.ok(&["show", "2"]).contains("implemented by PAY-1 Todo"));

    let file =
        json!({"issues": [{"number": 1, "title": "One", "state": "Todo", "relations": {"implements": [2]}}, {"number": 2, "title": "Two", "state": "Todo"}]});
    let (_other, ben) = World::new("sqlite");
    drop(world);
    fs::write(ben.folder.join("import.json"), file.to_string()).unwrap();
    let refused = ben.command(&["import", "import.json"]).output().unwrap();
    assert!(String::from_utf8_lossy(&refused.stdout).contains("no relation is called \"implements\""), "{refused:?}");
    ben.ok(&["relation", "implements", "--inverse", "implemented by"]);
    ben.ok(&["import", "import.json"]);
    assert!(ben.ok(&["show", "2"]).contains("implemented by PAY-1"));
}
