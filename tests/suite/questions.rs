//! Questions survive changes to comments, sessions, the claim and review.
use crate::{
    cli::{Desk, World},
    retry::unread,
};
use serde_json::{Value, json};

fn issue(d: &Desk, id: &str) -> Value {
    serde_json::from_str(&d.ok(&["show", id, "--fresh", "--json", "state,questions,criteria,comments,runs"])).unwrap()
}

#[test]
fn is_15_a_duplicate_request_after_takeback_must_not_consume_the_former_claims_progress() {
    let (world, anna) = World::new("server");
    let other = world.joins(&anna, "other", "claude");
    anna.ok(&["new", "Tax", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["note", "1", "Proof from the old claim"]);
    other.ok(&["release", "1"]);
    let ask = ["ask", "1", "--blocking", "Rate?"];
    let result = other.command(&ask).env("TRK_MEMBER", "anna").output().unwrap();
    assert!(result.status.success(), "{result:?}");
    let outcome = anna.run(&ask);
    assert!(outcome.0 == 1 && outcome.1.contains("no longer holds"), "{outcome:?}");
    let task = issue(&other, "1");
    assert_eq!(task["questions"].as_array().unwrap().len(), 1);
    assert_eq!(task["comments"].to_string().matches("Proof from the old claim").count(), 1, "{outcome:?} {task}");
    assert_eq!(task["state"], "Needs Attention");
}
#[test]
fn is_15_bu_30_blocking_a_claim_includes_existing_progress_in_one_conditional_write() {
    use crate::repair::current_records;
    let (world, desk) = World::new("sqlite");
    let ben = world.joins(&desk, "ben", "");
    desk.ok(&["new", "Tax", "--state", "todo", "--criterion", "Print"]);
    desk.ok(&["next"]);
    desk.ok(&["note", "1", "Printed", "--met", "1"]);
    let revision = || current_records(&world).0.parse::<u64>().unwrap();
    let before = revision();
    assert!(desk.ok(&["ask", "1", "--blocking", "Rate?"]).contains("PAY-1/Q1"));
    assert_eq!(revision(), before + 1);
    let task: Value = serde_json::from_str(&ben.ok(&["show", "1", "--fresh", "--json", "criteria,progress,state"])).unwrap();
    assert_eq!(task["criteria"][0]["done"], true);
    assert_eq!(task["progress"]["notes"], json!(["Printed"]));
    assert_eq!(task["state"], "Needs Attention");
}

#[test]
fn is_14_bu_30_a_repeat_with_a_lost_reply_keeps_its_original_question_number() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    let ask = ["ask", "1", "Zone?"];
    anna.ok(&ask);
    unread(&anna, &ask);
    ben.ok(&["answer", "1", "--question", "Q1", "UTC"]);
    let other = world.joins(&anna, "anna-elsewhere", "claude");
    let out = other.command(&ask).env("TRK_MEMBER", "anna").output().unwrap();
    assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("Q2"), "{out:?}");
    let recovered = anna.ok(&ask);
    assert!(recovered.contains("PAY-1/Q1") && !recovered.contains("Q2"), "{recovered}");
    assert_eq!(issue(&ben, "1")["questions"].as_array().unwrap().len(), 2);
}

#[test]
fn is_16_bu_30_reclaiming_a_batch_delivers_decisions_for_parts_that_remained_in_review() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Export"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next", "2"]);
    anna.ok(&["ask", "1", "Zone?"]);
    anna.ok(&["finish", "1", "2", "Exported"]);
    ben.ok(&["answer", "1", "--question", "Q1", "UTC"]);
    ben.ok(&["answer", "2", "Update the docs"]);
    let claim = anna.ok(&["next", "2"]);
    assert!(claim.contains("PAY-1/Q1") && claim.contains("Zone?") && claim.matches("UTC").count() == 1 && claim.len() <= 490, "{claim}");
    assert!(anna.ok(&["finish", "2", "Documented"]).contains("Review"));
}

#[test]
fn is_16_a_late_answer_to_an_already_reviewed_part_does_not_invalidate_its_receipt() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Export"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next", "2"]);
    anna.ok(&["ask", "1", "Zone?"]);
    let finish = ["finish", "1", "Exported"];
    unread(&anna, &finish);
    ben.ok(&["answer", "1", "--question", "Q1", "UTC"]);
    let retry = anna.ok(&finish);
    assert!(retry.contains("Review") && retry.contains("UTC"), "{retry}");
    assert_eq!(issue(&ben, "1")["comments"].as_array().unwrap().len(), 1);
    assert!(anna.ok(&["finish", "2", "Updated"]).contains("Review"));
}

#[test]
fn is_14_is_16_the_queue_validates_its_fields_and_only_full_markdown_delivers_answers() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["ask", "1", "Zone?"]);
    for q in ["0", "Q0", "Q-1", "Q01", "Q1/Q2", "Q+1"] {
        anna.fails(2, &["answer", "1", "--question", q, "UTC"], &["Q1"]);
    }
    anna.fails(2, &["answer", "1", "--revise", "1", "UTC"], &["--question"]);
    anna.fails(2, &["answer", "1", "--question", "Q1", "--revise", "0", "UTC"], &["--revise"]);
    ben.ok(&["answer", "1", "--question", "Q1", "UTC\n## not a new heading"]);
    let doc = anna.ok(&["show", "1", "--fresh", "--markdown"]);
    assert!(doc.contains("PAY-1/Q1") && doc.contains("UTC") && !doc.contains("\n## not a new heading"), "{doc}");
    anna.ok(&["finish", "1", "Updated"]);
}
#[test]
fn is_14_bu_30_retry_identities_and_revisions_survive_a_lost_reply_and_newer_answers() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Tax", "--state", "todo"]);
        let ask = ["ask", "1", "Which rate?"];
        unread(&anna, &ask);
        let first = ["answer", "1", "--question", "Q1", "20%"];
        unread(&ben, &first);
        let edit = ["answer", "1", "--question", "Q1", "--revise", "1", "12%"];
        let cara = world.joins(&anna, "cara", "");
        let revised = cara.ok(&edit);
        assert!(revised.contains("Q1") && revised.contains("2") && revised.len() <= 160, "{revised}");
        anna.ok(&["comment", "1", "Separate discussion"]);
        for (person, args) in [(&anna, ask.as_slice()), (&ben, first.as_slice())] {
            let repeat = person.ok(args);
            assert!(repeat.contains("PAY-1/Q1") && repeat.len() <= 160, "{repeat}");
        }
        let conflict = ben.run(&["answer", "1", "--question", "Q1", "--revise", "1", "14%"]);
        assert!(conflict.0 == 1 && conflict.1.contains("12%") && conflict.1.contains("--revise 2") && conflict.1.len() <= 280, "{conflict:?}");
        let record = issue(&anna, "1");
        assert_eq!(record["questions"].as_array().unwrap().len(), 1);
        let q = &record["questions"][0];
        assert_eq!(q["id"], "Q1");
        assert_eq!(q["by"], "anna (claude)");
        assert!(q["at"].is_string());
        assert_eq!(q["text"], "Which rate?");
        assert_eq!(q["blocking"], false);
        assert_eq!(q["answers"].as_array().unwrap().len(), 2);
        for (i, (by, text)) in [("ben", "20%"), ("cara", "12%")].into_iter().enumerate() {
            let a = &q["answers"][i];
            assert_eq!(a["version"], i + 1);
            assert_eq!(a["by"], by);
            assert!(a["at"].is_string());
            assert_eq!(a["text"], text);
        }
        assert_eq!(record["comments"].as_array().unwrap().len(), 1);
        let full = ben.ok(&["questions", "1", "--all"]);
        assert!(["PAY-1/Q1", "20%", "12%", "ben", "cara"].iter().all(|t| full.contains(t)), "{full}");
        assert_eq!(ben.ok(&["questions", "--json"]).trim(), "[]");
        let later = anna.ok(&ask);
        assert!(later.contains("PAY-1/Q2") && anna.ok(&ask).contains("PAY-1/Q2"));
        assert_eq!(issue(&ben, "1")["questions"].as_array().unwrap().len(), 2);
    }
}

#[test]
fn is_15_bu_30_an_individual_answer_cannot_release_another_hold_or_start_a_run() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax", "--state", "todo"]);
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["new", "Offline", "--state", "todo"]);
    anna.ok(&["comment", "3", &"unrelated".repeat(300)]);
    let mut calls = 0;
    let mut step = |d: &Desk, args: &[&str], max: usize| {
        calls += 1;
        let reply = d.ok(args);
        assert!(reply.len() <= max, "{args:?} {reply}");
        reply
    };
    assert!(step(&anna, &["ask", "1", "--blocking", "Rate?"], 160).contains("Needs Attention"));
    assert!(step(&ben, &["ask", "1", "--blocking", "Unit?"], 160).contains("PAY-1/Q2"));
    assert!(step(&anna, &["ask", "2", "Sort?"], 160).contains("PAY-2/Q1"));
    let pending = step(&ben, &["questions"], 320);
    assert!(["PAY-1/Q1", "PAY-1/Q2", "PAY-2/Q1", "Rate?", "Unit?", "Sort?", "ben", "anna", "blocking"].iter().all(|s| pending.contains(s)), "{pending}");
    assert!(!pending.contains("unrelated"));
    let json = ben.ok(&["questions", "--json"]);
    let list: Value = serde_json::from_str(&json).unwrap();
    assert!(json.len() <= 760 && list.as_array().unwrap().len() == 3 && list[0]["issue"] == "PAY-1" && list[2]["blocking"] == false, "{json}");
    assert_eq!(issue(&ben, "2")["state"], "Todo");
    assert!(step(&ben, &["answer", "1", "--question", "Q1", "20%"], 160).contains("Needs Attention"));
    for cmd in [
        &["answer", "1", "Cleared"][..],
        &["set", "1", "--state", "todo"],
        &["set", "1", "--state", "done"],
        &["next", "1"],
        &["batch", "All", "1", "--state", "todo"],
    ] {
        ben.fails(1, cmd, &["Q2"]);
    }
    assert!(step(&ben, &["answer", "1", "--question", "Q2", "EUR"], 160).contains("Todo"));
    let record = issue(&ben, "1");
    assert_eq!(record["state"], "Todo");
    assert_eq!(record["runs"], json!([]));
    let claim = step(&anna, &["next", "1"], 440);
    assert!(["Rate?", "20%", "Unit?", "EUR"].iter().all(|answer| claim.contains(answer)) && !claim.contains("unrelated"), "{claim}");
    step(&anna, &["finish", "1", "Verified"], 120);
    assert!(step(&anna, &["next", "2", "--json", "number,questions"], 360).contains("Sort?"));
    step(&anna, &["finish", "2", "Exported"], 120);
    assert_eq!(calls, 10);
    assert_eq!(issue(&ben, "2")["state"], "Review");
    ben.ok(&["answer", "2", "--question", "Q1", "Ascending"]);
    assert_eq!(issue(&ben, "2")["state"], "Review");
    anna.ok(&["next", "3"]);
    anna.ok(&["stuck", "3", "No credentials"]);
    ben.ok(&["ask", "3", "--blocking", "Another region?"]);
    ben.ok(&["answer", "3", "--question", "Q1", "Yes"]);
    assert_eq!(issue(&ben, "3")["state"], "Needs Attention");
    ben.ok(&["answer", "3", "Credentials arrived"]);
    assert_eq!(issue(&ben, "3")["state"], "Todo");
}

/// Each refusal names the command that goes on, and the test runs exactly that command.
#[test]
fn cl_74_work_that_a_person_has_settled_goes_on_with_the_command_from_the_refusal() {
    let (_world, anna) = World::new("sqlite");
    for number in ["1", "2"] {
        anna.ok(&["new", "Upload", "--criterion", "It is public", "--state", "todo"]);
        anna.ok(&["next", number]);
        anna.ok(&["stuck", number, "Only you can log in"]);
    }
    let named = |arguments: &[&str], begin: &str| {
        let (code, text) = anna.run(arguments);
        assert!(code == 1 && text.contains("Needs Attention") && text.contains("person") && text.len() <= 250, "{text}");
        let command = text.split(begin).nth(1).unwrap_or_else(|| panic!("no {begin} in {text}")).trim();
        format!("{begin}{command}")
    };
    let again = named(&["next", "1"], "trk set ");
    assert_eq!(again, "trk set PAY-1 --state todo && trk next PAY-1");
    for command in again.split(" && ") {
        anna.ok(&command.split(' ').skip(1).collect::<Vec<_>>());
    }
    assert_eq!(issue(&anna, "1")["state"], "In Progress");
    let over = named(&["finish", "2", "Uploaded", "--met", "1"], "trk set ");
    assert_eq!(over, "trk set PAY-2 --state review --met 1 --comment \"what changed\"");
    anna.ok(&["set", "PAY-2", "--state", "review", "--met", "1", "--comment", "what changed"]);
    assert_eq!(issue(&anna, "2")["state"], "Review");
}

#[test]
fn is_16_bu_30_a_new_decision_returns_the_evidence_once_and_rolls_back_submitted_marks() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Tax", "--state", "todo", "--criterion", "Verify"]);
        anna.ok(&["ask", "1", "Which rate?"]);
        assert!(anna.ok(&["next", "1"]).contains("Which rate?"));
        ben.ok(&["answer", "1", "--question", "Q1", "20%"]);
        let finish = ["finish", "1", "Applied rate", "--met", "1"];
        let (code, reason) = anna.run(&finish);
        assert!(code == 1 && reason.len() <= 280 && ["PAY-1/Q1", "Which rate?", "20%", "ben", "finish"].iter().all(|w| reason.contains(w)), "{code}: {reason}");
        let record = issue(&ben, "1");
        assert_eq!(record["criteria"][0]["done"], false);
        assert_eq!(record["state"], "In Progress");
        assert_eq!(record["comments"], json!([]));
        assert!(anna.ok(&finish).contains("Review"));
        ben.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "12%"]);
        let latest = issue(&ben, "1");
        assert_eq!(latest["state"], "Review");
        anna.ok(&finish);
        assert_eq!(issue(&ben, "1"), latest);
    }
}

#[test]
fn is_16_bu_30_selected_fields_and_an_interrupted_reply_cannot_acknowledge_an_answer() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["ask", "1", "Which zone?"]);
    ben.ok(&["answer", "1", "--question", "Q1", "UTC"]);
    anna.ok(&["next", "1", "--json", "title"]);
    anna.ok(&["questions"]);
    anna.ok(&["show", "1", "--json", "comments"]);
    unread(&anna, &["show", "1", "--json", "questions"]);
    let finish = ["finish", "1", "Verified"];
    anna.fails(1, &finish, &["UTC", "Q1"]);
    ben.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "Berlin"]);
    let w = crate::kit::unreadable();
    // CLI errors also reach a separate stderr (CL-01). Neither copy reaches the caller.
    let status = anna.command(&finish).stderr(w.try_clone().unwrap()).stdout(w).status().unwrap();
    assert_eq!(status.code(), Some(1));
    anna.fails(1, &finish, &["Berlin", "Q1"]);
    ben.ok(&["answer", "1", "--question", "Q1", "--revise", "2", "London"]);
    assert!(anna.ok(&["show", "1", "--fresh", "--json", "questions"]).contains("London"));
    anna.ok(&finish);
}

#[test]
fn is_16_bu_30_progress_gives_the_latest_decision_once_and_comments_do_not_gate_review() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["ask", "1", "Which zone?"]);
    ben.ok(&["answer", "1", "--question", "Q1", "UTC"]);
    let news = anna.ok(&["note", "1", "Tests"]);
    assert!(news.contains("UTC") && news.contains("Which zone?") && news.contains("Q1") && news.len() <= 240, "{news}");
    assert!(!anna.ok(&["note", "1", "Checks"]).contains("UTC"));
    ben.ok(&["comment", "1", "Thanks"]);
    anna.ok(&["finish", "1", "Exported"]);
}

#[test]
fn is_15_is_16_a_blocked_part_leaves_with_its_dependents_and_a_reviewed_part_still_matters() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax"]);
    anna.ok(&["new", "Invoice", "--blocked-by", "1"]);
    anna.ok(&["new", "Export"]);
    anna.ok(&["batch", "Payments", "1", "2", "3", "--state", "todo"]);
    anna.ok(&["next", "4"]);
    ben.fails(1, &["ask", "1", "--blocking", "Rate?"], &["PAY-4"]);
    let request = ["ask", "1", "--blocking", "Rate?"];
    unread(&anna, &request);
    let retry = anna.ok(&request);
    assert!(retry.contains("PAY-1/Q1"), "{retry}");
    for id in ["1", "2"] {
        let part: Value = serde_json::from_str(&ben.ok(&["show", id, "--fresh", "--json", "parent,related"])).unwrap();
        assert_eq!(part["parent"], Value::Null);
        assert!(part["related"].as_array().unwrap().iter().any(|n| n == 4), "{}", part);
    }
    assert_eq!(issue(&ben, "1")["state"], "Needs Attention");
    assert_eq!(issue(&ben, "4")["state"], "In Progress");
    anna.ok(&["ask", "3", "Export zone?"]);
    anna.ok(&["finish", "3", "Exported"]);
    ben.ok(&["answer", "3", "--question", "Q1", "UTC"]);
    let finish = ["finish", "4", "All done"];
    anna.fails(1, &finish, &["PAY-3/Q1", "UTC"]);
    assert!(anna.ok(&finish).contains("Review"));
    ben.ok(&["answer", "1", "--question", "Q1", "20%"]);
    assert_eq!(issue(&ben, "1")["state"], "Todo");
    assert_eq!(issue(&ben, "2")["state"], "Todo");
    assert!(!anna.ok(&["ls", "--ready"]).contains("PAY-2"));
}

#[test]
fn is_14_is_15_a_blocking_question_ends_the_run_once_and_a_lost_receipt_cannot_end_its_successor() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Report", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    let command = ["ask", "1", "--blocking", "Zone?"];
    unread(&anna, &command);
    let stopped = issue(&ben, "1");
    assert_eq!(stopped["state"], "Needs Attention");
    assert_eq!(stopped["runs"][0]["end"], "stuck");
    assert_eq!(stopped["questions"].as_array().unwrap().len(), 1);
    anna.fails(1, &["answer", "1", "--question", "Q1", "Guess"], &["person"]);
    ben.ok(&["answer", "1", "--question", "Q1", "UTC"]);
    let ready = issue(&ben, "1");
    assert_eq!(ready["runs"].as_array().unwrap().len(), 1);
    let claim = anna.ok(&["next", "1"]);
    assert!(claim.contains("UTC") && claim.matches("Zone?").count() == 1, "{claim}");
    let before = issue(&ben, "1");
    let receipt = anna.ok(&command);
    assert!(receipt.contains("PAY-1/Q1") && receipt.contains("already"), "{receipt}");
    assert_eq!(issue(&ben, "1"), before);
    anna.ok(&["finish", "1", "Done"]);
}

#[test]
fn is_14_is_16_the_losing_writer_cannot_replace_the_first_answer_and_a_reply_cannot_acknowledge_unrelated_answers() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    let cara = world.joins(&anna, "cara", "");
    anna.ok(&["new", "Report", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["ask", "1", "Zone?"]);
    anna.ok(&["ask", "1", "Rate?"]);
    for d in [&ben, &cara] {
        d.ok(&["questions"]);
    }
    let submit = |d: &Desk, word: &str| d.command(&["answer", "1", "--question", "Q1", word]).spawn().unwrap();
    let children = [submit(&ben, "UTC"), submit(&cara, "Berlin")];
    let answers = children.map(|c| c.wait_with_output().unwrap());
    assert_eq!(answers.iter().filter(|o| o.status.success()).count(), 1, "{answers:?}");
    let word = if answers[0].status.success() { "UTC" } else { "Berlin" };
    let reason = String::from_utf8_lossy(&answers.iter().find(|o| !o.status.success()).unwrap().stdout);
    assert!(reason.contains(word) && reason.contains("--revise 1"), "{reason}");
    assert_eq!(issue(&ben, "1")["questions"][0]["answers"].as_array().unwrap().len(), 1);
    ben.ok(&["answer", "1", "--question", "Q2", "12%"]);
    let (code, refusal) = anna.run(&["finish", "1", "Submitted"]);
    assert!(code == 1 && ["Q1", word, "Q2", "12%"].iter().all(|s| refusal.contains(s)), "{code} {refusal}");
    ben.ok(&["answer", "1", "--question", "Q2", "--revise", "1", "13%"]);
    let last = anna.run(&["finish", "1", "Revised"]);
    assert!(last.0 == 1 && last.1.contains("Q2") && last.1.contains("13%") && !last.1.contains("Q1"), "{last:?}");
    anna.ok(&["finish", "1", "Complete"]);
}

#[test]
fn is_14_is_15_st_15_unrelated_extensions_and_legacy_links_survive_and_old_trackers_remain_unchanged() {
    let (world, d) = World::new("sqlite");
    use crate::repair::tamper;
    d.ok(&["new", "Report", "--state", "todo"]);
    tamper(&world, "issues/1", |s| {
        let mut v: Value = serde_json::from_str(&s).unwrap();
        v["questions"] = json!({"legacy":"preserve"});
        Some(v.to_string())
    });
    let records = crate::repair::current_records;
    assert!(records(&world).1["policy"].get("questions").is_none());
    d.ok(&["ask", "1", "Zone?"]);
    assert_eq!(records(&world).1["policy"]["questions"], true);
    d.ok(&["set", "1", "--priority", "high"]);
    assert_eq!(issue(&d, "1")["questions"][0]["text"], "Zone?");
    tamper(&world, "issues/1", |s| {
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["questions"], json!({"legacy":"preserve"}));
        Some(s)
    });
    let (legacy, person) = World::new("sqlite");
    crate::repair::previous_settings(&legacy);
    person.ok(&["new", "Report", "--state", "todo"]);
    let before = records(&legacy);
    person.fails(1, &["ask", "1", "Zone?"], &["upgrade"]);
    assert_eq!(records(&legacy), before);
}

#[test]
fn is_16_cl_27_bu_30_one_correction_includes_changed_text_order_and_decision() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Import", "--state", "todo", "--criterion", "Parse"]);
    anna.ok(&["ask", "1", "Which zone?"]);
    anna.ok(&["next", "1"]);
    ben.ok(&["set", "1", "--description", "Use local time", "--criterion", "Test"]);
    ben.ok(&["answer", "1", "--question", "Q1", "Berlin"]);
    let (code, reason) = anna.run(&["finish", "1", "Done", "--met", "1"]);
    assert!(
        code == 1 && ["Use local time", "Parse", "Test", "Berlin", "Which zone?", "--met 1,2"].iter().all(|word| reason.contains(word)) && reason.len() <= 370,
        "{reason}"
    );
    let saved = issue(&ben, "1");
    assert_eq!(saved["criteria"][0]["done"], false);
    anna.ok(&["finish", "1", "Verified", "--met", "1,2"]);
    assert_eq!(issue(&ben, "1")["state"], "Review");
}

#[test]
fn is_16_bu_30_reading_answers_marks_only_the_named_session_and_versions() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Export", "--state", "todo"]);
    anna.ok(&["ask", "1", "Rate?"]);
    let run = |session: &str, args: &[&str]| {
        let out = anna.command(args).env("TRK_SESSION", session).output().unwrap();
        (out.status.code().unwrap(), String::from_utf8(out.stdout).unwrap())
    };
    assert_eq!(run("own", &["next", "1"]).0, 0);
    ben.ok(&["answer", "1", "--question", "Q1", "12%"]);
    let history = ["questions", "--all", "--json"];
    assert!(run("sibling", &history).1.contains("12%"));
    let finish = ["finish", "1", "Calculated"];
    let result = run("own", &finish);
    assert!(result.0 == 1 && result.1.contains("12%"), "{result:?}");
    ben.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "15%"]);
    let result = run("own", &history);
    assert!(result.0 == 0 && result.1.contains("15%") && !result.1.contains("command"), "{result:?}");
    assert_eq!(run("own", &finish).0, 0);
}

#[test]
fn is_14_st_15_an_old_extension_must_not_be_repurposed_as_a_decision_journal() {
    use crate::repair::{current_records, tamper};
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "Former extension"]);
    desk.ok(&["new", "Tax", "--state", "todo"]);
    tamper(&world, "issues/1", |s| {
        let mut v: Value = serde_json::from_str(&s).unwrap();
        v["tracker_questions"] = json!({"old":[true,1,"untouched"]});
        Some(v.to_string())
    });
    desk.ok(&["set", "1", "--priority", "high"]);
    let before = current_records(&world);
    desk.fails(1, &["ask", "2", "Rate?"], &["PAY-1", "tracker_questions"]);
    assert_eq!(current_records(&world), before);
    assert!(before.1["policy"].get("questions").is_none());
    tamper(&world, "issues/1", |s| {
        let v: Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["tracker_questions"], json!({"old":[true,1,"untouched"]}));
        Some(s)
    });
}

#[test]
fn is_14_is_15_a_revision_cannot_reopen_released_closed_or_independently_stopped_work() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax"]);
    anna.fails(1, &["ask", "1", "--blocking", "Where?"], &["Backlog"]);
    anna.ok(&["set", "1", "--state", "todo"]);
    anna.ok(&["ask", "1", "--blocking", "Where?"]);
    ben.ok(&["answer", "1", "--question", "Q1", "AT"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["stuck", "1", "Missing data"]);
    ben.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "DE"]);
    assert_eq!(issue(&ben, "1")["state"], "Needs Attention");
    ben.ok(&["answer", "1", "Now available"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["finish", "1", "Done"]);
    anna.fails(1, &["ask", "1", "--blocking", "Still pending?"], &["Review"]);
    ben.ok(&["set", "1", "--state", "done"]);
    ben.ok(&["answer", "1", "--question", "Q1", "--revise", "2", "AT and DE"]);
    assert_eq!(issue(&ben, "1")["state"], "Done");
    anna.fails(1, &["ask", "1", "Any data?"], &["closed"]);
}

#[test]
fn is_08_is_15_planned_work_can_use_another_agent_owned_unstarted_state() {
    let (w, a) = World::new("sqlite");
    let person = w.joins(&a, "ben", "");
    crate::repair::tamper(&w, "tracker", |s| {
        let mut settings: Value = serde_json::from_str(&s).unwrap();
        settings["states"].as_array_mut().unwrap().push(json!({"key":"ready","name":"Ready","category":"unstarted","actor":"agent"}));
        Some(settings.to_string())
    });
    a.ok(&["new", "First", "--state", "Ready"]);
    a.ok(&["ask", "1", "--blocking", "Where?"]);
    assert_eq!(issue(&a, "1")["state"], "Needs Attention");
    person.ok(&["answer", "1", "--question", "Q1", "Here"]);
    assert_eq!(issue(&a, "1")["state"], "Todo");
    a.ok(&["new", "Second", "--state", "Ready"]);
    a.ok(&["batch", "Both", "1", "2", "--state", "todo"]);
    a.ok(&["set", "2", "--state", "Ready"]);
    a.ok(&["next", "3"]);
    assert_eq!(issue(&a, "2")["state"], "Ready");
    a.ok(&["ask", "2", "--blocking", "When?"]);
    assert_eq!(issue(&a, "2")["state"], "Needs Attention");
    assert_eq!(a.ok(&["show", "2", "--json", "parent"]).trim(), r#"{"parent":null}"#);
    a.ok(&["finish", "1", "3", "Verified"]);
}

#[test]
fn is_16_bu_30_fix_question_and_revision_syntax_without_requeue_or_duplicate_diagnostics() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Refund"]);
    desk.ok(&["ask", "1", "Currency?"]);
    desk.ok(&["answer", "1", "--question", "Q1", "EUR"]);
    let before = issue(&desk, "1");
    let refusal = |args: &[&str], code, pointer: &str, budget: usize| {
        let reply = desk.command(args).output().unwrap();
        let text = String::from_utf8(reply.stdout).unwrap();
        assert_eq!(reply.status.code(), Some(code), "{text}");
        assert_eq!(text.as_bytes(), reply.stderr, "{text}");
        assert!(text.contains(pointer) && text.len() <= budget, "{} bytes: {text}", text.len());
    };
    refusal(&["answer", "1", "--question", "1", "GBP"], 2, "--question Q1", 104);
    refusal(&["answer", "1", "--question", "Q1", "GBP", "--revise"], 2, "--fresh --json questions", 74);
    refusal(&["answer", "1", "--question", "Q1", "GBP", "--revise", "2"], 1, "--revise 1", 160);
    assert_eq!(issue(&desk, "1"), before);
    let corrected = desk.ok(&["answer", "1", "--question", "Q1", "GBP", "--revise", "1"]);
    assert_eq!(corrected, "PAY-1/Q1 answered v2. Backlog\n");
    let after = issue(&desk, "1");
    assert_eq!(after["state"], before["state"]);
    assert_eq!(after["questions"][0]["answers"].as_array().unwrap().len(), 2);
    assert_eq!(after["questions"][0]["answers"][1]["text"], "GBP");
}

/// IS-22, BU-84: what people decided while they talked to an agent stayed in the chat (TRK-326).
#[test]
fn is_22_bu_84_what_a_person_said_is_recorded_in_one_call_and_waits_only_for_them() {
    let (world, claude) = World::new("sqlite");
    let ben = world.joins(&claude, "ben", "");
    let anna = |arguments: &[&str]| {
        let output = claude.command(arguments).env("TRK_AGENT", "").output().unwrap();
        (output.status.code().unwrap(), String::from_utf8([output.stdout, output.stderr].concat()).unwrap())
    };
    claude.ok(&["new", "Export", "--claim", "--criterion", "Verified"]);
    let said = claude.ok(&["ask", "1", "Which currency?", "--told", "EUR only"]);
    assert_eq!(said, "PAY-1/Q1 answered v1 for anna to confirm. In Progress\n");
    assert!(said.len() <= 90);
    // The same words again are no second question, and others need the version.
    assert!(claude.ok(&["ask", "1", "Which currency?", "--told", "EUR only "]).contains("PAY-1/Q1 already answered v1"));
    claude.fails(1, &["ask", "1", "Which currency?", "--told", "USD"], &["EUR only", "--revise 1"]);
    let record = issue(&ben, "1");
    let answers = record["questions"][0]["answers"].as_array().unwrap();
    assert!(record["questions"].as_array().unwrap().len() == 1 && answers.len() == 1 && answers[0]["by"] == "anna (told claude)", "{record}");
    // Only the one who said it knows whether it is right.
    let (_, mine) = anna(&["mine"]);
    assert!(mine.contains("\n  PAY-1/Q1 v1 Which currency? — EUR only\n") && mine.contains("waits for a person: 1 answer to confirm (trk"), "{mine}");
    assert!(anna(&["status", "--problems"]).1.contains("PAY-1/Q1 "));
    assert!(!ben.ok(&["mine"]).contains("EUR only") && !ben.ok(&["status"]).contains("to confirm"));
    claude.fails(1, &["answer", "1/Q1", "--confirm", "1"], &["only the person"]);
    // The handover of whoever wrote it down is not refused to show it again, and nothing counts as an acceptance.
    claude.ok(&["finish", "1", "Exported", "--met", "1"]);
    anna(&["set", "1", "--state", "todo"]);
    claude.ok(&["next", "1"]);
    let (code, confirmed) = anna(&["answer", "1/Q1", "--confirm", "1"]);
    assert!(code == 0 && confirmed.starts_with("PAY-1/Q1 answered v2. In Progress"), "{confirmed}");
    let (again, mine) = (anna(&["answer", "1/Q1", "--confirm", "1"]), anna(&["mine"]).1);
    assert!(again.0 == 0 && again.1.contains("PAY-1/Q1 already") && !mine.contains("you said"), "{again:?} {mine}");
    claude.ok(&["finish", "1", "Exported again"]);
    assert_eq!(issue(&ben, "1")["state"], "Review");
    // Other words are a new decision, and it reaches the work.
    claude.ok(&["new", "Import", "--claim"]);
    claude.ok(&["ask", "2", "Which zone?", "--told", "UTC"]);
    assert_eq!(anna(&["answer", "2/Q1", "--revise", "1", "Berlin"]).0, 0);
    claude.fails(1, &["finish", "2", "Imported"], &["PAY-2/Q1", "Berlin"]);
    claude.ok(&["finish", "2", "Imported"]);
}

/// IS-22: also a question that had stopped the work, unless the project wants the person at the terminal.
#[test]
fn is_22_a_blocking_question_takes_what_a_person_said_if_the_project_allows_it() {
    let (world, claude) = World::new("sqlite");
    let ben = world.joins(&claude, "ben", "");
    claude.ok(&["new", "Report", "--claim"]);
    claude.ok(&["ask", "1", "--blocking", "Zone?"]);
    claude.fails(1, &["answer", "1/Q1", "UTC"], &["A person must answer", "--told"]);
    claude.fails(1, &["settings", "--told-answers", "false"], &["only a person"]);
    assert!(ben.ok(&["settings", "--told-answers", "false"]).contains("comes from a person at the terminal"));
    claude.fails(1, &["answer", "1/Q1", "UTC", "--told"], &["this project wants", "trk answer PAY-1/Q1"]);
    claude.fails(1, &["ask", "1", "Zone?", "--told", "UTC"], &["this project wants"]);
    assert_eq!(issue(&ben, "1")["state"], "Needs Attention");
    ben.ok(&["settings", "--told-answers", "true"]);
    assert!(claude.ok(&["answer", "1/Q1", "UTC", "--told"]).contains("for anna to confirm. Todo"));
    claude.fails(2, &["answer", "1", "UTC", "--told"], &["name the question", "trk ask 7"]);
    // Several in one change, also their confirmation.
    claude.ok(&["ask", "1", "Format?"]);
    let many = |desk: &Desk, agent: &str, entry: Value| {
        std::fs::write(desk.folder.join("edits.json"), json!({"request": entry.to_string(), "edits": [entry]}).to_string()).unwrap();
        desk.command(&["set-many", "edits.json"]).env("TRK_AGENT", agent).output().unwrap().status.success()
    };
    assert!(many(&claude, "claude", json!({"id": 1, "answers": {"Q2": {"text": "CSV", "told": true}}})));
    assert!(!many(&claude, "claude", json!({"id": 1, "answers": {"Q2": {"confirm": 1}}})));
    assert!(!many(&claude, "", json!({"id": 1, "answers": {"Q2": {"confirm": 1, "text": "PDF"}}})));
    assert!(!many(&claude, "", json!({"id": 1, "answers": {"Q2": {"confirm": 2}}})));
    assert!(many(&claude, "", json!({"id": 1, "answers": {"Q1": {"confirm": 1}, "Q2": {"text": "PDF", "revise": 1}}})));
    let record = issue(&ben, "1");
    let last = |question: usize| record["questions"][question]["answers"].as_array().unwrap().last().unwrap().clone();
    assert!(last(0)["text"] == "UTC" && last(0)["by"] == "anna" && last(1)["text"] == "PDF" && last(1)["version"] == 2, "{record}");
}

/// IS-22: the review of 2027-01-02. An agent could settle what it had recorded itself, and so could any other person.
#[test]
fn is_22_only_the_person_it_comes_from_confirms_a_recorded_answer() {
    let (world, claude) = World::new("sqlite");
    let (anna, ben) = (world.joins(&claude, "anna", ""), world.joins(&claude, "ben", ""));
    claude.ok(&["new", "Export", "--state", "todo"]);
    claude.ok(&["ask", "1", "Which currency?", "--told", "EUR only"]);
    for words in ["EUR only", "USD"] {
        claude.fails(1, &["answer", "1/Q1", words, "--revise", "1"], &["what anna said", "--told"]);
    }
    ben.fails(1, &["answer", "1/Q1", "--confirm", "1"], &["only anna can confirm it", "--revise 1"]);
    assert!(anna.ok(&["mine"]).contains("EUR only"));
    anna.ok(&["answer", "1/Q1", "--confirm", "1"]);
    assert!(!anna.ok(&["mine"]).contains("you said"));
    // The same words were asked before, and now they stop the work.
    claude.ok(&["next", "1"]);
    claude.ok(&["ask", "1", "Go on?", "--told", "yes"]);
    claude.ok(&["ask", "1", "Go on?", "--blocking"]);
    let said = claude.ok(&["ask", "1", "Go on?", "--told", "yes"]);
    assert!(said.contains("PAY-1/Q3 answered v1"), "{said}");
}
