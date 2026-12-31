//! EW-07 through EW-11 cover the format-2 transition and a synthetic future format.
use crate::{
    cli::{Desk, World},
    kit::{Fault, Faulty, Team, command},
    repair::{current_records, previous_settings, tamper, tracker_file},
};
use serde_json::{Value, json};
use std::{fs, os::unix::fs::PermissionsExt, sync::Mutex};
use trk::{
    rules::{self, Context, Time},
    storage::{self, Backend, Change, Outcome, Place},
    tracker::{
        Copy, Decision,
        upgrade::{Applied, Snapshot},
    },
};

#[test]
fn fm_01_the_documented_snapshot_matches_a_freshly_initialized_tracker() {
    let mut example = crate::rules::format_example();
    let (world, desk) = World::new("sqlite");
    let anna = desk.person();
    anna.ok(&["label", "UI", "Backend"]);
    anna.ok(&["new", "Show currency", "--state", "todo", "--priority", "high", "--label", "UI", "--criterion", "EUR is visible"]);
    let db = rusqlite::Connection::open_with_flags(tracker_file(&world), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let mut query = db.prepare("SELECT path,record FROM records").unwrap();
    let mut actual = json!({});
    for row in query.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))).unwrap() {
        let (path, record) = row.unwrap();
        actual[path] = serde_json::from_str(&record).unwrap();
    }
    let issue = &actual["issues/1"];
    let id = uuid::Uuid::parse_str(issue["id"].as_str().unwrap()).unwrap();
    assert_eq!(id.get_version_num(), 4);
    let at = issue["created"].as_str().unwrap();
    example["issues/1"]["id"] = json!(id.to_string());
    example["issues/1"]["created"] = json!(at);
    example["issues/1"]["updated"] = json!(at);
    example["issues/1"]["history"][0]["at"] = json!(at);
    assert_eq!(actual, example);
}

fn who() -> Context {
    Context { now: Time(1_800_000_000), member: "anna".into(), agent: None, machine: "m1".into(), used: Default::default() }
}

fn import_numbers(backend: &dyn Backend, numbers: &[u64]) {
    let rows = numbers.iter().map(|n| json!({"number":n,"title":format!("Imported {n}"),"state":"todo"})).collect::<Vec<_>>();
    let data = rules::read_import(&json!({"issues":rows}).to_string()).unwrap();
    let mut copy = Copy::in_memory();
    copy.sync(backend).unwrap();
    let Decision::Change(changes, _) = rules::import(&copy, &who(), &data).unwrap() else { panic!("import issue numbers {numbers:?}") };
    assert!(matches!(backend.commit(&copy.revision().unwrap().unwrap(), &changes, &command("import")).unwrap(), Outcome::Accepted(_)));
}

#[test]
fn tr_10_rp_15_is_02_a_sparse_import_leaves_safe_evidence_across_compaction_and_restore() {
    for kind in ["git", "sqlite", "server"] {
        let team = Team::empty(kind);
        let b = team.open(0);
        b.create(&[Change::put("tracker", json!(rules::Tracker::new("PAY")))], &command("initialize")).unwrap();
        import_numbers(&*b, &[117, 9, 116, 1]);
        import_numbers(&*b, &[8, 7, 10, 5, 6]);
        let before = Snapshot::capture(&*b).unwrap();
        let base = before.inspect("PAY", &who()).unwrap();
        assert!(base.problems.is_empty(), "{kind} {:?}", base.problems);
        assert_eq!(base.next, 118);
        assert_eq!(before.records()["tracker"]["policy"]["issued_numbers"], json!([[1, 1], [5, 10], [116, 117]]));
        let new = rules::New { id: uuid::Uuid::new_v4().to_string(), title: "Unpublished".into(), ..rules::New::default() };
        let retry = |copy: &Copy| rules::create_from_attempt(copy, &who(), &new, true).unwrap();
        let copy = team.state();
        let Decision::Change(changes, issue) = retry(&copy) else { panic!("an interrupted unpublished request must be safe to repeat on {kind}") };
        assert_eq!(issue.number, 118);
        let lost = Faulty { inner: team.open(1), faults: Mutex::new(vec![Fault::ReplyLost]) };
        let snap = Snapshot::capture(&lost).unwrap();
        assert_eq!(lost.commit(snap.revision(), &changes, &command("lose answer")).unwrap(), Outcome::Unknown);
        b.compact().unwrap();
        let after = Snapshot::capture(&*b).unwrap();
        let separate = Team::empty(kind);
        separate.open(0).create(&after.records().iter().map(|(p, r)| Change::put(p, r.clone())).collect::<Vec<_>>(), &command("isolated")).unwrap();
        for store in [&team, &separate] {
            let fresh = store.state();
            assert!(matches!(retry(&fresh),Decision::Nothing(saved) if saved.id==new.id && saved.number==118));
            assert_eq!(fresh.records().unwrap()["tracker"]["next"], 119);
        }
        let removed = b.commit(after.revision(), &[Change::delete("issues/118")], &command("lost issue")).unwrap();
        assert!(matches!(removed, Outcome::Accepted(_)));
        b.compact().unwrap();
        let fresh = team.state();
        assert!(matches!(retry(&fresh),Decision::Refuse(why) if why.to_string().contains("doctor")));
        let before = Snapshot::capture(&*b).unwrap();
        let status = before.inspect("PAY", &who()).unwrap();
        assert!(status.problems.iter().any(|m| m.contains("PAY-118") && m.contains("missing")), "{status:?}");
        let wrong = rules::read_import(r#"{"issues":[{"title":"Another","number":118,"state":"todo"}]}"#).unwrap();
        assert!(matches!(rules::import(&fresh,&who(),&wrong).unwrap(),Decision::Refuse(why) if why.to_string().contains("PAY-118")));
        assert_eq!(Snapshot::capture(&*b).unwrap(), before);
    }
}

#[test]
fn tr_10_rp_15_reimport_must_not_reuse_a_deleted_number() {
    let team = Team::empty("sqlite");
    let b = team.open(0);
    b.create(&[Change::put("tracker", json!(rules::Tracker::new("PAY")))], &command("initialize")).unwrap();
    import_numbers(&*b, &[9, 1]);
    let rev = Snapshot::capture(&*b).unwrap();
    b.commit(rev.revision(), &[Change::delete("issues/1")], &command("lost issue")).unwrap();
    let input = rules::read_import(r#"{"issues":[{"number":1,"title":"Replacement","state":"todo"}]}"#).unwrap();
    let answer = rules::import(&team.state(), &who(), &input).unwrap();
    assert!(matches!(&answer,Decision::Refuse(why) if why.to_string().contains("PAY-1") && why.to_string().contains("doctor")), "{answer:?}");
}

const MOVE_DESTINATION: &str = "landing.db";
const MOVE: [&str; 7] = ["move", "main", "landing", "--backend", "sqlite", "--path", MOVE_DESTINATION];

fn move_stores(desk: &Desk) -> (Box<dyn Backend>, Box<dyn Backend>) {
    let open = |name: &str, settings: Value| {
        let place = Place { tracker: name.into(), directory: desk.folder.clone(), data: desk.home.join("data/trk") };
        storage::open(settings.as_object().unwrap(), &place).unwrap()
    };
    (open("main", json!({"backend":"sqlite","key":"PAY"})), open("landing", json!({"backend":"sqlite","path":MOVE_DESTINATION})))
}

#[test]
fn tr_06_rp_08_bu_20_move_retry_checks_the_stored_path_on_both_sides() {
    for broken_source in [false, true] {
        let (_world, desk) = World::new("sqlite");
        let (source, destination) = move_stores(&desk);
        import_numbers(&*source, &[1]);
        change(&*source, "tracker", "moved_to", json!({"name":"landing","settings":{"backend":"sqlite","path":MOVE_DESTINATION}}));
        let damaged = if broken_source {
            &*source
        } else {
            destination.create(&[Change::put("tracker", json!(rules::Tracker::new("PAY")))], &command("initialize")).unwrap();
            import_numbers(&*destination, &[1]);
            &*destination
        };
        // Add the later allocation before closure on the source, or after a completed copy on the destination.
        let current = Snapshot::capture(damaged).unwrap();
        let mut settings = current.records()["tracker"].clone();
        let mut two = current.records()["issues/1"].clone();
        two["number"] = json!(2);
        two["id"] = json!("imported-2");
        let mut one = current.records()["issues/1"].clone();
        one["blocked_by"] = json!([2]);
        settings["next"] = json!(3);
        settings["policy"]["issued_numbers"] = json!([[1, 2]]);
        let corrupt = [Change::put("tracker", settings), Change::put("issues/1", one), Change::put("issues/3", two)];
        damaged.commit(current.revision(), &corrupt, &command("wrong path")).unwrap();
        let config = desk.folder.join(".trk/local.toml");
        let original = fs::read(&config).unwrap();
        let saved = Snapshot::capture(damaged).unwrap();
        let (code, why) = desk.run(&MOVE);
        assert!(code == 1 && why.contains("PAY-2") && why.contains("stays closed") && why.len() <= 192, "{broken_source} {code} {why}");
        assert_eq!(fs::read(config).unwrap(), original);
        assert_eq!(Snapshot::capture(damaged).unwrap(), saved);
        if broken_source {
            assert!(Snapshot::capture(&*destination).is_err());
        }
    }
}

#[test]
fn tr_06_tr_10_rp_15_bu_20_move_retry_refuses_a_destination_missing_issued_numbers() {
    let (world, desk) = World::new("sqlite");
    let (source, destination) = move_stores(&desk);
    import_numbers(&*source, &[1, 9]);
    tamper(&world, "issues/1", |_| None);
    // The interrupted command stored the closure before it could create the destination.
    change(&*source, "tracker", "moved_to", json!({"name":"landing","settings":{"backend":"sqlite","path":MOVE_DESTINATION}}));
    destination.create(&[Change::put("tracker", json!(rules::Tracker::new("PAY")))], &command("initialize")).unwrap();
    import_numbers(&*destination, &[9]);

    let closed = Snapshot::capture(&*source).unwrap();
    let unrelated = Snapshot::capture(&*destination).unwrap();
    let config = desk.folder.join(".trk/local.toml");
    let original = fs::read(&config).unwrap();
    assert!(!closed.records().contains_key("issues/1"));
    assert_eq!(closed.records()["issues/9"]["id"], unrelated.records()["issues/9"]["id"]);
    assert_eq!(closed.records()["tracker"]["next"], unrelated.records()["tracker"]["next"]);
    assert_eq!(closed.records()["tracker"]["policy"]["issued_numbers"], json!([[1, 1], [9, 9]]));
    assert_eq!(unrelated.records()["tracker"]["policy"]["issued_numbers"], json!([[9, 9]]));

    let (code, reply) = desk.run(&MOVE);
    assert!(code == 1 && reply.contains("PAY-1") && reply.contains("stays closed") && reply.len() <= 192, "{code} {reply}");
    assert_eq!(fs::read(config).unwrap(), original);
    assert_eq!(Snapshot::capture(&*source).unwrap(), closed);
    assert_eq!(Snapshot::capture(&*destination).unwrap(), unrelated);
}

#[test]
fn tr_06_tr_10_rp_15_bu_20_restore_gap_checks_a_source_before_closure_and_again_on_move_retry() {
    for interrupted in [false, true] {
        let (world, desk) = World::new("sqlite");
        let (source, dest) = move_stores(&desk);
        import_numbers(&*source, &[9]);
        let old = Snapshot::capture(&*source).unwrap().records()["tracker"].clone();
        import_numbers(&*source, &[2]);
        desk.ok(&["set", "9", "--blocked-by", "2"]);
        tamper(&world, "issues/2", |_| None);
        tamper(&world, "tracker", |_| Some(old.to_string()));
        let other = if interrupted {
            change(&*source, "tracker", "moved_to", json!({"name":"landing","settings":{"backend":"sqlite","path":MOVE_DESTINATION}}));
            dest.create(&[Change::put("tracker", json!(rules::Tracker::new("PAY")))], &command("initialize")).unwrap();
            import_numbers(&*dest, &[9]);
            let found = Snapshot::capture(&*dest).unwrap();
            let input = Snapshot::capture(&*source).unwrap();
            assert_eq!(found.records()["issues/9"]["id"], input.records()["issues/9"]["id"]);
            assert_eq!(found.records()["tracker"]["policy"], input.records()["tracker"]["policy"]);
            Some(found)
        } else {
            None
        };
        let config = desk.folder.join(".trk/local.toml");
        let before = fs::read(&config).unwrap();
        let held = Snapshot::capture(&*source).unwrap();
        let (code, why) = desk.run(&MOVE);
        assert!(code == 1 && why.contains("PAY-2") && why.len() <= 192, "{interrupted} {code} {why}");
        assert_eq!(fs::read(config).unwrap(), before);
        assert_eq!(Snapshot::capture(&*source).unwrap(), held);
        if let Some(other) = other {
            assert!(why.contains("closed"), "{why}");
            assert_eq!(Snapshot::capture(&*dest).unwrap(), other);
        } else {
            assert!(why.contains("doctor"), "{why}");
            assert!(Snapshot::capture(&*dest).is_err());
        }
    }
}

#[test]
fn rp_15_tr_10_bu_20_restore_gap_cannot_skip_a_newer_but_partially_broken_policy() {
    let team = Team::empty("sqlite");
    let store = team.open(0);
    store.create(&[Change::put("tracker", json!(rules::Tracker::new("PAY")))], &command("initialize")).unwrap();
    import_numbers(&*store, &[1]);
    let original = Snapshot::capture(&*store).unwrap();
    let previous = original.records()["tracker"].clone();
    let mut broken = previous.clone();
    broken["next"] = json!(3);
    broken["policy"]["issued_numbers"] = json!([[1, 2]]);
    broken["finish_state"] = json!("unreadable");
    let mut traces = rules::Traces::default();
    traces.earlier.insert("tracker".into(), vec![broken, previous]);
    let mut missing = original.records().clone();
    missing.insert("tracker".into(), json!("{"));
    let answer = rules::repair(&missing, &who(), &traces).unwrap();
    assert!(matches!(&answer,Decision::Refuse(why) if why.to_string().contains("restore") || why.to_string().contains("copy")), "{answer:?}");
}

#[test]
fn tr_06_tr_10_rp_15_bu_20_move_retry_accepts_a_destination_with_newer_allocations() {
    let (_world, desk) = World::new("sqlite");
    let (source, destination) = move_stores(&desk);
    import_numbers(&*source, &[1, 9]);
    let config = desk.folder.join(".trk/local.toml");
    let original = fs::read(&config).unwrap();
    desk.ok(&MOVE);
    let moved = fs::read(&config).unwrap();
    assert!(desk.ok(&["new", "After the move"]).starts_with("PAY-10 "));
    let advanced = Snapshot::capture(&*destination).unwrap();
    assert_eq!(advanced.records()["tracker"]["policy"]["issued_numbers"], json!([[1, 1], [9, 10]]));

    // Retry from the configuration a caller would still have if the move had stopped after copying.
    fs::write(&config, original).unwrap();
    let reply = desk.ok(&MOVE);
    assert!(reply.starts_with("moved \"main\" to \"landing\"") && reply.len() <= 192, "{reply}");
    assert_eq!(fs::read(config).unwrap(), moved);
    assert_eq!(Snapshot::capture(&*destination).unwrap(), advanced);
}

#[test]
fn tr_10_rp_15_st_15_clients_refuse_incompatible_policy_or_ambiguous_evidence() {
    let team = Team::empty("sqlite");
    let store = team.open(0);
    store.create(&[Change::put("tracker", json!(rules::Tracker::new("PAY")))], &command("initialize")).unwrap();
    import_numbers(&*store, &[1, 9]);
    let original = Snapshot::capture(&*store).unwrap();
    let mut legacy = original.records()["tracker"].clone();
    legacy["format"] = json!(2);
    legacy.as_object_mut().unwrap().remove("policy");
    let mut traces = rules::Traces::default();
    traces.earlier.insert("tracker".into(), vec![legacy]);
    for policy in [
        json!({"issued_numbers":[[1,1],[9,9]],"future_rule":true}),
        json!({"issued_numbers":[[1,1],[1,9]]}),
        json!({"issued_numbers":[[9,9],[1,1]]}),
        json!({"issued_numbers":[[0,1],[9,9]]}),
        json!({"issued_numbers":[[4,1]]}),
        json!({"issued_numbers":[[1,1],[2,9]]}),
        json!(null),
    ] {
        change(&*store, "tracker", "policy", policy.clone());
        let snapshot = Snapshot::capture(&*store).unwrap();
        assert!(snapshot.inspect("PAY", &who()).is_err(), "{policy}");
        assert!(matches!(rules::repair(snapshot.records(), &who(), &traces).unwrap(), Decision::Refuse(_)), "{policy}");
        let fresh = team.state();
        assert!(matches!(rules::ready(&fresh, &who()).unwrap(), Decision::Refuse(_)), "{policy}");
    }
}

#[test]
fn tr_10_rp_15_an_unrecorded_issue_cannot_be_substituted_for_a_missing_one() {
    let team = Team::empty("sqlite");
    let store = team.open(0);
    store.create(&[Change::put("tracker", json!(rules::Tracker::new("PAY")))], &command("initialize")).unwrap();
    import_numbers(&*store, &[1, 9]);
    let snapshot = Snapshot::capture(&*store).unwrap();
    let mut wrong = snapshot.records()["issues/1"].clone();
    wrong["id"] = json!("imported-2");
    wrong["number"] = json!(2);
    store.commit(snapshot.revision(), &[Change::delete("issues/1"), Change::put("issues/2", wrong)], &command("substitution")).unwrap();
    let suspect = Snapshot::capture(&*store).unwrap();
    let status = suspect.inspect("PAY", &who()).unwrap();
    assert!(status.problems.iter().any(|m| m.contains("PAY-2")), "{status:?}");
    let fresh = team.state();
    let new = rules::New { id: uuid::Uuid::new_v4().to_string(), title: "Unpublished".into(), ..rules::New::default() };
    assert!(matches!(rules::create_from_attempt(&fresh, &who(), &new, true).unwrap(), Decision::Refuse(_)));
}
fn seed(team: &Team) {
    let mut previous = json!(rules::Tracker::new("PAY"));
    previous["format"] = json!(2);
    previous.as_object_mut().unwrap().remove("policy");
    populate(team, previous);
}

fn populate(team: &Team, previous: Value) {
    let b = team.open(0);
    b.create(&[Change::put("tracker", previous)], &command("initialize")).unwrap();
    let mut copy = Copy::in_memory();
    let data = json!({
        "milestones":[{"number":1,"title":"Open"},{"number":2,"title":"Complete","closed":"2024-01-03T00:00:00Z"},{"number":3,"title":"All complete but open"}],
        "issues":[
            {"number":1,"title":"Ship","state":"todo","priority":2,"labels":["postponed","cli:main"],"blocked_by":[2],"related":[3],
             "criteria":[{"text":"Proof","done":true}],"links":[{"kind":"other","url":"https://example.invalid/a"}],
             "progress":{"plan":[{"text":"Read","done":true}],"notes":["Saved"],"next":"Review"},
             "comments":[{"by":"anna","at":"2024-01-02T00:00:00Z","text":"ok"}],"created":"2024-01-01T00:00:00Z"},
            {"number":2,"title":"Test","state":"todo","priority":1,"assignee":"anna"},
            {"number":3,"title":"Idea","state":"backlog","priority":0,"related":[1]},
            {"number":4,"title":"Ready","state":"review","milestone":1},
            {"number":5,"title":"Finished","state":"done","milestone":3,"completed":"2024-03-03T00:00:00Z"},
            {"number":6,"title":"Stopped","state":"canceled","canceled":"2024-04-04T00:00:00Z"},
            {"number":7,"title":"Same","state":"duplicate","duplicate_of":5},
            {"number":8,"title":"Package","state":"todo","batch":true,"priority":3},
            {"number":9,"title":"Part","state":"todo","parent":8}
        ]
    });
    let input = rules::read_import(&data.to_string()).unwrap();
    copy.sync(&*b).unwrap();
    let Decision::Change(changes, _) = rules::import(&copy, &who(), &input).unwrap() else { panic!("import fixture") };
    assert!(matches!(b.commit(&copy.revision().unwrap().unwrap(), &changes, &command("seed")).unwrap(), Outcome::Accepted(_)));
    copy.sync(&*b).unwrap();
    let mut issue = copy.records().unwrap()["issues/5"].clone();
    issue["runs"] = json!([{"id":"prior","member":"anna","machine":"m1","started":"2024-02-20T00:00:00Z","ended":"2024-03-01T00:00:00Z","end":"finished","tokens":{"input":4,"cached":3,"output":2}}]);
    issue["history"][0]["future"] = json!({"why":["keep",7]});
    assert!(matches!(b.commit(&copy.revision().unwrap().unwrap(), &[Change::put("issues/5", issue)], &command("history")).unwrap(), Outcome::Accepted(_)));
}

#[test]
fn tr_10_ew_07_ew_08_ew_11_readers_agree_on_flat_labels_milestones_and_allocation() {
    for kind in ["sqlite", "server"] {
        let earlier = Team::empty(kind);
        let fresh = Team::empty(kind);
        seed(&earlier);
        populate(&fresh, json!(rules::Tracker::new("PAY")));
        let mut baseline = None;
        for (t, format) in [(&earlier, 2), (&fresh, 3)] {
            let copy = t.state();
            let records = copy.records().unwrap();
            let tracker = rules::settings(records["tracker"].clone()).unwrap();
            assert_eq!(tracker.format, format);
            let Decision::Nothing(ready) = rules::ready(&copy, &who()).unwrap() else { panic!("read candidates") };
            assert_eq!(ready.into_iter().map(|i| i.number).collect::<Vec<_>>(), [2, 8]);
            let issues = (1..=9).map(|n| serde_json::from_value::<rules::Issue>(records[&format!("issues/{n}")].clone()).unwrap()).collect::<Vec<_>>();
            assert_eq!(issues[0].labels.iter().map(String::as_str).collect::<Vec<_>>(), ["cli:main", "postponed"]);
            assert_eq!(issues[1].assignee.as_deref(), Some("anna"));
            assert_eq!(rules::milestone_progress(&tracker, &issues, 3), (1, 1));
            assert!(tracker.milestone(3).unwrap().closed.is_none() && tracker.milestone(2).unwrap().closed.is_some());
            if let Some(expected) = &baseline {
                assert_eq!(expected, &issues);
            } else {
                baseline = Some(issues);
            }
            let new = rules::New { id: uuid::Uuid::new_v4().to_string(), title: "Next".into(), ..rules::New::default() };
            let Decision::Change(changes, issue) = rules::create(&copy, &who(), &new).unwrap() else { panic!("next after import") };
            assert_eq!(issue.number, 10);
            assert!(matches!(t.open(1).commit(&copy.revision().unwrap().unwrap(), &changes, &command("allocate")).unwrap(), Outcome::Accepted(_)));
            let shared = t.state().records().unwrap();
            assert_eq!(shared["tracker"]["format"], format);
            assert_eq!(shared["tracker"]["next"], 11);
        }
    }
}

#[test]
fn tr_10_ew_08_st_15_an_untyped_mapping_cannot_declare_a_supported_format() {
    let team = Team::empty("sqlite");
    seed(&team);
    let b = team.open(0);
    let s = Snapshot::capture(&*b).unwrap();
    assert!(s.plan("PAY", &who(), 3, &json!({"synthetic":true})).is_err());
    assert_eq!(Snapshot::capture(&*b).unwrap(), s);
}

fn change(backend: &dyn Backend, path: &str, name: &str, value: Value) {
    let s = Snapshot::capture(backend).unwrap();
    let mut record = s.records()[path].clone();
    record[name] = value;
    assert!(matches!(backend.commit(s.revision(), &[Change::put(path, record)], &command("other")).unwrap(), Outcome::Accepted(_)));
}

#[test]
fn ew_07_ew_08_ew_10_ew_11_tr_09_st_14_upgrade_verifies_the_snapshot_and_resumes_after_newer_writes() {
    for kind in ["git", "sqlite", "server"] {
        let team = Team::empty(kind);
        seed(&team);
        let b = team.open(0);
        let s = Snapshot::capture(&*b).unwrap();
        let base = s.inspect("PAY", &who()).unwrap();
        assert_eq!(base.issues, 9);
        assert!(base.problems.is_empty(), "{kind} {:?}", base.problems);
        assert_eq!(base.closed, 3);
        let mapping = json!({"synthetic_policy":{"only_one":["example"]}});
        let plan = s.plan("PAY", &who(), 99, &mapping).unwrap();
        let token = plan.token().to_owned();
        let backup = team.root.0.join("before.json");
        let fault = Faulty { inner: team.open(1), faults: Mutex::new(vec![Fault::ReplyLost, Fault::RequestLost]) };
        let local = || Ok(());
        let modified = s.plan("PAY", &who(), 99, &json!({"synthetic_policy":{"only_one":["changed"]}})).unwrap();
        assert!(modified.apply(&fault, &token, &backup, local).is_err());
        assert!(!backup.exists());
        assert!(plan.apply(&fault, &token, &backup, || Err(trk::storage::Error::Denied("pending work".into()))).is_err());
        assert_eq!(Snapshot::capture(&*b).unwrap(), s);
        assert!(plan.apply(&fault, &token, &backup, local).is_err());
        assert_eq!(Snapshot::capture(&*b).unwrap(), s);
        assert_eq!(fs::metadata(&backup).unwrap().permissions().mode() & 0o777, 0o600);
        let saved = fs::read(&backup).unwrap();
        let original = Snapshot::restore(&backup, &s.digest()).unwrap();
        assert_eq!(original, s);
        fs::write(&backup, b"{}").unwrap();
        assert!(Snapshot::restore(&backup, &s.digest()).is_err());
        assert!(plan.apply(&fault, &token, &backup, local).is_err());
        assert_eq!(fs::read(&backup).unwrap(), b"{}");
        assert_eq!(Snapshot::capture(&*b).unwrap(), s);
        fs::write(&backup, &saved).unwrap();
        let isolated = Team::empty(kind);
        let restored = isolated.open(0);
        restored.create(&original.records().iter().map(|(p, r)| Change::put(p, r.clone())).collect::<Vec<_>>(), &command("restored copy")).unwrap();
        assert_eq!(Snapshot::capture(&*restored).unwrap().records(), s.records());
        let eligible = |t: &Team| {
            let copy = t.state();
            let Decision::Nothing(ready) = rules::ready(&copy, &who()).unwrap() else { panic!("ready candidates") };
            ready.into_iter().map(|issue| issue.number).collect::<Vec<_>>()
        };
        assert_eq!(eligible(&team), vec![2, 8]);
        assert_eq!(eligible(&isolated), eligible(&team));
        let answer = plan.apply(&fault, &token, &backup, local);
        assert!(answer.is_err() || matches!(answer, Ok(Applied::AlreadyStored)), "{kind}: {answer:?}");
        assert!(fault.faults.lock().unwrap().is_empty());
        let after = Snapshot::capture(&*b).unwrap();
        assert_ne!(after.revision(), s.revision());
        assert_eq!(after.records()["tracker"]["format"], 99);
        assert_eq!(after.records()["tracker"]["synthetic_policy"], mapping["synthetic_policy"]);
        for (path, record) in s.records() {
            if path != "tracker" {
                assert_eq!(after.records()[path], *record, "{kind}: {path}");
            } else {
                for (field, old) in record.as_object().unwrap() {
                    if field != "format" {
                        assert_eq!(after.records()[path][field], *old, "{kind}: {field}");
                    }
                }
            }
        }
        let fresh = team.state();
        assert!(matches!(rules::ready(&fresh, &who()).unwrap(), Decision::Refuse(_)));
        assert!(matches!(rules::repair(after.records(), &who(), &rules::Traces::default()).unwrap(), Decision::Refuse(_)));
        change(&*b, "issues/1", "title", json!("Newer work"));
        let latest = Snapshot::capture(&*b).unwrap();
        let resumed = Snapshot::restore(&backup, &s.digest()).unwrap().plan("PAY", &who(), 99, &mapping).unwrap();
        assert_eq!(resumed.apply(&*b, &token, &backup, local).unwrap(), Applied::AlreadyStored);
        assert_eq!(Snapshot::capture(&*b).unwrap(), latest);
        assert_eq!(fs::read(&backup).unwrap(), saved);
    }
}

#[test]
fn ew_09_ew_10_tr_09_tr_13_st_14_upgrade_rejects_stale_preview_and_claims_during_the_write() {
    for kind in ["git", "sqlite", "server"] {
        let team = Team::empty(kind);
        seed(&team);
        let b = team.open(0);
        let other = team.open(1);
        let backup = team.root.0.join("baseline.json");
        let map = json!({"label_groups":[{"name":"Area","labels":["cli:main"]}]});
        let s = Snapshot::capture(&*b).unwrap();
        let plan = s.plan("PAY", &who(), 3, &map).unwrap();
        assert!(s.plan("OTHER", &who(), 3, &map).is_err());
        assert!(s.plan("PAY", &who(), 99, &json!({"next":99})).is_err());
        change(&*other, "issues/2", "title", json!("Changed"));
        let current = Snapshot::capture(&*b).unwrap();
        assert!(plan.apply(&*b, plan.token(), &backup, || Ok(())).is_err());
        assert_eq!(Snapshot::capture(&*other).unwrap(), current);
        let fresh = current.plan("PAY", &who(), 3, &map).unwrap();
        let raced = fresh.apply(&*b, fresh.token(), &backup, || {
            change(&*other, "issues/2", "runs", json!([{"id":"active","member":"ben","machine":"m2","started":"2024-05-01T00:00:00Z"}]));
            Ok(())
        });
        assert!(raced.is_err());
        let held = Snapshot::capture(&*other).unwrap();
        assert_eq!(held.records()["tracker"]["format"], 2);
        assert_eq!(held.records()["issues/2"]["runs"][0]["id"], "active");
        assert!(held.plan("PAY", &who(), 3, &map).is_err());
        assert_eq!(Snapshot::capture(&*b).unwrap(), held);

        change(&*other, "issues/2", "runs", json!([]));
        let current = Snapshot::capture(&*b).unwrap();
        assert!(current.plan("PAY", &who(), 3, &map).is_ok());
    }
}

#[test]
fn ew_08_ew_10_tr_09_st_14_only_additive_settings_with_a_private_backup_can_cross_the_boundary() {
    let team = Team::empty("git");
    seed(&team);
    let b = team.open(0);
    let s = Snapshot::capture(&*b).unwrap();
    let map = json!({"synthetic_policy":true});
    for field in ["key", "format", "next", "members", "labels", "states", "milestones", "finish_state", "moved_to", "upgrades"] {
        assert!(s.plan("PAY", &who(), 99, &json!({(field):null})).is_err(), "{field}");
    }
    for bad in [json!({"":1}), json!([]), json!(false), json!({})] {
        assert!(s.plan("PAY", &who(), 99, &bad).is_err());
    }
    for version in [0, 1, 2] {
        assert!(s.plan("PAY", &who(), version, &map).is_err());
    }
    let plan = s.plan("PAY", &who(), 99, &map).unwrap();
    let backup = team.root.0.join("baseline.json");
    fs::write(&backup, serde_json::to_vec(&s).unwrap()).unwrap();
    fs::set_permissions(&backup, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(plan.apply(&*b, plan.token(), &backup, || Ok(())).is_err());
    fs::set_permissions(&backup, fs::Permissions::from_mode(0o600)).unwrap();
    let link = team.root.0.join("link.json");
    std::os::unix::fs::symlink(&backup, &link).unwrap();
    assert!(plan.apply(&*b, plan.token(), &link, || Ok(())).is_err());
    assert_eq!(Snapshot::capture(&*b).unwrap(), s);
    assert_eq!(plan.apply(&*b, plan.token(), &backup, || Ok(())).unwrap(), Applied::Stored);
    b.compact().unwrap();
    let before = Snapshot::capture(&*b).unwrap();
    assert_eq!(plan.apply(&*b, plan.token(), &backup, || panic!("already stored")).unwrap(), Applied::AlreadyStored);
    assert_eq!(Snapshot::capture(&*b).unwrap(), before);
}

fn preview(d: &Desk, mapping: &Value) -> Value {
    fs::write(d.folder.join("mapping.json"), mapping.to_string()).unwrap();
    let reply = d.ok(&["upgrade", "--map", "mapping.json", "--json"]);
    assert!(reply.len() <= 640 && !reply.contains("Hidden"), "{reply}");
    serde_json::from_str(&reply).unwrap()
}

#[test]
fn tr_11_tr_13_bu_29_a_mapped_preview_can_be_approved_once_and_recovered_after_a_lost_reply() {
    for kind in ["sqlite", "server"] {
        let (world, d) = World::new(kind);
        previous_settings(&world);
        d.ok(&["label", "cli:main", "database", "postponed"]);
        d.ok(&["new", "Hidden name", "--label", "cli:main,database", "--state", "todo"]);
        d.ok(&["new", "Hidden too", "--label", "postponed"]);
        let map = json!({"label_groups":[{"name":"Component","labels":["cli:main","database"]}]});
        let before = current_records(&world);
        let report = preview(&d, &map);
        assert_eq!(report["blocked"], 0, "{report}");
        assert_eq!(report["format"], 2);
        assert_eq!(report["target"], 3);
        assert_eq!(report["label_groups"], 1);
        assert_eq!(report["labels_in_groups"], 2);
        let token = report["token"].as_str().unwrap();
        let short = d.ok(&["upgrade", "--map", "mapping.json"]);
        assert!(short.contains(token) && short.contains("--apply") && short.contains("--backup") && short.len() <= 240, "{short}");
        let backup = world.root.0.join("original.json");
        let apply = ["upgrade", "--map", "mapping.json", "--apply", token, "--backup", backup.to_str().unwrap()];
        fs::write(d.folder.join("mapping.json"), r#"{"label_groups":[]}"#).unwrap();
        d.fails(1, &apply, &["preview"]);
        assert!(!backup.exists());
        assert_eq!(current_records(&world), before);
        fs::write(d.folder.join("mapping.json"), map.to_string()).unwrap();
        crate::retry::unread(&d, &apply);
        let saved = Snapshot::restore(&backup, report["digest"].as_str().unwrap()).unwrap();
        assert_eq!(saved.records()["tracker"], before.1);
        assert_eq!(fs::metadata(&backup).unwrap().permissions().mode() & 0o777, 0o600);
        let after = current_records(&world);
        assert_eq!(after.1["format"], 3);
        assert_eq!(after.1["policy"]["label_groups"]["Component"]["mode"], "multi");
        assert_eq!(after.1["policy"]["issued_numbers"], json!([[1, 2]]));
        let client = world.joins(&d, "ben", "");
        let item: Value = serde_json::from_str(&client.ok(&["show", "1", "--fresh", "--json", "label_groups"])).unwrap();
        assert_eq!(item["label_groups"]["Component"], json!(["cli:main", "database"]));
        assert!(client.ok(&["new", "Newer", "--label", "postponed"]).contains("PAY-3"));
        let latest = current_records(&world);
        let retry = d.ok(&apply);
        assert!(retry.contains("already") && retry.len() <= 160, "{retry}");
        assert_eq!(current_records(&world), latest);
        assert_eq!(Snapshot::restore(&backup, report["digest"].as_str().unwrap()).unwrap(), saved);
        fs::write(&backup, b"{}").unwrap();
        d.fails(1, &apply, &["backup"]);
        assert_eq!(current_records(&world), latest);
    }
}

#[test]
fn tr_11_ew_08_bu_29_tr_14_bu_32_preview_retains_conflicting_closed_assignments_and_reports_each_bad_group() {
    let (world, d) = World::new("sqlite");
    previous_settings(&world);
    d.ok(&["label", "cli:main", "database", "postponed"]);
    d.ok(&["new", "Hidden name", "--label", "cli:main,database"]);
    d.ok(&["set", "1", "--state", "done"]);
    let before = current_records(&world);
    let groups = json!({"label_groups":[
        {"name":"Area","mode":"single","labels":["cli:main","database"]},
        {"name":"area","labels":["postponed"]},
        {"name":"Other","labels":["database","absent"]}]});
    let report = preview(&d, &groups);
    assert!(report["blocked"].as_u64().unwrap() >= 4 && report.get("token").is_none(), "{report}");
    let details = d.ok(&["upgrade", "--map", "mapping.json", "--details"]);
    assert!(!details.contains("Hidden") && ["PAY-1", "Area", "area", "database", "absent"].iter().all(|word| details.contains(word)), "{details}");
    for invalid in [
        r#"{"label_groups":[],"label_groups":[]}"#,
        r#"{"label_groups":[{"name":"A","name":"B","labels":["postponed"]}]}"#,
        r#"{"label_groups":[],"unknown":true}"#,
        r#"{"label_groups":[{"name":"A","mode":"many","labels":[]}]}"#,
        r#"{}"#,
        r#"[[]]"#,
        r#"{"label_groups":[]} {}"#,
        r#"{"label_groups":[["A","multi",["cli:main"]]]}"#,
    ] {
        fs::write(d.folder.join("mapping.json"), invalid).unwrap();
        let (code, reply) = d.run(&["upgrade", "--map", "mapping.json"]);
        assert!(code == 2 && reply.contains("mapping") && reply.contains("line") && reply.len() <= 160, "{reply}");
    }
    for values in [
        json!({"name":"A","labels":["postponed","postponed"]}),
        json!({"name":"postponed","labels":["cli:main"]}),
        json!({"name":"A","labels":["CLI:main"]}),
        json!({"name":"A","labels":[]}),
        json!({"name":"A","mode":"single","labels":["cli:main","database"]}),
    ] {
        let report = preview(&d, &json!({"label_groups":[values]}));
        assert!(report["blocked"] != 0 && report.get("token").is_none(), "{report}");
    }
    assert_eq!(current_records(&world), before);
}

#[test]
fn tr_12_bu_29_a_reviewed_sparse_import_keeps_the_counter_and_allows_only_the_actual_gaps() {
    let (world, d) = World::new("sqlite");
    previous_settings(&world);
    let load = |n| {
        fs::write(d.folder.join("input.json"), json!({"issues":[{"number":n,"title":"Imported","state":"todo"}]}).to_string()).unwrap();
        d.ok(&["import", "input.json"])
    };
    load(1);
    load(9);
    load(999999998);
    let before = current_records(&world);
    for gaps in [json!([]), json!([[2, 8]]), json!([[2, 9], [10, 999999997]]), json!([[10, 999999997], [2, 8]]), json!([[2, 8], [10, 999999998]])] {
        let report = preview(&d, &json!({"label_groups":[],"unused_after_review":gaps}));
        assert!(report["blocked"] != 0 && report.get("token").is_none(), "{report}");
    }
    let report = preview(&d, &json!({"label_groups":[],"unused_after_review":[[2,8],[10,999999997]]}));
    assert_eq!(report["blocked"], 0, "{report}");
    assert_eq!(current_records(&world), before);
    let reply = d.ok(&["upgrade", "--map", "mapping.json", "--apply", report["token"].as_str().unwrap(), "--backup", "original.json", "--json"]);
    let found: Value = serde_json::from_str(&reply).unwrap();
    assert!(reply.len() <= 160 && found["outcome"] == "stored" && found["format"] == 3, "{reply}");
    let settings = current_records(&world).1;
    assert_eq!(settings["next"], 999999999);
    assert_eq!(settings["policy"]["issued_numbers"], json!([[1, 1], [9, 9], [999999998, 999999998]]));
    load(8);
    assert!(d.ok(&["new", "Next"]).contains("PAY-999999999"));
}

#[test]
fn tr_12_rp_15_a_prior_record_overrides_even_an_explicit_declaration_of_a_gap() {
    for kind in ["sqlite", "server"] {
        let (world, d) = World::new(kind);
        previous_settings(&world);
        d.ok(&["new", "Hidden name"]);
        d.ok(&["new", "Survivor"]);
        d.ok(&["show", "1", "--fresh"]);
        tamper(&world, "issues/1", |_| None);
        let before = current_records(&world);
        // Neither the fresh clone nor the refreshed SQLite copy can rely on a previously visible issue.
        let clone = if kind == "sqlite" {
            d.ok(&["ls", "--fresh"]);
            d
        } else {
            world.joins(&d, "ben", "")
        };
        let report = preview(&clone, &json!({"label_groups":[],"unused_after_review":[[1,1]]}));
        assert!(report["blocked"] != 0 && report.get("token").is_none(), "{kind} {report}");
        let detail = clone.ok(&["upgrade", "--map", "mapping.json", "--details"]);
        assert!(detail.contains("PAY-1") && detail.contains("doctor") && !detail.contains("Hidden"), "{detail}");
        assert_eq!(current_records(&world), before);
    }
}

#[test]
fn tr_11_tr_12_tr_13_a_mapping_cannot_hide_work_shared_after_preview_or_overwrite_legacy_extensions() {
    let (world, d) = World::new("sqlite");
    previous_settings(&world);
    d.ok(&["new", "Hidden name", "--state", "todo"]);
    let map = json!({"label_groups":[]});
    let approval = preview(&d, &map);
    let token = approval["token"].as_str().unwrap();
    let apply = ["upgrade", "--map", "mapping.json", "--apply", token, "--backup", "before.json"];
    let before = current_records(&world);
    let unchanged = ["set", "1", "--title", "Hidden name"];
    crate::retry::unread(&d, &unchanged);
    d.fails(1, &apply, &["interrupted"]);
    assert_eq!(current_records(&world), before);
    assert!(!d.folder.join("before.json").exists());
    d.ok(&unchanged);
    d.ok(&["next", "1"]);
    let after = current_records(&world);
    d.fails(1, &apply, &["preview"]);
    assert_eq!(current_records(&world), after);
    assert!(!d.folder.join("before.json").exists());
    d.ok(&["release", "1"]);
    for key in ["policy", "upgrades"] {
        tamper(&world, "tracker", |s| {
            let mut original: Value = serde_json::from_str(&s).unwrap();
            original.as_object_mut().unwrap().remove("policy");
            original[key] = json!({"earlier":"metadata"});
            Some(original.to_string())
        });
        let before = current_records(&world);
        let report = preview(&d, &map);
        assert!(report["blocked"] != 0 && report.get("token").is_none(), "{report}");
        assert_eq!(current_records(&world), before);
    }
}

#[test]
fn tr_11_tr_13_ew_07_ew_08_ew_10_ew_11_readers_agree_after_interruption_and_mapped_recovery() {
    for kind in ["git", "sqlite", "server"] {
        let team = Team::empty(kind);
        seed(&team);
        let source = team.open(0);
        let s = Snapshot::capture(&*source).unwrap();
        let mapping = json!({"label_groups":[{"name":"Area","labels":["cli:main"]}]});
        let plan = s.plan("PAY", &who(), 3, &mapping).unwrap();
        let token = plan.token();
        let backup = team.root.0.join("original.json");
        let fault = Faulty { inner: team.open(1), faults: Mutex::new(vec![Fault::ReplyLost, Fault::RequestLost]) };
        assert!(plan.apply(&fault, token, &backup, || Ok(())).is_err());
        assert_eq!(Snapshot::capture(&*source).unwrap(), s);
        let original = Snapshot::restore(&backup, &s.digest()).unwrap();
        assert_eq!(original, s);
        let isolated = Team::empty(kind);
        isolated.open(0).create(&original.records().iter().map(|(p, r)| Change::put(p, r.clone())).collect::<Vec<_>>(), &command("restore")).unwrap();
        let retry = original.plan("PAY", &who(), 3, &mapping).unwrap();
        let answer = retry.apply(&fault, token, &backup, || Ok(()));
        assert!(answer.is_err() || matches!(answer, Ok(Applied::AlreadyStored)), "{kind}: {answer:?}");
        assert!(fault.faults.lock().unwrap().is_empty());
        let after = Snapshot::capture(&*source).unwrap();
        let mut expected = s.records().clone();
        let row = expected.get_mut("tracker").unwrap();
        row["format"] = json!(3);
        row["policy"] = json!({"issued_numbers":[[1,9]],"label_groups":{"Area":{"mode":"multi","labels":["cli:main"]}}});
        row["upgrades"] = json!([token]);
        assert_eq!(after.records(), &expected);
        // A repair prepared by another client before the transition still carries the old settings.
        let stale = source.commit(s.revision(), &[Change::put("tracker", s.records()["tracker"].clone())], &command("older repair")).unwrap();
        assert_eq!(stale, Outcome::Stale);
        assert!(
            matches!(rules::repair(after.records(),&who(),&rules::Traces::default()).unwrap(),Decision::Nothing(found) if found.left.is_empty()&&found.repaired.is_empty())
        );
        assert_eq!(Snapshot::capture(&*source).unwrap(), after);
        for client in [&isolated, &team] {
            let copy = client.state();
            let records = copy.records().unwrap();
            let t = rules::settings(records["tracker"].clone()).unwrap();
            let Decision::Nothing(ready) = rules::ready(&copy, &who()).unwrap() else { panic!("ready candidates") };
            assert_eq!(ready.into_iter().map(|i| i.number).collect::<Vec<_>>(), [2, 8]);
            let items = (1..=9).map(|n| serde_json::from_value::<rules::Issue>(records[&format!("issues/{n}")].clone()).unwrap()).collect::<Vec<_>>();
            assert_eq!(items[1].assignee.as_deref(), Some("anna"));
            assert!(items[0].blocked_by.contains(&2));
            assert_eq!(rules::milestone_progress(&t, &items, 3), (1, 1));
            assert!(t.milestone(3).unwrap().closed.is_none() && t.milestone(2).unwrap().closed.is_some());
            let next = rules::New { id: uuid::Uuid::new_v4().to_string(), title: "Newer".into(), ..rules::New::default() };
            let Decision::Change(changes, issue) = rules::create(&copy, &who(), &next).unwrap() else { panic!("create") };
            assert_eq!(issue.number, 10);
            assert!(matches!(
                client.open(1).commit(&copy.revision().unwrap().unwrap(), &changes, &command("write after migration")).unwrap(),
                Outcome::Accepted(_)
            ));
        }
        source.compact().unwrap();
        let latest = Snapshot::capture(&*source).unwrap();
        assert_eq!(retry.apply(&*source, token, &backup, || panic!("already stored")).unwrap(), Applied::AlreadyStored);
        assert_eq!(Snapshot::capture(&*source).unwrap(), latest);
    }
}

#[test]
fn tr_12_tr_13_bu_29_a_local_interruption_after_preview_requires_reconciliation_before_backup() {
    let (world, d) = World::new("sqlite");
    previous_settings(&world);
    d.ok(&["new", "Hidden name"]);
    let map = json!({"label_groups":[]});
    let approval = preview(&d, &map);
    let unchanged = ["set", "1", "--title", "Hidden name"];
    crate::retry::unread(&d, &unchanged);
    let before = current_records(&world);
    let report = preview(&d, &map);
    assert_eq!(report["digest"], approval["digest"]);
    assert!(report["blocked"] != 0 && report.get("token").is_none(), "{report}");
    let apply = ["upgrade", "--map", "mapping.json", "--apply", approval["token"].as_str().unwrap(), "--backup", "original.json"];
    d.fails(1, &apply, &["interrupted"]);
    assert!(!d.folder.join("original.json").exists());
    assert_eq!(current_records(&world), before);
    d.ok(&unchanged);
    assert!(d.ok(&apply).contains("3"));
    let after = current_records(&world);
    fs::rename(d.folder.join("original.json"), d.folder.join("renamed.json")).unwrap();
    d.fails(1, &apply, &["backup"]);
    assert!(!d.folder.join("original.json").exists());
    assert_eq!(current_records(&world), after);
}

#[test]
fn tr_12_a_link_to_an_unused_number_is_a_contradiction_even_when_there_is_no_other_evidence() {
    let (world, d) = World::new("sqlite");
    previous_settings(&world);
    fs::write(d.folder.join("input.json"), json!({"issues":[{"number":9,"title":"Hidden","state":"todo"}]}).to_string()).unwrap();
    d.ok(&["import", "input.json"]);
    let map = json!({"label_groups":[],"unused_after_review":[[1,8]]});
    assert_eq!(preview(&d, &map)["blocked"], 0);
    tamper(&world, "issues/9", |s| {
        let mut row: Value = serde_json::from_str(&s).unwrap();
        row["blocked_by"] = json!([8]);
        Some(row.to_string())
    });
    let before = current_records(&world);
    let report = preview(&d, &map);
    assert!(report["blocked"] != 0 && report.get("token").is_none(), "{report}");
    assert_eq!(current_records(&world), before);
}

#[test]
fn tr_11_tr_12_tr_13_bu_29_a_second_clone_rechecks_local_evidence_even_with_a_valid_shared_approval() {
    let (world, anna) = World::new("server");
    previous_settings(&world);
    anna.ok(&["new", "Lost"]);
    anna.ok(&["new", "Retained"]);
    anna.ok(&["show", "1", "--fresh"]);
    // Only Anna's earlier copy retains positive evidence. An ordinary deletion would leave a marker in shared storage.
    rusqlite::Connection::open(tracker_file(&world)).unwrap().execute("DELETE FROM records WHERE path = 'issues/1'", []).unwrap();
    let at = current_records(&world);
    let mapping = json!({"label_groups":[],"unused_after_review":[[1,1]]});
    let ben = world.joins(&anna, "ben", "");
    let copies = ben.home.join("data/trk/copies");
    assert!(!copies.exists());
    let report = preview(&ben, &mapping);
    let token = report["token"].as_str().unwrap_or_else(|| panic!("{report}"));
    assert!(!copies.exists(), "a preview must not create a new copy");
    let file = anna.folder.join("mapping.json");
    fs::write(file, mapping.to_string()).unwrap();
    let apply = ["upgrade", "--map", "mapping.json", "--apply", token, "--backup", "original.json"];
    anna.fails(1, &apply, &["PAY-1", "doctor"]);
    assert_eq!(current_records(&world), at);
    assert!(!anna.folder.join("original.json").exists());
    assert!(preview(&anna, &mapping)["blocked"] != 0);
}

#[test]
fn tr_11_tr_12_a_mapping_cannot_silently_change_a_counter_or_a_compatible_current_format() {
    let (world, d) = World::new("sqlite");
    let empty = json!({"label_groups":[]});
    let current = current_records(&world);
    let blocked = preview(&d, &empty);
    assert!(blocked["blocked"] != 0 && blocked.get("token").is_none(), "{blocked}");
    assert_eq!(current_records(&world), current);
    previous_settings(&world);
    let initial = preview(&d, &empty);
    assert_eq!(initial["blocked"], 0, "{initial}");
    tamper(&world, "tracker", |s| {
        let mut settings: Value = serde_json::from_str(&s).unwrap();
        settings["next"] = json!(4);
        Some(settings.to_string())
    });
    let altered = current_records(&world);
    let report = preview(&d, &json!({"label_groups":[],"unused_after_review":[[1,3]]}));
    assert!(report["blocked"] != 0 && report.get("token").is_none(), "{report}");
    assert_eq!(current_records(&world), altered);
}

#[test]
fn tr_11_a_group_must_not_shadow_unregistered_assignments_in_legacy_data() {
    let (world, d) = World::new("sqlite");
    previous_settings(&world);
    d.ok(&["label", "database"]);
    d.ok(&["new", "Hidden name", "--label", "database"]);
    let mapping = json!({"label_groups":[{"name":"Area","labels":["database"]}]});
    assert_eq!(preview(&d, &mapping)["blocked"], 0);
    for values in [json!(["Area"]), json!(["Database"]), json!(["database", "database"])] {
        tamper(&world, "issues/1", |s| {
            let mut issue: Value = serde_json::from_str(&s).unwrap();
            issue["labels"] = values;
            Some(issue.to_string())
        });
        let before = current_records(&world);
        let report = preview(&d, &mapping);
        assert!(report["blocked"] != 0 && report.get("token").is_none(), "{report}");
        let reasons = d.ok(&["upgrade", "--map", "mapping.json", "--details"]);
        assert!(reasons.contains("PAY-1") && reasons.contains("label") && !reasons.contains("Hidden"), "{reasons}");
        assert_eq!(current_records(&world), before);
    }
}

#[test]
fn tr_12_rp_15_bu_29_a_retained_deletion_blocks_even_a_freshly_approved_gap() {
    for kind in ["sqlite", "server"] {
        let (world, d) = World::new(kind);
        previous_settings(&world);
        fs::write(d.folder.join("input.json"), json!({"issues":[{"number":2,"title":"Imported","state":"todo"}]}).to_string()).unwrap();
        d.ok(&["import", "input.json"]);
        let map = json!({"label_groups":[],"unused_after_review":[[1,1]]});
        let before = preview(&d, &map);
        let token = before["token"].as_str().unwrap();
        // RP-11. The row can be restored without changing any record returned by a complete sync.
        let file = rusqlite::Connection::open(tracker_file(&world)).unwrap();
        file.execute("INSERT INTO records (path, record, n) SELECT 'issues/1', NULL, max(n) FROM commands", []).unwrap();
        let (code, reply) = d.run(&["upgrade", "--map", "mapping.json", "--apply", token, "--backup", "original.json"]);
        assert!(code == 1 && reply.contains("PAY-1") && reply.contains("doctor"), "{code} {reply}");
        assert!(reply.len() < 200);
        assert!(!d.folder.join("original.json").exists());
        assert_eq!(current_records(&world).1["format"], 2);
        let new = preview(&d, &map);
        assert!(new["blocked"] != 0 && new.get("token").is_none(), "{kind} {new}");
    }
}

#[test]
fn tr_12_rp_15_a_removed_relationship_still_reserves_its_target_without_backend_history() {
    let (world, anna) = World::new("server");
    previous_settings(&world);
    anna.ok(&["new", "Lost"]);
    anna.ok(&["new", "Stays"]);
    anna.ok(&["set", "2", "--blocked-by", "1"]);
    anna.ok(&["set", "2", "--not-blocked-by", "1"]);
    let file = rusqlite::Connection::open(tracker_file(&world)).unwrap();
    file.execute("DELETE FROM records WHERE path = 'issues/1'", []).unwrap();
    let ben = world.joins(&anna, "ben", "");
    let report = preview(&ben, &json!({"label_groups":[],"unused_after_review":[[1,1]]}));
    assert!(report["blocked"] != 0 && report.get("token").is_none(), "{report}");
    ben.fails(1, &["doctor"], &["PAY-1", "restore"]);
    assert_eq!(current_records(&world).1["format"], 2);
}

#[test]
fn tr_12_rp_15_relation_history_checks_both_ends_and_ignores_unrelated_numbers() {
    let (world, anna) = World::new("server");
    previous_settings(&world);
    fs::write(anna.folder.join("input.json"), json!({"issues":[{"number":9,"title":"Stays","state":"todo"}]}).to_string()).unwrap();
    anna.ok(&["import", "input.json"]);
    let ben = world.joins(&anna, "ben", "");
    let mapping = json!({"label_groups":[],"unused_after_review":[[1,8]]});
    for (field, from, to, linked) in [
        ("parent", json!(1), Value::Null, true),
        ("blocked_by", json!([]), json!([2]), true),
        ("duplicate_of", Value::Null, json!(3), true),
        ("related", json!([4, 5]), json!([]), true),
        ("priority", json!(2), json!(1), false),
        ("milestone", json!(1), json!(2), false),
        ("description", json!("PAY-1"), Value::Null, false),
    ] {
        tamper(&world, "issues/9", |s| {
            let mut r: Value = serde_json::from_str(&s).unwrap();
            let e = &mut r["history"][0];
            e["field"] = json!(field);
            e["from"] = from;
            e["to"] = to;
            Some(r.to_string())
        });
        let report = preview(&ben, &mapping);
        assert_eq!(report.get("token").is_none(), linked, "{field}: {report}");
    }
}

fn unannounced_title(world: &World) {
    let file = rusqlite::Connection::open(tracker_file(world)).unwrap();
    file.execute("UPDATE records SET record = json_set(record, '$.title','Approved') WHERE path = 'issues/1'", []).unwrap();
}

#[test]
fn tr_11_ew_11_rp_11_bu_29_same_revision_disagreement_requires_inspection_before_approval() {
    let (world, anna) = World::new("server");
    previous_settings(&world);
    anna.ok(&["new", "Hidden name"]);
    anna.ok(&["show", "1", "--fresh"]);
    unannounced_title(&world);
    let mapping = json!({"label_groups":[]});
    let report = preview(&anna, &mapping);
    assert!(report.get("token").is_none() && report["blocked"] != 0, "{report}");
    let reason = anna.ok(&["upgrade", "--map", "mapping.json", "--details"]);
    assert!(reason.contains("PAY-1") && reason.contains("doctor") && !reason.contains("Hidden") && !reason.contains("Approved"), "{reason}");
    let ben = world.joins(&anna, "ben", "");
    let approval = preview(&ben, &mapping);
    let token = approval["token"].as_str().unwrap();
    anna.fails(1, &["upgrade", "--map", "mapping.json", "--apply", token, "--backup", "original.json"], &["PAY-1", "doctor"]);
    assert!(!anna.folder.join("original.json").exists());
    anna.ok(&["doctor", "--repair"]);
    assert_eq!(preview(&anna, &mapping)["blocked"], 0);
}

#[test]
fn tr_11_ew_11_rp_11_st_14_a_warm_peer_cannot_undo_an_approved_record_on_first_write() {
    let (world, anna) = World::new("server");
    previous_settings(&world);
    anna.ok(&["new", "Old"]);
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["show", "1", "--fresh"]);
    unannounced_title(&world);
    let claire = world.joins(&anna, "claire", "");
    let mapping = json!({"label_groups":[]});
    let approval = preview(&claire, &mapping);
    let token = approval["token"].as_str().unwrap();
    claire.ok(&["upgrade", "--map", "mapping.json", "--apply", token, "--backup", "original.json"]);
    assert!(ben.ok(&["show", "1", "--fresh"]).contains("Approved"));
    anna.ok(&["comment", "1", "New comment"]);
    let observed = claire.ok(&["show", "1", "--comments", "--fresh"]);
    assert!(observed.contains("New comment") && observed.contains("Approved"), "{observed}");
}
