//! The personal overview and the private list, `docs/specs/mine.md`.

use crate::{
    cli::{Desk, World},
    kit::git,
};
use serde_json::Value;
use std::fs;

fn data(desk: &Desk) -> Value {
    serde_json::from_str(&desk.ok(&["mine", "--json"])).unwrap()
}

#[test]
fn cl_52_bu_69_one_call_shows_what_concerns_a_member_in_order() {
    let (world, ben) = World::new("git");
    let anna = world.joins(&ben, "carla", "");
    assert!(anna.ok(&["mine"]).starts_with("nothing is yours yet"));
    ben.ok(&["new", "Working", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    ben.ok(&["ls", "--fresh"]);
    for (title, more) in [
        ("Low", &["--state", "todo", "--priority", "low", "--assignee", "carla"][..]),
        ("Late", &["--state", "todo", "--assignee", "carla", "--due", "2020-01-02"]),
        ("Awaited", &["--state", "todo", "--assignee", "carla"]),
        ("Urgent", &["--state", "todo", "--priority", "urgent", "--assignee", "carla", "--blocked-by", "4"]),
        ("Led", &["--lead", "carla"]),
        ("Somebody else's", &[]),
    ] {
        ben.ok(&[&["new", title][..], more].concat());
    }
    anna.ok(&["ls", "--fresh"]);
    anna.ok(&["new", "Asked for"]);
    anna.ok(&["set", "7", "--priority", "low"]);
    let before = git(&world.root.0.join("remote.git"), &["rev-parse", "trk"]);
    let out = anna.ok(&["mine"]);
    let order = [
        "you work on\n  PAY-1",
        "assigned to you\n  PAY-3",
        "over",
        "PAY-5",
        "(blocked)",
        "PAY-4",
        "(1 wait for it)",
        "PAY-2",
        "you answer for\n  PAY-6",
        "you have filed\n  PAY-8",
        "you changed last: PAY-7 Backlog",
    ];
    let mut rest = out.as_str();
    for part in order {
        let at = rest.find(part).unwrap_or_else(|| panic!("{part:?} is missing or too early: {out}"));
        rest = &rest[at..];
    }
    assert_eq!(out.matches("PAY-1 ").count(), 1, "{out}");
    // Asking for the groups one by one costs more, and still gives no reasons.
    let lists = [&["ls", "--assignee", "me"][..], &["ls", "--lead", "me", "--state", "backlog"], &["ls", "--steps"], &["ls", "--due", "overdue"]];
    assert!(out.len() < lists.iter().map(|words| anna.ok(words).len() + words.join(" ").len()).sum::<usize>(), "{out}");
    assert!(anna.ok(&["mine", "--limit", "1"]).contains("assigned to you (1 of 4)"));
    let all = data(&anna);
    assert_eq!((all["assigned"]["count"].as_u64(), all["working"]["issues"][0]["number"].as_u64()), (Some(4), Some(1)));
    assert_eq!(git(&world.root.0.join("remote.git"), &["rev-parse", "trk"]), before);
}

#[test]
fn cl_53_everybody_has_a_list_of_their_own() {
    for kind in ["git", "sqlite", "server"] {
        let (world, ben) = World::new(kind);
        for title in ["One", "Two", "Three"] {
            ben.ok(&["new", title, "--state", "todo"]);
        }
        let history = ben.ok(&["show", "1", "2", "3", "--json", "history,assignee,state,updated"]);
        ben.ok(&["follow", "3", "1", "--list", "Release"]);
        ben.ok(&["follow", "2"]);
        let numbers = |desk: &Desk| data(desk)["followed"].as_array().unwrap().iter().map(|row| row["number"].as_u64().unwrap()).collect::<Vec<_>>();
        assert_eq!(numbers(&ben), [2, 3, 1]);
        ben.ok(&["follow", "1", "3", "--list", "Release"]);
        assert_eq!(numbers(&ben), [2, 1, 3]);
        ben.ok(&["follow", "3", "--first"]);
        assert_eq!(numbers(&ben), [2, 3, 1]);
        ben.ok(&["follow", "3"]);
        ben.ok(&["follow", "--list", "Release", "--rename", "Release 2"]);
        assert!(ben.ok(&["mine"]).contains("you follow\n  PAY-2 Todo  Two\nyou follow: Release 2\n  PAY-3 Todo  Three\n  PAY-1 Todo  One\n"));
        ben.fails(1, &["follow", "--list", "Release", "--rename", "X"], &["no list \"Release\""]);
        ben.fails(2, &["follow"], &["trk mine"]);
        // The same clone and computer, another member.
        let other = ben.command(&["mine", "--json"]).env("TRK_MEMBER", "dora").output().unwrap();
        assert!(other.status.success() || String::from_utf8_lossy(&other.stdout).contains("member"), "{other:?}");
        assert!(!String::from_utf8_lossy(&other.stdout).contains("Release"));
        assert_eq!(ben.ok(&["ls", "--followed"]).lines().count(), 3);
        ben.ok(&["follow", "--list", "Release 2", "--stop"]);
        assert_eq!(numbers(&ben), [2]);
        ben.ok(&["follow", "1"]);
        ben.ok(&["follow", "2", "--stop"]);
        assert_eq!(numbers(&ben), [1]);
        assert_eq!(ben.ok(&["show", "1", "2", "3", "--json", "history,assignee,state,updated"]), history, "{kind}");
        if kind == "git" {
            assert_eq!(git(&ben.folder, &["status", "--short", "--untracked-files=all"]).matches("focus").count(), 0);
        }
        drop(world);
    }
}

#[test]
fn cl_54_news_stay_new_until_a_person_has_seen_them() {
    let (world, ben) = World::new("server");
    let anna = world.joins(&ben, "carla", "");
    for title in ["Base", "Waits", "Gone"] {
        ben.ok(&["new", title, "--state", "todo"]);
    }
    ben.ok(&["set", "2", "--blocked-by", "1"]);
    fs::create_dir_all(anna.folder.join(".trk")).unwrap();
    let config = anna.folder.join(".trk/local.toml");
    let settings = fs::read_to_string(&config).unwrap_or_default();
    fs::write(&config, format!("{settings}\n[views]\nopen = [\"--state\", \"todo\"]\n")).unwrap();
    anna.ok(&["follow", "2", "--view", "open"]);
    let out = anna.ok(&["mine", "--fresh"]);
    assert!(out.contains("PAY-2 Todo  Waits\n") && out.contains("view open: 3: 3 Todo"), "{out}");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    ben.ok(&["comment", "2", "It has begun"]);
    ben.ok(&["set", "2", "--priority", "high"]);
    ben.ok(&["set", "1", "--state", "canceled"]);
    let news = "(new: priority, 1 comment, no longer blocked)";
    // As data and for an agent it stays new.
    assert_eq!(serde_json::from_str::<Value>(&anna.ok(&["mine", "--fresh", "--json"])).unwrap()["followed"][0]["new"][2], "no longer blocked");
    let agent = world.joins(&anna, "carla", "codex");
    agent.ok(&["follow", "2"]);
    assert!(anna.ok(&["mine"]).contains(news));
    let out = anna.ok(&["mine"]);
    assert!(!out.contains("(new"), "{out}");
    assert!(anna.ok(&["mine", "--since", "1h"]).contains("(new: "));
    // A view that is gone is said, and the rest is still there.
    fs::write(&config, settings).unwrap();
    let out = anna.ok(&["mine"]);
    assert!(out.contains("view open: cannot be shown: unknown view") && out.contains("PAY-2"), "{out}");
}

#[test]
fn cl_54_the_list_survives_a_move_and_a_lost_connection() {
    let (world, anna) = World::new("git");
    let file = r#"{"issues":[{"number":1,"title":"From elsewhere","state":"Todo"},{"number":2,"title":"Second","state":"Todo"}]}"#;
    fs::write(anna.folder.join("import.json"), file).unwrap();
    anna.ok(&["import", "import.json"]);
    anna.ok(&["follow", "2", "--list", "Later"]);
    assert!(anna.ok(&["mine"]).contains("you have filed\n  PAY-1 Todo  From elsewhere"), "{}", anna.ok(&["mine"]));
    let (remote, away) = (world.root.0.join("remote.git"), world.root.0.join("away.git"));
    fs::rename(&remote, &away).unwrap();
    assert!(anna.ok(&["mine"]).contains("you follow: Later\n  PAY-2"));
    anna.ok(&["follow", "1", "--list", "Later"]);
    anna.ok(&["follow", "1", "--stop"]);
    fs::rename(&away, &remote).unwrap();
    anna.ok(&["move", "main", "second", "--backend", "sqlite"]);
    assert!(anna.ok(&["mine"]).contains("you follow: Later\n  PAY-2 Todo  Second"));
}
