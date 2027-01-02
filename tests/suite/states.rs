//! States of a project and the queue for incoming work. IDs refer to `docs/specs/states.md`.

use crate::cli::{Desk, World};

fn person(kind: &'static str) -> (World, Desk, Desk) {
    let (world, agent) = World::new(kind);
    let person = agent.at(agent.folder.clone(), agent.home.clone()).person();
    (world, person, agent)
}

#[test]
fn ws_01_a_project_has_states_of_its_own() {
    let (_world, anna, agent) = person("sqlite");
    anna.ok(&["new", "One", "--state", "review"]);
    let before = anna.ok(&["show", "1", "--json", "history,revision"]);
    assert_eq!(
        anna.ok(&["state", "In QA", "--category", "started", "--after", "Needs Attention", "--description", "By hand"]),
        "In QA  started, waits for person. By hand\n"
    );
    assert_eq!(anna.ok(&["state", "review", "--rename", "Code Review"]), "Code Review  started, waits for person, 1 issue\n");
    let all = agent.ok(&["state"]);
    let names: Vec<_> = all.lines().map(|line| line.split("  ").next().unwrap()).collect();
    assert_eq!(names, ["Backlog", "Todo", "In Progress", "Needs Attention", "In QA", "Code Review", "Merging", "Done", "Canceled", "Duplicate"]);
    assert!(all.starts_with("Backlog  backlog, new issues of everybody begin here\n") && all.len() <= 560, "{} {all}", all.len());
    assert_eq!(anna.ok(&["show", "1", "--json", "history,revision"]), before);
    for name in ["Review", "code review", "review"] {
        assert!(anna.ok(&["ls", "--state", name]).contains("PAY-1 Code Review"));
    }
    // An earlier name can also be used to change it, and it moves within its category only.
    anna.ok(&["set", "1", "--state", "in qa"]);
    assert!(anna.ok(&["ls", "--waiting"]).contains("PAY-1 In QA"));
    anna.ok(&["state", "In QA", "--after", ""]);
    anna.fails(1, &["state", "In QA", "--after", "Todo"], &["no other started state"]);
    let data: serde_json::Value = serde_json::from_str(&anna.ok(&["state", "--json"])).unwrap();
    assert_eq!((&data[2]["key"], &data[2]["open_issues"]), (&"in-qa".into(), &1.into()));
    assert!(anna.ok(&["show", "1", "--times"]).contains("In QA"));
}

#[test]
fn ws_02_what_the_commands_need_is_protected_and_an_archived_state_takes_nothing() {
    let (_world, anna, agent) = person("sqlite");
    anna.fails(1, &["state", "In QA", "--next", "person"], &["To add it, say what it is"]);
    anna.fails(1, &["state", "Bots", "--category", "started", "--next", "agent"], &["person or nobody"]);
    anna.ok(&["state", "In QA", "--category", "started"]);
    agent.fails(1, &["state", "In QA", "--rename", "QA"], &["only a person"]);
    anna.fails(1, &["state", "In QA", "--category", "completed"], &["cannot change"]);
    anna.fails(1, &["state", "In QA", "--rename", "Done"], &["already means the state Done"]);
    anna.fails(1, &["state", "In QA", "--rename", "none"], &["not one of"]);
    anna.fails(1, &["state", "Todo", "--archive"], &["always exists"]);
    anna.fails(1, &["state", "In QA", "--first-for", "everybody"], &["begins in a backlog or unstarted state"]);
    anna.ok(&["new", "One", "--state", "In QA"]);
    anna.ok(&["new", "Two", "--state", "In QA"]);
    anna.ok(&["set", "2", "--state", "todo"]);
    assert!(anna.ok(&["state", "In QA", "--archive"]).contains("1 issue, archived"));
    let plan = anna.folder.join("plan.json");
    std::fs::write(&plan, r#"{"request":"r","issues":[{"ref":"a","title":"T","state":"In QA"}]}"#).unwrap();
    let refused = [&["new", "Three", "--state", "In QA"][..], &["set", "2", "--state", "in-qa"], &["undo", "2"], &["create-many", plan.to_str().unwrap()]];
    for change in refused {
        anna.fails(1, change, &["In QA is archived"]);
    }
    assert!(anna.ok(&["ls", "--state", "In QA"]).contains("PAY-1"));
    anna.ok(&["set", "1", "--title", "Still editable"]);
    anna.ok(&["state", "In QA", "--restore"]);
    anna.ok(&["undo", "2"]);
}

#[test]
fn ws_03_incoming_work_begins_where_somebody_decides() {
    let (world, anna, agent) = person("server");
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["new", "From ben", "--lead", "me"]);
    let set = ["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents", "--who", "anna,ben"];
    assert_eq!(anna.ok(&set), "Triage  backlog, waits for person, new issues of agents begin here, decided in turn by anna and ben, next anna\n");
    anna.fails(1, &["state", "Triage", "--archive"], &["new issues begin in Triage"]);
    assert_eq!(anna.ok(&["new", "From anna"]), "PAY-2 Backlog  From anna\n");
    assert!(agent.ok(&["new", "Found"]).starts_with("PAY-3 Triage"));
    let plan = agent.folder.join("plan.json");
    std::fs::write(
        &plan,
        r#"{"request":"r","issues":[{"ref":"a","title":"First row"},{"ref":"b","title":"Second row","state":"todo"},{"ref":"c","title":"Third row"}]}"#,
    )
    .unwrap();
    agent.ok(&["create-many", plan.to_str().unwrap()]);
    let leads = |n: &str| serde_json::from_str::<serde_json::Value>(&anna.ok(&["show", n, "--json", "state,lead"])).unwrap();
    assert_eq!((leads("3")["lead"].as_str(), leads("4")["lead"].as_str(), leads("6")["lead"].as_str()), (Some("anna"), Some("ben"), Some("anna")));
    assert!(leads("5")["lead"].is_null(), "somebody has decided already");
    // Ben is away. What he answers for stays his.
    anna.ok(&["state", "Triage", "--who", "anna"]);
    agent.ok(&["new", "Another"]);
    assert_eq!(leads("7")["lead"], "anna");
    assert!(anna.ok(&["ls", "--waiting"]).lines().count() >= 4);
    assert!(anna.ok(&["status", "--problems"]).contains("Triage"));
    // Only the others are in the queue of ben, and nobody works on anything because of it.
    ben.ok(&["show", "4", "--fresh"]);
    assert!(ben.ok(&["mine"]).contains("PAY-4") && !ben.ok(&["mine"]).contains("PAY-3"));
    assert!(agent.ok(&["show", "3", "--json", "assignee,runs"]).contains(r#""assignee":null"#));
    // Another team has a queue of its own.
    anna.ok(&["state", "Triage Web", "--category", "backlog", "--next", "person", "--who", "ben"]);
    anna.ok(&["set", "3", "--state", "Triage Web"]);
    assert_eq!(leads("3")["lead"], "ben");
    anna.ok(&["set", "6", "--state", "Triage Web", "--lead", "anna"]);
    anna.ok(&["set", "6", "--state", "Triage"]);
    assert_eq!(leads("6")["lead"], "anna");
    anna.fails(1, &["state", "Triage", "--who", "carl"], &["unknown member \"carl\""]);
    anna.fails(1, &["state", "Todo", "--who", "ben"], &["nobody has to decide"]);
    // Only what certain members write.
    anna.ok(&["state", "Triage", "--first-for", "ben"]);
    assert!(ben.ok(&["new", "From support"]).starts_with("PAY-8 Triage") && agent.ok(&["new", "Mine"]).starts_with("PAY-9 Backlog"));
    anna.ok(&["state", "Backlog", "--first-for", "everybody"]);
    assert!(agent.ok(&["new", "Plain"]).starts_with("PAY-10 Backlog"));
}

#[test]
fn ws_04_a_decision_can_be_put_off_until_there_is_something_new() {
    let (_world, anna, agent) = person("sqlite");
    anna.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents"]);
    for title in ["Later", "Known", "No"] {
        agent.ok(&["new", title]);
    }
    let waiting = || anna.ok(&["ls", "--waiting"]);
    anna.ok(&["set", "1", "--snooze", "7d"]);
    assert!(!waiting().contains("PAY-1") && waiting().contains("PAY-2"));
    assert!(!anna.ok(&["status", "--problems"]).contains("PAY-1"));
    assert!(anna.ok(&["show", "1"]).contains("put off until 2"));
    assert!(anna.ok(&["ls", "--has", "snooze"]).contains("PAY-1"));
    agent.ok(&["comment", "1", "It happened again"]);
    assert!(waiting().contains("PAY-1"));
    anna.ok(&["set", "1", "--snooze", "2099-01-01"]);
    anna.fails(1, &["set", "1", "--snooze", "2020-01-01"], &["over already"]);
    anna.fails(2, &["set", "1", "--snooze", "soon"], &["is no period"]);
    // Taking it is one command and ends the pause.
    anna.ok(&["set", "1", "--state", "todo", "--priority", "high"]);
    assert!(!anna.ok(&["show", "1"]).contains("put off"));
    anna.ok(&["set", "2", "--duplicate-of", "1"]);
    anna.fails(1, &["set", "2", "--snooze", "1d"], &["waits for no decision"]);
    anna.fails(1, &["set", "3", "--state", "canceled"], &["say why", "--comment"]);
    anna.ok(&["set", "3", "--state", "canceled", "--comment", "By design"]);
    assert!(anna.ok(&["show", "3", "--comments"]).contains("By design"));
    assert_eq!(anna.ok(&["ls", "--waiting"]).matches("PAY-").count(), 0);
    let history = anna.ok(&["show", "1", "--history"]);
    assert!(history.contains("anna: snoozed none → ") && history.contains("anna: state triage → todo"), "{history}");
}

/// A build that runs for eight hours needs no person, and nobody should begin it again meanwhile.
#[test]
fn ws_05_bu_83_work_can_wait_for_a_time() {
    let (_world, anna, agent) = person("sqlite");
    for title in ["Publish", "Other"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    agent.ok(&["next", "1"]);
    agent.fails(2, &["stuck", "1", "The build runs", "--until", "soon"], &["is no period"]);
    agent.fails(1, &["stuck", "1", "The build runs", "--until", "2020-01-01"], &["over already"]);
    let said = agent.ok(&["stuck", "1", "The build runs", "--until", "30m"]);
    assert!(said.starts_with("PAY-1 Todo") && said.contains("waits until 2") && said.len() <= 120, "{said}");
    // The same after a lost reply.
    assert!(agent.ok(&["stuck", "1", "The build runs", "--until", "30m"]).contains("PAY-1 Todo"));
    agent.fails(1, &["note", "1", "Too late"], &["gave it back until its time has come", "trk next PAY-1"]);
    // It is nobody's decision, and nobody gets it by accident, also if somebody adds a word.
    anna.ok(&["comment", "1", "Thank you"]);
    assert!(!anna.ok(&["ls", "--waiting"]).contains("PAY-1") && !anna.ok(&["ls", "--ready"]).contains("PAY-1"));
    assert!(agent.ok(&["next"]).starts_with("PAY-2"));
    agent.ok(&["finish", "2", "Done"]);
    let nothing = agent.ok(&["next"]);
    assert!(nothing.contains("1 for later (PAY-1 waits until 2") && nothing.contains(": The build runs"), "{nothing}");
    agent.fails(1, &["next", "1"], &["PAY-1 waits until 2", ": The build runs", "trk set PAY-1 --snooze none && trk next PAY-1"]);
    agent.ok(&["set", "1", "--snooze", "none"]);
    assert!(agent.ok(&["next", "1"]).starts_with("PAY-1 In Progress"));
    // Whoever works on it says so themselves. A part is done with its batch.
    anna.fails(1, &["set", "1", "--snooze", "1d"], &["trk stuck PAY-1"]);
    // Once the time has come it is ready again, without a command.
    let soon = trk::rules::Time(std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() + 2).to_string();
    agent.ok(&["stuck", "1", "Nearly there", "--until", &soon]);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(agent.ok(&["next"]).starts_with("PAY-1 In Progress"));
    // A person can put off planned work that nobody has begun.
    anna.ok(&["new", "Later", "--state", "todo"]);
    anna.ok(&["set", "3", "--snooze", "7d"]);
    assert!(!anna.ok(&["ls", "--ready"]).contains("PAY-3") && anna.ok(&["ls", "--has", "snooze"]).contains("PAY-3"));
}

#[test]
fn ws_05_a_batch_waits_as_a_whole() {
    let (_world, anna, agent) = person("sqlite");
    for title in ["One", "Two"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["batch", "Both", "1", "2", "--state", "todo"]);
    anna.fails(1, &["set", "2", "--snooze", "1d"], &["its batch PAY-3"]);
    agent.ok(&["next", "3"]);
    agent.fails(1, &["stuck", "2", "The build runs", "--until", "1h"], &["PAY-2 is part of PAY-3", "trk stuck PAY-3 \"why\" --until TIME"]);
    assert!(agent.ok(&["stuck", "3", "The build runs", "--until", "1h"]).contains("waits until"));
}

/// A morning's queue is one call and one change of the shared state, also after a lost reply.
#[test]
fn ws_04_many_different_decisions_are_one_change() {
    let (_world, anna, agent) = person("sqlite");
    anna.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents"]);
    for title in ["Take", "Refuse", "Known", "Later", "Worked on"] {
        agent.ok(&["new", title]);
    }
    let file = anna.folder.join("decisions.json");
    let write = |edits: &str| std::fs::write(&file, format!(r#"{{"request":"monday","edits":[{edits}]}}"#)).unwrap();
    let send = ["set-many", file.to_str().unwrap()];
    write(r#"{"id":2,"state":"canceled"},{"id":4,"snooze":"soon"},{"id":1,"despite":"only this"}"#);
    anna.fails(1, &send, &["PAY-2: say why", "PAY-4: \"soon\" is no period", "PAY-1: despite needs the state"]);
    write(
        r#"{"id":1,"state":"todo","priority":"high"},{"id":2,"state":"canceled","comment":"By design"},{"id":3,"duplicate_of":1},{"id":4,"snooze":"7d","comment":"After the release"}"#,
    );
    let said = anna.ok(&send);
    assert_eq!((said.as_str(), anna.ok(&send).as_str()), ("PAY-1, PAY-2, PAY-3, PAY-4 changed\n", "PAY-1, PAY-2, PAY-3, PAY-4 already changed\n"));
    let comments = |id: &str| anna.ok(&["show", id, "--json", "comments"]).matches("\"text\"").count();
    assert_eq!((comments("2"), comments("4")), (1, 1));
    assert!(anna.ok(&["show", "4"]).contains("put off until"), "the comment came first");
    assert_eq!(anna.ok(&["ls", "--waiting"]).matches("PAY-").count(), 1);
    agent.ok(&["next", "1"]);
    write(r#"{"id":1,"state":"backlog"}"#);
    let other = std::fs::read_to_string(&file).unwrap().replace("monday", "tuesday");
    std::fs::write(&file, other).unwrap();
    anna.fails(1, &send, &["PAY-1: anna works on PAY-1", "trk release PAY-1"]);
}
