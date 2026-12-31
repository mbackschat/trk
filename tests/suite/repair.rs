//! Data that somebody broke without `trk`. IDs refer to `docs/specs/repair.md`.

use crate::cli::{Desk, World};
use crate::kit::git;
use serde_json::{Value, json};
use std::{fs, path::Path};

/// Changes a record of the shared tracker behind the back of `trk`. `None` as the result removes it.
pub(super) fn tamper(world: &World, path: &str, change: impl FnOnce(String) -> Option<String>) {
    let root = &world.root.0;
    if world.kind == "git" {
        let hand = root.join("by-hand");
        if !hand.exists() {
            git(root, &["clone", "--quiet", "--branch", "trk", "remote.git", "by-hand"]);
            git(&hand, &["config", "user.name", "Somebody"]);
            git(&hand, &["config", "user.email", "somebody@example.invalid"]);
        }
        git(&hand, &["pull", "--quiet"]);
        let name = path.strip_prefix("issues/").map_or(path.to_owned(), |number| format!("issues/{:04}/{number}", number.parse::<u64>().unwrap() / 100));
        let [markdown, json] = ["md", "json"].map(|kind| hand.join(format!("{name}.{kind}")));
        // Without the Markdown file, the other one stands for the whole record.
        let old = whole(&markdown, &json);
        for file in [&markdown, &json] {
            let _ = fs::remove_file(file);
        }
        if let Some(text) = change(old) {
            fs::write(&json, text).unwrap();
        }
        git(&hand, &["add", "--all"]);
        git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--all", "--message", "by hand"]);
        git(&hand, &["push", "--quiet"]);
        return;
    }
    let file = rusqlite::Connection::open(tracker_file(world)).unwrap();
    let old = file.query_row("SELECT record FROM records WHERE path = ?1", [path], |r| r.get(0)).unwrap();
    // As a change of its own, so that local copies notice it.
    file.execute("INSERT INTO commands (n, tag, id, summary) SELECT max(n) + 1, 'by-hand', 'by-hand-' || max(n), '' FROM commands", []).unwrap();
    file.execute("UPDATE records SET record = ?2, n = (SELECT max(n) FROM commands) WHERE path = ?1", (path, change(old))).unwrap();
}

fn whole(markdown: &Path, json: &Path) -> String {
    let rest = fs::read_to_string(json).unwrap_or("{}".into());
    match fs::read_to_string(markdown) {
        Ok(text) => trk::document::join(&text, serde_json::from_str(&rest).unwrap()).unwrap().to_string(),
        Err(_) => rest,
    }
}

pub(super) fn tracker_file(world: &World) -> std::path::PathBuf {
    fn find(folder: &Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in fs::read_dir(folder).unwrap().flatten().map(|e| e.path()) {
            if entry.is_dir() {
                find(&entry, found);
            } else if entry.extension().is_some_and(|e| e == "db") && !entry.to_string_lossy().contains("copy-") && !entry.to_string_lossy().contains("pending")
            {
                found.push(entry);
            }
        }
    }
    let mut found = Vec::new();
    find(&world.root.0.join(if ["server", "office"].contains(&world.kind) { "server" } else { "home/data" }), &mut found);
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

pub(super) fn field(name: &'static str, value: Value) -> impl Fn(String) -> Option<String> {
    move |text| {
        let mut record: Value = serde_json::from_str(&text).unwrap();
        record[name] = value.clone();
        Some(record.to_string())
    }
}

/// PAY-1 is claimed, PAY-2 waits for it, PAY-3 is free.
fn three(kind: &'static str) -> (World, Desk) {
    let (world, anna) = World::new(kind);
    anna.ok(&["new", "One", "--state", "todo"]);
    anna.ok(&["new", "Two", "--description", "Keep this text", "--state", "todo", "--blocked-by", "1"]);
    anna.ok(&["new", "Three", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    (world, anna)
}

/// Finds something, repairs it, and finds nothing afterwards.
fn repaired(anna: &Desk, parts: &[&str]) {
    anna.fails(1, &["doctor"], &[parts, &["trk doctor --repair"]].concat());
    let reply = anna.ok(&["doctor", "--repair"]);
    assert!(parts.iter().all(|p| reply.contains(p)), "{reply}");
    assert!(anna.ok(&["doctor"]).starts_with("no problems"), "{reply}");
}

#[test]
fn rp_13_cl_26_an_interrupted_create_cannot_replace_a_hidden_identity() {
    for damaged in [Some("unreadable"), None] {
        let (world, anna) = World::new("git");
        let create = ["new", "Refunds"];
        crate::retry::unread(&anna, &create);
        tamper(&world, "issues/1", |_| damaged.map(str::to_owned));
        assert!(anna.ok(&["new", "Unrelated work"]).starts_with("PAY-2 "));
        anna.fails(1, &create, &["trk doctor"]);
        anna.ok(&["doctor", "--repair"]);
        assert!(anna.ok(&create).starts_with("PAY-1 "));
        assert_eq!(anna.ok(&["ls", "--fresh", "--all"]).lines().count(), 2);
    }
}

#[test]
fn rp_13_cl_26_a_reset_counter_cannot_hide_a_lost_creation() {
    for bad in [json!("broken"), json!(42)] {
        let (world, anna) = World::new("git");
        let create = ["new", "Refunds"];
        crate::retry::unread(&anna, &create);
        tamper(&world, "issues/1", field("id", bad));
        tamper(&world, "tracker", field("next", json!(1)));
        anna.fails(1, &create, &["trk doctor"]);
        repaired(&anna, &["PAY-1"]);
        assert!(anna.ok(&create).starts_with("PAY-1 "));
        assert_eq!(anna.ok(&["ls", "--all", "--fresh"]).lines().count(), 1);
    }
}

#[test]
fn is_11_bu_11_an_invalid_parent_default_cannot_spread_to_a_child() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "Refunds", "--priority", "high"]);
    tamper(&world, "issues/1", field("priority", json!(5)));
    anna.fails(1, &["new", "API", "--parent", "1"], &["PAY-1", "priority", "trk doctor"]);
    assert!(anna.ok(&["new", "Draft", "--parent", "1", "--priority", "none"]).starts_with("PAY-2 Backlog  "));
    repaired(&anna, &["PAY-1", "priority"]);
    assert!(anna.ok(&["new", "API", "--parent", "1"]).starts_with("PAY-3 Backlog High"));
}

#[test]
fn cl_29_bu_12_status_counts_every_issue_or_names_the_unknown_state() {
    let (world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refunds", "--state", "todo"]);
    tamper(&world, "issues/1", field("state", json!("doing")));
    for args in [&["status", "--fresh"][..], &["status", "--fresh", "--json"]] {
        anna.fails(1, args, &["PAY-1", "doing", "trk doctor"]);
    }
    repaired(&anna, &["PAY-1"]);
    let report: Value = serde_json::from_str(&anna.ok(&["status", "--json", "--fresh"])).unwrap();
    let count: u64 = report["states"].as_array().unwrap().iter().map(|s| s["count"].as_u64().unwrap()).sum();
    assert_eq!(count, 1);
    assert_eq!(report["total"], count);
}

#[test]
fn rp_13_bad_id_does_not_make_an_interrupted_create_look_new() {
    let (world, anna) = World::new("git");
    let create = ["new", "Refunds"];
    crate::retry::unread(&anna, &create);
    tamper(&world, "issues/1", field("id", json!("broken")));
    anna.fails(1, &create, &["trk doctor"]);
    repaired(&anna, &["PAY-1"]);
    assert!(anna.ok(&create).starts_with("PAY-1 "));
    assert_eq!(anna.ok(&["ls", "--fresh", "--all"]).lines().count(), 1);
}

#[test]
fn rp_13_a_missing_number_cannot_confirm_a_create_at_zero() {
    let (world, anna) = World::new("git");
    let create = ["new", "Refunds"];
    crate::retry::unread(&anna, &create);
    tamper(&world, "issues/1", |old| {
        let mut record: Value = serde_json::from_str(&old).unwrap();
        record.as_object_mut().unwrap().remove("number");
        Some(record.to_string())
    });
    anna.fails(1, &create, &["trk doctor"]);
    repaired(&anna, &["PAY-1"]);
    assert!(anna.ok(&create).starts_with("PAY-1 "));
    assert_eq!(anna.ok(&["ls", "--fresh", "--all"]).lines().count(), 1);
}

#[test]
fn rp_13_a_duplicate_can_hide_the_identity_of_the_first_creation() {
    let (world, anna) = World::new("git");
    let create = ["new", "Refunds"];
    crate::retry::unread(&anna, &create);
    anna.ok(&["new", "Receipts"]);
    let id: Value = serde_json::from_str(&anna.ok(&["show", "2", "--json", "id"])).unwrap();
    tamper(&world, "issues/1", field("id", id["id"].clone()));
    anna.fails(1, &create, &["trk doctor"]);
    assert_eq!(anna.ok(&["ls", "--fresh", "--all"]).lines().count(), 2);
}

#[test]
fn rp_13_two_records_cannot_silently_share_an_id() {
    let (world, anna) = World::new("git");
    let create = ["new", "Refunds"];
    crate::retry::unread(&anna, &create);
    let id: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "id"])).unwrap();
    anna.ok(&["new", "Receipts"]);
    tamper(&world, "issues/2", field("id", id["id"].clone()));
    anna.fails(1, &create, &["trk doctor"]);
    anna.fails(1, &["doctor"], &["PAY-1", "PAY-2", "same ID"]);
    let reply = anna.ok(&["doctor", "--repair"]);
    assert!(reply.contains("left for a person") && reply.contains("PAY-1 and PAY-2 have the same ID"), "{reply}");
    anna.fails(1, &["doctor"], &["PAY-1", "PAY-2", "same ID"]);
}

#[test]
fn cl_29_rp_10_bu_12_duplicate_state_and_milestone_keys_cannot_double_count_work() {
    for bucket in ["states", "milestones"] {
        let (world, anna) = World::new("sqlite");
        anna.ok(&["milestone", "Release"]);
        anna.ok(&["new", "Refund", "--state", "todo", "--milestone", "1"]);
        tamper(&world, "tracker", |raw| {
            let mut tracker: Value = serde_json::from_str(&raw).unwrap();
            let rows = tracker[bucket].as_array_mut().unwrap();
            let mut row = rows.iter().find(|row| row["key"] == "todo" || row["number"] == 1).unwrap().clone();
            row[if bucket == "states" { "name" } else { "title" }] = json!("Repeated");
            rows.push(row);
            Some(tracker.to_string())
        });
        let file = rusqlite::Connection::open(tracker_file(&world)).unwrap();
        let data = || file.query_row("SELECT record FROM records WHERE path='tracker'", [], |r| r.get::<_, String>(0)).unwrap();
        let before = data();
        for args in [&["status", "--fresh"][..], &["status", "--json"], &["doctor", "--repair"]] {
            let (code, report) = anna.run(args);
            assert!(code == 1 && report.contains("duplicate") && report.len() <= 192, "{args:?} {code} {report}");
        }
        assert_eq!(before, data());
    }
}

#[test]
fn cl_29_status_uses_configured_names_and_a_second_clone_sees_one_snapshot() {
    for kind in ["git", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Refund", "--state", "todo"]);
        ben.ok(&["status"]);
        tamper(&world, "tracker", |raw| {
            let mut tracker: Value = serde_json::from_str(&raw).unwrap();
            let state = tracker["states"].as_array_mut().unwrap().iter_mut().find(|row| row["key"] == "todo").unwrap();
            state["name"] = json!("Planned");
            Some(tracker.to_string())
        });
        let result = ben.ok(&["status", "--fresh"]);
        assert!(result.contains("Planned 1") && result.contains("1 ready") && !result.contains("Todo "), "{result}");
        let report: Value = serde_json::from_str(&ben.ok(&["status", "--json"])).unwrap();
        assert!(report["states"].as_array().unwrap().iter().any(|row| row["key"] == "todo" && row["name"] == "Planned" && row["count"] == 1));
    }
}

#[test]
fn rp_01_a_new_issue_never_replaces_another() {
    let (world, anna) = three("sqlite");
    tamper(&world, "tracker", field("next", json!(2)));
    assert!(anna.ok(&["new", "Four"]).starts_with("PAY-4 "));
    assert!(anna.ok(&["show", "2"]).contains("Keep this text"));
}

#[test]
fn rp_02_an_unreadable_issue_is_named_and_its_last_version_restored() {
    let (world, anna) = three("git");
    tamper(&world, "issues/2", |text| Some(format!("<<<<<<< HEAD\n{text}")));
    anna.fails(1, &["ls", "--fresh"], &["trk doctor"]);
    anna.fails(1, &["next"], &["trk doctor"]);
    anna.fails(1, &["new", "Four", "--blocked-by", "2"], &["trk doctor"]);
    // This one has nothing to do with it.
    anna.ok(&["new", "Four"]);
    repaired(&anna, &["PAY-2"]);
    let two = anna.ok(&["show", "2"]);
    assert!(two.contains("Two") && two.contains("Keep this text") && two.contains("trk doctor"), "{two}");
    // Another clone sees the repaired tracker too.
    let ben = world.joins(&anna, "ben", "");
    assert!(ben.ok(&["ls"]).contains("PAY-2 Todo  Two"));
}

/// Without older versions, the text itself is all there is.
#[test]
fn rp_02_unreadable_text_is_kept_if_there_is_no_earlier_version() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = three(kind);
        tamper(&world, "issues/2", |_| Some("{\"title\": \"Two, half wri".into()));
        repaired(&anna, &["PAY-2"]);
        let two = anna.ok(&["show", "2"]);
        assert!(two.contains("Needs Attention") && two.contains("Two, half wri"), "{two}");
    }
}

#[test]
fn rp_03_only_the_broken_field_is_replaced() {
    for kind in ["git", "sqlite"] {
        let (world, anna) = three(kind);
        tamper(&world, "issues/2", field("priority", json!("high")));
        anna.fails(1, &["next", "3"], &["PAY-2", "trk doctor"]);
        repaired(&anna, &["PAY-2", "priority"]);
        let two = anna.ok(&["show", "2"]);
        assert!(two.contains("Keep this text") && two.contains("PAY-1"), "{two}");
        assert!(kind == "git" || two.contains("\"high\""), "what was removed can be read: {two}");
    }
}

#[test]
fn rp_04_contradictions_are_resolved() {
    let (world, anna) = three("sqlite");
    tamper(&world, "tracker", field("next", json!(2)));
    tamper(&world, "issues/1", field("state", json!("todo")));
    tamper(&world, "issues/2", field("blocked_by", json!([1, 77])));
    tamper(&world, "issues/3", field("state", json!("doing")));
    tamper(&world, "issues/3", field("milestone", json!(4)));
    // RP-15. An older allocator and the loss of PAY-77 look exactly like this manually added dependency.
    let before = current_records(&world);
    for command in [&["doctor"][..], &["doctor", "--repair"]] {
        anna.fails(1, command, &["PAY-77", "restore"]);
        assert_eq!(current_records(&world), before);
    }
    tamper(&world, "issues/2", field("blocked_by", json!([1, 2])));
    repaired(&anna, &["M4", "PAY-1", "PAY-2", "PAY-3", "doing", "Needs Attention"]);
    assert_eq!(serde_json::from_str::<Value>(&anna.ok(&["show", "2", "--json", "blocked_by"])).unwrap()["blocked_by"], json!([1]));
    let list = anna.ok(&["ls"]);
    assert!(list.contains("PAY-1 In Progress anna"), "nobody loses work: {list}");
    anna.ok(&["finish", "1", "done"]);
}

/// The settings hold labels and members, so they come back from an earlier version or not at all.
#[test]
fn rp_02_unreadable_settings_come_back() {
    let (world, anna) = three("git");
    anna.ok(&["label", "Backend"]);
    tamper(&world, "tracker", |_| Some("{".into()));
    anna.fails(1, &["ls", "--fresh"], &["trk doctor"]);
    repaired(&anna, &["settings"]);
    assert!(anna.ok(&["label"]).contains("Backend"));
    assert!(anna.ok(&["new", "Four"]).starts_with("PAY-4 "));
}

#[test]
fn rp_05_st_11_restoring_the_records_cannot_authorize_an_old_release() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Refund", "--state", "todo"]);
        anna.ok(&["next"]);
        let release = ["release", "1"];
        crate::retry::unread(&anna, &release);
        assert!(ben.ok(&["next"]).contains("In Progress ben"));
        let file = tracker_file(&world);
        for end in ["", "-wal", "-shm"] {
            let _ = fs::remove_file(format!("{}{end}", file.display()));
        }
        ben.ok(&["doctor", "--restore"]);
        let (code, message) = anna.run(&release);
        let current = ben.ok(&["show", "1", "--fresh"]);
        assert!(current.contains("In Progress ben"), "{current}: {message}");
        assert_eq!(code, 1, "{message}");
        assert!(message.contains("history") && message.contains("trk show PAY-1") && message.len() <= 240, "{message}");
        ben.ok(&["finish", "1", "Verified"]);
    }
}

#[test]
fn rp_05_a_deleted_tracker_comes_back_from_a_clone() {
    for kind in ["git", "sqlite", "server"] {
        let (world, anna) = three(kind);
        anna.fails(1, &["doctor", "--restore"], &["nothing to restore"]);
        match kind {
            "git" => drop(git(&world.root.0.join("remote.git"), &["update-ref", "-d", "refs/heads/trk"])),
            _ => {
                let file = tracker_file(&world);
                for end in ["", "-wal", "-shm"] {
                    let _ = fs::remove_file(format!("{}{end}", file.display()));
                }
            }
        }
        anna.fails(1, &["new", "Four"], &["trk doctor"]);
        // Wrong settings look the same, so a person decides.
        anna.fails(1, &["doctor", "--repair"], &["3 issues", "person", "trk doctor --restore"]);
        assert!(anna.ok(&["doctor", "--restore"]).contains("3 issues"));
        assert!(anna.ok(&["doctor"]).starts_with("no problems"));
        assert!(anna.ok(&["new", "Four"]).starts_with("PAY-4 "));
        anna.ok(&["finish", "1", "done"]);
    }
}

#[test]
fn rp_05_a_clone_without_a_copy_cannot_restore() {
    let (world, anna) = three("git");
    git(&world.root.0.join("remote.git"), &["update-ref", "-d", "refs/heads/trk"]);
    let ben = world.joins(&anna, "ben", "");
    ben.fails(1, &["doctor", "--restore"], &["another clone"]);
}

/// A loop has no safe repair: only a person knows which of the two comes first.
#[test]
fn rp_04_a_loop_is_left_to_a_person() {
    let (world, anna) = three("sqlite");
    tamper(&world, "issues/3", field("blocked_by", json!([2])));
    tamper(&world, "issues/2", field("blocked_by", json!([3])));
    anna.fails(1, &["doctor"], &["PAY-2", "PAY-3", "--not-blocked-by"]);
}

#[test]
fn is_05_rp_04_overlapping_cycles_leave_the_choice_of_blocker_to_a_person() {
    let (world, desk) = World::new("sqlite");
    for title in ["A", "B", "C", "D"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    for (n, to) in [(1, json!([3])), (2, json!([3, 4])), (3, json!([2])), (4, json!([1]))] {
        tamper(&world, &format!("issues/{n}"), field("blocked_by", to));
    }
    let before = desk.ok(&["ls", "--fresh", "--all", "--json", "number,blocked_by"]);
    desk.fails(1, &["doctor"], &["PAY-1", "--not-blocked-by"]);
    assert_eq!(before, desk.ok(&["ls", "--fresh", "--all", "--json", "number,blocked_by"]));
}

/// The numbers in the comments are those of the review of 2026-12-27 that found these.
#[test]
fn rp_04_the_same_damage_can_be_repaired_twice() {
    // Finding 1: the comment was there already, so nothing was stored although the reply said so.
    for kind in ["git", "sqlite"] {
        let (world, anna) = three(kind);
        for _ in 0..2 {
            tamper(&world, "issues/2", |_| Some("{".into()));
            repaired(&anna, &["PAY-2"]);
        }
        tamper(&world, "issues/3", field("priority", json!("high")));
        repaired(&anna, &["PAY-3"]);
        tamper(&world, "issues/3", field("priority", json!("high")));
        repaired(&anna, &["PAY-3"]);
    }
}

pub(super) fn current_records(world: &World) -> (String, Value) {
    if world.kind == "git" {
        let remote = world.root.0.join("remote.git");
        let head = git(&remote, &["rev-parse", "refs/heads/trk"]);
        let settings = git(&remote, &["show", "refs/heads/trk:tracker.json"]);
        return (head, serde_json::from_str(&settings).unwrap());
    }
    let file = rusqlite::Connection::open(tracker_file(world)).unwrap();
    let revision: i64 = file.query_row("SELECT max(n) FROM commands", [], |r| r.get(0)).unwrap();
    let settings: String = file.query_row("SELECT record FROM records WHERE path = 'tracker'", [], |r| r.get(0)).unwrap();
    (revision.to_string(), serde_json::from_str(&settings).unwrap())
}

#[test]
fn ew_09_rp_07_all_writes_and_maintenance_respect_a_new_format() {
    for kind in ["git", "server", "sqlite"] {
        let (world, desk) = World::new(kind);
        desk.ok(&["new", "One", "--state", "todo"]);
        tamper(&world, "tracker", field("format", json!(99)));
        let before = current_records(&world);
        for command in [
            &["set", "1", "--title", "Changed"][..],
            &["show", "1", "--fresh", "--versions"],
            &["next", "1"],
            &["doctor"],
            &["doctor", "--repair"],
            &["compact"],
            &["move", "main", "other", "--backend", "sqlite", "--path", "other.db"],
        ] {
            desk.fails(1, command, &["another version of trk", "brew upgrade trk", "install.sh | sh"]);
            assert_eq!(current_records(&world), before, "{kind}: {command:?}");
        }
    }
}

#[test]
fn ew_09_rp_07_old_clients_cannot_compact_or_restore_an_incompatible_copy() {
    let (world, desk) = World::new("git");
    desk.ok(&["new", "One"]);
    tamper(&world, "tracker", field("format", json!(99)));
    let before = current_records(&world);
    desk.fails(1, &["compact"], &["another version of trk"]);
    assert_eq!(current_records(&world), before);
    desk.fails(1, &["ls", "--fresh"], &["another version of trk"]);
    let remote = world.root.0.join("remote.git");
    git(&remote, &["update-ref", "-d", "refs/heads/trk"]);
    desk.fails(1, &["doctor", "--restore"], &["another version of trk"]);
    assert!(git(&remote, &["branch", "--list", "trk"]).trim().is_empty());
}

#[test]
fn ew_09_a_stale_move_cannot_close_a_newer_format() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "One", "--state", "todo"]);
    tamper(&world, "tracker", field("format", json!(99)));
    let before = current_records(&world);
    desk.fails(1, &["move", "main", "other", "--backend", "sqlite", "--path", "other.db"], &["another version of trk"]);
    assert_eq!(before, current_records(&world));
}

#[test]
fn ew_07_ew_09_st_13_compatible_nested_values_survive_an_unrelated_edit() {
    for kind in ["git", "sqlite", "server"] {
        let (world, desk) = World::new(kind);
        previous_settings(&world);
        desk.ok(&["milestone", "Pay"]);
        desk.ok(&["new", "Refund", "--criterion", "A", "--criterion", "B", "--link", "https://example.invalid/a", "--state", "todo", "--milestone", "1"]);
        desk.ok(&["next"]);
        desk.ok(&["note", "1", "--plan", "Reproduce"]);
        desk.ok(&["comment", "1", "Instructions"]);
        let marker = json!({"tags":["x",17],"saved":true});
        let places = ["/criteria/0", "/links/0", "/comments/0", "/history/0", "/runs/0", "/progress", "/progress/plan/0"];
        let inject = |text: String, paths: &[&str]| {
            let mut record: Value = serde_json::from_str(&text).unwrap();
            for path in paths {
                record.pointer_mut(path).expect(path)["extension"] = marker.clone();
            }
            Some(record.to_string())
        };
        tamper(&world, "tracker", |s| inject(s, &["/milestones/0", "/states/0"]));
        tamper(&world, "issues/1", |s| inject(s, &places));
        desk.ok(&["milestone", "1", "--title", "Pay now"]);
        desk.ok(&["set", "1", "--title", "Reimburse"]);
        let (_, tracker) = current_records(&world);
        assert_eq!(tracker["format"], 2);
        for path in ["/milestones/0", "/states/0"] {
            assert_eq!(tracker.pointer(path).unwrap()["extension"], marker, "{kind} {path}");
        }
        let stored: Value = if kind == "git" {
            let hand = world.root.0.join("by-hand");
            git(&hand, &["pull", "--quiet"]);
            serde_json::from_str(&whole(&hand.join("issues/0000/1.md"), &hand.join("issues/0000/1.json"))).unwrap()
        } else {
            let file = rusqlite::Connection::open(tracker_file(&world)).unwrap();
            let text: String = file.query_row("SELECT record FROM records WHERE path = 'issues/1'", [], |r| r.get(0)).unwrap();
            serde_json::from_str(&text).unwrap()
        };
        for path in places {
            assert_eq!(stored.pointer(path).unwrap()["extension"], marker, "{kind} {path}");
        }
        let desk = desk.person();
        desk.ok(&["set", "1", "--criteria", "B\nA", "--link", "https://example.invalid/a"]);
        let edited: Value = serde_json::from_str(&desk.ok(&["show", "1", "--json", "criteria,links"])).unwrap();
        assert_eq!(edited["criteria"][1]["text"], "A");
        assert_eq!(edited["criteria"][1]["extension"], marker, "{kind}");
        assert_eq!(edited["links"].as_array().unwrap().len(), 1, "{kind}");
    }
}

#[test]
fn ew_09_an_incompatible_client_preserves_an_interrupted_claim_and_notes() {
    for kind in ["git", "sqlite", "server"] {
        let (world, desk) = World::new(kind);
        desk.ok(&["new", "One", "--state", "todo"]);
        crate::retry::unread(&desk, &["next", "1"]);
        desk.ok(&["note", "1", "Before the upgrade"]);
        let copies = desk.home.join("data/trk/copies");
        let folder = fs::read_dir(copies).unwrap().next().unwrap().unwrap().path();
        let marker = fs::read_dir(folder.join("attempts")).unwrap().next().unwrap().unwrap().path();
        let original = fs::read(&marker).unwrap();
        let notes = || {
            let pending = trk::tracker::Pending::open(&folder).unwrap();
            let run = pending.runs().unwrap().pop().unwrap();
            pending.of(&run).unwrap()
        };
        let version = current_records(&world).1["format"].clone();
        let saved = notes();
        tamper(&world, "tracker", field("format", json!(99)));
        let before = current_records(&world);
        desk.fails(1, &["next", "1"], &["another version of trk"]);
        assert_eq!(current_records(&world), before);
        assert_eq!(fs::read(&marker).unwrap(), original);
        assert_eq!(notes(), saved);
        tamper(&world, "tracker", field("format", version.clone()));
        assert!(desk.ok(&["next", "1"]).contains("PAY-1"));
        assert!(!marker.exists());
        let shown = desk.ok(&["show", "1", "--notes", "--fresh"]);
        assert_eq!(shown.matches("Before the upgrade").count(), 1, "{shown}");
        desk.ok(&["finish", "1", "Submitted once"]);
        let other = world.joins(&desk, "ben", "");
        let result = other.ok(&["show", "1", "--fresh", "--json", "progress,comments,runs"]);
        assert_eq!(result.matches("Before the upgrade").count(), 1, "{result}");
        assert_eq!(result.matches("Submitted once").count(), 1, "{result}");
        assert_eq!(current_records(&world).1["format"], version);
    }
}

#[test]
fn ew_09_st_13_an_unknown_pending_note_cannot_be_discarded_by_a_later_one() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "One", "--state", "todo"]);
    desk.ok(&["next"]);
    desk.ok(&["note", "1", "First"]);
    let folder = fs::read_dir(desk.home.join("data/trk/copies")).unwrap().next().unwrap().unwrap().path();
    let mut pending = trk::tracker::Pending::open(&folder).unwrap();
    let run = pending.runs().unwrap().pop().unwrap();
    pending.add(&run, &json!({"issue":1,"future":"Evidence"})).unwrap();
    pending.add(&run, &json!({"issue":1,"text":"Last"})).unwrap();
    let before = pending.of(&run).unwrap();
    desk.fails(1, &["finish", "1", "Tested"], &["pending note"]);
    assert_eq!(pending.of(&run).unwrap(), before);
}

#[test]
fn ew_07_ew_08_ew_09_tr_08_bu_18_upgrade_preview_is_one_read_at_a_named_revision() {
    for kind in ["git", "server", "sqlite"] {
        let (world, desk) = World::new(kind);
        previous_settings(&world);
        desk.ok(&["milestone", "Pay"]);
        desk.ok(&["label", "postponed", "cli:main"]);
        desk.ok(&[
            "new",
            "Sensitive body",
            "--description",
            "Private text",
            "--criterion",
            "Print",
            "--label",
            "cli:main",
            "--state",
            "todo",
            "--milestone",
            "1",
        ]);
        desk.ok(&["new", "Other", "--label", "postponed", "--priority", "none"]);
        desk.ok(&["set", "2", "--state", "done"]);
        let before = current_records(&world);
        let short = desk.ok(&["upgrade"]);
        assert!(short.contains("PAY") && short.contains("format 2") && short.contains("2 issues") && short.contains("next PAY-3"), "{kind}: {short}");
        assert!(!short.contains("Private") && !short.contains("Sensitive") && short.len() <= 320, "{kind}: {short}");
        let bytes = desk.ok(&["upgrade", "--json"]);
        let p: Value = serde_json::from_str(&bytes).unwrap();
        assert_eq!(p["issues"], 2);
        assert_eq!(p["next"], 3);
        assert_eq!(p["labels"], 2);
        assert_eq!(p["milestones"], 1);
        assert_eq!(p["closed"], 1);
        assert_eq!(p["blocked"], 0);
        assert!(p["revision"].is_string() && p["digest"].as_str().unwrap().len() == 64 && bytes.len() <= 560, "{bytes}");
        assert_eq!(desk.ok(&["upgrade", "--json"]), bytes);
        assert_eq!(current_records(&world), before);
        desk.ok(&["next", "1"]);
        desk.ok(&["note", "1", "Private note"]);
        let claimed = current_records(&world);
        let status = desk.ok(&["upgrade", "--details"]);
        assert!(status.contains("PAY-1") && status.contains("claim") && status.contains("pending") && !status.contains("Private"), "{status}");
        assert_eq!(current_records(&world), claimed, "preview shared a waiting note");
        assert!(desk.ok(&["show", "1", "--notes"]).contains("Private note"));
        desk.ok(&["finish", "1", "Tested", "--met", "1"]);
        let after: Value = serde_json::from_str(&desk.ok(&["upgrade", "--json"])).unwrap();
        assert_ne!(after["digest"], p["digest"]);
        assert_eq!(after["blocked"], 0, "{after}");
    }
}

#[test]
fn ew_09_tr_08_bu_18_upgrade_preview_reports_local_recovery_without_acknowledging_it() {
    let (_world, desk) = World::new("sqlite");
    let new = ["new", "Private task"];
    crate::retry::unread(&desk, &new);
    let status = desk.ok(&["upgrade"]);
    assert!(status.contains("interrupted") && !status.contains("Private task") && status.len() <= 320, "{status}");
    assert!(desk.ok(&new).starts_with("PAY-1 "));
    assert_eq!(desk.ok(&["ls", "--all"]).lines().count(), 1);
    let report: Value = serde_json::from_str(&desk.ok(&["upgrade", "--json"])).unwrap();
    assert_eq!(report["blocked"], 0, "{report}");
}

#[test]
fn is_13_cl_34_bu_19_existing_duplicate_points_cannot_transfer_evidence() {
    let (world, desk) = World::new("sqlite");
    let anna = desk.person();
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "First", "--criterion", "Keep"]);
    anna.ok(&["next"]);
    tamper(&world, "issues/1", |text| {
        let mut i: Value = serde_json::from_str(&text).unwrap();
        i["criteria"] = json!([{"text":"First","done":true},{"text":" First  ","done":true},{"text":"Keep","done":true}]);
        Some(i.to_string())
    });
    let _ = anna.ok(&["show", "1", "--fresh", "--json", "criteria"]);
    let _ = ben.ok(&["show", "1", "--json", "criteria"]);
    anna.ok(&["set", "1", "--title", "New"]);
    for cmd in [
        &["set", "1", "--not-criterion", "1"][..],
        &["set", "1", "--not-met", "2"],
        &["note", "1", "--met", "1"],
        &["finish", "1", "Unchecked"],
        &["finish", "1", "Unchecked", "--met", "1"],
    ] {
        let (code, msg) = anna.run(cmd);
        assert!(code == 1 && msg.contains("1 and 2") && msg.contains("--criteria") && msg.len() <= 192, "{cmd:?} {code} {msg}");
    }
    let unchanged: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "title,state,criteria"])).unwrap();
    assert_eq!(unchanged["criteria"].as_array().unwrap().len(), 3);
    assert_eq!(unchanged["title"], "New");
    assert_eq!(unchanged["state"], "In Progress");
    anna.ok(&["set", "1", "--criteria", "Keep\nFirst\nAnother"]);
    ben.fails(1, &["set", "1", "--met", "1"], &["order", "First"]);
    let corrected = anna.ok(&["show", "1"]);
    assert!(corrected.contains("[x]1 Keep  [ ]2 First  [ ]3 Another"), "{corrected}");
    anna.ok(&["finish", "1", "Verified", "--met", "2,3"]);
}

#[test]
fn is_13_a_waiting_mark_cannot_check_two_points_after_an_older_edit() {
    let (world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "Print"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "Evidence", "--met", "1"]);
    tamper(&world, "issues/1", |text| {
        let mut i: Value = serde_json::from_str(&text).unwrap();
        i["criteria"] = json!([{"text":"Print"},{"text":"Print"}]);
        Some(i.to_string())
    });
    anna.ok(&["show", "1", "--fresh"]);
    anna.ok(&["comment", "1", "Share now"]);
    let content = anna.ok(&["show", "1", "--comments", "--notes", "--fresh"]);
    assert!(content.contains("[ ]1 Print  [ ]2 Print") && content.contains("Evidence") && content.contains("met: Print"), "{content}");
}

/// Model a project created by the previous release, which recorded only the next number.
pub(super) fn previous_settings(world: &World) {
    tamper(world, "tracker", |text| {
        let mut settings: Value = serde_json::from_str(&text).unwrap();
        settings["format"] = json!(2);
        settings.as_object_mut().unwrap().remove("policy");
        Some(settings.to_string())
    });
}

#[test]
fn tr_10_rp_15_bu_20_an_unexplained_legacy_gap_stays_readable_but_cannot_be_filled_blindly() {
    let (world, desk) = World::new("sqlite");
    previous_settings(&world);
    let load = |n| {
        let file = json!({"issues":[{"number":n,"title":"Imported","state":"todo"}]});
        fs::write(desk.folder.join("input.json"), file.to_string()).unwrap();
        desk.run(&["import", "input.json"])
    };
    assert_eq!(load(9).0, 0);
    assert!(desk.ok(&["show", "9", "--fresh"]).contains("Imported"));
    let before = current_records(&world);
    assert_eq!(before.1["format"], 2);
    let (code, why) = load(1);
    assert!(code == 1 && why.contains("PAY-1") && why.contains("doctor") && why.len() <= 192, "{code} {why}");
    assert_eq!(current_records(&world), before);
    assert!(desk.ok(&["new", "Ten"]).starts_with("PAY-10 "));
    assert_eq!(current_records(&world).1["format"], 2);
}

#[test]
fn tr_10_rp_15_bu_20_a_high_import_preserves_real_gaps_and_finds_a_missing_high_number() {
    let (world, desk) = World::new("sqlite");
    let file = json!({"issues":[{"number":999_999_999,"title":"Imported","state":"todo"}]});
    fs::write(desk.folder.join("input.json"), file.to_string()).unwrap();
    let issued = desk.ok(&["import", "input.json"]);
    assert!(issued.len() <= 128 && issued.contains("imported"), "{issued}");
    let status = desk.ok(&["upgrade", "--json"]);
    let checked: Value = serde_json::from_str(&status).unwrap();
    assert!(status.len() <= 560 && checked["blocked"] == 0 && checked["next"] == 1_000_000_000, "{status}");
    assert!(desk.ok(&["doctor"]).starts_with("no problems"));
    let new = desk.ok(&["new", "Next"]);
    assert!(new.starts_with("PAY-1000000000 ") && new.len() <= 80, "{new}");
    tamper(&world, "issues/999999999", |_| None);
    let status = desk.ok(&["upgrade"]);
    assert!(status.len() <= 320 && status.contains("PAY-999999999") && status.contains("doctor"), "{status}");
    let before = current_records(&world);
    let (code, why) = desk.run(&["import", "input.json"]);
    assert!(code == 1 && why.contains("PAY-999999999") && why.contains("doctor") && why.len() <= 192, "{code} {why}");
    assert_eq!(current_records(&world), before);
}

#[test]
fn ew_07_tr_08_an_unexplained_gap_may_be_a_sparse_import_or_a_lost_issue() {
    for first in [false, true] {
        let (world, desk) = World::new("sqlite");
        previous_settings(&world);
        if first {
            desk.ok(&["new", "Lost"]);
        }
        let file = json!({"issues":[{"number":9,"title":"Imported","state":"todo"}]});
        fs::write(desk.folder.join("nine.json"), file.to_string()).unwrap();
        desk.ok(&["import", "nine.json"]);
        if first {
            tamper(&world, "issues/1", |_| None);
        }
        let before = current_records(&world);
        let status = desk.ok(&["upgrade", "--details"]);
        assert!(
            status.contains("1 issue (") && status.contains("PAY-1 ") && status.contains("import") && status.contains("missing") && status.contains("doctor"),
            "{first} {status}"
        );
        assert_eq!(current_records(&world), before);
        assert!(desk.ok(&["show", "9", "--fresh"]).contains("Imported"));
    }
}

#[test]
fn ew_09_tr_08_is_13_upgrade_reports_problems_without_repairing_or_leaking_text() {
    let (world, anna) = World::new("sqlite");
    anna.ok(&["new", "Private text", "--state", "todo"]);
    anna.ok(&["new", "Different"]);
    tamper(&world, "issues/1", |text| {
        let mut i: Value = serde_json::from_str(&text).unwrap();
        i["criteria"] = json!([{"text":"Private text"},{"text":"Private text"}]);
        Some(i.to_string())
    });
    let checked = current_records(&world);
    let status = anna.ok(&["upgrade", "--json", "--details"]);
    let report: Value = serde_json::from_str(&status).unwrap();
    assert!(
        report["blocked"].as_u64().unwrap() >= 1 && status.contains("PAY-1") && status.contains("criterion") && !status.contains("Private text"),
        "{status}"
    );
    assert_eq!(current_records(&world), checked);
    tamper(&world, "tracker", field("next", json!(5)));
    let damaged = current_records(&world);
    let status = anna.ok(&["upgrade", "--details"]);
    assert!(status.contains("doctor"), "{status}");
    assert_eq!(current_records(&world), damaged);
}

#[test]
fn cl_03_rp_14_a_reused_run_id_cannot_identify_two_issues() {
    let (world, anna) = World::new("sqlite");
    for title in ["a", "b"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["next", "1", "--run", "original"]);
    anna.ok(&["release", "1"]);
    anna.ok(&["set", "1", "--state", "done"]);
    anna.ok(&["next", "2", "--run", "new"]);
    tamper(&world, "issues/2", |text| {
        let mut i: Value = serde_json::from_str(&text).unwrap();
        i["runs"][0]["id"] = json!("original");
        Some(i.to_string())
    });
    let before = current_records(&world);
    anna.fails(1, &["doctor"], &["PAY-1", "PAY-2", "same run"]);
    let refusal = anna.ok(&["doctor", "--repair"]);
    assert!(refusal.contains("same run") && refusal.contains("left for a person"), "{refusal}");
    anna.fails(1, &["next", "--run", "original"], &["more than once", "doctor"]);
    assert_eq!(current_records(&world), before);
}

#[test]
fn ew_09_tr_07_st_13_import_refuses_unknown_nested_data_at_every_depth() {
    for (field, entry) in [
        ("criteria", json!([{"text":"Proof","future":1}])),
        ("links", json!([{"kind":"other","url":"https://example.invalid","future":1}])),
        ("progress", json!({"plan":[{"text":"Proof","future":true}]})),
        ("progress", json!({"future":{"code":"X"}})),
        ("progress", json!({"future":null})),
        ("criteria", json!([{"text":"Proof","future":[]} ])),
        ("comments", json!([{"text":"Proof","by":"a","at":"2024-01-01T00:00:00Z","future":false}])),
    ] {
        let file = json!({"issues":[{"number":1,"title":"Pay","state":"todo", (field):entry}]});
        let reason = trk::rules::read_import(&file.to_string()).unwrap_err();
        assert!(reason.contains("future") && reason.contains(field), "{field}: {reason}");
    }
    let file = json!({"milestones":[{"number":1,"title":"One","future":42}]});
    assert!(trk::rules::read_import(&file.to_string()).unwrap_err().contains("future"));
}

#[test]
fn ew_09_rp_07_repair_must_not_search_past_a_version_boundary() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "Preserve"]);
    tamper(&world, "tracker", field("format", json!(99)));
    tamper(&world, "tracker", |_| Some("unreadable newer settings".into()));
    let remote = world.root.0.join("remote.git");
    let before = git(&remote, &["rev-parse", "refs/heads/trk"]);
    anna.fails(1, &["doctor", "--repair"], &["another version of trk"]);
    assert_eq!(git(&remote, &["rev-parse", "refs/heads/trk"]), before);
}

#[test]
fn ew_09_rp_07_an_unsupported_version_cannot_be_registered_or_repaired_from_an_older_one() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "Keep"]);
    let ben = world.joins(&anna, "ben", "");
    fs::remove_file(ben.folder.join(".trk/config.toml")).unwrap();
    tamper(&world, "tracker", field("format", json!(99)));
    ben.fails(1, &["init", "--key", "PAY", "--existing"], &["another version of trk"]);
    ben.fails(1, &["ls"], &["no tracker here"]);
    tamper(&world, "tracker", field("format", json!("99")));
    let original = current_records(&world);
    anna.fails(1, &["doctor", "--repair"], &["another version of trk"]);
    assert_eq!(current_records(&world), original);
}

#[test]
fn ew_09_rp_07_a_racing_upgrade_stops_the_next_compaction_candidate() {
    use crate::kit::Team;
    use trk::storage::{Change, Error, Outcome};
    let team = Team::empty("git");
    let here = team.open(0);
    let other = team.open(1);
    let settings = json!(trk::rules::Tracker::new("PAY"));
    let first = here.create(&[Change::put("tracker", settings.clone())], &crate::kit::command("start")).unwrap();
    let mut renamed = settings;
    renamed["members"] = json!(["anna"]);
    let Outcome::Accepted(second) = here.commit(&first, &[Change::put("tracker", renamed)], &crate::kit::command("change")).unwrap() else { panic!("setup") };
    assert_eq!(other.sync(None).unwrap().revision, second);
    let checked = std::cell::Cell::new(0);
    let expected = std::cell::RefCell::new(None);
    let result = here.compact_checked(&|record| {
        checked.set(checked.get() + 1);
        if checked.get() == 1 {
            let mut newer = record.clone();
            newer["format"] = json!(99);
            let Outcome::Accepted(next) = other.commit(&second, &[Change::put("tracker", newer)], &crate::kit::command("upgrade")).unwrap() else {
                panic!("upgrade")
            };
            expected.replace(Some(next));
        }
        trk::rules::settings(record).map(|_| ()).map_err(Error::Denied)
    });
    assert!(matches!(result,Err(Error::Denied(ref reason)) if reason.contains("another version of trk")), "{result:?}");
    assert_eq!(checked.get(), 2);
    assert_eq!(Some(here.sync(None).unwrap().revision), expected.into_inner());
}

#[test]
fn ew_09_rp_07_a_direct_close_checks_the_exact_shared_revision() {
    let team = crate::kit::Team::empty("sqlite");
    let store = team.open(0);
    let mut newer = json!(trk::rules::Tracker::new("PAY"));
    newer["format"] = json!(99);
    store.create(&[trk::storage::Change::put("tracker", newer)], &crate::kit::command("new format")).unwrap();
    let target: trk::rules::Moved = serde_json::from_value(json!({"name":"next","settings":{}})).unwrap();
    for moved in [Some(&target), None] {
        let outcome = trk::rules::close(&team.state(), moved).unwrap();
        assert!(matches!(outcome,trk::rules::Decision::Refuse(ref why) if why.to_string().contains("another version of trk")), "{outcome:?}");
    }
}

#[test]
fn rp_08_rp_14_an_unrelated_malformed_run_cannot_hide_a_different_claim() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "Closed", "--state", "done"]);
    desk.ok(&["new", "Claim", "--state", "todo"]);
    for bad in [json!("x"), json!(null), json!(17), json!(true)] {
        tamper(&world, "issues/1", field("runs", json!([bad])));
        let claimed = desk.ok(&["next", "--run", "mine", "--hours", "4", "--json", "name"]);
        assert_eq!(claimed.trim(), r#"{"name":"PAY-2"}"#);
        desk.fails(1, &["doctor"], &["PAY-1", "trk doctor --repair"]);
    }
}

#[test]
fn rp_07_a_tracker_of_a_newer_version_is_left_alone() {
    // Finding 2: a repair put everything back to the old format.
    let (world, anna) = three("git");
    tamper(&world, "tracker", |text| {
        let mut settings: Value = serde_json::from_str(&text).unwrap();
        settings["format"] = json!(99);
        settings["flows"] = settings.as_object_mut().unwrap().remove("states").unwrap();
        Some(settings.to_string())
    });
    for command in [&["ls", "--fresh"][..], &["new", "Four"], &["doctor"], &["doctor", "--repair"]] {
        anna.fails(1, command, &["another version of trk"]);
    }
}

#[test]
fn rp_05_a_restored_file_does_not_mix_with_what_is_left_of_the_old_one() {
    // Finding 3: SQLite applied the old write-ahead log to the new file.
    for kind in ["server", "sqlite"] {
        let (world, anna) = three(kind);
        anna.ok(&["compact"]);
        anna.ok(&["comment", "2", "after compact"]);
        let file = tracker_file(&world);
        if kind == "sqlite" {
            // As after a crash. Otherwise the last process removes it.
            fs::write(format!("{}-wal", file.display()), "left over").unwrap();
        }
        fs::remove_file(&file).unwrap();
        anna.ok(&["doctor", "--restore"]);
        anna.ok(&["comment", "2", "after restore"]);
        assert!(anna.ok(&["doctor"]).starts_with("no problems"));
        let state: String = rusqlite::Connection::open(tracker_file(&world)).unwrap().query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
        assert_eq!(state, "ok");
        assert!(anna.ok(&["show", "2", "--fresh"]).contains("after restore"));
    }
}

/// Puts a file on the tracker's branch.
fn add_file(world: &World, name: &str, text: &str) {
    // Creates the clone.
    tamper(world, "tracker", |text| Some(text + "\n"));
    let hand = world.root.0.join("by-hand");
    fs::create_dir_all(hand.join(name).parent().unwrap()).unwrap();
    fs::write(hand.join(name), text).unwrap();
    git(&hand, &["add", "--all"]);
    git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--message", "by hand"]);
    git(&hand, &["push", "--quiet"]);
}

#[test]
fn rp_08_other_files_on_the_branch_are_ignored() {
    // Finding 4: they stopped every command, or a backup copy replaced the real issue.
    let (world, anna) = three("git");
    let two = fs::read_to_string({
        add_file(&world, "README.json", "read me");
        world.root.0.join("by-hand/issues/0000/2.md")
    })
    .unwrap();
    add_file(&world, "issues/0000/2-notes.json", "no JSON");
    add_file(&world, "issues/0000/2-backup.md", &two.replace("Two", "Old"));
    add_file(&world, "issues/184467440737095516/18446744073709551615.md", &two);
    add_file(&world, "tracker.md", &two);
    anna.ok(&["label", "new"]);
    let remote = world.root.0.join("remote.git");
    assert!(git(&remote, &["ls-tree", "--name-only", "trk"]).contains("tracker.md"), "a file of somebody else was deleted");
    let list = anna.ok(&["ls", "--fresh"]);
    assert!(list.contains("PAY-2 Todo  Two") && !list.contains("Old"), "{list}");
    assert!(anna.ok(&["doctor"]).starts_with("no problems in 3 issues"));
    git(&world.root.0.join("remote.git"), &["update-ref", "-d", "refs/heads/trk"]);
    assert!(anna.ok(&["doctor", "--restore"]).contains("3 issues"));
}

#[test]
fn rp_08_a_record_in_the_wrong_place_never_replaces_another() {
    // Finding 5: the content went to the issue whose number it had.
    for kind in ["git", "sqlite"] {
        let (world, anna) = three(kind);
        tamper(&world, "issues/3", field("number", json!(2)));
        anna.fails(1, &["next"], &["issue 3", "trk doctor"]);
        anna.fails(1, &["comment", "3", "hello"], &["PAY-3", "trk doctor"]);
        anna.fails(1, &["show", "3", "--fresh"], &["PAY-3", "trk doctor"]);
        repaired(&anna, &["PAY-3"]);
        assert!(anna.ok(&["show", "2"]).contains("Keep this text") && anna.ok(&["show", "3"]).contains("Three"));
    }
    let (world, anna) = three("sqlite");
    tamper(&world, "tracker", field("next", json!(u64::MAX)));
    anna.fails(1, &["new", "Four"], &["settings", "trk doctor"]);
    repaired(&anna, &["settings"]);
    assert!(anna.ok(&["new", "Four"]).starts_with("PAY-4 "));
}

#[test]
fn rp_09_a_deleted_issue_is_noticed_and_comes_back() {
    // Finding 6: a repair removed the last references to it instead.
    for kind in ["git", "sqlite"] {
        let (world, anna) = three(kind);
        anna.ok(&["set", "3", "--blocked-by", "2"]);
        if kind == "git" {
            tamper(&world, "issues/2", |_| None);
        } else {
            rusqlite::Connection::open(tracker_file(&world)).unwrap().execute("DELETE FROM records WHERE path = 'issues/2'", []).unwrap();
        }
        repaired(&anna, &["PAY-2", "deleted"]);
        let two = anna.ok(&["show", "2"]);
        assert!(two.contains("Keep this text") && two.contains("PAY-1"), "{two}");
        assert!(anna.ok(&["show", "3"]).contains("blocked by PAY-2"));
    }
    let (world, anna) = three("git");
    for path in ["issues/1", "issues/2", "issues/3"] {
        tamper(&world, path, |_| None);
    }
    repaired(&anna, &["PAY-1", "PAY-2", "PAY-3"]);
    anna.ok(&["finish", "1", "done"]);
    // Nobody can bring back what left no trace, and complaining forever would not help either.
    let (world, anna) = three("sqlite");
    previous_settings(&world);
    tamper(&world, "tracker", field("next", json!(9)));
    let reply = anna.ok(&["doctor"]);
    assert!(reply.starts_with("no problems") && reply.contains("PAY-4"), "{reply}");
}

#[test]
fn rp_11_bu_20_a_denied_repair_can_still_publish_the_only_surviving_claim() {
    let (w, d) = World::new("sqlite");
    d.ok(&["new", "Only", "--state", "todo"]);
    d.ok(&["next", "1", "--run", "original"]);
    let state = ["show", "1", "--fresh", "--json", "id,title,state,runs"];
    let before = d.ok(&state);
    let db = rusqlite::Connection::open(tracker_file(&w)).unwrap();
    db.execute_batch(
        "DELETE FROM records WHERE path = 'issues/1';
        CREATE TRIGGER closed BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT,'repair postponed'); END;",
    )
    .unwrap();
    let (code, why) = d.run(&["doctor", "--repair"]);
    assert!(code != 0 && why.contains("repair postponed") && why.len() <= 192, "{code} {why}");
    db.execute_batch("DROP TRIGGER closed").unwrap();
    let out = d.ok(&["doctor", "--repair"]);
    assert!(out.contains("PAY-1") && out.len() <= 192, "{out}");
    assert_eq!(d.ok(&state), before);
}

#[test]
fn rp_09_rp_15_a_broken_recreation_cannot_borrow_a_previous_lifetimes_claim() {
    let (w, d) = World::new("git");
    d.ok(&["new", "Earlier", "--state", "todo"]);
    d.ok(&["next", "1"]);
    tamper(&w, "issues/1", |_| None);
    let hand = w.root.0.join("by-hand");
    fs::create_dir_all(hand.join("issues/0000")).unwrap();
    fs::write(hand.join("issues/0000/1.json"), "not readable").unwrap();
    git(&hand, &["add", "issues/0000/1.json"]);
    git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--message", "New incomplete data"]);
    fs::remove_file(hand.join("issues/0000/1.json")).unwrap();
    git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--all", "--message", "Lost"]);
    git(&hand, &["push", "--quiet"]);
    let fresh = w.joins(&d, "ben", "");
    let before = current_records(&w);
    for cmd in [&["doctor"][..], &["doctor", "--repair"]] {
        fresh.fails(1, cmd, &["PAY-1", "trusted copy"]);
    }
    assert_eq!(current_records(&w), before)
}

#[test]
fn rp_09_rp_11_rp_15_bu_20_refused_repair_preserves_a_warm_sqlite_copy_of_a_deleted_claim() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "One"]);
    desk.ok(&["new", "Claimed", "--state", "todo"]);
    desk.ok(&["next", "2", "--run", "original"]);
    let select = ["show", "2", "--fresh", "--json", "id,title,state,assignee,runs"];
    let original = desk.ok(&select);

    let file = rusqlite::Connection::open(tracker_file(&world)).unwrap();
    let one = || file.query_row("SELECT record FROM records WHERE path = 'issues/1'", [], |row| row.get::<_, String>(0)).unwrap();
    let good = one();
    // Both changes bypass the command revision, so the warm copy is the only source for PAY-2.
    file.execute_batch(
        "DELETE FROM records WHERE path = 'issues/2';
         UPDATE records SET record = json_set(record, '$.blocked_by', json('[3]')) WHERE path = 'issues/1';",
    )
    .unwrap();
    let before = (current_records(&world), one());
    let (code, why) = desk.run(&["doctor", "--repair"]);
    assert!(code == 1 && why.contains("PAY-3") && why.contains("restore") && why.len() <= 192, "{code} {why}");
    assert_eq!((current_records(&world), one()), before);

    file.execute("UPDATE records SET record = ?1 WHERE path = 'issues/1'", [&good]).unwrap();
    let reply = desk.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-2") && reply.len() <= 192, "{reply}");
    assert_eq!(desk.ok(&select), original);
    assert!(desk.ok(&["doctor"]).starts_with("no problems in 2 issues"));
}

#[test]
fn rp_10_settings_that_make_no_sense_are_repaired_alone() {
    // Finding 7: issues were moved to other states instead, or the repair never came to an end.
    for kind in ["git", "sqlite"] {
        for (name, value) in [("states", json!([])), ("finish_state", json!("reviw"))] {
            let (world, anna) = three(kind);
            anna.ok(&["label", "Backend"]);
            fs::write(anna.folder.join("seen.log"), "seen").unwrap();
            anna.ok(&["set", "3", "--state", "backlog", "--attach", "seen.log"]);
            tamper(&world, "tracker", field(name, value));
            anna.fails(1, &["new", "Four"], &["settings", "trk doctor"]);
            repaired(&anna, &["settings", name]);
            let list = anna.ok(&["ls", "--state", "backlog,todo,in-progress"]);
            assert!(list.contains("PAY-1 In Progress") && list.contains("PAY-2 Todo") && list.contains("PAY-3 Backlog"), "{list}");
            assert!(anna.ok(&["label"]).contains("Backend"));
            anna.ok(&["finish", "1", "done"]);
        }
    }
}

#[test]
fn rp_05_a_copy_of_another_tracker_is_not_put_there() {
    // Finding 8: neither the check nor the restore looked at the key.
    let (world, anna) = three("git");
    tamper(&world, "tracker", field("key", json!("OTHER")));
    anna.fails(1, &["doctor"], &["PAY", "OTHER"]);
    git(&world.root.0.join("remote.git"), &["update-ref", "-d", "refs/heads/trk"]);
    anna.fails(1, &["doctor", "--restore"], &["another tracker", "OTHER"]);
}

#[test]
fn rp_04_a_wrong_value_in_a_run_does_not_take_the_work_away() {
    // Finding 9: without an earlier version, all runs were removed.
    let (world, anna) = three("sqlite");
    fs::write(anna.folder.join("seen.log"), "seen").unwrap();
    anna.ok(&["set", "1", "2", "--attach", "seen.log"]);
    tamper(&world, "issues/1", |text| {
        let mut record: Value = serde_json::from_str(&text).unwrap();
        record["runs"][0]["deadline"] = json!("soon");
        Some(record.to_string())
    });
    repaired(&anna, &["PAY-1", "deadline"]);
    anna.ok(&["finish", "1", "done"]);
}

#[test]
fn rp_11_direct_edits_of_the_file_are_found() {
    // Finding 10: the check read only what it took for new.
    let edit = |world: &World, set: &str| {
        let file = rusqlite::Connection::open(tracker_file(world)).unwrap();
        file.execute(&format!("UPDATE records SET record = {set} WHERE path = 'issues/2'"), []).unwrap();
    };
    let (world, anna) = three("sqlite");
    edit(&world, "json_set(record, '$.priority', 'high')");
    repaired(&anna, &["PAY-2", "priority"]);
    // A valid value is no damage, but the other clones have to learn about it.
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["ls"]);
    edit(&world, "json_set(record, '$.title', 'By hand')");
    repaired(&anna, &["PAY-2"]);
    assert!(ben.ok(&["ls", "--fresh"]).contains("By hand"));
    let (world, anna) = three("server");
    tamper(&world, "issues/2", |_| Some("null".into()));
    repaired(&anna, &["PAY-2"]);
}

#[test]
fn rp_02_a_version_made_by_a_merge_counts() {
    // Finding 11: the version of one side from before the merge came back.
    let (world, anna) = three("git");
    tamper(&world, "tracker", |text| Some(text + "\n"));
    let hand = world.root.0.join("by-hand");
    git(&hand, &["checkout", "--quiet", "-b", "side"]);
    let file = hand.join("issues/0000/2.md");
    let change = |from: &str, to: &str| {
        fs::write(&file, fs::read_to_string(&file).unwrap().replace(from, to)).unwrap();
        git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--all", "--message", "by hand"]);
    };
    change("Two", "Side");
    git(&hand, &["checkout", "--quiet", "trk"]);
    change("Two", "Main");
    git(&hand, &["merge", "--quiet", "--no-gpg-sign", "--no-commit", "-X", "ours", "side"]);
    change("Main", "Merged");
    git(&hand, &["push", "--quiet", "origin", "trk"]);
    tamper(&world, "issues/2", |_| Some("<<<<".into()));
    repaired(&anna, &["PAY-2"]);
    assert!(anna.ok(&["show", "2"]).contains("Merged"));
}

#[test]
fn rp_04_the_advice_for_a_loop_works() {
    // Finding 12: it named a relation that did not exist, or following it was refused.
    let follow = |anna: &Desk| {
        for _ in 0..4 {
            let (code, text) = anna.run(&["doctor"]);
            if code == 0 {
                return;
            }
            let advice = text.split("trk set ").nth(1).unwrap_or_else(|| panic!("no advice: {text}"));
            let words: Vec<_> = advice.split_whitespace().take(3).collect();
            anna.ok(&["set", words[0], words[1], words[2].trim_end_matches('.')]);
        }
        panic!("still not right: {}", anna.run(&["doctor"]).1);
    };
    // A sub-issue that waits for its own parent, two loops through one issue, and a batch in a batch.
    let (world, anna) = three("sqlite");
    tamper(&world, "issues/3", field("parent", json!(2)));
    tamper(&world, "issues/3", field("blocked_by", json!([2])));
    anna.ok(&["set", "3", "--title", "still possible"]);
    follow(&anna);
    let (world, anna) = three("sqlite");
    tamper(&world, "issues/2", field("blocked_by", json!([1, 3])));
    tamper(&world, "issues/1", field("blocked_by", json!([2])));
    tamper(&world, "issues/3", field("blocked_by", json!([2])));
    follow(&anna);
    let (world, anna) = three("sqlite");
    tamper(&world, "issues/2", field("batch", json!(true)));
    tamper(&world, "issues/3", field("batch", json!(true)));
    tamper(&world, "issues/3", field("parent", json!(2)));
    follow(&anna);
}

/// What people do to the Markdown files on the tracker's branch.
#[test]
fn rp_12_markdown_files_changed_by_hand() {
    let (world, anna) = three("git");
    anna.ok(&["comment", "2", "A comment"]);
    add_file(&world, "x.json", "{}");
    let hand = world.root.0.join("by-hand");
    let [text, rest] = ["md", "json"].map(|kind| hand.join(format!("issues/0000/2.{kind}")));
    let write = |file: &Path, content: Option<String>| {
        match content {
            Some(content) => fs::write(file, content).unwrap(),
            None => fs::remove_file(file).unwrap(),
        }
        git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--all", "--message", "by hand"]);
        git(&hand, &["push", "--quiet"]);
    };
    let pull = || {
        git(&hand, &["pull", "--quiet"]);
        fs::read_to_string(&text).unwrap()
    };
    // A sensible change simply counts.
    write(
        &text,
        Some(pull().replace("Keep this text", "Changed by hand").replace("title: Two", "title: \"Two: more\"").replace("priority: none", "priority: high")),
    );
    let shown = anna.ok(&["show", "2", "--fresh", "--comments"]);
    assert!(shown.contains("Changed by hand") && shown.contains("Two: more") && shown.contains("A comment"), "{shown}");
    let high = || assert_eq!(anna.ok(&["show", "2", "--json", "priority"]).trim(), "{\"priority\":2}");
    high();
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    // A wrong value costs only this value.
    write(&text, Some(pull().replace("priority: high", "priority: hihg")));
    repaired(&anna, &["PAY-2", "priority"]);
    high();
    // Without its beginning, or with both versions of a merge, it is no issue any more.
    for broken in ["title: x\n".to_owned(), pull().replace("Changed by hand", "<<<<<<< HEAD\nChanged\n=======\nOther\n>>>>>>> side")] {
        pull();
        write(&text, Some(broken));
        anna.fails(1, &["show", "2", "--fresh"], &["trk doctor"]);
        repaired(&anna, &["PAY-2"]);
        assert!(anna.ok(&["show", "2"]).contains("Changed by hand"));
    }
    // Both sides of a merge have added a section, and somebody has kept both. Or the JSON file is not the one that belongs to it.
    pull();
    let whole = whole(&text, &rest);
    for (file, broken) in [(&text, pull() + "\n## Comments\n\n### ben, 2026-12-28T00:36:46Z\n\nTheirs\n"), (&rest, "{}".into()), (&rest, whole)] {
        pull();
        write(file, Some(broken));
        anna.fails(1, &["show", "2", "--fresh"], &["trk doctor"]);
        repaired(&anna, &["PAY-2"]);
        let shown = anna.ok(&["show", "2", "--comments", "--history"]);
        assert!(shown.contains("A comment") && shown.contains("Changed by hand"), "{shown}");
    }
    // Written by an editor with another encoding.
    let latin = [pull().as_bytes(), b"Gr\xfc\xdfe\n"].concat();
    fs::write(&text, latin).unwrap();
    git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--all", "--message", "by hand"]);
    git(&hand, &["push", "--quiet"]);
    anna.fails(1, &["show", "2", "--fresh"], &["trk doctor"]);
    repaired(&anna, &["PAY-2"]);
    assert!(anna.ok(&["show", "2"]).contains("Changed by hand"));
    // One of the two files is gone.
    let before = anna.ok(&["show", "2", "--comments", "--history"]);
    for file in [&text, &rest] {
        pull();
        write(file, None);
        repaired(&anna, &["PAY-2"]);
        let shown = anna.ok(&["show", "2", "--comments"]);
        assert!(shown.contains("Changed by hand") && shown.contains("Two: more"), "{shown}\n{before}");
    }
}

#[test]
fn tr_10_rp_15_repair_cannot_erase_a_blocker_while_its_issue_is_missing() {
    for legacy in [true, false] {
        let (world, desk) = World::new("sqlite");
        if legacy {
            previous_settings(&world);
        }
        desk.ok(&["new", "Blocker", "--state", "todo"]);
        desk.ok(&["new", "Wait", "--state", "todo", "--blocked-by", "1"]);
        tamper(&world, "issues/1", |_| None);
        let before = current_records(&world);
        let (code, message) = desk.run(&["doctor", "--repair"]);
        assert!(code == 1 && message.contains("PAY-1") && message.contains("restore"), "{code} {message}");
        assert_eq!(current_records(&world), before);
        let issue: Value = serde_json::from_str(&desk.ok(&["show", "2", "--fresh", "--json", "blocked_by"])).unwrap();
        assert_eq!(issue["blocked_by"], json!([1]));
    }
}

#[test]
fn tr_10_rp_15_bu_20_an_older_allocation_cannot_redirect_a_surviving_blocker() {
    for create in [true, false] {
        let (world, desk) = World::new("sqlite");
        desk.ok(&["new", "One"]);
        let previous = current_records(&world).1;
        desk.ok(&["new", "Two"]);
        desk.ok(&["new", "Waiting", "--blocked-by", "2"]);
        tamper(&world, "issues/2", |_| None);
        tamper(&world, "tracker", |_| Some(previous.to_string()));
        fs::write(desk.folder.join("input.json"), r#"{"issues":[{"number":2,"title":"Other","state":"todo"}]}"#).unwrap();
        let before = current_records(&world);
        let (code, why) = desk.run(if create { &["new", "Other"] } else { &["import", "input.json"] });
        assert!(code == 1 && why.contains("doctor") && why.len() <= 192, "{code} {why}");
        assert_eq!(current_records(&world), before);
        assert!(desk.ok(&["show", "3", "--fresh", "--json", "blocked_by"]).contains("[2]"));
    }
}

#[test]
fn tr_10_rp_15_unrecorded_survivors_inside_a_gap_cannot_make_a_late_import_safe() {
    let (world, desk) = World::new("sqlite");
    let file = desk.folder.join("input.json");
    fs::write(&file, r#"{"issues":[{"number":1,"title":"One","state":"todo"},{"number":9,"title":"Nine","state":"todo"}]}"#).unwrap();
    desk.ok(&["import", "input.json"]);
    let previous = current_records(&world).1;
    fs::write(&file, r#"{"issues":[{"number":2,"title":"Two","state":"todo"},{"number":3,"title":"Waiting","state":"todo","blocked_by":[2]}]}"#).unwrap();
    desk.ok(&["import", "input.json"]);
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "tracker", |_| Some(previous.to_string()));
    let before = current_records(&world);
    fs::write(file, r#"{"issues":[{"number":2,"title":"Other","state":"todo"}]}"#).unwrap();
    desk.fails(1, &["import", "input.json"], &["doctor"]);
    assert_eq!(current_records(&world), before);
}

fn assert_missing_blocker_is_preserved(world: &World, desk: &Desk, waiting: &str) {
    let snapshot = || {
        let file = rusqlite::Connection::open(tracker_file(world)).unwrap();
        file.query_row(
            "SELECT (SELECT max(n) FROM commands), json_group_array(json_array(path, record, n))
             FROM (SELECT path, record, n FROM records ORDER BY path)",
            [],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .unwrap()
    };
    fs::write(desk.folder.join("input.json"), r#"{"issues":[{"number":2,"title":"Other","state":"todo"}]}"#).unwrap();
    let before = snapshot();
    for command in [["new", "Other"], ["import", "input.json"]] {
        let (code, reply) = desk.run(&command);
        assert!(code == 1 && reply.contains("PAY-2") && reply.contains("trk doctor") && reply.len() <= 192, "{command:?}: {code} {reply}");
        assert_eq!(snapshot(), before, "{command:?}");
    }
    desk.fails(1, &["doctor", "--repair"], &["PAY-2", "restore"]);
    assert_eq!(snapshot(), before);
    let issue: Value = serde_json::from_str(&desk.ok(&["show", waiting, "--fresh", "--json", "blocked_by"])).unwrap();
    assert_eq!(issue["blocked_by"], json!([2]));
}

#[test]
fn tr_10_rp_15_bu_20_a_surviving_dependency_disproves_a_reset_counter() {
    for legacy in [true, false] {
        let (world, desk) = World::new("sqlite");
        if legacy {
            previous_settings(&world);
        }
        desk.ok(&["new", "Waiting"]);
        let previous = current_records(&world).1;
        assert_eq!(previous["next"], 2);
        if !legacy {
            assert_eq!(previous["policy"]["issued_numbers"], json!([[1, 1]]));
        }
        desk.ok(&["new", "Blocker"]);
        desk.ok(&["set", "1", "--blocked-by", "2"]);
        tamper(&world, "issues/2", |_| None);
        tamper(&world, "tracker", |_| Some(previous.to_string()));
        assert_missing_blocker_is_preserved(&world, &desk, "1");
    }
}

#[test]
fn tr_10_rp_15_bu_20_a_surviving_dependency_disproves_an_import_gap() {
    let (world, desk) = World::new("sqlite");
    let input = desk.folder.join("input.json");
    fs::write(&input, r#"{"issues":[{"number":1,"title":"One","state":"todo"},{"number":9,"title":"Waiting","state":"todo"}]}"#).unwrap();
    desk.ok(&["import", "input.json"]);
    let previous = current_records(&world).1;
    assert_eq!(previous["next"], 10);
    assert_eq!(previous["policy"]["issued_numbers"], json!([[1, 1], [9, 9]]));
    fs::write(input, r#"{"issues":[{"number":2,"title":"Blocker","state":"todo"}]}"#).unwrap();
    desk.ok(&["import", "input.json"]);
    desk.ok(&["set", "9", "--blocked-by", "2"]);
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "tracker", |_| Some(previous.to_string()));
    assert_missing_blocker_is_preserved(&world, &desk, "9");
}

#[test]
fn tr_10_rp_15_bu_20_imported_relations_count_even_without_edit_history() {
    for (field, value) in [("parent", json!(2)), ("related", json!([2])), ("duplicate_of", json!(2)), ("blocked_by", json!([2]))] {
        let (world, desk) = World::new("sqlite");
        let state = if field == "duplicate_of" { "duplicate" } else { "done" };
        let file = json!({"issues":[{"number":1,"title":"Source","state":state,field:value},{"number":2,"title":"Target","state":"done"}]});
        fs::write(desk.folder.join("input.json"), file.to_string()).unwrap();
        desk.ok(&["import", "input.json"]);
        tamper(&world, "issues/2", |_| None);
        tamper(&world, "tracker", |text| {
            let mut t: Value = serde_json::from_str(&text).unwrap();
            t["policy"]["issued_numbers"] = json!([[1, 1]]);
            t["next"] = json!(2);
            Some(t.to_string())
        });
        let before = current_records(&world);
        let (code, why) = desk.run(&["new", "Other"]);
        assert!(code == 1 && why.contains("PAY-2") && why.contains("doctor") && why.len() <= 192, "{field}: {code} {why}");
        desk.fails(1, &["doctor", "--repair"], &["PAY-2", "restore"]);
        assert_eq!(current_records(&world), before, "{field}");
        let record: Value = serde_json::from_str(&desk.ok(&["show", "1", "--fresh", "--json", field])).unwrap();
        assert_eq!(record[field], value);
    }
}

#[test]
fn tr_10_rp_14_a_surviving_relation_prevents_reassigning_a_saved_run() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "Next", "--state", "todo"]);
    let previous = current_records(&world).1;
    desk.ok(&["new", "First", "--state", "todo"]);
    desk.ok(&["set", "1", "--relates", "2"]);
    desk.ok(&["next", "2", "--run", "original"]);
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "tracker", |_| Some(previous.to_string()));
    let before = current_records(&world);
    desk.fails(1, &["next", "--run", "original"], &["missing", "doctor"]);
    assert_eq!(current_records(&world), before);
    assert!(desk.ok(&["show", "1", "--fresh"]).contains("Todo"));
}

#[test]
fn tr_10_rp_15_a_fresh_clone_recovers_the_referenced_issue_and_its_allocation() {
    let (world, desk) = World::new("git");
    desk.ok(&["new", "Waiting"]);
    let previous = current_records(&world).1;
    desk.ok(&["new", "Original blocker"]);
    desk.ok(&["new", "Indirect blocker"]);
    desk.ok(&["set", "2", "--blocked-by", "3"]);
    desk.ok(&["set", "1", "--blocked-by", "2"]);
    let selection = ["show", "1", "2", "3", "--fresh", "--json", "number,id,title,blocked_by"];
    let before: Value = serde_json::from_str(&desk.ok(&selection)).unwrap();
    let original = current_records(&world).1;
    assert_ne!(original["policy"], previous["policy"]);
    assert_eq!(before[0]["blocked_by"], json!([2]));
    assert!(before[1]["id"].as_str().is_some_and(|id| !id.is_empty()));
    assert_eq!(before[1]["blocked_by"], json!([3]));
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "issues/3", |_| None);
    tamper(&world, "tracker", |_| Some(previous.to_string()));
    let fresh = world.joins(&desk, "ben", "");
    let reply = fresh.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-2") && reply.contains("PAY-3") && reply.len() <= 192, "{reply}");
    let recovered: Value = serde_json::from_str(&fresh.ok(&selection)).unwrap();
    assert_eq!(recovered, before);
    let settings = current_records(&world).1;
    assert_eq!(settings["policy"], original["policy"]);
    assert_eq!(settings["next"], original["next"]);
    assert!(fresh.ok(&["doctor"]).starts_with("no problems in 3 issues"));
}

#[test]
fn rp_09_rp_15_bu_20_restore_gap_finds_the_only_evidence_in_history_from_a_new_clone() {
    let (world, desk) = World::new("git");
    desk.ok(&["new", "One"]);
    let previous = current_records(&world).1;
    desk.ok(&["new", "Independent", "--state", "todo"]);
    desk.ok(&["next", "2", "--run", "mine"]);
    let show = ["show", "2", "--fresh", "--json", "id,title,runs"];
    let original = desk.ok(&show);
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "tracker", |_| Some(previous.to_string()));
    let other = world.joins(&desk, "ben", "");
    let before = current_records(&world);
    let (code, why) = other.run(&["doctor"]);
    assert!(code == 1 && why.contains("PAY-2") && why.len() <= 192, "{code} {why}");
    assert_eq!(current_records(&world), before);
    let reply = other.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-2") && reply.len() <= 192, "{reply}");
    assert_eq!(other.ok(&show), original);
    assert!(other.ok(&["new", "Another"]).starts_with("PAY-3 "));
}

#[test]
fn rp_09_rp_14_rp_15_tr_10_bu_20_restore_gap_recovers_an_unreferenced_claim_alongside_a_blocker() {
    let (world, desk) = World::new("git");
    desk.ok(&["new", "Waiting"]);
    let previous = current_records(&world).1;
    desk.ok(&["new", "Claimed", "--state", "todo"]);
    desk.ok(&["new", "Blocker"]);
    desk.ok(&["next", "2", "--run", "original"]);
    desk.ok(&["set", "1", "--blocked-by", "3"]);
    let select = ["show", "1", "2", "3", "--fresh", "--json", "number,id,blocked_by,runs"];
    let original = desk.ok(&select);
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "issues/3", |_| None);
    tamper(&world, "tracker", |_| Some(previous.to_string()));

    let fresh = world.joins(&desk, "ben", "");
    let reply = fresh.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-2") && reply.contains("PAY-3") && reply.len() <= 192, "{reply}");
    for number in [2, 3] {
        let input = json!({"issues":[{"number":number,"title":"Other","state":"todo"}]});
        fs::write(fresh.folder.join("input.json"), input.to_string()).unwrap();
        let (code, reply) = fresh.run(&["import", "input.json"]);
        assert!(code == 1 && reply.contains(&format!("PAY-{number}")) && reply.len() <= 192, "{code} {reply}");
    }
    assert_eq!(fresh.ok(&select), original);
    assert!(fresh.ok(&["new", "New work", "--state", "todo"]).starts_with("PAY-4 "));
    assert!(fresh.ok(&["next", "4", "--run", "original"]).starts_with("PAY-2 "));
}

#[test]
fn rp_14_rp_15_tr_10_bu_20_restore_gap_cannot_erase_the_last_reference_to_a_claim() {
    for legacy in [true, false] {
        let (world, desk) = World::new("sqlite");
        if legacy {
            previous_settings(&world);
        }
        desk.ok(&["new", "Waiting", "--state", "todo"]);
        let previous = current_records(&world).1;
        desk.ok(&["new", "Blocker", "--state", "todo"]);
        desk.ok(&["next", "2", "--run", "original"]);
        desk.ok(&["set", "1", "--blocked-by", "2"]);
        let select = ["show", "1", "--fresh", "--json", "id,blocked_by,runs"];
        let original = desk.ok(&select);
        tamper(&world, "issues/2", |_| None);
        tamper(&world, "tracker", |_| Some(previous.to_string()));
        fs::write(desk.folder.join("input.json"), r#"{"issues":[{"number":2,"title":"Other","state":"todo"}]}"#).unwrap();
        let before = current_records(&world);
        let (code, reply) = desk.run(&["set", "1", "--not-blocked-by", "2"]);
        assert!(code == 1 && reply.contains("PAY-2") && reply.contains("doctor") && reply.len() <= 192, "{code} {reply}");
        for args in [["new", "Other"], ["import", "input.json"]] {
            let (code, reply) = desk.run(&args);
            assert!(code == 1 && reply.contains("PAY-2") && reply.contains("doctor") && reply.len() <= 192, "{args:?}: {code} {reply}");
        }
        desk.fails(1, &["next", "--run", "original"], &["missing", "doctor"]);
        assert_eq!(current_records(&world), before);
        assert_eq!(desk.ok(&select), original);
    }
}

#[test]
fn rp_15_tr_10_restore_gap_preserves_allocation_from_partially_invalid_merge_settings() {
    let (world, desk) = World::new("git");
    desk.ok(&["new", "One"]);
    tamper(&world, "tracker", |text| Some(text + "\n"));
    let (base, mut settings) = current_records(&world);
    let hand = world.root.0.join("by-hand");
    let mut issue: Value = serde_json::from_str(&whole(&hand.join("issues/0000/1.md"), &hand.join("issues/0000/1.json"))).unwrap();
    let original_id = issue["id"].clone();
    let merged_id = "67df11a8-b125-41b9-b666-6b6376b70539";
    issue["number"] = json!(2);
    issue["id"] = json!(merged_id);
    issue["title"] = json!("Issued during merge");
    settings["next"] = json!(3);
    settings["policy"]["issued_numbers"] = json!([[1, 2]]);
    settings["finish_state"] = json!("unreadable");

    // Both the allocation and the unrelated defect first appear in the merge commit.
    let side = git(&hand, &["commit-tree", "--no-gpg-sign", "HEAD^{tree}", "-p", &base, "-m", "Other work"]);
    git(&hand, &["merge", "--quiet", "--no-ff", "--no-commit", &side]);
    fs::write(hand.join("issues/0000/2.json"), issue.to_string()).unwrap();
    fs::write(hand.join("tracker.json"), settings.to_string()).unwrap();
    git(&hand, &["add", "--all"]);
    git(&hand, &["commit", "--quiet", "--no-gpg-sign", "-m", "Resolve tracker merge"]);
    git(&hand, &["push", "--quiet"]);
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "tracker", |_| Some("{".into()));

    let remote = world.root.0.join("remote.git");
    let before = git(&remote, &["rev-parse", "refs/heads/trk"]);
    let fresh = world.joins(&desk, "ben", "");
    let (code, reply) = fresh.run(&["doctor", "--repair"]);
    assert!(reply.len() <= 256, "{code} {reply}");
    if code == 1 {
        assert!(reply.contains("copy") || reply.contains("restore"), "{reply}");
        assert_eq!(git(&remote, &["rev-parse", "refs/heads/trk"]), before);
    } else {
        assert_eq!(code, 0, "{reply}");
        let restored: Value = serde_json::from_str(&fresh.ok(&["show", "1", "2", "--fresh", "--json", "id"])).unwrap();
        assert_eq!(restored, json!([{"id":original_id},{"id":merged_id}]));
        let (_, repaired) = current_records(&world);
        assert_eq!(repaired["policy"], settings["policy"]);
        assert_eq!(repaired["next"], settings["next"]);
    }
}

#[test]
fn rp_09_rp_15_tr_10_bu_20_restore_gap_recovers_a_high_legacy_issue_past_the_diagnostic_limit() {
    let (world, desk) = World::new("git");
    previous_settings(&world);
    let input = desk.folder.join("input.json");
    fs::write(&input, r#"{"issues":[{"number":100001,"title":"High import","state":"todo"}]}"#).unwrap();
    desk.ok(&["import", "input.json"]);
    let select = ["show", "100001", "--fresh", "--json", "id,title"];
    let original = desk.ok(&select);
    let settings = current_records(&world).1;
    tamper(&world, "issues/100001", |_| None);

    let fresh = world.joins(&desk, "ben", "");
    let reply = fresh.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-100001") && reply.len() <= 192, "{reply}");
    assert_eq!(fresh.ok(&select), original);
    let before = current_records(&world);
    assert_eq!(before.1, settings);
    fs::write(fresh.folder.join("gap.json"), r#"{"issues":[{"number":1,"title":"Ambiguous gap","state":"todo"}]}"#).unwrap();
    let (code, reply) = fresh.run(&["import", "gap.json"]);
    assert!(code == 1 && reply.contains("PAY-1") && reply.contains("doctor") && reply.len() <= 192, "{code} {reply}");
    assert_eq!(current_records(&world), before);
}

#[test]
fn rp_09_rp_15_a_deleted_issue_must_come_from_one_version_even_after_a_format_change() {
    let (world, desk) = three("git");
    // A readable JSON record replaces both files. The preceding Markdown is no longer part of the issue.
    tamper(&world, "issues/2", field("title", json!("Corrected title")));
    let selection = ["show", "2", "--fresh", "--json", "id,title,description,blocked_by"];
    let before = desk.ok(&selection);
    assert!(before.contains("Corrected title"));
    tamper(&world, "issues/2", |_| None);
    let fresh = world.joins(&desk, "ben", "");
    let reply = fresh.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-2"), "{reply}");
    assert_eq!(fresh.ok(&selection), before);
}

#[test]
fn rp_09_rp_15_a_deletion_in_two_steps_recovers_the_last_complete_issue() {
    let (world, desk) = three("git");
    let selection = ["show", "2", "--fresh", "--json", "id,title,description,blocked_by"];
    let before = desk.ok(&selection);
    let hand = world.root.0.join("partial");
    git(&world.root.0, &["clone", "--quiet", "--branch", "trk", "remote.git", "partial"]);
    git(&hand, &["config", "user.name", "Somebody"]);
    git(&hand, &["config", "user.email", "somebody@example.invalid"]);
    for file in ["issues/0000/2.md", "issues/0000/2.json"] {
        fs::remove_file(hand.join(file)).unwrap();
        git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--all", "--message", "by hand"]);
    }
    git(&hand, &["push", "--quiet"]);
    let fresh = world.joins(&desk, "ben", "");
    assert!(fresh.ok(&["doctor", "--repair"]).contains("PAY-2"));
    assert_eq!(fresh.ok(&selection), before);
}

#[test]
fn rp_09_rp_15_bu_20_a_fresh_git_clone_recovers_the_last_complete_pair_after_damage_and_deletion() {
    let (world, desk) = World::new("git");
    desk.ok(&["new", "One"]);
    let previous = current_records(&world).1;
    desk.ok(&["new", "Two", "--description", "Keep this text", "--state", "todo"]);
    let (unclaimed, _) = current_records(&world);

    // An earlier deletion offers a readable record, but it predates the claim.
    tamper(&world, "issues/2", |_| None);
    let hand = world.root.0.join("by-hand");
    let [markdown, json] = ["issues/0000/2.md", "issues/0000/2.json"];
    let commit = |message| git(&hand, &["commit", "--quiet", "--no-gpg-sign", "--all", "--message", message]);
    git(&hand, &["checkout", &unclaimed, "--", markdown, json]);
    commit("Restore the unclaimed issue");
    git(&hand, &["push", "--quiet"]);

    desk.ok(&["next", "2", "--run", "original"]);
    let select = ["show", "2", "--fresh", "--json", "id,title,description,state,assignee,runs"];
    let original = desk.ok(&select);
    git(&hand, &["pull", "--quiet"]);
    fs::write(hand.join(markdown), [0xff]).unwrap();
    commit("Damage the Markdown record");
    fs::remove_file(hand.join(markdown)).unwrap();
    fs::remove_file(hand.join(json)).unwrap();
    fs::write(hand.join("tracker.json"), previous.to_string()).unwrap();
    commit("Delete the issue and restore the old settings");
    git(&hand, &["push", "--quiet"]);

    let fresh = world.joins(&desk, "ben", "");
    let before = current_records(&world);
    let (code, why) = fresh.run(&["doctor"]);
    assert!(code == 1 && why.contains("PAY-2") && why.contains("trk doctor --repair") && why.len() <= 192, "{code} {why}");
    assert_eq!(current_records(&world), before);
    let reply = fresh.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-2") && reply.len() <= 192, "{reply}");
    assert_eq!(fresh.ok(&select), original);
    assert!(fresh.ok(&["doctor"]).starts_with("no problems in 2 issues"));
}

#[test]
fn rp_15_tr_10_one_repair_recovers_settings_and_a_deleted_dependency_from_history() {
    let (world, desk) = World::new("git");
    desk.ok(&["new", "Original"]);
    desk.ok(&["new", "Waiting", "--blocked-by", "1"]);
    let before = desk.ok(&["show", "1", "2", "--json", "id,title,blocked_by"]);
    tamper(&world, "issues/1", |_| None);
    tamper(&world, "tracker", field("finish_state", json!("unreadable")));
    let second = world.joins(&desk, "ben", "");
    let reply = second.ok(&["doctor", "--repair"]);
    assert!(reply.contains("PAY-1") && reply.contains("finish_state") && reply.len() <= 256, "{reply}");
    assert_eq!(second.ok(&["show", "1", "2", "--fresh", "--json", "id,title,blocked_by"]), before);
    assert!(second.ok(&["doctor"]).starts_with("no problems"));
}

#[test]
fn tr_10_rp_15_a_counter_conflict_cannot_make_unrecorded_numbers_available() {
    let (world, desk) = World::new("sqlite");
    desk.ok(&["new", "One"]);
    tamper(&world, "tracker", field("next", json!(8)));
    let before = current_records(&world);
    fs::write(desk.folder.join("input.json"), r#"{"issues":[{"number":3,"title":"Intentional gap","state":"todo"}]}"#).unwrap();
    for args in [["import", "input.json"], ["new", "Eight"]] {
        let (code, why) = desk.run(&args);
        assert!(code == 1 && why.contains("doctor"), "{code} {why}");
    }
    assert_eq!(current_records(&world), before);
}

#[test]
fn tr_10_rp_15_a_reset_legacy_counter_cannot_reuse_a_missing_number_below_a_survivor() {
    let (world, desk) = three("sqlite");
    previous_settings(&world);
    tamper(&world, "issues/2", |_| None);
    tamper(&world, "tracker", field("next", json!(2)));
    fs::write(desk.folder.join("input.json"), r#"{"issues":[{"number":2,"title":"Different task","state":"todo"}]}"#).unwrap();
    let before = current_records(&world);
    desk.fails(1, &["import", "input.json"], &["PAY-2", "doctor"]);
    assert_eq!(current_records(&world), before);
    assert!(desk.ok(&["new", "Four"]).starts_with("PAY-4 "));
}

#[test]
fn tr_10_st_15_an_unrelated_legacy_extension_survives_without_becoming_a_policy() {
    let (world, desk) = World::new("sqlite");
    previous_settings(&world);
    let extension = json!({"color":"blue","audit":[1,2],"nested":true});
    tamper(&world, "tracker", field("policy", extension.clone()));
    desk.ok(&["new", "Legacy"]);
    let (_, current) = current_records(&world);
    assert_eq!(current["format"], 2);
    assert_eq!(current["policy"], extension);
    assert!(desk.ok(&["doctor"]).starts_with("no problems"));
}

#[test]
fn tr_10_rp_15_reset_counter_cannot_reissue_a_number_seen_only_in_history() {
    let (world, desk) = World::new("server");
    previous_settings(&world);
    desk.ok(&["new", "Survivor"]);
    desk.ok(&["new", "Lost"]);
    desk.ok(&["set", "1", "--parent", "2"]);
    desk.ok(&["set", "1", "--parent", "none"]);
    let file = rusqlite::Connection::open(tracker_file(&world)).unwrap();
    file.execute("DELETE FROM records WHERE path = 'issues/2'", []).unwrap();
    tamper(&world, "tracker", field("next", json!(2)));
    let ben = world.joins(&desk, "ben", "");
    ben.fails(1, &["new", "Replacement"], &["PAY-2", "doctor"]);
    ben.fails(1, &["doctor"], &["PAY-2", "restore"]);
}

#[test]
fn rp_11_rp_15_bu_20_inspection_preserves_the_only_readable_version() {
    incremental_loss("sqlite");
}

#[test]
fn rp_11_rp_15_bu_20_refresh_before_inspection_preserves_the_only_readable_version() {
    incremental_loss("server");
}

fn incremental_loss(kind: &'static str) {
    let (w, a) = World::new(kind);
    a.ok(&["new", "Only", "--state", "todo", "--description", "First version"]);
    let fields = ["show", "1", "--fresh", "--json", "id,title,state,description,runs"];
    let before = a.ok(&fields);
    let db = rusqlite::Connection::open(tracker_file(&w)).unwrap();
    if kind == "sqlite" {
        tamper(&w, "issues/1", |_| None);
    } else {
        // Leave the newer revision visible, with its record missing. A has only the prior version.
        w.joins(&a, "ben", "").ok(&["comment", "1", "More recent"]);
        db.execute("UPDATE records SET record=NULL WHERE path='issues/1'", []).unwrap();
        assert_eq!(a.ok(&["ls", "--all", "--fresh", "--json", "number"]).trim(), "[]");
    }
    let (code, why) = a.run(&["doctor"]);
    assert!(code == 1 && why.contains("doctor --repair") && why.contains("PAY-1") && why.contains("Newer changes") && why.len() <= 192, "{kind}: {why}");
    let token = why.split_once("--from-copy ").unwrap().1.trim();
    let recover = ["doctor", "--repair", "--from-copy", token];
    a.fails(1, &["doctor", "--repair"], &["restore", "--from-copy", token]);
    db.execute_batch("CREATE TRIGGER closed BEFORE INSERT ON records BEGIN SELECT RAISE(ABORT,'repair postponed'); END;").unwrap();
    let (code, why) = a.run(&recover);
    assert!(code != 0 && why.contains("repair postponed") && why.len() <= 192, "{kind}: {why}");
    db.execute_batch("DROP TRIGGER closed").unwrap();
    let reply = a.ok(&recover);
    assert!(reply.contains("PAY-1") && reply.contains("Newer changes") && reply.len() <= 192, "{kind}: {reply}");
    assert_eq!(a.ok(&fields), before);
    assert!(a.ok(&["doctor"]).starts_with("no problems"), "{kind}");
}

#[test]
fn rp_09_rp_11_displaced_evidence_ends_with_the_deleted_version() {
    let (w, a) = World::new("sqlite");
    a.ok(&["new", "First"]);
    tamper(&w, "issues/1", |_| None);
    let list = ["ls", "--all", "--fresh", "--json", "title"];
    assert_eq!(a.ok(&list).trim(), "[]");
    let db = rusqlite::Connection::open(tracker_file(&w)).unwrap();
    db.execute_batch(
        "INSERT INTO commands (n, tag, id, summary) SELECT max(n)+1,'by-hand','new-lifetime','' FROM commands;
            UPDATE records SET record='unreadable',n=(SELECT max(n) FROM commands) WHERE path='issues/1';",
    )
    .unwrap();
    a.fails(1, &["show", "1", "--fresh"], &["doctor"]);
    tamper(&w, "issues/1", |_| None);
    a.fails(1, &["doctor", "--repair"], &["PAY-1", "trusted copy"]);
    assert_eq!(a.ok(&list).trim(), "[]");
}

#[test]
fn rp_11_st_11_a_replacement_history_cannot_recover_displaced_issues_from_another_store() {
    let (w, a) = World::new("sqlite");
    a.ok(&["new", "Only"]);
    tamper(&w, "issues/1", |_| None);
    assert_eq!(a.ok(&["ls", "--all", "--json", "title", "--fresh"]).trim(), "[]");
    // Make the copy's revision foreign to the store. A complete synchronization must forget recovery candidates.
    let db = rusqlite::Connection::open(tracker_file(&w)).unwrap();
    db.execute("UPDATE commands SET tag='replaced-' || n", []).unwrap();
    a.fails(1, &["doctor", "--repair"], &["PAY-1", "trusted copy"]);
}

#[test]
fn rp_11_bu_20_an_unannounced_deletion_does_not_prove_the_last_version() {
    let (w, a) = World::new("sqlite");
    a.ok(&["new", "Only"]);
    let db = rusqlite::Connection::open(tracker_file(&w)).unwrap();
    db.execute("UPDATE records SET record=NULL WHERE path='issues/1'", []).unwrap();
    let (code, why) = a.run(&["doctor"]);
    assert!(code == 1 && why.contains("Newer changes") && why.len() <= 192, "{why}");
    let out = a.ok(&["doctor", "--repair"]);
    assert!(out.contains("Newer changes") && out.len() <= 192, "{out}");
    assert_eq!(a.ok(&["show", "1", "--json", "title", "--fresh"]).trim(), r#"{"title":"Only"}"#);
}

#[test]
fn rp_11_bu_20_approval_cannot_select_a_different_revision_or_restore_a_newer_issue() {
    let (w, a) = World::new("sqlite");
    a.ok(&["new", "Only"]);
    a.ok(&["new", "Independent"]);
    tamper(&w, "issues/1", |_| None);
    let approve = || {
        let (code, why) = a.run(&["doctor", "--repair"]);
        assert!(code == 1 && why.contains("restore") && why.len() <= 192, "{why}");
        why.split_once("--from-copy ").unwrap().1.trim().to_owned()
    };
    let stale = approve();
    a.ok(&["comment", "2", "Changed"]);
    let apply = |s| a.run(&["doctor", "--repair", "--from-copy", s]);
    let (code, why) = apply(&stale);
    assert!(code == 1 && why.contains("doctor"), "{code} {why}");
    assert!(!a.ok(&["ls", "--all", "--json", "title", "--fresh"]).contains("Only"));
    let current = approve();
    assert_ne!(current, stale);
    assert_eq!(apply(&current).0, 0);
    a.ok(&["set", "1", "--title", "New version"]);
    assert_eq!(apply(&current).0, 1);
    assert_eq!(a.ok(&["show", "1", "--json", "title", "--fresh"]).trim(), r#"{"title":"New version"}"#);
}
