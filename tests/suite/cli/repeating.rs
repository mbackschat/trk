//! A repeated command changes nothing twice and undoes nothing of others.
use super::*;

#[test]
fn cl_03_repeating_a_killed_command_changes_nothing_twice() {
    let (world, anna) = World::new("git");
    let new = ["new", "Refund lacks currency", "--state", "todo", "--criterion", "Builds"];
    killed_before_the_reply(&world, &anna, &new);
    assert_eq!(anna.ok(&new), "PAY-1 Todo  Refund lacks currency\n1 \"done when\" point\n");
    assert_eq!(anna.ok(&["ls", "--fresh"]), "PAY-1 Todo  Refund lacks currency\n");
    // The result is known now, so the same words are a new wish.
    let again =
        "PAY-2 Todo  Refund lacks currency\n1 \"done when\" point\nsimilar: PAY-1 Todo  Refund lacks currency. If it is the same: trk set 2 --duplicate-of 1\n";
    assert_eq!(anna.ok(&new), again);

    killed_before_the_reply(&world, &anna, &["next"]);
    assert!(anna.ok(&["next"]).starts_with("PAY-1 In Progress anna"));
    anna.ok(&["note", "1", "it is mine"]);
    assert!(anna.ok(&["next"]).starts_with("PAY-2 In Progress anna"));
}

#[test]
fn cl_03_a_failed_repetition_does_not_forget_the_first_attempt() {
    let (world, anna) = World::new("git");
    let (remote, gone) = (world.root.0.join("remote.git"), world.root.0.join("gone.git"));
    for command in [&["new", "Refund", "--state", "todo"][..], &["next"]] {
        killed_before_the_reply(&world, &anna, command);
        fs::rename(&remote, &gone).unwrap();
        let (code, text) = anna.run(command);
        assert!(code != 0 && text.contains("not known whether"), "{code} {text}");
        fs::rename(&gone, &remote).unwrap();
        assert!(anna.ok(command).starts_with("PAY-1 "));
    }
    assert_eq!(anna.ok(&["ls", "--fresh"]).lines().count(), 1);
    assert!(anna.ok(&["note", "1", "mine"]).starts_with("PAY-1 noted"));
}

#[test]
fn cl_07_repeating_a_command_does_not_undo_what_others_did_since() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    for command in [&["release", "1"][..], &["set", "1", "--state", "todo", "--assignee", "none"], &["answer", "1", "use the new one"]] {
        if command[0] == "answer" {
            anna.ok(&["next"]);
            anna.ok(&["stuck", "1", "which API?"]);
        } else {
            anna.ok(&["next"]);
        }
        killed_before_the_reply(&world, &anna, command);
        ben.ok(&["set", "1", "--assignee", "none"]);
        assert!(ben.ok(&["next"]).starts_with("PAY-1 In Progress ben"));
        let reply = anna.ok(command);
        assert!(reply.starts_with("PAY-1 In Progress") && reply.contains("was already stored"), "{command:?}: {reply}");
        ben.ok(&["note", "1", "still mine"]);
        ben.ok(&["release", "1"]);
    }
    // A program can name the run, and that of another one is something else.
    let run = || {
        serde_json::from_str::<serde_json::Value>(&anna.ok(&["show", "1", "--json", "runs"])).unwrap()["runs"].as_array().unwrap().last().unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    anna.ok(&["next"]);
    killed_before_the_reply(&world, &anna, &["release", "1", "--run", &run()]);
    anna.ok(&["next"]);
    let reply = anna.ok(&["release", "1", "--run", &run()]);
    assert!(reply.starts_with("PAY-1 Todo"), "{reply}");
}

#[test]
fn notes_without_a_text_also_survive_a_lost_claim() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo", "--criterion", "covers JPY"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--plan", "reproduce", "--plan", "fix", "--tick", "1", "--met", "1"]);
    ben.ok(&["release", "1"]);
    anna.fails(1, &["finish", "1", "x"], &["no longer holds"]);
    let shown = anna.ok(&["show", "1"]);
    assert!(shown.contains("plan: [x]1 reproduce  [ ]2 fix") && shown.contains("met: covers JPY"), "{shown}");
}

/// Whoever starts the command and does not get the reply, here because of a closed pipe, will repeat it.
#[test]
fn cl_03_a_change_whose_reply_nobody_could_read_is_not_doubled() {
    let (_world, anna) = World::new("sqlite");
    let unread = |arguments: &[&str]| {
        let mut child = anna.command(arguments).spawn().unwrap();
        drop(child.stdout.take());
        child.wait().unwrap();
    };
    unread(&["new", "a"]);
    assert_eq!(anna.ok(&["new", "a"]), "PAY-1 Backlog  a\n");
    unread(&["comment", "1", "any news?"]);
    anna.ok(&["comment", "1", "something else"]);
    let reply = anna.ok(&["comment", "1", "any news?"]);
    assert!(reply.contains("has this comment already") && !reply.contains("added"), "{reply}");
    assert_eq!(anna.ok(&["show", "1"]).matches("any news?").count(), 1);
    // The reply said so, and now it is meant.
    assert_eq!(anna.ok(&["comment", "1", "any news?"]), "PAY-1/C3 added\n");
    assert_eq!(anna.ok(&["show", "1", "--comments"]).matches("any news?").count(), 2);
    unread(&["batch", "b", "1"]);
    assert!(anna.ok(&["batch", "b", "1"]).starts_with("PAY-2"));
    assert_eq!(anna.ok(&["ls", "--all"]).lines().count(), 2);
}

#[test]
fn cl_03_a_repeated_command_is_recognized_after_the_tracker_has_moved() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    killed_before_the_reply(&world, &anna, &["new", "a"]);
    ben.ok(&["move", "main", "second", "--branch", "trk-second"]);
    anna.fails(1, &["new", "a"], &["has moved"]);
    fs::copy(ben.folder.join(".trk/config.toml"), anna.folder.join(".trk/config.toml")).unwrap();
    assert_eq!(anna.ok(&["new", "a"]), "PAY-1 Backlog  a\n");
    assert_eq!(anna.ok(&["ls", "--all", "--fresh"]).lines().count(), 1);
}

#[test]
fn is_09_cl_07_cl_32_reopened_review_points_block_new_part_and_parent_handover() {
    for retry_part in [false, true] {
        let (world, anna) = World::new("sqlite");
        let ben = world.joins(&anna, "ben", "");
        anna.ok(&["new", "Tax", "--criterion", "Posted", "--criterion", "Rounded"]);
        anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
        anna.ok(&["next"]);
        let finish = ["finish", "1", "Delivered", "--met", "1,2"];
        anna.ok(&finish);
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--not-met", "2"]);
        let states = ["show", "1", "2", "--fresh", "--json", "criteria,comments,history,state"];
        let before = ben.ok(&states);
        anna.ok(&finish);
        assert_eq!(anna.ok(&states), before);
        let target = if retry_part { "1" } else { "2" };
        let (code, refusal) = anna.run(&["finish", target, "Corrected"]);
        let hint = if retry_part { "retry with --met 2" } else { "trk note PAY-1 --met 2" };
        assert!(code == 1 && refusal.contains("PAY-1") && refusal.contains("Rounded") && refusal.contains(hint) && refusal.len() <= 224, "{code} {refusal}");
        assert_eq!(ben.ok(&states), before);
        if retry_part {
            anna.ok(&["finish", "1", "Corrected", "--met", "2"]);
        } else {
            anna.ok(&["note", "1", "--met", "2"]);
        }
        assert!(anna.ok(&["finish", "2", "All checked"]).contains("PAY-2 Review"));
        let final_state: Value = serde_json::from_str(&ben.ok(&states)).unwrap();
        assert_eq!(final_state[0]["criteria"][1]["done"], true);
        assert_eq!(final_state[0]["comments"].as_array().unwrap().len(), 1 + usize::from(retry_part));
    }
}

#[test]
fn is_09_cl_07_bu_15_a_run_survives_a_change_of_agent_display_name() {
    let (world, mut anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "Verified"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    assert_eq!(session(&anna, "worker", &["next"]).0, 0);
    let finish = ["finish", "1", "Delivered", "--met", "1"];
    assert_eq!(session(&anna, "worker", &finish).0, 0);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--not-met", "1"]);
    let read = ["show", "1", "--fresh", "--json", "criteria,history,comments"];
    let before = ben.ok(&read);
    anna.agent = "other";
    let (code, receipt) = session(&anna, "worker", &finish);
    assert!(code == 0 && receipt.len() <= 32, "{code} {receipt}");
    assert_eq!(ben.ok(&read), before);
}

#[test]
fn cl_07_bu_15_retrying_a_part_handover_keeps_a_reviewers_checkbox_decision() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "Verified"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next"]);
    let finish = ["finish", "1", "Delivered", "--met", "1"];
    crate::retry::unread(&anna, &finish);
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--not-met", "1"]);
    let before = ben.ok(&["show", "1", "--json", "criteria,history,comments"]);
    let comments = ben.ok(&["show", "1", "--json", "comments"]);
    assert!(!comments.contains("handover_run") && comments.len() <= 128, "{comments}");
    assert!(anna.ok(&finish).len() <= 32);
    assert_eq!(anna.ok(&["show", "1", "--fresh", "--json", "criteria,history,comments"]), before);
}

#[test]
fn is_09_cl_07_bu_15_review_history_preserves_marks_after_a_legacy_deduplication() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "Test USD"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["comment", "1", "Verified"]);
    anna.ok(&["finish", "1", "Legacy result", "--met", "1"]);
    // The older client moved the part to Review but skipped appending a summary equal to its last comment.
    crate::repair::tamper(&world, "issues/1", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        let comments = issue["comments"].as_array_mut().unwrap();
        assert_eq!(comments.pop().unwrap()["text"], "Legacy result");
        assert_eq!(comments.len(), 1);
        assert_eq!(comments[0]["text"], "Verified");
        assert_eq!(comments[0].get("handover_run"), Some(&Value::Null));
        Some(issue.to_string())
    });
    ben.ok(&["show", "1", "--fresh"]);
    ben.ok(&["set", "1", "--not-met", "1"]);
    let read = ["show", "1", "--fresh", "--json", "state,criteria,comments,history"];
    let before = ben.ok(&read);
    let issue: Value = serde_json::from_str(&before).unwrap();
    assert_eq!(issue["state"], "Review");
    assert_eq!(issue["criteria"][0]["done"], false);

    let (code, refusal) = anna.run(&["finish", "1", "Verified", "--met", "1"]);
    assert!(code == 1 && refusal.contains("PAY-1") && refusal.contains("new summary") && 2 * refusal.len() <= 150, "{code} {refusal}");
    assert_eq!(ben.ok(&read), before);
}

#[test]
fn is_09_cl_07_bu_15_review_history_accepts_a_summary_already_used_before_attachment() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Receipts"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next", "2"]);
    anna.ok(&["new", "Refund", "--state", "todo", "--criterion", "Test USD"]);
    anna.ok(&["comment", "3", "Verified"]);
    ben.ok(&["set", "3", "--parent", "2"]);
    assert!(anna.ok(&["finish", "3", "Delivered", "--met", "1"]).starts_with("PAY-3 Review\n"));
    ben.ok(&["show", "3", "--fresh"]);
    ben.ok(&["set", "3", "--not-met", "1"]);

    let finish = ["finish", "3", "Verified", "--met", "1"];
    assert_eq!(anna.ok(&finish), "PAY-3 Review\n");
    let read = ["show", "3", "--fresh", "--json", "state,criteria,comments,history"];
    let issue: Value = serde_json::from_str(&ben.ok(&read)).unwrap();
    assert_eq!(issue["state"], "Review");
    assert_eq!(issue["criteria"][0]["done"], true);
    let comments: Vec<_> = issue["comments"].as_array().unwrap().iter().map(|comment| comment["text"].as_str().unwrap()).collect();
    assert_eq!(comments, ["Verified", "Delivered", "Verified"]);

    ben.ok(&["set", "3", "--not-met", "1"]);
    let before = ben.ok(&read);
    let receipt = anna.ok(&finish);
    assert!(receipt.starts_with("PAY-3 Review\n") && receipt.len() <= 32, "{receipt}");
    assert_eq!(ben.ok(&read), before);
}

#[test]
fn is_09_cl_07_bu_15_review_history_refuses_combined_replay_after_a_part_comes_back() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Refund", "--criterion", "Test USD"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "--met", "1"]);
    let finish = ["finish", "1", "2", "Delivered"];
    assert_eq!(anna.ok(&finish), "PAY-1 Review\nPAY-2 Review\n");
    ben.ok(&["answer", "1", "fix X"]);
    let read = ["show", "1", "2", "--fresh", "--json", "state,criteria,comments,history,runs"];
    let before = ben.ok(&read);
    let issues: Value = serde_json::from_str(&before).unwrap();
    assert_eq!(issues[0]["state"], "Todo");
    assert_eq!(issues[1]["state"], "Review");
    assert_eq!(issues[0]["comments"][1]["text"], "fix X");

    let (code, refusal) = anna.run(&finish);
    let guidance = refusal.contains("trk answer PAY-2") || refusal.contains("return PAY-2 to Todo");
    assert!(code == 1 && refusal.contains("PAY-1") && guidance && 2 * refusal.len() <= 150, "{code} {refusal}");
    assert_eq!(ben.ok(&read), before);
}

#[test]
fn cl_07_repeating_finish_does_not_undo_a_reviewers_answer_to_a_part() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    for title in ["a", "b"] {
        anna.ok(&["new", title]);
    }
    anna.ok(&["batch", "all", "1", "2", "--state", "todo"]);
    anna.ok(&["next"]);
    killed_before_the_reply(&world, &anna, &["finish", "1", "did a"]);
    ben.ok(&["answer", "1", "wrong, also handle X"]);
    anna.fails(1, &["finish", "1", "did a"], &["PAY-1", "wrong, also handle X", "new summary"]);
    assert!(anna.ok(&["show", "1"]).starts_with("PAY-1 Todo"));
    assert!(anna.ok(&["finish", "1", "did a and X"]).starts_with("PAY-1 Review"));
    // The part is still in review, so only the comment could be doubled.
    ben.ok(&["comment", "1", "looks good"]);
    anna.ok(&["finish", "1", "did a and X"]);
    assert_eq!(anna.ok(&["show", "1", "--comments"]).matches("did a and X").count(), 1);
    // A text that was a comment before is no repetition.
    anna.ok(&["comment", "2", "did b"]);
    assert!(anna.ok(&["finish", "2", "did b"]).starts_with("PAY-2 Review"));
}

#[test]
fn notes_reach_the_issue_before_it_is_released() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "found it", "--plan", "one", "--plan", "two", "--tick", "1", "--next", "do two"]);
    anna.ok(&["release", "1"]);
    let shown = anna.ok(&["next"]);
    assert!(shown.contains("plan 1/2") && shown.contains("next: do two") && !shown.contains("arrived after"), "{shown}");
}

/// Records move, the IDs of commands do not. So nobody can tell whether the change was stored before, and doing it again might undo Ben's claim.
#[test]
fn cl_07_a_repeated_command_does_no_harm_after_the_tracker_has_moved() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    killed_before_the_reply(&world, &anna, &["release", "1"]);
    ben.ok(&["move", "main", "second", "--branch", "trk-second"]);
    ben.ok(&["next"]);
    fs::copy(ben.folder.join(".trk/config.toml"), anna.folder.join(".trk/config.toml")).unwrap();
    anna.fails(1, &["release", "1"], &["the tracker has moved", "trk show PAY-1", "repeat"]);
    ben.ok(&["finish", "1", "done"]);
}
