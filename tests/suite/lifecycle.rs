//! Time in each state, changes bound to what was read, accepting with open points, and what needs somebody. `docs/specs/issues.md`.

use crate::{
    cli::{Desk, World},
    repair::tamper,
    retry::unread,
};
use serde_json::{Value, json};

fn person(desk: &Desk, arguments: &[&str]) -> (i32, String) {
    let output = desk.command(arguments).env("TRK_AGENT", "").output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code().unwrap(), String::from_utf8(text).unwrap())
}

fn field(desk: &Desk, number: &str, name: &str) -> Value {
    serde_json::from_str::<Value>(&desk.ok(&["show", number, "--fresh", "--json", name])).unwrap()[name].clone()
}

/// Moves everything that has happened to the issue into the past.
fn aged(world: &World, number: u32, days: u64) {
    tamper(world, &format!("issues/{number}"), |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        let earlier = |value: &mut Value| {
            let at: trk::rules::Time = value.as_str().unwrap().parse().unwrap();
            *value = json!(trk::rules::Time(at.0 - days * 86_400));
        };
        ["created", "updated"].into_iter().for_each(|name| earlier(&mut issue[name]));
        issue["history"].as_array_mut().unwrap().iter_mut().for_each(|event| earlier(&mut event["at"]));
        issue.get_mut("runs").and_then(Value::as_array_mut).into_iter().flatten().for_each(|run| earlier(&mut run["started"]));
        Some(issue.to_string())
    });
}

#[test]
fn ti_01_an_issue_says_how_long_it_was_where() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "Slow", "--state", "todo"]);
    aged(&world, 1, 9);
    desk.ok(&["next", "1", "--take-over"]);
    let text = desk.ok(&["show", "1", "--times"]);
    // On a busy machine a second or two pass in between.
    let text = ["1s", "2s", "3s"].iter().fold(text, |text, late| text.replace(&format!(" {late}"), " 0s"));
    assert!(text.starts_with("PAY-1 Todo 9d 0h, In Progress 0s\nclaimed 0s in 1 runs\n") && text.contains("Z In Progress 0s by anna (claude)"), "{text}");
    let times = field(&desk, "1", "times");
    assert_eq!((&times[0]["state"], &times[1]["until"]), (&json!("Todo"), &json!(null)));
    assert!(times[0]["seconds"].as_u64().unwrap() >= 9 * 86_400 && times[0]["until"] == times[1]["from"], "{times}");
}

#[test]
fn ti_02_a_list_finds_what_has_not_moved_for_long() {
    let (world, desk) = World::new("sqlite");
    for title in ["Old", "Older", "New"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    aged(&world, 1, 8);
    aged(&world, 2, 20);
    let text = desk.ok(&["ls", "--fresh", "--for", "7d"]);
    assert_eq!(text, "PAY-2 Todo  Older (Todo for 20d 0h)\nPAY-1 Todo  Old (Todo for 8d 0h)\n");
    // Changing something else does not move it.
    desk.ok(&["set", "1", "--priority", "high"]);
    assert_eq!(desk.ok(&["ls", "--for", "7d", "--count"]), "2: 2 Todo\n");
    desk.fails(2, &["ls", "--for", "soon"], &["is no period"]);
}

#[test]
fn is_19_open_points_are_not_accepted_by_the_way() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Good", "--criterion", "Builds"]);
    desk.ok(&["new", "Unsure", "--criterion", "Builds", "--criterion", "Reads well"]);
    let (code, text) = person(&desk, &["set", "1", "2", "--state", "done"]);
    let expected = ["PAY-1 has points that nobody has confirmed: 1 Builds. Once checked, repeat with --met 1", "PAY-2", "1 Builds; 2 Reads well", "--despite"];
    assert!(code == 1 && expected.iter().all(|part| text.contains(part)), "{text}");
    assert_eq!((field(&desk, "1", "state"), field(&desk, "2", "state")), (json!("Backlog"), json!("Backlog")));
    // The refusal has shown the points, so their numbers can be used at once.
    let (code, text) = person(&desk, &["set", "1", "--met", "1", "--state", "done"]);
    assert_eq!(code, 0, "{text}");
    // An agent hears nothing of the exception, and cannot use it.
    desk.fails(1, &["set", "2", "--state", "done", "--met", "1"], &["repeat with --met 1,2"]);
    assert!(!desk.run(&["set", "2", "--state", "done"]).1.contains("--despite"));
    desk.fails(1, &["set", "2", "--state", "done", "--despite", "In a hurry"], &["only a person"]);
    // A project can take the exception from everybody.
    desk.fails(1, &["settings", "--exceptions", "false"], &["only a person"]);
    assert_eq!(person(&desk, &["settings", "--exceptions", "false"]).0, 0);
    let (code, text) = person(&desk, &["set", "2", "--state", "done", "--despite", "In a hurry"]);
    assert!(code == 1 && text.contains("accepts no work with open points") && text.contains("--exceptions"), "{text}");
    assert!(!person(&desk, &["set", "2", "--state", "done"]).1.contains("--despite"));
    assert_eq!(person(&desk, &["settings", "--exceptions", "true"]).0, 0);
    let (code, text) = person(&desk, &["set", "2", "--state", "merging", "--despite", "The text follows later"]);
    assert_eq!(code, 0, "{text}");
    let comments = field(&desk, "2", "comments").to_string();
    assert!(comments.contains("Accepted although not confirmed: 1 Builds; 2 Reads well. Reason: The text follows later"), "{comments}");
    assert_eq!(field(&desk, "2", "criteria")[1]["done"], false, "the marks stay as they are");
    assert_eq!(person(&desk, &["set", "2", "--state", "done"]).0, 0, "accepted once");
    // Giving something up needs no points.
    desk.ok(&["new", "Not needed", "--criterion", "Builds"]);
    desk.ok(&["set", "3", "--state", "canceled"]);
}

#[test]
fn is_19_a_batch_does_not_hide_the_open_points_of_its_parts() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Part", "--criterion", "Builds"]);
    desk.ok(&["batch", "Whole", "1", "--state", "todo"]);
    desk.ok(&["next", "2"]);
    desk.ok(&["show", "1"]);
    desk.ok(&["finish", "1", "Built", "--met", "1"]);
    desk.ok(&["finish", "2", "All of it"]);
    person(&desk, &["set", "1", "--not-met", "1"]);
    let (code, text) = person(&desk, &["set", "2", "--state", "done"]);
    assert!(code == 1 && text.contains("PAY-1 has points that nobody has confirmed: 1 Builds. Once checked, first trk set PAY-1 --met 1"), "{text}");
    assert_eq!(field(&desk, "2", "state"), "Review");
}

#[test]
fn is_20_a_change_can_be_bound_to_what_was_read() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        anna.ok(&["label", "api"]);
        anna.ok(&["new", "One", "--priority", "medium", "--label", "api"]);
        anna.ok(&["new", "Two", "--priority", "medium"]);
        let ben = world.joins(&anna, "ben", "");
        ben.ok(&["set", "2", "--priority", "high"]);
        // For several issues, all or nothing.
        anna.fails(1, &["set", "1", "2", "--was", "priority=medium", "--priority", "low"], &["nothing changed. priority of PAY-2 is High now, not medium"]);
        assert_eq!(field(&anna, "1", "priority"), 3);
        let guards = ["set", "1", "--was", "priority=medium", "--was", "labels=API", "--was", "assignee=none", "--was", "state=backlog", "--priority", "low"];
        anna.ok(&guards);
        assert_eq!(field(&anna, "1", "priority"), 4, "{kind}");
        anna.fails(1, &["set", "1", "--was", "colour=red", "--priority", "low"], &["unknown field", "revision"]);
    }
}

#[test]
fn is_20_a_revision_notices_a_change_that_was_changed_back_but_not_the_notes_of_an_agent() {
    let (world, anna) = World::new("server");
    anna.ok(&["new", "One", "--state", "todo", "--criterion", "Builds"]);
    anna.ok(&["next", "1"]);
    let read = field(&anna, "1", "revision");
    let read = read.as_str().unwrap();
    anna.ok(&["note", "1", "Half of it", "--met", "1"]);
    assert_eq!(field(&anna, "1", "revision"), read, "it is the same issue for everybody, whatever waits here");
    let guard = format!("revision={read}");
    let ben = world.joins(&anna, "ben", "");
    assert_eq!(field(&ben, "1", "revision"), read);
    ben.ok(&["set", "1", "--title", "Uno"]);
    ben.ok(&["set", "1", "--title", "One"]);
    let title = field(&ben, "1", "revision");
    ben.ok(&["set", "1", "--criterion", "More"]);
    ben.ok(&["show", "1"]);
    ben.ok(&["set", "1", "--not-criterion", "2"]);
    assert_ne!(field(&ben, "1", "revision"), title, "points are part of what was read");
    anna.fails(1, &["set", "1", "--was", &guard, "--was", "title=One", "--priority", "low"], &["revision of PAY-1 is"]);
    let guard = format!("revision={}", field(&anna, "1", "revision").as_str().unwrap());
    anna.ok(&["set", "1", "--was", &guard, "--priority", "low"]);
    anna.fails(2, &["set", "1", "2", "--was", &guard, "--priority", "low"], &["belongs to one issue"]);
}

#[test]
fn cl_50_one_report_names_what_needs_somebody_and_why() {
    let (world, desk) = World::new("git");
    desk.ok(&["new", "Reviewed", "--state", "review", "--criterion", "Builds", "--assignee", "me"]);
    desk.ok(&["new", "Silent", "--state", "todo", "--criterion", "Builds"]);
    desk.ok(&["new", "Unplanned"]);
    desk.ok(&["new", "Waits", "--state", "todo", "--criterion", "Builds", "--blocked-by", "2,3"]);
    desk.ok(&["new", "Dropped", "--state", "canceled"]);
    desk.ok(&["new", "Unsupplied", "--state", "todo", "--blocked-by", "5"]);
    desk.ok(&["new", "Fine", "--state", "todo", "--criterion", "Builds"]);
    desk.ok(&["next", "2"]);
    aged(&world, 2, 9);
    aged(&world, 1, 3);
    let text = desk.ok(&["status", "--problems", "--fresh"]);
    let expected = "PAY 4 of 5 open issues need something
waiting for a person: 1
  PAY-1 3d 0h, Review, 1 of 1 points open, without a summary  Reviewed
claimed or in progress, but nothing happens: 1
  PAY-2 9d 0h, anna on ";
    assert!(text.starts_with(expected), "{text}");
    for part in [
        "has stored nothing for 216h, without a plan or notes  Silent",
        "waits for PAY-2 In Progress, PAY-3 Backlog, which nobody has planned  Waits",
        "was to wait for PAY-5 Canceled  Unsupplied",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(
        text.contains("planned without \"done when\" points: 1\n  PAY-6") && text.ends_with("anna: In Progress 1, Review 1\n") && !text.contains("Fine"),
        "{text}"
    );
    let found: Value = serde_json::from_str(&desk.ok(&["status", "--problems", "--json", "--for", "4w"])).unwrap();
    assert!(found["findings"].as_array().unwrap().iter().all(|f| f["kind"] != "abandoned"), "{found}");
    assert_eq!((&found["issues"], &found["looked_at"]), (&json!(3), &json!(5)));
    let mine = desk.ok(&["status", "--problems", "--assignee", "none"]);
    assert!(mine.starts_with("PAY 2 of 3 open issues") && !mine.contains("Silent"), "{mine}");
    desk.fails(2, &["status", "--unlabeled"], &["--problems"]);
}

/// Everything a person has to decide, in one list with the most urgent first, and counted the same everywhere.
#[test]
fn wt_01_wt_02_wt_03_what_waits_for_a_person_is_listed_once_and_counted_the_same() {
    let (_world, desk) = World::new("sqlite");
    let quiet = desk.ok(&["status"]);
    assert!(quiet.contains(", 0 waiting\n") && !quiet.contains("person"), "{quiet}");
    let new = |title: &str, state: &str, more: &[&str]| desk.ok(&[&["new", title, "--state", state], more].concat());
    new("Refund", "review", &["--criterion", "Builds"]);
    new("Export", "todo", &[]);
    new("Idea", "backlog", &[]);
    new("Old rule", "todo", &[]);
    new("Total", "todo", &["--blocked-by", "2"]);
    new("Print", "todo", &["--blocked-by", "5"]);
    new("Tax", "todo", &["--blocked-by", "3"]);
    new("Later", "review", &[]);
    new("Broken", "needs-attention", &[]);
    desk.ok(&["next", "2"]);
    desk.ok(&["ask", "2", "--blocking", "Which time zone?\nBerlin or UTC"]);
    desk.ok(&["ask", "3", "Is the ISO code enough?"]);
    desk.ok(&["ask", "4", "Which currency counts?"]);
    desk.ok(&["ask", "8", "Is this put off too?"]);
    desk.ok(&["answer", "PAY-4/Q1", "The one of the customer"]);
    desk.ok(&["answer", "4", "--question", "Q1", "--decision", "docs/decisions/currency.md"]);
    desk.ok(&["set", "4", "--state", "done"]);
    desk.ok(&["set", "8", "--snooze", "2030-01-01"]);
    let text = desk.ok(&["status", "--problems", "--fresh", "--limit", "20"]);
    let group = text.split("waiting for a person: ").nth(1).unwrap();
    let rows: Vec<_> = group.lines().skip(1).take_while(|line| line.starts_with("  ")).map(|line| line.trim_start()).collect();
    let starts = ["PAY-2/Q1 ", "PAY-9 ", "PAY-3/Q1 ", "PAY-1 ", "docs/decisions/currency.md "];
    assert!(group.starts_with("5\n") && rows.len() == 5, "{text}");
    for start in starts {
        assert_eq!(rows.iter().filter(|row| row.starts_with(start)).count(), 1, "{start}\n{text}");
    }
    assert!(rows[0].starts_with(starts[0]) && rows[0].contains("stops the work, 2 issues wait  Which time zone?") && !rows[0].contains("UTC"), "{text}");
    assert!(rows[1].starts_with(starts[1]) && rows[2].starts_with(starts[2]) && rows[2].contains(", 1 issue waits  Is the ISO code enough?"), "{text}");
    assert!(text.contains("s, Review, 1 of 1 points open, without a summary  Refund") && text.contains(", Proposed, from PAY-4/Q1  Old rule"), "{text}");
    // A document of two issues is there for each of them, and once for both.
    desk.ok(&["label", "api"]);
    desk.ok(&["set", "7", "--label", "api"]);
    desk.ok(&["ask", "7", "Which rate?"]);
    desk.ok(&["answer", "PAY-7/Q1", "That of the day"]);
    desk.ok(&["answer", "7", "--question", "Q1", "--decision", "docs/decisions/currency.md"]);
    assert!(desk.ok(&["status", "--problems", "--label", "api"]).contains("docs/decisions/currency.md "));
    assert!(desk.ok(&["status", "--problems"]).contains("waiting for a person: 5\n"));
    let line = "waits for a person: 2 stopped, 1 question, 1 review, 1 document (trk status --problems)\n";
    assert!(line.len() <= 100);
    let status = desk.ok(&["status"]);
    assert!(status.lines().next().unwrap().ends_with(" blocked") && status.contains(line), "{status}");
    assert!(desk.ok(&["mine"]).contains(line));
    let json = |args: &[&str]| serde_json::from_str::<Value>(&desk.ok(args)).unwrap();
    assert_eq!((json(&["status", "--json"])["waiting"].clone(), json(&["mine", "--json"])["waits_for_person"].clone()), (json!(5), json!(5)));
    // An answer, a decision and an acceptance take each of them off.
    assert_eq!(person(&desk, &["answer", "PAY-2/Q1", "UTC"]).0, 0);
    desk.ok(&["answer", "PAY-3/Q1", "Yes"]);
    desk.fails(2, &["answer", "PAY-3/Q1", "--question", "Q2", "No"], &["two questions"]);
    let document = desk.folder.join("docs/decisions/currency.md");
    let text = std::fs::read_to_string(&document).unwrap();
    std::fs::write(&document, text.replace("Proposed", "Accepted")).unwrap();
    desk.ok(&["set", "1", "--state", "done", "--met", "1"]);
    assert!(desk.ok(&["status"]).contains("waits for a person: 1 stopped (trk"));
    desk.ok(&["set", "9", "--state", "todo"]);
    let mine = desk.ok(&["mine"]);
    assert!(!mine.contains("waits for a person") && desk.ok(&["status"]).contains(", 0 waiting\n"), "{mine}");
}

#[test]
fn cl_50_the_report_says_where_the_issues_belong_and_what_is_lost() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["milestone", "First"]);
    desk.ok(&["label", "api", "cli"]);
    desk.ok(&["new", "Gone", "--state", "todo", "--criterion", "Builds"]);
    desk.ok(&["new", "Waits", "--state", "todo", "--blocked-by", "1", "--milestone", "M1", "--label", "api,cli"]);
    desk.ok(&["new", "Other", "--state", "todo", "--label", "api"]);
    crate::repair::tamper(&world, "issues/2", |text| Some(text.replace("\"blocked_by\":[1]", "\"blocked_by\":[99]")));
    let text = desk.ok(&["status", "--problems", "--fresh"]);
    assert!(text.contains("waits for PAY-99, which does not exist  Waits"), "{text}");
    // Two reasons, but one issue.
    assert!(text.starts_with("PAY 2 of 3 open issues") && text.contains("milestones: M1 1, none 1\nlabels: api 2, cli 1\n"), "{text}");
}

#[test]
fn is_20_a_guarded_change_whose_reply_was_lost_is_not_refused_by_its_own_effect() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "One", "--priority", "medium"]);
    let guarded = ["set", "1", "--was", "priority=medium", "--priority", "low"];
    unread(&desk, &guarded);
    let reply = desk.ok(&guarded);
    assert!(reply.contains("already stored"), "{reply}");
    // Meant again, it is a new decision, and Medium is not there any more.
    desk.fails(1, &guarded, &["priority of PAY-1 is Low now"]);
}

#[test]
fn cl_27_a_mark_counts_the_points_before_they_are_replaced_and_says_so() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "One", "--criterion", "Builds", "--criterion", "Reads well"]);
    desk.fails(1, &["set", "1", "--criteria", "Compiles\nReads well", "--met", "1"], &["before --criteria replaces them", "second call"]);
    assert_eq!(field(&desk, "1", "criteria")[0]["text"], "Builds");
    desk.ok(&["set", "1", "--criteria", "Reads well\nCompiles", "--met", "2"]);
    assert_eq!(field(&desk, "1", "criteria"), json!([{"text": "Reads well", "done": true}, {"text": "Compiles", "done": false}]));
}
