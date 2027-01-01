//! Assignment, discovery and competing choices, docs/specs/labels.md.
use crate::cli::{Desk, World};
use crate::retry::unread;
use serde_json::{Value, json};
use std::fs;

fn catalog(d: &Desk) -> Value {
    let reply = d.ok(&["label", "--json"]);
    assert!(reply.len() <= 256, "{reply}");
    serde_json::from_str(&reply).unwrap()
}

fn read(d: &Desk, words: &[&str], fields: &str) -> Value {
    serde_json::from_str(&d.ok(&[words, &["--fresh", "--json", fields]].concat())).unwrap()
}

fn define(d: &Desk) {
    d.ok(&["label", "cli", "database", "test:fixture"]);
    d.ok(&["label", "--group", "Component", "CLI", "database"]);
    d.ok(&["label", "--group", "Risk", "Low", "Medium", "High"]);
}

#[test]
fn lg_01_bu_26_one_read_describes_choices_and_a_mode_change_counts_closed_issues_too() {
    let (_w, d) = World::new("sqlite");
    define(&d);
    assert_eq!(
        catalog(&d),
        json!({"free":["test:fixture"],"label_groups":{
            "Component":{"mode":"multi","labels":["cli","database"]},
            "Risk":{"mode":"single","labels":["High","Low","Medium"]}
        }})
    );
    let names = d.ok(&["label"]);
    assert!(names.contains("Component (multi): cli, database") && names.contains("Risk (single): High, Low, Medium") && names.len() < 144, "{names}");
    d.ok(&["new", "First", "--label", "cli,database"]);
    d.ok(&["new", "Second", "--label", "database,CLI"]);
    d.ok(&["set", "2", "--state", "done"]);
    let before = read(&d, &["ls", "--all"], "number,labels,history");
    d.fails(1, &["label", "--group", "component", "--mode", "single", "api"], &["Component", "2 issues"]);
    assert_eq!(catalog(&d)["label_groups"]["Component"]["mode"], "multi");
    assert_eq!(catalog(&d)["label_groups"]["Component"]["labels"], json!(["cli", "database"]));
    assert_eq!(before, read(&d, &["ls", "--all"], "number,labels,history"));
    d.fails(1, &["label", "--group", "Area", "Risk"], &["Risk", "group"]);
    d.fails(1, &["label", "--group", "Area", "low"], &["Low", "Risk"]);
    d.fails(1, &["label", "risk"], &["Risk", "group"]);
    d.fails(1, &["label", "--group", "cli", "test:fixture"], &["cli", "label"]);
    d.fails(1, &["label", "--group", "Part,Area", "extra"], &["comma"]);
    d.ok(&["set", "1", "2", "--not-label", "database"]);
    d.ok(&["label", "--group", "component", "--mode", "single"]);
    assert_eq!(catalog(&d)["label_groups"]["Component"]["mode"], "single");
    let values = (0..251).map(|i| format!("Name{i}")).collect::<Vec<_>>();
    let limit = [vec!["label", "--group", "Others"], values.iter().map(String::as_str).collect()].concat();
    d.fails(1, &limit, &["250"]);
    d.ok(&limit[..limit.len() - 1]);
    d.fails(1, &["label", "--group", "Others", "overflow"], &["250"]);
}

#[test]
fn lg_02_bu_26_one_creation_one_edit_one_specialist_claim() {
    let (_w, d) = World::new("sqlite");
    define(&d);
    let new = d.ok(&["new", "Index", "--state", "todo", "--label", "database,CLI,low,test:fixture", "--criterion", "Builds"]);
    assert!(new.contains("Low, cli, database, test:fixture") && new.len() <= 100, "{new}");
    let set = d.ok(&["set", "1", "--label", "High"]);
    assert!(set.contains("High, cli, database, test:fixture") && !set.contains("Low") && set.len() <= 100, "{set}");
    assert_eq!(
        read(&d, &["show", "1"], "labels,label_groups"),
        json!({"labels":["High","cli","database","test:fixture"],
      "label_groups":{"Component":["cli","database"],"Risk":["High"]}})
    );
    for label in ["component", "database", "cli", "risk,Component,High"] {
        assert_eq!(read(&d, &["ls", "--label", label], "number"), json!([{"number":1}]));
    }
    let history = read(&d, &["show", "1"], "history");
    assert!(history.to_string().contains("Low") && history.to_string().contains("High"), "{history}");
    let reply = d.ok(&["next", "--label", "Component,risk", "--json", "number,label_groups"]);
    assert_eq!(serde_json::from_str::<Value>(&reply).unwrap(), json!({"number":1,"label_groups":{"Component":["cli","database"],"Risk":["High"]}}));
    assert!(reply.len() <= 100, "{reply}");
    d.ok(&["set", "1", "--labels", "CLI,Medium"]);
    assert_eq!(read(&d, &["show", "1"], "labels"), json!({"labels":["Medium","cli"]}));
    d.ok(&["set", "1", "--labels", ""]);
    assert_eq!(read(&d, &["show", "1"], "labels,label_groups"), json!({"labels":[],"label_groups":{}}));
}

#[test]
fn lg_02_bu_26_ambiguous_edits_leave_every_target_and_field_intact() {
    let (_w, d) = World::new("sqlite");
    define(&d);
    for title in ["first", "second"] {
        d.ok(&["new", title, "--label", "Low"]);
    }
    let before = read(&d, &["ls", "--all"], "number,title,priority,labels,history");
    d.fails(1, &["new", "lost", "--label", "Risk"], &["Risk", "group", "High", "Low", "Medium"]);
    let (code, why) = d.run(&["set", "1", "2", "--priority", "high", "--label", "high,Medium"]);
    assert!(code == 1 && why.contains("Risk") && why.contains("High") && why.contains("Medium") && why.len() <= 170, "{code} {why}");
    for other in ["--label", "--not-label"] {
        d.fails(2, &["set", "1", "2", "--labels", "cli", "--priority", "high", other, "High"], &["--labels", other]);
    }
    d.fails(1, &["set", "1", "2", "--labels", "Low,High", "--priority", "high"], &["Low", "High", "Risk"]);
    assert_eq!(before, read(&d, &["ls", "--all"], "number,title,priority,labels,history"));
    let ok = d.ok(&["set", "1", "2", "--priority", "high", "--label", "Medium"]);
    assert!(ok.matches("Medium").count() == 2 && ok.len() <= 128, "{ok}");
}

#[test]
fn lg_03_plan_and_import_cannot_bypass_the_group_rule() {
    let (_w, d) = World::new("sqlite");
    define(&d);
    let issue = json!({"ref":"db","title":"Table","labels":["Low","high"]});
    let other = json!({"ref":"ui","title":"Page","labels":["Component"]});
    fs::write(d.folder.join("plan.json"), json!({"request":"risk-1","issues":[issue,other]}).to_string()).unwrap();
    d.fails(1, &["create-many", "plan.json"], &["db", "Risk", "ui", "Component"]);
    for labels in [json!(["risk"]), json!(["medium", "High"])] {
        let input =
            json!({"issues":[{"number":1,"title":"Imported","state":"todo","labels":["spare"]},{"number":2,"title":"Other","state":"todo","labels":labels}]});
        fs::write(d.folder.join("tasks.json"), input.to_string()).unwrap();
        d.fails(1, &["import", "tasks.json"], &["Risk"]);
        assert_eq!(catalog(&d)["free"], json!(["test:fixture"]));
    }
    assert_eq!(read(&d, &["ls", "--all"], "number"), json!([]));
    let plan = json!({"request":"risk-1","issues":[{"ref":"db","title":"Table","labels":["High","database","cli"]}]});
    fs::write(d.folder.join("plan.json"), plan.to_string()).unwrap();
    let command = ["create-many", "plan.json"];
    assert!(d.ok(&command).contains("PAY-1"));
    d.ok(&["set", "1", "--label", "Medium"]);
    d.ok(&command);
    assert_eq!(read(&d, &["show", "1"], "labels"), json!({"labels":["Medium","cli","database"]}));
}

#[test]
fn lg_04_bu_26_stale_choices_refuse_as_a_unit_but_independent_labels_merge() {
    let (w, a) = World::new("server");
    define(&a);
    for title in ["first", "second"] {
        a.ok(&["new", title, "--label", "Low"]);
    }
    let b = w.joins(&a, "bob", "codex");
    read(&b, &["show", "1", "2"], "labels");
    a.ok(&["set", "2", "--label", "High,cli"]);
    let command = ["set", "1", "2", "--label", "Medium,test:fixture"];
    let (code, refusal) = b.run(&command);
    assert!(code == 1 && refusal.contains("PAY-2") && refusal.contains("Risk") && refusal.contains("High") && refusal.len() <= 160, "{code} {refusal}");
    assert_eq!(read(&a, &["show", "1", "2"], "labels"), json!([{"labels":["Low"]},{"labels":["High","cli"]}]));
    let saved = b.ok(&command);
    assert!(saved.contains("Medium, cli, test:fixture") && saved.len() + refusal.len() <= 310, "{saved}");
    a.ok(&["set", "2", "--label", "database"]);
    assert_eq!(read(&b, &["show", "2"], "labels"), json!({"labels":["Medium","cli","database","test:fixture"]}));
    a.ok(&["set", "2", "--not-label", "cli"]);
    b.fails(1, &["set", "2", "--labels", "High"], &["PAY-2", "labels", "database"]);
    assert_eq!(read(&a, &["show", "2"], "labels"), json!({"labels":["Medium","database","test:fixture"]}));
    b.ok(&["set", "2", "--label", "Low"]);
    a.fails(1, &["set", "2", "--not-label", "Medium"], &["PAY-2", "Risk", "Low"]);
    assert_eq!(read(&b, &["show", "2"], "labels"), json!({"labels":["Low","database","test:fixture"]}));
}

#[test]
fn lg_04_recover_a_lost_reply_without_replacing_a_later_choice() {
    let (w, a) = World::new("sqlite");
    define(&a);
    a.ok(&["new", "One", "--label", "Low"]);
    let b = w.joins(&a, "bob", "codex");
    let command = ["set", "1", "--label", "High"];
    unread(&a, &command);
    read(&b, &["show", "1"], "labels");
    b.ok(&["set", "1", "--label", "Medium"]);
    let replay = a.ok(&command);
    assert!(replay.contains("already stored") && replay.len() <= 160, "{replay}");
    assert_eq!(read(&b, &["show", "1"], "labels"), json!({"labels":["Medium"]}));
}

#[test]
fn lg_04_a_reopened_draft_preserves_competing_choices_including_clears() {
    let (_w, d) = World::new("sqlite");
    let d = d.person();
    define(&d);
    for (n, wanted) in [("1", "Medium"), ("2", "")] {
        d.ok(&["new", "Choice", "--label", "Low"]);
        let edit = ["edit", n, "--editor", "sh editor.sh"];
        let script = format!(
            "set -e\nsed 's/^labels:.*/labels: {wanted}/' \"$1\" > revised\ncat revised > \"$1\"\n'{}' set {n} --label High,cli > concurrent",
            env!("CARGO_BIN_EXE_trk")
        );
        fs::write(d.folder.join("editor.sh"), script).unwrap();
        d.fails(1, &edit, &["Risk", "High", "Your text is kept"]);
        fs::write(d.folder.join("editor.sh"), "cat \"$1\" > seen\ntrue").unwrap();
        let (code, reply) = d.run(&edit);
        let opened = fs::read_to_string(d.folder.join("seen")).unwrap();
        assert!(
            code != 0 && reply.contains("Resolve") && opened.contains("Risk") && opened.contains("High") && opened.contains("cli") && opened.contains(wanted),
            "{reply}\n{opened}"
        );
        assert_eq!(read(&d, &["show", n], "labels"), json!({"labels":["High","cli"]}));
        fs::write(d.folder.join("editor.sh"), "sed '/^# Resolve/d' \"$1\" > revised\ncat revised > \"$1\"").unwrap();
        let saved = d.ok(&edit);
        assert!(saved.contains("cli") && saved.contains(wanted), "{saved}");
        let mut expected = vec!["cli"];
        if !wanted.is_empty() {
            expected.insert(0, wanted);
        }
        assert_eq!(read(&d, &["show", n], "labels"), json!({"labels":expected}));
    }
}

#[test]
fn lg_04_interrupted_before_fulfillment_uses_the_original_choice_on_restart() {
    let (w, a) = World::new("sqlite");
    define(&a);
    a.ok(&["new", "Choice", "--label", "Low"]);
    let command = ["set", "1", "--label", "Low"];
    unread(&a, &command);
    let file = marker(&a);
    let marker = fs::read_to_string(&file).unwrap();
    // Simulate interruption after evaluating the cached revision, before confirming a no-op on the current revision.
    fs::write(&file, marker.strip_suffix("\nfulfilled").unwrap()).unwrap();
    let b = w.joins(&a, "bob", "codex");
    b.ok(&["set", "1", "--label", "High"]);
    a.fails(1, &command, &["Risk", "High"]);
    assert_eq!(read(&b, &["show", "1"], "labels"), json!({"labels":["High"]}));
    let saved = a.ok(&command);
    assert!(saved.contains("Low") && saved.len() <= 100, "{saved}");
    assert_eq!(read(&b, &["show", "1"], "labels"), json!({"labels":["Low"]}));
}

#[test]
fn lg_04_a_new_mode_cannot_turn_an_addition_into_an_unseen_removal() {
    let (w, a) = World::new("server");
    a.ok(&["label", "one", "two"]);
    a.ok(&["new", "Two components", "--label", "one"]);
    let b = w.joins(&a, "bob", "codex");
    read(&b, &["show", "1"], "labels");
    a.ok(&["label", "--group", "Mode", "--mode", "single", "one", "two"]);
    b.fails(1, &["set", "1", "--label", "two"], &["Mode", "one"]);
    assert_eq!(read(&a, &["show", "1"], "labels"), json!({"labels":["one"]}));
    b.ok(&["set", "1", "--label", "two"]);
    assert_eq!(read(&a, &["show", "1"], "labels"), json!({"labels":["two"]}));
}

#[test]
fn lg_01_lg_04_a_lost_mode_change_does_not_reverse_a_later_decision() {
    let (w, a) = World::new("sqlite");
    define(&a);
    let b = w.joins(&a, "bob", "codex");
    let switch = ["label", "--group", "Component", "--mode", "single"];
    unread(&a, &switch);
    b.ok(&["label", "--group", "Component", "--mode", "multi"]);
    assert!(a.ok(&switch).contains("already stored"));
    assert_eq!(catalog(&a)["label_groups"]["Component"]["mode"], "multi");
    a.ok(&["new", "Both", "--label", "database,cli"]);
}

#[test]
fn lg_03_an_editor_cannot_request_two_values_by_leaving_the_first() {
    let (_w, d) = World::new("sqlite");
    let d = d.person();
    define(&d);
    d.ok(&["new", "One", "--label", "Low"]);
    fs::write(d.folder.join("editor.sh"), "sed 's/^labels:.*/labels: Low,High/' \"$1\" > revised\ncat revised > \"$1\"").unwrap();
    d.fails(1, &["edit", "1", "--editor", "sh editor.sh"], &["Risk", "High", "Low", "Your text is kept"]);
    assert_eq!(read(&d, &["show", "1"], "labels"), json!({"labels":["Low"]}));
}

#[test]
fn lg_04_bu_26_a_retry_does_not_turn_replacement_into_an_unrelated_addition() {
    let (w, a) = World::new("server");
    define(&a);
    a.ok(&["new", "Release", "--label", "Low"]);
    let b = w.joins(&a, "ben", "codex");
    read(&b, &["show", "1"], "labels");
    let switch = ["label", "--group", "Risk", "--mode", "multi"];
    unread(&a, &switch);
    let status = a.ok(&[&switch[..], &["--json"]].concat());
    assert_eq!(serde_json::from_str::<Value>(&status).unwrap()["label_groups"]["Risk"]["mode"], "multi");
    b.fails(1, &["set", "1", "--label", "High"], &["Risk", "multi", "PAY-1"]);
    assert_eq!(read(&a, &["show", "1"], "labels"), json!({"labels":["Low"]}));
    b.ok(&["set", "1", "--label", "High"]);
    assert_eq!(read(&a, &["show", "1"], "labels"), json!({"labels":["High","Low"]}));
}

#[test]
fn lg_04_an_unseen_relaxation_keeps_the_earlier_exclusive_choice() {
    let (w, a) = World::new("server");
    define(&a);
    a.ok(&["new", "Release", "--label", "Low"]);
    let b = w.joins(&a, "ben", "codex");
    read(&b, &["show", "1"], "labels");
    a.ok(&["label", "--group", "Risk", "--mode", "multi"]);
    a.ok(&["set", "1", "--label", "Medium"]);
    b.fails(1, &["set", "1", "--label", "High"], &["Risk", "multi", "PAY-1"]);
    assert_eq!(read(&a, &["show", "1"], "labels"), json!({"labels":["Low","Medium"]}));
}

#[test]
fn lg_01_st_15_required_policy_cannot_be_ignored_or_silently_flattened() {
    let mut value = json!(trk::rules::Tracker::new("PAY"));
    value["labels"] = json!(["db", "web"]);
    let group = json!({"mode":"multi","labels":["db","web"]});
    value["policy"]["label_groups"] = json!({"Area":group.clone()});
    assert_eq!(json!(trk::rules::settings(value.clone()).unwrap()), value);
    for broken in [
        json!({"Db":group}),
        json!({"Area":group,"scope":group}),
        json!({"Area":{"mode":"multi","labels":["missing"]}}),
        json!({"Area":{"mode":"multi","labels":[]}}),
        json!({"Area":{"mode":"multi","labels":["db"],"required":true}}),
        json!({"Area":{"mode":"new","labels":["db"]}}),
    ] {
        value["policy"]["label_groups"] = broken;
        assert!(trk::rules::settings(value.clone()).is_err(), "{value}");
    }
}

#[test]
fn lg_03_bc_02_bu_26_one_row_reports_each_single_choice_conflict_before_correction() {
    let (_w, d) = World::new("sqlite");
    define(&d);
    d.ok(&["label", "--group", "Layer", "UI", "Core"]);
    let plan = |labels: &[&str]| {
        let data = json!({"request":"risk-2","issues":[{"ref":"db","title":"Table","labels":labels}]});
        fs::write(d.folder.join("plan.json"), data.to_string()).unwrap();
    };
    plan(&["Low", "High", "UI", "Core"]);
    let (exit, why) = d.run(&["create-many", "plan.json", "--all-errors"]);
    assert!(exit == 1 && ["db", "Risk", "Low", "High", "Layer", "UI", "Core"].iter().all(|word| why.contains(word)), "{why}");
    assert_eq!(read(&d, &["ls", "--all"], "number"), json!([]));
    plan(&["High", "Core"]);
    let saved = d.ok(&["create-many", "plan.json"]);
    assert!(saved.contains("PAY-1") && why.len() + saved.len() <= 310, "{why} / {saved}");
    assert_eq!(read(&d, &["show", "1"], "labels"), json!({"labels":["Core","High"]}));
}

fn miss_label_refusal(desk: &Desk, change: &[&str]) {
    let writer = crate::kit::unreadable();
    let status = desk.command(change).stdout(writer.try_clone().unwrap()).stderr(writer).status().unwrap();
    assert_eq!(status.code(), Some(1));
}

#[test]
fn lg_04_bu_26_a_cold_second_target_cannot_refresh_an_earlier_choice_even_after_restart() {
    let (w, a) = World::new("server");
    define(&a);
    a.ok(&["new", "First", "--label", "Low"]);
    let b = w.joins(&a, "bob", "codex");
    read(&b, &["show", "1"], "labels");
    a.ok(&["new", "Second", "--label", "Low"]);
    a.ok(&["set", "1", "--label", "High,cli"]);
    let edit = ["set", "1", "2", "--label", "Medium"];
    miss_label_refusal(&b, &edit);
    let (exit, conflict) = b.run(&edit);
    assert!(exit == 1 && conflict.contains("PAY-1") && conflict.contains("High"), "{exit} {conflict}");
    assert_eq!(read(&a, &["show", "1", "2"], "labels"), json!([{"labels":["High","cli"]},{"labels":["Low"]}]));
    let saved = b.ok(&edit);
    assert!(saved.matches("Medium").count() == 2 && saved.len() + conflict.len() <= 310, "{saved}");
    assert_eq!(read(&a, &["show", "1", "2"], "labels"), json!([{"labels":["Medium","cli"]},{"labels":["Medium"]}]));
}

#[test]
fn lg_04_bu_26_cl_26_a_lost_label_warning_does_not_authorize_an_identical_edit() {
    let (w, a) = World::new("server");
    define(&a);
    a.ok(&["new", "Choice", "--label", "Low"]);
    let b = w.joins(&a, "bob", "codex");
    read(&b, &["show", "1"], "labels");
    a.ok(&["set", "1", "--label", "High"]);
    let change = ["set", "1", "--label", "Medium"];
    miss_label_refusal(&b, &change);
    let (code, refusal) = b.run(&change);
    assert!(code == 1 && refusal.contains("High") && refusal.contains("Risk"), "{code} {refusal}");
    assert_eq!(read(&a, &["show", "1"], "labels"), json!({"labels":["High"]}));
    let saved = b.ok(&change);
    assert!(saved.contains("Medium") && saved.len() + refusal.len() <= 310, "{saved}");
}

#[test]
fn lg_04_cl_19_cl_20_a_partial_draft_refresh_keeps_the_dispute_and_independent_changes() {
    use std::os::unix::fs::PermissionsExt;
    let (w, a) = World::new("sqlite");
    let a = a.person();
    define(&a);
    a.ok(&["new", "Choice", "--label", "Low"]);
    let b = w.joins(&a, "bob", "");
    let edit = ["edit", "1", "--editor", "sh editor.sh"];
    fs::write(a.folder.join("editor.sh"), "echo \"$1\" > opened\nsed 's/^labels:.*/labels:/' \"$1\" > clear\ncat clear > \"$1\"\nexit 1").unwrap();
    a.fails(1, &edit, &["kept"]);
    b.ok(&["set", "1", "--label", "High,cli"]);
    let path = fs::read_to_string(a.folder.join("opened")).unwrap();
    let path = path.trim();
    fs::write(a.folder.join("editor.sh"), "cat \"$1\" > seen").unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o400)).unwrap();
    let (_, why) = a.run(&edit);
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(why.contains("ermission") || why.contains("Resolve"), "{why}");
    let (code, answer) = a.run(&edit);
    let seen = fs::read_to_string(a.folder.join("seen")).unwrap();
    assert!(code != 0 && answer.contains("Resolve") && seen.contains("High") && seen.contains("cli"), "{answer}\n{seen}");
    assert_eq!(read(&b, &["show", "1"], "labels"), json!({"labels":["High","cli"]}));
}

#[test]
fn lg_04_cl_19_an_incomplete_draft_never_silently_disappears() {
    let (_w, a) = World::new("sqlite");
    let a = a.person();
    a.ok(&["new", "Choice"]);
    fs::write(a.folder.join("editor.sh"), "echo \"$1\" > opened\necho 'A private draft' >> \"$1\"\nexit 1").unwrap();
    let edit = ["edit", "1", "--editor", "sh editor.sh"];
    a.fails(1, &edit, &["kept"]);
    let path = fs::read_to_string(a.folder.join("opened")).unwrap();
    let text = std::path::Path::new(path.trim());
    let base = text.with_extension("json");
    let original = fs::read_to_string(text).unwrap();
    fs::write(a.folder.join("editor.sh"), "echo launched > launched").unwrap();
    fs::write(&base, "{").unwrap();
    a.fails(1, &edit, &["draft", "--discard"]);
    fs::remove_file(&base).unwrap();
    a.fails(1, &edit, &["draft", "--discard"]);
    assert!(!a.folder.join("launched").exists());
    assert_eq!(fs::read_to_string(text).unwrap(), original);
    a.ok(&["edit", "1", "--discard", "--editor", "true"]);
}

fn marker(d: &Desk) -> std::path::PathBuf {
    let dir = fs::read_dir(d.home.join("data/trk/copies")).unwrap().next().unwrap().unwrap().path().join("attempts");
    let mut files = fs::read_dir(dir).unwrap();
    let path = files.next().unwrap().unwrap().path();
    assert!(files.next().is_none());
    path
}

#[test]
fn lg_04_bu_26_a_refresh_interrupted_before_saving_the_full_comparison_never_authorizes_replacement() {
    for (flag, value) in [("--labels", "Medium"), ("--not-label", "High")] {
        let (w, a) = World::new("server");
        define(&a);
        a.ok(&["new", "First", "--label", "Low"]);
        let b = w.joins(&a, "bob", "codex");
        read(&b, &["show", "1"], "labels");
        a.ok(&["new", "Second", "--label", "Low"]);
        a.ok(&["set", "1", "--label", "High,cli"]);
        let edit = ["set", "1", "2", flag, value];
        miss_label_refusal(&b, &edit);
        let path = marker(&b);
        let record = fs::read_to_string(&path).unwrap();
        // Keep only the anchor, exactly as if the client stopped between sync and recording the complete comparison (LG-04).
        let anchor = record.split_once("\ninput ").unwrap().0;
        assert_eq!(anchor.lines().count(), 2);
        fs::write(&path, anchor).unwrap();
        miss_label_refusal(&b, &edit);
        let (exit, conflict) = b.run(&edit);
        assert!(
            exit == 1 && conflict.contains("PAY-1") && conflict.contains("High") && conflict.contains("PAY-2") && conflict.contains("Low"),
            "{exit} {conflict}"
        );
        assert_eq!(read(&a, &["show", "1", "2"], "labels"), json!([{"labels":["High","cli"]},{"labels":["Low"]}]));
        let saved = b.ok(&edit);
        assert!(saved.len() + conflict.len() <= 310, "{saved}");
        let after = read(&a, &["show", "1", "2"], "labels");
        assert_eq!(
            after,
            if flag == "--labels" { json!([{"labels":["Medium"]},{"labels":["Medium"]}]) } else { json!([{"labels":["cli"]},{"labels":["Low"]}]) }
        );
    }
}

#[test]
fn lg_04_cl_20_st_11_a_late_proposal_can_win_after_an_absent_receipt_at_a_newer_revision() {
    use trk::{
        storage::{self, Change, Command, Outcome, Place},
        tracker::upgrade::Snapshot,
    };
    let (w, a) = World::new("sqlite");
    let a = a.person();
    define(&a);
    a.ok(&["new", "Choice", "--label", "Low"]);
    let b = w.joins(&a, "ben", "");
    let edit = ["edit", "1", "--editor", "sh editor.sh"];
    fs::write(a.folder.join("editor.sh"), "sed 's/^labels:.*/labels: High/' \"$1\" > submitted\ncat submitted > \"$1\"").unwrap();
    unread(&a, &edit);
    let path = marker(&a);
    let (key, _) = path.file_name().unwrap().to_str().unwrap().split_once('_').unwrap();
    let id = uuid::Uuid::new_v4().to_string();
    fs::rename(&path, path.with_file_name(format!("{key}_{id}"))).unwrap();
    b.ok(&["set", "1", "--label", "Low,cli"]);
    let place = Place { tracker: "main".into(), directory: a.folder.clone(), data: a.home.join("data/trk") };
    let db = storage::open(json!({"backend":"sqlite","key":"PAY"}).as_object().unwrap(), &place).unwrap();
    let second = Snapshot::capture(&*db).unwrap();
    fs::write(a.folder.join("editor.sh"), "exit 1").unwrap();
    a.fails(1, &edit, &["editor", "kept"]);
    // The attempt is anchored before this revision, but its last request can still land against it (ST-11).
    let mut row = second.records()["issues/1"].clone();
    row["labels"] = json!(["High", "cli"]);
    let command = Command { id, summary: "late second proposal".into() };
    assert!(matches!(db.commit(second.revision(), &[Change::put("issues/1", row)], &command).unwrap(), Outcome::Accepted(_)));
    assert_eq!(read(&b, &["show", "1"], "labels"), json!({"labels":["High","cli"]}));
    b.ok(&["set", "1", "--label", "Low"]);
    let before = Snapshot::capture(&*db).unwrap();
    fs::write(a.folder.join("editor.sh"), "echo launched > launched").unwrap();
    let result = a.ok(&edit);
    assert!(result.contains("already stored") && result.len() <= 200, "{result}");
    assert!(!a.folder.join("launched").exists());
    assert_eq!(Snapshot::capture(&*db).unwrap(), before);
}

#[test]
fn lg_04_bu_26_one_repeat_must_not_approve_an_undisclosed_choice_on_another_target_or_group() {
    let (w, a) = World::new("server");
    define(&a);
    a.ok(&["label", "--group", "Layer", "App", "Core", "UI"]);
    for title in ["First", "Second"] {
        a.ok(&["new", title, "--label", "Low,App"]);
    }
    let b = w.joins(&a, "bob", "codex");
    read(&b, &["show", "1", "2"], "labels");
    a.ok(&["set", "1", "2", "--label", "High,Core"]);
    let cmd = ["set", "1", "2", "--label", "Medium,UI"];
    let (code, reason) = b.run(&cmd);
    assert_eq!(code, 1);
    for id in ["PAY-1", "PAY-2"] {
        assert!(reason.lines().any(|line| [id, "High", "Core", "Risk", "Layer"].iter().all(|word| line.contains(word))), "{reason}");
    }
    assert_eq!(read(&a, &["show", "1", "2"], "labels"), json!([{"labels":["Core","High"]},{"labels":["Core","High"]}]));
    let saved = b.ok(&cmd);
    assert!(saved.matches("Medium, UI").count() == 2 && saved.len() + reason.len() <= 200, "{reason}{saved}");
}

/// Most work is accepted by agents here, and what has this label is not, whatever way they take.
#[test]
fn lg_08_only_a_person_accepts_what_a_label_leaves_to_them() {
    let (_w, d) = World::new("sqlite");
    let anna = d.at(d.folder.clone(), d.home.clone()).person();
    d.ok(&["label", "gate", "ui"]);
    d.fails(1, &["label", "gate", "--accepted-by", "person"], &["only a person decides"]);
    assert_eq!(anna.ok(&["label", "gate", "--accepted-by", "person"]), "gate (accepted by a person)\n");
    for (title, label) in [("Measure", "gate"), ("Draw", "ui"), ("Part", "gate"), ("Other part", "ui")] {
        d.ok(&["new", title, "--state", "todo", "--label", label]);
    }
    d.ok(&["next", "2"]);
    d.ok(&["finish", "2", "Drawn"]);
    d.ok(&["set", "2", "--state", "done"]);
    let why = "only a person accepts PAY-1, because of its label gate";
    d.fails(1, &["set", "1", "--state", "done"], &[why, "Review"]);
    // Where finished work goes on without a review, this one waits for its person.
    anna.ok(&["finish-state", "merging"]);
    d.ok(&["next", "1"]);
    assert!(d.ok(&["finish", "1", "Measured"]).starts_with("PAY-1 Review\n"));
    d.fails(1, &["set", "1", "--state", "merging"], &[why]);
    d.fails(1, &["set", "1", "--not-label", "gate"], &["only a person takes the label gate from PAY-1"]);
    d.fails(1, &["set", "1", "--labels", "ui"], &["only a person takes the label gate from PAY-1"]);
    fs::write(d.folder.join("edits.json"), r#"{"request":"accept","edits":[{"id":1,"state":"done"}]}"#).unwrap();
    d.fails(1, &["set-many", "edits.json"], &[why]);
    // A batch is accepted with its parts.
    d.ok(&["batch", "Both", "3", "4", "--state", "todo"]);
    d.ok(&["next", "5"]);
    assert!(d.ok(&["finish", "3", "4", "5", "Both parts"]).contains("PAY-5 Review"));
    d.fails(1, &["set", "5", "--state", "done"], &["only a person accepts PAY-5"]);
    anna.ok(&["set", "5", "1", "--state", "done"]);
    assert_eq!(read(&d, &["ls", "--all"], "state").as_array().unwrap().iter().filter(|one| one["state"] == "Done").count(), 5);
    // What a person has moved on can be completed by an agent.
    d.ok(&["new", "Merge it", "--state", "todo", "--label", "gate"]);
    anna.ok(&["set", "6", "--state", "merging"]);
    d.ok(&["set", "6", "--state", "done"]);
    assert!(d.ok(&["label", "--json"]).contains(r#""gate":{"accepted_by":"person"}"#));
    anna.ok(&["label", "gate", "--accepted-by", "anyone"]);
    d.ok(&["new", "Free", "--state", "todo", "--label", "gate"]);
    d.ok(&["set", "7", "--state", "done"]);
}
