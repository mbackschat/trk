//! Short reads before resuming work, BR-01 through BR-03 and BU-36.

use crate::{
    cli::{Desk, World, pending_db},
    kit::git,
    retry::unread,
};
use serde_json::{Value, json};

fn rows(desk: &Desk, fields: &str) -> Value {
    serde_json::from_str(&desk.ok(&["ls", "--fresh", "--json", fields])).unwrap()
}

#[test]
fn br_01_brief_bounds_text_and_distinguishes_shared_and_pending_progress() {
    let (_world, anna) = World::new("sqlite");
    let title = "部".repeat(45);
    let next = "続".repeat(45);
    anna.ok(&["label", "db", "cli", "other"]);
    anna.ok(&["new", &title, "--label", "db", "--state", "todo", "--criterion", "Print", "--criterion", "Check"]);
    anna.ok(&["new", "Command", "--label", "cli", "--state", "todo"]);
    anna.ok(&["batch", "Migration", "1", "2", "--label", "db", "--state", "todo", "--priority", "urgent"]);
    anna.ok(&["new", "Elsewhere", "--label", "other", "--state", "todo"]);
    anna.ok(&["new", "Needs review", "--label", "cli", "--state", "todo"]);
    anna.ok(&["ask", "5", "--blocking", "Which plan?"]);
    anna.ok(&["next", "3"]);
    anna.ok(&["next", "4", "--run", "other-run"]);
    anna.ok(&["note", "1", "--met", "1", "--next", &next]);
    anna.ok(&["comment", "1", "Publish the next step"]);
    anna.ok(&["note", "1", "--met", "2", "--next", "Local replacement"]);
    anna.ok(&["note", "2", "--next", "Pending-only step"]);

    let filters = ["ls", "--any-label", "db,cli", "--fresh"];
    let shared: Value = serde_json::from_str(&anna.ok(&[&filters[..], &["--json", "number,updated"]].concat())).unwrap();
    let read = anna.ok(&[&filters[..], &["--brief"]].concat());
    let lines: Vec<_> = read.lines().collect();
    assert_eq!(lines.len(), 4, "{read}");
    for (line, row) in lines.iter().zip(shared.as_array().unwrap()) {
        assert!(line.starts_with(&format!("{} {} ", row["number"], row["updated"].as_str().unwrap())), "{read}");
    }
    let part = lines.iter().find(|line| line.starts_with("1 ")).unwrap();
    for expected in [format!("{}…", "部".repeat(31)), format!("{}…", "続".repeat(31)), "1/2 0 open".into(), "part of PAY-3".into(), "pending".into()] {
        assert!(part.contains(&expected), "{expected}: {part}");
    }
    assert!(part.contains(" → ") && !part.contains(&"部".repeat(32)) && !part.contains(&"続".repeat(32)), "{part}");
    let empty = lines.iter().find(|line| line.starts_with("2 ")).unwrap();
    assert!(empty.contains("0/0 0 open") && empty.contains("pending") && !empty.contains(" → "), "{empty}");
    let batch = lines.iter().find(|line| line.starts_with("3 ")).unwrap();
    assert!(batch.contains("batch") && batch.contains("0/0 0 open") && !batch.contains("pending"), "{batch}");
    let blocked = lines.iter().find(|line| line.starts_with("5 ")).unwrap();
    assert!(blocked.contains("0/0 1 open") && blocked.contains("blocking") && !blocked.contains("Which plan?"), "{blocked}");
    assert!(!read.contains("Local replacement") && !read.contains("Pending-only step"), "{read}");

    let limited = anna.ok(&[&filters[..], &["--brief", "--limit", "1"]].concat());
    assert_eq!(limited.lines().collect::<Vec<_>>(), [lines[0], "(1 of 4, all: add --limit 4)"]);
    assert_eq!(anna.ok(&["ls", "no such issue", "--brief"]), anna.ok(&["ls", "no such issue"]));
    for options in [&["--markdown"][..], &["--json", "number"]] {
        anna.fails(2, &[&["ls", "--brief"][..], options].concat(), &["--brief", options[0]]);
    }

    let pending = pending_db(&anna);
    pending.execute("UPDATE notes SET note=replace(note,'Pending-only step','changed')", []).unwrap();
    let (status, error) = anna.run(&[&filters[..], &["--brief"]].concat());
    assert!(status != 0 && error.contains("pending"), "{error}");
    anna.fails(1, &["ls", "--json", "number,pending_notes"], &["pending"]);
    assert_eq!(pending.query_row("SELECT COUNT(*) FROM notes", [], |row| row.get::<_, i64>(0)).unwrap(), 2);
}

#[test]
fn br_01_literal_title_text_cannot_imitate_a_step_or_pending_work() {
    let (_world, desk) = World::new("sqlite");
    let title = "Export → check EUR (1 pending)";
    desk.ok(&["new", title, "--state", "todo"]);
    desk.ok(&["new", "Export", "--state", "todo"]);
    desk.ok(&["next", "2"]);
    desk.ok(&["note", "2", "--next", "check EUR"]);
    desk.ok(&["comment", "2", "send"]);
    desk.ok(&["note", "2", "private step"]);
    let out = desk.ok(&["ls", "--brief"]);
    assert!(out.lines().any(|l| l.starts_with("1 ") && l.ends_with(&format!("\"{title}\""))), "{out}");
    assert!(out.lines().any(|l| l.starts_with("2 ") && l.ends_with(title)), "{out}");
    assert_eq!(rows(&desk, "title")[0]["title"], title);
    let title = format!("\"{}{}", "界".repeat(26), "\\\"".repeat(32));
    desk.ok(&["new", &title]);
    let out = desk.ok(&["ls", "--brief", "--state", "backlog"]);
    let quoted = out.trim_end().split_once(" open ").unwrap().1;
    let value: String = serde_json::from_str(quoted).unwrap();
    assert!(quoted.len() <= 96 && value.ends_with('…') && title.starts_with(value.trim_end_matches('…')), "{quoted}");
}

#[test]
fn br_01_fresh_brief_reports_unreachable_data_and_json_refuses() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Original title", "--state", "todo"]);
    ben.ok(&["set", "1", "--title", "Current title"]);
    let brief = anna.ok(&["ls", "--brief", "--fresh"]);
    assert!(brief.contains("Current title") && !brief.contains("Original title"), "{brief}");
    git(&anna.folder, &["remote", "set-url", "origin", "http://127.0.0.1:1/x.git"]);
    let cached = anna.ok(&["ls", "--brief", "--fresh"]);
    assert!(cached.contains("not reachable") && cached.contains("Current title"), "{cached}");
    anna.fails(3, &["ls", "--json", "next_step", "--fresh"], &["not reachable"]);
}

#[test]
fn br_02_projections_are_independent_and_cannot_acknowledge_unseen_edits_or_answers() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax export", "--state", "todo", "--criterion", "Print", "--criterion", "Test"]);
    anna.ok(&["ask", "1", "Which zone?"]);
    anna.ok(&["ask", "1", "Improve diagnostics?"]);
    anna.ok(&["next", "1", "--json", "title"]);
    assert_eq!(rows(&anna, "unread_decisions"), json!([{"unread_decisions":0}]));
    anna.ok(&["show", "1", "--json", "criteria"]);
    anna.ok(&["note", "1", "--met", "1", "--next", "check receipt"]);
    anna.ok(&["comment", "1", "Keep shared progress"]);
    ben.ok(&["answer", "1", "--question", "Q1", "UTC"]);
    assert_eq!(rows(&anna, "unread_decisions"), json!([{"unread_decisions":1}]));
    assert!(rows(&anna, "questions,unread_decisions")[0]["questions"].to_string().contains("UTC"));
    assert_eq!(rows(&anna, "unread_decisions"), json!([{"unread_decisions":0}]));

    ben.ok(&["set", "1", "--criteria", "Print\nValidate"]);
    ben.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "Berlin"]);
    let pending = anna.command(&["note", "1", "--next", "private next"]).env("TRK_SESSION", "other-reader").output().unwrap();
    assert!(pending.status.success(), "{pending:?}");
    for (field, expected) in [
        ("met_count", json!(1)),
        ("criterion_count", json!(2)),
        ("open_questions", json!(1)),
        ("blocking_questions", json!(0)),
        ("unread_decisions", json!(1)),
        ("pending_notes", json!(1)),
        ("next_step", json!("check receipt")),
    ] {
        assert_eq!(rows(&anna, field), json!([{(field): expected}]));
        assert_eq!(rows(&anna, &format!("number,{field}")), json!([{"number":1,(field): expected}]));
    }
    let brief = anna.ok(&["ls", "--brief"]);
    assert!(brief.contains("decision") && !brief.contains("Berlin") && !brief.contains("Validate"), "{brief}");
    unread(&anna, &["ls", "--brief"]);
    unread(&anna, &["ls", "--json", "number,unread_decisions,criteria,questions"]);
    assert_eq!(rows(&anna, "unread_decisions"), json!([{"unread_decisions":1}]));
    let db = pending_db(&anna);
    db.execute_batch(
        "CREATE TRIGGER lost_brief BEFORE UPDATE ON receipts WHEN NEW.issue=1 AND NEW.ticket IS NULL BEGIN SELECT RAISE(FAIL,'confirmation failed'); END;",
    )
    .unwrap();
    let output = anna.command(&["ls", "--json", "number,unread_decisions,questions,criteria"]).output().unwrap();
    assert!(!output.status.success() && String::from_utf8_lossy(&output.stdout).contains("Berlin"), "{output:?}");
    db.execute_batch("DROP TRIGGER lost_brief").unwrap();
    assert_eq!(rows(&anna, "unread_decisions"), json!([{"unread_decisions":1}]));
    let finish = ["finish", "1", "Checked", "--met", "2"];
    anna.fails(1, &finish, &["Validate", "Berlin"]);
    let stored: Value = serde_json::from_str(&ben.ok(&["show", "1", "--fresh", "--json", "state,criteria"])).unwrap();
    assert_eq!(stored["state"], "In Progress");
    assert_eq!(stored["criteria"][1]["done"], false);
}

#[test]
fn br_03_bu_36_five_active_tasks_fit_one_choice_and_one_follow_up() {
    let (_world, anna) = World::new("sqlite");
    let titles =
        ["Repair receipt export", "Tidy format review", "Update the checkout confirmation", "Extract invoice totals", "Check printed amounts in refunds"];
    let mut ordinary = String::new();
    for (i, title) in titles.iter().enumerate() {
        let id = (i + 1).to_string();
        anna.ok(&["new", title, "--state", "todo", "--description", "Shared requirements", "--criterion", "Receipts show amounts"]);
        anna.ok(&["next", &id]);
        ordinary += &format!("PAY-{id} In Progress anna  {title}\n");
    }
    anna.ok(&["ask", "1", "Which currency?"]);
    anna.ok(&["note", "1", "--met", "1", "--next", "check EUR"]);
    anna.ok(&["comment", "1", "Ready for review"]);
    let selection = ["ls", "--state", "in-progress", "--assignee", "me"];
    assert_eq!(anna.ok(&selection), ordinary);

    let choice = anna.ok(&[&selection[..], &["--brief"]].concat());
    assert!(choice.len() <= 600 && choice.lines().count() == 5, "{choice}");
    for (i, (line, title)) in choice.lines().zip(titles).enumerate() {
        assert!(line.starts_with(&format!("{} ", i + 1)) && line.contains(title), "{choice}");
    }
    let selected = choice.lines().find(|line| line.contains("1/1 1 open") && line.ends_with(" → check EUR")).unwrap();
    let (id, _) = selected.split_once(' ').unwrap();
    let detail = anna.ok(&["show", id]);
    for expected in ["PAY-1 In Progress anna", "Shared requirements", "Receipts show amounts", "Which currency?", "check EUR"] {
        assert!(detail.contains(expected), "{detail}");
    }
}
