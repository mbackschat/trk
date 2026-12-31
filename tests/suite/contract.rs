//! The suite every backend passes, which is also SV-01. IDs refer to `docs/specs/storage.md`.

use crate::kit::*;
use serde_json::json;
use std::{
    collections::BTreeSet,
    sync::{Barrier, Mutex},
    thread,
    time::{Duration, Instant},
};
use trk::{
    rules::{self, Context, Edit, Issue, New, Time, Tracker, View, Which},
    storage::{Change, Error, Outcome, Revision, file_name},
    tracker::{Attempt, Copy, Decision, Failure, Request, execute, run},
};

macro_rules! for_every_backend {
    ($($test:ident)*) => {
        mod git { $(#[test] fn $test() { super::$test("git") })* }
        mod server { $(#[test] fn $test() { super::$test("server") })* }
        mod sqlite { $(#[test] fn $test() { super::$test("sqlite") })* }
        mod folder { $(#[test] fn $test() { super::$test("git-folder") })* }
    };
}

for_every_backend! {
    creates_once
    needs_a_tracker
    sync_returns_only_what_changed
    sync_without_a_known_revision_returns_everything
    st_01_one_of_several_commits_on_one_base_wins
    st_02_a_rejected_commit_leaves_no_trace
    st_03_a_lost_reply_does_not_repeat_the_change
    st_11_only_an_exact_command_id_recovers_a_receipt
    st_11_a_late_original_is_found_after_a_stale_retry
    st_11_a_race_that_ends_in_a_noop_cannot_be_submitted_again
    failures_change_nothing
    st_04_simultaneous_writers_lose_nothing
    claims_have_one_winner
    sc_03_a_relabel_rechecks_the_scope_at_publication
    mr_01_a_relabel_rechecks_the_queue_at_publication
    is_07_a_stale_renewal_must_observe_time_at_the_next_decision
    sc_03_overlapping_specialists_cannot_both_claim_one_issue
    is_11_opposite_parent_edits_cannot_create_a_cycle
    an_outdated_refusal_is_checked_again
    is_02_is_03_ba_01_real_rules_hold_with_simulated_machines
    killed_writers_keep_acknowledged_changes
    compacting_changes_no_record
    rejects_unsafe_paths
    st_17_files_are_kept_apart_shared_and_cleaned_up
    st_17_a_file_arrives_with_the_command_that_names_it_or_not_at_all
    st_17_a_cleanup_makes_older_decisions_stale
}

fn creates_once(kind: &'static str) {
    let team = Team::new(kind);
    assert_eq!(team.state().records().unwrap()["tracker"]["key"], "PAY");
    assert!(matches!(team.open(1).create(&start(), &command("again")), Err(Error::Denied(_))));
}

fn needs_a_tracker(kind: &'static str) {
    let team = Team::empty(kind);
    let denied = match trk::storage::open(&team.settings(0).0, &team.settings(0).1) {
        Ok(backend) => backend.sync(None).map(|_| ()),
        Err(error) => Err(error),
    };
    assert!(matches!(denied, Err(Error::Denied(_))), "{denied:?}");
}

fn sync_returns_only_what_changed(kind: &'static str) {
    let team = Team::new(kind);
    let (writer, reader) = (team.open(1), team.open(2));
    let mut old = Copy::in_memory();
    old.sync(&*reader).unwrap();
    let mut copy = team.state();
    for id in ["a", "b", "c"] {
        add_issue(&*writer, &mut copy, id).unwrap();
    }
    let base = copy.revision().unwrap().unwrap();
    let changes = [Change::delete("issues/2"), Change::put("issues/3", json!({"number": 3, "changed": true}))];
    let Outcome::Accepted(newest) = writer.commit(&base, &changes, &command("delete")).unwrap() else { panic!() };

    let delta = reader.sync(Some(&base)).unwrap();
    assert!(!delta.complete);
    assert_eq!(delta.revision, newest);
    assert_eq!(
        delta.changes.iter().map(|c| (c.path.as_str(), c.record.is_some())).collect::<BTreeSet<_>>(),
        BTreeSet::from([("issues/2", false), ("issues/3", true)])
    );

    assert!(reader.sync(Some(&newest)).unwrap().changes.is_empty());
    old.sync(&*reader).unwrap();
    assert_eq!(old.records().unwrap(), team.state().records().unwrap());
    assert_eq!(old.records().unwrap().keys().collect::<Vec<_>>(), ["issues/1", "issues/3", "tracker"]);
}

fn sync_without_a_known_revision_returns_everything(kind: &'static str) {
    let team = Team::new(kind);
    for unknown in ["0123456789012345678901234567890123456789", "7-abc", ""] {
        assert!(team.open(1).sync(Some(&Revision(unknown.into()))).unwrap().complete);
    }
    // A copy of another store must not keep anything of it.
    let other = Team::new("sqlite");
    let mut copy = Copy::in_memory();
    add_issue(&*other.open(0), &mut copy, "from another store").unwrap();
    copy.sync(&*team.open(1)).unwrap();
    assert_eq!(copy.records().unwrap(), team.state().records().unwrap());
}

fn st_01_one_of_several_commits_on_one_base_wins(kind: &'static str) {
    let team = Team::new(kind);
    let base = team.state().revision().unwrap().unwrap();
    let machines: Vec<_> = (0..3).map(|m| team.open(m)).collect();
    for machine in &machines {
        machine.sync(None).unwrap();
    }
    let barrier = Barrier::new(3);
    let outcomes: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = machines
            .iter()
            .enumerate()
            .map(|(m, machine)| {
                let (barrier, base) = (&barrier, &base);
                scope.spawn(move || {
                    barrier.wait();
                    machine.commit(base, &[Change::put("issues/1", json!({"by": m}))], &command("race")).unwrap()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let winners: Vec<_> = outcomes.iter().enumerate().filter(|(_, o)| matches!(o, Outcome::Accepted(_))).map(|(m, _)| m).collect();
    assert_eq!(winners.len(), 1, "{outcomes:?}");
    assert_eq!(outcomes.iter().filter(|o| **o == Outcome::Stale).count(), 2, "{outcomes:?}");
    assert_eq!(team.state().records().unwrap()["issues/1"]["by"], winners[0]);
}

fn st_02_a_rejected_commit_leaves_no_trace(kind: &'static str) {
    let team = Team::new(kind);
    let backend = team.open(1);
    let old = team.state().revision().unwrap().unwrap();
    add_issue(&*backend, &mut Copy::in_memory().synced(&*backend), "a").unwrap();
    let before = team.state();
    let late = command("late");
    assert_eq!(backend.commit(&old, &[Change::delete("issues/1"), Change::put("issues/7", json!({}))], &late).unwrap(), Outcome::Stale);
    let after = team.state();
    assert_eq!((before.revision().unwrap(), before.records().unwrap()), (after.revision().unwrap(), after.records().unwrap()));
    assert_eq!(backend.find(&late.id).unwrap(), None);
}

fn st_03_a_lost_reply_does_not_repeat_the_change(kind: &'static str) {
    let team = Team::new(kind);
    for (fault, id) in [(Fault::ReplyLost, "a"), (Fault::RequestLost, "b")] {
        let backend = Faulty { inner: team.open(1), faults: vec![fault].into() };
        let mut copy = Copy::in_memory().synced(&backend);
        let mut runs = 0;
        // Counting up is not repeatable by itself, so only finding the stored command avoids a second step.
        let result = run(&backend, &mut copy, &command(id), LIMIT, |copy| {
            runs += 1;
            let mut tracker = copy.record("tracker")?.unwrap();
            tracker["next"] = json!(tracker["next"].as_u64().unwrap() + 1);
            Ok(Decision::Change(vec![Change::put("tracker", tracker)], ()))
        });
        assert_eq!(result, Ok(()));
        assert_eq!(runs, if fault == Fault::ReplyLost { 1 } else { 2 });
        assert_eq!(copy.records().unwrap(), team.state().records().unwrap());
    }
    assert_eq!(team.state().records().unwrap()["tracker"]["next"], 3);
}

fn st_11_only_an_exact_command_id_recovers_a_receipt(kind: &'static str) {
    let team = Team::new(kind);
    let backend = team.open(1);
    let old = backend.sync(None).unwrap().revision;
    let mut write = command("Trk-Command: in-the-subject");
    write.id = "same-prefix-with-suffix".into();
    let change = Change::put("issues/1", json!({"title":"Receipt"}));
    assert!(matches!(backend.commit(&old, &[change], &write).unwrap(), Outcome::Accepted(_)));
    for compact in [false, true] {
        if compact {
            backend.compact().unwrap();
        }
        assert_eq!(backend.find("same-prefix").unwrap(), None);
        assert_eq!(backend.find("in-the-subject").unwrap(), None);
        assert!(backend.find(&write.id).unwrap().is_some());
    }
}

fn st_11_a_late_original_is_found_after_a_stale_retry(kind: &'static str) {
    let team = Team::new(kind);
    let backend = Faulty { inner: team.open(1), faults: vec![Fault::RequestLost].into() };
    let mut copy = Copy::in_memory().synced(&backend);
    let base = copy.revision().unwrap().unwrap();
    let start = || Attempt::start(&team.root.0, "counter", "product").unwrap();
    let first = start();
    let changes = vec![Change::put("issues/1", json!({"title":"Original"}))];
    let missing = execute(&backend, &mut copy, Request::Recorded(&first), Duration::ZERO, |_| Ok(Decision::Change(changes.clone(), ())), |_| "counter".into());
    assert!(matches!(missing, Err(Failure::Unknown(_))));
    let mut late = command("counter");
    late.id.clone_from(&first.id);
    drop(first);
    let retry = again(start);
    assert!(retry.repeated && retry.id == late.id);
    let other = team.open(2);
    let mut calls = 0;
    let replay = execute(
        &backend,
        &mut copy,
        Request::Recorded(&retry),
        LIMIT,
        |_| {
            calls += 1;
            if calls == 1 {
                assert!(matches!(other.commit(&base, &changes, &late)?, Outcome::Accepted(_)));
            }
            Ok(Decision::Change(vec![Change::put("issues/2", json!({"title":"Duplicate"}))], ()))
        },
        |_| "counter".into(),
    );
    assert_eq!(replay, Ok(None));
    assert_eq!(calls, 1);
    assert_eq!(copy.record("issues/1").unwrap().unwrap()["title"], "Original");
    assert_eq!(team.state().record("issues/2").unwrap(), None);
}

fn st_11_a_race_that_ends_in_a_noop_cannot_be_submitted_again(kind: &'static str) {
    let team = Team::new(kind);
    let backend = team.open(1);
    let mut copy = Copy::in_memory().synced(&*backend);
    let base = copy.revision().unwrap().unwrap();
    let start = || Attempt::start(&team.root.0, "release", "product").unwrap();
    let first = start();
    let other = team.open(2);
    let changes = vec![Change::put("issues/1", json!({"title":"Released"}))];
    let mut raced = false;
    let result = execute(
        &*backend,
        &mut copy,
        Request::Recorded(&first),
        LIMIT,
        |_| {
            if raced {
                return Ok(Decision::Nothing(()));
            }
            raced = true;
            assert!(matches!(other.commit(&base, &changes, &command("other"))?, Outcome::Accepted(_)));
            Ok(Decision::Change(changes.clone(), ()))
        },
        |_| "release".into(),
    );
    assert_eq!(result, Ok(Some(())));
    drop(first);
    let retry = again(start);
    let replay = execute::<()>(&*backend, &mut copy, Request::Recorded(&retry), LIMIT, |_| panic!("already fulfilled"), |_| "release".into());
    assert_eq!(replay, Ok(None));
}

/// The same command once more. Other tests start programs in this process, and one that is just starting holds a copy of every lock for a moment
/// (71 of 20,000 times beside three such threads, macOS 27, 2026-12-30). A real repetition is a new process.
fn again(start: impl Fn() -> Attempt) -> Attempt {
    for _ in 0..1000 {
        let attempt = start();
        if attempt.repeated {
            return attempt;
        }
        attempt.done();
        thread::sleep(Duration::from_millis(1));
    }
    panic!("the first attempt left no trace");
}

fn failures_change_nothing(kind: &'static str) {
    let team = Team::new(kind);
    let before = team.state();
    let attempt = |fault: Fault| {
        let backend = Faulty { inner: team.open(1), faults: vec![fault].into() };
        let mut copy = Copy::in_memory().synced(&backend);
        add_issue(&backend, &mut copy, "a")
    };
    assert!(matches!(attempt(Fault::Denied), Err(Failure::Denied(_))));
    assert!(matches!(attempt(Fault::Unreachable), Err(Failure::Unreachable(_))));
    assert_eq!(team.state().records().unwrap(), before.records().unwrap());
    assert_eq!(attempt(Fault::Stale), Ok(1));

    let backend = Faulty { inner: team.open(1), faults: vec![Fault::Stale; 1000].into() };
    let mut copy = Copy::in_memory().synced(&backend);
    let result = run(&backend, &mut copy, &command("never"), Duration::from_millis(300), |_| Ok(Decision::Change(vec![Change::delete("issues/1")], ())));
    assert!(matches!(result, Err(Failure::Unreachable(_))), "{result:?}");
}

fn st_04_simultaneous_writers_lose_nothing(kind: &'static str) {
    const EACH: usize = 3;
    let team = Team::new(kind);
    for machine in 0..3 {
        team.open(machine);
    }
    let children: Vec<_> = (0..3).map(|w| writer(&team, w, &format!("w{w}"), EACH)).collect();
    let mut numbers = Vec::new();
    for mut child in children {
        let mine = acknowledged(child.stdout.take().unwrap());
        assert!(child.wait().unwrap().success());
        assert_eq!(mine.len(), EACH);
        numbers.extend(mine);
    }
    numbers.sort();
    assert_eq!(numbers, (1..=3 * EACH as u64).collect::<Vec<_>>());
    let state = team.state();
    let ids: BTreeSet<_> = numbers.iter().map(|n| state.records().unwrap()[&format!("issues/{n}")]["id"].as_str().unwrap().to_owned()).collect();
    assert_eq!(ids, (0..3).flat_map(|w| (0..EACH).map(move |i| format!("w{w}-{i}"))).collect());
}

fn claims_have_one_winner(kind: &'static str) {
    let team = Team::new(kind);
    let first = team.open(0);
    let mut copy = Copy::in_memory().synced(&*first);
    for id in ["a", "b", "c"] {
        add_issue(&*first, &mut copy, id).unwrap();
    }
    let machines: Vec<_> = (0..3).map(|m| team.open(m)).collect();
    let held: Vec<Vec<u64>> = thread::scope(|scope| {
        let handles: Vec<_> = machines
            .iter()
            .enumerate()
            .map(|(m, machine)| {
                scope.spawn(move || {
                    let mut copy = Copy::in_memory().synced(&**machine);
                    (1..=3).filter(|n| claim(&**machine, &mut copy, *n, &format!("agent-{m}")).unwrap()).collect()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut all: Vec<_> = held.concat();
    all.sort();
    assert_eq!(all, [1, 2, 3], "{held:?}");
    let state = team.state();
    for (m, numbers) in held.iter().enumerate() {
        for n in numbers {
            assert_eq!(state.records().unwrap()[&format!("issues/{n}")]["holder"], format!("agent-{m}"));
        }
    }
}

fn is_11_opposite_parent_edits_cannot_create_a_cycle(kind: &'static str) {
    let team = Team::empty(kind);
    let first = team.open(0);
    first.create(&[Change::put("tracker", json!(Tracker::new("PAY")))], &command("create")).unwrap();
    let context = Context { now: Time(1_800_000_000), member: "anna".into(), agent: None, machine: "desk".into(), used: Default::default() };
    let mut copy = Copy::in_memory();
    for title in ["One", "Two"] {
        let new = New { id: uuid::Uuid::new_v4().to_string(), title: title.to_owned(), ..New::default() };
        run(&*first, &mut copy, &command("new"), LIMIT, |copy| rules::create(copy, &context, &new)).unwrap();
    }
    let barrier = Barrier::new(2);
    let machines = [team.open(1), team.open(2)];
    let outcomes = thread::scope(|scope| {
        let workers = [0, 1].map(|index| {
            let backend = &*machines[index];
            let number = u64::try_from(index).unwrap() + 1;
            let (barrier, context) = (&barrier, &context);
            scope.spawn(move || {
                let mut local = Copy::in_memory().synced(backend);
                let edit = Edit { parent: Some(Some(3 - number)), ..Edit::default() };
                barrier.wait();
                run(backend, &mut local, &command("parent"), LIMIT, |current| rules::edit(current, context, number, &edit))
            })
        });
        workers.map(|worker| worker.join().unwrap())
    });
    assert_eq!(outcomes.iter().filter(|o| o.is_ok()).count(), 1, "{outcomes:?}");
    assert_eq!(outcomes.iter().filter(|o| matches!(o, Err(Failure::Refused(_)))).count(), 1, "{outcomes:?}");
    let stored = team.state().records().unwrap();
    let parents = [stored["issues/1"]["parent"].as_u64(), stored["issues/2"]["parent"].as_u64()];
    assert!(matches!(parents, [None, Some(1)] | [Some(2), None]), "{parents:?}");
}

/// The rules with their real records: numbers are consecutive, every issue is claimed once, and no part of the batch on its own.
fn is_02_is_03_ba_01_real_rules_hold_with_simulated_machines(kind: &'static str) {
    let team = Team::empty(kind);
    team.open(0).create(&[Change::put("tracker", json!(Tracker::new("PAY")))], &command("create")).unwrap();
    let context = |m: usize| Context { now: Time(1_800_000_000), member: format!("m{m}"), agent: None, machine: format!("mac{m}"), used: Default::default() };
    let todo = || Edit { state: Some("todo".into()), ..Edit::default() };
    let machines: Vec<_> = (0..3).map(|m| team.open(m)).collect();
    let create =
        |m: usize, copy: &mut Copy, new: &New| run(&*machines[m], copy, &command("new"), LIMIT, |copy| rules::create(copy, &context(m), new)).unwrap().number;
    let created = Barrier::new(3);
    let claimed: Vec<Vec<(u64, usize)>> = thread::scope(|scope| {
        let handles: Vec<_> = (0..3)
            .map(|m| {
                let (create, created, context, machines, todo) = (&create, &created, &context, &machines, &todo);
                scope.spawn(move || {
                    let mut copy = Copy::in_memory();
                    let new = |name: &str| New { id: uuid::Uuid::new_v4().to_string(), title: name.into(), edit: todo(), ..New::default() };
                    let numbers = ["a", "b", "c"].map(|name| create(m, &mut copy, &new(name)));
                    if m == 0 {
                        create(m, &mut copy, &New { children: numbers[..2].to_vec(), batch: true, ..new("batch") });
                    }
                    created.wait();
                    copy.sync(&*machines[m]).unwrap();
                    (0..)
                        .map_while(|i| {
                            let id = format!("run-{m}-{i}");
                            let result =
                                run(&*machines[m], &mut copy, &command("claim"), LIMIT, |copy| rules::claim(copy, &context(m), Which::Next, &id, None));
                            result.unwrap().map(|c| (c.issue.number, c.children.len()))
                        })
                        .collect()
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let copy = team.state();
    let issues: Vec<Issue> = copy.open_issues().unwrap().into_iter().map(|i| serde_json::from_value(i).unwrap()).collect();
    assert_eq!(issues.iter().map(|i| i.number).collect::<Vec<_>>(), (1..=10).collect::<Vec<_>>());
    let mut all = claimed.concat();
    all.sort();
    // Everything except the two parts of the batch.
    let expected: Vec<_> = issues.iter().filter(|i| i.parent.is_none()).map(|i| (i.number, if i.batch { 2 } else { 0 })).collect();
    assert_eq!(all, expected);
    assert_eq!(all.len(), 8);
    for (m, numbers) in claimed.iter().enumerate() {
        for (n, _) in numbers {
            assert_eq!(issues[*n as usize - 1].run().unwrap().member, format!("m{m}"));
        }
    }
}

fn an_outdated_refusal_is_checked_again(kind: &'static str) {
    let team = Team::new(kind);
    let (anna, ben) = (team.open(0), team.open(1));
    let mut copy = Copy::in_memory().synced(&*anna);
    let number = add_issue(&*anna, &mut copy, "a").unwrap();
    assert!(claim(&*anna, &mut copy, number, "anna").unwrap());
    let mut old = Copy::in_memory().synced(&*ben);
    let path = format!("issues/{number}");
    run(&*anna, &mut copy, &command("release"), LIMIT, |copy| {
        let mut issue = copy.record(&path)?.unwrap();
        issue["holder"] = json!(null);
        Ok(Decision::Change(vec![Change::put(&path, issue)], ()))
    })
    .unwrap();
    assert!(claim(&*ben, &mut old, number, "ben").unwrap(), "refused because of a claim that is gone");
    assert_eq!(team.state().records().unwrap()[&path]["holder"], "ben");
}

/// GB-03 and SQ-02. For the server, SV-03 also kills the server itself.
fn killed_writers_keep_acknowledged_changes(kind: &'static str) {
    let team = Team::new(kind);
    let mut children: Vec<_> = (0..2).map(|w| writer(&team, w, &format!("w{w}"), 10_000)).collect();
    let stored = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for output in children.iter_mut().map(|c| c.stdout.take().unwrap()).collect::<Vec<_>>() {
            scope.spawn(|| each_acknowledged(output, |number| stored.lock().unwrap().push(number)));
        }
        let start = Instant::now();
        for (i, child) in children.iter_mut().enumerate() {
            while stored.lock().unwrap().len() < 3 * (i + 1) && start.elapsed() < LIMIT {
                assert!(child.try_wait().unwrap().is_none(), "a writer gave up after another one was killed");
                thread::sleep(Duration::from_millis(5));
            }
            // Different moments, so that kills hit different steps of a write.
            thread::sleep(Duration::from_millis(37 * i as u64));
            child.kill().unwrap();
            child.wait().unwrap();
        }
    });
    let numbers = stored.into_inner().unwrap();
    assert!(numbers.len() >= 6, "too few changes to prove anything: {numbers:?}");
    let mut state = team.state();
    for n in &numbers {
        assert!(state.records().unwrap().contains_key(&format!("issues/{n}")), "lost {n}");
    }
    let mut whole = |after: u64| {
        let records = state.records().unwrap();
        assert_eq!(records.len() as u64, records["tracker"]["next"].as_u64().unwrap(), "every number below next belongs to exactly one issue");
        assert!(records["tracker"]["next"].as_u64().unwrap() > after);
        // A git process of a killed writer can still finish its push. It may take a number, but nobody gets the same one.
        add_issue(&*team.open(after as usize % 2), &mut state, &format!("after-{after}")).unwrap()
    };
    let one = whole(0);
    let two = whole(one);
    assert!(whole(two) > two);
}

fn compacting_changes_no_record(kind: &'static str) {
    let team = Team::new(kind);
    let (one, two) = (team.open(1), team.open(2));
    let mut copy = Copy::in_memory().synced(&*one);
    let mut other = Copy::in_memory().synced(&*two);
    add_issue(&*one, &mut copy, "a").unwrap();
    let last = command("last");
    let Outcome::Accepted(_) = one.commit(&copy.revision().unwrap().unwrap(), &[Change::put("issues/8", json!({"number": 8}))], &last).unwrap() else {
        panic!()
    };
    let before = team.state();
    one.compact().unwrap();
    assert_eq!(team.state().records().unwrap(), before.records().unwrap());
    assert!(two.find(&last.id).unwrap().is_some(), "a retry after compaction must still recognize its command");
    assert_eq!(add_issue(&*two, &mut other, "b"), Ok(2));
    copy.sync(&*one).unwrap();
    assert_eq!(copy.records().unwrap(), team.state().records().unwrap());
}

fn rejects_unsafe_paths(kind: &'static str) {
    let team = Team::new(kind);
    let backend = team.open(0);
    let base = team.state().revision().unwrap().unwrap();
    for path in ["", "../x", "a//b", "/a", "A", "a b", "a\nb", "issues/17.json"] {
        let result = backend.commit(&base, &[Change::put(path, json!({}))], &command("path"));
        assert!(matches!(result, Err(Error::Denied(_))), "{path:?}: {result:?}");
    }
}

/// ST-06 and ST-08: the same commands, including failures, give the same replies and records in every backend.
#[test]
fn st_08_all_backends_agree_on_a_random_sequence() {
    let teams = ["sqlite", "server", "git"].map(Team::new);
    let replies: Vec<_> = thread::scope(|scope| {
        let handles: Vec<_> = teams
            .iter()
            .map(|team| {
                scope.spawn(move || {
                    let mut random = 42u64;
                    let mut next = |below: u64| {
                        random = random.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                        (random >> 33) % below
                    };
                    let mut replies = Vec::new();
                    let machines: Vec<_> = (0..3).map(|m| Faulty { inner: team.open(m), faults: vec![].into() }).collect();
                    let mut copies: Vec<_> = machines.iter().map(|m| Copy::in_memory().synced(m)).collect();
                    for step in 0..40 {
                        let m = next(3) as usize;
                        let fault = [None, None, None, Some(Fault::Stale), Some(Fault::ReplyLost), Some(Fault::RequestLost), Some(Fault::Unreachable)]
                            [next(7) as usize];
                        *machines[m].faults.lock().unwrap() = fault.into_iter().collect();
                        let issues = copies[m].records().unwrap().len() as u64;
                        let reply = match next(3) {
                            _ if issues < 3 => format!("{:?}", add_issue(&machines[m], &mut copies[m], &format!("i{step}"))),
                            0 => format!("{:?}", add_issue(&machines[m], &mut copies[m], &format!("i{step}"))),
                            1 => format!("{:?}", claim(&machines[m], &mut copies[m], 1 + next(issues - 1), &format!("agent-{m}"))),
                            _ => format!("{:?}", copies[m].sync(&machines[m]).map(|_| copies[m].records().unwrap().clone())),
                        };
                        replies.push(reply);
                    }
                    (replies, team.state().records().unwrap())
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(replies[0].1.len() > 10);
    assert_eq!(replies[0], replies[1]);
    assert_eq!(replies[0], replies[2]);

    // ST-06: moving all records to an empty store of another kind keeps them, and numbering continues.
    for target in ["sqlite", "server", "git"].map(Team::empty) {
        let records: Vec<_> = replies[0].1.iter().map(|(p, r)| Change::put(p, r.clone())).collect();
        let backend = target.open(0);
        backend.create(&records, &command("move")).unwrap();
        let mut copy = Copy::in_memory().synced(&*backend);
        assert_eq!(copy.records().unwrap(), replies[0].1);
        let next = copy.records().unwrap()["tracker"]["next"].as_u64().unwrap();
        assert_eq!(add_issue(&*backend, &mut copy, "moved"), Ok(next));
    }
}

pub trait Synced {
    fn synced(self, backend: &dyn trk::storage::Backend) -> Self;
}

impl Synced for Copy {
    fn synced(mut self, backend: &dyn trk::storage::Backend) -> Self {
        self.sync(backend).unwrap();
        self
    }
}

fn scoped_claim_tasks(backend: &dyn trk::storage::Backend, context: &Context, tasks: &[(&str, &str)]) -> Copy {
    let mut tracker = Tracker::new("PAY");
    tracker.labels = BTreeSet::from(["Database".into(), "CLI".into()]);
    backend.create(&[Change::put("tracker", json!(tracker))], &command("create")).unwrap();
    let mut copy = Copy::in_memory();
    for &(title, label) in tasks {
        let task = New {
            id: uuid::Uuid::new_v4().to_string(),
            title: title.into(),
            edit: Edit { state: Some("todo".into()), add_labels: vec![label.into()], ..Edit::default() },
            ..New::default()
        };
        run(backend, &mut copy, &command("new"), LIMIT, |copy| rules::create(copy, context, &task)).unwrap();
    }
    copy
}

fn is_07_a_stale_renewal_must_observe_time_at_the_next_decision(kind: &'static str) {
    let team = Team::empty(kind);
    let (a, b) = (team.open(0), team.open(1));
    let context = Context { now: Time(1_800_000_000), member: "anna".into(), agent: None, machine: "desk".into(), used: Default::default() };
    let mut copy = scoped_claim_tasks(&*a, &context, &[("One", "Database"), ("Two", "CLI"), ("Third", "Database"), ("Next", "CLI")]);
    let mut rival = Copy::in_memory();
    let mut now = context;
    for (number, action) in [(2, "record"), (3, "next")] {
        let id = format!("run-{number}");
        let deadline = now.now.plus(60);
        run(&*a, &mut copy, &command("start"), LIMIT, |v| rules::claim(v, &now, Which::Number(number), &id, Some(deadline))).unwrap();
        now.now = deadline.plus(600);
        let clock = std::cell::Cell::new(now.now);
        let mut decisions = 0;
        let inside = |view: &Copy, at: &Context| {
            decisions += 1;
            let stored = match action {
                "record" => rules::record(view, at, number, &id, json!({"messages":1}).as_object().unwrap(), Some(at.now.plus(90 * 60)))?,
                _ => match rules::claim(view, at, Which::Number(4), "later", None)? {
                    Decision::Change(changes, _) => Decision::Change(changes, ()),
                    other => panic!("{other:?}"),
                },
            };
            if decisions == 1 {
                // The old decision races an independent edit. The winning revision is beyond the grace period.
                run(&*b, &mut rival, &command("other"), LIMIT, |v| rules::comment(v, at, 4, action)).unwrap();
                clock.set(at.now.plus(1));
            }
            Ok(stored)
        };
        run(&*a, &mut copy, &command(action), LIMIT, trk::tracker::at_revision(&now, || Ok(clock.get()), inside)).unwrap();
        assert_eq!(decisions, 2);
        let issue: Issue = serde_json::from_value(copy.record(&format!("issues/{number}")).unwrap().unwrap()).unwrap();
        let held = &issue.runs[0];
        assert_eq!(held.end, Some(rules::End::Expired), "{action}: {held:?}");
        assert_eq!(held.deadline, Some(deadline));
        assert_eq!(held.ended, Some(clock.get()));
        assert_eq!(issue.comments.len(), 1);
        if action == "record" {
            assert_eq!(held.other["messages"], 1);
        }
        now.now = clock.get().plus(1);
    }
}

fn sc_03_a_relabel_rechecks_the_scope_at_publication(kind: &'static str) {
    relabeled_between_choice_and_claim(kind, false);
}

fn mr_01_a_relabel_rechecks_the_queue_at_publication(kind: &'static str) {
    relabeled_between_choice_and_claim(kind, true);
}

fn relabeled_between_choice_and_claim(kind: &'static str, queued: bool) {
    let team = Team::empty(kind);
    let (anna, ben) = (team.open(0), team.open(1));
    let context = Context { now: Time(1_800_000_000), member: "anna".into(), agent: None, machine: "anna-desk".into(), used: Default::default() };
    let editor = Context { member: "ben".into(), machine: "ben-desk".into(), ..context.clone() };
    let mut copy = scoped_claim_tasks(&*anna, &context, &[("Index", "Database"), ("Command", "CLI"), ("Migration", "Database")]);
    let mut other = Copy::in_memory().synced(&*ben);
    let mut scope = rules::LabelScope::named(&["database".into()], false).unwrap();
    let queue = queued.then(|| rules::Queue { name: "database".into(), scope: std::mem::take(&mut scope) });
    let edit = Edit { remove_labels: vec!["Database".into()], add_labels: vec!["CLI".into()], ..Edit::default() };

    let mut decisions = 0;
    let claimed = run(&*anna, &mut copy, &command("claim"), LIMIT, |copy| {
        decisions += 1;
        let decision = rules::claim_matching(copy, &context, &asked("run-anna", &scope, queue.as_ref()))?;
        if decisions == 1 {
            assert!(matches!(&decision, Decision::Change(_, Some(claimed)) if claimed.issue.number == 1), "{decision:?}");
            // The edit must publish after the decision on the old revision and before that decision is submitted.
            run(&*ben, &mut other, &command("relabel"), LIMIT, |copy| rules::edit(copy, &editor, 1, &edit)).unwrap();
        }
        Ok(decision)
    })
    .unwrap()
    .unwrap();
    assert_eq!(decisions, 2);
    assert_eq!(claimed.issue.number, 3);

    let stored = team.state();
    let [relabeled, unrelated, winner]: [Issue; 3] =
        [1, 2, 3].map(|n| serde_json::from_value(stored.record(&format!("issues/{n}")).unwrap().unwrap()).unwrap());
    assert_eq!(relabeled.labels, BTreeSet::from(["CLI".into()]));
    assert!(relabeled.runs.is_empty() && unrelated.runs.is_empty());
    assert_eq!(winner.runs.len(), 1);
    assert_eq!(winner.run().unwrap().id, "run-anna");
}

fn asked<'a>(run: &'a str, scope: &'a rules::LabelScope, queue: Option<&'a rules::Queue>) -> rules::Selecting<'a> {
    rules::Selecting { which: Which::Next, run, deadline: None, known: false, repeated: false, scope, queue }
}

fn sc_03_overlapping_specialists_cannot_both_claim_one_issue(kind: &'static str) {
    let team = Team::empty(kind);
    let (anna, ben) = (team.open(0), team.open(1));
    let context = Context { now: Time(1_800_000_000), member: "anna".into(), agent: None, machine: "anna-desk".into(), used: Default::default() };
    let rival = Context { member: "ben".into(), machine: "ben-desk".into(), ..context.clone() };
    let mut copy = scoped_claim_tasks(&*anna, &context, &[("Index", "Database"), ("Command", "CLI")]);
    let mut other = Copy::in_memory().synced(&*ben);
    let scope = rules::LabelScope::named(&["database".into()], false).unwrap();
    let rival_scope = rules::LabelScope::named(&["cli".into(), "database".into()], true).unwrap();

    let mut decisions = 0;
    let claimed = run(&*anna, &mut copy, &command("claim"), LIMIT, |copy| {
        decisions += 1;
        let decision = rules::claim_matching(copy, &context, &asked("run-anna", &scope, None))?;
        if decisions == 1 {
            assert!(matches!(&decision, Decision::Change(_, Some(claimed)) if claimed.issue.number == 1), "{decision:?}");
            let winner =
                run(&*ben, &mut other, &command("rival claim"), LIMIT, |copy| rules::claim_matching(copy, &rival, &asked("run-ben", &rival_scope, None)))
                    .unwrap()
                    .unwrap();
            assert_eq!(winner.issue.number, 1);
        }
        Ok(decision)
    });
    assert_eq!(decisions, 2);
    assert_eq!(claimed, Ok(None));

    let stored = team.state();
    let [winner, unrelated]: [Issue; 2] = [1, 2].map(|n| serde_json::from_value(stored.record(&format!("issues/{n}")).unwrap().unwrap()).unwrap());
    assert_eq!(winner.runs.len(), 1);
    let run = winner.run().unwrap();
    assert_eq!((run.id.as_str(), run.member.as_str()), ("run-ben", "ben"));
    assert!(unrelated.runs.is_empty());
}

fn st_17_files_are_kept_apart_shared_and_cleaned_up(kind: &'static str) {
    let team = Team::new(kind);
    let (writer, reader) = (team.open(1), team.open(2));
    let contents: Vec<Vec<u8>> = vec![b"\x89PNG\r\n\0\xff\n".to_vec(), Vec::new(), (0..200_000_u32).flat_map(u32::to_le_bytes).collect()];
    let files: Vec<_> = contents.iter().map(|content| (file_name(content), content.clone())).collect();
    let names: Vec<_> = files.iter().map(|(name, _)| name.clone()).collect();
    let base = team.state().revision().unwrap().unwrap();
    writer.put_files(&files, false).unwrap();
    let Outcome::Accepted(named) = writer.commit(&base, &[Change::put("issues/1", json!({"files": names}))], &command("name")).unwrap() else { panic!() };
    // Reading the records brings no content along.
    let delta = reader.sync(None).unwrap();
    assert!(serde_json::to_string(&delta).unwrap().len() < 5_000);
    let unknown = file_name(b"nobody has this");
    let wanted = [names.clone(), vec![unknown.clone()]].concat();
    assert_eq!(reader.get_files(&wanted).unwrap(), contents.iter().cloned().map(Some).chain([None]).collect::<Vec<_>>());
    assert_eq!(reader.missing_files(&wanted.iter().cloned().collect()).unwrap(), BTreeSet::from([unknown]));
    // The same once more changes nothing.
    reader.put_files(&files[..1], true).unwrap();
    assert_eq!(reader.sync(Some(&named)).unwrap().revision, named);

    team.age_files();
    let kept = BTreeSet::from([names[0].clone()]);
    assert_eq!(writer.keep_files(&base, &kept).unwrap(), None);
    assert_eq!(writer.keep_files(&named, &kept).unwrap(), Some(2));
    assert_eq!(team.open(0).missing_files(&names.iter().cloned().collect()).unwrap(), names[1..].iter().cloned().collect());
    for name in ["../../etc/passwd", "ABC", ""] {
        assert!(matches!(writer.get_files(&[name.into()]), Err(Error::Denied(_))));
        assert!(matches!(writer.put_files(&[(name.into(), vec![1])], true), Err(Error::Denied(_))));
    }
}

fn st_17_a_file_arrives_with_the_command_that_names_it_or_not_at_all(kind: &'static str) {
    let team = Team::new(kind);
    let (writer, reader) = (team.open(1), team.open(2));
    let old = team.state().revision().unwrap().unwrap();
    add_issue(&*reader, &mut Copy::in_memory().synced(&*reader), "a").unwrap();
    let content = b"evidence".to_vec();
    let name = file_name(&content);
    writer.put_files(&[(name.clone(), content.clone())], false).unwrap();
    let changes = [Change::put("issues/2", json!({"file": name}))];
    assert_eq!(writer.commit(&old, &changes, &command("late")).unwrap(), Outcome::Stale);
    let base = writer.sync(None).unwrap().revision;
    // The next attempt brings it, without being told again.
    assert!(matches!(writer.commit(&base, &changes, &command("late")).unwrap(), Outcome::Accepted(_)));
    assert_eq!(team.open(0).get_files(&[name]).unwrap(), [Some(content)]);
}

/// Whoever has decided to name a content before a cleanup has to look again.
fn st_17_a_cleanup_makes_older_decisions_stale(kind: &'static str) {
    let team = Team::new(kind);
    let (writer, cleaner) = (team.open(1), team.open(2));
    let content = b"evidence".to_vec();
    let name = file_name(&content);
    // Twice in one call is once.
    writer.put_files(&[(name.clone(), content.clone()), (name.clone(), content)], true).unwrap();
    team.age_files();
    let base = writer.sync(None).unwrap().revision;
    assert_eq!(cleaner.keep_files(&base, &BTreeSet::new()).unwrap(), Some(1));
    let changes = [Change::put("issues/1", json!({"file": name}))];
    assert_eq!(writer.commit(&base, &changes, &command("late")).unwrap(), Outcome::Stale);
}
