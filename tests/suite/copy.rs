//! The copy and the pending notes on this machine, `docs/specs/storage.md`.

use crate::kit::*;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, sync::Mutex, thread, time::Duration};
use trk::{
    rules::View,
    storage::Change,
    tracker::{Copy, Decision, Failure, Note, Pending, Shown, run},
};

const HOUR: Duration = Duration::from_secs(3600);

#[test]
fn cl_35_nf_04_overlapping_replies_can_only_advance_a_current_claims_comment_counts() {
    let root = Folder::new();
    let mut first = Pending::open(&root.0).unwrap();
    let mut second = Pending::open(&root.0).unwrap();
    let mut old = trk::tracker::Held { run: "r".into(), issue: 1, session: Some("anna".into()), seen: BTreeMap::new() };
    first.hold(&old).unwrap();
    let mut new = second.held().unwrap().remove(0);
    new.seen = BTreeMap::from([(1, 3), (2, 1)]);
    second.observed(&new).unwrap();
    old.seen = BTreeMap::from([(1, 2), (3, 0)]);
    first.observed(&old).unwrap();
    assert_eq!(first.held().unwrap()[0].seen, BTreeMap::from([(1, 3), (2, 1), (3, 0)]));
    second.let_go("r").unwrap();
    first.observed(&old).unwrap();
    assert!(first.held().unwrap().is_empty());
}

#[test]
fn cl_27_an_unconfirmed_reply_only_invalidates_text_it_could_change() {
    let root = Folder::new();
    let mut pending = Pending::open(&root.0).unwrap();
    let original = Shown { description: Some("USD".into()), ..Shown::default() };
    let runs = Shown { run: Some("r".into()), ..Shown::default() };
    assert!(!pending.deliver("s", &[(5, runs.clone())], || None).unwrap());
    pending.show(5, "s", &runs).unwrap();
    assert_eq!(pending.shown(5, "s").unwrap(), Shown { criteria: Some(Vec::new()), ..runs.clone() }, "a run-only reply could not have shown a description");
    for (number, next, uncertain) in [(1, None, false), (2, Some("USD"), false), (3, Some("EUR"), true), (4, Some(""), true)] {
        pending.show(number, "s", &original).unwrap();
        let reply = Shown { description: next.map(str::to_string), ..Shown::default() };
        assert!(!pending.deliver("s", &[(number, runs.clone()), (number, reply)], || None).unwrap());
        pending.show(number, "s", &runs).unwrap();
        let seen = pending.shown(number, "s").unwrap();
        assert_eq!(seen.uncertain_description, uncertain, "{number}");
        assert_eq!(seen.description, if uncertain { None } else { original.description.clone() });
        pending.show(number, "s", &original).unwrap();
        let fresh = pending.shown(number, "s").unwrap();
        assert!(!fresh.uncertain_description);
        assert_eq!(fresh.description, original.description);
    }
}

#[test]
fn cl_33_cl_24_overlapping_replies_cannot_reverse_one_sessions_numbering() {
    let root = Folder::new();
    let mut first = Pending::open(&root.0).unwrap();
    let mut other = Pending::open(&root.0).unwrap();
    let old = Shown { criteria: Some(vec!["USD".into(), "JPY".into()]), ..Shown::default() };
    let new = Shown { criteria: Some(vec!["JPY".into(), "USD".into()]), ..Shown::default() };
    let changed = [(2, new.clone()), (1, new.clone())];
    let mut printed = false;
    let result = first.deliver("a", &[(1, old.clone())], || {
        assert!(other.deliver("b", &changed, || Some(true)).unwrap());
        let overlap = other.deliver("a", &changed, || {
            printed = true;
            Some(true)
        });
        assert!(overlap.is_err() && !printed, "{overlap:?}");
        assert_eq!(other.shown(2, "a").unwrap(), Shown::default());
        Some(true)
    });
    assert!(result.unwrap());
    assert_eq!(first.shown(1, "a").unwrap(), old);
    assert_eq!(other.shown(1, "b").unwrap(), new);
    assert!(other.deliver("a", &changed, || Some(true)).unwrap());
    assert_eq!(first.shown(1, "a").unwrap(), new);
    assert!(!first.deliver("a", &[(1, old.clone())], || None).unwrap());
    assert!(other.shown(1, "a").unwrap_err().to_string().contains("trk show"));
    assert!(other.deliver("a", &[(1, old.clone())], || Some(true)).unwrap());
    // The order was confirmed. A takeover still needs to check the claim after an interrupted reply (CL-24).
    assert_eq!(first.shown(1, "a").unwrap(), Shown { run: Some(String::new()), ..old });
    other.show(1, "a", &Shown { run: Some("current".into()), ..Shown::default() }).unwrap();
    assert_eq!(first.shown(1, "a").unwrap().run.as_deref(), Some("current"));
}

#[test]
fn is_16_answer_receipts_merge_only_confirmed_fields_for_one_issue_and_session() {
    let root = Folder::new();
    let mut pending = Pending::open(&root.0).unwrap();
    let mut other = Pending::open(&root.0).unwrap();
    let original = Shown { answers: [(1, "first".into())].into(), ..Shown::default() };
    let revision = Shown { answers: [(1, "revised".into())].into(), ..Shown::default() };
    let addition = Shown { answers: [(2, "second".into())].into(), ..Shown::default() };
    let projection = Shown { run: Some("run".into()), ..Shown::default() };
    pending.show(1, "s", &original).unwrap();

    let fields = [(1, revision.clone()), (1, addition.clone()), (1, projection.clone()), (2, addition.clone())];
    for output in [Some(false), None] {
        assert!(!pending.deliver("s", &fields, || output).unwrap());
        if output.is_none() {
            assert!(pending.shown(1, "s").is_err());
        }
        assert!(pending.deliver("s", &[(1, projection.clone()), (2, projection.clone())], || Some(true)).unwrap());
        assert_eq!(pending.shown(1, "s").unwrap().answers, original.answers);
        assert!(pending.shown(2, "s").unwrap().answers.is_empty());
    }

    let delivery = pending.deliver("s", &fields, || {
        assert!(other.deliver("other", &[(1, addition.clone())], || Some(true)).unwrap());
        assert!(other.deliver("s", &[(1, original.clone())], || panic!("overlapping reply printed")).is_err());
        Some(true)
    });
    assert!(delivery.unwrap());
    assert_eq!(pending.shown(1, "s").unwrap().answers, BTreeMap::from([(1, "revised".into()), (2, "second".into())]));
    assert_eq!(pending.shown(2, "s").unwrap().answers, addition.answers);
    assert_eq!(pending.shown(1, "other").unwrap().answers, addition.answers);
}

#[test]
fn st_13_is_16_version_two_receipts_survive_installing_and_alternating_clients() {
    let root = Folder::new();
    drop(Pending::open(&root.0).unwrap());
    let legacy = rusqlite::Connection::open(root.0.join("pending.db")).unwrap();
    legacy
        .execute_batch(
            "ALTER TABLE receipts DROP COLUMN answers;
             INSERT INTO receipts (issue,session,description,run,criteria,at) VALUES (1,'s','USD','run','[\"Point\"]',unixepoch());",
        )
        .unwrap();

    let mut pending = Pending::open(&root.0).unwrap();
    let old = Shown { description: Some("USD".into()), run: Some("run".into()), criteria: Some(vec!["Point".into()]), ..Shown::default() };
    assert_eq!(pending.shown(1, "s").unwrap(), old);
    let answers = Shown { answers: [(1, "answer".into())].into(), ..Shown::default() };
    pending.show(1, "s", &answers).unwrap();
    legacy
        .execute_batch(
            "UPDATE receipts SET ticket='old' WHERE issue=1 AND session='s';
             UPDATE receipts SET description='EUR' WHERE issue=1 AND session='s' AND ticket='old';
             UPDATE receipts SET ticket=NULL WHERE session='s' AND ticket='old';
             INSERT INTO shown VALUES (2,'s','Legacy',NULL,'[]',unixepoch());",
        )
        .unwrap();
    assert_eq!(legacy.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0)).unwrap(), 2);

    let reopened = Pending::open(&root.0).unwrap();
    let seen = reopened.shown(1, "s").unwrap();
    assert_eq!(seen, Shown { description: Some("EUR".into()), answers: answers.answers, ..old });
    assert!(reopened.shown(2, "s").unwrap().answers.is_empty());
}

#[test]
fn cl_33_notes_stay_visible_if_published_while_selecting() {
    let root = Folder::new();
    let mut writer = Pending::open(&root.0).unwrap();
    let reader = Pending::open(&root.0).unwrap();
    let id = writer.add("active", &json!("note")).unwrap();
    let waiting = reader
        .snapshot(|| {
            writer.delivered("active", id).unwrap();
            reader.of("active").unwrap()
        })
        .unwrap();
    assert_eq!(waiting.len(), 1);
    assert!(reader.of("active").unwrap().is_empty());
}

#[test]
fn processes_share_one_copy() {
    let team = Team::new("sqlite");
    let folder = team.root.0.join("clone");
    // Every writer also checks that it can read its own issues, see `kit::writer_process`.
    let children: Vec<_> = (0..6).map(|w| writer_with(&team, w, &format!("w{w}"), 15, Some(&folder))).collect();
    for mut child in children {
        assert_eq!(acknowledged(child.stdout.take().unwrap()).len(), 15);
        assert!(child.wait().unwrap().success());
    }
    let mut copy = Copy::open(&folder).unwrap();
    copy.sync(&*team.open(0)).unwrap();
    assert_eq!(copy.records().unwrap(), team.state().records().unwrap());
    assert_eq!(copy.open_issues().unwrap().len(), 90);
}

#[test]
fn a_slow_sync_does_not_take_the_copy_back() {
    let team = Team::new("sqlite");
    let folder = team.root.0.join("clone");
    let mut slow = Copy::open(&folder).unwrap();
    let faster = || {
        let mut copy = Copy::open(&folder).unwrap();
        add_issue(&*team.open(1), &mut copy, "a").unwrap();
    };
    let backend = Interrupted { inner: team.open(0), then: Mutex::new(Some(Box::new(faster))) };
    slow.sync(&backend).unwrap();
    assert!(slow.record("issues/1").unwrap().is_some(), "the older answer replaced a newer state");
    assert_eq!(slow.revision().unwrap(), team.state().revision().unwrap());
}

/// ST-07: the copy is disposable, the pending notes beside it are not.
#[test]
fn st_07_deleting_the_copy_loses_nothing() {
    let team = Team::new("sqlite");
    let backend = team.open(0);
    let folder = team.root.0.join("clone");
    let mut copy = Copy::open(&folder).unwrap();
    for id in ["a", "b"] {
        add_issue(&*backend, &mut copy, id).unwrap();
    }
    Pending::open(&folder).unwrap().add("run", &json!("note")).unwrap();
    let before = copy.records().unwrap();
    drop(copy);
    for file in fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()).filter(|f| f.file_name().unwrap().to_string_lossy().starts_with("copy")) {
        fs::remove_file(file).unwrap();
    }
    let mut copy = Copy::open(&folder).unwrap();
    assert!(copy.revision().unwrap().is_none());
    copy.refresh(&*backend, HOUR).unwrap();
    assert_eq!(copy.records().unwrap(), before);
    assert_eq!(Pending::open(&folder).unwrap().of("run").unwrap().len(), 1);
}

#[test]
fn a_fresh_copy_is_read_without_the_shared_state() {
    let team = Team::new("sqlite");
    let backend = team.open(0);
    let mut copy = Copy::open(&team.root.0.join("clone")).unwrap();
    assert_eq!(copy.age().unwrap(), None);
    copy.sync(&*backend).unwrap();
    assert!(copy.age().unwrap().unwrap() < Duration::from_secs(60));
    fs::remove_dir_all(team.root.0.join("data")).unwrap();
    let away = team.open(1);
    copy.refresh(&*away, HOUR).unwrap();
    assert!(copy.refresh(&*away, Duration::ZERO).is_err());
    assert!(copy.record("tracker").unwrap().is_some());
}

#[test]
fn open_issues_and_sub_issues_are_found() {
    let team = Team::empty("sqlite");
    let at = "2026-01-01T00:00:00Z";
    let issues = [
        json!({"number": 1, "completed": null}),
        json!({"number": 2, "parent": 1, "completed": at}),
        json!({"number": 10, "parent": 1, "canceled": null}),
        json!({"number": 3, "canceled": at, "parent": null}),
        json!({"number": 9, "parent": 10}),
    ];
    let mut records = start();
    records.extend(issues.iter().map(|i| Change::put(format!("issues/{}", i["number"]), i.clone())));
    team.open(0).create(&records, &command("create")).unwrap();
    let copy = team.state();
    let numbers = |issues: Vec<Value>| issues.iter().map(|i| i["number"].as_u64().unwrap()).collect::<Vec<_>>();
    assert_eq!(numbers(copy.open_issues().unwrap()), [1, 9, 10]);
    assert_eq!(numbers(copy.children(1).unwrap()), [2, 10]);
    assert_eq!(copy.record("issues/4").unwrap(), None);
}

#[test]
fn notes_are_numbered_and_kept_per_run() {
    let root = Folder::new();
    let mut pending = Pending::open(&root.0).unwrap();
    let first = pending.add("a", &json!({"text": "Größe"})).unwrap();
    let other = pending.add("b", &json!(2)).unwrap();
    let second = pending.add("a", &json!(3)).unwrap();
    assert!(first < other && other < second);
    drop(pending);
    let mut pending = Pending::open(&root.0).unwrap();
    assert_eq!(pending.runs().unwrap(), ["a", "b"]);
    assert_eq!(pending.of("a").unwrap(), [Note { number: first, note: json!({"text": "Größe"}) }, Note { number: second, note: json!(3) }]);
    // A note added while the earlier ones were being sent must stay.
    pending.delivered("a", first).unwrap();
    assert_eq!(pending.of("a").unwrap().len(), 1);
    pending.delivered("a", second).unwrap();
    assert_eq!(pending.runs().unwrap(), ["b"]);
    drop(pending);
    fs::remove_file(root.0.join("pending.db")).unwrap();
    let mut pending = Pending::open(&root.0).unwrap();
    assert!(pending.add("a", &json!(4)).unwrap() > second, "numbers must not start again");
}

/// ST-05, for the case that `trk` dies after the shared state has accepted the notes and before they are removed here.
#[test]
fn st_05_notes_sent_twice_arrive_once() {
    let team = Team::new("sqlite");
    let backend = team.open(0);
    let mut copy = Copy::in_memory();
    add_issue(&*backend, &mut copy, "a").unwrap();
    let mut pending = Pending::open(&team.root.0).unwrap();
    let mut send = |waiting: Vec<Note>| {
        run(&*backend, &mut copy, &command("notes"), LIMIT, |copy| {
            let mut issue = copy.record("issues/1")?.unwrap();
            let through = issue["through"].as_u64().unwrap_or(0);
            let new: Vec<_> = waiting.iter().filter(|n| n.number > through).collect();
            let Some(last) = new.last() else { return Ok(Decision::Nothing(())) };
            issue["through"] = json!(last.number);
            let mut notes = issue["notes"].as_array().cloned().unwrap_or_default();
            notes.extend(new.iter().map(|n| n.note.clone()));
            issue["notes"] = json!(notes);
            Ok(Decision::Change(vec![Change::put("issues/1", issue)], ()))
        })
        .unwrap();
    };
    pending.add("run", &json!("one")).unwrap();
    send(pending.of("run").unwrap());
    let last = pending.add("run", &json!("two")).unwrap();
    send(pending.of("run").unwrap());
    send(pending.of("run").unwrap());
    pending.delivered("run", last).unwrap();
    assert_eq!(team.state().record("issues/1").unwrap().unwrap()["notes"], json!(["one", "two"]));
    assert!(pending.runs().unwrap().is_empty());
}

#[test]
fn many_can_open_a_new_copy_at_once() {
    let root = Folder::new();
    thread::scope(|scope| {
        for _ in 0..16 {
            scope.spawn(|| {
                Copy::open(&root.0).unwrap().revision().unwrap();
                Pending::open(&root.0).unwrap().add("run", &json!(1)).unwrap();
            });
        }
    });
    assert_eq!(Pending::open(&root.0).unwrap().of("run").unwrap().len(), 16);
}

#[test]
fn a_damaged_copy_names_the_file_to_delete() {
    let root = Folder::new();
    drop(Copy::open(&root.0).unwrap());
    fs::write(root.0.join("copy-2.db"), "this is not a database, but long enough to be recognized as something else entirely").unwrap();
    let error = Copy::open(&root.0).err().unwrap().to_string();
    assert!(error.contains("copy-2.db") && error.contains("away"), "{error}");
}

#[test]
fn trouble_while_reading_is_not_a_refusal_by_the_rules() {
    let team = Team::new("sqlite");
    let mut copy = team.state();
    let result = run(&*team.open(0), &mut copy, &command("read"), LIMIT, |_| -> trk::storage::Result<Decision<()>> {
        Err(trk::storage::Error::Unreachable("busy".into()))
    });
    assert_eq!(result, Err(Failure::Unreachable("busy".into())));
}
