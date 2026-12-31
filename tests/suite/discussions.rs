//! Comments that answer, correct or settle others, `docs/specs/discussions.md`.

use crate::cli::World;
use serde_json::{Value, json};

fn data(desk: &crate::cli::Desk, field: &str) -> Value {
    serde_json::from_str::<Value>(&desk.ok(&["show", "1", "--fresh", "--json", field])).unwrap()[field].take()
}

#[test]
fn cl_55_a_comment_keeps_its_number_and_a_discussion_its_state() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "codex");
        anna.ok(&["new", "Retry", "--description", "Try again after 30 and stop.", "--criterion", "Stops", "--state", "todo"]);
        assert_eq!(anna.ok(&["comment", "1", "Seen in the log"]), "PAY-1/C1 added\n", "{kind}");
        anna.fails(1, &["comment", "1", "Which?", "--on", "after 31"], &["\"after 31\" is not in", "Copy the passage exactly"]);
        assert_eq!(anna.ok(&["comment", "1", "s or ms?", "--on", "after 30", "--open"]), "PAY-1/C2 added\n");
        // Both write at the same time, and each is told its own number.
        ben.ok(&["ls", "--fresh"]);
        assert_eq!(anna.ok(&["comment", "1/C1", "Which log?"]), "PAY-1/C3 added. The discussion is not open. --open lists it again\n");
        assert_eq!(ben.ok(&["comment", "PAY-1/c2", "Seconds"]), "PAY-1/C4 added\n");
        // An answer to an answer stays in the discussion, and the settling comment is part of it.
        assert_eq!(anna.ok(&["comment", "1/C4", "Then say so", "--open"]), "PAY-1/C5 added\n");
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--description", "Try again after 30 s and stop.", "--priority", "high"]);
        ben.ok(&["comment", "1/C2", "--resolve"]);
        assert_eq!(data(&anna, "discussions"), json!([]));
        assert_eq!(anna.ok(&["ls", "--has", "open-discussion"]).lines().count(), 1, "nothing is found");
        ben.fails(1, &["comment", "1/C2", "again", "--resolve"], &["C2 is not open"]);
        anna.ok(&["comment", "1/C2", "Also in the help", "--open"]);
        assert!(anna.ok(&["ls", "--has", "open-discussion"]).contains("PAY-1"));
        let open = data(&anna, "discussions");
        let short: Vec<_> =
            open.as_array().unwrap().iter().map(|c| (c["id"].as_str().unwrap(), c["by"].as_str().unwrap(), c["text"].as_str().unwrap())).collect();
        assert_eq!(
            short,
            [
                ("C2", "anna (claude)", "s or ms?"),
                ("C4", "ben (codex)", "Seconds"),
                ("C5", "anna (claude)", "Then say so"),
                ("C6", "ben (codex)", "resolved"),
                ("C7", "anna (claude)", "Also in the help")
            ],
            "{kind}"
        );
        assert_eq!(
            (&open[0]["on"], &open[0]["open"], &open[3]["resolved"], &open[1]["thread"]),
            (&json!("after 30"), &json!(true), &json!(true), &json!("C2"))
        );
        anna.fails(1, &["comment", "1/C9", "x"], &["PAY-1 has no comment C9. The last one is C7"]);
        anna.fails(2, &["comment", "1", "--resolve"], &["name the comment"]);
        anna.fails(2, &["comment", "1/Q2", "x"], &["is no comment"]);
    }
}

#[test]
fn cl_56_nothing_said_meanwhile_is_settled_or_replaced() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    let agent = world.joins(&anna, "ben", "codex");
    let anna = world.joins(&anna, "anna", "");
    anna.ok(&["new", "Retry", "--state", "todo"]);
    anna.ok(&["comment", "1", "Which unit?", "--open"]);
    agent.ok(&["ls", "--fresh"]);
    anna.ok(&["ls", "--fresh"]);
    ben.ok(&["ls", "--fresh"]);
    ben.ok(&["comment", "1/C1", "Wait, minutes"]);
    anna.fails(1, &["comment", "1/C1", "Seconds", "--resolve"], &["went on meanwhile", "C2 ben: Wait, minutes"]);
    anna.ok(&["comment", "1/C1", "Minutes", "--resolve"]);
    // Corrections: the own words, once, and not from an outdated text.
    ben.fails(1, &["comment", "1/C1", "x", "--edit"], &["C1 is by anna", "Only its author"]);
    agent.fails(1, &["comment", "1/C1", "x", "--edit"], &["C1 is by anna"]);
    assert_eq!(anna.ok(&["comment", "1/C1", "Which unit, s or min?", "--edit"]), "PAY-1/C1 corrected\n");
    assert_eq!(anna.ok(&["comment", "1", "Thanks"]), "PAY-1/C5 added\n");
    anna.fails(1, &["comment", "1/C4", "x"], &["C4 is a correction of C1"]);
    let texts: Vec<_> =
        data(&anna, "comments").as_array().unwrap().iter().map(|c| format!("{} {}", c["id"].as_str().unwrap(), c["text"].as_str().unwrap())).collect();
    assert_eq!(texts, ["C1 Which unit, s or min?", "C2 Wait, minutes", "C3 Minutes", "C5 Thanks"]);
    let whole = anna.ok(&["show", "1/C2"]);
    assert!(whole.contains("anna (corrected): Which unit, s or min?\n  before, ") && whole.contains("Z: Which unit?\nC2 re C1 "), "{whole}");
    assert!(whole.contains("anna (resolved): Minutes") && !whole.contains("Thanks"), "{whole}");
    // What was said at a handover is evidence of it.
    agent.ok(&["next", "1"]);
    agent.ok(&["finish", "1", "Minutes everywhere"]);
    agent.fails(1, &["comment", "1/C6", "x", "--edit"], &["C6 belongs to a handover", "Reply with"]);
}

#[test]
fn cl_57_bu_71_open_discussions_come_with_the_task_and_settled_ones_do_not() {
    let (world, anna) = World::new("server");
    let agent = world.joins(&anna, "ben", "claude");
    anna.ok(&["new", "Retry", "--description", "Try again.", "--state", "todo"]);
    anna.ok(&["comment", "1", "Which unit?", "--open"]);
    for n in 1..=7 {
        anna.ok(&["comment", "1/C1", &format!("Reply number {n}")]);
    }
    let shown = anna.ok(&["show", "1"]);
    assert!(
        shown.contains("open discussion (6 of 8, all: trk show PAY-1/C1). Reply or settle it: trk comment PAY-1/C1 \"text\" [--resolve]\nC1 ")
            && shown.contains("Reply number 7\ndescription\nTry again.\n"),
        "{shown}"
    );
    assert!(!shown.contains("Reply number 2") && !shown.contains("\ncomments"), "each is said once: {shown}");
    let claimed = agent.ok(&["next", "1"]);
    assert!(claimed.contains("Which unit?") && claimed.contains("Reply number 7"), "{claimed}");
    // A reply and a correction are news for the run, the discussion before is not.
    anna.ok(&["comment", "1/C1", "Minutes"]);
    anna.ok(&["comment", "1/C9", "Seconds, sorry", "--edit"]);
    agent.ok(&["ls", "--fresh"]);
    let news = agent.ok(&["note", "1", "Looked at it"]);
    assert!(news.contains("corrected comment PAY-1/C9 re C1 ") && news.contains("anna (claude) (corrected): Seconds, sorry"), "{news}");
    assert!(!news.contains("Minutes") && !news.contains("Reply number"), "{news}");
    agent.ok(&["comment", "1/C1", "Seconds it is", "--resolve"]);
    let settled = anna.ok(&["show", "1", "--fresh"]);
    assert!(!settled.contains("open discussion") && settled.contains("comments (2 of 10, all: trk show PAY-1 --comments)"), "{settled}");
    assert!(settled.len() * 4 < shown.len() * 3, "{} {}", settled.len(), shown.len());
}

#[test]
fn cl_55_a_plain_comment_is_stored_as_before() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "Retry"]);
    anna.ok(&["comment", "1", "Plain"]);
    anna.ok(&["comment", "1/C1", "Reply"]);
    let files = crate::kit::git(&world.root.0.join("remote.git"), &["ls-tree", "-r", "--name-only", "trk"]);
    let path = format!("trk:{}", files.lines().find(|path| path.contains("issues/")).expect("one issue"));
    let stored = crate::kit::git(&world.root.0.join("remote.git"), &["show", &path]);
    let stored: Value = serde_json::from_str(&stored).unwrap();
    let keys = |n: usize| stored["comments"][n].as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!(
        (keys(0), keys(1)),
        (
            vec!["at".into(), "by".into(), "handover_run".into(), "text".into()],
            vec!["at".into(), "by".into(), "handover_run".into(), "text".into(), "thread".into()]
        )
    );
    // What trk prints can be imported again, with the discussion.
    let file = json!({"issues": [{"number": 1, "title": "Copy", "state": "Todo", "comments": data(&anna, "comments")}]});
    let (_other, ben) = World::new("sqlite");
    std::fs::write(ben.folder.join("import.json"), file.to_string()).unwrap();
    ben.ok(&["import", "import.json"]);
    assert_eq!(data(&ben, "comments"), data(&anna, "comments"));
    ben.ok(&["move", "main", "second", "--backend", "sqlite", "--path", "second.db"]);
    assert_eq!(data(&ben, "comments"), data(&anna, "comments"));
}

/// Names from git have spaces, and one can be the beginning of another.
#[test]
fn cl_56_a_name_with_spaces_neither_opens_nor_locks_a_comment() {
    let (world, jane) = World::new("sqlite");
    let agent = world.joins(&jane, "Jane Doe", "claude");
    let other = world.joins(&jane, "Jane", "");
    agent.ok(&["new", "Task", "--state", "todo"]);
    agent.ok(&["next", "1"]);
    agent.ok(&["comment", "1", "Done"]);
    // The summary repeats it and is therefore not stored again.
    agent.ok(&["finish", "1", "Done"]);
    agent.fails(1, &["comment", "1/C1", "else", "--edit"], &["belongs to a handover"]);
    // What is said in the same second as the end counts as part of it.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    other.ok(&["comment", "1", "Thanks"]);
    agent.fails(1, &["comment", "1/C2", "x", "--edit"], &["C2 is by Jane. Only its author"]);
    agent.ok(&["comment", "1", "Mine"]);
    other.fails(1, &["comment", "1/C3", "x", "--edit"], &["C3 is by Jane Doe (claude)"]);
    agent.ok(&["comment", "1/C3", "Corrected PAY-9", "--edit"]);
    // Only the latest text counts wherever comments are read.
    assert!(!other.ok(&["ls", "Mine", "--in", "comments", "--all"]).contains("PAY-1"));
    assert!(other.ok(&["ls", "Corrected", "--in", "comments", "--all"]).contains("PAY-1"));
    other.ok(&["new", "Follow-up", "--from-comment", "1/C3"]);
    assert!(other.ok(&["show", "2"]).contains("> Corrected PAY-9"));
    other.fails(2, &["show", "1/C3", "--json", "comments"], &["takes no other option"]);
}

/// After a review, the next run learns how a discussion ended and does not read all of it again.
#[test]
fn cl_57_bu_71_a_settled_discussion_is_short_after_a_review() {
    let (world, anna) = World::new("sqlite");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Task", "--state", "todo"]);
    for n in 1..=20 {
        ben.ok(&["comment", "1", &format!("Early {n}")]);
    }
    anna.ok(&["next", "1"]);
    // A correction of an old comment does not bring back all that came after it.
    ben.ok(&["comment", "1/C1", "Early, corrected", "--edit"]);
    let shown = anna.ok(&["show", "1", "--fresh"]);
    assert!(shown.contains("Early, corrected") && shown.contains("comments (3 of 20,"), "{shown}");
    anna.ok(&["finish", "1", "Done"]);
    ben.ok(&["comment", "1", "Which unit?", "--open"]);
    for n in 1..=9 {
        ben.ok(&["comment", "1/C23", &format!("Thought {n}")]);
    }
    assert_eq!(ben.ok(&["comment", "1/C23", "Seconds", "--resolve"]), "PAY-1/C33 added. C23 is settled. The last reply was C32 by ben\n");
    ben.ok(&["set", "1", "--state", "todo"]);
    let claimed = anna.ok(&["next", "1"]);
    let (answers, rest) = claimed.split_once("new comments\n").unwrap().1.split_once("description\n").unwrap();
    assert!(answers.lines().count() == 2 && answers.contains("Which unit?") && answers.contains("(resolved): Seconds"), "{claimed}");
    assert!(rest.matches("Thought").count() <= 2, "{claimed}");
}
