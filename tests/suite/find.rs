//! Finding issues, `docs/specs/finding.md`.

use crate::{
    cli::{Desk, World},
    kit::git,
    repair::{field, tamper},
};
use serde_json::{Value, json};
use std::fs;

/// Seven issues around receipts. PAY-6 is done, PAY-7 is an idea.
fn shop(kind: &'static str) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    desk.ok(&["label", "new", "database", "security", "api"]);
    let new = |args: &[&str]| desk.ok(&[&["new"], args].concat());
    new(&["Refund receipt", "--description", "Omits the currency", "--state", "todo", "--label", "api", "--priority", "high"]);
    new(&["Receipt export", "--description", "Currency column", "--state", "todo", "--label", "api,security", "--blocked-by", "1"]);
    new(&["Family", "--state", "todo"]);
    new(&["Part", "--state", "todo", "--parent", "3", "--label", "database", "--link", "docs/export.md"]);
    new(&["Part of part", "--state", "todo", "--parent", "4", "--relates", "1"]);
    new(&["Old currency list", "--state", "todo"]);
    new(&["Currency idea"]);
    desk.ok(&["comment", "3", "Ben asked for a Zürich fixture with CHF amounts"]);
    desk.ok(&["set", "6", "--state", "done"]);
    (world, desk)
}

fn numbers(desk: &Desk, args: &[&str]) -> Vec<u64> {
    let reply = desk.ok(&[&["ls"], args, &["--json", "number"]].concat());
    let mut found: Vec<u64> = serde_json::from_str::<Value>(&reply).unwrap().as_array().unwrap().iter().map(|i| i["number"].as_u64().unwrap()).collect();
    found.sort_unstable();
    found
}

#[test]
fn cl_41_bu_54_one_search_combines_words_and_names_what_it_left_out() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = shop(kind);
        assert_eq!(numbers(&desk, &["currency", "RECEIPT"]), [1, 2], "all words, wherever they stand");
        assert_eq!(numbers(&desk, &["currency receipt"]), [0; 0], "one argument stays one phrase");
        assert_eq!(numbers(&desk, &["omits", "idea", "--any"]), [1, 7]);
        assert_eq!(numbers(&desk, &["currency", "--not", "text=receipt", "--all"]), [6, 7]);
        assert_eq!(desk.ok(&["ls", "old", "currency"]).trim(), "no issue matches. 1 closed: --all");
        assert_eq!(desk.ok(&["ls", "nowhere"]).trim(), "no issue matches");
        // Its own name, its UUID and an exact link find an issue, before those that only mention it.
        desk.ok(&["set", "1", "--description", "See PAY-4"]);
        assert!(desk.ok(&["ls", "pay-4"]).starts_with("PAY-4 "));
        assert_eq!(numbers(&desk, &["docs/export.md"]), [4]);
        let id: Value = serde_json::from_str(&desk.ok(&["show", "5", "--json", "id"])).unwrap();
        assert_eq!(numbers(&desk, &[id["id"].as_str().unwrap()]), [5]);
    }
}

#[test]
fn cl_41_a_wider_search_shows_a_short_passage() {
    let (_world, desk) = shop("sqlite");
    assert_eq!(numbers(&desk, &["zürich"]), [0; 0]);
    let found = desk.ok(&["ls", "zürich", "--in", "comments"]);
    assert_eq!(found, "PAY-3 Todo  Family\n  comments: Ben asked for a Zürich fixture with CHF amounts\n");
    desk.ok(&["comment", "3", &format!("{} needle {}", "ä".repeat(400), "ö".repeat(400))]);
    let found = desk.ok(&["ls", "needle", "--in", "all"]);
    assert!(found.contains("…") && found.contains("needle") && found.len() < 200, "{} {found}", found.len());
    desk.ok(&["set", "1", "--description", "Shows it"]);
    assert_eq!(numbers(&desk, &["omits"]), [0; 0]);
    assert_eq!(numbers(&desk, &["omits", "--in", "history"]), [1], "an earlier text is found too");
    desk.fails(2, &["ls", "x", "--in", "titel"], &["titel"]);
    desk.fails(2, &["ls", "--in", "comments"], &["TEXT"]);
}

#[test]
fn cl_42_relations_are_found_from_either_end() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = shop(kind);
        for (args, expected) in [
            (["--blocked-by", "1"].as_slice(), [2].as_slice()),
            (&["--blocks", "2"], &[1]),
            (&["--related", "5"], &[1]),
            (&["--related", "1"], &[5]),
            (&["--under", "3"], &[4, 5]),
            (&["--parent", "3"], &[4]),
            (&["--has", "blockers"], &[2]),
            (&["--has", "blocks"], &[1]),
            (&["--has", "parent,open-children"], &[4]),
            (&["--no", "parent", "--has", "children"], &[3]),
            (&["--no", "label,priority,parent"], &[3]),
            (&["--label", "api", "--not", "label=security"], &[1]),
            (&["--not", "label=api", "--not", "parent=none"], &[4, 5]),
            (&["--has", "links", "--not", "link=docs/export.md"], &[]),
        ] {
            assert_eq!(numbers(&desk, args), expected, "{args:?}");
        }
        desk.ok(&["set", "1", "--state", "done"]);
        assert_eq!(numbers(&desk, &["--has", "blockers"]), [0; 0], "a finished blocker holds nobody");
        assert_eq!(numbers(&desk, &["--blocked-by", "1"]), [2], "the relation stays");
        assert!(desk.ok(&["ls", "--sort", "parent"]).starts_with("PAY-4 "));
        desk.fails(1, &["ls", "--not", "label=securty"], &["securty", "security"]);
        desk.fails(1, &["ls", "--under", "99"], &["PAY-99"]);
        desk.fails(2, &["ls", "--not", "colour=red"], &["FIELD=VALUE", "milestone"]);
    }
}

#[test]
fn cl_43_a_view_is_the_same_as_its_options() {
    let (_world, desk) = shop("git");
    let config = desk.folder.join(".trk/config.toml");
    let text = fs::read_to_string(&config).unwrap();
    let views = r#"
[views]
api = ["--ready", "--label", "api"]
open-api = ["--label", "api", "--not", "label=security"]
wrong = "--ready"
old = ["--label", "gone"]
urgent = ["--priority", "urgent"]
release = ["--any-label", "api,database", "--not", "label=security", "--milestone", "M1"]
"#;
    fs::write(&config, text + views).unwrap();
    assert_eq!(desk.ok(&["ls", "--view", "api"]), desk.ok(&["ls", "--ready", "--label", "api"]));
    assert_eq!(numbers(&desk, &["--view=open-api"]), [1]);
    desk.fails(2, &["ls", "--view", "apo"], &["apo", "api, old, open-api, release, urgent, wrong"]);
    desk.fails(2, &["ls", "--view", "wrong"], &["must be a list"]);
    desk.fails(1, &["ls", "--view", "old"], &["gone"]);
    // A claim refuses an option that it would otherwise have to ignore.
    desk.fails(2, &["next", "--view", "urgent"], &["--priority"]);
    // The queue of a release: what is listed is what can be claimed.
    desk.ok(&["milestone", "Payments"]);
    desk.fails(1, &["next", "--milestone", "M7"], &["unknown milestone"]);
    assert!(desk.ok(&["next", "--view", "release"]).contains("nothing is ready for this selection"));
    desk.ok(&["set", "2", "--milestone", "Payments", "--not-blocked-by", "1", "--not-label", "security"]);
    assert_eq!(numbers(&desk, &["--ready", "--view", "release"]), [2]);
    let claim = ["next", "--run", "release", "--hours", "1", "--milestone", "payments", "--not", "label=security"];
    assert!(desk.ok(&claim).starts_with("PAY-2 In Progress"));
    // The run keeps its selection when the milestone gets another title, and nobody takes the issue out of it by removing that.
    desk.ok(&["milestone", "M1", "--title", "Refunds"]);
    desk.fails(1, &["milestone", "M1", "--remove", "--issues", "clear"], &["PAY-2 has selected its work by M1"]);
    desk.ok(&["finish", "2", "Exported"]);
    // The words of a text are never taken for a view.
    assert_eq!(desk.ok(&["ls", "--", "--view"]).trim(), "no issue matches");
    assert!(desk.ok(&["next", "--view", "open-api"]).starts_with("PAY-1 In Progress"));
    assert!(git(&desk.folder, &["status", "--short"]).contains(".trk"), "views are shared like any other project file");
}

#[test]
fn cl_44_both_ends_of_a_relation_are_in_one_reply() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = shop(kind);
        desk.ok(&["set", "7", "--duplicate-of", "1"]);
        let shown = desk.ok(&["show", "1"]);
        assert!(shown.contains("blocks PAY-2 Todo") && shown.contains("duplicated by PAY-7 Duplicate"), "{shown}");
        let one: Value = serde_json::from_str(&desk.ok(&["show", "4", "--json", "ancestors,children,blocks"])).unwrap();
        assert_eq!(one, json!({"ancestors": [{"number": 3, "state": "Todo"}], "children": [{"number": 5, "state": "Todo"}], "blocks": []}));
        let many: Value = serde_json::from_str(&desk.ok(&["show", "1", "5", "--json", "number,ancestors,duplicates"])).unwrap();
        assert_eq!(many[1]["ancestors"], json!([{"number": 4, "state": "Todo"}, {"number": 3, "state": "Todo"}]));
        assert_eq!(many[0]["duplicates"], json!([{"number": 7, "state": "Duplicate"}]));
        let list: Value = serde_json::from_str(&desk.ok(&["ls", "refund", "--json", "number,blocks"])).unwrap();
        assert_eq!(list, json!([{"number": 1, "blocks": [{"number": 2, "state": "Todo"}]}]));
        assert_eq!(
            desk.ok(&["ls", "--tree", "--no", "priority", "--not", "label=api"]),
            "PAY-3 Todo  Family\n  PAY-4 Todo  Part\n    PAY-5 Todo  Part of part\n"
        );
        // A child whose parent is not listed still says where it belongs.
        assert_eq!(desk.ok(&["ls", "--tree", "--under", "3", "--not", "label=database"]), "PAY-5 Todo  Part of part (part of PAY-4)\n");
        desk.ok(&["set", "2", "--state", "done"]);
        assert!(!desk.ok(&["show", "1"]).contains("blocks"), "a finished issue waits for nobody");
        desk.fails(2, &["show", "1", "--json", "childs"], &["childs", "ancestors"]);
        desk.fails(2, &["next", "--json", "children"], &["children"]);
    }
}

#[test]
fn cl_44_damage_neither_hides_an_issue_nor_repeats_one() {
    let (world, desk) = shop("sqlite");
    // Two sub-issues that are each other's parent have no beginning.
    tamper(&world, "issues/3", field("parent", json!(4)));
    let tree = desk.ok(&["ls", "--tree", "--fresh", "--state", "todo"]);
    for name in ["PAY-1", "PAY-2", "PAY-3", "PAY-4", "PAY-5"] {
        assert_eq!(tree.lines().filter(|line| line.trim_start().starts_with(name)).count(), 1, "{tree}");
    }
    let above: Value = serde_json::from_str(&desk.ok(&["show", "3", "--json", "ancestors"])).unwrap();
    assert_eq!(above["ancestors"], json!([{"number": 4, "state": "Todo"}]));
    tamper(&world, "issues/5", field("priority", json!("much")));
    let shown = desk.ok(&["show", "1", "--fresh"]);
    assert!(shown.contains("Refund receipt") && shown.contains("who waits for it is unknown") && !shown.contains("blocks"), "{shown}");
}

#[test]
fn is_17_links_are_turned_round_replaced_and_created_for_several_in_one_call() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = World::new(kind);
        for title in ["One", "Two", "Three", "Four"] {
            desk.ok(&["new", title, "--state", "todo"]);
        }
        desk.ok(&["set", "1", "--blocks", "2"]);
        // Both ways of asking name a command that works as it stands.
        desk.fails(1, &["set", "1", "--blocked-by", "2"], &["trk set PAY-1 --blocked-by PAY-2 --not-blocks PAY-2"]);
        desk.fails(1, &["set", "2", "--blocks", "1"], &["trk set PAY-2 --blocks PAY-1 --not-blocked-by PAY-1"]);
        let turned = desk.ok(&["set", "PAY-2", "--blocks", "PAY-1", "--not-blocked-by", "PAY-1"]);
        assert!(!turned.contains("blocked by"), "{turned}");
        assert!(desk.ok(&["show", "1"]).contains("blocked by PAY-2 Todo"));
        desk.ok(&["set", "1", "--not-blocked-by", "2", "--relates", "2"]);
        let two: Value = serde_json::from_str(&desk.ok(&["show", "2", "--json", "blocks,related"])).unwrap();
        assert_eq!(two, json!({"blocks": [], "related": [1]}));

        desk.ok(&["set", "3", "--parent", "1"]);
        desk.ok(&["next", "4"]);
        let made = desk.ok(&["new", "Family", "--children", "3,4"]);
        assert!(made.contains("PAY-5 Backlog") && made.contains("sub-issues PAY-3, PAY-4") && made.contains("PAY-3 was part of PAY-1 until now"), "{made}");
        let five: Value = serde_json::from_str(&desk.ok(&["show", "5", "--json", "children"])).unwrap();
        assert_eq!(five["children"], json!([{"number": 3, "state": "Todo"}, {"number": 4, "state": "In Progress"}]));
        // A title is answered with the issues it can mean, and nothing is chosen.
        desk.fails(2, &["set", "2", "--blocks", "t"], &["not an issue number"]);
        desk.fails(2, &["set", "2", "--blocks", "thre"], &["Titles with it: PAY-3 Three"]);
        // All or none, also for a loop of parents.
        desk.fails(1, &["new", "Wrong", "--children", "1,99"], &["PAY-99"]);
        desk.fails(1, &["new", "Loop", "--children", "5", "--parent", "3"], &["PAY-"]);
        desk.fails(1, &["new", "Both", "--children", "2", "--blocked-by", "2"], &["parent and sub-issue"]);
        assert!(desk.ok(&["ls", "--all", "--count"]).starts_with("5:"));
        assert!(desk.ok(&["doctor"]).starts_with("no problems in 5 issues"));
    }
}

#[test]
fn is_17_opposite_links_from_stale_copies_cannot_both_be_stored() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        for title in ["One", "Two", "Three"] {
            anna.ok(&["new", title, "--state", "todo"]);
        }
        let ben = world.joins(&anna, "ben", "");
        ben.ok(&["ls"]);
        anna.ok(&["set", "1", "--blocks", "2"]);
        // Ben's copy does not know the link yet.
        ben.fails(1, &["set", "2", "--blocks", "1"], &["PAY-2 → PAY-1 → PAY-2", "--not-blocked-by PAY-1"]);
        anna.ok(&["set", "3", "--blocks", "2"]);

        // A blocker that comes back holds the issue up again, with or without the other one.
        for (issue, state, waits) in [("1", "done", true), ("3", "done", false), ("1", "todo", true), ("3", "todo", true), ("1", "canceled", true)] {
            anna.ok(&["set", issue, "--state", state]);
            assert_eq!(!ben.ok(&["ls", "--ready", "--fresh", "--json", "number"]).contains(":2}"), waits, "{kind}: PAY-{issue} {state}");
        }
        let two: Value = serde_json::from_str(&ben.ok(&["show", "2", "--fresh", "--json", "blocked_by,history"])).unwrap();
        assert_eq!(two["blocked_by"], json!([1, 3]), "closing and reopening keep the links");
        let one: Value = serde_json::from_str(&ben.ok(&["show", "1", "--json", "history"])).unwrap();
        let states = one["history"].as_array().unwrap().iter().filter(|e| e["field"] == "state").count();
        let links = two["history"].as_array().unwrap().iter().filter(|e| e["field"] == "blocked_by").count();
        assert_eq!((states, links), (3, 2), "{one} {two}");
    }
}

#[test]
fn cl_45_bu_70_steps_follow_every_prerequisite_and_name_a_start() {
    for kind in ["git", "sqlite"] {
        let (world, desk) = World::new(kind);
        for (title, priority) in
            [("Base", "low"), ("Middle", "high"), ("Top", "high"), ("Free", "high"), ("Hidden", "none"), ("Family", "low"), ("Child", "low")]
        {
            desk.ok(&["new", title, "--state", "todo", "--priority", priority]);
        }
        desk.ok(&["set", "5", "--state", "backlog"]);
        desk.ok(&["set", "2", "--blocked-by", "1"]);
        desk.ok(&["set", "3", "--blocked-by", "2,5"]);
        desk.ok(&["set", "7", "--parent", "6"]);
        desk.ok(&["new", "Behind", "--blocked-by", "4", "--state", "todo", "--priority", "high"]);
        desk.ok(&["new", "Another", "--state", "todo", "--priority", "high"]);
        assert_eq!(
            desk.ok(&["ls", "--steps"]),
            "step 1\nPAY-4 Todo High  Free\nPAY-9 Todo High  Another\nPAY-1 Todo Low  Base\nPAY-7 Todo Low  Child\n\
             step 2\nPAY-2 Todo High  Middle (after PAY-1)\nPAY-8 Todo High  Behind (after PAY-4)\nPAY-6 Todo Low  Family (after PAY-7)\n\
             step 3\nPAY-3 Todo High  Top (after PAY-2, PAY-5 Backlog, not listed)\n\
             start with PAY-4: high, 1 wait for it\n"
        );
        // The same for a program, with the chosen fields only.
        let order: serde_json::Value = serde_json::from_str(&desk.ok(&["ls", "--steps", "--json", "name"])).unwrap();
        assert_eq!((&order["start"], &order["next"]), (&json!("PAY-4"), &json!("PAY-4")));
        let row = |i: usize| &order["issues"][i];
        assert_eq!((row(0), order["issues"].as_array().unwrap().len()), (&json!({"name": "PAY-4", "step": 1, "after": []}), 8));
        let after = json!([{"name": "PAY-2", "state": "Todo"}, {"name": "PAY-5", "state": "Backlog"}]);
        assert_eq!(row(7), &json!({"name": "PAY-3", "step": 3, "after": after}));
        assert_eq!(desk.ok(&["ls", "Nothing", "--steps", "--json", "name"]), "{\"issues\":[],\"next\":\"PAY-4\",\"start\":null}\n");
        desk.fails(2, &["ls", "--steps", "--json", "name", "--limit", "2"], &["8 issues match"]);
        // One call instead of reading every issue and asking for the effect of each candidate (BU-70).
        let numbers = ["1", "2", "3", "4", "6", "7", "8", "9"];
        let one_by_one: usize = numbers.iter().map(|n| desk.ok(&["show", n]).len() + "trk show 1".len()).sum();
        assert!(desk.ok(&["ls", "--steps"]).len() * 5 < one_by_one * 4, "{one_by_one}");
        // Followed issues are a selection like any other, and what they wait for elsewhere is named.
        desk.ok(&["follow", "3", "2"]);
        assert_eq!(
            desk.ok(&["ls", "--steps", "--followed"]),
            "step 2\nPAY-2 Todo High  Middle (after PAY-1 Todo, not listed)\nstep 3\nPAY-3 Todo High  Top (after PAY-2, PAY-5 Backlog, not listed)\n\
             none of them can be claimed now\n"
        );
        // Age decides for trk next, and the number of those that wait for this list.
        desk.ok(&["set", "8", "--not-blocked-by", "4", "--blocked-by", "9"]);
        let out = desk.ok(&["ls", "--steps", "--limit", "2"]);
        assert!(out.ends_with("(2 of 8, all: add --limit 8)\nstart with PAY-9: high, 1 wait for it. trk next would take PAY-4\n"), "{out}");
        assert!(desk.ok(&["next"]).starts_with("PAY-4 "));
        assert!(desk.ok(&["ls", "--steps", "--state", "in-progress"]).ends_with("none of them can be claimed now\n"));
        if kind == "git" {
            tamper(&world, "issues/1", field("blocked_by", json!([2])));
            let out = desk.ok(&["ls", "--steps", "--fresh"]);
            assert!(out.contains("wait for each other, see trk doctor\nPAY-2 ") && out.matches("PAY-1 Todo").count() == 1, "{out}");
        }
    }
}

#[test]
fn cl_46_suggestions_have_a_reason_and_a_command_that_works() {
    let (_world, desk) = World::new("sqlite");
    let note = |text: &'static str| ["--state", "todo", "--description", text];
    for (title, text) in [
        ("Tax", "See docs/tax.md and docs/all.md"),
        ("Print", "Change docs/tax.md, docs/all.md. LB-42"),
        ("Export", "docs/all.md for LB-42"),
        ("Held", "docs/tax.md, docs/all.md"),
        ("Taken", "docs/tax.md, docs/all.md"),
        ("Common", "docs/all.md"),
    ] {
        desk.ok(&[&["new", title][..], &note(text)].concat());
    }
    desk.ok(&["set", "4", "--blocked-by", "6"]);
    desk.ok(&["next", "5"]);
    let out = desk.ok(&["ls", "--state", "todo", "--together"]);
    assert_eq!(
        out,
        "all name docs/tax.md: trk batch \"title\" 1 2\n  PAY-1 Todo  Tax\n  PAY-2 Todo  Print\n\
         all name LB-42: trk batch \"title\" 2 3\n  PAY-2 Todo  Print\n  PAY-3 Todo  Export\n\
         PAY-4 waits for PAY-6: trk batch \"title\" 4 6\n  PAY-4 Todo  Held\n  PAY-6 Todo  Common\n"
    );
    // An earlier run counts too, and the reason says so.
    desk.ok(&["next", "1", "--run", "manual"]);
    desk.ok(&["record", "1", "--run", "manual", "--facts", r#"{"changes":{"since":"1","renamed":[["src/old.rs","src/tax.rs"]]}}"#]);
    desk.ok(&["release", "1", "--run", "manual"]);
    desk.ok(&["set", "3", "--description", "docs/all.md for LB-42, src/old.rs"]);
    let found = desk.ok(&["ls", "--state", "todo", "--together"]);
    assert!(found.contains("all name src/old.rs (changed by PAY-1): trk batch \"title\" 1 3\n"), "{found}");
    // Three of the six match, but six name it.
    assert!(!desk.ok(&["ls", "print", "tax", "held", "--any", "--together"]).contains("all.md"));
    desk.ok(&["batch", "Printing", "2", "3"]);
    let rest = desk.ok(&["ls", "--together"]);
    assert!(rest.starts_with("PAY-4 waits for PAY-6: ") && rest.matches("trk batch").count() == 1, "{rest}");
    assert!(desk.ok(&["ls", "--together", "--state", "in-progress"]).starts_with("no two of these"));
}

#[test]
fn cl_48_mentions_are_found_from_both_ends_and_store_nothing() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = World::new(kind);
        for title in ["First", "Second", "Third", "Fourth"] {
            desk.ok(&["new", title]);
        }
        let fields = |id: &str| -> Value { serde_json::from_str(&desk.ok(&["show", id, "--json", "mentions,mentioned_by,history"])).unwrap() };
        let quiet = fields("2")["history"].clone();
        desk.ok(&["set", "1", "--description", "After PAY-2 and pay-2, unlike `PAY-3`, WEB-4 or PAY-1. See PAY-99", "--criterion", "Agrees with PAY-4"]);
        desk.ok(&["comment", "3", "PAY-2 has this too"]);
        let numbers = |list: &Value| list.as_array().unwrap().iter().map(|row| (row["number"].as_u64().unwrap(), row["state"].clone())).collect::<Vec<_>>();
        let backlog = json!("Backlog");
        assert_eq!(numbers(&fields("1")["mentions"]), [(2, backlog.clone()), (4, backlog.clone()), (99, Value::Null)]);
        assert_eq!(numbers(&fields("2")["mentioned_by"]), [(1, backlog.clone()), (3, backlog.clone())]);
        assert_eq!(fields("2")["history"], quiet);
        // A relation says it already, from either end, and a mention ends with the words.
        desk.ok(&["set", "2", "--parent", "3"]);
        desk.ok(&["set", "1", "--description", "Alone"]);
        assert_eq!((numbers(&fields("2")["mentioned_by"]), numbers(&fields("1")["mentions"])), (vec![], vec![(4, backlog)]));
    }
}

#[test]
fn is_18_references_have_titles_and_can_be_replaced_and_removed() {
    let (_world, desk) = World::new("sqlite");
    let links = |id: &str| -> Value { serde_json::from_str::<Value>(&desk.ok(&["show", id, "--json", "links"])).unwrap()["links"].clone() };
    desk.ok(&["new", "Totals", "--state", "todo", "--link", "[Design](docs/a b.md#totals)", "--link", "JIRA-7", "--link", "docs/old.md@1f3c9d2"]);
    assert_eq!(links("1")[0], json!({"kind": "other", "url": "docs/a b.md#totals", "title": "Design"}));
    assert!(desk.ok(&["show", "1"]).contains("other [Design](docs/a b.md#totals)\nother JIRA-7\n"));
    assert_eq!(numbers(&desk, &["--link", "docs/a b.md#totals"]), [1]);
    // Renamed, not doubled. Without a title the known one stays.
    desk.ok(&["set", "1", "--link", "[Plan](JIRA-7)", "--link", "docs/a b.md#totals"]);
    assert_eq!((links("1").as_array().unwrap().len(), &links("1")[1]["title"], &links("1")[0]["title"]), (3, &json!("Plan"), &json!("Design")));
    let doctor = desk.ok(&["doctor"]);
    assert!(doctor.contains("PAY-1 refers to docs/a b.md, which") && doctor.contains("--not-link \"docs/a b.md#totals\""), "{doctor}");
    // A fixed version is looked for in this clone, so one that is there is no finding, whatever the file has become.
    fs::write(desk.folder.join("code.txt"), "Totals").unwrap();
    git(&desk.folder, &["init", "--quiet"]);
    git(&desk.folder, &["add", "code.txt"]);
    git(&desk.folder, &["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "commit", "--quiet", "-m", "x"]);
    let fixed = format!("code.txt@{}", git(&desk.folder, &["rev-parse", "HEAD"]));
    desk.ok(&["new", "Fixed", "--link", &fixed]);
    let doctor = desk.ok(&["doctor"]);
    assert!(doctor.contains("PAY-1 refers to docs/old.md@1f3c9d2, but this clone has no such file at that revision") && !doctor.contains("PAY-2"), "{doctor}");
    desk.ok(&["set", "1", "--not-link", "Design", "--link", "[Design](code.txt)"]);
    let said = desk.ok(&["set", "1", "--not-link", "JIRA-7", "--not-link", "JIRA-8"]);
    assert!(said.contains("PAY-1 had no link JIRA-8") && !said.contains("JIRA-7"), "{said}");
    assert_eq!(links("1").as_array().unwrap().iter().map(|l| l["url"].clone()).collect::<Vec<_>>(), ["docs/old.md@1f3c9d2", "code.txt"]);
    for wrong in ["", "[](x)", "[Design]()"] {
        desk.fails(2, &["set", "1", "--link", wrong], &["reference"]);
    }
    // In a plan and a joint change too.
    let write = |name: &str, value: Value| fs::write(desk.folder.join(name), value.to_string()).unwrap();
    write("plan.json", json!({"request": "a", "issues": [{"ref": "x", "title": "Print", "links": ["[Totals](docs/totals.md)", "https://example.invalid/a"]}]}));
    desk.ok(&["create-many", "plan.json"]);
    assert_eq!(links("3")[0]["title"], "Totals");
    write("edits.json", json!({"request": "b", "edits": [{"id": 3, "remove_links": ["Totals"], "add_links": ["[Sum](docs/sum.md)"]}]}));
    desk.ok(&["set-many", "edits.json"]);
    assert_eq!(links("3").as_array().unwrap().iter().map(|l| l["url"].clone()).collect::<Vec<_>>(), ["https://example.invalid/a", "docs/sum.md"]);
}

#[test]
fn cl_47_a_file_finds_the_issues_whose_runs_have_changed_it() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Rename", "Edit", "Only mentions src/tax.rs"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    for (id, changes) in [("1", json!({"since": "a", "renamed": [["src/old.rs", "src/tax.rs"]]})), ("2", json!({"since": "b", "edited": ["src/tax.rs"]}))] {
        desk.ok(&["next", id, "--run", id]);
        desk.ok(&["record", id, "--run", id, "--facts", &json!({"changes": changes}).to_string()]);
        desk.ok(&["finish", id, "Tested"]);
    }
    desk.ok(&["set", "1", "--state", "done"]);
    let find = |path: &str| desk.ok(&["ls", path, "--in", "files", "--all", "--json", "number"]);
    assert_eq!(serde_json::from_str::<Value>(&find("src/tax.rs")).unwrap(), json!([{"number": 2}, {"number": 1}]));
    assert_eq!(serde_json::from_str::<Value>(&find("old.rs")).unwrap(), json!([{"number": 1}]));
}

#[test]
fn is_18_said_and_observed_changes_stay_apart() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Totals", "--state", "todo", "--link", "src/plan.rs"]);
    desk.ok(&["next", "1", "--run", "manual"]);
    desk.ok(&["record", "1", "--run", "manual", "--facts", r#"{"changes":{"since":"1","edited":["src/seen.rs","src/both.rs"]}}"#]);
    desk.ok(&["set", "1", "--changed", "./src/said.rs,src/both.rs"]);
    let find = |path: &str| desk.ok(&["ls", path, "--in", "files"]);
    assert!(find("said.rs").contains("files: src/said.rs (says anna"), "{}", find("said.rs"));
    assert!(find("seen.rs").ends_with("files: src/seen.rs\n") && find("both.rs").ends_with("files: src/both.rs\n"));
    assert!(find("plan.rs").starts_with("no issue matches"));
    assert!(desk.ok(&["show", "1"]).contains("changed src/said.rs, src/both.rs\n"));
    desk.ok(&["set", "1", "--not-link", "src/said.rs", "--not-link", "src/both.rs"]);
    assert!(find("said.rs").starts_with("no issue matches") && find("both.rs").contains("both.rs"));
    for wrong in ["/etc/x", "../x", ""] {
        desk.fails(2, &["set", "1", "--changed", wrong], &["--changed"]);
    }
}

#[test]
fn is_18_a_comment_becomes_an_issue_with_its_origin() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Totals"]);
    desk.fails(2, &["new", "Round", "--from-comment", "1"], &["PAY-1 has no comments"]);
    desk.ok(&["comment", "1", "Rounding is wrong\nfor CHF"]);
    desk.ok(&["new", "Round", "--from-comment", "1"]);
    let issue = |id: &str| -> Value { serde_json::from_str(&desk.ok(&["show", id, "--json", "description,related,parent"])).unwrap() };
    let text = issue("2")["description"].as_str().unwrap().to_owned();
    assert!(text.starts_with("> Rounding is wrong\n> for CHF\n") && text.contains("\n\nFrom PAY-1/C1 by anna"), "{text}");
    assert_eq!(issue("2")["related"], json!([1]));
    desk.ok(&["comment", "1", "Second"]);
    desk.fails(2, &["new", "Which", "--from-comment", "1"], &["2 comments", "--from-comment PAY-1/C2"]);
    desk.ok(&["new", "Child", "--from-comment", "1/2", "--parent", "1", "--description", "Mine"]);
    assert!(issue("3")["description"].as_str().unwrap().starts_with("Mine\n\n> Second\n"));
    assert_eq!((&issue("3")["related"], &issue("3")["parent"]), (&json!([]), &json!(1)));
}

/// Two readers of the same comment must not file its point twice.
#[test]
fn cl_72_one_comment_becomes_one_issue() {
    for kind in ["git", "server"] {
        let (world, desk) = World::new(kind);
        let other = world.joins(&desk, "ben", "codex");
        desk.ok(&["new", "Totals"]);
        desk.ok(&["comment", "1", "Rounding is wrong"]);
        desk.ok(&["comment", "1", "So is the sum"]);
        other.ok(&["show", "1"]);
        desk.ok(&["new", "Round", "--from-comment", "1/C1"]);
        // From an outdated copy, with other words, and by somebody else.
        other.fails(1, &["new", "Rounding of CHF", "--from-comment", "1/C1"], &["PAY-2 (Backlog) was already made from PAY-1/C1", "--relates PAY-1"]);
        assert!(!other.ok(&["ls", "--all"]).contains("Rounding of CHF"));
        assert!(other.ok(&["show", "1/C1"]).ends_with("  became PAY-2\n"));
        // The way back holds whatever happens to the texts, and another comment is free.
        desk.ok(&["set", "2", "--title", "Half up", "--description", "New"]);
        assert_eq!(desk.ok(&["show", "1", "--json", "became"]), "{\"became\":{\"C1\":\"PAY-2\"}}\n");
        other.ok(&["new", "Sum", "--from-comment", "1/C2"]);
        // A duplicate still stands for it. What was given up does not.
        desk.ok(&["new", "The same"]);
        desk.ok(&["set", "2", "--duplicate-of", "4"]);
        other.fails(1, &["new", "Round again", "--from-comment", "1/C1"], &["PAY-2 (Duplicate) was already made"]);
        desk.ok(&["set", "2", "--duplicate-of", "none", "--state", "canceled"]);
        other.ok(&["new", "Round again", "--from-comment", "1/C1"]);
    }
}

#[test]
fn cl_73_a_reaction_counts_once_for_each_person_and_decides_nothing() {
    let (world, desk) = World::new("server");
    let ben = world.joins(&desk, "ben", "codex");
    desk.ok(&["new", "Totals", "--state", "todo", "--criterion", "Right"]);
    desk.ok(&["comment", "1", "Half up?", "--open"]);
    let bare = desk.ok(&["show", "1"]);
    assert_eq!(desk.ok(&["comment", "1/C1", "--react", "👍"]), "PAY-1/C1 👍 anna (claude)\n");
    ben.ok(&["comment", "1/C1", "--react", "👍"]);
    // Again, with the mark for colour, and by both on the issue itself.
    ben.ok(&["comment", "1/C1", "--react", "👍\u{fe0f}"]);
    ben.ok(&["comment", "1", "--react", "🎉"]);
    let all: Value = serde_json::from_str(&desk.ok(&["show", "1", "--fresh", "--json", "reactions,state,criteria"])).unwrap();
    let names = |place: &str, sign: &str| all["reactions"][place][sign].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!((names("C1", "👍").len(), names("issue", "🎉").len()), (2, 1), "{all}");
    assert_eq!((&all["state"], &all["criteria"][0]["done"]), (&json!("Todo"), &json!(false)));
    assert!(desk.ok(&["show", "1"]).contains("reactions 🎉 ben (codex)\n") && desk.ok(&["show", "1/C1"]).contains("  👍 anna (claude), ben (codex)\n"));
    // Only one's own can be taken back, and it stays in the history.
    assert_eq!(desk.ok(&["comment", "1/C1", "--unreact", "👍"]), "PAY-1/C1 👍 ben (codex)\n");
    desk.ok(&["comment", "1/C1", "--unreact", "👍"]);
    ben.ok(&["comment", "1", "--unreact", "🎉"]);
    ben.ok(&["comment", "1/C1", "--unreact", "👍"]);
    assert_eq!(desk.ok(&["show", "1", "--fresh"]), bare, "without reactions nothing is added to what an agent reads");
    assert_eq!(desk.ok(&["show", "1", "--history"]).matches(": reaction ").count(), 6);
    desk.fails(1, &["comment", "1", "--react", "ok"], &["is no reaction", "--react 👍"]);
    desk.fails(1, &["comment", "1/C9", "--react", "👍"], &["no comment C9"]);
}

#[test]
fn cl_51_bu_68_similar_work_is_named_with_its_reason_and_left_alone() {
    let (_world, desk) = World::new("sqlite");
    for title in [
        "Write invoices as PDF files",
        "Show the tax of each country",
        "Show the total of each invoice",
        "Import customers from a file",
        "Rename the settings page",
    ] {
        let out = desk.ok(&["new", title]);
        assert!(!out.contains("similar"), "{out}");
    }
    desk.ok(&["set", "1", "--state", "canceled"]);
    let out = desk.ok(&["ls", "--like", "Writing the invoice into a PDF"]);
    assert!(out.starts_with("PAY-1 Canceled  Write invoices as PDF files  (") && out.lines().next().unwrap().contains("pdf"), "{out}");
    assert!(!out.contains("PAY-4") && !out.contains("PAY-5"), "{out}");
    assert!(!desk.ok(&["ls", "--like", "Writing the invoice into a PDF", "--state", "backlog"]).contains("PAY-1"));
    assert_eq!(desk.ok(&["ls", "--like", "Something else entirely"]), "no issue shares its rare words\n");
    // Said once where the duplicate comes into being, and nothing is closed or connected by itself.
    let out = desk.ok(&["new", "Write the invoices as a PDF file"]);
    let line = out.lines().last().unwrap();
    assert_eq!(line, "similar: PAY-1 Canceled  Write invoices as PDF files. If it is the same: trk set 6 --duplicate-of 1");
    assert!(line.len() < 200);
    let row: Value = serde_json::from_str(&desk.ok(&["show", "6", "--json", "state,related,duplicate_of"])).unwrap();
    assert_eq!(row, json!({"state": "Backlog", "related": [], "duplicate_of": null}));
    assert!(desk.ok(&["ls", "--like", "6"]).starts_with("PAY-1 "));
    let rows: Value = serde_json::from_str(&desk.ok(&["ls", "--like", "6", "--json", "number"])).unwrap();
    assert_eq!(rows[0]["number"], 1);
}

#[test]
fn cl_46_two_issues_in_a_row_fit_into_one_session() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "First", "--state", "todo"]);
    desk.ok(&["new", "Second", "--state", "todo", "--blocked-by", "1"]);
    desk.ok(&["new", "Elsewhere", "--state", "backlog"]);
    desk.ok(&["new", "Third", "--state", "todo", "--blocked-by", "2,3"]);
    let out = desk.ok(&["ls", "--state", "todo", "--together"]);
    assert_eq!(out, "PAY-2 waits for PAY-1: trk batch \"title\" 1 2\n  PAY-1 Todo  First\n  PAY-2 Todo  Second\n");
    // Without the foreign one the three are one chain, and no pair of them is suggested as well.
    desk.ok(&["set", "4", "--not-blocked-by", "3"]);
    let out = desk.ok(&["ls", "--state", "todo", "--together"]);
    assert_eq!(
        out,
        "PAY-2 waits for PAY-1, PAY-4 waits for PAY-2: trk batch \"title\" 1 2 4\n  PAY-1 Todo  First\n  PAY-2 Todo  Second\n  PAY-4 Todo  Third\n"
    );
}

/// Found on 2026-12-30: a plan ordered two parents, and the parts of the second were free all the same.
#[test]
fn cl_45_parts_that_do_not_share_the_wait_of_their_parent_are_named() {
    let (_world, desk) = World::new("sqlite");
    let row = |name: &str, more: serde_json::Value| {
        let mut row = serde_json::json!({"ref": name, "title": name, "state": "Todo"});
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        row
    };
    let plan = serde_json::json!({"request": "two", "issues": [
        row("first", serde_json::json!({})),
        row("a", serde_json::json!({"parent": "@first"})),
        row("second", serde_json::json!({"blocked_by": ["@first"]})),
        row("b", serde_json::json!({"parent": "@second"})),
        row("c", serde_json::json!({"parent": "@second", "blocked_by": ["@b"]})),
    ]});
    std::fs::write(desk.folder.join("plan.json"), plan.to_string()).unwrap();
    let said = "PAY-3 waits for PAY-1, but its part PAY-4 does not: trk set 4 --blocked-by 1\n";
    let reply = desk.ok(&["create-many", "plan.json"]);
    assert!(reply.ends_with(said), "{reply}");
    assert!(desk.ok(&["ls", "--steps"]).contains(said));
    desk.ok(&["set", "4", "--blocked-by", "1"]);
    assert!(!desk.ok(&["ls", "--steps"]).contains("but its part"));
}

/// In a comparison with real agents each of these gaps cost a further call in both runs (2026-12-30).
#[test]
fn cl_60_a_claim_a_list_and_an_empty_queue_name_what_waits_for_what() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Number is missing", "--state", "todo"]);
    anna.ok(&["new", "Needs the number", "--state", "todo", "--blocked-by", "1"]);
    anna.ok(&["new", "Elsewhere", "--state", "todo"]);
    ben.ok(&["next", "3"]);
    assert!(anna.ok(&["next"]).contains("\nblocks PAY-2 Todo\n"));
    assert_eq!(anna.ok(&["ls", "--state", "todo"]), "PAY-2 Todo  Needs the number (waits for PAY-1)\n");
    anna.ok(&["stuck", "1", "Which number?"]);
    let empty = "nothing is ready: 1 in Todo but blocked, assigned to others or only a parent (PAY-2 waits for PAY-1), 1 being worked on (PAY-3 ben), 1 waiting for a person (trk ls --waiting)";
    assert_eq!(anna.ok(&["next"]).trim(), empty);
    ben.ok(&["set", "1", "--state", "done"]);
    assert!(!anna.ok(&["ls", "--fresh"]).contains("waits for"));
}

/// What a display needs: the session's own issues after each step, and how far each is, whatever the states are called.
#[test]
fn ct_01_a_session_sees_what_it_claimed_and_what_became_of_it() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Finish", "Ask", "Give back", "Left", "Part a", "Part b"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    desk.ok(&["batch", "Both", "5", "6", "--state", "todo"]);
    let of = |session: &str, args: &[&str]| {
        let output = desk.command(args).env("TRK_SESSION", session).output().unwrap();
        assert!(output.status.success(), "{args:?} {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let stages = |session: &str| -> Vec<(u64, String)> {
        let rows: Value = serde_json::from_str(&of(session, &["ls", "--session", "--offline", "--json", "number,stage"])).unwrap();
        let mut found: Vec<_> = rows.as_array().unwrap().iter().map(|i| (i["number"].as_u64().unwrap(), i["stage"].as_str().unwrap().to_owned())).collect();
        found.sort();
        found
    };
    let is = |wanted: &[(u64, &str)]| wanted.iter().map(|(n, stage)| (*n, (*stage).to_owned())).collect::<Vec<_>>();
    assert_eq!(stages("one"), is(&[]));
    for id in ["1", "2", "3", "7"] {
        of("one", &["next", id]);
    }
    of("two", &["next", "4"]);
    assert_eq!(stages("one"), is(&[(1, "working"), (2, "working"), (3, "working"), (5, "open"), (6, "open"), (7, "working")]));
    assert_eq!(stages("two"), is(&[(4, "working")]));
    of("one", &["finish", "1", "done"]);
    of("one", &["stuck", "2", "Which currency?"]);
    of("one", &["release", "3"]);
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    person.ok(&["set", "1", "--state", "done"]);
    assert_eq!(stages("one"), is(&[(1, "finished"), (2, "asked"), (5, "open"), (6, "open"), (7, "working")]));
    assert_eq!(stages("three"), is(&[]));
    let output =
        desk.command(&["ls", "--session"]).env_remove("TRK_SESSION").env_remove("CLAUDE_CODE_SESSION_ID").env_remove("CODEX_THREAD_ID").output().unwrap();
    assert!(String::from_utf8_lossy(&output.stderr).contains("needs the ID of an agent session"), "{output:?}");
}

/// The tokens of none of our 192 runs were known, because only a program that starts agents reported them (2027-01-01).
#[test]
fn bu_80_a_handover_takes_the_tokens_of_its_session_along() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Early", "Alone", "Shared", "Also shared", "Given back"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    let of = |session: &str, args: &[&str]| {
        let output = desk.command(args).env("TRK_SESSION", session).output().unwrap();
        assert!(output.status.success(), "{args:?} {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let spent =
        |session: &str, [input, cached, output]: [&str; 3]| assert_eq!(of(session, &["spent", "--input", input, "--cached", cached, "--output", output]), "");
    let tokens = |id: &str| {
        let issue: Value = serde_json::from_str(&desk.ok(&["show", id, "--json", "runs"])).unwrap();
        issue["runs"].as_array().unwrap().last().unwrap()["tokens"].clone()
    };
    of("one", &["next", "1"]);
    // What came before the claim of issue 2 is not its cost, and the beginning of issue 1 is not known.
    spent("one", ["900", "900", "900"]);
    of("one", &["finish", "1", "done"]);
    of("one", &["next", "2"]);
    spent("one", ["10", "2000", "5"]);
    spent("two", ["7", "7", "7"]);
    spent("one", ["1", "3000", "6"]);
    assert_eq!(tokens("2"), Value::Null, "only the end of a claim publishes them");
    of("one", &["finish", "2", "done", "--next"]);
    of("one", &["next", "4"]);
    spent("one", ["101", "50", "0"]);
    of("one", &["finish", "3", "done"]);
    of("one", &["finish", "4", "done"]);
    assert_eq!(tokens("1"), Value::Null);
    assert_eq!(tokens("2"), serde_json::json!({"input": 11, "cached": 5000, "output": 11}));
    let (first, second) = (tokens("3"), tokens("4"));
    assert_eq!(first["input"].as_u64().unwrap() + second["input"].as_u64().unwrap(), 101);
    assert_eq!((&first["cached"], &second["cached"]), (&serde_json::json!(25), &serde_json::json!(25)));
    of("one", &["next", "5"]);
    spent("one", ["3", "0", "0"]);
    of("one", &["release", "5"]);
    assert_eq!(tokens("5")["input"], 3);
    assert!(desk.ok(&["stats"]).contains("115 input, 5k cached input, 11 output"), "{}", desk.ok(&["stats"]));
}

/// About a quarter of the tokens of TRK-271 was missing, because the run handed over before it went on taking its share (2027-01-01).
#[test]
fn bu_80_a_run_that_has_ended_takes_no_share_of_the_tokens() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Handed over", "Claimed with it", "Released", "Stuck", "Taken away", "Last"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    let run = |desk: &Desk, args: &[&str]| {
        let output = desk.command(args).env("TRK_SESSION", "one").output().unwrap();
        assert!(output.status.success(), "{args:?} {output:?}");
    };
    let spent = |input: &str| run(&desk, &["spent", "--input", input, "--cached", "0", "--output", "0"]);
    let input = |id: &str| {
        let issue: Value = serde_json::from_str(&desk.ok(&["show", id, "--json", "runs"])).unwrap();
        issue["runs"][0]["tokens"]["input"].clone()
    };
    spent("1");
    run(&desk, &["next", "1"]);
    spent("10");
    run(&desk, &["finish", "1", "done", "--next"]);
    spent("100");
    run(&desk, &["finish", "2", "done"]);
    assert_eq!((input("1"), input("2")), (10.into(), 100.into()));
    run(&desk, &["next", "3", "4", "5", "6"]);
    run(&desk, &["release", "3"]);
    run(&desk, &["stuck", "4", "Which currency?"]);
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["release", "5"]);
    spent("1000");
    run(&desk, &["finish", "6", "done"]);
    assert_eq!(input("6"), 1000);
}

/// A script of ours for the same purpose ran in the project itself (2026-12-31).
#[test]
fn tr_17_practice_needs_a_new_folder_outside_of_every_project() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "Real", "--state", "todo"]);
    desk.fails(1, &["init", "--practice", "inside"], &["is a project", "outside"]);
    assert!(!desk.folder.join("inside").exists());
    let outside = world.root.0.join("it's here");
    let reply = desk.ok(&["init", "--practice", outside.to_str().unwrap()]);
    assert!(reply.len() <= 700 && reply.contains(r"it'\''s here"), "{} {reply}", reply.len());
    desk.fails(1, &["init", "--practice", outside.to_str().unwrap()], &["exists", "Nothing was changed"]);
    desk.fails(2, &["init", "--practice", "x", "--key", "ABC"], &["--practice"]);
    desk.fails(2, &["init"], &["--key"]);
    let practice = desk.at(outside, desk.home.clone());
    let rows: Value = serde_json::from_str(&practice.ok(&["ls", "--all", "--json", "number,state"])).unwrap();
    let states: std::collections::BTreeMap<_, _> =
        rows.as_array().unwrap().iter().map(|i| (i["number"].as_u64().unwrap(), i["state"].as_str().unwrap())).collect();
    assert_eq!(states.into_iter().collect::<Vec<_>>(), [(1, "Needs Attention"), (2, "Review"), (3, "In Progress"), (4, "Todo"), (5, "Todo")]);
    assert!(practice.ok(&["draft"]).contains("Ask for the reason"));
    // The real one has seen none of it.
    assert_eq!(serde_json::from_str::<Value>(&desk.ok(&["ls", "--all", "--json", "title"])).unwrap(), serde_json::json!([{"title": "Real"}]));
}

/// Asked again and again by a display, this must not become load for the server.
#[test]
fn ct_02_an_offline_list_asks_nobody_and_says_how_old_it_is() {
    let (world, anna) = World::new("server");
    anna.ok(&["new", "Known", "--state", "todo"]);
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["new", "Later", "--state", "todo"]);
    make_old(&anna);
    let text = anna.ok(&["ls", "--offline"]);
    assert!(text.starts_with("(data is ") && text.contains("Known") && !text.contains("Later"), "{text}");
    let rows: Value = serde_json::from_str(&anna.ok(&["ls", "--offline", "--json", "number,copy_age"])).unwrap();
    assert!(rows[0]["copy_age"].as_u64().is_some_and(|age| age >= 3600) && rows[1].is_null(), "{rows}");
    // The ordinary read asks, because the copy is old.
    assert!(anna.ok(&["ls"]).contains("Later"));
    anna.fails(2, &["ls", "--offline", "--fresh"], &["cannot be used with"]);
}

/// As if this clone had last asked two hours ago.
fn make_old(desk: &Desk) {
    let copies = desk.home.join("data/trk/copies");
    let folder = fs::read_dir(&copies).unwrap().next().unwrap().unwrap().path();
    let copy = fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path()).find(|path| {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        name.starts_with("copy-") && name.ends_with(".db")
    });
    rusqlite::Connection::open(copy.unwrap()).unwrap().execute("UPDATE state SET synced = synced - 7200000", []).unwrap();
}

/// The strip for Claude Code is written in another language and tested there, so this holds its call and our options together.
#[test]
fn ct_05_the_call_of_the_strip_is_understood() {
    let strip = include_str!("../../integrations/claude-code/trk-issues/hooks/register.tsx");
    let call = strip.split_once("const argv = ['trk', ").unwrap().1.split_once(']').unwrap().0;
    let words: Vec<_> = call.split(", ").filter(|word| *word != "...words").map(|word| word.trim_matches('\'')).collect();
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["milestone", "Tax"]);
    desk.ok(&["new", "Shown", "--state", "todo", "--milestone", "M1"]);
    let of = |args: &[&str]| {
        let output = desk.command(args).env_remove("TRK_SESSION").env("CLAUDE_CODE_SESSION_ID", "s1").output().unwrap();
        assert!(output.status.success(), "{args:?} {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    of(&["next"]);
    let rows: Value = serde_json::from_str(&of(&[&words[..], &["--session"]].concat())).unwrap();
    assert_eq!(
        rows,
        json!([{"name": "PAY-1", "number": 1, "title": "Shown", "stage": "working", "blocked_by": [], "milestone_progress": {"name": "M1", "title": "Tax", "done": 0, "issues": 1}}])
    );
    desk.ok(&["set", "1", "--milestone", "none"]);
    assert_eq!(desk.ok(&["ls", "--json", "milestone_progress"]), "[{\"milestone_progress\":null}]\n");
    let types = include_str!("../../integrations/claude-code/trk-issues/types/index.d.ts");
    assert!(["open", "working", "asked", "finished"].iter().all(|stage| types.contains(&format!("'{stage}'"))));
}
