//! Decisions that wait in `trk tui`, `docs/specs/screen.md#several-decisions-one-push`.
use crate::cli::World;
use serde_json::{Value, json};
use std::{fs, path::Path};
use trk::{
    rules::Time,
    tracker::{Decided, Decisions, Sent, Standing},
};

fn about(issue: impl Into<Option<u64>>, row: &Value) -> Decided {
    Decided { issue: issue.into(), row: row.as_object().unwrap().clone() }
}

fn open(folder: &Path) -> Decisions {
    Decisions::open(folder, "anna").unwrap()
}

fn standings(decisions: &Decisions) -> Vec<(u64, Standing)> {
    decisions.all().unwrap().into_iter().map(|one| (one.number, one.standing)).collect()
}

/// Every place where a process can die, one after the other, with the real command as the one that stores.
#[test]
fn ui_04_whatever_step_a_crash_follows_each_decision_is_stored_once_or_still_there() {
    let (world, claude) = World::new("sqlite");
    let anna = claude.at(claude.folder.clone(), claude.home.clone()).person();
    for title in ["Refund", "Export"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    let folder = world.root.0.join("clone");
    let publish = |body: &str| {
        fs::write(anna.folder.join("sent.json"), body).unwrap();
        anna.ok(&["set-many", "sent.json"])
    };
    let history = || anna.ok(&["ls", "--all", "--sort", "number", "--json", "number,title,priority,blocked_by,comments,history"]);

    // After collecting: nothing has left, and it is all there.
    open(&folder).add("one", Time(1), &about(1, &json!({"priority": "high"}))).unwrap();
    open(&folder).add("one", Time(2), &about(None, &json!({"title": "Rounding"}))).unwrap();
    open(&folder).add("one", Time(3), &about(2, &json!({"blocked_by": ["@new2"], "state": "todo", "comment": "Not yet"}))).unwrap();
    assert_eq!(standings(&open(&folder)), [(1, Standing::Waiting), (2, Standing::Waiting), (3, Standing::Waiting)]);

    // After freezing, before anything was sent.
    let first = open(&folder).begin(Some("one")).unwrap().unwrap().body;
    assert_eq!(standings(&open(&folder)), [(1, Standing::Sent), (2, Standing::Sent), (3, Standing::Sent)]);
    // What comes later is not mixed into it, and another screen goes on with the same request.
    let decisions = open(&folder);
    decisions.add("two", Time(4), &about(1, &json!({"related": ["@new2"]}))).unwrap();
    let again = decisions.begin(Some("two")).unwrap().unwrap();
    assert_eq!(again.body, first);
    drop(again);
    assert!(!decisions.take_back(1).unwrap(), "it may have arrived");

    // After it was stored, before that was written down.
    let sending = decisions.begin(Some("two")).unwrap().unwrap();
    assert!(publish(&sending.body).contains("PAY-3 Backlog new2\nPAY-1, PAY-2 changed\n"));
    drop(sending);
    let stored = history();
    let sending = decisions.begin(Some("two")).unwrap().unwrap();
    assert!(publish(&sending.body).contains("already changed"));
    assert_eq!(history(), stored);
    sending.end(&Sent::Stored(vec![(2, 3)])).unwrap();

    // The later one knows the new issue by its number now.
    let rest = decisions.all().unwrap();
    assert_eq!((rest.len(), &rest[0].decision.row["related"]), (1, &json!(["3"])));
    let sending = decisions.begin(None).unwrap().unwrap();
    publish(&sending.body);
    sending.end(&Sent::Stored(Vec::new())).unwrap();
    assert!(decisions.all().unwrap().is_empty() && decisions.begin(None).unwrap().is_none());
}

#[test]
fn ui_04_what_was_not_sent_can_be_taken_back_and_what_may_have_arrived_cannot() {
    let (world, _desk) = World::new("sqlite");
    let decisions = open(&world.root.0.join("clone"));
    let add = |issue: u64| decisions.add("one", Time(1), &about(issue, &json!({"priority": "high"}))).unwrap();
    let (first, second) = (add(1), add(2));
    assert!(decisions.take_back(first).unwrap() && !decisions.take_back(first).unwrap());
    // Certainly not sent: it waits, says why, and can still be taken back.
    let sending = decisions.begin(None).unwrap().unwrap();
    assert!(!decisions.take_back(second).unwrap(), "it is on its way");
    sending.end(&Sent::NotSent("no network".into())).unwrap();
    // Free again, so a later decision about the same issue goes with it and does not wait behind it.
    assert_eq!(standings(&decisions), [(second, Standing::Waiting)]);
    assert!(decisions.take_back(second).unwrap());
    assert!(decisions.all().unwrap().is_empty());
    // Once the outcome was unknown, a later attempt without a connection proves nothing.
    let third = add(3);
    decisions.begin(None).unwrap().unwrap().end(&Sent::Unknown("lost".into())).unwrap();
    decisions.begin(None).unwrap().unwrap().end(&Sent::NotSent("no network".into())).unwrap();
    assert!(!decisions.take_back(third).unwrap());
    assert_eq!(standings(&decisions), [(third, Standing::Sent)]);
}

#[test]
fn ui_04_a_decision_takes_the_place_of_another_in_one_step() {
    let (world, _desk) = World::new("sqlite");
    let folder = world.root.0.join("clone");
    let decisions = open(&folder);
    let first = decisions.add("one", Time(1), &about(1, &json!({"state": "done"}))).unwrap();
    // The disk is full, or the process ends, between taking out the old one and keeping the new one.
    let file = rusqlite::Connection::open(folder.join("decisions.db")).unwrap();
    file.execute_batch("CREATE TRIGGER full BEFORE INSERT ON decisions BEGIN SELECT RAISE(ABORT, 'full'); END").unwrap();
    assert!(decisions.replace("one", Time(2), &[first], &[about(1, &json!({"state": "todo"}))], &[]).is_err());
    assert_eq!(standings(&decisions), [(first, Standing::Waiting)]);
    file.execute_batch("DROP TRIGGER full").unwrap();
    decisions.replace("one", Time(2), &[first], &[about(1, &json!({"state": "todo"}))], &[]).unwrap();
    assert_eq!(decisions.all().unwrap().iter().map(|one| one.decision.row["state"].clone()).collect::<Vec<_>>(), ["todo"]);
}

/// Points were confirmed for an acceptance that is not meant any more, so the request must not ask whether they are still the same.
#[test]
fn ui_04_a_later_decision_drops_the_points_of_an_earlier_one_whole() {
    let accept = json!({"state": "done", "met": [2], "was": {"state": "Review", "revision": "r1", "criteria": ["Seen", "Measured"]}});
    let back = json!({"state": "todo", "comment": "Rounding", "was": {"state": "Review", "revision": "r1"}});
    let rows = [("a".to_owned(), Some(1), accept.as_object().unwrap()), ("b".to_owned(), Some(1), back.as_object().unwrap())];
    let body: Value = serde_json::from_str(&trk::rules::joined("k", &rows)).unwrap();
    assert_eq!(body["edits"], json!([{"id": 1, "state": "todo", "comment": "Rounding", "was": {"state": "Review", "revision": "r1"}}]));
}

#[test]
fn ui_04_a_refused_decision_stays_with_its_reason_and_the_others_can_go() {
    let (world, _desk) = World::new("sqlite");
    let decisions = open(&world.root.0.join("clone"));
    for issue in [1, 2, 3] {
        decisions.add("one", Time(1), &about(issue, &json!({"priority": "high"}))).unwrap();
    }
    let sending = decisions.begin(None).unwrap().unwrap();
    let first: Value = serde_json::from_str(&sending.body).unwrap();
    sending.end(&Sent::Refused("nothing changed".into(), vec![(2, "priority is Low now, not none".into())])).unwrap();
    assert_eq!(standings(&decisions), [(1, Standing::Waiting), (2, Standing::Refused("priority is Low now, not none".into())), (3, Standing::Waiting)]);
    let sending = decisions.begin(None).unwrap().unwrap();
    let rest: Value = serde_json::from_str(&sending.body).unwrap();
    assert_ne!(first["request"], rest["request"], "other content needs another key");
    assert_eq!(rest["edits"], json!([{"id": 1, "priority": "high"}, {"id": 3, "priority": "high"}]));
    sending.end(&Sent::Stored(Vec::new())).unwrap();
    assert!(decisions.begin(None).unwrap().is_none(), "a refused one does not go by itself");
    assert!(decisions.take_back(2).unwrap());
}

#[test]
fn ui_04_two_screens_do_not_send_the_same_decision_and_not_each_others() {
    let (world, _desk) = World::new("sqlite");
    let folder = world.root.0.join("clone");
    let (one, two) = (open(&folder), open(&folder));
    one.add("one", Time(1), &about(1, &json!({"priority": "high"}))).unwrap();
    let seen = two.stamp().unwrap();
    one.add("one", Time(1), &about(2, &json!({"priority": "high"}))).unwrap();
    assert_ne!(two.stamp().unwrap(), seen, "the other screen notices it");
    assert!(two.begin(Some("two")).unwrap().is_none(), "it is held or still thought about there");
    let sending = one.begin(Some("one")).unwrap().unwrap();
    assert!(two.begin(None).unwrap().is_none(), "somebody is at it");
    sending.end(&Sent::Stored(Vec::new())).unwrap();
    assert!(two.begin(None).unwrap().is_none());
    // Another member on this computer sees and sends none of it.
    one.add("one", Time(1), &about(3, &json!({"priority": "high"}))).unwrap();
    let ben = Decisions::open(&folder, "ben").unwrap();
    assert!(ben.all().unwrap().is_empty() && ben.begin(None).unwrap().is_none() && !ben.take_back(3).unwrap());
    assert_eq!((Decisions::outstanding(&folder).unwrap(), Decisions::outstanding(&world.root.0).unwrap()), (vec!["anna".to_owned()], Vec::new()));
}

#[test]
fn ui_04_several_decisions_about_one_issue_become_what_was_meant_last() {
    let rows = [
        json!({"priority": "high", "was": {"priority": "none"}}),
        json!({"add_labels": ["db", "api"]}),
        json!({"state": "todo", "comment": "The header is missing", "was": {"state": "Review"}}),
        json!({"priority": "urgent", "was": {"priority": "high"}}),
        json!({"remove_labels": ["db"]}),
        json!({"state": "done", "met": [1], "was": {"state": "Review"}}),
        json!({"answers": {"Q1": "EUR"}}),
        json!({"answers": {"Q2": "No"}}),
    ];
    let decisions: Vec<_> = rows.iter().map(|row| (String::new(), Some(7), row.as_object().unwrap())).collect();
    let whole: Value = serde_json::from_str(&trk::rules::joined("k", &decisions)).unwrap();
    assert_eq!(
        whole,
        json!({"request": "k", "edits": [{
            "id": 7, "priority": "urgent", "add_labels": ["api"], "remove_labels": ["db"], "state": "done", "met": [1],
            "answers": {"Q1": "EUR", "Q2": "No"}, "was": {"priority": "none", "state": "Review"},
        }]})
    );
}

/// Between its fork and its own program, a process that another thread starts holds every open file, the lock included.
#[test]
fn ui_04_a_process_that_starts_meanwhile_does_not_look_like_another_screen() {
    let (world, _desk) = World::new("sqlite");
    let decisions = open(&world.root.0.join("clone"));
    decisions.add("one", Time(1), &about(1, &json!({"priority": "high"}))).unwrap();
    let ended = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !ended.load(std::sync::atomic::Ordering::Relaxed) {
                std::process::Command::new("true").status().unwrap();
            }
        });
        let refused = (0..60).filter(|_| decisions.begin(None).unwrap().is_none_or(|sending| sending.end(&Sent::NotSent(String::new())).is_err())).count();
        ended.store(true, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(refused, 0);
    });
}
