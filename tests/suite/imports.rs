//! Files of other trackers. IDs refer to `docs/specs/imports.md`.

use crate::cli::{Desk, World};
use serde_json::{Value, json};
use std::fs;

fn github(number: u64, title: &str, state: &str) -> Value {
    json!({"number": number, "title": title, "body": format!("Body of {title}"), "state": state, "stateReason": null,
        "url": format!("https://github.com/acme/pay/issues/{number}"), "labels": [], "assignees": [], "author": {"login": "octocat"},
        "milestone": null, "comments": [], "createdAt": "2026-01-02T03:04:05Z", "updatedAt": "2026-03-01T00:00:00Z", "closedAt": null})
}

fn save(desk: &Desk, name: &str, content: impl ToString) {
    fs::write(desk.folder.join(name), content.to_string()).unwrap();
}

fn data(desk: &Desk, number: &str, fields: &str) -> Value {
    serde_json::from_str(&desk.ok(&["show", number, "--json", fields])).unwrap()
}

#[test]
fn im_01_github_issues_keep_who_when_and_where() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    let mut closed = github(12, "Rounding", "CLOSED");
    closed["stateReason"] = json!("COMPLETED");
    closed["closedAt"] = json!("2026-02-03T00:00:00Z");
    closed["labels"] = json!([{"name": "kind/bug"}, {"name": "P1"}]);
    closed["assignees"] = json!([{"login": "octocat"}, {"login": "hubot"}]);
    closed["milestone"] = json!({"title": "Spring", "number": 4});
    closed["comments"] = json!([{"author": {"login": "hubot"}, "body": "Seen too", "createdAt": "2026-01-05T00:00:00Z"}]);
    let mut request = github(13, "A pull request", "OPEN");
    request["url"] = json!("https://github.com/acme/pay/pull/13");
    let mut odd = github(15, "Odd", "OPEN");
    odd["projectItems"] = json!([{"title": "Board"}]);
    save(&anna, "gh.json", json!([closed, request, odd]));
    let map = r#"{"people": {"octocat": "anna"}, "labels": {"kind/bug": "Bug"}, "priorities": {"P1": "high"}}"#;
    let command = ["import", "gh.json", "--from", "github", "--map", map];
    let checked = anna.ok(&[&command[..], &["--check"]].concat());
    for part in [
        "1 × a pull request is no issue (#13)",
        "no member here was not assigned. Map them with \"people\" (hubot)",
        "projectItems is not taken over",
        "2 issues and 1 milestone can be imported",
        "new labels: Bug",
    ] {
        assert!(checked.contains(part), "{part}: {checked}");
    }
    assert!(anna.ok(&["ls", "--all"]).starts_with("no issue"));
    anna.ok(&command);
    let issue = data(&anna, "12", "state,priority,labels,assignee,milestone,created,completed,comments,links,history");
    assert_eq!((&issue["state"], &issue["priority"], &issue["labels"], &issue["assignee"]), (&json!("Done"), &json!(2), &json!(["Bug"]), &json!("anna")));
    assert_eq!((&issue["created"], &issue["completed"]), (&json!("2026-01-02T03:04:05Z"), &json!("2026-02-03T00:00:00Z")));
    assert_eq!((&issue["comments"][0]["by"], &issue["comments"][0]["at"]), (&json!("hubot"), &json!("2026-01-05T00:00:00Z")));
    assert!(issue["comments"][1]["text"].as_str().unwrap().contains("- Assignee: hubot"), "{issue}");
    assert_eq!(issue["links"], json!([{"kind": "other", "url": "https://github.com/acme/pay/issues/12", "source": true}]));
    assert_eq!((&issue["history"][0]["field"], &issue["history"][0]["by"]), (&json!("filed"), &json!("anna")));
    assert!(anna.ok(&["mine"]).contains("PAY-15") && anna.ok(&["show", "15"]).contains("PAY-15 Backlog"));
    anna.fails(1, &["undo", "12"], &["no change"]);
    // The REST API calls the same things differently.
    let rest = json!([{"number": 20, "title": "From the API", "body": null, "state": "closed", "state_reason": "not_planned", "comments": 3,
        "html_url": "https://github.com/acme/pay/issues/20", "url": "https://api.github.com/repos/acme/pay/issues/20", "user": {"login": "hubot"},
        "labels": [{"name": "Bug"}], "assignees": [], "created_at": "2026-01-02T03:04:05Z", "closed_at": "2026-01-03T00:00:00Z", "locked": false}]);
    save(&anna, "rest.json", rest);
    assert!(anna.ok(&["import", "rest.json", "--from", "github"]).contains("comments are not in this file"));
    assert_eq!(data(&anna, "20", "state,canceled"), json!({"state": "Canceled", "canceled": "2026-01-03T00:00:00Z"}));
    save(&anna, "odd.json", json!([github(30, "x", "PAUSED")]));
    anna.fails(1, &["import", "odd.json", "--from", "github"], &["nothing was imported", "the state \"paused\" needs a mapping", "#30"]);
    anna.fails(1, &["import", "gh.json"], &["add --from"]);
}

const LINEAR: &str = "ID,Team,Title,Description,Status,Estimate,Priority,Project,Creator,Assignee,Labels,Cycle Name,Created,Completed,Due Date,Parent issue,Blocked by\n\
ENG-17,Engineering,Refunds,\"Two, lines\nof text\",Backlog,3,High,Payments,ben@example.invalid,,\"Bug, API\",,2026-01-02T03:04:05.678Z,,2026-12-31,,\n\
ENG-23,Engineering,Currency,,In Progress,,Medium,,ben@example.invalid,ben@example.invalid,,Cycle 4,Fri Jan 02 2026 03:04:05 GMT+0000 (GMT),,,ENG-17,\"ENG-17, OPS-1\"\n\
OPS-17,Operations,Keys,,Done,,No priority,,ben@example.invalid,,,,2026-01-02,2026-01-04,,,\n";

#[test]
fn im_02_im_03_linear_teams_families_and_repetition() {
    let (_world, anna) = World::new("server");
    save(&anna, "linear.csv", LINEAR);
    let import = |more: &[&str]| anna.run(&[&["import", "linear.csv", "--from", "linear"], more].concat());
    let (code, said) = import(&[]);
    assert!(code == 1 && said.contains("another row has this number too") && said.contains("OPS-17"), "{said}");
    let (code, said) = import(&["--map", r#"{"only": {"team": ["Engineering"]}}"#]);
    assert!(code == 0 && said.contains("2 issues and 0 milestones imported") && said.contains("ben@example.invalid"), "{said}");
    let issue = data(&anna, "23", "title,state,parent,blocked_by,comments,links,created");
    assert_eq!((&issue["state"], &issue["parent"], &issue["links"][0]["url"]), (&json!("Needs Attention"), &json!(17), &json!("linear:ENG-23")));
    let rest = issue["comments"][0]["text"].as_str().unwrap();
    for part in ["- Cycle Name: Cycle 4", "- Assignee: ben@example.invalid", "- blocked by: OPS-1", "- blocked by: ENG-17", "- Team: Engineering"] {
        assert!(rest.contains(part), "{part}: {rest}");
    }
    let parent = data(&anna, "17", "description,estimate,due,labels");
    assert_eq!(parent, json!({"description": "Two, lines\nof text", "estimate": 3, "due": "2026-12-31", "labels": ["API", "Bug"]}));
    // Later work here stays, and the other team arrives under a new number.
    anna.ok(&["set", "17", "--title", "Refunds in EUR", "--state", "todo"]);
    let (code, said) = import(&["--renumber"]);
    assert!(
        code == 0
            && said.contains("1 issue and 0 milestones imported, 2 issues and 0 milestones were here already")
            && said.contains("1 issue got a new number"),
        "{said}"
    );
    assert_eq!(data(&anna, "24", "title,links")["links"][0]["url"], "linear:OPS-17");
    assert_eq!(data(&anna, "17", "title,state"), json!({"title": "Refunds in EUR", "state": "Todo"}));
    assert!(anna.ok(&["ls", "--all", "--link", "linear:OPS-17"]).contains("PAY-24"));
    // Another source with the same number and title is another issue.
    save(&anna, "jira.csv", "Key;Summary;Status;Epic Link;Votes\nX-17;Refunds in EUR;Selected;;3\nX-18;Part;Closed;X-17;1\n");
    let map = r#"{"name": "jira", "states": {"selected": "todo"}, "columns": {"Epic Link": "parent", "Votes": null}}"#;
    let jira = ["import", "jira.csv", "--from", "csv", "--map", map];
    anna.fails(1, &jira, &["PAY-17 is \"Refunds in EUR\" here, but jira:X-17 has this number", "--renumber"]);
    anna.ok(&[&jira[..], &["--renumber"]].concat());
    let part = data(&anna, "18", "parent,comments,state");
    assert_eq!((&part["parent"], &part["state"], part["comments"].as_array().unwrap().len()), (&json!(25), &json!("Done"), 0));
    let count = anna.ok(&["ls", "--all", "--count"]);
    assert!(anna.ok(&[&jira[..], &["--renumber"]].concat()).contains("0 issues and 0 milestones imported, 2 issues"));
    assert_eq!(anna.ok(&["ls", "--all", "--count"]), count);
    anna.fails(2, &["import", "jira.csv", "--from", "csv"], &["say what the other tracker is called"]);
    // What trk exports can be read again.
    anna.ok(&["new", "=1+1", "--description", "-x"]);
    let own = anna.ok(&["ls", "=1+1", "--state", "backlog", "--export", "csv"]);
    save(&anna, "own.csv", own);
    anna.ok(&["import", "own.csv", "--from", "csv", "--map", r#"{"name": "other"}"#, "--renumber"]);
    let copy: Value = serde_json::from_str(&anna.ok(&["ls", "--all", "--link", "other:PAY-26", "--json", "title,description"])).unwrap();
    assert_eq!(copy, json!([{"title": "=1+1", "description": "-x"}]));
}

#[test]
fn im_04_an_import_is_withdrawn_without_the_work_done_since() {
    let (_world, anna) = World::new("sqlite");
    save(&anna, "gh.json", json!([github(1, "Untouched", "OPEN"), github(2, "Edited", "OPEN"), github(3, "Discussed", "OPEN")]));
    let import = ["import", "gh.json", "--from", "github"];
    let withdraw = [&import[..], &["--withdraw"]].concat();
    anna.ok(&import);
    anna.ok(&["set", "2", "--priority", "high"]);
    anna.ok(&["comment", "3", "We need this"]);
    let before = anna.ok(&["ls", "--all"]);
    assert!(
        anna.ok(&[&withdraw[..], &["--check"]].concat())
            .starts_with("1 issue can be canceled\nunchanged, because somebody has worked on them or needs them: PAY-2, PAY-3")
    );
    assert_eq!(anna.ok(&["ls", "--all"]), before);
    assert!(anna.ok(&withdraw).starts_with("1 issue canceled\n"));
    assert!(anna.ok(&withdraw).starts_with("0 issues canceled, 1 were canceled before\n"));
    assert!(anna.ok(&import).contains("3 issues and 0 milestones were here already"));
    let left: Value = serde_json::from_str(&anna.ok(&["ls", "--all", "--json", "number,state"])).unwrap();
    assert_eq!(left, json!([{"number": 2, "state": "Backlog"}, {"number": 3, "state": "Backlog"}, {"number": 1, "state": "Canceled"}]));
}

#[test]
fn im_05_many_problems_are_one_short_reply() {
    let (_world, anna) = World::new("sqlite");
    let rows: String = (1..=200).map(|n| format!("A-{n},Part {n},QA,someone,Sprint {n}\n")).collect();
    save(&anna, "many.csv", format!("Key,Title,Status,Assignee,Sprint\n{rows}"));
    let import = |map: &str| anna.run(&["import", "many.csv", "--from", "csv", "--map", map, "--check"]);
    let (code, said) = import(r#"{"name": "a"}"#);
    assert!(code == 1 && said.len() <= 400 && said.contains("200 × the state \"QA\" needs a mapping"), "{said}");
    let (code, said) = import(r#"{"name": "a", "states": {"QA": "review"}}"#);
    assert!(code == 0 && said.len() <= 1_200 && said.contains("200 issues and 0 milestones can be imported"), "{} {said}", said.len());
}

#[test]
fn im_03_only_the_source_of_an_issue_identifies_it() {
    let (_world, anna) = World::new("sqlite");
    save(&anna, "a.csv", "Key,Title,Status,Link\nA-5,From Jira,Todo,https://github.com/acme/pay/issues/12\n");
    let table = ["import", "a.csv", "--from", "csv", "--map", r#"{"name": "a"}"#];
    anna.ok(&table);
    anna.ok(&["set", "5", "--link", "https://github.com/acme/pay/issues/13"]);
    save(&anna, "gh.json", json!([github(12, "Twelve", "OPEN"), github(13, "Thirteen", "OPEN")]));
    let import = ["import", "gh.json", "--from", "github"];
    assert!(anna.ok(&import).contains("2 issues and 0 milestones imported"));
    anna.ok(&[&import[..], &["--withdraw"]].concat());
    assert_eq!(data(&anna, "5", "state")["state"], "Todo");
    // A second file finds what the first one has brought, and a renamed milestone does not come back.
    save(&anna, "b.csv", "Key,Title,Status,Milestone,Blocked by\nA-5,Renamed there,Todo,,\nB-7,Later,Todo,Spring,A-5\n");
    let second = ["import", "b.csv", "--from", "csv", "--map", r#"{"name": "a"}"#];
    assert!(anna.ok(&second).contains("is here already with another title"));
    assert_eq!(data(&anna, "7", "blocked_by,milestone"), json!({"blocked_by": [5], "milestone": "M1"}));
    let anna = anna.person();
    anna.ok(&["milestone", "1", "--title", "Summer"]);
    assert!(anna.ok(&second).contains("0 issues and 0 milestones imported"));
}

#[test]
fn im_04_withdrawing_keeps_discussed_and_needed_issues() {
    let (_world, anna) = World::new("sqlite");
    let mut talked = github(1, "Discussed on both sides", "OPEN");
    save(
        &anna,
        "gh.json",
        json!([talked, github(2, "Asked", "OPEN"), github(3, "Needed", "OPEN"), github(4, "Finished there", "CLOSED"), github(5, "Free", "OPEN")]),
    );
    let import = ["import", "gh.json", "--from", "github"];
    anna.ok(&import);
    anna.ok(&["comment", "1", "Said here"]);
    anna.ok(&["ask", "2", "Which one?"]);
    anna.ok(&["new", "Own work", "--state", "todo", "--blocked-by", "3"]);
    talked["comments"] = json!([{"author": {"login": "hubot"}, "body": "Said there", "createdAt": "2026-01-05T00:00:00Z"}]);
    save(
        &anna,
        "gh.json",
        json!([talked, github(2, "Asked", "OPEN"), github(3, "Needed", "OPEN"), github(4, "Finished there", "CLOSED"), github(5, "Free", "OPEN")]),
    );
    let said = anna.ok(&[&import[..], &["--withdraw"]].concat());
    assert_eq!(said, "2 issues canceled\nunchanged, because somebody has worked on them or needs them: PAY-1, PAY-2, PAY-3\n");
    assert!(anna.ok(&["ls", "--waiting", "--count"]).len() < 200 && !anna.ok(&["ls", "--ready"]).contains("Own work"));
}

#[test]
fn im_02_nothing_of_a_row_vanishes_without_a_word() {
    let (_world, anna) = World::new("sqlite");
    let head = "Key,Title,Status,Lead,Assignee,Author,Due,Duplicate of,Link,Done when\n";
    let row = "A-1,One,Todo,carla,otto,otto,Thu Dec 31 2026 00:00:00 GMT+0100 (CET),A-9,\"https://example.invalid/a,b;c [no\n[Two words](https://example.invalid/x)\",\"[x] Built\n[ ] Shown\"\n";
    save(&anna, "a.csv", format!("{head}{row}"));
    let map = |map: &str| anna.run(&["import", "a.csv", "--from", "csv", "--map", map]);
    assert!(map(r#"{"name": "a", "priorities": {"P1": "hihg"}}"#).1.contains("Valid: urgent"));
    assert_eq!(map(r#"{"name": "a", "people": {"otto": null}}"#).0, 0);
    let issue = data(&anna, "1", "due,comments,history,links,criteria");
    let rest = issue["comments"][0]["text"].as_str().unwrap();
    assert!(rest.contains("- Lead: carla") && rest.contains("- duplicate of: A-9") && !issue.to_string().contains("otto"), "{issue}");
    assert_eq!((&issue["due"], &issue["criteria"][0]["done"], &issue["criteria"][1]["text"]), (&json!("2026-12-31"), &json!(true), &json!("Shown")));
    let links: Vec<_> = issue["links"].as_array().unwrap().iter().map(|link| link["url"].as_str().unwrap()).collect();
    assert_eq!(links, ["a:A-1", "https://example.invalid/a,b;c", "[no", "https://example.invalid/x"]);
}

#[test]
fn im_04_withdrawing_keeps_the_original_of_an_own_duplicate() {
    let (_world, anna) = World::new("sqlite");
    save(&anna, "gh.json", json!([github(1, "Both have it", "OPEN"), github(2, "Free", "OPEN")]));
    let import = ["import", "gh.json", "--from", "github"];
    anna.ok(&import);
    anna.ok(&["new", "The same again", "--state", "todo"]);
    anna.ok(&["set", "3", "--duplicate-of", "1"]);
    let said = anna.ok(&[&import[..], &["--withdraw"]].concat());
    assert!(said.starts_with("1 issue canceled\n") && said.ends_with("needs them: PAY-1\n"), "{said}");
}

#[test]
fn im_05_what_show_prints_can_be_imported_with_its_source_and_decisions() {
    let (_world, anna) = World::new("sqlite");
    save(&anna, "gh.json", json!([github(1, "One", "OPEN")]));
    anna.ok(&["import", "gh.json", "--from", "github"]);
    anna.ok(&["ask", "1", "Which one?"]);
    anna.ok(&["answer", "1", "--question", "Q1", "This"]);
    anna.ok(&["answer", "1", "--question", "Q1", "--decision", "docs/this.md"]);
    let mut issue = data(&anna, "1", "number,title,state,links");
    issue["number"] = json!(7);
    save(&anna, "own.json", json!({"issues": [issue]}));
    anna.ok(&["import", "own.json"]);
    assert_eq!(data(&anna, "7", "links"), data(&anna, "1", "links"));
}
