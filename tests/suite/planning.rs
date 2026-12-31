//! Estimates, due dates and the settings for them, `docs/specs/issues.md#estimates-and-due-dates`.

use crate::cli::{Desk, World};
use serde_json::{Value, json};
use std::{fs, path::Path};

fn person(desk: &Desk, arguments: &[&str]) -> (i32, String) {
    let output = desk.command(arguments).env("TRK_AGENT", "").output().unwrap();
    let text = [output.stdout, output.stderr].concat();
    (output.status.code().unwrap(), String::from_utf8(text).unwrap())
}

fn field(desk: &Desk, number: &str, name: &str) -> Value {
    serde_json::from_str::<Value>(&desk.ok(&["show", number, "--json", name])).unwrap()[name].clone()
}

/// A clock for the zone of the tracker: `date` that says this day, and notes the zone it was asked for.
fn on(desk: &Desk, day: &str, arguments: &[&str]) -> String {
    let bin = desk.home.join("clock");
    fs::create_dir_all(&bin).unwrap();
    crate::kit::program(&bin.join("date"), &format!("#!/bin/sh\necho \"$TZ\" > '{}'\necho {day}\n", desk.home.join("zone").display()));
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let output = desk.command(arguments).env("PATH", path).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read_to_string(desk.home.join("zone")).unwrap().trim(), "Europe/Berlin");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn pl_01_an_estimate_is_set_changed_and_cleared_and_keeps_unknown_apart_from_nothing() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = World::new(kind);
        desk.ok(&["new", "One", "--estimate", "3", "--due", "2026-12-31"]);
        desk.ok(&["new", "Two", "--estimate", "0"]);
        desk.ok(&["new", "Three"]);
        assert_eq!((field(&desk, "1", "estimate"), field(&desk, "2", "estimate"), field(&desk, "3", "estimate")), (json!(3), json!(0), json!(null)));
        assert!(desk.ok(&["show", "1"]).contains("estimate 3; due 2026-12-31"));
        assert_eq!(desk.ok(&["ls", "--state", "backlog", "--no", "estimate", "--json", "number"]), "[{\"number\":3}]\n");
        desk.ok(&["set", "1", "2", "--estimate", "none", "--due", "2027-01-15"]);
        assert_eq!((field(&desk, "2", "estimate"), field(&desk, "2", "due")), (json!(null), json!("2027-01-15")));
        desk.ok(&["set", "2", "--was", "due=2027-01-15", "--due", "none"]);
        assert_eq!(field(&desk, "2", "due"), json!(null));
        desk.fails(1, &["set", "1", "--due", "2026-02-30"], &["no date", "Write it like"]);
        desk.fails(1, &["set", "1", "--estimate", "much"], &["a whole number up to 1000, or none"]);
    }
}

#[test]
fn pl_01_plans_and_joint_edits_know_both_fields() {
    let (_world, desk) = World::new("sqlite");
    let write = |name: &str, value: Value| fs::write(desk.folder.join(name), value.to_string()).unwrap();
    write("plan.json", json!({"request": "a", "issues": [{"ref": "x", "title": "One", "estimate": 5, "due": "2026-12-31"}]}));
    desk.ok(&["create-many", "plan.json"]);
    write("edits.json", json!({"request": "b", "edits": [{"id": 1, "estimate": 8, "due": "none", "was": {"estimate": 5}}]}));
    desk.ok(&["set-many", "edits.json"]);
    assert_eq!((field(&desk, "1", "estimate"), field(&desk, "1", "due")), (json!(8), json!(null)));
    write("wrong.json", json!({"request": "c", "issues": [{"ref": "x", "title": "One", "estimate": "big", "due": "soon"}]}));
    let (code, text) = desk.run(&["create-many", "wrong.json", "--all-errors"]);
    assert!(code == 1 && text.contains("no estimate") && text.contains("no date"), "{text}");
    assert!(desk.ok(&["show", "1", "--as-plan"]).contains("\"estimate\": 8"));
}

#[test]
fn pl_02_overdue_work_is_found_by_the_day_of_the_tracker() {
    let (_world, desk) = World::new("sqlite");
    for (title, due) in [("Late", "2026-03-20"), ("Today", "2026-03-29"), ("Soon", "2026-04-02"), ("Far", "2026-06-01"), ("Open end", "none")] {
        desk.ok(&["new", title, "--state", "todo", "--due", due, "--criterion", "Builds"]);
    }
    desk.ok(&["new", "Closed", "--state", "canceled", "--due", "2026-01-01"]);
    assert_eq!(person(&desk, &["settings", "--time-zone", "Europe/Berlin"]).0, 0);
    let ls = |day: &str, when: &str| on(&desk, day, &["ls", "--due", when]);
    assert_eq!(ls("2026-03-29", "overdue"), "PAY-1 Todo  Late (due 2026-03-20, 9 days over)\n");
    assert_eq!(ls("2026-03-30", "overdue").lines().count(), 2, "the day is over");
    let week = "PAY-1 Todo  Late (due 2026-03-20, 9 days over)\nPAY-2 Todo  Today (due 2026-03-29, today)\nPAY-3 Todo  Soon (due 2026-04-02, in 4 days)\n";
    assert_eq!((ls("2026-03-29", "7d").as_str(), ls("2026-03-29", "2026-04-05").as_str()), (week, week));
    let text = on(&desk, "2026-03-29", &["status", "--problems"]);
    assert!(text.contains("overdue: 1\n  PAY-1 0s, due 2026-03-20, 9 days over  Late") || text.contains("due 2026-03-20, 9 days over  Late"), "{text}");
    desk.fails(2, &["ls", "--due", "soon"], &["overdue, a period"]);
}

#[test]
fn pl_03_a_scale_holds_for_new_estimates_and_keeps_old_ones() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "One", "--estimate", "4"]);
    desk.fails(1, &["settings", "--estimates", "shirts"], &["only a person"]);
    let (code, text) = person(&desk, &["settings", "--estimates", "shirts", "--larger-estimates", "true"]);
    assert!(code == 0 && text.contains("estimates: shirts with larger steps") && text.contains("kept although not on this scale: PAY-1"), "{text}");
    desk.ok(&["new", "Two", "--estimate", "xxl"]);
    assert!(desk.ok(&["show", "2"]).contains("estimate XXL (13)") && desk.ok(&["show", "1"]).contains("estimate 4\n"));
    desk.fails(1, &["set", "2", "--estimate", "4"], &["XS (1), S (2), M (3), L (5), XL (8), XXL (13), XXXL (21), or none"]);
    // Something else about the first one can be changed.
    desk.ok(&["set", "1", "--priority", "low"]);
    person(&desk, &["settings", "--estimates", "off"]);
    desk.fails(1, &["set", "2", "--estimate", "3"], &["does not estimate", "trk settings"]);
    assert_eq!(field(&desk, "2", "estimate"), 13);
    assert_eq!(person(&desk, &["settings", "--estimates", "metres"]).0, 1);
}

#[test]
fn pl_03_a_time_zone_has_to_exist_and_the_system_knows_its_days() {
    let (_world, desk) = World::new("sqlite");
    for wrong in ["Europe/Atlantis", "../../etc/hosts", "/etc/hosts", ""] {
        assert_eq!(person(&desk, &["settings", "--time-zone", wrong]).0, 2, "{wrong}");
    }
    if !Path::new("/usr/share/zoneinfo/Pacific/Kiritimati").exists() {
        return;
    }
    // 26 hours apart, so at no moment is it the same day in both.
    let (first, last) = ("Pacific/Kiritimati", "Etc/GMT+12");
    let count = |zone: &str, due: &str| {
        assert_eq!(person(&desk, &["settings", "--time-zone", zone]).0, 0);
        desk.ok(&["set", "1", "--due", due]);
        desk.ok(&["ls", "--due", "overdue", "--count"])
    };
    desk.ok(&["new", "One", "--state", "todo"]);
    let day = |zone: &str| {
        let said = std::process::Command::new("date").arg("+%Y-%m-%d").env("TZ", zone).output().unwrap();
        String::from_utf8(said.stdout).unwrap().trim().to_owned()
    };
    let due = day(last);
    assert!(count(first, &due).starts_with('1') && count(last, &due).starts_with('0'), "{due}");
}
