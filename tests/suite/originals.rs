//! Duplicate paths, repair and their offline reply budget, RE-01, RP-04 and BU-41.

use crate::{
    cli::{Desk, World},
    kit::{LIMIT, Team, command, git},
    repair::{tamper, tracker_file},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};
use trk::{
    rules::{self, Context, Edit, New, Time, Tracker},
    storage::Change,
    tracker::{Copy, Decision, Failure, run},
};

fn snapshot(path: &Path) -> (i64, BTreeMap<String, Value>) {
    let db = rusqlite::Connection::open(path).unwrap();
    let revision = db.query_row("SELECT max(n) FROM commands", [], |row| row.get(0)).unwrap();
    let mut query = db.prepare("SELECT path, record FROM records").unwrap();
    let rows = query.query_map([], |row| Ok((row.get(0)?, row.get::<_, Option<String>>(1)?))).unwrap();
    let records = rows.map(|row| {
        let (path, record) = row.unwrap();
        (path, record.map_or(Value::Null, |text| serde_json::from_str(&text).unwrap()))
    });
    (revision, records.collect())
}

/// The shared revision and what it holds, for every backend.
fn stored(world: &World, desk: &Desk) -> (String, BTreeMap<String, Value>) {
    if world.kind != "git" {
        let (revision, records) = snapshot(&tracker_file(world));
        return (revision.to_string(), records);
    }
    let revision = git(&world.root.0.join("remote.git"), &["rev-parse", "trk"]);
    let issues = desk.ok(&["ls", "--all", "--fresh", "--json", "number,title,state,duplicate_of,related,updated,history"]);
    let issues: Vec<Value> = serde_json::from_str(&issues).unwrap();
    (revision, issues.into_iter().map(|issue| (format!("issues/{}", issue["number"]), issue)).collect())
}

fn shows_cycle(reply: &str, nodes: &[&str]) {
    let path = reply.replace('→', "->");
    assert!(reply.to_ascii_lowercase().contains("duplicate"), "{reply}");
    assert!(
        (0..nodes.len()).any(|start| {
            let cycle = (start..=start + nodes.len()).map(|i| nodes[i % nodes.len()]).collect::<Vec<_>>().join(" -> ");
            path.contains(&cycle)
        }),
        "{reply}"
    );
}

#[test]
fn re_01_bu_41_one_refusal_and_one_correction_keep_every_other_duplicate_edge() {
    for kind in ["sqlite", "server"] {
        let (world, desk) = World::new(kind);
        for (title, state) in [("One", "todo"), ("Two", "todo"), ("Three", "canceled"), ("Four", "todo"), ("Five", "todo")] {
            desk.ok(&["new", title, "--state", state]);
        }
        desk.ok(&["set", "2", "4", "--duplicate-of", "3"]);
        let mark = ["set", "1", "--duplicate-of", "2"];
        let success = "PAY-1 Duplicate  One\nduplicate of PAY-2 Duplicate\n";
        assert_eq!(desk.ok(&mark), success);
        let before = stored(&world, &desk);
        assert_eq!(desk.ok(&mark), success);
        assert_eq!(stored(&world, &desk), before);

        desk.fails(1, &["set", "3", "--duplicate-of", "3"], &["itself"]);
        desk.fails(1, &["set", "3", "--duplicate-of", "99"], &["PAY-99"]);
        let (code, mutual) = desk.run(&["set", "2", "--duplicate-of", "1"]);
        assert_eq!(code, 1, "{mutual}");
        shows_cycle(&mutual, &["PAY-1", "PAY-2"]);
        assert_eq!(stored(&world, &desk), before);

        let (code, refusal) = desk.run(&["set", "3", "--duplicate-of", "1"]);
        assert_eq!(code, 1, "{refusal}");
        shows_cycle(&refusal, &["PAY-1", "PAY-2", "PAY-3"]);
        assert!(refusal.contains("--duplicate-of") && refusal.len() <= 220, "{refusal}");
        assert_eq!(stored(&world, &desk), before);
        assert_eq!(desk.ok(&["set", "3", "--duplicate-of", "5"]), "PAY-3 Duplicate  Three\nduplicate of PAY-5 Todo\n");
        let (_, after) = stored(&world, &desk);
        assert_eq!(after["issues/3"]["duplicate_of"], 5);
        for path in ["issues/1", "issues/2", "issues/4", "issues/5", "tracker"] {
            assert_eq!(after.get(path), before.1.get(path), "{path}");
        }
        assert!(desk.ok(&["doctor"]).starts_with("no problems in 5 issues"));
    }
}

#[test]
fn re_01_bu_41_a_configured_duplicate_state_requires_an_original_on_every_submission() {
    for kind in ["sqlite", "server"] {
        let (world, desk) = World::new(kind);
        desk.ok(&["new", "Original", "--state", "todo"]);
        tamper(&world, "tracker", |text| {
            let mut tracker: Value = serde_json::from_str(&text).unwrap();
            tracker["states"].as_array_mut().unwrap().push(json!({"key":"covered","name":"Already Covered","category":"duplicate","actor":"nobody"}));
            Some(tracker.to_string())
        });
        let before = stored(&world, &desk);
        let plan = json!({"request":"covered","issues":[
            {"ref":"independent","title":"Independent"},
            {"ref":"covered","title":"Redundant","state":"covered"}
        ]});
        fs::write(desk.folder.join("covered.json"), plan.to_string()).unwrap();

        let commands = [
            &["new", "Redundant", "--state", "covered"][..],
            &["set", "1", "--state", "Already Covered"],
            &["create-many", "covered.json", "--check"],
            &["create-many", "covered.json"],
        ];
        let replies = commands.map(|args| desk.run(args));
        assert!(replies.iter().all(|(code, _)| *code == 1), "{replies:?}");
        for (args, (_, reply)) in commands.into_iter().zip(replies) {
            assert!(reply.contains("--duplicate-of") && reply.len() <= 220, "{args:?}: {reply}");
        }
        assert_eq!(stored(&world, &desk), before);
    }
}

#[test]
fn re_01_import_and_preview_refuse_invalid_paths_atomically() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "Original", "--state", "canceled"]);
    let file = tracker_file(&world);
    let before = snapshot(&file);
    let write = |targets: &[u64]| {
        let mut issues = vec![json!({"number":5,"title":"Independent","state":"done"})];
        issues.extend(targets.iter().enumerate().rev().map(|(i, target)| {
            let number = i + 2;
            json!({"number":number,"title":format!("Imported {number}"),"state":"duplicate","duplicate_of":target})
        }));
        fs::write(desk.folder.join("originals.json"), json!({"issues":issues}).to_string()).unwrap();
    };
    let preview = ["import", "originals.json", "--check"];
    let commit = ["import", "originals.json"];
    let refuses = |targets: &[u64], diagnostic: &dyn Fn(&str)| {
        write(targets);
        for args in [&preview[..], &commit] {
            let (code, reply) = desk.run(args);
            assert_eq!(code, 1, "{args:?}: {reply}");
            diagnostic(&reply);
            assert_eq!(snapshot(&file), before);
        }
    };
    refuses(&[3, 2], &|reply| shows_cycle(reply, &["PAY-2", "PAY-3"]));
    refuses(&[3, 4, 2], &|reply| shows_cycle(reply, &["PAY-2", "PAY-3", "PAY-4"]));
    refuses(&[2], &|reply| assert!(reply.contains("itself"), "{reply}"));
    refuses(&[3, 99], &|reply| assert!(reply.contains("PAY-3") && reply.contains("PAY-99"), "{reply}"));

    write(&[1, 2, 2]);
    assert_eq!(desk.ok(&preview), "4 issues and 0 milestones can be imported\n");
    assert_eq!(snapshot(&file), before);
    assert_eq!(desk.ok(&commit), "4 issues and 0 milestones imported\n");
    let (_, after) = snapshot(&file);
    assert_eq!(after["issues/1"], before.1["issues/1"]);
    assert_eq!(after["issues/2"]["duplicate_of"], 1);
    assert_eq!(after["issues/3"]["duplicate_of"], 2);
    assert_eq!(after["issues/4"]["duplicate_of"], 2);
    assert!(desk.ok(&["doctor"]).starts_with("no problems in 5 issues"));
}

#[test]
fn re_01_opposite_edits_from_one_revision_cannot_both_publish() {
    for backend in ["sqlite", "server"] {
        let team = Team::empty(backend);
        let (anna, ben) = (team.open(0), team.open(1));
        anna.create(&[Change::put("tracker", json!(Tracker::new("PAY")))], &command("create")).unwrap();
        let author = Context { now: Time(1_800_000_000), member: "anna".into(), agent: None, machine: "anna-desk".into(), used: Default::default() };
        let rival = Context { member: "ben".into(), machine: "ben-desk".into(), ..author.clone() };
        let mut delayed = Copy::in_memory();
        for title in ["One", "Two"] {
            let issue = New { id: uuid::Uuid::new_v4().to_string(), title: title.into(), ..New::default() };
            run(&*anna, &mut delayed, &command("new"), LIMIT, |copy| rules::create(copy, &author, &issue)).unwrap();
        }
        let mut fast = Copy::in_memory();
        fast.sync(&*ben).unwrap();
        assert_eq!(fast.revision().unwrap(), delayed.revision().unwrap(), "{backend}");
        let delayed_edit = Edit { duplicate_of: Some(2), ..Edit::default() };
        let fast_edit = Edit { duplicate_of: Some(1), ..Edit::default() };
        let late = command("late duplicate");
        let mut decisions = 0;
        let mut winner = None;
        let outcome = run(&*anna, &mut delayed, &late, LIMIT, |copy| {
            decisions += 1;
            let decision = rules::edit(copy, &author, 1, &delayed_edit)?;
            if decisions == 1 {
                assert!(matches!(decision, Decision::Change(..)), "{backend}: {decision:?}");
                // Publish the second client's decision before the first can submit the decision on its old revision.
                let issue = run(&*ben, &mut fast, &command("winning duplicate"), LIMIT, |copy| rules::edit(copy, &rival, 2, &fast_edit)).unwrap();
                assert_eq!(issue.duplicate_of, Some(1));
                winner = Some((fast.revision().unwrap(), fast.records().unwrap()));
            }
            Ok(decision)
        });
        let Err(Failure::Refused(refusal)) = outcome else { panic!("{backend}: {outcome:?}") };
        assert_eq!(decisions, 2, "{backend}");
        shows_cycle(&refusal.reason, &["PAY-1", "PAY-2"]);
        let stored = team.state();
        let records = stored.records().unwrap();
        assert!(records["issues/1"]["duplicate_of"].is_null(), "{backend}");
        assert_eq!(records["issues/2"]["duplicate_of"], 1, "{backend}");
        assert_eq!((stored.revision().unwrap(), records), winner.unwrap(), "{backend}");
        assert_eq!(anna.find(&late.id).unwrap(), None, "{backend}");
    }
}

#[test]
fn re_02_rp_04_doctor_preserves_a_displayed_duplicate_with_no_original() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "Original", "--state", "todo"]);
    desk.ok(&["new", "Redundant", "--state", "todo"]);
    desk.ok(&["set", "2", "--duplicate-of", "1"]);
    tamper(&world, "issues/2", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        issue["state"] = json!("Duplicate");
        issue.as_object_mut().unwrap().remove("duplicate_of");
        Some(issue.to_string())
    });
    let file = tracker_file(&world);
    let before = snapshot(&file);
    let inspection = desk.run(&["doctor"]);
    assert_eq!(snapshot(&file), before);
    let repair = desk.run(&["doctor", "--repair"]);
    assert_eq!([inspection.0, repair.0], [1, 1], "inspection {inspection:?}, repair {repair:?}");
    for (_, reply) in [inspection, repair] {
        assert!(reply.contains("PAY-2") && reply.to_ascii_lowercase().contains("duplicate") && reply.contains("original"), "{reply}");
    }
    assert_eq!(snapshot(&file), before);
}

#[test]
fn re_02_rp_04_doctor_normalizes_a_displayed_duplicate_with_a_valid_original() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "Original", "--state", "todo"]);
    desk.ok(&["new", "Redundant", "--state", "todo"]);
    desk.ok(&["set", "2", "--duplicate-of", "1"]);
    tamper(&world, "issues/2", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        issue["state"] = json!("Duplicate");
        Some(issue.to_string())
    });
    let file = tracker_file(&world);
    let before = snapshot(&file);
    desk.fails(1, &["doctor"], &["PAY-2", "trk doctor --repair"]);
    assert_eq!(snapshot(&file), before);
    let reply = desk.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-2"), "{reply}");
    let (revision, after) = snapshot(&file);
    assert_eq!(revision, before.0 + 1);
    assert_eq!(after["issues/2"]["state"], "duplicate");
    assert_eq!(after["issues/2"]["duplicate_of"], 1);
    assert_eq!(after["issues/2"]["canceled"], before.1["issues/2"]["canceled"]);
    for path in ["issues/1", "tracker"] {
        assert_eq!(after[path], before.1[path], "{path}");
    }
    assert!(desk.ok(&["doctor"]).starts_with("no problems in 2 issues"));
}

#[test]
fn re_01_an_unrecognized_state_does_not_establish_an_original() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "One"]);
    desk.ok(&["new", "Two"]);
    tamper(&world, "issues/2", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        issue["state"] = json!("lost");
        Some(issue.to_string())
    });
    let file = tracker_file(&world);
    let before = snapshot(&file);
    desk.fails(1, &["set", "1", "--duplicate-of", "2"], &["PAY-2", "state", "doctor"]);
    desk.fails(1, &["move", "main", "other", "--backend", "sqlite", "--path", "other.db"], &["PAY-2", "state", "doctor"]);
    assert_eq!(snapshot(&file), before);
}

#[test]
fn re_01_doctor_and_move_preserve_a_damaged_cycle_for_a_person_to_correct() {
    let (world, desk) = World::new("sqlite");
    for (title, state) in [("One", "todo"), ("Two", "todo"), ("Three", "canceled")] {
        desk.ok(&["new", title, "--state", state]);
    }
    desk.ok(&["set", "1", "--duplicate-of", "2"]);
    desk.ok(&["set", "2", "--duplicate-of", "3"]);
    tamper(&world, "issues/3", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        issue["state"] = json!("duplicate");
        issue["duplicate_of"] = json!(1);
        Some(issue.to_string())
    });
    let file = tracker_file(&world);
    let before = snapshot(&file);
    let move_tracker = ["move", "main", "other", "--backend", "sqlite", "--path", "other.db"];
    for args in [&["doctor"][..], &["doctor", "--repair"], &move_tracker] {
        let (code, reply) = desk.run(args);
        assert_eq!(code, 1, "{args:?}: {reply}");
        shows_cycle(&reply, &["PAY-1", "PAY-2", "PAY-3"]);
        assert!(reply.contains("--state todo"), "{args:?}: {reply}");
        assert_eq!(snapshot(&file), before, "{args:?}");
    }
    assert!(!desk.folder.join("other.db").exists());

    // The local copy now holds the damage. Put the original store aside so restore can only use that copy.
    let detached = desk.folder.join("detached.db");
    fs::rename(&file, &detached).unwrap();
    let (code, reply) = desk.run(&["doctor", "--restore"]);
    assert_eq!(code, 1, "{reply}");
    shows_cycle(&reply, &["PAY-1", "PAY-2", "PAY-3"]);
    assert!(!file.exists());
    assert_eq!(snapshot(&detached), before);
    fs::rename(&detached, &file).unwrap();

    assert_eq!(desk.ok(&["set", "2", "--state", "todo"]), "PAY-2 Todo  Two\n");
    assert!(desk.ok(&["doctor"]).starts_with("no problems in 3 issues"));
    let (_, after) = snapshot(&file);
    assert_eq!(after["issues/2"]["state"], "todo");
    assert!(after["issues/2"]["duplicate_of"].is_null());
    for path in ["issues/1", "issues/3", "tracker"] {
        assert_eq!(after[path], before.1[path], "{path}");
    }
}

#[test]
fn re_01_tr_06_bu_41_a_resumed_move_does_not_switch_to_a_destination_with_a_duplicate_cycle() {
    let (world, desk) = World::new("sqlite");
    for title in ["One", "Two", "Three"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    desk.ok(&["set", "1", "--duplicate-of", "2"]);
    desk.ok(&["set", "2", "--duplicate-of", "3"]);
    let source = tracker_file(&world);
    let config = desk.folder.join(".trk/local.toml");
    let original = fs::read(&config).unwrap();
    let move_tracker = ["move", "main", "other", "--backend", "sqlite", "--path", "other.db"];
    desk.ok(&move_tracker);
    // Resume from the configuration a caller keeps if interrupted after the destination is created.
    fs::write(&config, &original).unwrap();
    let closed = snapshot(&source);
    let destination = desk.folder.join("other.db");
    let (_, copied) = snapshot(&destination);
    let mut three = copied["issues/3"].clone();
    three["state"] = json!("duplicate");
    three["duplicate_of"] = json!(1);
    let db = rusqlite::Connection::open(&destination).unwrap();
    assert_eq!(db.execute("UPDATE records SET record = ?1 WHERE path = 'issues/3'", [three.to_string()]).unwrap(), 1);
    drop(db);
    let damaged = snapshot(&destination);

    let (code, reply) = desk.run(&move_tracker);
    assert_eq!(code, 1, "{reply}");
    shows_cycle(&reply, &["PAY-1", "PAY-2", "PAY-3"]);
    assert!(reply.contains("stays closed") && reply.len() <= 220, "{reply}");
    assert_eq!(fs::read(config).unwrap(), original);
    assert_eq!(snapshot(&source), closed);
    assert_eq!(snapshot(&destination), damaged);
}

#[test]
fn re_01_rp_04_bu_41_restore_does_not_accept_a_duplicate_target_stored_under_another_number() {
    let (world, desk) = World::new("sqlite");
    for title in ["Duplicate", "Original", "Unrelated"] {
        desk.ok(&["new", title]);
    }
    desk.ok(&["set", "1", "--duplicate-of", "2"]);
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "issues/3", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        issue["number"] = json!(2);
        Some(issue.to_string())
    });
    // Refresh the last local copy with the damage before losing the tracker itself.
    desk.fails(1, &["doctor"], &["PAY-2"]);
    let file = tracker_file(&world);
    let before = snapshot(&file);
    let detached = desk.folder.join("detached.db");
    fs::rename(&file, &detached).unwrap();

    let (code, reply) = desk.run(&["doctor", "--restore"]);
    assert!(code == 1 && !file.exists(), "{code}: {reply}");
    assert!(reply.contains("PAY-2") && reply.contains("copy") && reply.len() <= 192, "{reply}");
    assert_eq!(snapshot(&detached), before);
}
