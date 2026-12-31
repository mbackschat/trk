//! Offline use-case budgets from docs/specs/budgets.md. Setup and the independent outcome checks are outside the agent path.

use crate::{
    cli::{Desk, World},
    kit::git,
};
use serde_json::{Value, json};
use std::fs;

#[derive(Default)]
pub(super) struct Cost {
    pub calls: usize,
    pub bytes: usize,
}

impl Cost {
    pub fn call(&mut self, desk: &Desk, args: &[&str], expected: i32) -> String {
        let (code, text) = desk.run(args);
        assert_eq!(code, expected, "{args:?}: {text}");
        self.calls += 1;
        self.bytes += text.len();
        text
    }

    pub fn check(&self, calls: usize, bytes: usize) {
        assert!(self.calls <= calls && self.bytes <= bytes, "{} calls, {} reply bytes exceed {calls} calls or {bytes} bytes", self.calls, self.bytes);
    }
}

#[test]
fn bu_09_cl_27_cl_32_revised_description_and_criteria_need_one_correction() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Tax", "--state", "todo", "--description", "USD", "--criterion", "Print", "--criterion", "Sum"]);
        let mut cost = Cost::default();
        assert!(cost.call(&anna, &["next"], 0).contains("USD"));
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--description", "EUR", "--criteria", "Sum\nCheck", "--met", "2"]);
        let stale = cost.call(&anna, &["finish", "1", "USD", "--met", "1,2"], 1);
        assert!(stale.contains("EUR") && stale.contains("[x]1 Sum") && stale.contains("[ ]2 Check") && !stale.contains("trk show"), "{stale}");
        assert!(cost.call(&anna, &["finish", "1", "EUR", "--met", "2"], 0).contains("Review"));
        cost.check(3, 288);
    }
}

#[test]
fn bu_09_cl_27_a_batch_correction_covers_criteria_on_a_different_part() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax"]);
    anna.ok(&["new", "Receipt"]);
    anna.ok(&["batch", "All", "1", "2", "--state", "todo"]);
    let mut cost = Cost::default();
    cost.call(&anna, &["next"], 0);
    ben.ok(&["show", "1", "2", "--fresh", "--json", "description,criteria"]);
    ben.ok(&["set", "1", "--description", "EUR"]);
    ben.ok(&["set", "2", "--criterion", "New proof"]);
    let stale = cost.call(&anna, &["finish", "1", "2", "3", "Earlier"], 1);
    assert!(
        stale.contains("PAY-1")
            && stale.contains("EUR")
            && stale.contains("PAY-2")
            && stale.contains("1 New proof")
            && stale.contains("trk note PAY-2 --met 1"),
        "{stale}"
    );
    cost.call(&anna, &["note", "2", "--met", "1"], 0);
    assert!(cost.call(&anna, &["finish", "1", "2", "3", "Verified"], 0).contains("PAY-3 Review"));
    cost.check(4, 768);
}

#[test]
fn bu_09_cl_27_changed_requirements_are_returned_in_the_refused_handover() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Refund", "--state", "todo", "--description", "USD", "--criterion", "Print amount"]);
        let mut cost = Cost::default();
        assert!(cost.call(&anna, &["next"], 0).contains("USD"));
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--description", "Use EUR instead"]);
        let stale = cost.call(&anna, &["finish", "1", "Printed USD", "--met", "1"], 1);
        assert!(stale.contains("PAY-1") && stale.contains("Use EUR instead") && stale.contains("finish"), "{stale}");
        let still_open = ben.ok(&["show", "1", "--fresh", "--comments"]);
        assert!(still_open.contains("In Progress") && still_open.contains("[ ]1 Print amount") && !still_open.contains("Printed USD"), "{still_open}");
        ben.ok(&["comment", "1", "Consider tax"]);
        let accepted = cost.call(&anna, &["finish", "1", "Verified EUR", "--met", "1"], 0);
        assert!(accepted.contains("PAY-1 Review") && accepted.contains("Consider tax"), "{accepted}");
        cost.check(3, 288);
        ben.ok(&["set", "1", "--description", "Include JPY"]);
        ben.ok(&["answer", "1", "Please revise"]);
        let replay = anna.ok(&["finish", "1", "Verified EUR", "--met", "1"]);
        assert!(!replay.contains("Review"), "{replay}");
        let work = anna.ok(&["next"]);
        assert!(work.contains("Include JPY") && work.contains("Please revise"), "{work}");
    }
}

/// Eight milestones in two goals: without projects an agent reads the list and claims by one of them after the other.
#[test]
fn pj_05_one_goal_needs_one_call_for_its_work_and_one_for_its_state() {
    let (_world, anna) = World::new("sqlite");
    let mut plan = vec![];
    for n in 1..=8 {
        anna.ok(&["milestone", &format!("Step {n}")]);
        plan.push(serde_json::json!({"ref": format!("i{n}"), "title": format!("Work {n}"), "state": "todo", "milestone": format!("M{n}")}));
    }
    std::fs::write(anna.folder.join("plan.json"), serde_json::json!({"request": "plan", "issues": plan}).to_string()).unwrap();
    anna.ok(&["create-many", "plan.json"]);
    anna.ok(&["project", "Search", "--description", "Everything is found", "--milestones", "M1,M2,M3,M4"]);
    anna.ok(&["project", "Checkout", "--description", "A guest can pay", "--milestones", "M5,M6,M7,M8"]);
    let mut cost = Cost::default();
    assert!(cost.call(&anna, &["next", "--project", "checkout"], 0).starts_with("PAY-5 In Progress"));
    cost.check(1, 70);
    let mut cost = Cost::default();
    assert!(cost.call(&anna, &["project", "checkout"], 0).starts_with("Checkout 0/4\n"));
    cost.check(1, 120);
}

#[test]
fn bu_09_cl_27_one_reply_covers_every_changed_part_and_keeps_the_batch_atomic() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "API", "--description", "USD"]);
    anna.ok(&["new", "CLI", "--description", "Dollar"]);
    anna.ok(&["batch", "Refund", "1", "2", "--state", "todo"]);
    let mut cost = Cost::default();
    let claim = cost.call(&anna, &["next"], 0);
    assert!(claim.contains("Dollar") && claim.contains("USD"), "{claim}");
    for (part, text) in [("1", "EUR"), ("2", "Euro")] {
        ben.ok(&["show", part, "--fresh"]);
        ben.ok(&["set", part, "--description", text]);
    }
    let change = cost.call(&anna, &["finish", "3", "2", "1", "USD"], 1);
    for expected in ["PAY-1", "EUR", "PAY-2", "Euro"] {
        assert!(change.contains(expected), "{change}");
    }
    for id in ["1", "2", "3"] {
        assert!(!ben.ok(&["show", id, "--fresh"]).contains("Review"));
    }
    let finished = cost.call(&anna, &["finish", "1", "2", "3", "Use EUR"], 0);
    assert_eq!(finished.matches("Review").count(), 3, "{finished}");
    cost.check(3, 768);
}

#[test]
fn cl_32_bu_15_a_refused_handover_gives_one_complete_retry() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "one", "--criterion", "two", "--criterion", "three", "--criterion", "four"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--met", "1,3"]);
    let mut cost = Cost::default();
    let refusal = cost.call(&anna, &["finish", "1", "Verified", "--met", "2"], 1);
    assert!(refusal.contains("4 four") && refusal.contains("--met 2,4") && !refusal.contains("1 one"), "{refusal}");
    let stored = ben.ok(&["show", "1", "--fresh"]);
    assert!(stored.contains("[x]1 one") && stored.contains("[ ]2 two") && stored.contains("[x]3 three") && stored.contains("[ ]4 four"), "{stored}");
    let retry = refusal.split_once("--met ").unwrap().1.split(|c: char| !c.is_ascii_digit() && c != ',').next().unwrap();
    let accepted = cost.call(&anna, &["finish", "1", "Verified", "--met", retry], 0);
    assert_eq!(accepted, "PAY-1 Review\n");
    let stored = ben.ok(&["show", "1", "--fresh", "--comments"]);
    assert_eq!(stored.matches("[x]").count(), 4);
    assert_eq!(stored.matches("Verified").count(), 1);
    cost.check(2, 150);
}

#[test]
fn cl_32_the_corrective_numbers_do_not_follow_a_replaced_addition() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "USD"]);
    anna.ok(&["next"]);
    ben.ok(&["set", "1", "--criterion", "EUR"]);
    anna.fails(1, &["finish", "1", "Verified", "--met", "1"], &["2 EUR", "--met 1,2"]);
    ben.ok(&["set", "1", "--criteria", "USD\nJPY"]);
    anna.fails(1, &["finish", "1", "Verified", "--met", "1,2"], &["EUR", "gone", "JPY"]);
    let stored = ben.ok(&["show", "1", "--fresh"]);
    assert!(stored.contains("[ ]1 USD") && stored.contains("[ ]2 JPY"), "{stored}");
    anna.ok(&["finish", "1", "Verified JPY", "--met", "1,2"]);
}

#[test]
fn cl_32_a_reorder_cannot_change_what_the_corrective_numbers_mean() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "A", "--criterion", "B", "--criterion", "C"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--met", "1"]);
    ben.ok(&["set", "1", "--criteria", "C\nA\nB\nD"]);
    let attempt = ["finish", "1", "Verified", "--met", "2"];
    let writer = crate::kit::unreadable();
    let status = anna.command(&attempt).stderr(writer.try_clone().unwrap()).stdout(writer).status().unwrap();
    assert_eq!(status.code(), Some(1));
    // Both output streams broke. Point 2 still means B, never the newly numbered A.
    let mut cost = Cost::default();
    let correction = cost.call(&anna, &attempt, 1);
    assert!(correction.contains("--met 1,3,4") && correction.contains("[ ]1 C  [x]2 A  [ ]3 B  [ ]4 D"), "{correction}");
    let reply = cost.call(&anna, &["finish", "1", "Verified", "--met", "1,3,4"], 0);
    assert_eq!(reply, "PAY-1 Review\n");
    assert_eq!(ben.ok(&["show", "1", "--fresh"]).matches("[x]").count(), 4);
    cost.check(2, 210);
}

#[test]
fn cl_32_bu_15_a_batch_correction_names_the_part_that_needs_evidence() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "API"]);
    anna.ok(&["new", "CLI", "--criterion", "Print", "--criterion", "Parse"]);
    anna.ok(&["batch", "Refund", "1", "2", "--state", "todo"]);
    anna.ok(&["next"]);
    ben.ok(&["set", "2", "--criteria", "Parse\nPrint\nLog"]);
    let mut cost = Cost::default();
    let attempt = ["finish", "1", "2", "3", "Verified"];
    let refusal = cost.call(&anna, &attempt, 1);
    assert!(refusal.contains("trk note PAY-2 --met 1,2,3") && refusal.contains("Log"), "{refusal}");
    assert!(ben.ok(&["show", "1", "--fresh"]).contains("Todo"));
    assert!(cost.call(&anna, &["note", "2", "--met", "1,2,3"], 0).contains("3/3"));
    assert_eq!(cost.call(&anna, &attempt, 0).matches("Review").count(), 3);
    cost.check(3, 300);
}

#[test]
fn is_05_bc_02_overlapping_waits_refuse_one_concrete_cycle_before_importing() {
    let (_world, desk) = World::new("sqlite");
    let waits = |targets: &[&[u64]]| {
        let issues: Vec<_> = targets
            .iter()
            .enumerate()
            .map(|(i, targets)| json!({"number":i+1, "title":format!("Task {}",i+1), "state":"todo", "blocked_by":targets}))
            .collect();
        fs::write(desk.folder.join("tasks.json"), json!({"issues":issues}).to_string()).unwrap();
    };
    waits(&[&[3], &[3, 4], &[2], &[1]]);
    let mut cost = Cost::default();
    let refusal = cost.call(&desk, &["import", "tasks.json"], 1);
    assert!(refusal.contains("PAY-1 → PAY-3 → PAY-2 → PAY-4 → PAY-1"), "{refusal}");
    assert_eq!(desk.ok(&["ls", "--all", "--json", "number"]), "[]\n");
    // Two branches can share a prerequisite without waiting on one another.
    waits(&[&[2, 3], &[4], &[4], &[]]);
    assert!(cost.call(&desk, &["import", "tasks.json"], 0).contains("4 issues"));
    assert!(desk.ok(&["next"]).starts_with("PAY-4 "));
    cost.check(2, 190);
}

#[test]
fn cl_28_bu_10_priorities_filter_before_the_limit_in_one_call() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["label", "web", "api"]);
    desk.ok(&["milestone", "Refunds"]);
    for (number, name) in ["none", "low", "medium", "high", "urgent"].iter().enumerate() {
        desk.ok(&["new", &format!("Plan {number}"), "--description", &"details ".repeat(200), "--priority", name, "--label", "web", "--milestone", "1"]);
    }
    let before = desk.ok(&["ls", "--all", "--json", "number,state,priority,history"]);
    for (priority, id) in [("none", 1), ("0", 1), ("Low", 2), ("3", 3), ("high", 4), ("urgent", 5)] {
        let list = desk.ok(&["ls", "--state", "backlog", "--priority", priority, "--json", "number"]);
        assert_eq!(serde_json::from_str::<Value>(&list).unwrap(), json!([{"number":id}]));
    }
    let mut cost = Cost::default();
    let result = cost.call(&desk, &["ls", "--priority", "HIGH", "--state", "backlog", "--label", "web", "--milestone", "M1", "--limit", "1"], 0);
    assert_eq!(result, "PAY-4 Backlog High  Plan 3\n");
    cost.check(1, 50);
    let hidden = desk.ok(&["ls", "--priority", "high"]);
    assert!(hidden.contains("1 in Backlog"), "{hidden}");
    let list = desk.ok(&["ls", "--all", "--priority", "low,2", "--priority", "high", "--json", "number"]);
    assert_eq!(serde_json::from_str::<Value>(&list).unwrap(), json!([{"number":4},{"number":2}]));
    let capped = desk.ok(&["ls", "--state", "backlog", "--priority", "high,low", "--limit", "1"]);
    assert!(capped.starts_with("PAY-4 ") && capped.contains("1 of 2") && !capped.contains("details"), "{capped}");
    desk.fails(2, &["ls", "--all", "--priority", "high,low", "--limit", "1", "--json", "number"], &["2 issues", "--limit 2"]);
    assert_eq!(desk.ok(&["ls", "--all", "--priority", "high", "--label", "api", "--json", "name"]), "[]\n");
    for invalid in ["", "high,", "5", "top"] {
        desk.fails(2, &["ls", "--priority", invalid], &["urgent", "high", "medium", "low", "none"]);
    }
    assert_eq!(desk.ok(&["ls", "--all", "--json", "number,state,priority,history"]), before);
    desk.ok(&["set", "4", "5", "--state", "todo"]);
    desk.ok(&["new", "Blocked", "--priority", "high", "--state", "todo", "--blocked-by", "5"]);
    let mut ready = Cost::default();
    let selected = ready.call(&desk, &["ls", "--priority", "high", "--ready", "--limit", "1", "--json", "number"], 0);
    assert_eq!(serde_json::from_str::<Value>(&selected).unwrap(), json!([{"number":4}]));
    ready.check(1, 24);
    assert!(desk.ok(&["next"]).starts_with("PAY-5 In Progress"));
}

#[test]
fn is_11_bu_11_only_new_children_inherit_omitted_priority_at_commit() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["milestone", "MVP"]);
    anna.ok(&["label", "web"]);
    anna.ok(&["new", "Refund", "--priority", "low", "--assignee", "anna", "--label", "web", "--milestone", "M1"]);
    anna.ok(&["new", "Other", "--state", "todo", "--priority", "medium"]);
    ben.ok(&["set", "1", "--priority", "high"]);
    let mut cost = Cost::default();
    let child = cost.call(&anna, &["new", "Child", "--parent", "1", "--state", "todo", "--criterion", "Builds"], 0);
    assert!(child.contains("PAY-3 Todo High") && child.contains("M1"), "{child}");
    cost.check(1, 112);
    let stored = anna.ok(&["show", "3", "--json", "priority,assignee,labels,milestone,runs"]);
    assert_eq!(serde_json::from_str::<Value>(&stored).unwrap(), json!({"priority":2,"assignee":null,"labels":[],"milestone":"M1","runs":[]}));
    anna.ok(&["new", "Unprioritized", "--parent", "1", "--priority", "none"]);
    anna.ok(&["new", "Low", "--parent", "1", "--priority", "low"]);
    anna.ok(&["set", "1", "--priority", "urgent"]);
    anna.ok(&["set", "4", "--parent", "2"]);
    anna.ok(&["set", "5", "--parent", "none"]);
    let priority = |id| serde_json::from_str::<Value>(&anna.ok(&["show", id, "--json", "priority"])).unwrap()["priority"].clone();
    assert_eq!([priority("3"), priority("4"), priority("5")], [json!(2), json!(0), json!(4)]);
    anna.ok(&["new", "Human check", "--priority", "high"]);
    anna.ok(&["batch", "Grouped", "6", "--priority", "low"]);
    assert_eq!(priority("6"), json!(2));
    assert!(anna.ok(&["next"]).starts_with("PAY-3 In Progress"));
}

#[test]
fn cl_29_mi_02_mi_07_bu_12_status_reconciles_every_issue_and_shows_closure_separately() {
    let (_world, desk) = World::new("sqlite");
    let empty: Value = serde_json::from_str(&desk.ok(&["status", "--json"])).unwrap();
    assert_eq!(empty["total"], 0);
    assert_eq!(empty["milestones"], json!([]));
    assert!(empty["states"].as_array().unwrap().iter().all(|s| s["count"] == 0));
    let large = "unrelated details ".repeat(100);
    let mut tasks: Vec<_> = (1..=51).map(|id| json!({"number":id,"title":"Older","state":"done","milestone":1,"description":large})).collect();
    tasks.push(json!({"number":52,"title":"Reviewed","state":"review","milestone":2}));
    tasks.push(json!({"number":53,"title":"Closed","state":"done","milestone":3}));
    tasks.push(json!({"number":54,"title":"Unassigned","state":"todo"}));
    tasks.push(json!({"number":55,"title":"Waiting","state":"todo","blocked_by":[54]}));
    tasks.push(json!({"number":56,"title":"Theirs","state":"todo","assignee":"ben","blocked_by":[54]}));
    let input = json!({"milestones":[
        {"number":1,"title":"Accepted"},
        {"number":2,"title":"Active","description":large},
        {"number":3,"title":"Archive","closed":"2026-12-01T00:00:00Z"},
        {"number":4,"title":"Empty"}],"issues":tasks});
    fs::write(desk.folder.join("tasks.json"), input.to_string()).unwrap();
    desk.ok(&["import", "tasks.json"]);
    desk.ok(&["new", "Idea"]);
    desk.ok(&["new", "Dropped", "--milestone", "2", "--state", "canceled"]);
    desk.ok(&["new", "Copy", "--milestone", "2"]);
    desk.ok(&["set", "59", "--duplicate-of", "57"]);
    desk.ok(&["new", "Batch part", "--milestone", "2"]);
    desk.ok(&["batch", "Grouped", "60", "--milestone", "2", "--state", "todo"]);
    let list = ["ls", "--all", "--limit", "100", "--json", "number,state,history"];
    let before = desk.ok(&list);
    let mut cost = Cost::default();
    let text = cost.call(&desk, &["status"], 0);
    for expected in [
        "61 issues",
        "2 ready",
        "1 blocked",
        "waits for a person: 1 review (trk status --problems)",
        "Review 1",
        "Done 52",
        "M1 open 51/51",
        "M2 open 0/2",
        "M3 closed 1/1",
        "M4 open 0/0",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    assert!(!text.contains("unrelated"));
    cost.check(1, 360);
    let mut cost = Cost::default();
    let report: Value = serde_json::from_str(&cost.call(&desk, &["status", "--json", "--fresh"], 0)).unwrap();
    cost.check(1, 1280);
    let all: Vec<Value> = serde_json::from_str(&before).unwrap();
    assert_eq!(report["total"], all.len());
    assert_eq!(report["tracker"], "PAY");
    assert_eq!(report["member"], "anna");
    let mut sum = 0;
    for state in report["states"].as_array().unwrap() {
        let count = all.iter().filter(|row| row["state"] == state["name"]).count();
        assert_eq!(state["count"], count);
        sum += count;
    }
    assert_eq!(sum, all.len());
    let ready: Vec<Value> = serde_json::from_str(&desk.ok(&["ls", "--ready", "--json", "name"])).unwrap();
    assert_eq!(report["ready"], ready.len());
    assert_eq!(report["blocked"], 1);
    assert_eq!(report["waiting"], 1);
    let milestones: Vec<Value> = serde_json::from_str(&desk.ok(&["milestone", "--all", "--json"])).unwrap();
    let found = report["milestones"].as_array().unwrap();
    assert_eq!(found.len(), milestones.len());
    for (row, known) in found.iter().zip(&milestones) {
        for field in ["name", "title", "done", "issues"] {
            assert_eq!(row[field], known[field]);
        }
        assert_eq!(row["state"], if known["closed"].is_null() { "open" } else { "closed" });
    }
    assert_eq!(before, desk.ok(&list));
}

#[test]
fn cl_33_bu_16_a_projected_claim_does_not_repeat_the_task_as_a_new_batch_part() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--state", "todo", "--description", &"large text ".repeat(128)]);
    let mut cost = Cost::default();
    cost.call(&anna, &["next", "1", "--json", "name"], 0);
    ben.ok(&["comment", "1", "Review details"]);
    let reply = cost.call(&anna, &["finish", "1", "Checked"], 0);
    assert!(reply.contains("Review details") && !reply.contains("new in this batch"), "{reply}");
    cost.check(2, 128);
}

#[test]
fn cl_33_bu_16_ten_selected_tasks_fit_one_review_read() {
    let (_world, desk) = World::new("sqlite");
    let body = "Unrelated detail ".repeat(60);
    for n in 1..=12 {
        desk.ok(&["new", &format!("Task {n}"), "--description", &body, "--criterion", &format!("Proof {n}")]);
    }
    let ids = ["8", "PAY-1", "3", "7", "12", "9", "2", "5", "10", "4"];
    let mut baseline = Cost::default();
    let expected: Vec<Value> = ids
        .iter()
        .map(|id| {
            let reply = baseline.call(&desk, &["show", id, "--json", "number,criteria"], 0);
            serde_json::from_str(&reply).unwrap()
        })
        .collect();
    let mut broad = Cost::default();
    let listing = broad.call(&desk, &["ls", "--all", "--json", "number,criteria"], 0);
    assert_eq!(serde_json::from_str::<Vec<Value>>(&listing).unwrap().len(), 12);
    let mut review = Cost::default();
    let args = [&["show"][..], &ids, &["--json", "number,criteria"]].concat();
    let reply = review.call(&desk, &args, 0);
    assert_eq!(serde_json::from_str::<Vec<Value>>(&reply).unwrap(), expected);
    assert_eq!(baseline.calls, 10);
    assert!(review.bytes <= baseline.bytes + 2 && review.bytes < broad.bytes);
    review.check(1, 768);

    assert_eq!(desk.ok(&["show", &ids.join(","), "--json", "number,criteria"]), reply);
    desk.fails(2, &["show", "1,,2"], &["issue number"]);
    let mut text = Cost::default();
    let summary = text.call(&desk, &[&["show"][..], &ids].concat(), 0);
    assert_eq!(summary.lines().count(), 10);
    assert!(summary.starts_with("PAY-8 Backlog  Task 8\nPAY-1 Backlog  Task 1\n"));
    assert!(!summary.contains("Unrelated") && !summary.contains("Proof"));
    text.check(1, 256);
}

#[test]
fn cl_33_bu_16_a_rejected_read_never_prints_a_subset_or_expands_the_selection() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Private title", "--description", "Private body"]);
    desk.ok(&["new", "Other title"]);
    for (id, exit, expected) in [("pay-1", 2, "twice"), ("unrelated", 2, "issue number"), ("OTHER-2", 1, "tracker"), ("9", 1, "PAY-9")] {
        for extra in [&[][..], &["--json", "title,description"]] {
            let mut cost = Cost::default();
            let reply = cost.call(&desk, &[&["show", "1", id, "2"][..], extra].concat(), exit);
            assert!(reply.contains(expected) && !reply.contains("Private") && !reply.contains("Other title"), "{reply}");
            cost.check(1, 192);
        }
    }
    desk.fails(2, &["show", "1", "2", "--json", "typo"], &["unknown field"]);
}

#[test]
fn cl_33_delivery_selects_notes_history_and_comments_without_unrequested_content() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "USD", "--state", "todo", "--description", "Keep the body out"]);
    desk.ok(&["new", "JPY"]);
    desk.ok(&["next", "1"]);
    desk.ok(&["set", "1", "--title", "EUR"]);
    desk.ok(&["comment", "1", "Reviewer input"]);
    desk.ok(&["note", "1", "Local evidence"]);
    let compact = desk.ok(&["show", "2", "1"]);
    assert_eq!(compact, "PAY-2 Backlog  JPY\nPAY-1 In Progress anna  EUR\n");
    for (flag, included, excluded) in
        [("--notes", "Local evidence", "Reviewer input"), ("--comments", "Reviewer input", "Local evidence"), ("--history", "USD", "Reviewer input")]
    {
        let detail = desk.ok(&["show", "2", "1", flag]);
        assert!(detail.contains(included) && !detail.contains(excluded) && !detail.contains("Keep the body out"), "{flag} {detail}");
    }
    let selected: Value = serde_json::from_str(&desk.ok(&["show", "2", "1", "--json", "progress"])).unwrap();
    assert_eq!(selected[1]["progress"]["notes"], json!(["Local evidence"]));
    assert!(selected[0].get("title").is_none());
    assert_eq!(desk.ok(&["show", "2", "--json", "name"]), "{\"name\":\"PAY-2\"}\n");
    assert!(desk.ok(&["show", "1"]).contains("Keep the body out"));
}

#[test]
fn cl_33_known_and_missing_ids_are_read_from_one_refreshed_snapshot() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "First"]);
    ben.ok(&["show", "1"]);
    anna.ok(&["set", "1", "--title", "Changed"]);
    anna.ok(&["new", "Second"]);
    assert_eq!(ben.ok(&["show", "1", "2", "--json", "title"]), "[{\"title\":\"Changed\"},{\"title\":\"Second\"}]\n");
    anna.ok(&["set", "1", "2", "--priority", "high"]);
    assert_eq!(ben.ok(&["show", "2", "1", "--fresh", "--json", "priority"]), "[{\"priority\":2},{\"priority\":2}]\n");
}

#[test]
fn cl_30_is_12_bu_13_impact_shows_distinct_downstream_work_and_actual_unlocks() {
    let (_world, desk) = World::new("sqlite");
    let new = |title: &str, extra: &[&str]| {
        desk.ok(&[&["new", title, "--state", "todo"][..], extra].concat());
    };
    new("Schema", &["--description", &"omit ".repeat(600)]);
    new("Repository", &["--blocked-by", "1"]);
    new("Migration", &["--blocked-by", "1"]);
    new("API", &["--blocked-by", "2"]);
    new("CLI", &["--blocked-by", "2,3"]);
    new("Security", &[]);
    new("Other", &[]);
    let unchanged = ["ls", "--all", "--json", "name,state,history,runs,blocked_by"];
    let before = desk.ok(&unchanged);
    let mut cost = Cost::default();
    let text = cost.call(&desk, &["impact", "1"], 0);
    for phrase in ["PAY-1 ready", "blocks PAY-2, PAY-3", "4 downstream", "indirect PAY-4, PAY-5", "unlocks PAY-2, PAY-3"] {
        assert!(text.contains(phrase), "{phrase}: {text}");
    }
    assert!(!text.contains("omit") && !text.contains("PAY-7"));
    cost.check(1, 192);
    let mut detail = Cost::default();
    let report: Value = serde_json::from_str(&detail.call(&desk, &["impact", "1", "--json"], 0)).unwrap();
    detail.check(1, 280);
    assert_eq!(report["name"], "PAY-1");
    assert_eq!(report["ready"], true);
    assert_eq!(report["blocked_by"], json!([]));
    assert_eq!(report["blocks"], json!([2, 3]));
    assert_eq!(report["downstream"], json!([2, 3, 4, 5]));
    assert_eq!(report["unlocks"], json!([2, 3]));
    let shorter = desk.ok(&["impact", "1", "--limit", "1"]);
    assert!(shorter.contains("--limit 4"), "{shorter}");
    desk.fails(2, &["impact", "1", "--limit", "2", "--json"], &["--limit 4"]);
    assert_eq!(before, desk.ok(&unchanged));
    desk.ok(&["milestone", "Payments"]);
    desk.ok(&["set", "3", "--milestone", "1", "--blocked-by", "6"]);
    assert!(!desk.ok(&["ls", "--milestone", "1"]).contains("Security"));
    let inspect = |id| serde_json::from_str::<Value>(&desk.ok(&["impact", id, "--json", "--fresh"])).unwrap();
    let check = inspect("3");
    assert_eq!(check["blocked_by"], json!([1, 6]));
    assert!(check["reason"].as_str().unwrap().contains("PAY-6"));
    assert_eq!(inspect("1")["unlocks"], json!([2]));
    assert!(desk.ok(&["next"]).starts_with("PAY-1 In Progress"));
    desk.ok(&["finish", "1", "Created"]);
    assert!(inspect("1")["reason"].as_str().unwrap().contains("Review"));
    assert_eq!(inspect("3")["blocked_by"], json!([1, 6]));
    desk.ok(&["set", "1", "--state", "done"]);
    assert!(desk.ok(&["next"]).starts_with("PAY-2 In Progress"));
    assert_eq!(inspect("1")["unlocks"], json!([]));
    assert_eq!(inspect("3")["blocked_by"], json!([6]));
    assert_eq!(inspect("2")["unlocks"], json!([4]));
    desk.fails(1, &["impact", "99"], &["PAY-99"]);
}

#[test]
fn cl_30_bu_13_impact_refreshes_a_missing_target_in_one_call() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["status", "--fresh"]);
    ben.ok(&["new", "External", "--state", "todo"]);
    let mut cost = Cost::default();
    let result = cost.call(&anna, &["impact", "1"], 0);
    assert!(result.contains("PAY-1 ready"), "{result}");
    cost.check(1, 64);
}

#[test]
fn is_12_cl_30_bu_13_impact_includes_all_external_blockers_of_planned_parts() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["milestone", "External"]);
    for title in ["Direct", "First", "Second", "Shared"] {
        desk.ok(&["new", title, "--milestone", "1", "--state", "todo"]);
    }
    desk.ok(&["new", "API", "--blocked-by", "2,4"]);
    desk.ok(&["new", "Tests", "--blocked-by", "3,4,5"]);
    desk.ok(&["batch", "Refunds", "5", "6", "--state", "todo", "--blocked-by", "1"]);
    let mut cost = Cost::default();
    let text = cost.call(&desk, &["impact", "7"], 0);
    assert!(text.contains("blocked by PAY-1") && text.contains("parts blocked by PAY-2, PAY-3, PAY-4"), "{text}");
    cost.check(1, 192);
    let mut json_cost = Cost::default();
    let report: Value = serde_json::from_str(&json_cost.call(&desk, &["impact", "7", "--json"], 0)).unwrap();
    assert_eq!(report["blocked_by"], json!([1]));
    assert_eq!(report["part_blockers"], json!([2, 3, 4]));
    json_cost.check(1, 280);
    desk.fails(2, &["impact", "7", "--limit", "1", "--json"], &["--limit 3"]);
    assert!(desk.ok(&["impact", "7", "--limit", "1"]).contains("(1 of 3)"));
    desk.ok(&["set", "1", "2", "--state", "done"]);
    let report: Value = serde_json::from_str(&desk.ok(&["impact", "7", "--json"])).unwrap();
    assert_eq!(report["part_blockers"], json!([3, 4]));
    desk.ok(&["set", "3", "4", "--state", "done"]);
    let report: Value = serde_json::from_str(&desk.ok(&["impact", "7", "--json"])).unwrap();
    assert_eq!(report["ready"], true);
    assert!(report.get("part_blockers").is_none());
    desk.ok(&["next", "7"]);
}

#[test]
fn cl_30_parent_reasons_cannot_bypass_the_impact_limit() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Parent", "--state", "todo"]);
    for n in 1..=4 {
        desk.ok(&["new", &format!("Part {n}"), "--parent", "1", "--state", "todo"]);
    }
    let report = desk.ok(&["impact", "1", "--limit", "1"]);
    assert!(report.contains("--limit 4") && !report.contains("PAY-5"), "{report}");
    desk.fails(2, &["impact", "1", "--limit", "1", "--json"], &["--limit 4"]);
    let complete = desk.ok(&["impact", "1", "--limit", "4", "--json"]);
    assert!(complete.contains("PAY-5"), "{complete}");
}

#[test]
fn is_12_cl_30_impact_respects_parents_batches_and_other_owners() {
    let (world, desk) = World::new("server");
    let ben = world.joins(&desk, "ben", "");
    let inspect = |id| serde_json::from_str::<Value>(&desk.ok(&["impact", id, "--json"])).unwrap();
    desk.ok(&["new", "Umbrella", "--state", "todo"]);
    ben.ok(&["next", "1"]);
    ben.ok(&["release", "1"]);
    desk.ok(&["new", "Child", "--parent", "1", "--state", "todo"]);
    desk.ok(&["new", "Draft", "--blocked-by", "2"]);
    desk.ok(&["batch", "Grouped", "3", "--state", "todo"]);
    desk.ok(&["new", "External", "--state", "todo", "--blocked-by", "3"]);
    desk.ok(&["new", "Other owner", "--state", "todo", "--assignee", "ben", "--blocked-by", "2"]);
    desk.ok(&["new", "Unplanned", "--blocked-by", "2"]);
    assert_eq!(inspect("2")["blocks"], json!([3, 6, 7]));
    assert_eq!(inspect("2")["unlocks"], json!([1, 4]));
    let status: Value = serde_json::from_str(&desk.ok(&["status", "--json"])).unwrap();
    assert_eq!(status["ready"], 1);
    assert_eq!(status["blocked"], 3);
    assert!(inspect("3")["reason"].as_str().unwrap().contains("batch PAY-4"));
    let batch = inspect("4");
    assert!(batch["reason"].as_str().unwrap().contains("PAY-2"));
    assert_eq!(batch["unlocks"], json!([]));
    desk.ok(&["set", "2", "--state", "done"]);
    desk.ok(&["next", "4"]);
    desk.ok(&["finish", "3", "4", "Ready"]);
    assert_eq!(inspect("4")["unlocks"], json!([5]));
    desk.ok(&["set", "4", "--state", "done"]);
    assert!(inspect("5")["ready"].as_bool().unwrap());
    assert_eq!(inspect("5")["blocked_by"], json!([]));
}

#[test]
fn bu_05_claim_and_hand_over_without_lookups() {
    let (_world, agent) = World::new("sqlite");
    agent.ok(&["new", "Refund", "--state", "todo", "--description", "Missing currency", "--criterion", "Shows EUR"]);
    let mut cost = Cost::default();
    let task = cost.call(&agent, &["next"], 0);
    for required in ["PAY-1", "Refund", "Missing currency", "[ ]1 Shows EUR"] {
        assert!(task.contains(required), "{task}");
    }
    let reply = cost.call(&agent, &["finish", "1", "Verified EUR", "--met", "1"], 0);
    assert!(reply.contains("PAY-1 Review"), "{reply}");
    cost.check(2, 160);
    let stored: Value = serde_json::from_str(&agent.ok(&["show", "1", "--json", "state,criteria"])).unwrap();
    assert_eq!(stored["state"], "Review");
    assert_eq!(stored["criteria"][0]["done"], true);
}

#[test]
fn bu_06_resume_and_correct_a_refusal_without_help() {
    let (_world, agent) = World::new("sqlite");
    agent.ok(&["new", "Refund", "--state", "todo", "--criterion", "Shows EUR"]);
    agent.ok(&["next"]);
    agent.ok(&["note", "1", "Checked JPY", "--next", "verify euros"]);
    agent.ok(&["stuck", "1", "Which format?"]);
    agent.ok(&["answer", "1", "Use ISO codes"]);
    let mut cost = Cost::default();
    let task = cost.call(&agent, &["next"], 0);
    for required in ["PAY-1", "Checked JPY", "Use ISO codes", "Shows EUR"] {
        assert!(task.contains(required), "{task}");
    }
    let refusal = cost.call(&agent, &["finish", "1", "Verified EUR"], 1);
    assert!(refusal.contains("Shows EUR") && refusal.contains("--met 1"), "{refusal}");
    let reply = cost.call(&agent, &["finish", "1", "Verified EUR", "--met", "1"], 0);
    assert!(reply.contains("PAY-1 Review"), "{reply}");
    cost.check(3, 384);
}

#[test]
fn bu_07_bulk_edit_and_projected_read_each_take_one_call() {
    let (_world, agent) = World::new("sqlite");
    for title in ["Schema", "Client", "Web"] {
        agent.ok(&["new", title, "--description", &"long details ".repeat(100)]);
    }
    let mut edit = Cost::default();
    let reply = edit.call(&agent, &["set", "1", "2", "3", "--priority", "medium"], 0);
    for id in ["PAY-1", "PAY-2", "PAY-3"] {
        assert!(reply.contains(id), "{reply}");
    }
    edit.check(1, 120);
    let mut read = Cost::default();
    let rows = read.call(&agent, &["ls", "--state", "backlog", "--json", "number,priority"], 0);
    let data: Value = serde_json::from_str(&rows).unwrap();
    assert_eq!(data, json!([{"number":1,"priority":3},{"number":2,"priority":3},{"number":3,"priority":3}]));
    read.check(1, 100);
}

fn git_commands(trace: &std::path::Path) -> Vec<String> {
    fs::read_to_string(trace)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|e| e["event"] == "cmd_name" && !e["sid"].as_str().unwrap().contains('/'))
        .map(|e| e["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn gb_01_bu_08_a_fresh_read_of_the_same_revision_checks_the_remote_without_comparing_it_to_itself() {
    let (world, agent) = World::new("git");
    agent.ok(&["new", "Before"]);
    let other = world.joins(&agent, "ben", "");
    let show = ["show", "1", "--fresh", "--json", "title"];
    let trace = world.root.0.join("read");
    let reply = agent.command(&show).env_remove("GIT_TRACE2_PARENT_SID").env("GIT_TRACE2_EVENT", &trace).output().unwrap();
    assert!(reply.status.success() && reply.stderr.is_empty() && reply.stdout.len() <= 32, "{reply:?}");
    assert_eq!(serde_json::from_slice::<Value>(&reply.stdout).unwrap(), json!({"title":"Before"}));
    let commands = git_commands(&trace);
    assert!(commands.iter().any(|op| op == "fetch"), "{commands:?}");
    assert!(!commands.iter().any(|op| matches!(op.as_str(), "merge-base" | "diff-tree" | "cat-file")), "{commands:?}");
    other.ok(&["set", "1", "--title", "After"]);
    let changed = agent.ok(&show);
    assert_eq!(serde_json::from_str::<Value>(&changed).unwrap(), json!({"title":"After"}));
    assert!(changed.len() <= 32);
}

#[test]
fn bu_34_nf_03_handover_confirms_its_notes_without_refetching_its_own_receipt() {
    let (world, agent) = World::new("git");
    for (n, action) in [("1", "finish"), ("2", "stuck")] {
        agent.ok(&["new", "Refund", "--state", "todo"]);
        agent.ok(&["next", n]);
        agent.ok(&["note", n, "local"]);
        let trace = world.root.0.join(action);
        let reply = agent.command(&[action, n, "verified"]).env_remove("GIT_TRACE2_PARENT_SID").env("GIT_TRACE2_EVENT", &trace).output().unwrap();
        assert!(reply.status.success(), "{reply:?}");
        let commands = git_commands(&trace);
        assert_eq!(commands.iter().filter(|name| *name == "push").count(), 1, "{commands:?}");
        assert!(!commands.iter().any(|name| name == "fetch"), "{commands:?}");
        let current = agent.ok(&["show", n, "--json", "progress"]);
        assert!(current.contains("local"), "{current}");
    }
}

#[test]
fn bu_08_warm_git_claim_and_handover_each_publish_once() {
    let (world, agent) = World::new("git");
    agent.ok(&["new", "Refund", "--state", "todo"]);
    for (name, args) in [("claim", &["next"][..]), ("handover", &["finish", "1", "Verified"][..])] {
        let trace = world.root.0.join(name);
        let output = agent.command(args).env_remove("GIT_TRACE2_PARENT_SID").env("GIT_TRACE2_EVENT", &trace).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        // One object check can establish both the type of the base and the presence of its tracker settings.
        let commands = git_commands(&trace);
        assert_eq!(commands.iter().filter(|c| **c == "push").count(), 1, "{name}: {commands:?}");
        assert!(commands.iter().filter(|c| **c == "cat-file").count() <= 1, "{name}: {commands:?}");
    }
    let other = world.joins(&agent, "ben", "");
    assert!(other.ok(&["show", "1", "--fresh"]).contains("PAY-1 Review"));
}

#[test]
fn cl_40_bu_49_pages_neither_repeat_nor_skip_an_issue_and_say_when_they_end() {
    let (_world, desk) = World::new("sqlite");
    for n in 1..=5 {
        desk.ok(&["new", &format!("Plan {n}"), "--state", "todo", "--priority", ["none", "low", "high"][n % 3]]);
    }
    let read = |args: &[&str]| -> Value {
        let base = ["ls", "--all", "--sort", "number", "--limit", "2", "--json", "number"];
        serde_json::from_str(&desk.ok(&[&base[..], args].concat())).unwrap()
    };
    let mut cost = Cost::default();
    let first = cost.call(&desk, &["ls", "--all", "--sort", "number", "--limit", "2", "--json", "number", "--after", "start"], 0);
    cost.check(1, 110);
    let first: Value = serde_json::from_str(&first).unwrap();
    assert_eq!((&first["total"], &first["issues"], &first["previous"]), (&json!(5), &json!([{"number":1},{"number":2}]), &Value::Null));
    let cursor = first["next"].as_str().unwrap();
    // What changes or arrives behind the cursor belongs to the pages still to come.
    desk.ok(&["set", "4", "--state", "canceled"]);
    desk.ok(&["new", "Plan 6"]);
    let second = read(&["--after", cursor]);
    assert_eq!((&second["total"], &second["issues"]), (&json!(6), &json!([{"number":3},{"number":4}])));
    let last = read(&["--after", second["next"].as_str().unwrap()]);
    assert_eq!((&last["issues"], &last["next"]), (&json!([{"number":5},{"number":6}]), &Value::Null));
    assert_eq!(read(&["--before", last["previous"].as_str().unwrap()])["issues"], second["issues"]);
    // Another selection or a change among the issues already read is refused, never passed over.
    let stale = "the issues before this cursor or the options changed";
    desk.fails(1, &["ls", "--sort", "number", "--after", cursor], &[stale]);
    let sorted = ["ls", "--sort", "priority", "--limit", "2", "--after"];
    let page = desk.ok(&[&sorted[..], &["start"]].concat());
    assert!(page.starts_with("PAY-2 Todo High") && page.contains("(1–2 of 4, next: --after 2-"), "{page}");
    let cursor = page.split("--after ").nth(1).unwrap().trim_end_matches(")\n");
    desk.ok(&["set", "2", "--priority", "none"]);
    desk.fails(1, &[&sorted[..], &[cursor]].concat(), &[stale]);
    for bad in ["2", "x-1", "99-0123456789abcdef"] {
        assert_ne!(desk.run(&["ls", "--after", bad]).0, 0, "{bad}");
    }
    desk.fails(2, &["ls", "--after", "start", "--limit", "0"], &["--limit 1"]);
    let end = desk.ok(&["ls", "--after", "start"]);
    assert!(end.contains(", end)\n") && end.ends_with("(1 more in Backlog: --state backlog)\n"), "{end}");
}

#[test]
fn cl_40_issues_without_a_value_come_last_in_both_directions() {
    let (_world, desk) = World::new("sqlite");
    for (title, priority) in [("b", "none"), ("a", "low"), ("c", "urgent"), ("A", "low")] {
        desk.ok(&["new", title, "--state", "todo", "--priority", priority]);
    }
    let order = |sort: &str| {
        let rows: Value = serde_json::from_str(&desk.ok(&["ls", "--sort", sort, "--json", "number"])).unwrap();
        rows.as_array().unwrap().iter().map(|r| r["number"].as_u64().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(order("priority"), [3, 2, 4, 1]);
    assert_eq!(order("priority:desc"), [2, 4, 3, 1]);
    assert_eq!(order("title"), [2, 4, 1, 3]);
    assert_eq!(order("number:desc"), [4, 3, 2, 1]);
    desk.fails(2, &["ls", "--sort", "size"], &["use manual, number, title"]);
}

#[test]
fn cl_40_bu_49_one_call_counts_every_state_exactly() {
    let (_world, desk) = World::new("sqlite");
    assert_eq!(desk.ok(&["ls", "--count"]), "0\n");
    for n in 0..60 {
        desk.ok(&["new", &format!("Plan {n}"), "--state", if n < 55 { "todo" } else { "backlog" }]);
    }
    desk.ok(&["next"]);
    let mut cost = Cost::default();
    assert_eq!(cost.call(&desk, &["ls", "--count"], 0), "55: 54 Todo, 1 In Progress (5 more in Backlog: --state backlog)\n");
    cost.check(1, 70);
    assert_eq!(desk.ok(&["ls", "--count", "--all"]), "60: 5 Backlog, 54 Todo, 1 In Progress\n");
    // Ordinary lists say nothing about pages, so they cost what they did.
    let list = desk.ok(&["ls"]);
    assert!(list.contains("(50 of 55, all: add --limit 55)") && !list.contains("--after"), "{list}");
}

/// The git processes that a command starts itself. Those that git starts in turn are not ours to choose.
fn git_processes(desk: &Desk, args: &[&str]) -> Vec<String> {
    let trace = desk.folder.with_extension("trace");
    let _ = fs::remove_file(&trace);
    let output = desk.command(args).env("GIT_TRACE2_EVENT", &trace).output().unwrap();
    assert!(output.status.success(), "{args:?}: {}", String::from_utf8_lossy(&output.stdout));
    let events = fs::read_to_string(&trace).unwrap_or_default();
    let started = events.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
    started.filter(|e| e["event"] == "start" && !e["sid"].as_str().unwrap().contains('/')).map(|e| e["argv"].to_string()).collect()
}

/// Each process costs the machine more than the work of trk itself.
#[test]
fn bu_50_reading_the_local_copy_starts_no_git_and_a_write_few() {
    let (_world, desk) = World::new("git");
    desk.ok(&["new", "Plan", "--state", "todo"]);
    desk.ok(&["next"]);
    for args in [&["ls"][..], &["show", "1"], &["ls", "--count"], &["note", "1", "Works"]] {
        assert_eq!(git_processes(&desk, args), [""; 0], "{args:?}");
    }
    let read = git_processes(&desk, &["ls", "--fresh"]);
    assert!(read.len() <= 1, "{read:#?}");
    desk.ok(&["note", "1", "Checked", "--flush"]);
    let write = git_processes(&desk, &["set", "1", "--priority", "high"]);
    assert!(write.len() <= 3, "{write:#?}");
}

/// Each publication costs a push over the network and a dozen processes.
#[test]
fn bu_51_waiting_notes_travel_with_the_next_change_of_any_issue() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    for title in ["Rates", "Receipt", "Export"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    let published = || git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).parse::<u32>().unwrap();
    let notes = |id: &str| serde_json::from_str::<Value>(&ben.ok(&["show", id, "--fresh", "--json", "progress"])).unwrap()["progress"]["notes"].clone();
    anna.ok(&["next", "1"]);
    anna.ok(&["next", "2"]);
    anna.ok(&["note", "1", "EUR works"]);
    anna.ok(&["note", "2", "Header done"]);
    let before = published();
    anna.ok(&["set", "3", "--priority", "high"]);
    assert_eq!(published(), before + 1);
    assert_eq!((notes("1"), notes("2")), (json!(["EUR works"]), json!(["Header done"])));
    // The same issue, and an end of the claim the note belongs to.
    anna.ok(&["note", "1", "USD works"]);
    anna.ok(&["set", "1", "--title", "Exchange rates"]);
    assert_eq!((published(), notes("1")), (before + 2, json!(["EUR works", "USD works"])));
    anna.ok(&["note", "2", "Footer done"]);
    anna.ok(&["finish", "1", "Both work"]);
    assert_eq!((published(), notes("2")), (before + 3, json!(["Header done", "Footer done"])));
    // A repair writes records it has read itself, so the notes follow it instead of being overwritten.
    anna.ok(&["note", "2", "Date done"]);
    let damage = world.root.0.join("damage");
    git(&world.root.0, &["clone", "-q", "-b", "trk", "remote.git", "damage"]);
    let file = damage.join("issues/0000/2.json");
    let mut record: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    record["related"] = json!([3]);
    fs::write(&file, record.to_string()).unwrap();
    git(&damage, &["-c", "user.name=x", "-c", "user.email=x@example.invalid", "commit", "-qam", "damage"]);
    git(&damage, &["push", "-q"]);
    assert!(anna.ok(&["doctor", "--repair"]).contains("repaired"));
    assert_eq!((published(), notes("2")), (before + 6, json!(["Header done", "Footer done", "Date done"])));
    // Nothing is left behind that a later command would send again.
    anna.ok(&["set", "3", "--priority", "low"]);
    assert_eq!((published(), notes("1"), notes("2").as_array().unwrap().len()), (before + 7, json!(["EUR works", "USD works"]), 3));
}

/// The note alone makes the command a repetition. Its success may still not be reported before the note is stored.
#[test]
fn bu_51_a_command_fulfilled_by_a_waiting_note_succeeds_only_when_that_is_stored() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Rates", "--state", "todo", "--criterion", "EUR", "--criterion", "USD"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--met", "1"]);
    let hook = world.root.0.join("remote.git/hooks/pre-receive");
    crate::kit::program(&hook, "#!/bin/sh\nexit 1\n");
    assert_ne!(anna.run(&["set", "1", "--met", "1"]).0, 0);
    fs::remove_file(&hook).unwrap();
    anna.ok(&["set", "1", "--met", "1"]);
    let criteria: Value = serde_json::from_str(&ben.ok(&["show", "1", "--fresh", "--json", "criteria"])).unwrap();
    assert_eq!((&criteria["criteria"][0]["done"], &criteria["criteria"][1]["done"]), (&json!(true), &json!(false)));
}

#[test]
fn bu_52_an_agent_that_works_issue_by_issue_is_told_once_how_to_batch() {
    let (world, anna) = World::new("sqlite");
    let person = world.joins(&anna, "ben", "");
    let hint = |desk: &Desk, args: &[&str]| {
        let output = desk.command(args).env("TRK_SESSION", "s1").output().unwrap();
        assert!(output.status.success() && !String::from_utf8_lossy(&output.stdout).contains("one by one"));
        String::from_utf8(output.stderr).unwrap()
    };
    for n in 1..=5 {
        let told = hint(&anna, &["new", &format!("Plan {n}")]);
        assert_eq!(told.contains("trk create-many -"), n == 3, "{n}: {told}");
        assert!(told.len() <= 180);
    }
    // Whoever changes several at once has understood.
    for (n, args) in [["set", "1"].as_slice(), &["set", "2"], &["set", "1", "2"], &["set", "3"], &["set", "4"], &["set", "5"]].iter().enumerate() {
        let told = hint(&anna, &[args, &["--priority", ["low", "high"][n % 2]][..]].concat());
        assert_eq!(told.contains("trk set-many -"), n == 5, "{n}: {told}");
        assert!(told.len() <= 180);
    }
    for n in 1..=4 {
        assert_eq!(hint(&person, &["new", &format!("Idea {n}")]), "");
    }
}
