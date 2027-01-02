//! Decisions and documents of the checkout, read and decided on the screen.
use super::*;
use crate::kit::git;
use std::fs;

const CURRENCY: &str = "# Which currency?\n\nStatus: Proposed  \nFrom: PAY-1/Q1 v1, answered by anna on 2026-12-30\n\n## Decision\n\nEUR and USD.\n";

/// A checkout with decisions, one of them from an answer, two of them with one number, and a guide.
fn documented() -> (World, crate::cli::Desk) {
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    anna.ok(&["new", "Refunds", "--state", "todo"]);
    claude.ok(&["next", "1"]);
    claude.ok(&["ask", "1", "Which currency?"]);
    anna.ok(&["answer", "1", "--question", "Q1", "EUR and USD"]);
    anna.ok(&["answer", "1", "--question", "Q1", "--decision", "docs/decisions/0001-currency.md"]);
    let write = |path: &str, text: &str| {
        let path = anna.folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    };
    write("docs/decisions/0001-currency.md", CURRENCY);
    write("docs/decisions/0002-rounding.md", "# Round up\n\nStatus: Accepted\n");
    write("docs/decisions/0002-receipts.md", "# Receipts by mail\n\n## Status\n\nProposed\n");
    write("docs/guide.md", &format!("# The guide\n\n{}\nA refund is **shown** in the currency of the order.\n", "Another line.\n\n".repeat(40)));
    write("README.md", "# Payments\n\nRead the guide.\n");
    write(".hidden/secret.md", "# Hidden\n");
    std::os::unix::fs::symlink("README.md", anna.folder.join("SAME.md")).unwrap();
    (world, anna)
}

/// UI-51, DC-05: A proposal had to be looked up in an editor, and nobody saw which ones wait (TRK-306).
#[test]
fn ui_51_documents_are_read_searched_and_decided_in_a_tab() {
    let (_world, anna) = documented();
    git(&anna.folder, &["init", "--quiet"]);
    git(&anna.folder, &["add", "."]);
    git(&anna.folder, &["-c", "user.name=a", "-c", "user.email=a@example.org", "commit", "--quiet", "-m", "docs: begin"]);
    let mut screen = opened(&anna, (130, 40));
    // The first tab asks for the decision, and here is what it is about.
    screen.shows("decide  PAY-1");
    screen.press(keys![View(Documents)]);
    // The page beside is drawn after the list.
    let all = ["5 documents in this checkout · 2 to decide", "Issues named here", "EUR and USD."];
    let text = screen.until("the documents", |text| all.iter().all(|part| text.contains(part)));
    let at = |words: &str| text.find(words).unwrap_or_else(|| panic!("{words} in {text}"));
    assert!(at("Proposed · 2") < at("Accepted · 1") && at("Accepted · 1") < at("The main folder · 1") && at("The main folder · 1") < at("docs · 1"), "{text}");
    assert!(text.contains("same number twice") && !text.contains("Hidden") && !text.contains("not committed"), "{text}");
    // Accepted in the file, which others get with a commit.
    screen.press(keys![First, Accept]);
    screen.until("accepted", |text| {
        text.contains("docs/decisions/0001-currency.md says Accepted now")
            && text.contains("commit it")
            && text.contains("Accepted · 2")
            && text.contains("1 not committed")
    });
    let file = |name: &str| fs::read_to_string(anna.folder.join("docs/decisions").join(name)).unwrap();
    assert_eq!(file("0001-currency.md"), CURRENCY.replace("Proposed", "Accepted"));
    screen.press(keys![View(You)]);
    screen.until("nothing waits any more", |text| !text.contains("decide  PAY-1"));
    // Rejected, and back with the other key. What was decided meanwhile is not overwritten.
    screen.press(keys![View(Documents), First]);
    screen.until("the other one", |text| chosen(text, "Receipts by mail"));
    screen.press(keys![SendBack]);
    screen.until("rejected", |text| text.contains("says Rejected now") && text.contains("Rejected · 1"));
    assert!(file("0002-receipts.md").contains("## Status\n\nRejected\n"));
    fs::write(anna.folder.join("docs/decisions/0002-receipts.md"), "# Receipts by mail\n\n## Status\n\nAccepted\n").unwrap();
    screen.press(keys![Sort, "prop", Enter]);
    screen.shows("says Accepted by now and not Rejected, so nothing was changed");
    assert!(file("0002-receipts.md").contains("Accepted"));
    // A document without a status is read and searched, and not decided.
    screen.press(keys![Filter, "currency of the", Enter]);
    let text = screen.until("the passage", |text| text.contains("1 of 5") && text.contains("A refund is **shown** in the currency of the order"));
    assert!(text.contains(&format!("[{} 1]", tab(View::Documents))), "{text}");
    screen.press(keys![Accept]);
    screen.shows("docs/guide.md has no line Status");
    screen.press(keys![Open]);
    screen.until("opened at the passage", |text| text.contains("A refund is shown in the currency") && text.contains("Document · The guide"));
    screen.press(keys![Back, Clear, Down, Priority]);
    screen.shows("that key is for issues");
    screen.press(keys![Close, Quit]);
    assert!(screen.ends().success());
}

/// UI-51: The same in a small window, without Git, and folded like every other list.
#[test]
fn ui_51_documents_are_listed_in_a_small_window_and_without_git() {
    let (_world, anna) = documented();
    let mut screen = opened(&anna, (60, 15));
    screen.press(keys![View(Documents)]);
    screen.until("the list", |text| chosen(text, "Which currency?") && text.contains("Proposed · 2"));
    screen.press(keys![FoldAll]);
    screen.until("folded", |text| text.contains("> ◆ Proposed · 2") && text.contains("▸ ✔ Accepted · 1") && !text.contains("Round up"));
    screen.press(keys![FoldAll, First, Open]);
    screen.until("the page", |text| text.contains("docs/decisions/0001-currency.md") && text.contains("Which currency?"));
    screen.press(keys![Back, Copy]);
    screen.shows("trk ls --link docs/decisions/0001-currency.md --all");
    screen.press(keys![Close, Quit]);
    assert!(screen.ends().success());
}

/// DC-06: Two branches gave one number to two decisions, and nobody noticed before both were quoted.
#[test]
fn dc_06_two_decisions_with_one_number_are_named_by_the_doctor() {
    let (_world, anna) = documented();
    let out = anna.ok(&["doctor"]);
    assert!(
        out.contains("docs/decisions/0002-receipts.md and docs/decisions/0002-rounding.md have the same number. Give one of them 3, which is free"),
        "{out}"
    );
    fs::rename(anna.folder.join("docs/decisions/0002-receipts.md"), anna.folder.join("docs/decisions/0003-receipts.md")).unwrap();
    assert!(!anna.ok(&["doctor"]).contains("same number"));
}
