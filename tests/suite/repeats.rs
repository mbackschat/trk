//! Issues that come again, `docs/specs/creation.md#issues-that-come-again`.

use crate::cli::{Desk, World};
use serde_json::{Value, json};
use std::fs;

/// Runs a command on this day of the tracker's zone. The days lie in the past, because the clock of the machine has to be beyond them.
fn on(desk: &Desk, day: &str, arguments: &[&str]) -> (i32, String) {
    let bin = desk.home.join("clock");
    fs::create_dir_all(&bin).unwrap();
    crate::kit::program(&bin.join("date"), &format!("#!/bin/sh\necho {day}\n"));
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let output = desk.command(arguments).env("PATH", path).output().unwrap();
    (output.status.code().unwrap(), String::from_utf8([output.stdout, output.stderr].concat()).unwrap())
}

fn berlin(kind: &'static str) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    person.ok(&["settings", "--time-zone", "Europe/Berlin"]);
    (world, desk)
}

fn count(desk: &Desk) -> usize {
    serde_json::from_str::<Vec<Value>>(&desk.ok(&["ls", "--all", "--fresh", "--json", "number"])).unwrap().len()
}

fn field(desk: &Desk, number: &str, name: &str) -> Value {
    serde_json::from_str::<Value>(&desk.ok(&["show", number, "--json", name])).unwrap()[name].clone()
}

fn close(desk: &Desk, number: &str) {
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["set", number, "--state", "done", "--despite", "a test"]);
}

#[test]
fn rc_01_rc_04_the_next_issue_comes_once_and_only_after_the_last_one_and_its_date() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = berlin(kind);
        let ben = world.joins(&anna, "ben", "codex");
        let reply = anna.ok(&["new", "Report", "--state", "todo", "--priority", "high", "--every", "week", "--due", "2026-01-02"]);
        assert!(reply.starts_with("PAY-1 Todo High"), "{reply}");
        let next = |desk: &Desk, day: &str| on(desk, day, &["next"]).1;
        assert!(next(&anna, "2026-01-01").starts_with("PAY-1"));
        // It is open, so nobody gets the same work a second time, however late it is.
        let reply = next(&ben, "2026-01-05");
        assert!(reply.starts_with("nothing is ready") && count(&anna) == 1, "{reply}");
        anna.ok(&["finish", "1", "Sent"]);
        close(&anna, "1");
        assert!(next(&ben, "2026-01-02").starts_with("nothing is ready"), "its own day is not over");
        let claimed = next(&ben, "2026-01-03");
        assert!(claimed.starts_with("PAY-2 In Progress High ben") && claimed.contains("due 2026-01-09; repeat R1"), "{claimed}");
        assert!(!claimed.contains("There was no issue"));
        // Anna's copy still says that nothing has been created for it.
        assert_eq!(on(&anna, "2026-01-03", &["repeat", "--create"]), (0, "nothing is due\n".into()));
        close(&anna, "2");
        let (_, made) = on(&anna, "2026-02-01", &["repeat", "--create"]);
        assert!(made.starts_with("PAY-3 Todo High") && made.ends_with(" from R1\n") && made.lines().count() == 1, "{made}");
        assert_eq!(on(&ben, "2026-02-01", &["repeat", "--create"]), (0, "nothing is due\n".into()));
        let shown = anna.ok(&["show", "3"]);
        assert!(shown.contains("due 2026-02-06") && shown.contains("There was no issue for 2026-01-16, 2026-01-23, 2026-01-30."), "{shown}");
        assert_eq!(count(&ben), 3);
    }
}

/// An older state of the definition, as after a restored backup, knows nothing of the issue that exists.
#[test]
fn rc_01_a_moved_or_restored_tracker_creates_nothing_again() {
    let (world, anna) = berlin("sqlite");
    anna.ok(&["new", "Report", "--state", "todo", "--every", "week", "--due", "2026-01-02"]);
    close(&anna, "1");
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    assert!(on(&anna, "2026-01-05", &["repeat", "--create"]).1.starts_with("PAY-2"));
    drop(store);
    let person = anna.at(anna.folder.clone(), anna.home.clone()).person();
    person.ok(&["move", "main", "elsewhere", "--backend", "sqlite", "--path", world.root.0.join("moved.db").to_str().unwrap()]);
    close(&anna, "2");
    assert_eq!(on(&anna, "2026-01-05", &["repeat", "--create"]).1, "nothing is due\n");
    assert!(on(&anna, "2026-01-10", &["repeat", "--create"]).1.starts_with("PAY-3"));
}

/// Two zones whose days never are the same tell whether the day is asked for at the right place, whatever time it is now.
#[test]
fn rc_02_the_day_begins_at_midnight_in_the_zone_of_the_tracker() {
    let (_world, desk) = World::new("sqlite");
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    let said = std::process::Command::new("date").arg("+%Y-%m-%d").env("TZ", "Etc/GMT+12").output().unwrap();
    let west = String::from_utf8(said.stdout).unwrap().trim().to_owned();
    person.ok(&["settings", "--time-zone", "Etc/GMT+12"]);
    desk.ok(&["new", "Report", "--state", "todo", "--every", "day", "--due", &west]);
    close(&desk, "1");
    assert_eq!(desk.ok(&["repeat", "--create"]), "nothing is due\n");
    assert!(desk.ok(&["repeat"]).contains("The next one comes on "));
    person.ok(&["settings", "--time-zone", "Pacific/Kiritimati"]);
    assert!(person.ok(&["mine"]).contains("due again: R1 Report. Create: trk repeat --create"));
    assert!(desk.ok(&["next"]).starts_with("PAY-2"));
    assert!(!person.ok(&["mine"]).contains("due again"));
}

#[test]
fn rc_03_a_repeat_has_its_own_content_dates_and_end() {
    let (_world, desk) = berlin("sqlite");
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    person.ok(&["label", "Ops"]);
    person.ok(&["milestone", "First"]);
    desk.ok(&[
        "new",
        "Renew",
        "--description",
        "All of them",
        "--criterion",
        "Valid for a year",
        "--label",
        "Ops",
        "--milestone",
        "M1",
        "--estimate",
        "2",
        "--lead",
        "me",
    ]);
    desk.ok(&["new", "Tell the users", "--parent", "1", "--criterion", "Mail"]);
    desk.ok(&["set", "1", "--state", "todo"]);
    desk.fails(1, &["repeat", "1", "--every", "month"], &["say when PAY-1 is due"]);
    desk.fails(1, &["repeat", "1", "--every", "fortnight", "--due", "2026-01-31"], &["no interval", "2 weeks"]);
    let (_, reply) = on(&desk, "2026-01-05", &["repeat", "1", "--every", "month", "--due", "2026-01-31"]);
    assert_eq!(reply, "R1 every month  Renew: PAY-1 Todo due 2026-01-31, in 26 days. The next one is due 2026-02-28 and waits until this one is closed\n");
    // The reply was lost.
    on(&desk, "2026-01-05", &["repeat", "1", "--every", "month", "--due", "2026-01-31"]);
    assert_eq!(serde_json::from_str::<Vec<Value>>(&desk.ok(&["repeat", "--json"])).unwrap().len(), 1);
    desk.fails(1, &["repeat", "1", "--every", "week"], &["PAY-1 belongs to R1 already", "trk repeat R1 --every"]);
    // The issue goes its own way.
    desk.ok(&["set", "1", "--title", "Renew only one", "--met", "1"]);
    close(&desk, "2");
    close(&desk, "1");
    assert!(on(&desk, "2026-02-02", &["repeat", "--create"]).1.starts_with("PAY-3 Todo"));
    let again: Value =
        serde_json::from_str(&desk.ok(&["show", "3", "--json", "title,description,criteria,labels,milestone,estimate,lead,assignee,due,children"])).unwrap();
    assert_eq!(
        again,
        json!({"title": "Renew", "description": "All of them", "criteria": [{"done": false, "text": "Valid for a year"}], "labels": ["Ops"], "milestone": null,
               "estimate": 2, "lead": "anna", "assignee": null, "due": "2026-02-28", "children": [{"number": 4, "state": "Todo"}]})
    );
    assert_eq!(field(&desk, "4", "title"), json!("Tell the users"));
    // Content from another issue, then other dates. Neither touches PAY-3.
    desk.ok(&["new", "Renew by script", "--state", "todo"]);
    desk.ok(&["repeat", "R1", "--like", "5"]);
    desk.fails(1, &["repeat", "R1", "--due", "2026-02-28"], &["was due 2026-02-28"]);
    let (_, reply) = on(&desk, "2026-02-03", &["repeat", "r1", "--every", "2 weeks"]);
    assert!(reply.starts_with("R1 every 2 weeks  Renew by script: PAY-3 Todo due 2026-02-28") && reply.contains("due 2026-03-14"), "{reply}");
    assert_eq!((field(&desk, "3", "title"), field(&desk, "3", "due")), (json!("Renew"), json!("2026-02-28")));
    person.ok(&["set", "3", "4", "--state", "canceled"]);
    assert!(on(&desk, "2026-03-02", &["repeat", "--create"]).1.starts_with("PAY-6 Todo"));
    assert_eq!((field(&desk, "6", "title"), field(&desk, "6", "due")), (json!("Renew by script"), json!("2026-03-14")));
    // The end.
    assert!(desk.ok(&["repeat", "R1", "--end"]).ends_with("ended\n"));
    close(&desk, "6");
    assert_eq!(on(&desk, "2026-05-01", &["repeat", "--create"]).1, "nothing is due\n");
    assert!(desk.ok(&["repeat"]).starts_with("nothing repeats") && desk.ok(&["repeat", "--all"]).starts_with("R1"));
    desk.fails(1, &["repeat", "R1", "--every", "week"], &["R1 has ended"]);
    // One that is closed is a model. The new repeat has a key of its own.
    on(&desk, "2026-05-01", &["repeat", "6", "--every", "weekday", "--due", "2026-05-04"]);
    assert_eq!(field(&desk, "6", "due"), json!("2026-03-14"));
    let (_, made) = on(&desk, "2026-05-01", &["repeat", "--create"]);
    assert!(made.starts_with("PAY-7 Todo") && made.contains("from R2") && field(&desk, "7", "due") == json!("2026-05-04"), "{made}");
}

#[test]
fn rc_03_a_template_gives_the_content_once() {
    let (_world, desk) = berlin("sqlite");
    fs::write(desk.folder.join("t.json"), r#"{"issue":{"criteria":["Checked"],"priority":"low"},"sub_issues":[{"title":"Part"}]}"#).unwrap();
    desk.ok(&["template", "audit", "--define", "t.json"]);
    desk.fails(1, &["new", "Audit", "--template", "audit", "--every", "month"], &["say when"]);
    desk.fails(2, &["new", "Audit", "--every", "month", "--draft"], &["--every"]);
    desk.ok(&["new", "Audit", "--template", "audit", "--state", "todo", "--every", "month", "--due", "2026-01-15"]);
    desk.ok(&["template", "audit", "--remove"]);
    close(&desk, "2");
    close(&desk, "1");
    assert!(on(&desk, "2026-01-16", &["repeat", "--create"]).1.starts_with("PAY-3"));
    assert_eq!((field(&desk, "3", "criteria"), field(&desk, "3", "priority")), (json!([{"done": false, "text": "Checked"}]), json!(4)));
}

#[test]
fn rc_04_what_has_gone_is_left_out_and_one_that_fails_holds_up_nobody() {
    let (_world, desk) = berlin("sqlite");
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    person.ok(&["label", "Web", "Mobile", "--group", "Component", "--mode", "multi"]);
    person.ok(&["label", "Ops"]);
    desk.ok(&["new", "Both", "--state", "todo", "--label", "Web,Mobile", "--every", "day", "--due", "2026-01-02"]);
    desk.ok(&["new", "Report", "--state", "todo", "--label", "Ops", "--every", "week", "--due", "2026-01-02"]);
    // An issue may have only one of the two by now, and nobody has told the repeat which.
    person.ok(&["set", "1", "--not-label", "Web", "--state", "done"]);
    person.ok(&["set", "2", "--state", "done"]);
    person.ok(&["label", "--group", "Component", "--mode", "single"]);
    person.ok(&["label", "Ops", "--archive"]);
    let (code, claimed) = on(&desk, "2026-01-05", &["next"]);
    assert!(code == 0 && claimed.contains("PAY-3 In Progress anna  Report"), "{claimed}");
    assert!(claimed.contains("R1 could not create its issue: "), "{claimed}");
    let shown = desk.ok(&["show", "3"]);
    assert!(shown.contains("R2 asks for something that is not there any more, so this issue lacks it: ") && !shown.contains("labels Ops"), "{shown}");
    // Whoever runs it alone hears of it with an exit code.
    let (code, reply) = on(&desk, "2026-01-05", &["repeat", "--create"]);
    assert!(code == 1 && reply.contains("R1 could not create its issue: "), "{reply}");
    desk.ok(&["repeat", "R1", "--like", "1"]);
    assert!(on(&desk, "2026-01-05", &["repeat", "--create"]).1.starts_with("PAY-4 Todo"));
}

#[test]
fn rc_03_a_batch_comes_again_as_a_batch_with_parts_that_an_agent_can_get() {
    let (_world, desk) = berlin("sqlite");
    for title in ["Second", "First"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    desk.ok(&["batch", "Both", "1", "2", "--state", "todo"]);
    desk.ok(&["set", "2", "--before", "1", "--within", "parent"]);
    desk.ok(&["repeat", "3", "--every", "week", "--due", "2026-01-02"]);
    for number in ["1", "2", "3"] {
        close(&desk, number);
    }
    let (_, claimed) = on(&desk, "2026-01-05", &["next"]);
    assert!(claimed.starts_with("PAY-4 In Progress") && claimed.contains("batch"), "{claimed}");
    assert_eq!((field(&desk, "5", "title"), field(&desk, "6", "title")), (json!("First"), json!("Second")));
    // Only one level, and nobody finds that out weeks later.
    desk.ok(&["new", "Top"]);
    desk.ok(&["new", "Middle", "--parent", "7"]);
    desk.ok(&["new", "Bottom", "--parent", "8"]);
    desk.fails(1, &["repeat", "7", "--every", "week", "--due", "2026-01-09"], &["PAY-8 has sub-issues itself"]);
    // Planned once and finished, the next ones need no planning.
    desk.ok(&["new", "Report", "--every", "week", "--due", "2026-01-02"]);
    close(&desk, "10");
    assert!(on(&desk, "2026-01-05", &["repeat", "--create"]).1.starts_with("PAY-11 Todo"));
}

#[test]
fn rc_01_work_that_goes_on_in_another_issue_does_not_come_again() {
    let (_world, desk) = berlin("sqlite");
    desk.ok(&["new", "Report", "--state", "todo", "--every", "week", "--due", "2026-01-02"]);
    desk.ok(&["new", "The report", "--state", "todo"]);
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["set", "1", "--duplicate-of", "2"]);
    assert_eq!(on(&desk, "2026-01-05", &["repeat", "--create"]).1, "nothing is due\n");
    assert!(on(&desk, "2026-01-05", &["repeat"]).1.contains("PAY-2 Todo"));
    close(&desk, "2");
    assert!(on(&desk, "2026-01-05", &["repeat", "--create"]).1.starts_with("PAY-3"));
}

#[test]
fn rc_04_a_file_or_a_closed_project_of_the_first_one_stops_no_later_one() {
    let (_world, desk) = berlin("sqlite");
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    person.ok(&["project", "Alpha", "--description", "A goal"]);
    fs::write(desk.folder.join("log.txt"), "text").unwrap();
    let text = "See [the log](attachment:log.txt), and [this](https://example.invalid)";
    desk.ok(&[
        "new",
        "Report",
        "--state",
        "todo",
        "--project",
        "Alpha",
        "--description",
        text,
        "--attach",
        "log.txt",
        "--every",
        "week",
        "--due",
        "2026-01-02",
    ]);
    close(&desk, "1");
    person.ok(&["project", "Alpha", "--close"]);
    let (_, made) = on(&desk, "2026-01-05", &["repeat", "--create"]);
    assert!(made.starts_with("PAY-2 Todo"), "{made}");
    assert_eq!(field(&desk, "2", "description"), json!("See [the log] (A1 of PAY-1), and [this](https://example.invalid)"));
    let shown = desk.ok(&["show", "2"]);
    assert!(shown.contains("lacks it: the project Alpha is closed."), "{shown}");
}

#[test]
fn rc_02_a_weekday_a_repetition_and_an_undo_say_what_they_mean() {
    let (_world, desk) = berlin("sqlite");
    desk.fails(1, &["new", "Post", "--every", "weekday", "--due", "2026-01-03"], &["2026-01-03 is a Saturday or a Sunday"]);
    desk.ok(&["new", "Report", "--state", "todo"]);
    desk.ok(&["set", "1", "--due", "2026-01-01"]);
    desk.ok(&["repeat", "1", "--every", "week", "--due", "2026-01-02"]);
    desk.fails(1, &["undo", "1"], &["PAY-1 comes again as R1", "trk repeat R1 --end"]);
    desk.ok(&["repeat", "R1", "--end"]);
    close(&desk, "1");
    // A closed one is a model. The reply was lost.
    let again = || on(&desk, "2026-01-05", &["repeat", "1", "--every", "week", "--due", "2026-01-09"]);
    assert_eq!((again().0, again().0), (0, 0));
    assert_eq!(serde_json::from_str::<Vec<Value>>(&desk.ok(&["repeat", "--json"])).unwrap().len(), 1);
}

/// BU-78. Neither an old copy nor a handover that claims the next issue leaves out what is due.
#[test]
fn rc_04_what_is_due_is_found_with_an_old_copy_and_by_a_handover() {
    let (world, anna) = berlin("server");
    let ben = world.joins(&anna, "ben", "codex");
    anna.ok(&["new", "Report", "--state", "todo", "--every", "week", "--due", "2026-01-02"]);
    ben.ok(&["ls", "--fresh"]);
    close(&anna, "1");
    let (_, claimed) = on(&ben, "2026-01-05", &["next"]);
    assert!(claimed.starts_with("PAY-2 In Progress ben") || claimed.contains("PAY-2 In Progress"), "{claimed}");
    ben.ok(&["release", "2"]);
    close(&ben, "2");
    ben.ok(&["new", "Other", "--state", "todo"]);
    ben.ok(&["next", "3"]);
    let (_, reply) = on(&ben, "2026-02-01", &["finish", "3", "did it", "--next"]);
    assert!(reply.contains("PAY-3 Review") && reply.contains("PAY-4 In Progress"), "{reply}");
}

#[test]
fn bu_78_a_repeat_is_set_up_and_looked_up_in_one_call_and_costs_a_claim_nothing() {
    let (world, desk) = berlin("sqlite");
    desk.ok(&["new", "Report", "--state", "todo", "--every", "day", "--due", "2026-01-01"]);
    for day in 2..=6 {
        close(&desk, &(day - 1).to_string());
        assert!(on(&desk, &format!("2026-01-0{day}"), &["repeat", "--create"]).1.starts_with(&format!("PAY-{day} ")));
    }
    let (_, shown) = on(&desk, "2026-01-06", &["repeat"]);
    assert!(shown.len() <= 200 && shown.contains("PAY-6 Todo due 2026-01-06, today. The next one is due 2026-01-07"), "{shown}");
    let store = rusqlite::Connection::open(world.root.0.join("home/data/trk/pay.db")).unwrap();
    let stored = || store.query_row("SELECT count(*) FROM commands", [], |row| row.get::<_, i64>(0)).unwrap();
    let before = stored();
    assert!(on(&desk, "2026-01-06", &["next"]).1.starts_with("PAY-6"));
    assert_eq!(stored() - before, 1);
}
