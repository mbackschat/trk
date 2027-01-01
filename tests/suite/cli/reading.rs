//! What a session was shown counts for what it may change afterwards, also after a lost reply.
use super::*;

#[test]
fn a_description_changed_by_somebody_else_is_not_overwritten() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--description", "first"]);
    anna.ok(&["show", "1"]);
    ben.ok(&["show", "1"]);
    ben.ok(&["set", "1", "--description", "by ben"]);
    // The copy knows the new text by now, but Anna was never shown it.
    anna.ok(&["ls", "--all", "--fresh"]);
    anna.fails(1, &["set", "1", "--description", "by anna"], &["is not the one you have read", "by ben"]);
    // The refusal has shown it, so no further reading is needed.
    anna.ok(&["set", "1", "--description", "by both"]);
    anna.ok(&["set", "1", "--description", "by both again"]);
}

#[test]
fn cl_24_a_note_refreshes_an_old_copy_and_confirms_new_numbers() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo", "--criterion", "one"]);
    anna.ok(&["next"]);
    ben.ok(&["set", "1", "--criterion", "two"]);
    anna.fails(1, &["note", "1", "--met", "1,2"], &["2 was not in the list", "[ ]2 two"]);
    assert_eq!(anna.ok(&["note", "1", "--met", "1,2"]), "PAY-1 done when 2/2\n");
    ben.ok(&["set", "1", "--criterion", "three"]);
    anna.ok(&["note", "1", "--met", "2"]);
}

#[test]
fn cl_33_cl_27_only_the_criteria_in_the_delivered_projection_set_the_order() {
    for source in [&["show", "2", "1"][..], &["ls", "--all"]] {
        let (_world, anna) = World::new("sqlite");
        anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "EUR"]);
        anna.ok(&["new", "Another"]);
        let selected = [source, &["--json", "name,criteria"]].concat();
        assert!(session(&anna, "observer", &selected).1.contains("EUR"));
        anna.ok(&["set", "1", "--criteria", "EUR\nUSD"]);
        assert_eq!(session(&anna, "observer", &["show", "2", "1", "--json", "title"]).0, 0);
        let (code, reply) = session(&anna, "observer", &["set", "1", "--not-criterion", "1"]);
        assert_eq!(code, 0, "{reply}");
        let remaining: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "criteria"])).unwrap();
        assert_eq!(remaining["criteria"][0]["text"], "EUR", "{source:?}: {remaining}");
    }
}

#[test]
fn cl_24_cl_27_cl_33_bu_16_terminal_members_keep_separate_orders_and_descriptions() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    let anna = anna.person();
    anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "EUR", "--description", "USD only"]);
    anna.ok(&["new", "Other"]);
    let read = anna.ok(&["show", "2", "1", "--json", "number,criteria,description"]);
    ben.ok(&["show", "1"]);
    ben.ok(&["set", "1", "--criteria", "EUR\nUSD", "--description", "Both"]);
    let edit = anna.ok(&["set", "1", "--met", "1"]);
    assert!(edit.contains("[ ]1 EUR  [x]2 USD"), "{edit}");
    assert!(read.len() + edit.len() <= 300, "{read}{edit}");
    anna.fails(1, &["set", "1", "--description", "Checked"], &["Both"]);
    anna.ok(&["set", "1", "--description", "Checked"]);
    ben.fails(1, &["set", "1", "--description", "Revised"], &["Checked"]);
}

#[test]
fn cl_24_cl_33_an_older_terminal_read_invalidates_only_terminal_evidence() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "EUR"]);
    ben.ok(&["show", "1"]);
    assert_eq!(session(&anna, "worker", &["show", "1"]).0, 0);
    let db = pending_db(&anna);
    db.execute_batch(r#"INSERT INTO shown VALUES (1,'','',NULL,'["EUR","USD"]',unixepoch());"#).unwrap();
    for desk in [&anna, &ben] {
        desk.fails(1, &["set", "1", "--met", "1"], &["[ ]1 USD"]);
    }
    assert_eq!(session(&anna, "worker", &["set", "1", "--met", "1"]).0, 0);
    db.execute_batch("UPDATE shown SET at=unixepoch() WHERE issue=1").unwrap();
    anna.fails(1, &["set", "1", "--met", "1"], &["[x]1 USD"]);
    db.execute_batch("INSERT INTO receipts (issue, session, criteria, at) VALUES (1,'','[]',unixepoch());").unwrap();
    anna.fails(1, &["set", "1", "--met", "2"], &["[ ]2 EUR"]);
    db.execute_batch("UPDATE receipts SET at=unixepoch() WHERE issue=1 AND session=''").unwrap();
    anna.fails(1, &["set", "1", "--met", "2"], &["[ ]2 EUR"]);
}

#[test]
fn cl_33_explicit_selection_includes_closed_tasks_without_the_list_limit() {
    let (_world, anna) = World::new("sqlite");
    let issues: Vec<_> = (1..=51).map(|id| json!({"number":id,"state":"done","title":"Closed"})).collect();
    fs::write(anna.folder.join("issues.json"), json!({"issues":issues}).to_string()).unwrap();
    anna.ok(&["import", "issues.json"]);
    let ids = (1..=51).rev().map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let selected: Vec<Value> = serde_json::from_str(&anna.ok(&["show", &ids, "--json", "number"])).unwrap();
    assert_eq!(selected, (1..=51).rev().map(|n| json!({"number":n})).collect::<Vec<_>>());
    let docs = anna.ok(&["show", "51", "50", "--markdown"]);
    assert!(docs.starts_with("# PAY-51 Closed") && docs.contains("\n# PAY-50 Closed") && !docs.contains("PAY-49"), "{docs}");
    let versions = anna.ok(&["show", "51", "50", "--versions"]);
    assert_eq!(versions, "PAY-51 has no earlier descriptions\nPAY-50 has no earlier descriptions\n");
}

#[test]
fn cl_33_cl_27_only_a_delivered_selection_counts_as_seen() {
    let (_world, anna) = World::new("sqlite");
    for id in ["One", "Two"] {
        anna.ok(&["new", id, "--state", "todo", "--description", "Use EUR"]);
    }
    let worker = |args: &[&str]| session(&anna, "worker", args);
    assert_eq!(worker(&["next", "1", "--json", "name"]).0, 0);
    assert_eq!(worker(&["next", "2", "--json", "name"]).0, 0);
    assert_eq!(worker(&["show", "1", "2", "--json", "number,criteria"]).0, 0);
    let writer = crate::kit::unreadable();
    let read = ["show", "1", "2", "--json", "description"];
    let lost = anna.command(&read).env("TRK_SESSION", "worker").stdout(writer).output().unwrap();
    assert!(lost.status.success());
    assert_eq!(worker(&["show", "1", "9", "--json", "description"]).0, 1);
    let check = ["finish", "1", "Checked"];
    let (code, refusal) = worker(&check);
    assert!(code == 1 && refusal.contains("Use EUR"), "{refusal}");
    assert_eq!(worker(&read).0, 0);
    assert_eq!(worker(&["finish", "2", "Checked"]).0, 0);
}

#[test]
fn cl_24_cl_32_a_concurrent_change_before_delivery_cannot_redirect_a_corrective_retry() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "USD"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "In progress"]);
    ben.ok(&["set", "1", "--criterion", "EUR"]);

    // The correction exists before the queued note is shared. Let a rival edit win that publication.
    let remote = world.root.0.join("remote.git");
    let hook = remote.join("hooks/pre-receive");
    let gate = remote.join("awaited");
    let release = remote.join("continue");
    program(&hook, "#!/bin/sh\nif mkdir awaited 2>/dev/null; then\n i=0\n while [ ! -f continue ] && [ $i -lt 600 ]; do sleep 0.05; i=$((i+1)); done\nfi\n");
    let mut child = anna.command(&["finish", "1", "Verified", "--met", "1"]).spawn().unwrap();
    let start = Instant::now();
    while !gate.exists() {
        assert!(start.elapsed() < Duration::from_secs(30) && child.try_wait().unwrap().is_none(), "the waiting note was not shared");
        std::thread::sleep(Duration::from_millis(20));
    }
    ben.ok(&["set", "1", "--criteria", "USD\nJPY"]);
    fs::write(release, "").unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    let reply = String::from_utf8(output.stdout).unwrap();
    assert!(reply.contains("EUR") && reply.contains("--met 1,2") && !reply.contains("JPY"), "{reply}");
    anna.fails(1, &["finish", "1", "Verified", "--met", "1,2"], &["EUR", "gone", "JPY"]);
    let stored = ben.ok(&["show", "1", "--fresh"]);
    assert!(stored.contains("[ ]1 USD") && stored.contains("[ ]2 JPY") && stored.contains("In progress"), "{stored}");
    anna.ok(&["finish", "1", "Verified JPY", "--met", "1,2"]);
}

#[test]
fn cl_24_cl_32_a_lost_refusal_cannot_approve_a_later_addition() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "USD"]);
    anna.ok(&["next"]);
    let attempt = ["finish", "1", "Verified", "--met", "1,2"];
    let writer = crate::kit::unreadable();
    let status = anna.command(&attempt).stderr(writer.try_clone().unwrap()).stdout(writer).status().unwrap();
    assert_eq!(status.code(), Some(1));
    ben.ok(&["set", "1", "--criterion", "JPY"]);
    anna.fails(1, &attempt, &["2", "JPY"]);
    assert_eq!(ben.ok(&["show", "1", "--fresh"]).matches("[ ]").count(), 2);
    anna.ok(&attempt);
}

#[test]
fn cl_24_cl_32_bu_15_an_undelivered_first_order_cannot_approve_a_later_addition() {
    for verb in ["finish", "note", "set"] {
        let (_world, anna) = World::new("sqlite");
        anna.ok(&["new", "Refund", "--state", "todo"]);
        let work = |args: &[&str]| session(&anna, "worker", args);
        assert_eq!(work(&["next", "1", "--json", "name"]).0, 0);
        let mut attempt = vec![verb, "1"];
        if verb == "finish" {
            attempt.push("Checked");
        }
        attempt.extend(["--met", "1"]);
        let writer = crate::kit::unreadable();
        let status = anna.command(&attempt).env("TRK_SESSION", "worker").stderr(writer.try_clone().unwrap()).stdout(writer).status().unwrap();
        assert_eq!(status.code(), Some(1));
        anna.ok(&["set", "1", "--criterion", "JPY"]);
        let (code, refusal) = work(&attempt);
        assert!(code == 1 && refusal.contains("1 JPY") && refusal.len() <= 150, "{verb} {refusal}");
        let before = anna.ok(&["show", "1", "--fresh"]);
        assert!(before.contains("In Progress") && before.contains("[ ]1 JPY"), "{before}");
        assert_eq!(work(&attempt).0, 0);
        assert!(work(&["show", "1"]).1.contains("[x]1 JPY"));
    }
}

#[test]
fn cl_24_cl_33_new_part_news_is_a_read_only_on_delivery() {
    for lost in [false, true] {
        let (_world, anna) = World::new("sqlite");
        anna.ok(&["new", "Print", "--state", "todo", "--criterion", "USD", "--criterion", "EUR"]);
        anna.ok(&["batch", "Currency", "1", "--state", "todo"]);
        let work = |args: &[&str]| session(&anna, "worker", args);
        assert_eq!(work(&["show", "1"]).0, 0);
        anna.ok(&["set", "1", "--criteria", "EUR\nUSD", "--description", "New instructions"]);
        assert_eq!(work(&["next", "2", "--json", "name"]).0, 0);
        let note = ["note", "2", "Working"];
        if lost {
            let writer = crate::kit::unreadable();
            assert!(anna.command(&note).env("TRK_SESSION", "worker").stdout(writer).status().unwrap().success());
        }
        let (code, news) = work(&note);
        assert!(code == 0 && news.contains("new in this batch: PAY-1") && news.contains("1 EUR"), "{lost} {news}");
        assert_eq!(work(&["note", "1", "--met", "1"]).0, 0);
        let seen = anna.ok(&["show", "1"]);
        assert!(seen.contains("[x]1 EUR  [ ]2 USD"), "{seen}");
        assert_eq!(work(&["finish", "1", "Printed", "--met", "2"]).0, 0);
    }
}

#[test]
fn cl_24_a_plan_number_error_cannot_change_criterion_order() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "USD", "--criterion", "JPY"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--plan", "JPY", "--plan", "USD"]);
    ben.ok(&["set", "1", "--criteria", "JPY\nUSD"]);
    anna.fails(1, &["note", "1", "--tick", "3"], &["plan", "1 JPY"]);
    anna.ok(&["note", "1", "--met", "1"]);
    let stored = anna.ok(&["show", "1"]);
    assert!(stored.contains("done when: [ ]1 JPY  [x]2 USD"), "{stored}");
}

#[test]
fn cl_33_an_offline_miss_cannot_be_reported_as_absent() {
    let (mut world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Cached"]);
    ben.ok(&["new", "Unseen"]);
    drop(world.server.take());
    for args in [&["show", "2"][..], &["show", "2", "--fresh", "--json", "name"], &["show", "1", "2"], &["show", "2", "1", "--fresh"], &["impact", "2"]] {
        let (exit, reply) = anna.run(args);
        assert!(exit == 3 && !reply.contains("does not exist") && !reply.contains("Cached"), "{args:?} {exit} {reply}");
    }
    assert!(anna.ok(&["show", "1", "--fresh"]).contains("not reachable"));
}

#[test]
fn is_06_cl_33_a_lost_show_cannot_acknowledge_a_new_holder_or_comments() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    assert_eq!(session(&anna, "a", &["next"]).0, 0);
    assert_eq!(session(&anna, "c", &["show", "1"]).0, 0);
    let take = ["next", "1", "--take-over"];
    assert_eq!(session(&anna, "b", &take).0, 0);
    anna.ok(&["comment", "1", "New information"]);
    for who in ["b", "c"] {
        let writer = crate::kit::unreadable();
        let lost = anna.command(&["show", "1"]).env("TRK_SESSION", who).stdout(writer).output().unwrap();
        assert!(lost.status.success());
    }
    let (_, news) = session(&anna, "b", &["note", "1", "Work"]);
    assert!(news.contains("New information"), "{news}");
    assert_eq!(session(&anna, "c", &take).0, 1);
}

#[test]
fn ew_09_tr_08_st_13_neither_inspection_nor_publication_consumes_a_newer_pending_format() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Local only", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["note", "1", "Keep this"]);
    let db = pending_db(&anna);
    let count = || db.query_row("SELECT COUNT(*) FROM notes", [], |row| row.get::<_, i64>(0)).unwrap();
    assert_eq!(count(), 1);
    db.execute_batch("PRAGMA user_version=99").unwrap();
    for cmd in [&["upgrade"][..], &["comment", "1", "Deliver"], &["note", "1", "More"]] {
        anna.fails(1, cmd, &["pending", "another version", "Keep"]);
        assert_eq!(count(), 1);
    }
    db.execute_batch("PRAGMA user_version=2").unwrap();
    anna.ok(&["comment", "1", "Deliver"]);
    assert_eq!(count(), 0);
    assert_eq!(anna.ok(&["show", "1", "--notes", "--fresh"]).matches("Keep this").count(), 1);
}

#[test]
fn cl_31_cl_24_cl_27_legacy_rows_cannot_approve_an_unseen_description_or_point() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "Use EUR"]);
    anna.ok(&["new", "Second", "--criterion", "USD", "--criterion", "JPY"]);
    let worker = |args: &[&str]| session(&anna, "worker", args);
    assert_eq!(worker(&["next", "1", "--json", "name"]).0, 0);
    assert_eq!(worker(&["show", "2"]).0, 0);
    anna.ok(&["set", "2", "--criteria", "JPY\nUSD"]);
    let db = pending_db(&anna);
    // Previous clients stored all requirements for a projected claim and also before writing a numbered edit to a closed pipe.
    db.execute_batch(
        r#"INSERT INTO shown VALUES (1,'worker','Use EUR',NULL,'[]',unixepoch());
        INSERT INTO shown VALUES (2,'worker','',NULL,'["JPY","USD"]',unixepoch());"#,
    )
    .unwrap();
    let (code, refusal) = worker(&["finish", "1", "Checked"]);
    assert!(code == 1 && refusal.contains("Use EUR"), "{refusal}");
    assert_eq!(worker(&["finish", "1", "Checked"]).0, 0);
    let (code, refusal) = worker(&["set", "2", "--not-criterion", "1"]);
    assert!(code == 1 && refusal.contains("JPY") && refusal.contains("USD"), "{refusal}");
    assert_eq!(worker(&["set", "2", "--not-criterion", "2"]).0, 0);
    let issue: Value = serde_json::from_str(&anna.ok(&["show", "2", "--json", "criteria"])).unwrap();
    assert_eq!(issue["criteria"], json!([{"text":"JPY","done":false}]));
}

#[test]
fn cl_33_cl_24_unconfirmed_output_requires_a_new_read_for_the_whole_selection() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "JPY"]);
    anna.ok(&["new", "Second", "--criterion", "A"]);
    let worker = |args: &[&str]| session(&anna, "worker", args);
    let read = ["show", "1", "2", "--json", "criteria"];
    assert_eq!(worker(&read).0, 0);
    anna.ok(&["set", "1", "--criteria", "JPY\nUSD"]);
    let db = pending_db(&anna);
    db.execute_batch(
        "CREATE TRIGGER lost_receipt BEFORE UPDATE ON receipts WHEN NEW.issue=2 AND NEW.ticket IS NULL BEGIN SELECT RAISE(FAIL,'confirmation failed'); END;",
    )
    .unwrap();
    let (code, reply) = worker(&read);
    assert!(code != 0 && reply.contains("JPY"), "{code} {reply}");
    db.execute_batch("DROP TRIGGER lost_receipt").unwrap();
    let status = anna.ok(&["upgrade", "--details"]);
    assert!(status.contains("2 interrupted replies") && !status.contains("JPY"), "{status}");
    for issue in ["1", "2"] {
        let (code, reason) = worker(&["set", issue, "--not-criterion", "1"]);
        assert!(code == 1 && reason.contains("trk show"), "{code} {reason}");
    }
    assert_eq!(worker(&read).0, 0);
    assert_eq!(worker(&["set", "1", "--not-criterion", "1"]).0, 0);
    let left: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "criteria"])).unwrap();
    assert_eq!(left["criteria"], json!([{"text":"USD","done":false}]));
}

#[test]
fn cl_33_cl_24_unwritable_evidence_must_not_approve_an_old_numbering() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--criterion", "USD", "--criterion", "EUR"]);
    anna.ok(&["new", "Other"]);
    let selection = ["show", "1", "2", "--json", "criteria"];
    assert_eq!(session(&anna, "observer", &selection).0, 0);
    anna.ok(&["set", "1", "--criteria", "EUR\nUSD"]);
    let db = pending_db(&anna);
    db.execute_batch("CREATE TRIGGER reject_read BEFORE INSERT ON receipts WHEN NEW.issue=2 BEGIN SELECT RAISE(FAIL,'cannot record selection'); END;").unwrap();
    let output = anna.command(&selection).env("TRK_SESSION", "observer").output().unwrap();
    assert!(!output.status.success() && output.stdout.is_empty(), "{output:?}");
    db.execute_batch("DROP TRIGGER reject_read").unwrap();
    assert_eq!(session(&anna, "observer", &["set", "1", "--not-criterion", "1"]).0, 0);
    let left: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "criteria"])).unwrap();
    assert_eq!(left["criteria"][0]["text"], "EUR");
}

#[test]
fn is_06_cl_33_bu_16_a_partial_legacy_read_cannot_hide_a_later_claim() {
    for legacy in
        ["INSERT INTO shown VALUES (1,'',NULL,NULL,'[]',unixepoch())", "INSERT INTO receipts (issue,session,criteria,at) VALUES (1,'','[]',unixepoch())"]
    {
        let (_world, anna) = World::new("sqlite");
        let anna = anna.person();
        anna.ok(&["new", "Refund", "--state", "todo"]);
        assert_eq!(session(&anna, "first", &["next"]).0, 0);
        assert!(anna.ok(&["impact", "1"]).contains("anna"));
        assert_eq!(session(&anna, "second", &["next", "1", "--take-over"]).0, 0);
        pending_db(&anna).execute_batch(legacy).unwrap();
        let (code, reply) = anna.run(&["next", "1", "--take-over"]);
        assert!(code == 1 && reply.contains("another session has claimed PAY-1"), "{reply}");
        assert!(reply.len() <= 256, "{reply}");
        assert_eq!(session(&anna, "second", &["note", "1", "Still working"]).0, 0);
        anna.ok(&["next", "1", "--take-over"]);
    }
}

/// SQL used by 92d6ce5. A second reservation following an interrupted reply drops the previous description.
fn old_partial_reply(db: &rusqlite::Connection) {
    for ticket in ["lost", "partial"] {
        db.execute(
            "INSERT INTO receipts (issue,session,run,criteria,at,ticket) VALUES (1,'worker',NULL,NULL,unixepoch(),?1)
             ON CONFLICT DO UPDATE SET
               description=CASE WHEN ticket IS NULL THEN description END,
               criteria=CASE WHEN ticket IS NULL THEN criteria ELSE '[]' END,
               run=CASE WHEN ticket IS NULL THEN run ELSE '' END, at=excluded.at, ticket=excluded.ticket
             WHERE ticket IS NOT excluded.ticket",
            [ticket],
        )
        .unwrap();
    }
    db.execute_batch(
        "UPDATE receipts SET description=coalesce(NULL,description), run=coalesce('r',run), criteria=coalesce(NULL,criteria)
             WHERE issue=1 AND session='worker' AND ticket='partial';
        UPDATE receipts SET ticket=NULL WHERE session='worker' AND ticket='partial';",
    )
    .unwrap();
}

fn old_receipt(stage: &str) {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    let worker = |args: &[&str]| session(&anna, "worker", args);
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "USD"]);
    if stage == "mixed projection" {
        assert_eq!(worker(&["next", "--json", "name"]).0, 0);
    } else {
        assert!(worker(&["next"]).1.contains("USD"));
    }
    let db = pending_db(&anna);
    if stage == "mixed projection" {
        db.execute_batch("INSERT INTO receipts (issue, session, at, ticket, pending_text) VALUES (1,'worker',unixepoch(),'projection',0);").unwrap();
    }
    if stage == "original" {
        db.execute_batch("DROP TABLE receipts;
              CREATE TABLE receipts (issue INTEGER, session TEXT, description TEXT, run TEXT, criteria TEXT, at INTEGER NOT NULL, ticket TEXT, PRIMARY KEY (issue, session));
              INSERT INTO receipts VALUES (1,'worker','USD',NULL,'[]',unixepoch(),NULL);
              PRAGMA user_version=1;").unwrap();
    } else if stage == "intermediate" {
        db.execute_batch("DROP TRIGGER IF EXISTS interrupted_text; PRAGMA user_version=2;").unwrap();
    }
    old_partial_reply(&db);
    drop(db);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--description", ""]);
    let (code, refusal) = worker(&["finish", "1", "Paid"]);
    assert!(code == 1 && refusal.contains("empty") && refusal.len() <= 256, "{stage}: {code} {refusal}");
    assert!(ben.ok(&["show", "1", "--fresh", "--json", "state"]).contains("In Progress"));
    assert_eq!(worker(&["finish", "1", "Verified removal"]).0, 0);
}

#[test]
fn cl_27_bu_16_st_13_old_full_confirmation_retains_the_original_handover_budget() {
    let (_world, anna) = World::new("sqlite");
    let worker = |args: &[&str]| session(&anna, "worker", args);
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "USD"]);
    assert!(worker(&["next"]).1.contains("USD"));
    let db = pending_db(&anna);
    old_partial_reply(&db);
    // A delivered full read by 92d6ce5 writes the description but knows no uncertainty column.
    db.execute_batch(
        "UPDATE receipts SET ticket='another' WHERE issue=1 AND session='worker';
        UPDATE receipts SET description='USD', criteria='[]' WHERE issue=1 AND session='worker' AND ticket='another';
        UPDATE receipts SET ticket=NULL WHERE session='worker' AND ticket='another';",
    )
    .unwrap();
    let (code, reply) = worker(&["finish", "1", "Checked"]);
    assert_eq!((code, reply.trim()), (0, "PAY-1 Review"));
}

#[test]
fn cl_27_bu_16_st_13_old_partial_reply_original() {
    old_receipt("original");
}

#[test]
fn cl_27_bu_16_st_13_old_partial_reply_intermediate() {
    old_receipt("intermediate");
}

#[test]
fn cl_27_bu_16_st_13_old_partial_reply_mixed() {
    old_receipt("mixed");
    old_receipt("mixed projection");
}

#[test]
fn cl_27_cl_33_bu_16_an_interrupted_description_cannot_approve_an_unseen_removal() {
    for field in ["runs", "criteria"] {
        let (_world, anna) = World::new("sqlite");
        let worker = |args: &[&str]| session(&anna, "worker", args);
        anna.ok(&["new", "Refund", "--state", "todo", "--description", "USD"]);
        assert!(worker(&["next"]).1.contains("USD"));
        let db = pending_db(&anna);
        db.execute("UPDATE receipts SET ticket=?1 WHERE issue=1 AND session='worker'", [uuid::Uuid::new_v4().to_string()]).unwrap();
        anna.ok(&["set", "1", "--description", ""]);
        assert_eq!(worker(&["show", "1", "--json", field]).0, 0);
        let (code, refusal) = worker(&["finish", "1", "Paid"]);
        assert!(code == 1 && refusal.contains("empty") && refusal.len() <= 256, "{field}: {code} {refusal}");
        assert!(anna.ok(&["show", "1", "--json", "state"]).contains("In Progress"));
        assert_eq!(worker(&["finish", "1", "Reviewed the removal"]).0, 0);
    }
}

#[test]
fn cl_31_st_12_an_empty_guard_cannot_consume_a_legacy_release() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    anna.ok(&["new", "Refund", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    crate::retry::unread(&anna, &["release", "1"]);
    let copies = anna.home.join("data/trk/copies");
    let folder = fs::read_dir(&copies).unwrap().next().unwrap().unwrap().path().join("attempts");
    let pending = fs::read_dir(&folder).unwrap().next().unwrap().unwrap().path();
    let (_, id) = pending.file_name().unwrap().to_str().unwrap().split_once('_').unwrap();
    // Captured with the earlier executable for the terminal member anna (ST-12).
    let previous = folder.join(format!("00d47db603a5824c_{id}"));
    fs::rename(pending, &previous).unwrap();
    fs::write(&previous, "main").unwrap();
    anna.ok(&["next", "1"]);
    anna.fails(2, &["release", "1", "--run", ""], &["--run needs an ID"]);
    assert!(previous.exists());
    assert!(anna.ok(&["release", "1"]).contains("already stored"));
    anna.ok(&["note", "1", "Still here"]);
    assert!(!previous.exists());
}

#[test]
fn cl_24_cl_27_bu_09_an_interrupted_finish_can_deliver_its_own_correction() {
    for plain_note in [false, true] {
        let (world, anna) = World::new("sqlite");
        let ben = world.joins(&anna, "ben", "");
        let worker = |args: &[&str]| session(&anna, "worker", args);
        anna.ok(&["new", "Tax", "--state", "todo", "--description", "USD", "--criterion", "First"]);
        assert!(worker(&["next"]).1.contains("USD"));
        let db = pending_db(&anna);
        db.execute("UPDATE receipts SET ticket=?1 WHERE issue=1 AND session='worker'", [uuid::Uuid::new_v4().to_string()]).unwrap();
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--description", "", "--criteria", "Second"]);
        if plain_note {
            let (code, noted) = worker(&["note", "1", "Kept progress"]);
            assert!(code == 0 && noted.contains("noted") && noted.len() <= 40, "{code} {noted}");
        }
        let (code, refusal) = worker(&["finish", "1", "Done", "--met", "1"]);
        assert!(
            code == 1 && refusal.contains("empty") && refusal.contains("Second") && !refusal.contains("trk show") && refusal.len() <= 200,
            "{code} {refusal}"
        );
        assert!(ben.ok(&["show", "1", "--fresh"]).contains("In Progress"));
        assert_eq!(worker(&["finish", "1", "Corrected", "--met", "1"]).0, 0);
        if plain_note {
            assert_eq!(ben.ok(&["show", "1", "--fresh", "--notes"]).matches("Kept progress").count(), 1);
        }
    }
}

#[test]
fn cl_24_bu_09_plain_progress_needs_no_read_after_an_interrupted_reply() {
    let (_world, anna) = World::new("sqlite");
    let worker = |args: &[&str]| session(&anna, "worker", args);
    anna.ok(&["new", "Tax", "--state", "todo", "--criterion", "USD"]);
    assert_eq!(worker(&["next"]).0, 0);
    pending_db(&anna).execute("UPDATE receipts SET ticket=?1 WHERE issue=1 AND session='worker'", [uuid::Uuid::new_v4().to_string()]).unwrap();
    let (code, noted) = worker(&["note", "1", "Progress"]);
    assert!(code == 0 && noted.trim() == "PAY-1 noted", "{code} {noted}");
    let (code, wrong) = worker(&["note", "1", "--met", "1"]);
    assert!(code == 1 && wrong.contains("USD") && wrong.contains("(empty)") && !wrong.contains("trk show") && wrong.len() <= 160, "{code} {wrong}");
    assert_eq!(worker(&["note", "1", "--met", "1"]).0, 0);
    assert_eq!(worker(&["finish", "1", "Verified"]).0, 0);
}

#[test]
fn cl_26_numbered_edits_use_only_the_last_delivered_order() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "A", "--criterion", "B"]);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--criteria", "B\nA"]);
    let mark = ["set", "1", "--met", "1"];
    crate::retry::unread(&anna, &mark);
    let receipt = anna.ok(&mark);
    assert!(receipt.contains("already stored") && !receipt.contains("]1 B"), "{receipt}");
    anna.ok(&["set", "1", "--not-criterion", "1"]);
    let stored = anna.ok(&["show", "1", "--json", "criteria"]);
    let left: Value = serde_json::from_str(&stored).unwrap();
    assert_eq!(left["criteria"][0]["text"], "B", "{stored}");
    assert_eq!(left["criteria"].as_array().unwrap().len(), 1);
}

#[test]
fn a_description_another_session_was_shown_does_not_count_as_read() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--description", "v1"]);
    session(&anna, "A", &["show", "1"]);
    ben.ok(&["show", "1"]);
    ben.ok(&["set", "1", "--description", "v1 and ben's"]);
    session(&anna, "B", &["show", "1", "--fresh"]);
    // C has never seen any.
    for id in ["A", "C"] {
        let (code, reply) = session(&anna, id, &["set", "1", "--description", "v1 and more"]);
        assert!(code == 1 && reply.ends_with("v1 and ben's\n"), "{id}: {reply}");
    }
    assert_eq!(session(&anna, "A", &["set", "1", "--description", "all of it"]).0, 0);
    // Whoever writes an issue knows what it says.
    session(&anna, "C", &["new", "b", "--description", "one"]);
    assert_eq!(session(&anna, "C", &["set", "2", "--description", "two"]).0, 0);
}

#[test]
fn cl_27_an_unread_claim_does_not_authorize_handover() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["new", "Refunds", "--state", "todo", "--description", "Use JPY"]);
    crate::retry::unread(&anna, &["next", "1"]);
    anna.fails(1, &["finish", "1", "Sent"], &["Use JPY"]);
}

#[test]
fn cl_27_a_selected_claim_field_does_not_read_an_omitted_description() {
    let (_world, anna) = World::new("sqlite");
    let call = |args: &[&str]| anna.command(args).env("TRK_SESSION", "worker").output().unwrap();
    anna.ok(&["new", "Refund", "--state", "todo", "--description", "Use USD"]);
    let claim = call(&["next", "--json", "name"]);
    assert!(claim.status.success() && !String::from_utf8_lossy(&claim.stdout).contains("USD"));
    let refused = call(&["finish", "1", "Sent"]);
    assert_eq!(refused.status.code(), Some(1), "{refused:?}");
    assert!(String::from_utf8_lossy(&refused.stdout).contains("Use USD"));
    anna.ok(&["set", "1", "--description", ""]);
    let removed = call(&["finish", "1", "Sent USD"]);
    assert_eq!(removed.status.code(), Some(1), "{removed:?}");
    assert!(String::from_utf8_lossy(&removed.stdout).contains("empty"), "{removed:?}");
    assert!(call(&["finish", "1", "Confirmed removal"]).status.success());
}

#[test]
fn cl_27_a_lost_refusal_never_acknowledges_changed_work() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    anna.ok(&["next"]);
    ben.ok(&["set", "1", "--description", "Only EUR"]);
    let finish = ["finish", "1", "USD"];
    let failed = anna.command(&finish).stdout(crate::kit::unreadable()).stderr(crate::kit::unreadable()).status().unwrap();
    assert_eq!(failed.code(), Some(1));
    anna.fails(1, &finish, &["Only EUR"]);
    assert!(anna.ok(&["finish", "1", "EUR"]).contains("Review"));
}
