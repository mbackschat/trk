//! What only the file backend promises. IDs refer to `docs/specs/sqlite-backend.md`.

use crate::kit::*;
use rusqlite::Connection;
use serde_json::json;
use trk::{
    storage::{self, Error, Place},
    tracker::Copy,
};

/// Opening must not need exclusive access. It did while the journal mode was changed on opening, and ten processes starting together failed.
#[test]
fn sq_01_a_new_tracker_opens_while_another_process_reads_it() {
    let team = Team::new("sqlite");
    let reader = Connection::open(team.root.0.join("data/pay.db")).unwrap();
    reader.execute_batch("BEGIN; SELECT * FROM records;").unwrap();
    let backend = team.open(1);
    let mut copy = Copy::in_memory();
    copy.sync(&*backend).unwrap();
    assert_eq!(add_issue(&*backend, &mut copy, "a"), Ok(1));
}

#[test]
fn sq_03_a_missing_file_is_refused_and_not_created() {
    let root = Folder::new();
    let place = Place { tracker: "product".into(), directory: root.0.clone(), data: root.0.join("data") };
    let settings = json!({"backend": "sqlite", "path": "typo/pay.db"});
    let backend = storage::open(settings.as_object().unwrap(), &place).unwrap();
    assert!(matches!(backend.sync(None), Err(Error::Denied(reason)) if reason.contains("typo/pay.db")));
    assert!(!root.0.join("typo").exists());
}

/// SQ-04: the copy made before the first change of the day opens as a tracker of its own, and a client of the original notices the difference.
#[test]
fn sq_04_a_daily_copy_is_a_usable_tracker() {
    let team = Team::new("sqlite");
    let backend = team.open(0);
    let mut copy = Copy::in_memory();
    copy.sync(&*backend).unwrap();
    for id in ["a", "b"] {
        add_issue(&*backend, &mut copy, id).unwrap();
    }
    let data = team.root.0.join("data");
    let copies: Vec<_> = std::fs::read_dir(&data).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "copy")).collect();
    assert_eq!(copies.len(), 1, "{copies:?}");

    let settings = json!({"backend": "sqlite", "path": copies[0]});
    let place = Place { tracker: "product".into(), directory: team.root.0.clone(), data };
    let restored = storage::open(settings.as_object().unwrap(), &place).unwrap();
    // The restored file goes its own way for as many steps as the original, so counting alone would not notice.
    let mut other = Copy::in_memory();
    other.sync(&*restored).unwrap();
    assert_eq!(other.records().unwrap().len(), 1);
    for id in ["x", "y"] {
        add_issue(&*restored, &mut other, id).unwrap();
    }
    copy.sync(&*restored).unwrap();
    assert_eq!(copy.records().unwrap(), other.records().unwrap());
}

/// SQ-06, with the steps from the specification.
#[test]
fn a_daily_copy_can_be_restored_in_place() {
    let team = Team::new("sqlite");
    let backend = team.open(0);
    let mut copy = Copy::in_memory();
    for id in ["a", "b"] {
        add_issue(&*backend, &mut copy, id).unwrap();
    }
    let data = team.root.0.join("data");
    let saved = std::fs::read_dir(&data).unwrap().map(|e| e.unwrap().path()).find(|p| p.extension().is_some_and(|e| e == "copy")).unwrap();
    for suffix in ["-wal", "-shm"] {
        let _ = std::fs::remove_file(data.join(format!("pay.db{suffix}")));
    }
    std::fs::rename(&saved, data.join("pay.db")).unwrap();
    // The process that still has the old file open must not go on writing to it.
    assert_eq!(add_issue(&*backend, &mut copy, "after"), Ok(1));
    assert_eq!(team.state().records().unwrap().keys().collect::<Vec<_>>(), ["issues/1", "tracker"]);
}
