//! Changing the texts of an issue. IDs refer to `docs/specs/cli.md`.

use crate::cli::{Desk, World, killed_before_the_reply};
use crate::kit::git;
use crate::retry::{advance, unread};
use std::{
    fs::{self, File},
    path::PathBuf,
    time::{Duration, SystemTime},
};

const TEXT: &str = "Payment receipts show it.\n\n- EUR only\n- no refunds";

fn issue(desk: &Desk) {
    desk.ok(&["new", "Refund receipts", "--description", TEXT, "--criterion", "shows it", "--criterion", "a test", "--state", "todo"]);
}

fn attempts(desk: &Desk) -> PathBuf {
    fs::read_dir(desk.home.join("data/trk/copies")).unwrap().next().unwrap().unwrap().path().join("attempts")
}

#[test]
fn lg_04_cl_19_a_draft_without_a_receipt_reopens_for_editing_before_submission() {
    let (_w, d) = World::new("sqlite");
    let d = d.person();
    d.ok(&["label", "--group", "Risk", "Low", "High"]);
    d.ok(&["new", "Choice", "--label", "Low"]);
    let edit = ["edit", "1", "--editor", "sh editor.sh"];
    editor(&d, "sed 's/^labels:.*/labels: High/' \"$1\" > changed\ncat changed > \"$1\"");
    unread(&d, &edit);
    // Keep a valid interrupted marker whose command ID the shared store has never seen (CL-19).
    let dir = attempts(&d);
    let marker = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
    let (key, _) = marker.file_name().unwrap().to_str().unwrap().split_once('_').unwrap();
    fs::rename(&marker, dir.join(format!("{key}_{}", uuid::Uuid::new_v4()))).unwrap();
    d.ok(&["set", "1", "--label", "Low"]);
    editor(&d, "cat \"$1\" > seen\nexit 1");
    d.fails(1, &edit, &["editor", "kept"]);
    assert!(fs::read_to_string(d.folder.join("seen")).unwrap().contains("labels: High"));
    assert!(d.ok(&["show", "1", "--json", "labels"]).contains("Low"));
}

#[test]
fn cl_19_lg_04_a_different_person_cannot_reapply_a_submitted_draft() {
    let (w, a) = World::new("sqlite");
    let a = a.person();
    a.ok(&["label", "--group", "Risk", "Low", "High"]);
    a.ok(&["new", "Choice", "--label", "Low"]);
    let b = w.joins(&a, "ben", "");
    let edit = ["edit", "1", "--editor", "sh editor.sh"];
    editor(&a, "sed 's/^labels:.*/labels: High/' \"$1\" > changed\ncat changed > \"$1\"");
    unread(&a, &edit);
    b.ok(&["set", "1", "--label", "Low"]);
    editor(&b, "echo opened > seen");
    b.fails(1, &edit, &["draft", "anna"]);
    assert!(!b.folder.join("seen").exists());
    assert!(a.ok(&edit).contains("already stored"));
    assert!(b.ok(&["show", "1", "--json", "labels"]).contains("Low"));
}

fn description(desk: &Desk) -> String {
    let found: serde_json::Value = serde_json::from_str(&desk.ok(&["show", "1", "--fresh", "--json", "description"])).unwrap();
    found["description"].as_str().unwrap().to_owned()
}

/// Uses a shell script as the editor. `$1` is the file with the issue.
fn editor(desk: &Desk, script: &str) -> String {
    fs::write(desk.folder.join("editor.sh"), script).unwrap();
    "sh editor.sh".into()
}

#[test]
fn is_13_cl_34_bu_19_replacement_and_append_have_unambiguous_positions() {
    let (_world, anna) = World::new("sqlite");
    let made = anna.ok(&["new", "Refund", "--criterion", "Test A", "--criterion", "Test  A"]);
    assert!(made.contains("1 \"done when\" point"), "{made}");
    let failed = ["set", "1", "--title", "Lost", "--criteria", "Test A\nB\n Test  A "];
    let (code, refusal) = anna.run(&failed);
    assert!(code == 1 && refusal.contains("PAY-1") && refusal.contains("1 and 3") && refusal.contains("--criteria") && refusal.len() <= 192, "{refusal}");
    let saved = anna.ok(&["set", "1", "--criteria", "B\nTest A"]);
    let marked = anna.ok(&["set", "1", "--criterion", " Test    A", "--met", "2"]);
    assert!(saved.len() + marked.len() <= 128 && marked.contains("[ ]1 B  [x]2 Test A"), "{saved}{marked}");
    assert!(marked.contains("Refund") && !marked.contains("[ ]3"));
}

#[test]
fn is_13_cl_34_editor_and_multi_issue_import_cannot_introduce_duplicate_points() {
    let (_world, desk) = World::new("sqlite");
    let anna = desk.person();
    issue(&anna);
    let add = editor(&anna, r#"echo '- [x] shows   it' >> "$1""#);
    anna.fails(1, &["edit", "1", "--editor", &add], &["PAY-1", "1 and 3", "Your text is kept"]);
    assert!(anna.ok(&["show", "1"]).contains("[ ]1 shows it  [ ]2 a test"));
    let data = serde_json::json!({"issues":[
        {"number":2,"title":"Other","state":"todo"},
        {"number":3,"title":"Another","state":"todo","criteria":[{"text":"Read it"},{"text":"Read\tit","done":true}]}
    ]});
    fs::write(anna.folder.join("checks.json"), data.to_string()).unwrap();
    anna.fails(1, &["import", "checks.json"], &["PAY-3", "1 and 2"]);
    assert!(anna.ok(&["new", "After"]).starts_with("PAY-2 "));
}

#[test]
fn cl_03_cl_26_issue_and_batch_identity_outlive_two_compactions() {
    for batch in [false, true] {
        let (world, anna) = World::new("git");
        anna.ok(&["new", "Part"]);
        let args = if batch { &["batch", "Parent", "1"][..] } else { &["new", "Parent"][..] };
        unread(&anna, args);
        let id = anna.ok(&["show", "2", "--json", "id"]);
        advance(&world, 499);
        anna.ok(&["compact"]);
        unread(&anna, args);
        anna.ok(&["comment", "1", "Next change"]);
        anna.ok(&["compact"]);
        assert!(anna.ok(args).starts_with("PAY-2 Backlog"));
        assert_eq!(anna.ok(&["show", "2", "--json", "id"]), id);
        assert_eq!(anna.ok(&["ls", "--fresh", "--all"]).lines().count(), 2);
        if batch {
            assert!(anna.ok(&["show", "1"]).contains("PAY-2"));
        } else {
            assert!(anna.ok(args).starts_with("PAY-3 Backlog"));
        }
    }
}

#[test]
fn cl_26_a_recovered_create_cannot_mark_an_intervening_edit_as_seen() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        let create = ["new", "Refund", "--description", "USD", "--criterion", "Show USD"];
        unread(&anna, &create);
        for args in [&["show", "1", "--fresh"][..], &["set", "1", "--description", "EUR", "--criteria", "Show EUR"]] {
            let result = ben.command(args).env("TRK_SESSION", "ben").output().unwrap();
            assert!(result.status.success(), "{result:?}");
        }
        let reply = anna.ok(&create);
        assert!(!reply.contains("EUR") && reply.len() < 96);
        anna.fails(1, &["set", "1", "--description", "JPY"], &["EUR"]);
        anna.fails(1, &["set", "1", "--met", "1"], &["Show EUR"]);
        let actual = ben.ok(&["show", "1", "--fresh"]);
        assert!(actual.contains("EUR") && actual.contains("[ ]1 Show EUR"), "{actual}");
    }
}

#[test]
fn cl_16_a_passage_is_replaced_without_the_rest() {
    let (world, anna) = World::new("sqlite");
    issue(&anna);
    assert!(anna.ok(&["edit", "1", "--old", "- EUR only", "--new", "- EUR and USD"]).starts_with("PAY-1 changed: description"));
    assert_eq!(description(&anna), TEXT.replace("EUR only", "EUR and USD"));
    // Somebody else has changed another passage, and this session has not read it.
    let ben = world.joins(&anna, "ben", "codex");
    ben.ok(&["edit", "1", "--old", "Payment", "--new", "All"]);
    anna.ok(&["edit", "1", "--old", "\n- no refunds", "--new", ""]);
    assert_eq!(description(&anna), "All receipts show it.\n\n- EUR and USD");
    // The refusal has what is needed for the next try.
    anna.fails(1, &["edit", "1", "--old", "GBP", "--new", "x"], &["does not contain", "All receipts show it."]);
    anna.fails(1, &["edit", "1", "--old", "s", "--new", "x"], &["2 times"]);
    anna.fails(2, &["edit", "1", "--old", "", "--new", "x"], &["empty"]);
    anna.fails(2, &["edit", "1", "--old", "a"], &["--new"]);
    assert_eq!(description(&anna), "All receipts show it.\n\n- EUR and USD");
}

#[test]
fn cl_17_no_text_is_lost() {
    let (_world, anna) = World::new("sqlite");
    issue(&anna);
    anna.fails(1, &["edit", "1", "--restore", "1"], &["no earlier"]);
    anna.ok(&["set", "1", "--description", "second"]);
    anna.ok(&["set", "1", "--description", "third"]);
    let versions = anna.ok(&["show", "1", "--versions"]);
    assert!(versions.contains(TEXT) && versions.contains("second") && !versions.contains("third"), "{versions}");
    anna.ok(&["edit", "1", "--restore", "1"]);
    assert_eq!(description(&anna), TEXT);
    // Restoring is a change like any other, so nothing is lost by it either.
    assert!(anna.ok(&["show", "1", "--versions"]).contains("third"));
    anna.fails(1, &["edit", "1", "--restore", "9"], &["1 to 3"]);
    // Old texts are long and hardly ever wanted.
    assert!(!anna.ok(&["show", "1", "--history"]).contains("second"));
    assert!(anna.ok(&["show", "1", "--history"]).contains("--versions"));
}

#[test]
fn cl_18_an_issue_is_edited_like_a_file() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    anna.ok(&["label", "billing", "export"]);
    issue(&anna);
    anna.ok(&["new", "Other"]);
    anna.ok(&["set", "1", "--label", "export", "--priority", "low"]);
    let script = editor(
        &anna,
        "cp \"$1\" seen.md\nsed -e 's/^title: .*/title: Refunds: receipts/' -e 's/^state: .*/state: backlog/' -e 's/^priority: .*/priority: high/' \
         -e 's/^labels: .*/labels: billing/' -e 's/^blocked by:.*/blocked by: PAY-2/' -e 's/EUR only/EUR and USD/' -e 's/- \\[ \\] shows it/- [x] shows it/' \
         -e 's/- \\[ \\] a test/- [ ] two tests/' \"$1\" > new.md\ncat new.md > \"$1\"\n",
    );
    let reply = anna.ok(&["edit", "1", "--editor", &script]);
    let seen = fs::read_to_string(anna.folder.join("seen.md")).unwrap();
    for part in
        ["---\n", "title: Refund receipts\n", "state: Todo\n", "labels: export\n", "assignee:\n", TEXT, "## Done when\n\n- [ ] shows it\n- [ ] a test\n"]
    {
        assert!(seen.contains(part), "{part} is missing: {seen}");
    }
    assert!(reply.starts_with("PAY-1 changed: title, state, priority, labels, blocked by, description, done when\n"), "{reply}");
    let found = anna.ok(&["show", "1", "--json", "title,state,priority,labels,blocked_by,criteria"]);
    let expected = serde_json::json!({
        "title": "Refunds: receipts", "state": "Backlog", "priority": 2, "labels": ["billing"], "blocked_by": [2],
        "criteria": [{ "text": "shows it", "done": true }, { "text": "two tests", "done": false }],
    });
    assert_eq!(serde_json::from_str::<serde_json::Value>(&found).unwrap(), expected);
    assert_eq!(description(&anna), TEXT.replace("EUR only", "EUR and USD"));
    // Empty clears, a missing line leaves the field alone.
    let script = editor(&anna, "sed -e 's/^labels: .*/labels:/' -e '/^title/d' -e '/^priority/d' \"$1\" > new.md; cat new.md > \"$1\"");
    assert!(anna.ok(&["edit", "1", "--editor", &script]).starts_with("PAY-1 changed: labels\n"));
    let untouched = editor(&anna, "true");
    assert!(anna.ok(&["edit", "1", "--editor", &untouched]).contains("not changed"));
}

#[test]
fn cl_18_a_description_may_contain_anything() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    let odd = "---\ntitle: no\n---\n\n## Done when\n\n- [ ] not a point\n\n```\n<<<<<<< HEAD\n```";
    anna.ok(&["new", "Odd: \"title\" # x", "--description", odd, "--criterion", "real"]);
    let script = editor(&anna, "sed -e 's/^priority:.*/priority: low/' \"$1\" > new.md; cat new.md > \"$1\"");
    assert!(anna.ok(&["edit", "1", "--editor", &script]).starts_with("PAY-1 changed: priority\n"));
    assert_eq!(description(&anna), odd);
}

#[test]
fn cl_19_a_mistake_keeps_the_text() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    issue(&anna);
    for (wrong, part) in [("state: Todoo", "Todoo"), ("status: Todo", "unknown field \"status\""), ("nonsense", "nonsense")] {
        let script = editor(&anna, &format!("sed -e 's/^state: .*/{wrong}/' -e 's/EUR only/EUR and USD/' \"$1\" > new.md; cat new.md > \"$1\""));
        let (code, text) = anna.run(&["edit", "1", "--editor", &script]);
        assert!(code != 0 && text.contains(part) && text.contains("Your text is kept") && text.contains("--discard"), "{text}");
        assert_eq!(description(&anna), TEXT, "nothing is stored halfway");
        let script = editor(&anna, "cp \"$1\" seen.md");
        let _ = anna.run(&["edit", "1", "--editor", &script]);
        assert!(fs::read_to_string(anna.folder.join("seen.md")).unwrap().contains("EUR and USD"), "the next try goes on with it");
        let script = editor(&anna, "cp \"$1\" seen.md");
        assert!(anna.ok(&["edit", "1", "--discard", "--editor", &script]).contains("not changed"));
        assert!(fs::read_to_string(anna.folder.join("seen.md")).unwrap().contains("EUR only"));
    }
    let failing = editor(&anna, "sed -e 's/EUR/USD/' \"$1\" > new.md; cat new.md > \"$1\"; exit 1");
    anna.fails(1, &["edit", "1", "--editor", &failing], &["Your text is kept"]);
    let preview = anna.ok(&["upgrade", "--details"]);
    assert!(preview.contains("saved edit") && !preview.contains("USD"), "{preview}");
    assert_eq!(description(&anna), TEXT);
}

#[test]
fn cl_20_a_change_by_somebody_else_is_never_overwritten() {
    let (world, anna) = World::new("sqlite");
    let anna = anna.person();
    issue(&anna);
    let ben = world.joins(&anna, "ben", "");
    // Ben is faster while Anna has the issue open. Labels and priority do not get into each other's way.
    let meanwhile = |arguments: &str| {
        let (folder, home, trk) = (ben.folder.display(), ben.home.display(), env!("CARGO_BIN_EXE_trk"));
        format!(
            "(cd '{folder}' && XDG_DATA_HOME='{home}/data' XDG_CONFIG_HOME='{home}/config' TRK_MEMBER=ben '{trk}' set 1 {arguments}) > /dev/null || exit 7\n"
        )
    };
    let change = "sed -e 's/EUR only/EUR and USD/' \"$1\" > new.md; cat new.md > \"$1\"\n";
    let script = editor(&anna, &(meanwhile("--priority high") + change));
    anna.ok(&["edit", "1", "--editor", &script]);
    assert!(anna.ok(&["show", "1"]).contains("High"));

    ben.ok(&["show", "1", "--fresh"]);
    let script = editor(
        &anna,
        &(meanwhile("--description \"Ben's text\" --title \"Ben's title\"") + "sed -e 's/EUR and USD/JPY/' \"$1\" > new.md; cat new.md > \"$1\"\n"),
    );
    anna.fails(1, &["edit", "1", "--editor", &script], &["changed in the meantime: description", "Your text is kept"]);
    assert_eq!(description(&anna), "Ben's text");
    // Both versions are there now, and what only Ben changed is in place. Leaving the choice open is refused.
    let script = editor(&anna, "cp \"$1\" seen.md");
    anna.fails(2, &["edit", "1", "--editor", &script], &["both versions"]);
    let seen = fs::read_to_string(anna.folder.join("seen.md")).unwrap();
    assert!(seen.contains("- JPY") && seen.contains("Ben's text") && seen.contains("title: Ben's title"), "{seen}");
    let script = editor(&anna, "sed -e '/^<<<<<<< /d' -e '/^=======$/,/^>>>>>>> /d' \"$1\" > new.md; cat new.md > \"$1\"");
    anna.ok(&["edit", "1", "--editor", &script]);
    assert_eq!(description(&anna), TEXT.replace("EUR only", "JPY"));
    assert!(anna.ok(&["show", "1"]).contains("Ben's title"));
}

fn recover_published_draft(
    kind: &'static str,
    mode: &str,
    submitted: &str,
    interrupt: impl FnOnce(&World, &Desk, &[&str]),
    intervene: impl FnOnce(&World, &Desk, &Desk, &[&str]),
) {
    let (world, anna) = World::new(kind);
    let anna = anna.person();
    anna.ok(&["label", "--group", "Risk", "--mode", mode, "Low", "Medium", "High"]);
    anna.ok(&["new", "Refund", "--label", "Low"]);
    let ben = world.joins(&anna, "ben", "");
    let change_risk = |risk: &str| {
        editor(&anna, &format!("set -e\necho {risk} >> editor-runs\nsed 's/^labels: Low$/labels: {risk}/' \"$1\" > new.md\ncat new.md > \"$1\"\n"))
    };
    let runs = || fs::read_to_string(anna.folder.join("editor-runs")).unwrap();
    let state = || serde_json::from_str::<serde_json::Value>(&ben.ok(&["show", "1", "--fresh", "--json", "label_groups,history"])).unwrap();
    let tip = || (kind == "git").then(|| git(&world.root.0.join("remote.git"), &["rev-parse", "refs/heads/trk"]));

    let script = change_risk(submitted);
    let edit = ["edit", "1", "--editor", &script];
    interrupt(&world, &anna, &edit);
    assert_eq!(runs(), format!("{submitted}\n"));
    let accepted = state();
    assert_eq!(accepted["label_groups"], serde_json::json!({"Risk": submitted.split(", ").collect::<Vec<_>>()}));
    ben.ok(&["set", "1", "--labels", "Low"]);
    intervene(&world, &anna, &ben, &edit);
    let before = state();
    assert_eq!(before["label_groups"], serde_json::json!({"Risk": ["Low"]}));
    assert_ne!(before["history"], accepted["history"]);
    let before_tip = tip();

    let receipt = anna.ok(&edit);
    assert!(receipt.contains("PAY-1") && receipt.contains("already stored") && receipt.len() <= 200, "{receipt}");
    assert_eq!(runs(), format!("{submitted}\n"));
    assert_eq!(tip(), before_tip);
    assert_eq!(state(), before);

    change_risk("Medium");
    let saved = anna.ok(&edit);
    assert!(saved.starts_with("PAY-1 changed: labels\n"), "{saved}");
    assert_eq!(runs(), format!("{submitted}\nMedium\n"));
    assert_eq!(state()["label_groups"], serde_json::json!({"Risk": ["Medium"]}));
}

#[test]
fn cl_18_cl_19_cl_20_lg_04_bu_26_st_03_a_published_draft_survives_kill() {
    recover_published_draft("git", "single", "High", killed_before_the_reply, |_, _, _, _| {});
}

#[test]
fn cl_18_cl_19_cl_20_lg_04_bu_26_st_03_a_published_draft_survives_a_closed_pipe() {
    recover_published_draft("sqlite", "single", "High", |_, desk, edit| unread(desk, edit), |_, _, _, _| {});
}

#[test]
fn cl_20_lg_04_st_03_bu_26_a_published_draft_survives_a_later_mode_change() {
    recover_published_draft(
        "sqlite",
        "multi",
        "High, Low",
        |_, desk, edit| unread(desk, edit),
        |_, _, ben, _| {
            let reply = ben.ok(&["label", "--group", "Risk", "--mode", "single"]);
            assert!(reply.contains("Risk (single)"), "{reply}");
        },
    );
}

#[test]
fn cl_20_lg_04_st_03_st_11_bu_26_a_published_draft_survives_ordinary_attempt_cleanup() {
    recover_published_draft(
        "sqlite",
        "single",
        "High",
        |_, desk, edit| unread(desk, edit),
        |_, anna, _, _| {
            let old = SystemTime::now() - Duration::from_secs(25 * 60 * 60);
            for entry in fs::read_dir(attempts(anna)).unwrap() {
                File::open(entry.unwrap().path()).unwrap().set_modified(old).unwrap();
            }
            assert!(anna.ok(&["new", "Unrelated"]).starts_with("PAY-2 "));
        },
    );
}

#[test]
fn cl_20_lg_04_st_03_st_11_bu_26_a_published_draft_waits_for_the_remote() {
    recover_published_draft("git", "single", "High", killed_before_the_reply, |world, anna, _, edit| {
        use std::env;
        let bin = world.root.0.join("offline");
        fs::create_dir(&bin).unwrap();
        let wrapper = bin.join("git");
        crate::kit::program(
            &wrapper,
            r#"#!/bin/sh
for arg in "$@"; do
    if [ "$arg" = fetch ]; then echo 'Could not resolve host' >&2; exit 128; fi
done
PATH=${PATH#*:} exec git "$@"
"#,
        );
        let path = env::join_paths(std::iter::once(bin).chain(env::split_paths(&env::var_os("PATH").unwrap()))).unwrap();
        let result = anna.command(edit).env("PATH", path).output().unwrap();
        let (code, reply) = (result.status.code().unwrap(), String::from_utf8(result.stdout).unwrap());
        let diagnostic = reply.to_ascii_lowercase();
        assert_eq!(code, 3, "{reply}");
        assert!(diagnostic.contains("retry") || diagnostic.contains("same command again"), "{reply}");
    });
}

#[test]
fn cl_21_an_agent_never_waits_for_an_editor() {
    let (_world, anna) = World::new("sqlite");
    issue(&anna);
    anna.fails(2, &["edit", "1"], &["trk edit PAY-1 --old", "--new"]);
    // A rule that lets an agent run trk outside its sandbox must not let it start other programs there.
    let script = editor(&anna, "touch started");
    anna.fails(2, &["edit", "1", "--editor", &script], &["trk edit PAY-1 --old"]);
    assert!(!anna.folder.join("started").exists());
}

#[test]
fn cl_22_several_issues_change_together_or_not_at_all() {
    for kind in ["sqlite", "server"] {
        let (_world, anna) = World::new(kind);
        for title in ["one", "two", "three"] {
            anna.ok(&["new", title]);
        }
        assert_eq!(anna.ok(&["set", "1", "pay-3", "1", "--state", "todo", "--priority", "low"]), "PAY-1 Todo Low  one\nPAY-3 Todo Low  three\n");
        // The second is closed by then, and a closed issue blocks nobody. A missing one stops everything.
        anna.fails(1, &["set", "1", "2", "9", "--state", "done"], &["PAY-9 does not exist"]);
        assert!(anna.ok(&["show", "1"]).starts_with("PAY-1 Todo"));
        // The issues would wait for each other.
        anna.fails(1, &["set", "1", "2", "--blocked-by", "2"], &["cannot refer to itself"]);
        assert!(!anna.ok(&["show", "1"]).contains("blocked"));
        for own in [["--title", "x"], ["--description", "x"], ["--criteria", "x"], ["--met", "1"]] {
            anna.fails(2, &["set", "1", "2", own[0], own[1]], &["one issue", own[0]]);
        }
    }
}

#[test]
fn cl_23_a_done_when_point_can_be_corrected() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--criterion", "one", "--criterion", "two", "--criterion", "three"]);
    anna.ok(&["set", "1", "--met", "1,2"]);
    assert!(anna.ok(&["show", "1"]).contains("done when: [x]1 one  [x]2 two  [ ]3 three"));
    let reply = anna.ok(&["set", "1", "--not-met", "2", "--not-criterion", "1"]);
    assert!(reply.contains("done when: [ ]1 two  [ ]2 three"), "numbers change, so the reply shows them: {reply}");
    anna.fails(1, &["set", "1", "--not-met", "7"], &["no number 7", "[ ]1 two"]);
    anna.fails(1, &["set", "1", "--not-criterion", "7"], &["no number 7"]);
}

fn replacing(desk: &Desk, change: &str) -> String {
    editor(desk, &format!("sed {change} \"$1\" > new.md; cat new.md > \"$1\"; cp \"$1\" seen.md"))
}

/// The review of 2026-12-28: a text opened again silently replaced what somebody else had stored since.
#[test]
fn cl_20_a_text_opened_again_keeps_what_others_did() {
    let (world, anna) = World::new("server");
    let anna = anna.person();
    anna.ok(&["label", "one", "two"]);
    issue(&anna);
    let ben = world.joins(&anna, "ben", "");
    let script = replacing(&anna, "-e 's/a test/a test, run/' -e 's/^title: .*/title: Mine/' -e 's/^labels:.*/labels: one/' -e 's/^state: .*/state: Todoo/'");
    anna.fails(1, &["edit", "1", "--editor", &script], &["Todoo", "Your text is kept"]);
    ben.ok(&["show", "1", "--json", "criteria"]);
    ben.ok(&["set", "1", "--criterion", "important", "--met", "1", "--label", "two", "--title", "Ben's title"]);
    let script = replacing(&anna, "-e 's/^state: .*/state: Todo/'");
    anna.ok(&["edit", "1", "--editor", &script]);
    let seen = fs::read_to_string(anna.folder.join("seen.md")).unwrap();
    assert!(seen.contains("title: Mine") && seen.contains("Ben's title"), "both values are there: {seen}");
    let found = anna.ok(&["show", "1", "--json", "title,labels,criteria"]);
    let expected = serde_json::json!({
        "title": "Mine", "labels": ["one", "two"],
        "criteria": [{ "text": "shows it", "done": true }, { "text": "a test, run", "done": false }, { "text": "important", "done": false }],
    });
    assert_eq!(serde_json::from_str::<serde_json::Value>(&found).unwrap(), expected);
}

#[test]
fn cl_19_an_editor_that_does_not_wait_loses_nothing() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    issue(&anna);
    let window = editor(&anna, "echo \"$1\" > path");
    assert!(anna.ok(&["edit", "1", "--editor", &window]).contains("wait"));
    let draft = fs::read_to_string(anna.folder.join("path")).unwrap();
    let text = fs::read_to_string(draft.trim()).unwrap();
    fs::write(draft.trim(), text.replace("EUR only", "EUR and USD")).unwrap();
    let script = replacing(&anna, "-e ''");
    anna.ok(&["edit", "1", "--editor", &script]);
    assert_eq!(description(&anna), TEXT.replace("EUR only", "EUR and USD"));
    // Two at once would share the file.
    let trk = env!("CARGO_BIN_EXE_trk");
    let script = editor(&anna, &format!("'{trk}' edit 1 --editor true > second 2>&1; sed -e 's/USD/JPY/' \"$1\" > new.md; cat new.md > \"$1\""));
    anna.ok(&["edit", "1", "--editor", &script]);
    let second = fs::read_to_string(anna.folder.join("second")).unwrap();
    assert!(second.contains("open") && second.starts_with("error"), "{second}");
    assert!(description(&anna).contains("JPY"));
    // What is no text any more must not stop every later try.
    let broken = editor(&anna, "printf '\\377\\376' > \"$1\"");
    anna.fails(1, &["edit", "1", "--editor", &broken], &["--discard"]);
    anna.fails(1, &["edit", "1", "--editor", &broken], &["--discard"]);
    let script = replacing(&anna, "-e ''");
    anna.ok(&["edit", "1", "--discard", "--editor", &script]);
}

#[test]
fn cl_24_a_number_means_the_point_that_was_shown() {
    let (world, anna) = World::new("server");
    anna.ok(&["new", "x", "--criterion", "a", "--criterion", "b", "--criterion", "c", "--criterion", "d", "--state", "todo"]);
    anna.ok(&["next"]);
    let ben = world.joins(&anna, "ben", "");
    ben.fails(1, &["set", "1", "--not-criterion", "1"], &["[ ]1 a", "[ ]2 b"]);
    ben.ok(&["set", "1", "--not-criterion", "1"]);
    anna.ok(&["ls", "--fresh"]);
    anna.ok(&["set", "1", "--met", "2"]);
    let shown = anna.ok(&["show", "1"]);
    assert!(shown.contains("[x]1 b") && shown.contains("[ ]2 c"), "{shown}");
    ben.ok(&["set", "1", "--not-criterion", "1"]);
    anna.ok(&["ls", "--fresh"]);
    // It is gone, so any other would be a guess. The refusal shows the list, which counts from then on.
    anna.fails(1, &["note", "1", "--met", "1"], &["\"b\"", "[ ]1 c"]);
    anna.ok(&["note", "1", "--met", "1"]);
    anna.ok(&["finish", "1", "done", "--met", "2"]);
}

#[test]
fn cl_07_a_point_is_not_removed_twice() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "x", "--criterion", "one", "--criterion", "two", "--criterion", "three"]);
    // Nobody reads the reply, so the command counts as interrupted.
    let cut = anna.sh("(sleep 0.3; trk set 1 --not-criterion 1; echo $? > code) | true; sleep 3; cat code");
    assert!(cut.status.success(), "{cut:?}");
    let reply = anna.ok(&["set", "1", "--not-criterion", "1"]);
    let shown = anna.ok(&["show", "1"]);
    assert!(reply.contains("already stored") && shown.contains("1 two") && shown.contains("2 three"), "{reply}{shown}");
}

#[test]
fn cl_23_spaces_in_a_point_do_not_matter() {
    let (_world, anna) = World::new("sqlite");
    let anna = anna.person();
    anna.ok(&["new", "x", "--criterion", "a  test\nhere", "--criterion", "other"]);
    anna.ok(&["set", "1", "--met", "1"]);
    let script = replacing(&anna, "-e 's/other/another/'");
    anna.ok(&["edit", "1", "--editor", &script]);
    assert!(anna.ok(&["show", "1"]).contains("done when: [x]1 a test here  [ ]2 another"));
}

#[test]
fn is_10_an_agent_cannot_drop_what_its_work_is_measured_by() {
    let (world, anna) = World::new("sqlite");
    anna.ok(&["new", "x", "--criterion", "hard", "--state", "todo"]);
    anna.ok(&["next"]);
    for change in [["--not-criterion", "1"], ["--criteria", "easy"]] {
        anna.fails(1, &["set", "1", change[0], change[1]], &["person", "trk stuck PAY-1"]);
    }
    // A person can, and anybody can add one.
    anna.ok(&["set", "1", "--criterion", "harder"]);
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["show", "1", "--json", "criteria"]);
    ben.ok(&["set", "1", "--not-criterion", "1"]);
}

#[test]
fn cl_16_a_passage_from_standard_input_brings_no_line_break() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "x", "--description", "Shows EUR only"]);
    assert!(anna.sh("echo 'EUR, USD' | trk edit 1 --old EUR --new -").status.success());
    assert_eq!(description(&anna), "Shows EUR, USD only");
}

#[test]
fn cl_16_a_refusal_that_shows_the_text_counts_as_reading_it() {
    let (world, anna) = World::new("server");
    issue(&anna);
    let ben = world.joins(&anna, "ben", "");
    ben.fails(1, &["edit", "1", "--old", "GBP", "--new", "x"], &[TEXT]);
    ben.ok(&["set", "1", "--description", "new"]);
}

/// Each part of an issue says by its option whether a text is added or takes the place of another.
#[test]
fn cl_58_replacing_adding_clearing_and_leaving_out_differ() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Texts", "--state", "todo", "--description", "Table:\n\n| a |\n| - |\n\n- [ ] Tested", "--criterion", "Tested"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["note", "1", "first", "--plan", "look", "--plan", "fix", "--next", "look"]);
    let progress = || serde_json::from_str::<serde_json::Value>(&anna.ok(&["show", "1", "--json", "progress,criteria,description"])).unwrap();
    // Left out stays, a note is added, and an empty next step is none.
    anna.ok(&["note", "1", "second"]);
    let now = progress();
    assert_eq!((now["progress"]["notes"].as_array().unwrap().len(), &now["progress"]["next"]), (2, &serde_json::json!("look")));
    anna.ok(&["note", "1", "--next", ""]);
    assert_eq!(progress()["progress"]["next"], "");
    anna.ok(&["note", "1", "--plan", "ship"]);
    assert_eq!(progress()["progress"]["plan"].as_array().unwrap().len(), 1);
    anna.fails(1, &["note", "1", ""], &["nothing to note"]);
    // A box in the description is a text. Only --met marks a point.
    anna.ok(&["edit", "1", "--old", "- [ ] Tested", "--new", "- [x] Tested"]);
    let now = progress();
    assert!(now["description"].as_str().unwrap().ends_with("| - |\n\n- [x] Tested") && now["criteria"][0]["done"] != true, "{now}");
    anna.fails(1, &["finish", "1", "Done"], &["Tested"]);
}

/// Two people change different paragraphs at the same time, one of them in an editor.
#[test]
fn cl_58_the_editor_opens_with_both_changes() {
    let (world, anna) = World::new("sqlite");
    let anna = anna.person();
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "Texts", "--description", "First.\n\nSecond.\n\nThird."]);
    ben.ok(&["show", "1"]);
    let (folder, home, trk) = (ben.folder.display(), ben.home.display(), env!("CARGO_BIN_EXE_trk"));
    let meanwhile = format!(
        "(cd '{folder}' && XDG_DATA_HOME='{home}/data' XDG_CONFIG_HOME='{home}/config' TRK_MEMBER=ben '{trk}' edit 1 --old Third. --new 3.) > /dev/null || exit 7\n"
    );
    let script = editor(&anna, &(meanwhile + "sed -e 's/First/1/' \"$1\" > new.md; cat new.md > \"$1\"\n"));
    anna.fails(1, &["edit", "1", "--editor", &script], &["changed in the meantime: description", "Your text is kept"]);
    let script = editor(&anna, "cp \"$1\" seen.md; touch \"$1\"");
    anna.ok(&["edit", "1", "--editor", &script]);
    let seen = fs::read_to_string(anna.folder.join("seen.md")).unwrap();
    assert!(seen.contains("1.\n\nSecond.\n\n3.") && !seen.contains("<<<<<<<"), "{seen}");
    assert_eq!(description(&anna), "1.\n\nSecond.\n\n3.");
}
