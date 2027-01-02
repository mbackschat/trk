//! Milestones, `docs/specs/issues.md#milestones`.

use crate::cli::{Desk, World};

fn start(desk: &Desk) {
    desk.ok(&["milestone", "Refunds work", "--description", "Proof: a refund in USD."]);
    desk.ok(&["milestone", "Export"]);
    for title in ["one", "two", "three"] {
        desk.ok(&["new", title, "--milestone", "m1", "--state", "todo"]);
    }
}

#[test]
fn cl_26_repeating_a_title_does_not_read_an_intervening_milestone_description() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    let create = ["milestone", "Refunds"];
    crate::retry::unread(&anna, &create);
    ben.ok(&["milestone", "1", "--description", "EUR"]);
    let receipt = anna.ok(&create);
    assert!(!receipt.contains("EUR"));
    let (code, refusal) = anna.run(&["milestone", "1", "--description", "JPY"]);
    assert!(code == 1 && refusal.contains("EUR") && receipt.len() + refusal.len() <= 280, "{receipt}{refusal}");
}

#[test]
fn cl_26_repeating_an_edit_does_not_read_an_intervening_milestone_description() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["milestone", "Refunds"]);
    let edit = ["milestone", "1", "--description", "USD"];
    crate::retry::unread(&anna, &edit);
    ben.ok(&["milestone", "1"]);
    ben.ok(&["milestone", "1", "--description", "EUR"]);
    assert!(!anna.ok(&edit).contains("EUR"));
    anna.fails(1, &["milestone", "1", "--description", "JPY"], &["EUR"]);
}

#[test]
fn mi_01_an_issue_belongs_to_one_milestone() {
    for kind in ["sqlite", "server"] {
        let (_world, anna) = World::new(kind);
        start(&anna);
        assert!(anna.ok(&["show", "1"]).contains("milestone M1 Refunds work"));
        // By its title too, and only one at a time.
        assert!(anna.ok(&["set", "1", "2", "--milestone", "export"]).contains("milestone M2 Export"));
        assert_eq!(anna.ok(&["ls", "--milestone", "M2"]).lines().count(), 2);
        assert_eq!(anna.ok(&["ls", "--milestone", "none"]), "no issue matches\n");
        anna.ok(&["set", "1", "--milestone", "none"]);
        assert!(!anna.ok(&["show", "1"]).contains("milestone"));
        // The parts of an issue belong where it belongs.
        assert!(anna.ok(&["new", "part", "--parent", "2"]).contains("milestone M2 Export"));
        anna.fails(1, &["set", "1", "--milestone", "M7"], &["unknown milestone \"M7\"", "M1 Refunds work", "M2 Export"]);
        assert_eq!(anna.ok(&["show", "2", "--json", "milestone"]), "{\"milestone\":\"M2\"}\n");
        assert!(anna.ok(&["show", "2", "--markdown"]).contains("| Milestone | M2 Export |"));
    }
}

#[test]
fn mi_02_progress_counts_what_is_left_to_do() {
    let (_world, anna) = World::new("sqlite");
    start(&anna);
    anna.ok(&["set", "1", "--state", "done"]);
    // What was dropped is neither done nor left.
    anna.ok(&["set", "2", "--state", "canceled"]);
    assert_eq!(anna.ok(&["milestone"]), "M1 1/2  Refunds work\nM2 0/0  Export\n");
    assert_eq!(anna.ok(&["milestone", "M1"]), "M1 1/2  Refunds work\nProof: a refund in USD.\nPAY-3 Todo  three\n");
    let figures = anna.ok(&["stats", "--by", "milestone"]);
    assert!(figures.contains("M1 Refunds work: 1 finished"), "{figures}");
    assert!(anna.ok(&["stats", "--milestone", "M2"]).contains("0 created, 0 finished"));
    assert!(anna.ok(&["milestone", "--markdown"]).contains("| M1 | 1/2 | Refunds work |"));
    let found: serde_json::Value = serde_json::from_str(&anna.ok(&["milestone", "--json"])).unwrap();
    assert_eq!((&found[0]["name"], &found[0]["done"], &found[0]["issues"]), (&"M1".into(), &1.into(), &2.into()));
}

#[test]
fn mi_03_a_milestone_closes_when_nothing_is_open() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    start(&anna);
    anna.fails(1, &["milestone", "M1", "--close"], &["PAY-1, PAY-2, PAY-3"]);
    anna.ok(&["set", "1", "2", "--state", "done"]);
    anna.ok(&["set", "3", "--milestone", "M2"]);
    anna.ok(&["milestone", "M1", "--close"]);
    assert!(!anna.ok(&["milestone"]).contains("M1"));
    assert!(anna.ok(&["milestone", "--all"]).contains("M1 2/2 closed  Refunds work"));
    anna.fails(1, &["set", "3", "--milestone", "M1"], &["M1 is closed", "--reopen"]);
    // An issue that comes back brings its milestone back, or it would be open where nobody looks.
    anna.ok(&["set", "1", "--state", "todo"]);
    assert!(anna.ok(&["milestone"]).contains("M1 1/2  Refunds work"));
}

#[test]
fn mi_04_milestones_can_be_changed_and_are_not_created_twice() {
    let (_world, anna) = World::new("sqlite");
    start(&anna);
    assert_eq!(anna.ok(&["milestone", "refunds WORK"]), "M1 0/3  Refunds work\n", "a repeated command");
    anna.fails(1, &["milestone", "Refunds work", "--description", "other"], &["M1", "already"]);
    anna.ok(&["milestone", "M1", "--title", "Refunds", "--description", "- a list"]);
    assert!(anna.ok(&["milestone", "M1"]).starts_with("M1 0/3  Refunds\n- a list\n"));
    anna.fails(1, &["milestone", "M1", "--title", "Export"], &["M2", "already"]);
    anna.fails(1, &["milestone", "M9"], &["unknown milestone"]);
    anna.fails(2, &["milestone", "--close"], &["which"]);
}

/// The review of 2026-12-28: a number could mean two milestones, and texts replaced each other unread.
#[test]
fn mi_05_a_milestone_is_never_mistaken_for_another() {
    let (world, anna) = World::new("server");
    anna.ok(&["milestone", "Refunds", "--description", "original"]);
    anna.ok(&["milestone", "Receipts work"]);
    anna.fails(1, &["milestone", "M1", "--title", "M2"], &["title in words"]);
    anna.fails(1, &["milestone", "M1", "--title", "M2 Receipts"], &["title in words"]);
    // As it is printed everywhere.
    anna.ok(&["new", "x", "--milestone", "M2 Receipts work"]);
    assert!(anna.ok(&["show", "1"]).contains("milestone M2"));
    anna.fails(1, &["milestone", "M2 Other goal", "--description", "x"], &["M2", "Receipts work"]);
    anna.fails(1, &["set", "1", "--milestone", "M1 Receipts work"], &["M1", "Refunds"]);
    assert_eq!(anna.ok(&["milestone"]).lines().count(), 2);
    // Read, changed by somebody else, and replaced.
    anna.ok(&["milestone", "M1"]);
    let ben = world.joins(&anna, "ben", "");
    ben.fails(1, &["milestone", "M1", "--description", "unread"], &["original"]);
    ben.ok(&["milestone", "M1", "--description", "long proof"]);
    anna.fails(1, &["milestone", "M1", "--description", "mine"], &["long proof"]);
    anna.ok(&["milestone", "M1", "--description", "long proof, mine"]);
    // One that is younger than the local copy.
    ben.ok(&["milestone", "New goal"]);
    assert!(anna.ok(&["milestone", "M3"]).contains("New goal"));
}

#[test]
fn mi_06_lists_follow_closure_and_not_progress() {
    for kind in ["sqlite", "server"] {
        let (_world, anna) = World::new(kind);
        let anna = anna.person();
        assert_eq!(anna.ok(&["milestone", "--state", "closed"]), "no closed milestones\n");
        assert_eq!(anna.ok(&["milestone", "--state", "closed", "--json"]), "[]\n");
        start(&anna);
        anna.ok(&["set", "1", "2", "3", "--state", "done"]);
        // Everything is finished, but nobody has closed it.
        assert_eq!(anna.ok(&["milestone", "--state", "open"]), anna.ok(&["milestone"]));
        assert_eq!(anna.ok(&["milestone", "--state", "closed"]), "no closed milestones\n");
        anna.ok(&["milestone", "M1", "--close"]);
        let all = anna.ok(&["milestone", "--all"]);
        assert_eq!(anna.ok(&["milestone", "--state", "closed"]), "M1 3/3 closed  Refunds work\n");
        assert_eq!(anna.ok(&["milestone", "--state", "open"]), "M2 0/0  Export\n");
        let table = anna.ok(&["milestone", "--state", "closed", "--markdown"]);
        assert!(table.contains("| M1 | 3/3 closed | Refunds work |") && !table.contains("M2"), "{table}");
        let json: serde_json::Value = serde_json::from_str(&anna.ok(&["milestone", "--state", "closed", "--json"])).unwrap();
        assert!(json.as_array().unwrap().len() == 1 && json[0]["name"] == "M1", "{json}");
        for wrong in [&["Export", "--state", "closed"][..], &["--state", "closed", "--all"], &["--state", "closed", "--close"], &["--state", "done"]] {
            anna.fails(2, &[&["milestone"], wrong].concat(), &["--state"]);
        }
        assert_eq!(anna.ok(&["milestone", "--all"]), all, "a filter changes nothing");
        anna.ok(&["set", "1", "--state", "todo"]);
        assert_eq!(anna.ok(&["milestone", "--state", "closed"]), "no closed milestones\n");
    }
}

#[test]
fn mi_08_a_date_and_an_order_belong_to_the_milestone_and_cost_nothing_without() {
    let (_world, anna) = World::new("sqlite");
    start(&anna);
    let plain = (anna.ok(&["milestone"]), anna.ok(&["milestone", "--json"]));
    assert_eq!(plain.0, "M1 0/3  Refunds work\nM2 0/0  Export\n");
    assert!(!plain.1.contains("due") && !plain.1.contains("archived") && !plain.1.contains("removed"));
    // One call for everything about one milestone.
    let reply = anna.ok(&["milestone", "M2", "--due", "2020-02-28", "--before", "M1", "--title", "Exports"]);
    assert!(reply.starts_with("M2 0/0  Exports (due 2020-02-28, ") && reply.ends_with(" days over)\n"), "{reply}");
    assert!(anna.ok(&["milestone"]).starts_with("M2 0/0  Exports"));
    assert!(anna.ok(&["milestone", "--json"]).starts_with("[{\"closed\":null,\"description\":\"\",\"done\":0,\"due\":\"2020-02-28\""));
    anna.fails(1, &["milestone", "M2", "--due", "2020-02-30"], &["no date"]);
    anna.fails(1, &["milestone", "M2", "--before", "M9"], &["unknown milestone"]);
    anna.fails(1, &["milestone", "M2", "--before", "M2"], &["before itself"]);
    assert_eq!(anna.ok(&["milestone", "Later", "--due", "2999-01-01"]).split(", in").next().unwrap(), "M3 0/0  Later (due 2999-01-01");
    anna.ok(&["milestone", "M2", "--due", "none", "--before", "none"]);
    let names: Vec<_> = anna.ok(&["milestone"]).lines().map(|line| line[..2].to_owned()).collect();
    assert_eq!(names, ["M1", "M3", "M2"]);
    // Whoever has chosen an order does not lose it to an import.
    let file = serde_json::json!({"milestones": [{"number": 9, "title": "Imported", "due": "2999-02-01"}]});
    std::fs::write(anna.folder.join("in.json"), file.to_string()).unwrap();
    anna.ok(&["import", "in.json"]);
    let names: Vec<_> = anna.ok(&["milestone"]).lines().map(|line| line[..2].to_owned()).collect();
    assert_eq!(names, ["M1", "M3", "M2", "M9"]);
}

#[test]
fn mi_09_an_archived_milestone_is_out_of_the_way_and_comes_back_with_its_work() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    start(&anna);
    anna.fails(1, &["milestone", "M1", "--archive"], &["still has open issues", "PAY-1, PAY-2, PAY-3"]);
    anna.ok(&["set", "1", "2", "3", "--state", "done"]);
    assert_eq!(anna.ok(&["milestone", "M1", "--archive"]), "M1 3/3 archived  Refunds work\n");
    for list in [&["milestone"][..], &["milestone", "--state", "closed"], &["status"]] {
        assert!(!anna.ok(list).contains("Refunds work"), "{list:?}");
    }
    assert!(anna.ok(&["milestone", "--all"]).contains("M1 3/3 archived"));
    assert!(anna.ok(&["show", "1"]).contains("milestone M1 Refunds work") && anna.ok(&["ls", "--all", "--milestone", "M1", "--count"]).starts_with('3'));
    assert_eq!(anna.ok(&["milestone", "M1", "--restore"]), "M1 3/3 closed  Refunds work\n");
    anna.ok(&["milestone", "M1", "--archive"]);
    anna.ok(&["set", "2", "--state", "todo"]);
    assert!(anna.ok(&["milestone"]).contains("M1 2/3  Refunds work"), "open work brings it back");
}

#[test]
fn mi_10_removing_a_milestone_needs_a_decision_about_its_issues() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let anna = anna.person();
        let ben = world.joins(&anna, "ben", "");
        start(&anna);
        anna.ok(&["set", "3", "--state", "done"]);
        anna.fails(1, &["milestone", "M1", "--remove"], &["M1 has 3 issues, 2 of them open", "--issues keep", "--issues clear", "--issues M2"]);
        anna.fails(2, &["milestone", "M1", "--issues", "clear"], &["--remove"]);
        // Its issues still name it, but nothing new comes in.
        assert_eq!(anna.ok(&["milestone", "M1", "--remove", "--issues", "keep"]), "M1 1/3 removed  Refunds work\n");
        assert!(!anna.ok(&["milestone"]).contains("M1") && anna.ok(&["show", "1"]).contains("milestone M1 Refunds work"));
        anna.fails(1, &["new", "Late", "--milestone", "M1"], &["M1 was removed", "--restore"]);
        anna.fails(1, &["milestone", "M1", "--reopen"], &["M1 was removed", "--restore"]);
        // Its title is free again, its number is not.
        assert!(anna.ok(&["milestone", "Refunds work"]).starts_with("M3 0/0"));
        anna.fails(1, &["milestone", "M1", "--restore"], &["M3 has the title Refunds work now"]);
        anna.ok(&["milestone", "M3", "--remove"]);
        assert_eq!(anna.ok(&["milestone", "M1", "--restore"]), "M1 1/3  Refunds work\n");
        // The reply was lost, and somebody has decided something else since.
        let remove = ["milestone", "M1", "--remove", "--issues", "M2"];
        crate::retry::unread(&anna, &remove);
        assert_eq!(ben.ok(&["ls", "--all", "--milestone", "M2", "--fresh", "--json", "number"]).matches("number").count(), 3);
        ben.ok(&["set", "2", "--milestone", "none"]);
        assert!(anna.ok(&remove).contains("M1 0/0 removed"));
        assert!(!anna.ok(&["show", "2"]).contains("milestone"));
        anna.ok(&["milestone", "M2", "--remove", "--issues", "clear"]);
        assert!(anna.ok(&["ls", "--all", "--has", "milestone", "--count"]).starts_with('0'));
        assert!(anna.ok(&["show", "3", "--history"]).contains("milestone 2"), "the history keeps where it was");
        assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    }
}

#[test]
fn bu_59_a_milestone_leaves_with_all_its_issues_in_one_publication() {
    let (world, anna) = World::new("git");
    let anna = anna.person();
    start(&anna);
    let count = || crate::kit::git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).parse::<u32>().unwrap();
    let before = count();
    anna.ok(&["milestone", "M1", "--remove", "--issues", "M2"]);
    assert_eq!(count(), before + 1);
}

/// Work in three milestones, created and prioritized against their order.
fn schedule(kind: &'static str) -> (World, Desk) {
    let (world, desk) = World::new(kind);
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    for title in ["Later", "First", "Second"] {
        person.ok(&["milestone", title]);
    }
    person.ok(&["milestone", "M1", "--before", "none"]);
    for (title, milestone, priority) in
        [("Loose", "none", "high"), ("Big", "M1", "high"), ("Next", "M3", "high"), ("Small", "M2", "low"), ("Fix", "M2", "medium")]
    {
        person.ok(&["new", title, "--milestone", milestone, "--priority", priority, "--state", "todo"]);
    }
    (world, person)
}

fn ready(desk: &Desk) -> Vec<u64> {
    let found: serde_json::Value = serde_json::from_str(&desk.ok(&["ls", "--fresh", "--ready", "--json", "number"])).unwrap();
    found.as_array().unwrap().iter().map(|issue| issue["number"].as_u64().unwrap()).collect()
}

#[test]
fn mi_11_work_follows_the_order_of_the_milestones_only_if_a_person_wants_it() {
    for kind in ["sqlite", "server"] {
        let (world, person) = schedule(kind);
        assert_eq!(ready(&person), [1, 2, 3, 5, 4]);
        let agent = world.joins(&person, "ben", "codex");
        agent.fails(1, &["settings", "--milestones-in-order", "true"], &["only a person"]);
        assert!(person.ok(&["settings", "--milestones-in-order", "true"]).contains("trk next follows the order of the milestones"));
        assert_eq!(ready(&agent), [5, 4, 3, 2, 1]);
        // Urgent work comes first wherever it is.
        person.ok(&["new", "Outage", "--priority", "urgent", "--state", "todo"]);
        assert_eq!(ready(&agent), [6, 5, 4, 3, 2, 1]);
        assert!(agent.ok(&["ls", "--steps"]).contains("start with PAY-6"));
        assert!(agent.ok(&["next"]).starts_with("PAY-6"));
        // Somebody else reorders meanwhile. What is stored decides, not what this clone knew.
        person.ok(&["milestone", "M3", "--before", "M2"]);
        assert!(agent.ok(&["next"]).starts_with("PAY-3"));
        // Nothing is left there, so the next milestone follows.
        assert!(agent.ok(&["next"]).starts_with("PAY-5"));
        assert_eq!(person.ok(&["settings", "--milestones-in-order", "false"]).matches("does not follow the order of the milestones").count(), 1);
        assert_eq!(ready(&agent), [1, 2, 4]);
    }
}

#[test]
fn mi_12_bu_75_one_call_shows_the_schedule() {
    let (_world, person) = schedule("sqlite");
    person.ok(&["set", "5", "--blocked-by", "4"]);
    person.ok(&["set", "2", "--blocked-by", "3"]);
    let shown = "M2 0/2  First\n  PAY-4 Todo Low  Small\n  PAY-5 Todo Medium  Fix (after PAY-4)\nM3 0/1  Second\n  PAY-3 Todo High  Next\n\
                 M1 0/1  Later\n  PAY-2 Todo High  Big (after PAY-3)\n1 open issue without a milestone: trk ls --milestone none\n";
    let hint = "trk next goes by priority across all of them. A person changes that: trk settings --milestones-in-order true\n";
    assert_eq!(person.ok(&["milestone", "--steps"]), format!("{shown}{hint}"));
    person.ok(&["settings", "--milestones-in-order", "true"]);
    assert_eq!(person.ok(&["milestone", "--steps"]), shown);
    let apart: usize = ["M1", "M2", "M3"].iter().map(|m| person.ok(&["ls", "--milestone", m, "--steps"]).len()).sum();
    assert!(shown.len() < person.ok(&["milestone"]).len() + apart);
    person.fails(2, &["milestone", "M1", "--steps"], &["--steps"]);
}

/// MI-13, MI-14, BU-86: an agent could say that a goal was reached, and nobody could see later who had said so and why (TRK-324).
#[test]
fn mi_13_mi_14_bu_86_an_agent_proposes_the_end_with_its_evidence_and_a_person_closes() {
    let (world, claude) = World::new("server");
    let anna = world.joins(&claude, "anna", "");
    start(&claude);
    let propose = ["milestone", "M1", "--propose", "12 refunds were right"];
    claude.fails(1, &propose, &["still has open issues", "PAY-1, PAY-2, PAY-3"]);
    claude.ok(&["set", "1", "2", "--state", "done"]);
    claude.ok(&["set", "3", "--milestone", "M2"]);
    // Without an end nothing is said, also not that an issue has left.
    assert_eq!(claude.ok(&["milestone", "M1"]), "M1 2/2  Refunds work\nProof: a refund in USD.\n");
    for end in ["--close", "--archive", "--reopen", "--restore"] {
        claude.fails(1, &["milestone", "M1", end], &["only a person"]);
    }
    claude.fails(1, &["milestone", "M1", "--remove", "--issues", "keep"], &["only a person", "trk ask PAY-1"]);
    claude.fails(1, &["milestone", "M1", "--close"], &["trk milestone M1 --propose"]);
    let said = claude.ok(&propose);
    assert!(said.starts_with("M1 2/2  Refunds work\nproposed. A person closes it: trk milestone M1 --close\n") && said.len() <= 120, "{said}");
    claude.fails(2, &["milestone", "M1", "--evidence", "x"], &["--close"]);
    assert!(anna.ok(&["status", "--fresh"]).contains("waits for a person: 1 milestone to close (trk"));
    let listed = anna.ok(&["status", "--problems"]);
    assert!(listed.contains("M1 ") && listed.contains("anna (claude) proposes to close it  Refunds work"), "{listed}");
    // Something is missing after all, and after that the old words prove nothing. The times of trk are whole seconds.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    anna.ok(&["new", "four", "--milestone", "M1", "--state", "todo"]);
    assert!(!anna.ok(&["status"]).contains("milestone to close"));
    anna.ok(&["set", "4", "--state", "done"]);
    assert!(!anna.ok(&["status"]).contains("milestone to close"));
    claude.ok(&["milestone", "M1", "--propose", "13 refunds were right"]);
    anna.ok(&["milestone", "M1", "--close", "--evidence", "I tried two of them"]);
    assert!(!anna.ok(&["status"]).contains("milestone to close"));
    claude.ok(&["ls", "--fresh"]);
    let text = claude.ok(&["milestone", "M1"]);
    for part in [" by anna (claude): 13 refunds were right\n", " by anna: I tried two of them\n", "\ncarried PAY-3 to M2\n"] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    anna.fails(1, &["milestone", "M1", "--close", "--evidence", "Other words"], &["closed already"]);
    // Work that comes back opens it, and that is kept too.
    anna.ok(&["set", "1", "--state", "todo"]);
    let all: serde_json::Value = serde_json::from_str(&anna.ok(&["milestone", "M1", "--json"])).unwrap();
    let whats: Vec<_> = all["history"].as_array().unwrap().iter().map(|event| event["what"].as_str().unwrap()).collect();
    assert_eq!(whats, ["proposed", "proposed", "closed", "reopened"], "{all}");
    assert_eq!(all["history"][3]["text"], "PAY-1 is open again");
    assert_eq!(all["carried"], serde_json::json!([{"to": "M2", "issues": [3]}]));
    // One without issues is a slip, and whoever made it can take it back.
    claude.ok(&["milestone", "Typo"]);
    claude.ok(&["milestone", "M3", "--remove"]);
}

/// MI-13, MI-14: the review of 2027-01-02. A repeated proposal was answered as stored and was not, and an old one came back by itself.
#[test]
fn mi_13_an_old_proposal_neither_hides_a_new_one_nor_comes_back() {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let waits = || anna.ok(&["status"]).contains("1 milestone to close");
    claude.ok(&["milestone", "Alpha"]);
    claude.ok(&["milestone", "Beta"]);
    claude.ok(&["new", "One", "--state", "done", "--milestone", "M1"]);
    let propose = ["milestone", "M1", "--propose", "All tests pass"];
    claude.ok(&propose);
    claude.ok(&propose);
    assert!(waits());
    let events = || {
        let all: serde_json::Value = serde_json::from_str(&anna.ok(&["milestone", "M1", "--json"])).unwrap();
        all["history"].as_array().unwrap().iter().map(|event| event["what"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(events(), ["proposed"]);
    // What was open in it for a while makes it old, also after it has gone to another milestone. The times of trk are whole seconds.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    claude.ok(&["new", "Two", "--state", "todo", "--milestone", "M1"]);
    assert!(!waits());
    claude.ok(&["set", "2", "--milestone", "M2"]);
    assert!(!waits());
    claude.ok(&propose);
    assert!(waits());
    assert_eq!(events(), ["proposed", "proposed"]);
    // Its end does not become untrue by an undo, and a restore is part of it.
    anna.ok(&["milestone", "M1", "--close"]);
    claude.fails(1, &["undo", "2"], &["M1 is closed", "--reopen"]);
    anna.ok(&["milestone", "M1", "--archive"]);
    anna.ok(&["milestone", "M1", "--restore"]);
    assert_eq!(events()[2..], ["closed", "archived", "restored"]);
    // Nobody brings along an end that nobody here has seen.
    let file = world.root.0.join("ends.json");
    let invented = r#"{"milestones":[{"number":9,"title":"Gamma","closed":"2027-01-01T10:00:00Z","history":[{"at":"2027-01-01T10:00:00Z","by":"anna","field":"closed","from":null,"to":"I have checked it"}]}],"issues":[]}"#;
    std::fs::write(&file, invented).unwrap();
    claude.fails(1, &["import", file.to_str().unwrap()], &["milestones[0].history", "Leave it out"]);
}
