use crate::{cli::World, kit::git};
use std::{env, fs};

#[test]
fn cl_04_cl_35_bu_23_a_review_answer_follows_an_issue_into_a_new_batch() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["finish", "1", "Checked"]);
    ben.ok(&["answer", "1", "Use EUR"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    let claim = anna.ok(&["next"]);
    let note = anna.ok(&["note", "1", "Updated"]);
    assert_eq!(claim.matches("Use EUR").count(), 1, "{claim}");
    assert!(!note.contains("Use EUR") && claim.len() + note.len() <= 448, "{note}");
}

#[test]
fn cl_35_bu_23_a_comment_from_after_the_claim_snapshot_arrives_with_progress_once() {
    let late = "Keep the tax line";
    let (claim, progress) = claim_with_late_comments("3", &[late], 448);
    assert!(!claim.contains(late), "{claim}");
    assert!(progress.contains("new comment PAY-3/C"), "{progress}");
}

#[test]
fn cl_35_bu_23_three_part_comments_racing_the_claim_arrive_once() {
    claim_with_late_comments("2", &["Keep receipt", "Round cents", "Show VAT"], 544);
}

fn claim_with_late_comments(issue: &str, late: &[&str], max_reply_bytes: usize) -> (String, String) {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Other work", "--state", "todo"]);
    anna.ok(&["new", "Tax"]);
    anna.ok(&["batch", "Receipt", "2", "--state", "todo"]);
    let early = "Use EUR";
    ben.ok(&["comment", "2", early]);
    anna.ok(&["next", "1"]);
    anna.ok(&["note", "1", "Waiting note"]);

    // Let Ben publish after the claim push succeeds and before it is answered. Ben has a separate clone and can publish while Git waits.
    let bin = world.root.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let wrapper = bin.join("git");
    let reviewer_reply = world.root.0.join("reviewer-reply");
    crate::kit::program(
        &wrapper,
        r#"#!/bin/sh
set -e
PATH=${PATH#*:}
export PATH
for argument in "$@"; do
    if [ "$argument" = push ] && [ ! -e "$TRK_TEST_REVIEWER_REPLY" ]; then
        git "$@"
        cd "$TRK_TEST_REVIEWER_FOLDER"
        unset TRK_SESSION
        export XDG_CONFIG_HOME="$TRK_TEST_REVIEWER_CONFIG" XDG_DATA_HOME="$TRK_TEST_REVIEWER_DATA" TRK_MEMBER=ben TRK_AGENT=''
        while IFS= read -r comment; do
            "$TRK_TEST_PROGRAM" comment "$TRK_TEST_COMMENT_ISSUE" "$comment" < /dev/null
        done > "$TRK_TEST_REVIEWER_REPLY" 2>&1 <<EOF
$TRK_TEST_COMMENTS
EOF
        exit 0
    fi
done
exec git "$@"
"#,
    );
    let path = env::join_paths(std::iter::once(bin).chain(env::split_paths(&env::var_os("PATH").unwrap()))).unwrap();
    let (mut calls, mut bytes) = (0, 0);
    let comments = late.join("\n");
    let mut worker = |args: &[&str]| {
        let output = anna
            .command(args)
            .env("TRK_SESSION", "worker")
            .env("PATH", &path)
            .env("TRK_TEST_PROGRAM", env!("CARGO_BIN_EXE_trk"))
            .env("TRK_TEST_REVIEWER_FOLDER", &ben.folder)
            .env("TRK_TEST_REVIEWER_CONFIG", ben.home.join("config"))
            .env("TRK_TEST_REVIEWER_DATA", ben.home.join("data"))
            .env("TRK_TEST_REVIEWER_REPLY", &reviewer_reply)
            .env("TRK_TEST_COMMENT_ISSUE", issue)
            .env("TRK_TEST_COMMENTS", &comments)
            .output()
            .unwrap();
        assert!(output.status.success() && output.stderr.is_empty(), "{args:?}: {output:?}");
        calls += 1;
        bytes += output.stdout.len();
        String::from_utf8(output.stdout).unwrap()
    };

    let claim = worker(&["next", "3"]);
    assert!(claim.starts_with("PAY-3 In Progress"), "{claim}");
    let told = fs::read_to_string(&reviewer_reply).unwrap();
    assert!(told.lines().count() == late.len() && told.lines().all(|line| line.starts_with(&format!("PAY-{issue}/C")) && line.ends_with(" added")), "{told}");
    assert_eq!(
        git(&world.root.0.join("remote.git"), &["log", &format!("-{}", late.len() + 1), "--format=%s", "trk"]),
        format!("{}PAY-3 claimed", format!("PAY-{issue} comment\n").repeat(late.len()))
    );

    // Any other command of this clone can fetch the comments. They are still new to the worker, whose claim did not show them.
    anna.ok(&["ls", "--fresh"]);
    let progress = worker(&["note", "3", "Checked tax"]);
    assert!(progress.starts_with("PAY-3 noted\n"), "{progress}");
    for &comment in late {
        assert_eq!(claim.matches(comment).count() + progress.matches(comment).count(), 1, "{comment:?} in:\n{claim}{progress}");
    }
    assert!(claim.contains(early) && !progress.contains(early) && !progress.contains("new in this batch"), "{claim}{progress}");
    let finish = worker(&["finish", "2", "3", "Verified"]);
    assert_eq!(finish, "PAY-2 Review\nPAY-3 Review\n");
    assert_eq!(calls, 3);
    assert!(bytes <= max_reply_bytes, "{bytes} reply bytes");

    let stored = ben.ok(&["show", "2", "3", "--fresh", "--comments"]);
    assert_eq!(stored.matches(" Review").count(), 2, "{stored}");
    for &comment in late {
        assert_eq!(stored.matches(comment).count(), 1, "{stored}");
    }
    (claim, progress)
}

#[test]
fn cl_35_bu_23_a_reviewed_part_summary_cannot_acknowledge_unprinted_feedback() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Part"]);
    anna.ok(&["batch", "All", "1", "--state", "todo"]);
    anna.ok(&["next", "2"]);
    anna.ok(&["finish", "1", "First pass"]);
    let comment = "Check shipping";
    ben.ok(&["comment", "1", comment]);
    let summary = anna.ok(&["show", "2", "--fresh"]);
    assert!(!summary.contains(comment), "{summary}");
    let progress = anna.ok(&["note", "2", "Checking"]);
    assert_eq!(progress.matches(comment).count(), 1, "{progress}");
    assert!(!progress.contains("First pass") && !progress.contains("new in this batch"), "{progress}");
    assert!(!anna.ok(&["show", "2", "--fresh"]).contains(comment));
    let finished = anna.ok(&["finish", "2", "Verified"]);
    assert!(!finished.contains(comment) && progress.len() + finished.len() <= 160, "{progress} {finished}");
}

#[test]
fn cl_35_bu_23_stuck_delivers_feedback_on_both_parts_leaving_the_batch() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    for title in ["Tax", "Receipt", "Export"] {
        anna.ok(&["new", title]);
    }
    anna.ok(&["set", "2", "--blocked-by", "1"]);
    anna.ok(&["batch", "Payments", "1", "2", "3", "--state", "todo"]);
    let claim = anna.ok(&["next", "4"]);
    ben.ok(&["comment", "1", "Confirm rate"]);
    ben.ok(&["comment", "2", "Keep receipt"]);
    let reply = anna.ok(&["stuck", "1", "Missing credentials"]);
    assert!(reply.starts_with("PAY-1 Needs Attention\nPAY-2 Todo\n") && reply.contains("they left the batch"), "{reply}");
    for (issue, comment) in [("PAY-1", "Confirm rate"), ("PAY-2", "Keep receipt")] {
        let prefix = format!("new comment {issue}/C");
        assert_eq!(reply.matches(comment).count(), 1, "{reply}");
        assert!(reply.lines().any(|line| line.starts_with(&prefix) && line.ends_with(comment)), "{reply}");
    }
    assert!(!reply.contains("Missing credentials"), "{reply}");
    assert!(claim.len() + reply.len() <= 544, "{claim}{reply}");
}

#[test]
fn cl_35_bu_23_show_delivers_all_unread_part_comments_without_repeating_them_at_progress() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    let claim = anna.ok(&["next", "2"]);
    let comments = ["Use EUR", "Round cents", "Show VAT"];
    for comment in comments {
        ben.ok(&["comment", "1", comment]);
    }
    let shown = anna.ok(&["show", "1", "--fresh"]);
    for comment in comments {
        assert_eq!(shown.matches(comment).count(), 1, "{shown}");
    }
    let note = anna.ok(&["note", "2", "Updated"]);
    assert_eq!(note, "PAY-2 noted\n");
    assert!(claim.len() + shown.len() + note.len() <= 448, "{claim}{shown}{note}");
}

#[test]
fn cl_35_bu_23_finishing_delivers_an_earlier_comment_matching_the_summary() {
    let (_world, anna) = World::new("sqlite");
    let call = |session: &str, args: &[&str]| {
        let output = anna.command(args).env("TRK_SESSION", session).output().unwrap();
        assert!(output.status.success() && output.stderr.is_empty(), "{args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    anna.ok(&["new", "Tax"]);
    anna.ok(&["new", "Receipt"]);
    anna.ok(&["batch", "Payments", "1", "2", "--state", "todo"]);
    let claim = call("worker", &["next", "3"]);
    call("other", &["comment", "1", "Checked"]);
    let finish = call("worker", &["finish", "2", "Checked"]);
    assert!(finish.starts_with("PAY-2 Review\nnew comment PAY-1/C") && finish.trim_end().ends_with(": Checked"), "{finish}");
    assert_eq!(finish.matches("Checked").count(), 1, "{finish}");
    let note = call("worker", &["note", "3", "Updated"]);
    assert_eq!(note, "PAY-3 noted\n");
    assert!(claim.len() + finish.len() + note.len() <= 448, "{claim}{finish}{note}");
}

#[test]
fn cl_07_cl_35_bu_15_a_lost_handover_with_matching_comments_repeats_only_the_feedback() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["next", "2"]);
    let finish = ["finish", "1", "Checked"];
    ben.ok(&["comment", "1", "Checked"]);
    crate::retry::unread(&anna, &finish);
    ben.ok(&["comment", "1", "Checked"]);
    let retry = anna.ok(&finish);
    assert_eq!(retry.matches("new comment PAY-1/C").count(), 2, "{retry}");
    assert_eq!(retry.matches("Checked").count(), 2, "{retry}");
    assert!(retry.starts_with("PAY-1 Review\n") && retry.len() <= 160, "{retry}");
    assert_eq!(anna.ok(&["note", "2", "Updated"]), "PAY-2 noted\n");
    let result = ben.ok(&["show", "1", "--fresh", "--json", "comments,state"]);
    let issue: serde_json::Value = serde_json::from_str(&result).unwrap();
    assert_eq!(issue["state"], "Review");
    assert_eq!(issue["comments"].as_array().unwrap().len(), 3);
}

#[test]
fn cl_35_bu_23_a_detached_receipt_belongs_to_the_batch_even_when_a_later_claim_is_related() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax"]);
    anna.ok(&["new", "Invoice", "--blocked-by", "1"]);
    anna.ok(&["new", "Export"]);
    anna.ok(&["batch", "Payments", "1", "2", "3", "--state", "todo"]);
    anna.ok(&["new", "Separate", "--relates", "1", "--state", "todo"]);
    anna.ok(&["next", "4"]);
    anna.ok(&["next", "5"]);
    ben.ok(&["comment", "2", "Keep receipt"]);
    let stuck = ["stuck", "1", "Missing credentials"];
    crate::retry::unread(&anna, &stuck);
    let retry = anna.ok(&stuck);
    assert!(retry.contains("rest of PAY-4") && retry.contains("PAY-2 Todo") && !retry.contains("PAY-5"), "{retry}");
    assert_eq!(retry.matches("Keep receipt").count(), 1, "{retry}");
    assert!(!retry.contains(stuck[2]) && retry.len() <= 192, "{retry}");
    assert_eq!(anna.ok(&["note", "5", "Continued"]), "PAY-5 noted\n");
}

#[test]
fn cl_35_bu_23_repeating_stuck_after_a_lost_reply_delivers_the_detached_dependent_once() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax"]);
    anna.ok(&["new", "Invoice", "--blocked-by", "1"]);
    anna.ok(&["new", "Export"]);
    anna.ok(&["batch", "Payments", "1", "2", "3", "--state", "todo"]);
    let claim = anna.ok(&["next", "4"]);
    let comments = ["Keep receipt", "Round cents", "Show VAT"];
    for comment in comments {
        ben.ok(&["comment", "2", comment]);
    }

    let stuck = ["stuck", "1", "Missing credentials"];
    crate::retry::unread(&anna, &stuck);
    let stored = || {
        let reply = ben.ok(&["show", "1", "2", "--fresh", "--json", "state,parent,related,comments"]);
        serde_json::from_str::<serde_json::Value>(&reply).unwrap()
    };
    // The dependency can change after the confirmed write. Its current value cannot identify that result.
    ben.ok(&["set", "2", "--not-blocked-by", "1"]);
    let before = stored();
    assert_eq!(before[0]["state"], "Needs Attention", "{before}");
    assert_eq!(before[1]["state"], "Todo", "{before}");
    for part in before.as_array().unwrap() {
        assert_eq!(part["parent"], serde_json::Value::Null, "{before}");
        assert_eq!(part["related"], serde_json::json!([4]), "{before}");
    }
    let texts = |part: usize| before[part]["comments"].as_array().unwrap().iter().map(|comment| comment["text"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(texts(0), [stuck[2]]);
    assert_eq!(texts(1), comments);

    let retry = anna.ok(&stuck);
    assert!(!retry.contains(stuck[2]), "{retry}");
    assert!(retry.starts_with("PAY-1 Needs Attention\nPAY-2 Todo\n") && retry.contains("they left the batch"), "{retry}");
    for comment in comments {
        assert_eq!(retry.matches(comment).count(), 1, "{retry}");
        assert!(retry.lines().any(|line| line.starts_with("new comment PAY-2/C") && line.ends_with(comment)), "{retry}");
    }
    let note = anna.ok(&["note", "4", "Updated"]);
    assert_eq!(note, "PAY-4 noted\n");
    assert_eq!(stored(), before);
    assert!(claim.len() + retry.len() + note.len() <= 544, "{claim}{retry}{note}");
}

#[test]
fn cl_35_bu_23_show_delivers_all_unread_part_comments_with_a_later_related_claim() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Tax"]);
    anna.ok(&["batch", "Payments", "1", "--state", "todo"]);
    anna.ok(&["new", "Export", "--relates", "1", "--state", "todo"]);
    let batch = anna.ok(&["next", "2"]);
    let related = anna.ok(&["next", "3"]);
    let comments = ["Use EUR", "Round cents", "Show VAT"];
    for comment in comments {
        ben.ok(&["comment", "1", comment]);
    }
    let shown = anna.ok(&["show", "1", "--fresh"]);
    for comment in comments {
        assert_eq!(shown.matches(comment).count(), 1, "{shown}");
    }
    let note = anna.ok(&["note", "2", "Updated"]);
    assert_eq!(note, "PAY-2 noted\n");
    assert!(batch.len() + related.len() + shown.len() + note.len() <= 451, "{batch}{related}{shown}{note}");
}

/// A batch of two parts, of which the second waits for the first, and a comment on each that its worker has not seen.
fn batch_with_unread_comments() -> (World, crate::cli::Desk, crate::cli::Desk) {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    for title in ["Tax", "Receipt", "Export"] {
        anna.ok(&["new", title]);
    }
    anna.ok(&["set", "2", "--blocked-by", "1"]);
    anna.ok(&["batch", "Payments", "1", "2", "3", "--state", "todo"]);
    anna.ok(&["next", "4"]);
    ben.ok(&["comment", "1", "Confirm rate"]);
    ben.ok(&["comment", "2", "Keep receipt"]);
    (world, anna, ben)
}

#[test]
fn cl_35_bu_23_a_blocking_question_delivers_feedback_on_every_part_that_leaves() {
    let (_world, anna, ben) = batch_with_unread_comments();
    let ask = ["ask", "1", "Which rate?", "--blocking"];
    crate::retry::unread(&anna, &ask);
    let reply = anna.ok(&ask);
    for comment in ["Confirm rate", "Keep receipt"] {
        assert_eq!(reply.matches(comment).count(), 1, "{reply}");
    }
    // What is said there later is for whoever works on the part next.
    ben.ok(&["comment", "2", "Later"]);
    assert_eq!(anna.ok(&["note", "4", "Goes on"]), "PAY-4 noted\n");
    assert_eq!(anna.ok(&["finish", "3", "Exported"]), "PAY-3 Review\n");
}

#[test]
fn cl_35_bu_23_a_lost_stuck_reply_is_recovered_after_a_person_has_answered() {
    let (_world, anna, ben) = batch_with_unread_comments();
    let stuck = ["stuck", "1", "Missing credentials"];
    crate::retry::unread(&anna, &stuck);
    ben.ok(&["answer", "1", "They are in the vault"]);
    let reply = anna.ok(&stuck);
    assert!(reply.contains("they left the batch") && reply.matches("Keep receipt").count() == 1, "{reply}");
    let before = ben.ok(&["show", "1", "--fresh", "--json", "state,comments,runs"]);
    // Claimed on its own since then, the part has nothing to do with the old departure any more.
    anna.ok(&["next", "1"]);
    let again = ["stuck", "1", "Vault is locked"];
    crate::retry::unread(&anna, &again);
    let reply = anna.ok(&again);
    assert!(reply.starts_with("PAY-1 Needs Attention\n") && !reply.contains("new comment"), "{reply}");
    assert_ne!(ben.ok(&["show", "1", "--fresh", "--json", "state,comments,runs"]), before);
}

#[test]
fn cl_35_a_repeated_handover_does_not_return_its_own_words_as_news() {
    let (_world, anna) = World::new("sqlite");
    for (command, text) in [("finish", "Printed EUR"), ("stuck", "Missing credentials")] {
        let id = anna.ok(&["new", command, "--state", "todo"]).split_whitespace().next().unwrap().to_owned();
        anna.ok(&["next", &id]);
        crate::retry::unread(&anna, &[command, &id, text]);
        let reply = anna.ok(&[command, &id, text]);
        assert!(!reply.contains(text), "{reply}");
    }
}
