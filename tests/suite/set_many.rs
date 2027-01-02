//! Different edits in one request, `docs/specs/edits.md`.

use crate::{
    cli::{Desk, World},
    kit::git,
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

const SUBMIT: &[&str] = &["set-many", "edits.json"];

fn start(kind: &'static str) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    for title in ["Refund", "Export", "Receipt"] {
        desk.ok(&["new", title, "--state", "todo", "--priority", "low"]);
    }
    (world, desk)
}

fn write(desk: &Desk, request: &str, edits: &Value) {
    fs::write(desk.folder.join("edits.json"), json!({ "request": request, "edits": edits }).to_string()).unwrap();
}

fn all(desk: &Desk) -> Value {
    serde_json::from_str(&desk.ok(&["ls", "--all", "--fresh", "--sort", "number", "--json", "number,criteria,priority,blocked_by,labels,milestone,history"]))
        .unwrap()
}

#[test]
fn be_01_bu_47_different_edits_are_one_call_and_one_change() {
    for kind in ["git", "sqlite", "server"] {
        let (world, desk) = start(kind);
        desk.ok(&["label", "Export"]);
        desk.ok(&["milestone", "Launch"]);
        write(
            &desk,
            "review-7",
            &json!([
                {"id": 1, "add_criteria": ["Empty exports keep headers"], "milestone": "M1"},
                {"id": "PAY-2", "priority": "high", "was": {"priority": "low", "state": "Todo", "title": "Export", "milestone": "none"}},
                {"id": 3, "blocked_by": [1, "PAY-2"], "add_labels": ["export"]},
            ]),
        );
        let commits = || git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap();
        let before = all(&desk);
        assert_eq!(desk.ok(&["set-many", "edits.json", "--check"]), "PAY-1, PAY-2, PAY-3 can be changed. Nothing stored\n");
        assert_eq!(all(&desk), before);
        let count = (kind == "git").then(&commits);
        let reply = desk.ok(SUBMIT);
        assert!(reply == "PAY-1, PAY-2, PAY-3 changed\n" && reply.len() <= 32, "{reply}");
        if let Some(count) = count {
            assert_eq!(commits(), count + 1);
        }
        let after = all(&desk);
        assert_eq!(after[0]["criteria"][0]["text"], "Empty exports keep headers");
        assert_eq!((&after[0]["milestone"], &after[1]["priority"]), (&json!("M1"), &json!(2)));
        assert_eq!((&after[2]["blocked_by"], &after[2]["labels"]), (&json!([1, 2]), &json!(["Export"])));
    }
}

#[test]
fn be_02_independent_mistakes_are_named_together_and_nothing_is_stored() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = start(kind);
        desk.ok(&["set", "2", "--priority", "medium"]);
        let before = all(&desk);
        write(
            &desk,
            "r",
            &json!([
                {"id": 1, "priority": "high"},
                {"id": 2, "priority": "urgent", "was": {"priority": "low"}},
                {"id": 3, "milestone": "M9", "criteria": ["New"]},
                {"id": 9, "priority": "low"},
                {"id": 1, "priority": "low"},
            ]),
        );
        for args in [SUBMIT, &["set-many", "edits.json", "--check"]] {
            let (code, refusal) = desk.run(args);
            assert_eq!(code, 1, "{refusal}");
            for part in [
                "nothing changed",
                "PAY-2: priority is Medium now, not low",
                "unknown milestone",
                "unknown field \"criteria\"",
                "unknown id PAY-9",
                "PAY-1: is given twice",
            ] {
                assert!(refusal.contains(part), "{part}: {refusal}");
            }
            assert!(refusal.len() <= 640, "{} {refusal}", refusal.len());
        }
        // Only together do these two wait for each other, and only the last entry shows it.
        write(&desk, "r", &json!([{"id": 3, "priority": "high"}, {"id": 1, "blocked_by": [2]}, {"id": 2, "blocked_by": [1]}]));
        let (code, refusal) = desk.run(SUBMIT);
        assert!(code == 1 && refusal.contains("nothing changed") && refusal.contains("PAY-1") && refusal.contains("PAY-2"), "{refusal}");
        assert_eq!(all(&desk), before);
        // The refused key can be used for the correction. A dependency can be turned around in one request, whatever the order.
        desk.ok(&["set", "1", "--blocked-by", "2"]);
        write(&desk, "r", &json!([{"id": 2, "blocked_by": [1]}, {"id": 1, "not_blocked_by": [2]}]));
        desk.ok(SUBMIT);
        assert_eq!(all(&desk)[1]["blocked_by"], json!([1]));
    }
}

/// `trk set` and `trk set-many` have different names for the same change, and the tip for `--add-label` was the option that removes one (2027-01-01).
#[test]
fn cl_76_a_name_of_the_other_form_is_understood_or_answered_and_no_tip_says_the_opposite() {
    let (_world, desk) = start("sqlite");
    desk.ok(&["label", "bug", "api"]);
    desk.ok(&["set", "1", "--add-label", "bug,api", "--add-criterion", "Shown", "--add-link", "docs/a.md"]);
    desk.ok(&["set", "1", "--remove-label", "api", "--remove-link", "docs/a.md"]);
    let issue: Value = serde_json::from_str(&desk.ok(&["show", "1", "--json", "labels,links,criteria"])).unwrap();
    assert!(issue["labels"] == json!(["bug"]) && issue["links"] == json!([]), "{issue}");
    assert!(issue["criteria"].as_array().unwrap().iter().any(|point| point["text"] == "Shown"), "{issue}");
    assert!(!desk.ok(&["set", "--help"]).contains("add-label"));

    // Found by a review: the parser advised the opposite or something else, and a filter for that dropped right tips (2027-01-01).
    let advice = |command: &[&str], typed: &str| {
        let (code, refusal) = desk.run(&[command, &[typed, "x"]].concat());
        assert!(code == 2 && !refusal.contains("a similar argument"), "{refusal}");
        refusal.lines().find(|line| line.contains("tip: use")).map(|line| line.rsplit("'--").next().unwrap().trim_end_matches('\'').to_owned())
    };
    for (typed, right) in [
        ("--rm-label", "not-label"),
        ("--not_label", "not-label"),
        ("--remov-label", "not-label"),
        ("--rm-blocks", "not-blocks"),
        ("--unblocks", "not-blocks"),
        ("--not_blocked_by", "not-blocked-by"),
        ("--remove-blocked-by", "not-blocked-by"),
        ("--remove-criterion", "not-criterion"),
        ("--rm-related", "not-relates"),
        ("--append-criteria", "criterion"),
        ("--with-label", "label"),
        ("--add-blocks", "blocks"),
        ("--notlabel", "not-label"),
        ("--nto-label", "not-label"),
        ("--detach-label", "not-label"),
        ("--unset-label", "not-label"),
        ("--clear-blocked-by", "not-blocked-by"),
        ("--not-blocked", "not-blocked-by"),
        ("--priorty", "priority"),
        ("--prio", "priority"),
    ] {
        assert_eq!(advice(&["set", "1"], typed).as_deref(), Some(right), "{typed}");
    }
    for typed in ["--do-label", "--rmlabel", "--rmblocks", "--detach", "--clear-due", "--discard-parent", "--label-remove", "--remove", "--rm-priority"] {
        assert_eq!(advice(&["set", "1"], typed), None, "{typed}");
    }
    assert_eq!(advice(&["settings"], "--del-member").as_deref(), Some("remove-member"));
    for (command, typed, right) in [
        (["finish", "1"], "--add-file", Some("attach")),
        (["comment", "1"], "--add-file", Some("attach")),
        (["note", "1"], "--add-file", None),
        (["ls", "x"], "--nolabel", None),
        (["init", "x"], "--remote-url", Some("remote")),
    ] {
        assert_eq!(advice(&command, typed).as_deref(), right, "{command:?} {typed}");
    }
    assert_eq!(advice(&["ls"], "--udner").as_deref(), Some("under"));
    assert_eq!(advice(&["ls"], "--ulabeled").as_deref(), Some("unlabeled"));
    assert_eq!(advice(&["milestone", "1"], "--remov").as_deref(), Some("remove"));

    for (typed, right) in [("label", "add_labels"), ("criteria", "add_criteria"), ("not-label", "remove_labels"), ("relates", "related")] {
        write(&desk, "names", &json!([{"id": 1, typed: ["x"]}]));
        let (_, refusal) = desk.run(SUBMIT);
        assert!(refusal.contains(&format!("unknown field \"{typed}\". Use {right}")) && !refusal.contains("Valid"), "{refusal}");
        // `trk set --criteria` replaces them all.
        assert_eq!(refusal.contains("keeps the others"), typed == "criteria", "{refusal}");
    }
    let plan = json!({"request": "p", "issues": [{"ref": "a", "title": "Tax", "add_labels": ["bug"]}]}).to_string();
    std::fs::write(desk.folder.join("plan.json"), plan).unwrap();
    desk.fails(1, &["create-many", "plan.json"], &["unknown field \"add_labels\". Use labels"]);
}

/// An agent wrote edits under `issues` and was told that `id` is unknown, which sent it the wrong way (2026-12-31).
#[test]
fn be_10_a_row_for_another_command_names_that_command_and_an_unknown_field_the_valid_ones() {
    let (_world, desk) = start("sqlite");
    let refused = |command: &str, body: Value| {
        std::fs::write(desk.folder.join("wrong.json"), body.to_string()).unwrap();
        let (code, refusal) = desk.run(&[command, "wrong.json"]);
        assert!(code != 0, "{refusal}");
        refusal
    };
    let rows = json!([{"id": 3, "priority": "high"}]);
    for command in ["set-many", "create-many"] {
        // Only where nothing else can be meant is it understood. A new one never has the number of another.
        let mixed = if command == "set-many" { json!([{"id": 3, "ref": "a", "title": "Tax"}]) } else { rows.clone() };
        let refusal = refused(command, json!({"request": "k", "issues": mixed}));
        assert!(refusal.len() <= 200 && refusal.contains(r#""edits":[{"id":17"#) && !refusal.contains("unknown field"), "{} {refusal}", refusal.len());
        let refusal = refused(command, json!({"request": "k", "issues": [{"id": 3, "summary": "Done"}]}));
        assert!(refusal.len() <= 200 && refusal.contains("trk finish-many"), "{} {refusal}", refusal.len());
    }
    assert!(refused("create-many", json!({"request": "k", "edits": rows})).contains("trk set-many"));
    // As it is meant for `trk set-many`, with a request.
    let refusal = refused("finish-many", json!({"request": "k", "edits": rows}));
    assert!(refusal.len() <= 200 && refusal.contains("trk set-many") && refusal.contains(r#"{"issues":[{"id":17"#), "{} {refusal}", refusal.len());
    let refusal = refused("set-many", json!({"request": "k", "edits": [{"id": 3, "summary": "Done"}]}));
    assert!(refusal.len() <= 200 && refusal.contains("trk finish-many"), "{} {refusal}", refusal.len());
    // As the refusal says.
    std::fs::write(desk.folder.join("right.json"), json!({"request": "k", "edits": rows}).to_string()).unwrap();
    desk.ok(&["set-many", "right.json"]);
    // The same under the name that the other commands have for it, which was guessed four times (TRK-281). It is the same request.
    std::fs::write(desk.folder.join("guessed.json"), json!({"request": "k", "issues": rows}).to_string()).unwrap();
    assert!(desk.ok(&["set-many", "guessed.json"]).contains("already changed"));
    let both = json!({"request": "both", "issues": [{"ref": "a", "title": "Tax"}, {"id": 3, "blocked_by": ["@a"]}]});
    std::fs::write(desk.folder.join("guessed.json"), both.to_string()).unwrap();
    let reply = desk.ok(&["set-many", "guessed.json"]);
    assert!(reply.contains("PAY-3 changed") && desk.ok(&["show", "3", "--json", "blocked_by"]).contains('4'), "{reply}");

    let plan = json!([{"ref": "a", "titel": "Tax"}, {"ref": "b", "title": "Print", "colour": "x"}]);
    let refusal = refused("create-many", json!({"request": "n", "issues": plan}));
    assert!(refusal.contains(r#"unknown field "titel""#) && refusal.contains(r#"unknown field "colour""#), "{refusal}");
    assert!(refusal.matches("criteria").count() == 1 && refusal.contains("title, description, criteria"), "the names once: {refusal}");
    let refusal = refused("set-many", json!({"request": "n", "edits": [{"id": 3, "titel": "Tax", "colour": "x"}, {"id": 2, "size": 3}]}));
    assert!(refusal.contains(r#"unknown field "colour""#) && refusal.matches("Valid fields: id, title").count() == 1, "the names once: {refusal}");
    assert!(refused("finish-many", json!({"issues": [{"id": 3, "sumary": "Tax"}]})).contains("`summary`"));
    desk.ok(&["next", "2"]);
    std::fs::write(desk.folder.join("list.json"), json!([{"id": 2, "summary": "Has headers, tested"}]).to_string()).unwrap();
    assert!(desk.ok(&["finish-many", "list.json"]).contains("PAY-2"));
}

#[test]
fn be_03_a_repeated_request_is_recognized_from_any_clone_and_undoes_nothing() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = start(kind);
        let ben = world.joins(&anna, "ben", "");
        let edits = json!([{"id": 1, "add_criteria": ["Checked"], "priority": "high"}, {"id": 2, "priority": "urgent"}]);
        write(&anna, "r", &edits);
        write(&ben, "r", &edits);
        unread(&anna, SUBMIT);
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--not-criterion", "1", "--priority", "low"]);
        let after = all(&ben);
        for desk in [&anna, &ben] {
            assert_eq!(desk.ok(SUBMIT), "PAY-1, PAY-2 already changed\n", "{kind}");
        }
        assert_eq!(all(&ben), after, "{kind}");
        write(&ben, "r", &json!([{"id": 3, "priority": "high"}]));
        ben.fails(1, SUBMIT, &["nothing changed", "accepted with other edits", "new key"]);
        write(&ben, "other", &json!([{"id": 3, "priority": "low"}]));
        assert_eq!(ben.ok(SUBMIT), "PAY-3 need no change\n");
        assert_eq!(all(&ben), after, "{kind}");
    }
}

/// The issue audit of 2026-12-29 took 28 calls and 28 pushes for this.
#[test]
fn be_04_bu_47_twenty_eight_different_criteria_are_one_change_without_a_published_prefix() {
    let (world, desk) = World::new("git");
    let plan: Vec<_> = (0..28).map(|i| json!({"ref": format!("i{i}"), "title": format!("Issue {i}")})).collect();
    fs::write(desk.folder.join("plan.json"), json!({"request": "audit", "issues": plan}).to_string()).unwrap();
    desk.ok(&["create-many", "plan.json"]);
    let commits = || git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap();
    let before = commits();
    let mut edits: Vec<_> = (1..=28).map(|n| json!({"id": n, "add_criteria": [format!("Gap {n} is covered")]})).collect();
    let last = std::mem::replace(&mut edits[27], json!({"id": 28, "add_criteria": [""]}));
    write(&desk, "audit", &json!(edits));
    desk.fails(1, SUBMIT, &["PAY-28: give each criterion a text"]);
    assert_eq!(commits(), before);
    edits[27] = last;
    write(&desk, "audit", &json!(edits));
    unread(&desk, SUBMIT);
    assert!(desk.ok(SUBMIT).ends_with("PAY-28 already changed\n"));
    assert_eq!(commits(), before + 1);
    let issues: Value = serde_json::from_str(&desk.ok(&["ls", "--all", "--limit", "50", "--json", "number,criteria"])).unwrap();
    for issue in issues.as_array().unwrap() {
        assert_eq!(issue["criteria"], json!([{"text": format!("Gap {} is covered", issue["number"]), "done": false}]));
    }
}

#[test]
fn be_01_titles_links_and_relations_need_no_loop_either() {
    let (_world, desk) = start("sqlite");
    write(&desk, "rename", &json!([{"id": 1, "title": "Refunds", "was": {"title": "Refund"}}, {"id": 2, "add_links": ["docs/export.md"], "related": [3]}]));
    desk.ok(SUBMIT);
    let after: Value = serde_json::from_str(&desk.ok(&["show", "1", "2", "3", "--json", "title,links,related"])).unwrap();
    assert_eq!(after[0]["title"], "Refunds");
    assert_eq!((&after[1]["links"][0]["url"], &after[1]["related"], &after[2]["related"]), (&json!("docs/export.md"), &json!([3]), &json!([2])));
    write(&desk, "faulty", &json!([{"id": 1, "title": " "}, {"id": 2, "add_links": [""]}]));
    desk.fails(1, SUBMIT, &["nothing changed", "title must be", "add_links: a reference must not be empty"]);
}

const HAND_OVER: &[&str] = &["finish-many", "handovers.json"];

fn hand_over(desk: &Desk, issues: &Value) {
    fs::write(desk.folder.join("handovers.json"), json!({ "issues": issues }).to_string()).unwrap();
}

/// Three claimed issues with two points each.
fn claimed(kind: &'static str) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    for title in ["Refund", "Export", "Receipt"] {
        desk.ok(&["new", title, "--state", "todo", "--criterion", "Shows EUR", "--criterion", "Tested"]);
        desk.ok(&["next"]);
    }
    (world, desk)
}

fn states(desk: &Desk) -> Value {
    serde_json::from_str(&desk.ok(&["ls", "--all", "--fresh", "--sort", "number", "--json", "number,state,comments,criteria,progress"])).unwrap()
}

#[test]
fn hm_01_hm_03_bu_53_separate_evidence_is_one_call_and_one_change() {
    for kind in ["git", "sqlite"] {
        let (world, desk) = claimed(kind);
        desk.ok(&["note", "2", "Headers first"]);
        let evidence = |n: u64| json!({"id": n, "summary": format!("Checked {n}"), "met": [1, 2]});
        hand_over(&desk, &json!([evidence(1), evidence(2), evidence(3)]));
        let before = states(&desk);
        desk.ok(&[HAND_OVER, &["--check"]].concat());
        assert_eq!(states(&desk), before);
        let publications =
            || if kind == "git" { git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap() } else { 0 };
        let earlier = publications();
        unread(&desk, HAND_OVER);
        let after = states(&desk);
        for (n, issue) in after.as_array().unwrap().iter().enumerate() {
            assert_eq!(issue["state"], "Review");
            let texts = issue["comments"].to_string();
            assert!((0..3).all(|other| texts.contains(&format!("Checked {}", other + 1)) == (n == other)), "{texts}");
        }
        assert!(after[1]["progress"].to_string().contains("Headers first"), "{after}");
        desk.ok(&["set", "1", "--state", "done"]);
        let accepted = states(&desk);
        let reply = desk.ok(HAND_OVER);
        assert!(reply.len() <= 48 && reply.contains("PAY-3 Review"), "{reply}");
        assert_eq!(states(&desk), accepted, "a repetition stores nothing");
        if kind == "git" {
            assert_eq!(publications(), earlier + 2, "one for the handovers and one for the acceptance");
        }
    }
}

#[test]
fn hm_01_parts_go_together_with_their_batch_in_any_order() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Refund", "Export"] {
        desk.ok(&["new", title, "--criterion", "Shows EUR"]);
    }
    desk.ok(&["batch", "Euro", "1", "2", "--state", "todo"]);
    desk.ok(&["next"]);
    hand_over(&desk, &json!([{"id": 3, "summary": "All of it"}, {"id": "PAY-2", "summary": "Export", "met": [1]}, {"id": 1, "summary": "Refund"}]));
    let (code, refusal) = desk.run(HAND_OVER);
    assert!(code == 1 && refusal.contains("nothing handed over") && refusal.contains("PAY-1") && !refusal.contains("open parts"), "{refusal}");
    assert!(states(&desk).as_array().unwrap().iter().all(|issue| issue["state"] != "Review"));
    hand_over(&desk, &json!([{"id": 3, "summary": "All of it"}, {"id": 2, "summary": "Export", "met": [1]}, {"id": 1, "summary": "Refund", "met": [1]}]));
    desk.ok(HAND_OVER);
    assert!(states(&desk).as_array().unwrap().iter().all(|issue| issue["state"] == "Review"));
}

#[test]
fn hm_02_one_fault_keeps_all_and_one_correction_suffices() {
    let (world, desk) = claimed("server");
    let ben = world.joins(&desk, "ben", "");
    desk.ok(&["new", "Foreign", "--state", "todo"]);
    ben.ok(&["next", "4"]);
    ben.ok(&["set", "2", "--description", "Also show USD"]);
    let before = states(&desk);
    hand_over(&desk, &json!([{"id": 1, "summary": "a", "met": [1, 2]}, {"id": 4, "summary": "b"}, {"id": 9, "summary": "c"}, {"id": 1, "summary": " "}]));
    desk.fails(1, HAND_OVER, &["nothing handed over", "PAY-4", "PAY-9", "PAY-1 needs a summary"]);
    hand_over(&desk, &json!([{"id": 1, "summary": "a", "met": [1, 2]}, {"id": 2, "summary": "b", "met": [1, 2]}, {"id": 3, "summary": "c", "met": [1]}]));
    desk.fails(1, HAND_OVER, &["nothing handed over", "Also show USD", "PAY-3"]);
    assert_eq!(states(&desk), before);
    hand_over(&desk, &json!([{"id": 1, "summary": "a", "met": [1, 2]}, {"id": 2, "summary": "b", "met": [1, 2]}, {"id": 3, "summary": "c", "met": [1, 2]}]));
    desk.ok(HAND_OVER);
    hand_over(&desk, &json!([{"id": 1, "text": "a"}]));
    desk.fails(1, HAND_OVER, &["nothing handed over", "unknown field", "Expected"]);
}

/// Found on 2026-12-29: a claim of six parts asked for a push each.
#[test]
fn bu_53_the_claim_of_a_larger_batch_names_the_joint_handover() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Refund", "Export", "Receipt", "Total", "Print"] {
        desk.ok(&["new", title, "--criterion", "Shows EUR"]);
    }
    desk.ok(&["batch", "Euro", "1", "2", "3", "--state", "todo"]);
    desk.ok(&["batch", "Paper", "4", "5", "--state", "todo"]);
    let claim = desk.ok(&["next", "6"]);
    let (_, rest) = claim.split_once("echo '").unwrap();
    let request: Value = serde_json::from_str(rest.split_once('\'').unwrap().0).unwrap();
    let part = |n: u64| json!({"id": n, "summary": "...", "met": [1]});
    assert_eq!(request, json!({"issues": [part(1), part(2), part(3), {"id": 6, "summary": "..."}]}));
    assert!(claim.contains("PAY-6 in one push") && claim.contains("| trk finish-many -"), "{claim}");
    assert!(desk.ok(&["next", "7"]).contains("Finish each part"), "two parts need no request");
}

/// Found on 2026-12-30: closing 25 finished issues with evidence of their own took seven pushes.
#[test]
fn be_05_bu_72_points_evidence_and_acceptance_of_a_whole_group_are_one_change() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Euro", "--state", "todo", "--criterion", "All parts work"]);
    for title in ["Refund", "Export"] {
        desk.ok(&["new", title, "--state", "todo", "--parent", "1", "--criterion", "Shows EUR", "--criterion", "Is tested"]);
    }
    let own = |args: &[&str]| String::from_utf8(desk.command(args).env("TRK_SESSION", "own").output().unwrap().stdout).unwrap();
    own(&["next", "2"]);
    own(&["show", "1", "3", "--json", "number,criteria"]);
    write(
        &desk,
        "close",
        &json!([
            {"id": 1, "met": [1], "state": "done", "comment": "Both parts are done"},
            {"id": 2, "met": [1, 2], "state": "done", "comment": "Tested with cash"},
            {"id": 3, "met": [1, 2], "state": "done", "comment": "Tested with an empty file"},
        ]),
    );
    // Without a session nobody knows whose claim it is, so it stays.
    desk.fails(1, SUBMIT, &["anna works on PAY-2"]);
    assert_eq!(own(SUBMIT), "PAY-1, PAY-2, PAY-3 changed\n");
    assert_eq!(own(SUBMIT), "PAY-1, PAY-2, PAY-3 already changed\n");
    let after: Value = serde_json::from_str(&desk.ok(&["show", "1", "2", "3", "--json", "state,criteria,comments,runs"])).unwrap();
    for issue in after.as_array().unwrap() {
        assert_eq!(issue["state"], "Done");
        assert!(issue["criteria"].as_array().unwrap().iter().all(|point| point["done"] == true), "{issue}");
        assert_eq!(issue["comments"].as_array().unwrap().len(), 1);
    }
    assert!(after[1]["runs"][0]["ended"].is_string(), "the own claim is over");
}

/// A batch plans its parts, so one of the two entries would be lost although the reply names both.
#[test]
fn be_07_a_part_and_its_batch_cannot_go_to_different_states() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Refund", "Export"] {
        desk.ok(&["new", title, "--state", "backlog"]);
    }
    desk.ok(&["batch", "Euro", "1", "2", "--state", "backlog"]);
    write(&desk, "plan", &json!([{"id": 1, "state": "backlog", "priority": "high"}, {"id": 3, "state": "todo"}]));
    desk.fails(1, SUBMIT, &["nothing changed", "PAY-1", "would end in Todo"]);
    write(&desk, "plan", &json!([{"id": 1, "priority": "high"}, {"id": 3, "state": "todo"}]));
    desk.ok(SUBMIT);
    // The same if the project lets parents close what is below them.
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    person.ok(&["settings", "--close-children", "true"]);
    desk.ok(&["new", "Parent", "--state", "todo"]);
    desk.ok(&["new", "Child", "--state", "todo", "--parent", "4"]);
    write(&desk, "close", &json!([{"id": 4, "state": "done"}, {"id": 5, "state": "backlog"}]));
    desk.fails(1, SUBMIT, &["nothing changed", "PAY-5", "would end in Done"]);
    // A person has claimed this one in the same clone, so no agent's session may end it.
    person.ok(&["next", "5"]);
    write(&desk, "mine", &json!([{"id": 5, "state": "done"}]));
    let output = desk.command(SUBMIT).env("TRK_SESSION", "other").output().unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("works on PAY-5"), "{output:?}");
}

#[test]
fn be_06_points_count_only_as_they_were_read_and_a_foreign_claim_stays() {
    let (world, desk) = World::new("server");
    let ben = world.joins(&desk, "ben", "");
    desk.ok(&["new", "Refund", "--state", "todo", "--criterion", "Shows EUR"]);
    ben.ok(&["new", "Export", "--state", "todo", "--criterion", "Keeps headers"]);
    ben.ok(&["new", "Receipt", "--state", "todo", "--criterion", "Prints"]);
    ben.ok(&["next", "3"]);
    let edits = json!([{"id": 1, "met": [1], "state": "done"}, {"id": 2, "met": [1], "state": "done"}]);
    write(&desk, "close", &edits);
    // Nobody has shown the points of PAY-2 to this session. The refusal does, so that the same request suffices.
    desk.fails(1, SUBMIT, &["nothing changed", "not in the list you saw for PAY-2", "Keeps headers"]);
    desk.ok(SUBMIT);
    write(&desk, "foreign", &json!([{"id": 3, "met": [1], "state": "done"}]));
    desk.fails(1, SUBMIT, &["nothing changed", "ben works on PAY-3"]);
    desk.fails(2, &["set", "1", "2", "--met", "1"], &["trk set-many -"]);
    write(&desk, "open", &json!([{"id": 3, "met": ["x"]}]));
    desk.fails(1, SUBMIT, &["met must be a list of point numbers"]);
}

/// Whoever adds a point knows it. The handover was refused to show it, twice in two days (TRK-344).
#[test]
fn cl_24_bu_87_own_points_are_handed_over_in_one_call_and_those_of_others_are_shown() {
    let (world, desk) = World::new("sqlite");
    let ben = world.joins(&desk, "ben", "");
    for title in ["Refund", "Export"] {
        desk.ok(&["new", title, "--state", "todo", "--criterion", "Shows EUR"]);
    }
    desk.ok(&["next", "1", "2"]);
    desk.ok(&["set", "1", "--add-criterion", "Shows USD"]);
    write(&desk, "more", &json!([{"id": 1, "add_criteria": ["Shows CHF"]}, {"id": 2, "add_criteria": ["Has a header"]}]));
    desk.ok(SUBMIT);
    let reply = desk.ok(&["finish", "1", "Tested with cash", "--met", "1,2,3"]);
    assert!(reply.starts_with("PAY-1 Review") && reply.len() <= 30, "{reply}");
    // What somebody else has added in between is not known by adding one more.
    ben.ok(&["set", "2", "--add-criterion", "Has a footer"]);
    desk.ok(&["set", "2", "--add-criterion", "Has a date"]);
    desk.fails(1, &["finish", "2", "Tested with a file", "--met", "1,2,3,4"], &["not in the list you saw for PAY-2", "Has a footer"]);
    desk.ok(&["finish", "2", "Tested with a file", "--met", "1,2,3,4"]);
}

/// Handing over and claiming the next one used to be two calls and two pushes for every issue of a queue.
#[test]
fn cl_61_bu_74_a_handover_claims_the_next_issue_in_the_same_push() {
    let (world, desk) = World::new("git");
    for title in ["Refund", "Export"] {
        desk.ok(&["new", title, "--state", "todo", "--criterion", "Shows EUR"]);
    }
    desk.ok(&["next"]);
    let commits = || git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap();
    let before = commits();
    let reply = desk.ok(&["finish", "1", "Tested with cash", "--met", "1", "--next"]);
    assert!(reply.starts_with("PAY-1 Review\n\nPAY-2 In Progress anna  Export\n") && reply.contains("[ ]1 Shows EUR"), "{reply}");
    assert_eq!(commits(), before + 1);
    // What the reply has shown counts as read, as after trk next.
    let last = desk.ok(&["finish", "2", "Tested with a file", "--met", "1", "--next"]);
    assert!(last.starts_with("PAY-2 Review\n\nnothing is ready: 2 waiting for a person"), "{last}");
}

#[test]
fn cl_61_the_handover_is_stored_whatever_becomes_of_the_claim() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["label", "db", "web"]);
    for (title, label) in [("Refund", "db"), ("Export", "db"), ("Receipt", "web"), ("Index", "db")] {
        anna.ok(&["new", title, "--state", "todo", "--label", label]);
    }
    anna.ok(&["next", "--label", "db"]);
    // Somebody else was faster, and the next one has the label that this session works on.
    ben.ok(&["next", "2"]);
    assert!(anna.ok(&["finish", "1", "Done", "--next"]).contains("\nPAY-4 In Progress anna  Index\n"));
    let reply = anna.ok(&["finish", "4", "Done too", "--next"]);
    assert_eq!(reply, "PAY-4 Review\n\nnothing is ready for this selection\n");
    // A refused handover claims nothing.
    anna.ok(&["next", "3"]);
    anna.ok(&["new", "Later", "--state", "todo"]);
    anna.fails(1, &["finish", "3", "Done", "--met", "7", "--next"], &["PAY-3"]);
    assert!(anna.ok(&["ls", "--ready"]).contains("PAY-5"));
    // A part of a batch ends no claim, so there is no room for another one.
    anna.ok(&["finish", "3", "Done"]);
    anna.ok(&["new", "Part", "--state", "todo", "--priority", "high"]);
    anna.ok(&["batch", "Both", "5", "6", "--state", "todo"]);
    anna.ok(&["next", "7"]);
    anna.fails(2, &["finish", "5", "Done", "--next"], &["PAY-7 is still yours"]);
    assert!(anna.ok(&["show", "5"]).contains("PAY-5 Todo"));
}

/// An agent that knew its next issue typed this, and the number was taken as an issue to finish (TRK-333).
#[test]
fn cl_61_bu_82_a_handover_claims_a_certain_issue_in_the_same_push() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    for title in ["Refund", "Export", "Receipt", "Index", "Cart"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    let agent = &anna;
    agent.ok(&["next", "1"]);
    let reply = agent.ok(&["finish", "1", "Tested", "--next", "3"]);
    assert!(reply.len() <= 130, "{} bytes", reply.len());
    assert!(reply.starts_with("PAY-1 Review\n\nPAY-3 In Progress anna  Receipt\n"), "{reply}");
    // The same after a lost reply, and the option in each place where it was possible before.
    assert!(agent.ok(&["finish", "1", "Tested", "--next", "3"]).contains("This session holds PAY-3"));
    let reply = agent.ok(&["finish", "--next", "3", "Tested too"]);
    assert!(reply.starts_with("PAY-3 Review\n\nPAY-2 In Progress"), "{reply}");
    let reply = agent.ok(&["finish", "2", "--next", "Tested as well"]);
    assert!(reply.starts_with("PAY-2 Review\n\nPAY-4 In Progress"), "{reply}");
    anna.fails(2, &["finish", "4", "--next", "5"], &["say what changed", "finish 4"]);
    // Somebody else has it. The work is handed over all the same, and the reply says whose it is.
    ben.ok(&["next", "5"]);
    let reply = agent.ok(&["finish", "4", "Done", "--next", "5"]);
    assert!(reply.starts_with("PAY-4 Review\n\nnothing was claimed: ") && reply.contains("ben"), "{reply}");
}

#[test]
fn cl_61_a_lost_reply_neither_hands_over_nor_claims_twice() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Refund", "Export", "Receipt"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    desk.ok(&["next"]);
    let finish: &[&str] = &["finish", "1", "Done", "--next"];
    unread(&desk, finish);
    let reply = desk.ok(finish);
    assert!(reply.contains("PAY-1 Review\n") && reply.contains("\nPAY-2 In Progress anna  Export\n"), "{reply}");
    // The reply has arrived, so this is a mistake and no wish for more work.
    assert_eq!(desk.ok(finish), "PAY-1 Review\n\nhanded over before. This session holds PAY-2: trk show PAY-2\n");
    let issues: Value = serde_json::from_str(&desk.ok(&["show", "1", "3", "--json", "state,comments"])).unwrap();
    assert_eq!((issues[0]["comments"].as_array().unwrap().len(), &issues[1]["state"]), (1, &json!("Todo")));
}

/// An agent whose client had lost the reply followed the advice to run trk next, and held two issues (evaluation of 0.2.0, 2027-01-01).
#[test]
fn cl_80_a_repeated_handover_names_what_it_claimed_and_who_has_it_now() {
    // Each on a computer of their own, because a claim in the same folder forgets the finished ones.
    let (world, desk) = World::new("server");
    for title in ["Refund", "Export", "Receipt"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    desk.ok(&["next", "1"]);
    let finish: &[&str] = &["finish", "1", "Done", "--next"];
    let ends = |end: &str| {
        let reply = desk.ok(finish);
        assert!(reply.ends_with(&format!("handed over before. {end}\n")), "{reply}");
    };
    desk.ok(finish);
    ends("This session holds PAY-2: trk show PAY-2");
    // A person takes it away, and somebody else goes on with it.
    let ben = world.joins(&desk, "ben", "");
    ben.ok(&["release", "2"]);
    desk.ok(&["ls", "--fresh"]);
    ends("PAY-2 was claimed with it and is now in Todo. trk next claims the next one");
    ben.ok(&["set", "2", "--assignee", "ben"]);
    ben.ok(&["next", "2"]);
    desk.ok(&["ls", "--fresh"]);
    ends("PAY-2 was claimed with it and ben holds it now. trk next claims the next one");
    // In the same second the same member claims in another clone. Time and author are equal then, and it is still not ours.
    let other = desk.at(world.root.0.join("clone"), world.root.0.join("home-clone"));
    fs::create_dir_all(other.folder.join(".trk")).unwrap();
    for file in ["config.toml", "local.toml"] {
        let _ = fs::copy(desk.folder.join(".trk").join(file), other.folder.join(".trk").join(file));
    }
    fs::create_dir_all(other.home.join("config/trk")).unwrap();
    let _ = fs::copy(desk.home.join("config/trk/config.toml"), other.home.join("config/trk/config.toml"));
    desk.ok(&["new", "Total", "--state", "todo"]);
    desk.ok(&["new", "Print", "--state", "todo"]);
    desk.ok(&["next", "4"]);
    desk.ok(&["finish", "4", "Done"]);
    other.ok(&["next", "5"]);
    desk.ok(&["ls", "--fresh"]);
    assert!(!desk.ok(&["finish", "4", "Done", "--next"]).contains("This session holds"));
}

/// In a tracker of its own, because times have whole seconds and any other claim in the same one would fit.
#[test]
fn cl_80_a_repeated_handover_without_a_claim_says_so() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Refund", "--state", "todo"]);
    desk.ok(&["next", "1"]);
    desk.ok(&["finish", "1", "Done"]);
    let reply = desk.ok(&["finish", "1", "Done", "--next"]);
    assert!(reply.ends_with("handed over before, and this session holds no issue. trk next claims the next one\n"), "{reply}");
}

/// Several agents in one folder: the claim of one makes trk forget the finished claims of the others.
#[test]
fn cl_80_a_repeated_handover_names_the_claim_beside_other_sessions() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Refund", "Export", "Receipt", "Total"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    let session = |name: &str, arguments: &[&str]| {
        let output = desk.command(arguments).env("TRK_SESSION", name).output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    };
    session("one", &["next", "1"]);
    session("two", &["next", "2"]);
    assert!(session("one", &["finish", "1", "Done", "--next"]).contains("PAY-3 In Progress"));
    assert!(session("two", &["finish", "2", "Done", "--next"]).contains("PAY-4 In Progress"));
    let (one, two) = (session("one", &["finish", "1", "Done", "--next"]), session("two", &["finish", "2", "Done", "--next"]));
    assert!(one.contains("This session holds PAY-3: trk show PAY-3") && !one.contains("PAY-4"), "{one}");
    assert!(two.contains("This session holds PAY-4: trk show PAY-4") && !two.contains("PAY-3"), "{two}");
}

/// Eleven issues that wait for a person in different ways.
fn ten(kind: &'static str) -> (World, Desk, Desk) {
    let (world, claude) = World::new(kind);
    let person = claude.at(claude.folder.clone(), claude.home.clone()).person();
    for n in 1..=10 {
        claude.ok(&["new", &format!("Issue {n}"), "--state", "todo", "--criterion", "It works", "--description", "As it was"]);
    }
    person.ok(&["label", "db"]);
    person.ok(&["milestone", "Launch"]);
    claude.ok(&["next", "1", "2", "3", "4"]);
    claude.ok(&["ask", "1", "Which currency?", "--blocking"]);
    claude.ok(&["finish", "2", "Half of it", "--met", "1"]);
    claude.ok(&["finish", "3", "All of it", "--met", "1"]);
    claude.ok(&["finish", "4", "Most of it", "--met", "1"]);
    person.ok(&["set", "2", "3", "4", "--criterion", "It is tested"]);
    // The points and texts count as they were read.
    person.ok(&["show", "3"]);
    person.ok(&["show", "10"]);
    (world, claude, person)
}

fn ten_decisions() -> Value {
    json!({"request": "sunday", "issues": [
        {"ref": "a", "title": "Rounding", "state": "todo", "blocked_by": [5], "criteria": ["Half cents"]},
        {"ref": "b", "title": "Rounding of JPY", "parent": "@a"},
    ], "edits": [
        {"id": 1, "answers": {"Q1": "EUR only"}},
        {"id": 2, "state": "todo", "comment": "The second half is missing"},
        {"id": 3, "state": "done", "met": [2]},
        {"id": 4, "state": "done", "despite": "Good enough for now"},
        {"id": 5, "priority": "urgent", "was": {"priority": "none"}},
        {"id": 6, "add_labels": ["db"]},
        {"id": 7, "milestone": "M1"},
        {"id": 8, "assignee": "me", "was": {"assignee": "none"}},
        {"id": 9, "blocked_by": ["@a"]},
        {"id": 10, "description": "As it should be"},
    ]})
}

fn send(desk: &Desk, request: &Value) {
    fs::write(desk.folder.join("edits.json"), request.to_string()).unwrap();
}

#[test]
fn be_08_bu_76_ten_kinds_of_decisions_are_one_change_and_a_repetition_stores_nothing() {
    for kind in ["git", "sqlite", "server"] {
        let (world, _claude, person) = ten(kind);
        send(&person, &ten_decisions());
        let commits = || git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap();
        let count = (kind == "git").then(&commits);
        assert_eq!(
            person.ok(&["set-many", "edits.json", "--check"]),
            "PAY-1, PAY-2, PAY-3, PAY-4, PAY-5, PAY-6, PAY-7, PAY-8, PAY-9, PAY-10 can be changed. 2 issues can be created. Nothing stored\n"
        );
        unread(&person, SUBMIT);
        let look = || {
            let fields = "number,state,priority,labels,milestone,assignee,blocked_by,description,parent,comments,questions,criteria";
            person.ok(&["ls", "--all", "--fresh", "--sort", "number", "--json", fields])
        };
        let stored = look();
        let issues: Value = serde_json::from_str(&stored).unwrap();
        let states: Vec<_> = issues.as_array().unwrap().iter().map(|issue| issue["state"].as_str().unwrap()).collect();
        assert_eq!(states, ["Todo", "Todo", "Done", "Done", "Todo", "Todo", "Todo", "Todo", "Todo", "Todo", "Todo", "Backlog"], "{kind}: {stored}");
        assert_eq!(issues[0]["questions"][0]["answers"][0]["text"], "EUR only");
        assert!(issues[1]["comments"].to_string().contains("The second half is missing") && issues[3]["comments"].to_string().contains("Good enough for now"));
        assert_eq!([&issues[4]["priority"], &issues[7]["assignee"], &issues[9]["description"]], [&json!(1), &json!("anna"), &json!("As it should be")]);
        assert_eq!((&issues[8]["blocked_by"], &issues[10]["blocked_by"], &issues[11]["parent"]), (&json!([11]), &json!([5]), &json!(11)));
        let reply = person.ok(SUBMIT);
        assert_eq!(reply, "PAY-11 Todo a\nPAY-12 Backlog b\nPAY-1, PAY-2, PAY-3, PAY-4, PAY-5, PAY-6, PAY-7, PAY-8, PAY-9, PAY-10 already changed\n", "{kind}");
        assert_eq!(look(), stored, "{kind}");
        if let Some(count) = count {
            assert_eq!(commits(), count + 1, "one push instead of twelve");
        }
        // The same key for something else is refused, whichever half has changed.
        for part in ["issues", "edits"] {
            let mut other = ten_decisions();
            other[part].as_array_mut().unwrap().pop();
            send(&person, &other);
            person.fails(1, SUBMIT, &["nothing changed", "sunday"]);
        }
        let mut other = ten_decisions();
        other.as_object_mut().unwrap().remove("issues");
        send(&person, &json!({"request": "sunday", "edits": [{"id": 5, "priority": "low"}]}));
        person.fails(1, SUBMIT, &["nothing changed", "sunday"]);
        assert_eq!(look(), stored, "{kind}");
    }
}

/// Each kind alone, because the others could otherwise be what makes a repetition recognizable.
#[test]
fn be_08_a_repetition_of_each_kind_alone_is_recognized() {
    let (world, claude, person) = ten("sqlite");
    claude.ok(&["ask", "5", "Round up?"]);
    let ben = world.joins(&person, "ben", "");
    let mut all = ten_decisions();
    // "me" would be ben in his request.
    all["edits"][7]["assignee"] = json!("anna");
    let mut requests: Vec<_> = all["edits"].as_array().unwrap().iter().filter(|edit| edit["id"] != 9).map(|edit| json!({"edits": [edit]})).collect();
    requests.push(json!({"edits": [{"id": 5, "answers": {"Q1": "No, half to even"}}]}));
    requests.push(json!({"issues": [{"ref": "a", "title": "Alone"}]}));
    for (n, mut request) in requests.into_iter().enumerate() {
        request["request"] = json!(format!("single-{n}"));
        send(&person, &request);
        person.ok(SUBMIT);
        let look = || person.ok(&["ls", "--all", "--fresh", "--sort", "number", "--json", "number,state,comments,questions,history"]);
        let stored = look();
        // From another clone, which knows nothing of the first attempt.
        send(&ben, &request);
        let reply = ben.ok(SUBMIT);
        assert!(reply.ends_with("already changed\n") || reply.ends_with("already created\n"), "{request}: {reply}");
        assert_eq!(look(), stored, "{request}");
    }
}

#[test]
fn be_08_one_refusal_stores_nothing_and_names_what_is_there_now() {
    let (world, _claude, person) = ten("sqlite");
    let ben = world.joins(&person, "ben", "");
    // What ben has decided meanwhile.
    ben.ok(&["answer", "1/Q1", "USD too"]);
    ben.ok(&["set", "5", "--priority", "low"]);
    ben.ok(&["show", "10"]);
    ben.ok(&["set", "10", "--description", "As ben wants it"]);
    // Not by the person, for whom this would count as read.
    let look = || ben.ok(&["ls", "--all", "--fresh", "--sort", "number", "--json", "number,state,priority,description,questions,comments"]);
    let before = look();
    send(&person, &ten_decisions());
    person.fails(
        1,
        SUBMIT,
        &["nothing changed", "PAY-1/Q1 Which currency? — USD too (v1, ben)", "PAY-5: priority is Low now, not none", "PAY-10", "As ben wants it"],
    );
    assert_eq!(look(), before);
    // Without them the others go through under a new key, and the new issue as well.
    let mut rest = ten_decisions();
    rest["request"] = json!("rest");
    rest["edits"].as_array_mut().unwrap().retain(|edit| ![1, 5, 10].contains(&edit["id"].as_u64().unwrap()));
    send(&person, &rest);
    assert!(person.ok(SUBMIT).ends_with("PAY-2, PAY-3, PAY-4, PAY-6, PAY-7, PAY-8, PAY-9 changed\n"));
    // What was read can also be a part of the request, for a program that keeps it.
    send(&person, &json!({"request": "text", "edits": [{"id": 9, "description": "New", "was": {"description": "Never there"}}]}));
    person.fails(1, SUBMIT, &["nothing changed", "As it was"]);
    send(&person, &json!({"request": "text", "edits": [{"id": 9, "description": "New", "was": {"description": "As it was"}}]}));
    person.ok(SUBMIT);
    // A mistake that only the new and the old issues have together is named by the names of the request.
    send(
        &person,
        &json!({"request": "loop", "issues": [{"ref": "x", "title": "Loop", "blocked_by": [6]}], "edits": [{"id": 6, "blocked_by": ["@x"]}, {"id": 7, "answers": {"Q3": "?"}}]}),
    );
    let (code, reply) = person.run(SUBMIT);
    assert!(code == 1 && reply.contains("@x") && reply.contains("PAY-7 has no Q3"), "{reply}");
    assert!(!reply.contains("PAY-12"), "a number that nobody has: {reply}");
}

#[test]
fn be_09_no_claim_ends_and_an_agent_decides_nothing_for_a_person() {
    let (world, claude, person) = ten("sqlite");
    let ben = world.joins(&person, "ben", "");
    ben.ok(&["next", "5"]);
    for (edit, why) in [
        (json!({"id": 5, "assignee": "me"}), "ben works on PAY-5"),
        (json!({"id": 5, "state": "backlog"}), "ben works on PAY-5"),
        (json!({"id": 5, "duplicate_of": 6}), "ben works on PAY-5"),
    ] {
        send(&person, &json!({"request": "take", "edits": [edit]}));
        person.fails(1, SUBMIT, &["nothing changed", why, "trk release PAY-5"]);
    }
    for (edit, why) in [
        (json!({"id": 1, "answers": {"Q1": "EUR"}}), "A person must answer it"),
        (json!({"id": 4, "state": "done", "despite": "Fine"}), "only a person accepts"),
    ] {
        send(&claude, &json!({"request": "agent", "edits": [edit]}));
        claude.fails(1, SUBMIT, &["nothing changed", why]);
    }
    assert!(ben.ok(&["show", "5", "--fresh"]).contains("PAY-5 In Progress"));
}

#[test]
fn bu_76_ten_kinds_of_decisions_cost_one_short_reply_instead_of_twelve() {
    let (_world, _claude, person) = ten("sqlite");
    send(&person, &ten_decisions());
    let together = person.ok(SUBMIT).len();
    let (_world, _claude, person) = ten("sqlite");
    let single: &[&[&str]] = &[
        &["new", "Rounding", "--state", "todo", "--blocked-by", "5", "--criterion", "Half cents"],
        &["new", "Rounding of JPY", "--parent", "11"],
        &["answer", "1/Q1", "EUR only"],
        &["set", "2", "--state", "todo", "--comment", "The second half is missing"],
        &["set", "3", "--met", "2", "--state", "done"],
        &["set", "4", "--state", "done", "--despite", "Good enough for now"],
        &["set", "5", "--priority", "urgent"],
        &["set", "6", "--label", "db"],
        &["set", "7", "--milestone", "M1"],
        &["set", "8", "--assignee", "me"],
        &["set", "9", "--blocked-by", "11"],
        &["set", "10", "--description", "As it should be"],
    ];
    let one_by_one: usize = single.iter().map(|args| person.ok(args).len()).sum();
    assert!(together <= 200 && together * 2 < one_by_one, "{together} and {one_by_one} bytes");
}

/// A comment leaves no event, so a repetition stored it again when nothing else in the entry had an effect.
#[test]
fn be_03_a_comment_is_stored_once_also_if_nothing_else_changes() {
    let (world, desk) = start("sqlite");
    let anna = desk.at(desk.folder.clone(), desk.home.clone()).person();
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["set", "1", "--assignee", "anna"]);
    for edit in [json!({"id": 1, "assignee": "anna", "comment": "Mine"}), json!({"id": 2, "comment": "Alone"})] {
        let request = edit["comment"].as_str().unwrap().to_owned();
        let number = edit["id"].to_string();
        write(&anna, &request, &json!([edit]));
        anna.ok(SUBMIT);
        ben.ok(&["comment", &number, "In between"]);
        assert!(anna.ok(SUBMIT).ends_with("already changed\n"));
        let issue: Value = serde_json::from_str(&anna.ok(&["show", &number, "--fresh", "--json", "comments"])).unwrap();
        assert_eq!(issue["comments"].as_array().unwrap().len(), 2, "{issue}");
        assert!(!issue.to_string().contains("request"), "internal evidence: {issue}");
        write(&anna, &request, &json!([{"id": 3, "priority": "high"}]));
        anna.fails(1, SUBMIT, &["was accepted with other edits"]);
    }
    // "me" is somebody else in the request of another member.
    write(&anna, "me", &json!([{"id": 3, "assignee": "me"}]));
    write(&ben, "me", &json!([{"id": 3, "assignee": "me"}]));
    anna.ok(SUBMIT);
    ben.fails(1, SUBMIT, &["was accepted with other edits"]);
}

#[test]
fn be_09_a_part_of_a_claimed_batch_stays_with_it() {
    let (world, desk) = start("sqlite");
    let anna = desk.at(desk.folder.clone(), desk.home.clone()).person();
    let ben = world.joins(&anna, "ben", "claude");
    anna.ok(&["batch", "Both", "1", "2", "--state", "todo"]);
    ben.ok(&["next", "4"]);
    for edit in [json!({"id": 1, "assignee": "anna"}), json!({"id": 2, "state": "backlog"})] {
        write(&anna, "part", &json!([edit]));
        anna.fails(1, SUBMIT, &["ben works on PAY-", "as part of PAY-4", "trk release PAY-4"]);
    }
}

#[test]
fn be_02_a_refusal_names_a_long_text_whole_and_numbers_as_they_were_given() {
    let (world, desk) = start("sqlite");
    let anna = desk.at(desk.folder.clone(), desk.home.clone()).person();
    let ben = world.joins(&anna, "ben", "");
    let long = format!("After PAY-4 comes PAY-5. {}", "A long story. ".repeat(200));
    ben.ok(&["set", "1", "--description", &long]);
    send(&anna, &json!({"request": "long", "issues": [{"ref": "a", "title": "Next"}], "edits": [{"id": 1, "description": "Short"}]}));
    // It is read now, so the same request suffices.
    anna.fails(1, SUBMIT, &["PAY-1: the description", long.trim_end()]);
    assert_eq!(anna.ok(SUBMIT), "PAY-4 Backlog a\nPAY-1 changed\n");
    // Its own text needs no reading again, nor do the points of what it has created.
    send(
        &anna,
        &json!({"request": "again", "issues": [{"ref": "a", "title": "Point", "criteria": ["Works"]}], "edits": [{"id": 1, "description": "Shorter"}]}),
    );
    anna.ok(SUBMIT);
    anna.ok(&["set", "5", "--met", "1"]);
    // PAY-6 would be the number of the new one, but the caller cannot have meant that.
    send(&anna, &json!({"request": "typed", "issues": [{"ref": "a", "title": "New", "blocked_by": [6]}], "edits": [{"id": 6, "priority": "low"}]}));
    anna.fails(1, SUBMIT, &["unknown blocked_by PAY-6", "unknown id PAY-6"]);
    // A sub-issue takes over what its parent gets in the same request.
    send(&anna, &json!({"request": "parent", "issues": [{"ref": "a", "title": "Part", "parent": 2}], "edits": [{"id": 2, "priority": "urgent"}]}));
    anna.ok(SUBMIT);
    assert_eq!(anna.ok(&["show", "6", "--json", "priority"]).trim(), r#"{"priority":1}"#);
}
