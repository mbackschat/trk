//! Durable request identity when the agent retries a creation plan.

use crate::{
    cli::{Desk, World},
    repair::{previous_settings, tamper},
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

const SUBMIT: &[&str] = &["create-many", "plan.json"];
const PREVIEW: &[&str] = &["create-many", "plan.json", "--check"];
const PROJECT: &[&str] = &["create-many", "plan.json", "--json", "number"];

fn write(desk: &Desk, plan: impl AsRef<[u8]>) {
    fs::write(desk.folder.join("plan.json"), plan).unwrap();
}

#[test]
fn bc_03_bc_04_bu_21_a_lost_reply_binds_submitted_intent_but_ignores_object_order() {
    const ORIGINAL: &str = r#"{"request":"receipts","issues":[{"ref":"c","title":"Child","parent":1,"criteria":["One","Two"]},{"ref":"s","title":"Summary"}]}"#;
    const REORDERED: &str = concat!(
        r#"{ "issues": [ { "criteria": ["One","Two"], "parent": 1, "title": "Child", "ref": "c" }, "#,
        r#"{ "title": "Summary", "ref": "s" } ], "request": "receipts" }"#
    );
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Parent"]);
    write(&desk, ORIGINAL);
    unread(&desk, SUBMIT);

    let original: Value = serde_json::from_str(ORIGINAL).unwrap();
    let mut reversed = original.clone();
    reversed["issues"].as_array_mut().unwrap().swap(0, 1);
    let changed = reversed.to_string();
    write(&desk, &changed);
    let (code, refusal) = desk.run(PROJECT);
    assert_eq!(code, 1, "{refusal}");
    assert!(refusal.contains("receipts") && refusal.contains("PAY-2 c") && refusal.contains("PAY-3 s"), "{refusal}");

    write(&desk, REORDERED);
    let reply = desk.ok(PROJECT);
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), json!({"issues":[{"ref":"c","number":2},{"ref":"s","number":3}],"replayed":true}));
    let command_bytes = |args: &[&str]| "trk ".len() + args.join(" ").len();
    let input_bytes = ORIGINAL.len() + changed.len() + REORDERED.len() + command_bytes(SUBMIT) + 2 * command_bytes(PROJECT);
    let reply_bytes = refusal.len() + reply.len();
    assert!(input_bytes <= 512 && reply_bytes <= 256, "{input_bytes} input bytes, {reply_bytes} reply bytes");

    let snapshot = || desk.ok(&["show", "2", "3", "--fresh", "--json", "number,title,criteria,parent,state"]);
    let stored = snapshot();
    for (field, value) in [("criteria", json!(["Two", "One"])), ("state", json!("backlog")), ("parent", json!("1")), ("title", json!("Child "))] {
        let mut changed = original.clone();
        changed["issues"][0][field] = value;
        write(&desk, changed.to_string());
        desk.fails(1, SUBMIT, &["receipts", "PAY-2 c", "PAY-3 s"]);
    }
    assert_eq!(snapshot(), stored);
    assert!(desk.ok(&["new", "Unrelated"]).starts_with("PAY-4 "));
}

#[test]
fn bc_03_bc_04_a_short_retry_checks_later_identities_even_without_allocation_holes() {
    let (world, desk) = World::new("sqlite");
    let plan = json!({"request":"lost-positions","issues":[{"ref":"a","title":"A"},{"ref":"b","title":"B"},{"ref":"c","title":"C"}]});
    write(&desk, plan.to_string());
    desk.ok(SUBMIT);

    // The earlier slots now contain ordinary issues. The last slot's UUID is the only evidence of the original request.
    for path in ["issues/1", "issues/2", "issues/3"] {
        tamper(&world, path, |raw| {
            let mut issue: Value = serde_json::from_str(&raw).unwrap();
            assert!(issue.as_object_mut().unwrap().remove("creation_plan").is_some());
            if path != "issues/3" {
                issue["id"] = json!(uuid::Uuid::new_v4().to_string());
                issue["title"] = json!("Replacement");
            }
            Some(issue.to_string())
        });
    }
    let rows = plan["issues"].as_array().unwrap();
    write(&desk, json!({"request":"lost-positions","issues":&rows[..2]}).to_string());
    for args in [PREVIEW, SUBMIT] {
        desk.fails(1, args, &["lost-positions", "trk doctor"]);
    }
    assert!(desk.ok(&["new", "Unrelated"]).starts_with("PAY-4 "));
}

#[test]
fn bc_03_bc_04_an_unrecognized_or_duplicate_plan_identity_needs_repair_even_with_changed_input() {
    for (field, value) in [("version", json!(255)), ("local", json!("a"))] {
        let (world, desk) = World::new("sqlite");
        let mut plan = json!({"request":"damage","issues":[{"ref":"a","title":"A"},{"ref":"b","title":"B"}]});
        write(&desk, plan.to_string());
        desk.ok(SUBMIT);

        tamper(&world, "issues/2", |raw| {
            let mut issue: Value = serde_json::from_str(&raw).unwrap();
            issue["creation_plan"][field] = value;
            Some(issue.to_string())
        });
        plan["issues"][0]["title"] = json!("Changed");
        write(&desk, plan.to_string());
        for args in [PREVIEW, SUBMIT] {
            desk.fails(1, args, &["damage", "trk doctor"]);
        }
        assert!(desk.ok(&["new", "Unrelated"]).starts_with("PAY-3 "));
    }
}

/// Doctor has nothing to repair in either case, so naming it alone would send the caller in a circle.
#[test]
fn bc_03_bu_44_a_lost_identity_names_the_issue_and_a_way_on() {
    for (kind, accepted) in [("git", false), ("sqlite", false), ("sqlite", true)] {
        let (world, desk) = World::new(kind);
        desk.ok(&["new", "First"]);
        desk.ok(&["new", "Second"]);
        let mut original = Value::Null;
        let mut put = |id: Option<Value>| {
            tamper(&world, "issues/2", |raw| {
                let mut issue: Value = serde_json::from_str(&raw).unwrap();
                original = std::mem::replace(&mut issue["id"], id.unwrap_or_else(|| original.clone()));
                Some(issue.to_string())
            });
        };
        put(Some(json!("repaired-2")));
        write(&desk, r#"{"request":"r","issues":[{"ref":"a","title":"A"}]}"#);
        for args in [PREVIEW, SUBMIT] {
            let (code, reply) = desk.run(args);
            let named = reply.contains("PAY-2, whose original ID is lost") && reply.contains("trk doctor") && reply.contains("trk new");
            assert!(code == 1 && named && reply.len() <= 224, "{} {reply}", reply.len());
        }
        assert!(desk.ok(&["new", "Unrelated"]).starts_with("PAY-3 "));
        let (_, found) = desk.run(&["doctor"]);
        assert!(found.contains("PAY-2"), "{found}");
        if kind == "git" {
            // The branch still has the version with the ID, so nobody has to accept anything.
            desk.fails(1, &["doctor", "--accept-lost", "2"], &["trk doctor --repair"]);
            desk.ok(&["doctor", "--repair"]);
        } else if accepted {
            assert!(found.contains("trk doctor --accept-lost PAY-2"), "{found}");
            desk.fails(1, &["doctor", "--accept-lost", "1"], &["PAY-1 has its ID"]);
            assert_eq!(desk.ok(&["doctor", "--accept-lost", "2"]), "PAY-2 has a new ID\n");
        } else {
            put(None);
        }
        assert!(desk.ok(&["doctor"]).starts_with("no problems"));
        assert!(desk.ok(SUBMIT).starts_with("PAY-4 "), "{kind}");
        assert!(desk.ok(SUBMIT).contains("already created"), "{kind}");
    }
}

/// The issue of the repeated plan itself is damaged. The refusal names it, and accepting the loss does not create a second one.
#[test]
fn bc_03_bu_44_a_repeated_plan_names_its_own_damaged_issue() {
    let (world, desk) = World::new("sqlite");
    write(&desk, r#"{"request":"r","issues":[{"ref":"a","title":"A"},{"ref":"b","title":"B"}]}"#);
    desk.ok(SUBMIT);
    tamper(&world, "issues/2", |raw| {
        let mut issue: Value = serde_json::from_str(&raw).unwrap();
        issue["id"] = json!("repaired-2");
        Some(issue.to_string())
    });
    let (code, reply) = desk.run(SUBMIT);
    assert!(code == 1 && reply.contains("PAY-2") && reply.contains("trk doctor") && reply.len() <= 224, "{reply}");
    desk.ok(&["doctor", "--accept-lost", "2"]);
    assert_eq!(desk.run(SUBMIT).0, 1);
    assert!(!desk.ok(&["ls", "--all"]).contains("PAY-3"));
}

#[test]
fn bc_03_bu_44_a_gap_of_an_older_import_leads_to_the_reviewed_upgrade() {
    let (world, desk) = World::new("sqlite");
    previous_settings(&world);
    fs::write(desk.folder.join("input.json"), json!({"issues":[{"number":9,"title":"Imported","state":"todo"}]}).to_string()).unwrap();
    desk.ok(&["import", "input.json"]);
    write(&desk, r#"{"request":"r","issues":[{"ref":"a","title":"A"}]}"#);
    let (code, reply) = desk.run(SUBMIT);
    assert!(code == 1 && reply.contains("PAY-1 to PAY-8") && reply.contains("trk upgrade --map") && reply.len() <= 224, "{} {reply}", reply.len());

    fs::write(desk.folder.join("map.json"), r#"{"label_groups":[],"unused_after_review":[[1,8]]}"#).unwrap();
    let preview: Value = serde_json::from_str(&desk.ok(&["upgrade", "--map", "map.json", "--json"])).unwrap();
    let backup = world.root.0.join("before.json");
    desk.ok(&["upgrade", "--map", "map.json", "--apply", preview["token"].as_str().unwrap(), "--backup", backup.to_str().unwrap()]);
    assert!(desk.ok(SUBMIT).starts_with("PAY-10 "));
    assert!(desk.ok(SUBMIT).contains("already created"));
}
