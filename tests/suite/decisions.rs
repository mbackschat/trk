//! Answers that become documents of the project. IDs refer to `docs/specs/decisions.md`.

use crate::cli::{Desk, World};
use serde_json::{Value, json};
use std::fs;

fn answered(kind: &'static str) -> (World, Desk) {
    let (world, anna) = World::new(kind);
    let anna = anna.person();
    anna.ok(&["new", "Refunds", "--state", "todo"]);
    anna.ok(&["ask", "1", "Which currency?\n# Not a heading"]);
    anna.ok(&["answer", "1", "--question", "Q1", "EUR"]);
    (world, anna)
}

const PROPOSE: [&str; 6] = ["answer", "1", "--question", "Q1", "--decision", "docs/decisions/currency.md"];

#[test]
fn dc_01_dc_02_an_answer_becomes_a_proposal_and_keeps_its_version() {
    let (world, anna) = answered("git");
    let file = anna.folder.join("docs/decisions/currency.md");
    let away = world.root.0.join("away");
    // Written, but the tracker could not be reached for the link.
    anna.ok(&["show", "1"]);
    fs::rename(world.root.0.join("remote.git"), &away).unwrap();
    assert_ne!(anna.run(&PROPOSE).0, 0);
    fs::rename(&away, world.root.0.join("remote.git")).unwrap();
    anna.ok(&PROPOSE);
    let text = fs::read_to_string(&file).unwrap();
    for part in ["# Which currency?\n", "Status: Proposed", "From: PAY-1/Q1 v1, answered by anna on 2", "> # Not a heading", "## Decision\n\nEUR\n"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let history = || serde_json::from_str::<Value>(&anna.ok(&["show", "1", "--json", "history,links,state"])).unwrap();
    let once = history();
    assert!(anna.ok(&PROPOSE).starts_with("docs/decisions/currency.md belongs to PAY-1/Q1 v1\n"));
    assert_eq!(history(), once);
    assert_eq!((&once["links"], &once["state"]), (&json!([{"kind": "decision", "url": "docs/decisions/currency.md", "Q1": 1}]), &json!("Todo")));
    assert!(anna.ok(&["ls", "--link", "docs/decisions/currency.md"]).contains("PAY-1"));
    // Accepted, and then the advice changes.
    let accepted = text.replace("Proposed", "Accepted");
    fs::write(&file, &accepted).unwrap();
    assert!(anna.ok(&["questions", "--review"]).starts_with("nothing is undecided"));
    anna.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "EUR and USD"]);
    anna.ok(&["ask", "1", "Which rounding?"]);
    let review = anna.ok(&["questions", "--review"]);
    assert!(review.contains("  Q1 v2 anna: EUR and USD\n    from v1: docs/decisions/currency.md, Accepted. The answer has changed since\n"), "{review}");
    assert!(review.contains("  Q2 no answer: Which rounding?\n") && review.matches("PAY-1 ").count() == 1 && review.len() <= 400, "{review}");
    assert_eq!(fs::read_to_string(&file).unwrap(), accepted);
    assert!(anna.ok(&PROPOSE).contains("belongs to PAY-1/Q1 v2. It does not name it yet, so add this line:\nFrom: PAY-1/Q1 v2, answered by anna"));
    assert_eq!(fs::read_to_string(&file).unwrap(), accepted);
    assert!(anna.ok(&["questions", "--review"]).contains("does not name PAY-1/Q1 v2"));
    let data = serde_json::from_str::<Value>(&anna.ok(&["questions", "1", "--review", "--json"])).unwrap()["issues"].clone();
    assert_eq!((&data[0]["questions"][0]["answer"]["version"], &data[0]["questions"][0]["documents"][0]["version"]), (&json!(2), &json!(2)));
    anna.fails(1, &["answer", "1", "--question", "Q2", "--decision", "docs/b.md"], &["PAY-1/Q2 has no answer yet"]);
    anna.fails(1, &[&PROPOSE[..], &["--version", "3"]].concat(), &["only v1 to v2"]);
}

#[test]
fn dc_03_documents_that_moved_or_were_replaced() {
    let (_world, anna) = answered("git");
    anna.ok(&PROPOSE);
    let docs = anna.folder.join("docs/decisions");
    let review = || anna.ok(&["questions", "--review", "--all"]);
    let text = fs::read_to_string(docs.join("currency.md")).unwrap().replace("Proposed", "Accepted");
    fs::remove_file(docs.join("currency.md")).unwrap();
    assert!(review().contains("docs/decisions/currency.md: not in this checkout"), "{}", review());
    fs::write(anna.folder.join("docs/money.md"), &text).unwrap();
    assert!(review().contains("docs/decisions/currency.md moved to docs/money.md, Accepted"), "{}", review());
    let write = |name: &str, next: &str| fs::write(docs.join(name), format!("{text}\nSuperseded by: [next]({next})\n")).unwrap();
    write("currency.md", "two.md");
    assert!(review().contains("superseded by docs/decisions/two.md, which is not in this checkout"), "{}", review());
    fs::write(docs.join("two.md"), "Two").unwrap();
    assert!(review().contains("currency.md, Accepted, superseded by docs/decisions/two.md\n"), "{}", review());
    assert!(anna.ok(&["questions", "--review"]).starts_with("nothing is undecided"));
    write("two.md", "currency.md");
    assert!(review().contains("superseded in a loop"), "{}", review());
    write("currency.md", "../../../../secret.md");
    assert!(review().contains("not in this checkout"), "{}", review());
}

#[test]
fn dc_04_a_decision_is_a_document_of_this_checkout() {
    let (world, anna) = answered("sqlite");
    let outside = world.root.0.join("outside.md");
    std::os::unix::fs::symlink(&world.root.0, anna.folder.join("out")).unwrap();
    for file in [outside.to_str().unwrap(), "../outside.md", "out/outside.md", ".claude/a.md", "docs/a.txt"] {
        anna.fails(2, &["answer", "1", "--question", "Q1", "--decision", file], &[]);
    }
    assert!(!outside.exists() && !anna.folder.join(".claude/a.md").exists());
}

#[test]
fn dc_01_a_link_that_was_taken_off_or_changed_can_be_made_again() {
    let (_world, anna) = answered("sqlite");
    let link = || serde_json::from_str::<Value>(&anna.ok(&["show", "1", "--json", "links"])).unwrap()["links"].clone();
    let version = |n: &str| anna.ok(&[&PROPOSE[..], &["--version", n]].concat());
    anna.ok(&PROPOSE);
    anna.ok(&["set", "1", "--not-link", PROPOSE[5]]);
    assert_eq!(link(), json!([]));
    anna.ok(&PROPOSE);
    assert_eq!(link()[0]["Q1"], 1);
    anna.ok(&["answer", "1", "--question", "Q1", "--revise", "1", "USD"]);
    for wanted in ["2", "1", "2"] {
        version(wanted);
        assert_eq!(link()[0]["Q1"].to_string(), wanted);
    }
    // A lost reply is over once the repetition has answered. After that, the same command stores a link that was taken off.
    anna.ok(&["set", "1", "--not-link", PROPOSE[5]]);
    super::retry::unread(&anna, &PROPOSE);
    anna.ok(&PROPOSE);
    anna.ok(&["set", "1", "--not-link", PROPOSE[5]]);
    anna.ok(&PROPOSE);
    assert_eq!(link().as_array().unwrap().len(), 1);
    // Nothing is left behind that would stop a move of the tracker.
    let moved = anna.run(&["move", "main", "other", "--backend", "sqlite", "--preview"]).1;
    assert!(!moved.contains("interrupted command"), "{moved}");
}

#[test]
fn dc_02_dc_03_a_review_is_short_and_takes_no_mention_for_a_document() {
    let (_world, anna) = answered("git");
    anna.ok(&["answer", "1", "--question", "Q1", "--revise", "1", &"long ".repeat(4_000)]);
    anna.ok(&PROPOSE);
    let review = anna.ok(&["questions", "--review"]);
    assert!(review.len() < 500 && review.contains("..."), "{}", review.len());
    fs::remove_file(anna.folder.join(PROPOSE[5])).unwrap();
    fs::write(anna.folder.join("minutes.md"), "Status: Accepted\n\nWe talked about PAY-1/Q1 v2 only.\n").unwrap();
    assert!(anna.ok(&["questions", "--review"]).contains("currency.md: not in this checkout"));
    fs::write(anna.folder.join("moved.md"), "Status: Accepted\n**From:** PAY-1/Q1 v2\n").unwrap();
    assert!(anna.ok(&["questions", "--review"]).contains("moved to moved.md, Accepted"));
    // The other issue has a question of its own with the same number.
    anna.ok(&["new", "Refunds again"]);
    anna.ok(&["ask", "2", "Which colour?"]);
    anna.ok(&["set", "1", "--duplicate-of", "2"]);
    assert!(!anna.ok(&["questions", "2", "--review", "--all"]).contains("currency.md"));
}
