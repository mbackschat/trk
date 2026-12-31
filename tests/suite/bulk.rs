//! Independent issues submitted as one plan. BC-01 through BC-07 and the CLI reply budgets.
use crate::cli::{Desk, World};
use crate::kit::git;
use serde_json::{Value, json};
use std::fs;

fn write(desk: &Desk, content: &Value) {
    fs::write(desk.folder.join("plan.json"), content.to_string()).unwrap();
}

const CMD: &[&str] = &["create-many", "plan.json"];

fn plan() -> Value {
    json!({"request":"refund-1","issues":[
        {"ref":"cli","title":"Print","criteria":["USD","EUR"],"blocked_by":["@api"],"parent":"@p","labels":["cli"],"description":"Show receipts"},
        {"ref":"api","title":"Return","parent":"@p","state":"todo","related":["PAY-1"]},
        {"ref":"p","title":"Refund","priority":"high","milestone":"M1","assignee":"anna"},
        {"ref":"other","title":"Separate","blocked_by":["1"],"priority":"none"}
    ]})
}

fn fixture(desk: &Desk) {
    desk.ok(&["new", "Gate", "--state", "todo"]);
    desk.ok(&["label", "cli", "database"]);
    desk.ok(&["milestone", "Tax"]);
}

fn all(desk: &Desk) -> Value {
    serde_json::from_str(&desk.ok(&[
        "ls",
        "--fresh",
        "--all",
        "--json",
        "name,id,priority,milestone,labels,assignee,criteria,parent,blocked_by,related,state,description",
    ]))
    .unwrap()
}

#[test]
fn bc_01_bu_21_selected_fields_match_the_first_stored_revision_without_a_lookup() {
    let (_w, anna) = World::new("sqlite");
    let file = json!({"request":"defaults","issues":[
        {"ref":"api","title":"API","parent":"@p","related":["@p"]},
        {"ref":"p","title":"Project","priority":2}
    ]});
    write(&anna, &file);
    let fields = "name,priority,parent,related,state,created,updated,history";
    let out = anna.ok(&["create-many", "plan.json", "--json", fields]);
    assert!(out.len() < 660, "{out}");
    let result: Value = serde_json::from_str(&out).unwrap();
    let mut stored: Value = serde_json::from_str(&anna.ok(&["show", "1", "2", "--fresh", "--json", fields])).unwrap();
    stored[0]["ref"] = json!("api");
    stored[1]["ref"] = json!("p");
    assert_eq!(result["issues"], stored);
}

#[test]
fn bc_02_bu_21_corrections_name_each_bad_choice_and_list_the_available_values_once() {
    let (_w, anna) = World::new("sqlite");
    fixture(&anna);
    let file = json!({"request":"options","issues":[
        {"ref":"api","title":"API","labels":["xx-api"],"state":"started-z","assignee":"mira","milestone":"none-z"},
        {"ref":"web","title":"Web","labels":["xx-web"],"state":"bad-state","assignee":"teo","milestone":"none-y"}
    ]});
    write(&anna, &file);
    let (code, reply) = anna.run(CMD);
    assert_eq!(code, 1);
    for term in ["xx-api", "xx-web", "started-z", "bad-state", "mira", "teo", "none-z", "none-y", "database", "In Progress", "anna", "Tax"] {
        assert_eq!(reply.matches(term).count(), 1, "{term}: {reply}");
    }
    assert!(reply.len() <= 630, "{reply}");
    assert_eq!(all(&anna).as_array().unwrap().len(), 1);
}

#[test]
fn bc_01_bc_04_bc_05_bu_21_preview_and_commit_a_complete_plan_in_input_order() {
    for kind in ["git", "sqlite", "server"] {
        let (world, anna) = World::new(kind);
        fixture(&anna);
        write(&anna, &plan());
        let count =
            || if kind == "git" { git(&world.root.0.join("remote.git"), &["rev-list", "--count", "refs/heads/trk"]).parse::<usize>().unwrap() } else { 0 };
        let start = count();
        let reply = anna.ok(&["create-many", "plan.json", "--check"]);
        assert!(reply.contains("4") && reply.len() <= 96 && !reply.contains("PAY-2"), "{reply}");
        assert_eq!(all(&anna).as_array().unwrap().len(), 1);
        assert_eq!(count(), start);
        let report = anna.ok(CMD);
        assert_eq!(report.trim(), "PAY-2 Backlog cli\nPAY-3 Todo api\nPAY-4 Backlog p\nPAY-5 Backlog other");
        assert!(report.len() <= 96);
        assert_eq!(count(), start + usize::from(kind == "git"));
        let rows: Value = serde_json::from_str(&anna.ok(&[
            "show",
            "1",
            "2",
            "3",
            "4",
            "5",
            "--json",
            "number,parent,priority,milestone,criteria,labels,blocked_by,related,assignee,description",
        ]))
        .unwrap();
        assert_eq!(rows[0]["related"], json!([3]));
        assert_eq!(rows[1]["description"], "Show receipts");
        assert_eq!(rows[1]["blocked_by"], json!([3]));
        assert_eq!(rows[1]["labels"], json!(["cli"]));
        assert_eq!(rows[1]["criteria"][1]["text"], "EUR");
        for i in [1, 2] {
            assert_eq!(rows[i]["parent"], 4);
            assert_eq!(rows[i]["milestone"], "M1");
            assert_eq!(rows[i]["priority"], 2);
        }
        assert_eq!(rows[3]["assignee"], "anna");
        assert_eq!(rows[4]["blocked_by"], json!([1]));
        assert_eq!(rows[4]["priority"], 0);
        let projected: Value = serde_json::from_str(&anna.ok(&["create-many", "plan.json", "--json", "number,priority"])).unwrap();
        // Naming the ref, which is always there, changes nothing.
        assert_eq!(serde_json::from_str::<Value>(&anna.ok(&["create-many", "plan.json", "--json", "ref,number,priority"])).unwrap(), projected);
        assert_eq!(projected["replayed"], true);
        assert_eq!(projected["issues"][0], json!({"ref":"cli","number":2,"priority":2}));
        assert_eq!(count(), start + usize::from(kind == "git"));
    }
}

#[test]
fn bc_01_forward_references_need_not_form_a_creation_order() {
    let (_w, desk) = World::new("sqlite");
    let file = json!({"request":"overlap","issues":[
        {"ref":"p","title":"Parent","blocked_by":["@x"],"priority":"urgent"},
        {"ref":"x","title":"Review","blocked_by":["@c"]},
        {"ref":"c","title":"Child","parent":"@p"},
        {"ref":"g","title":"Part","parent":"@c","priority":"none"}
    ]});
    write(&desk, &file);
    let output = desk.sh("trk create-many - --json number,priority < plan.json");
    assert!(output.status.success(), "{output:?}");
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["replayed"], false);
    assert_eq!(response["issues"][2]["priority"], 1);
    assert_eq!(response["issues"][3]["priority"], 0);
    assert!(desk.ok(&["doctor"]).starts_with("no problems"));
}

#[test]
fn bc_02_bc_05_bu_21_validate_independent_errors_and_retry_the_same_unused_request() {
    let (_w, desk) = World::new("sqlite");
    fixture(&desk);
    let initial = all(&desk);
    let mut invalid = plan();
    invalid["issues"][0]["labels"] = json!(["bad-label"]);
    invalid["issues"][1]["labels"] = json!(["bad-label"]);
    invalid["issues"][1]["related"] = json!(["@unknown"]);
    invalid["issues"][2]["title"] = json!("   ");
    invalid["issues"][3]["blocked_by"] = json!([2]);
    invalid["issues"][3]["priority"] = json!("burning");
    write(&desk, &invalid);
    let (code, refusal) = desk.run(CMD);
    assert_eq!(code, 1, "{refusal}");
    for word in ["cli", "api", "bad-label", "database", "@unknown", "PAY-2", "priority", "title"] {
        assert!(refusal.contains(word), "missing {word} in {refusal}");
    }
    assert_eq!(refusal.matches("bad-label").count(), 1, "{refusal}");
    assert!(!refusal.contains("Show receipts"));
    assert_eq!(all(&desk), initial);
    write(&desk, &plan());
    let corrected = desk.ok(CMD);
    assert!(corrected.starts_with("PAY-2 ") && refusal.len() + corrected.len() <= 640, "{refusal}{corrected}");
    assert_eq!(all(&desk).as_array().unwrap().len(), 5);
}

#[test]
fn bc_02_limits_syntax_duplicates_loops_and_fields_fail_before_allocation() {
    let (_w, desk) = World::new("sqlite");
    for (file, reason) in [
        (r#"{"request":"t","issues":[}"#, "line"),
        (r#"{"request":"t","request":"x","issues":[]}"#, "duplicate"),
        (r#"{"request":"t","issues":[{"ref":"a","ref":"b","title":"A"}]}"#, "duplicate"),
        (r#"{"request":"  ","issues":[{"ref":"a","title":"x"}]}"#, "request"),
        (r#"{"request":"t","issues":[]}"#, "50"),
        (r#"{"request":"t","issues":[{"ref":"a","title":"foo","bad":null}]}"#, "bad"),
        (r#"{"request":"t","issues":[{"ref":"a","title":"A"},{"ref":"a","title":"B"}]}"#, "a"),
        (r#"{"request":"t","issues":[{"ref":"a","title":"A","blocked_by":["@b"]},{"ref":"b","title":"B","blocked_by":["@a"]}]}"#, "→"),
        (r#"{"request":"t","issues":[{"ref":"a","title":"A","parent":"@b"},{"ref":"b","title":"B","parent":"@a"}]}"#, "→"),
        (r#"{"request":"t","issues":[{"ref":"a","title":"A","criteria":["Check"," Check "]}]}"#, "criterion"),
    ] {
        fs::write(desk.folder.join("plan.json"), file).unwrap();
        let (code, text) = desk.run(CMD);
        assert!(code != 0 && text.contains(reason), "{file} {code} {text}");
    }
    let rows = (1..=51).map(|i| json!({"ref":format!("n{i}"),"title":format!("Task {i}")})).collect::<Vec<_>>();
    write(&desk, &json!({"request":"size","issues":rows}));
    desk.fails(1, CMD, &["50"]);
    let mut bad = rows[..14].to_vec();
    for (i, row) in bad.iter_mut().enumerate() {
        row["blocked_by"] = json!([format!("@unknown{i}")]);
    }
    write(&desk, &json!({"request":"size","issues":bad}));
    let (_, msg) = desk.run(CMD);
    assert!(msg.contains("unknown13") && !msg.contains("--all-errors"), "{msg}");
    desk.fails(1, &["create-many", "plan.json", "--all-errors"], &["unknown13", "unknown0"]);
    write(&desk, &json!({"request":"size","issues":&rows[..50]}));
    let (code, why) = desk.run(&["create-many", "plan.json", "--json", "bad"]);
    assert!(code != 0 && why.contains("bad"), "{why}");
    let out = desk.ok(CMD);
    assert!(out.starts_with("PAY-1 ") && out.lines().count() == 50 && out.len() <= 1200, "{out}");
    assert!(desk.ok(&["new", "After"]).starts_with("PAY-51 "));
}

#[test]
fn bc_03_bc_04_bc_07_a_lost_reply_cannot_repeat_the_plan_or_acknowledge_intervening_edits() {
    for kind in ["sqlite", "server"] {
        let (world, anna) = World::new(kind);
        fixture(&anna);
        let ben = world.joins(&anna, "ben", "");
        let mut file = plan();
        write(&anna, &file);
        crate::retry::unread(&anna, CMD);
        ben.ok(&["show", "2", "--fresh"]);
        ben.ok(&["set", "2", "--state", "todo", "--description", "Changed", "--criteria", "EUR\nUSD"]);
        ben.ok(&["compact"]);
        fs::write(anna.folder.join("plan.json"), serde_json::to_string_pretty(&file).unwrap()).unwrap();
        let reply = anna.ok(CMD);
        assert!(reply.contains("already created") && reply.contains("PAY-2 Todo cli") && reply.lines().count() == 5, "{reply}");
        anna.fails(1, &["set", "2", "--description", "Replace"], &["Changed"]);
        anna.fails(1, &["set", "2", "--met", "1"], &["order", "EUR"]);
        let identity = all(&anna);
        assert_eq!(identity.as_array().unwrap().len(), 5);
        write(&ben, &file);
        assert!(ben.ok(CMD).contains("already created"));
        file["issues"][0]["ref"] = json!("renamed");
        write(&anna, &file);
        let (_, reply) = anna.run(CMD);
        assert!(reply.contains("refund-1") && reply.contains("PAY-2") && reply.contains("cli") && !reply.contains("Show receipts"), "{reply}");
        file["issues"].as_array_mut().unwrap().truncate(1);
        write(&anna, &file);
        anna.fails(1, CMD, &["refund-1", "PAY-5"]);
        assert_eq!(all(&anna), identity);
        let mut second = plan();
        second["request"] = json!("refund-2");
        write(&anna, &second);
        assert!(anna.ok(CMD).starts_with("PAY-6 "));
        anna.ok(&["set", "6", "--description", "Direct correction", "--met", "1"]);
    }
}

#[test]
fn bc_03_present_or_lost_entries_never_create_a_second_mapping() {
    for damage in ["delete", "erase", "duplicate", "none"] {
        let (world, anna) = World::new("sqlite");
        fixture(&anna);
        let file = plan();
        write(&anna, &file);
        anna.ok(CMD);
        let corrupt = |n: &str, changes: fn(&mut Value)| {
            crate::repair::tamper(&world, n, |text| {
                let mut value: Value = serde_json::from_str(&text).unwrap();
                changes(&mut value);
                Some(value.to_string())
            });
        };
        match damage {
            "delete" => {
                crate::repair::tamper(&world, "issues/2", |_| None);
                crate::repair::tamper(&world, "issues/3", |_| None);
                let mut shorter = file;
                shorter["issues"].as_array_mut().unwrap().truncate(2);
                write(&anna, &shorter);
            }
            "erase" => corrupt("issues/2", |v| {
                v.as_object_mut().unwrap().remove("creation_plan");
            }),
            "duplicate" => {
                let id: Value = serde_json::from_str(&anna.ok(&["show", "2", "--json", "id"])).unwrap();
                crate::repair::tamper(&world, "issues/1", |text| {
                    let mut value: Value = serde_json::from_str(&text).unwrap();
                    value["id"] = id["id"].clone();
                    Some(value.to_string())
                });
            }
            _ => {
                for path in ["issues/2", "issues/3", "issues/4", "issues/5"] {
                    crate::repair::tamper(&world, path, |_| None);
                }
            }
        }
        let (code, why) = anna.run(CMD);
        assert!(code == 1 && why.contains("doctor"), "{damage} {why}");
        assert!(anna.ok(&["new", "Unrelated"]).starts_with("PAY-6 "));
    }
}

#[test]
fn bc_03_bc_04_two_simultaneous_submitters_share_one_mapping() {
    let (world, anna) = World::new("server");
    fixture(&anna);
    let ben = world.joins(&anna, "ben", "");
    for desk in [&anna, &ben] {
        write(desk, &plan());
    }
    let first = anna.command(CMD).spawn().unwrap();
    let second = ben.command(CMD).spawn().unwrap();
    let replies = [first, second].map(|child| {
        let o = child.wait_with_output().unwrap();
        assert!(o.status.success(), "{o:?}");
        String::from_utf8(o.stdout).unwrap()
    });
    assert!(replies.iter().all(|s| s.contains("PAY-2 Backlog cli")));
    assert_eq!(replies.iter().filter(|s| s.contains("already created")).count(), 1);
    assert_eq!(all(&anna).as_array().unwrap().len(), 5);
}

#[test]
fn bc_05_bu_21_compare_equivalent_commands_including_one_shell_and_repair() {
    const PREFIX: &str = r#"p=$(trk new Refunds --priority high) || exit 1
echo "$p"
p=${p%% *}
a=$(trk new API --parent "$p") || exit 1
echo "$a"
a=${a%% *}
"#;
    const LEAVES: &str = r#"r=0
trk new CLI --parent "$p" --blocked-by "$a" --label cli || r=1
trk new Docs --relates PAY-1 || r=1
exit "$r""#;
    let clean = json!({"request":"refund-1","issues":[{"ref":"p","title":"Refunds","priority":"high"},{"ref":"a","title":"API","parent":"@p"},{"ref":"c","title":"CLI","parent":"@p","blocked_by":["@a"],"labels":["cli"]},{"ref":"d","title":"Docs","related":[1]}]});
    let mut broken = clean.clone();
    broken["issues"][2]["labels"] = json!(["clii"]);
    broken["issues"][3]["related"] = json!([99999]);
    let command = |file: &Value| format!("trk create-many - <<'PLAN'\n{file}\nPLAN");
    let outcome = |desk: &Desk| -> Value {
        serde_json::from_str(&desk.ok(&["show", "1", "2", "3", "4", "5", "--json", "name,title,priority,state,labels,blocked_by,parent,related"])).unwrap()
    };
    let mut expected = None;
    for repair in [false, true] {
        for together in [false, true] {
            let (_world, desk) = World::new("sqlite");
            fixture(&desk);
            let mut calls = 0;
            let mut invocations = 0;
            let mut bytes = 0;
            let mut output = 0;
            let mut step = |script: String, ok: bool| {
                let result = desk.sh(&script);
                let text = String::from_utf8(result.stdout).unwrap();
                assert_eq!(result.status.success(), ok, "{script} {text}");
                calls += 1;
                invocations += script.matches("trk ").count();
                bytes += script.len();
                output += text.len();
                text
            };
            let mut fixed = if together { command(&clean) } else { format!("{PREFIX}{LEAVES}") };
            if repair {
                let rejected = if together { command(&broken) } else { fixed.replace("--label cli", "--label clii").replace("PAY-1", "99999") };
                let why = step(rejected, false);
                assert!(why.contains("clii") && why.contains("99999"), "{why}");
                assert_eq!(all(&desk).as_array().unwrap().len(), if together { 1 } else { 3 });
                if !together {
                    assert!(why.contains("PAY-2") && why.contains("PAY-3"), "{why}");
                    fixed = format!("p=PAY-2\na=PAY-3\n{LEAVES}");
                }
            }
            let reply = step(fixed, true);
            assert!(reply.contains("PAY-4") && reply.contains("PAY-5"));
            let observed = outcome(&desk);
            assert_eq!(expected.get_or_insert_with(|| observed.clone()), &observed);
            assert_eq!(calls, if repair { 2 } else { 1 });
            assert_eq!(
                invocations,
                if together {
                    calls
                } else if repair {
                    6
                } else {
                    4
                }
            );
            if together {
                assert!(bytes <= 288 * calls && output <= if repair { 300 } else { 80 }, "{calls} attempts, {bytes} command bytes, {output} reply bytes");
            }
        }
    }
}

#[test]
fn bc_02_bc_04_preview_and_rejection_leave_unrelated_waiting_notes_private() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    fixture(&anna);
    anna.ok(&["next"]);
    anna.ok(&["note", "1", "Waiting"]);
    let mut draft = plan();
    write(&anna, &draft);
    anna.ok(&["create-many", "plan.json", "--check"]);
    draft["issues"][0]["labels"] = json!(["mistake"]);
    write(&anna, &draft);
    anna.fails(1, CMD, &["mistake"]);
    let shared = || ben.ok(&["show", "1", "--notes", "--fresh"]);
    assert!(!shared().contains("Waiting"));
    anna.ok(&["finish", "1", "Confirmed"]);
    assert!(shared().contains("Waiting"));
}

#[test]
fn bc_03_bc_07_a_move_preserves_the_request_and_only_delivered_fields_refresh_evidence() {
    let (_w, anna) = World::new("sqlite");
    let file = plan();
    fixture(&anna);
    write(&anna, &file);
    anna.ok(CMD);
    anna.ok(&["move", "main", "other", "--backend", "sqlite", "--path", "next.db"]);
    let other = |words: &[&str]| {
        let out = anna.command(words).env("TRK_SESSION", "editor").output().unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    other(&["show", "2"]);
    other(&["set", "2", "--description", "new", "--criteria", "different"]);
    assert!(anna.ok(CMD).contains("already created"));
    anna.fails(1, &["set", "2", "--met", "1"], &["different"]);
    let selected = anna.ok(&["create-many", "plan.json", "--json", "number,description"]);
    assert!(selected.contains("\"description\":\"new\""));
    anna.ok(&["set", "2", "--description", "revised"]);
    assert_eq!(all(&anna).as_array().unwrap().len(), 5);
}

#[test]
fn bc_02_bc_03_identity_and_input_diagnostics_are_independent_of_descriptions() {
    let (world, anna) = World::new("sqlite");
    let mut file = json!({"request":"single","issues":[{"ref":"a","title":"One","description":"Private details"}]});
    for (key, bad) in [("criteria", json!(false)), ("state", Value::Null), ("labels", json!([false])), ("parent", json!(-1)), ("blocked_by", json!(1))] {
        let mut wrong = file.clone();
        wrong["issues"][0][key] = bad;
        write(&anna, &wrong);
        let (status, reply) = anna.run(CMD);
        assert!(status == 1 && reply.contains(key) && !reply.contains("Private details"), "{key}: {reply}");
    }
    write(&anna, &file);
    assert_eq!(anna.ok(CMD).trim(), "PAY-1 Backlog a");
    file["issues"][0]["description"] = json!("Edited");
    write(&anna, &file);
    anna.fails(1, CMD, &["single", "PAY-1"]);
    crate::repair::tamper(&world, "issues/1", |raw| {
        let mut record: Value = serde_json::from_str(&raw).unwrap();
        record["id"] = json!(uuid::Uuid::new_v4().to_string());
        Some(record.to_string())
    });
    anna.fails(1, CMD, &["doctor"]);
}

#[test]
fn bc_01_bc_03_contention_reallocates_the_whole_plan_without_crossing_references() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    for (desk, key) in [(&anna, "a"), (&ben, "b")] {
        write(desk, &json!({"request":key,"issues":[{"ref":"c","title":format!("{key} child"),"parent":"@p"},{"ref":"p","title":key}]}));
        desk.ok(&["create-many", "plan.json", "--check"]);
    }
    let first = anna.command(CMD).spawn().unwrap();
    let second = ben.command(CMD).spawn().unwrap();
    for child in [first, second] {
        let reply = child.wait_with_output().unwrap();
        assert!(reply.status.success(), "{reply:?}");
    }
    let rows: Value = serde_json::from_str(&anna.ok(&["show", "1", "2", "3", "4", "--fresh", "--json", "title,parent,number"])).unwrap();
    for i in [0, 2] {
        assert_eq!(rows[i]["parent"], rows[i + 1]["number"]);
        assert_eq!(rows[i]["title"], format!("{} child", rows[i + 1]["title"].as_str().unwrap()));
    }
    assert_ne!(rows[1]["title"], rows[3]["title"]);
}

#[test]
fn tr_10_rp_15_bc_03_bu_20_bulk_submission_accepts_real_gaps_and_keeps_allocations_after_compaction() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = World::new(kind);
        let input = json!({"issues":[{"number":100001,"title":"Imported","state":"todo"}]});
        fs::write(desk.folder.join("input.json"), input.to_string()).unwrap();
        desk.ok(&["import", "input.json"]);
        desk.ok(&["compact"]);
        write(&desk, &json!({"request":"after","issues":[{"ref":"a","title":"A","related":[100001]},{"ref":"b","title":"B","blocked_by":["@a"]}]}));
        let reply = desk.ok(CMD);
        assert_eq!(reply, "PAY-100002 Backlog a\nPAY-100003 Backlog b\n");
        assert!(reply.len() <= 64);
        desk.ok(&["compact"]);
        assert_eq!(desk.ok(CMD), format!("already created\n{reply}"));
        let rows: Value = serde_json::from_str(&desk.ok(&["show", "100001", "100003", "--fresh", "--json", "related,blocked_by"])).unwrap();
        assert_eq!(rows[0]["related"], json!([100002]));
        assert_eq!(rows[1]["blocked_by"], json!([100002]));
    }
}

#[test]
fn bc_08_tr_14_bu_32_request_and_record_fields_need_names_before_any_publication() {
    let (_world, desk) = World::new("sqlite");
    let start = all(&desk);
    let mut replies = Vec::new();
    for (command, doc) in [
        ("create-many", json!(["id",[{"ref":"a","title":"Hidden"}]])),
        ("create-many", json!({"request":"id","issues":[["a","Hidden"]]})),
        ("import", json!([[],[{"number":7,"title":"Hidden","state":"todo"}]])),
        ("import", json!({"issues":[[8,"Hidden","",[],"todo"]]})),
    ] {
        write(&desk, &doc);
        replies.push(desk.run(&[command, "plan.json"]));
    }
    for (code, reply) in &replies {
        assert!(*code == 1 && reply.contains("object") && reply.contains("line") && reply.len() <= 160 && !reply.contains("Hidden"), "{replies:?}");
    }
    assert_eq!(all(&desk), start);
    write(&desk, &json!({"request":"id","issues":[{"ref":"a","title":"Confirmed"}]}));
    assert_eq!(desk.ok(CMD), "PAY-1 Backlog a\n");
    write(&desk, &json!({"issues":[{"number":7,"title":"Imported","state":"todo"}]}));
    assert_eq!(desk.ok(&["import", "plan.json"]), "1 issue and 0 milestones imported\n");
    write(&desk, &json!({"milestones":[{"number":1,"title":"First"}]}));
    assert_eq!(desk.ok(&["import", "plan.json", "--check"]), "0 issues and 1 milestone can be imported\n");
    assert_eq!(desk.ok(&["import", "plan.json"]), "0 issues and 1 milestone imported\n");
    let retry = desk.ok(&["import", "plan.json"]);
    assert!(retry.contains("0 issues and 1 milestone were here") && retry.len() <= 160, "{retry}");
    assert_eq!(all(&desk).as_array().unwrap().len(), 2);
}

#[test]
fn bc_02_bc_05_bc_09_bu_33_correct_independent_fields_and_local_loops_in_one_retry() {
    let (_world, desk) = World::new("sqlite");
    let cmd = ["create-many", "plan.json", "--all-errors"];
    desk.ok(&["label", "cli"]);
    for (i, key) in ["blocked_by", "parent"].into_iter().enumerate() {
        let before = all(&desk);
        let mut rows = json!({"request":key,"issues":[
            {"ref":"print","title":"Print","labels":["clii"]},
            {"ref":"link","title":"Link","related":[99999],"description":"Private"},
            {"ref":"api","title":"API"},
            {"ref":"test","title":"Test"}
        ]});
        let edge = |other: &str| if key == "parent" { json!(other) } else { json!([other]) };
        rows["issues"][2][key] = edge("@test");
        rows["issues"][3][key] = edge("@api");
        write(&desk, &rows);
        let (code, why) = desk.run(&cmd);
        assert!(
            code == 1
                && why.lines().any(|l| l.contains("print") && l.contains("clii"))
                && why.lines().any(|l| l.contains("link") && l.contains("99999"))
                && why.lines().any(|l| l.contains("api") && l.contains("test") && l.matches('→').count() == 2)
                && !why.contains("Private"),
            "{why}"
        );
        assert_eq!(all(&desk), before);
        rows["issues"][0]["labels"] = json!(["cli"]);
        rows["issues"][1]["related"] = json!(["@print"]);
        rows["issues"][3].as_object_mut().unwrap().remove(key);
        write(&desk, &rows);
        let accepted = desk.ok(&cmd);
        assert_eq!(accepted.lines().count(), 4);
        assert!(accepted.starts_with(&format!("PAY-{} ", 1 + 4 * i)) && why.len() + accepted.len() <= 360, "{why} {accepted}");
        assert_eq!(all(&desk).as_array().unwrap().len(), 4 * (i + 1));
    }
}

#[test]
fn bc_09_no_speculative_loop_from_a_duplicate_ref_or_closed_dependency() {
    let (_world, desk) = World::new("sqlite");
    for second in [json!({"ref":"a","title":"Other","blocked_by":["@a"]}), json!({"ref":"b","state":"done","title":"Other","blocked_by":["@a"]})] {
        let first = if second["ref"] == "b" { "@b" } else { "@a" };
        write(&desk, &json!({"request":"aliases","issues":[{"ref":"a","title":"A","blocked_by":[first]},second,{"ref":"x","title":"X","labels":["bad"]}]}));
        let (code, reason) = desk.run(&["create-many", "plan.json", "--all-errors"]);
        assert!(code == 1 && reason.contains("bad") && !reason.contains('→'), "{reason}");
    }
    assert_eq!(all(&desk), json!([]));
}

#[test]
fn bc_02_bu_33_first_attempt_without_a_key_keeps_independent_diagnoses() {
    let (_w, desk) = World::new("sqlite");
    let mut plan = json!({"issues":[{"ref":"a","title":"Tax","labels":["unknown"]},{"ref":"b","title":"Print","parent":"@missing"}]});
    write(&desk, &plan);
    let response = desk.command(CMD).output().unwrap();
    let error = String::from_utf8(response.stdout).unwrap();
    assert_eq!(response.status.code(), Some(1), "{error}");
    assert_eq!(error.as_bytes(), response.stderr);
    assert!(
        error.contains(r#"{"request":"key","issues":[{"ref":"a","title":"Task"}]}"#)
            && error.contains("a: unknown label")
            && error.contains("@missing")
            && error.len() <= 340,
        "{error}"
    );
    assert_eq!(all(&desk), json!([]));
    plan["request"] = json!("first");
    plan["issues"][0].as_object_mut().unwrap().remove("labels");
    plan["issues"][1]["parent"] = json!("@a");
    write(&desk, &plan);
    let receipt = desk.ok(CMD);
    assert_eq!(receipt, "PAY-1 Backlog a\nPAY-2 Backlog b\n");
    assert!(desk.ok(CMD).starts_with("already created\n"));
    assert_eq!(all(&desk).as_array().unwrap().len(), 2);
}

#[test]
fn bc_02_bu_33_a_large_cause_preserves_the_full_diagnosis_on_request() {
    let (_w, desk) = World::new("sqlite");
    let huge = "Ж€".repeat(680);
    write(
        &desk,
        &json!({"request":"large-errors","issues":[
        {"ref":"a","title":"Tax","blocked_by":["@unrelated"]},
        {"ref":"b","title":"Print","blocked_by":[format!("@{huge}")]},
        {"ref":"c","title":"File","parent":"@missing"}]}),
    );
    let out = desk.command(CMD).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let short = String::from_utf8(out.stdout).unwrap();
    assert!(short.len() <= 2048 && short.contains("@unrelated") && short.contains("--all-errors") && short.contains("2 more"), "{short}");
    desk.fails(1, &["create-many", "plan.json", "--all-errors"], &[&huge, "@missing", "@unrelated"]);
    assert_eq!(all(&desk), json!([]));
}

#[test]
fn bc_09_bu_33_large_plans_can_request_every_cause_on_the_first_call() {
    let (_world, desk) = World::new("sqlite");
    let help = desk.ok(&["create-many", "--help"]);
    assert!(help.contains("--all-errors") && help.contains("large"), "{help}");
    let cmd = ["create-many", "plan.json"];
    let mut rows: Vec<_> = (0..14).map(|i| json!({"ref":format!("n{i}"),"title":"Task","blocked_by":[format!("@unknown{i}")]})).collect();
    write(&desk, &json!({"request":"large","issues":rows}));
    let (code, reply) = desk.run(&cmd);
    assert_eq!(code, 1);
    for (i, row) in rows.iter_mut().enumerate() {
        assert!(reply.lines().any(|line| line.contains(&format!("n{i}:")) && line.contains(&format!("@unknown{i}\""))), "{reply}");
        row.as_object_mut().unwrap().remove("blocked_by");
    }
    assert_eq!(all(&desk), json!([]));
    write(&desk, &json!({"request":"large","issues":rows}));
    let done = desk.ok(&cmd);
    assert!(done.lines().count() == 14 && done.starts_with("PAY-1 ") && done.len() + reply.len() <= 1540, "{reply} {done}");
    assert_eq!(all(&desk).as_array().unwrap().len(), 14);
}

#[test]
fn bc_09_distinct_loops_are_reported_together_without_guessing_an_invalid_state() {
    let (_world, desk) = World::new("sqlite");
    let mut rows = json!({"request":"cycles","issues":[
        {"ref":"p","title":"P","parent":"@q"},
        {"ref":"q","title":"Q","parent":"@p"},
        {"ref":"a","title":"A","blocked_by":["@b"]},
        {"ref":"b","title":"B","blocked_by":["@a"]}
    ]});
    let cmd = ["create-many", "plan.json", "--all-errors"];
    write(&desk, &rows);
    desk.fails(1, &cmd, &["p → q → p", "a → b → a"]);
    rows["issues"][3]["state"] = json!(false);
    write(&desk, &rows);
    let (code, why) = desk.run(&cmd);
    assert!(code == 1 && why.contains("state must be a string") && why.contains("p → q → p") && !why.contains("a → b"), "{why}");
    assert_eq!(all(&desk), json!([]));
}

#[test]
fn bc_09_bu_33_report_waits_through_open_children_with_field_errors() {
    let (_w, d) = World::new("sqlite");
    let cmd = ["create-many", "plan.json", "--all-errors"];
    let mut plan = json!({"request":"mixed","issues":[
        {"ref":"p","title":"Parent"},
        {"ref":"c","title":"Child","parent":"@p","blocked_by":["@x"]},
        {"ref":"x","title":"X","blocked_by":["@p"]},
        {"ref":"z","title":"Z","labels":["typo"]}
    ]});
    write(&d, &plan);
    let (code, why) = d.run(&cmd);
    assert!(
        code == 1
            && why.contains("typo")
            && why.lines().any(|line| line.contains("blocker loop")
                && line.contains("p")
                && line.contains("c")
                && line.contains("x")
                && line.matches('→').count() == 3),
        "{why}"
    );
    assert_eq!(all(&d), json!([]));
    let mut corrected = plan.clone();
    corrected["issues"][2]["blocked_by"] = json!([]);
    corrected["issues"][3]["labels"] = json!([]);
    write(&d, &corrected);
    let reply = d.ok(&cmd);
    assert!(why.len() + reply.len() <= 360 && reply.starts_with("PAY-1 "), "{why} {reply}");
    plan["request"] = json!("closed");
    plan["issues"][1]["state"] = json!("done");
    write(&d, &plan);
    let (code, why) = d.run(&cmd);
    assert!(code == 1 && why.contains("typo") && !why.contains("loop"), "{why}");
    plan["issues"][1]["state"] = json!("todo");
    plan["issues"][2]["blocked_by"] = json!([]);
    plan["issues"][0]["blocked_by"] = json!(["@x"]);
    write(&d, &plan);
    let (code, why) = d.run(&cmd);
    assert!(code == 1 && why.contains("typo") && !why.contains("loop"), "{why}");
}

#[test]
fn bc_09_bu_33_overlapping_loops_show_every_independent_blocker() {
    let (_w, d) = World::new("sqlite");
    let cmd = ["create-many", "plan.json", "--all-errors"];
    let mut plan = json!({"request":"connected","issues":[
        {"ref":"a","title":"A","blocked_by":["@b"]},
        {"ref":"b","title":"B","blocked_by":["@a","@d"]},
        {"ref":"c","title":"C","blocked_by":["@d"]},
        {"ref":"d","title":"D","blocked_by":["@c","@b"]}
    ]});
    write(&d, &plan);
    let (code, why) = d.run(&cmd);
    assert!(code == 1 && why.contains("a → b → a") && why.contains("c → d → c") && (why.contains("b → d → b") || why.contains("d → b → d")), "{why}");
    assert_eq!(all(&d), json!([]));
    plan["issues"][0]["blocked_by"] = json!([]);
    plan["issues"][1]["blocked_by"] = json!(["@a"]);
    plan["issues"][2]["blocked_by"] = json!([]);
    write(&d, &plan);
    let reply = d.ok(&cmd);
    assert!(why.len() + reply.len() <= 360 && reply.starts_with("PAY-1 "), "{why} {reply}");
}

#[test]
fn bc_10_a_family_is_copied_without_what_happened_to_it() {
    for kind in ["sqlite", "server"] {
        let (_world, desk) = World::new(kind);
        desk.ok(&["label", "new", "api"]);
        desk.ok(&["milestone", "First release"]);
        desk.ok(&["new", "Outside", "--state", "todo"]);
        desk.ok(&["new", "Refunds", "--description", "Show the currency.\n\n- EUR\n- USD", "--priority", "high", "--milestone", "M1"]);
        desk.ok(&[
            "new",
            "Return it",
            "--parent",
            "2",
            "--priority",
            "none",
            "--milestone",
            "none",
            "--label",
            "api",
            "--criterion",
            "EUR",
            "--criterion",
            "USD",
            "--state",
            "todo",
        ]);
        desk.ok(&["new", "Print it", "--parent", "2", "--blocked-by", "3,1", "--relates", "3,1", "--link", "docs/print.md"]);
        desk.ok(&["new", "Given up", "--parent", "2", "--state", "canceled"]);
        desk.ok(&["new", "On paper", "--parent", "4"]);
        desk.ok(&["next", "3"]);
        desk.ok(&["note", "3", "Half done"]);
        desk.ok(&["comment", "3", "Please hurry"]);
        desk.ok(&["set", "3", "--met", "1"]);
        let fields = "number,title,description,criteria,labels,priority,milestone,parent,blocked_by,related,links,comments,assignee,state,progress";
        let read = |ids: &[&str]| -> Value { serde_json::from_str(&desk.ok(&[&["show"], ids, &["--json", fields]].concat())).unwrap() };
        let before = read(&["2", "3", "4", "6", "1", "5"]);

        let plan = desk.ok(&["show", "2", "--as-plan", "--tree"]);
        fs::write(desk.folder.join("copy.json"), &plan).unwrap();
        let made = desk.ok(&["create-many", "copy.json"]);
        let hint = "PAY-9 waits for PAY-8, but its part PAY-10 does not: trk set 10 --blocked-by 8\n";
        assert_eq!(made, format!("PAY-7 Backlog 2\nPAY-8 Backlog 3\nPAY-9 Backlog 4\nPAY-10 Backlog 6\n{hint}"));
        assert!(desk.ok(&["create-many", "copy.json"]).starts_with("already created"), "the saved plan is safe to repeat");
        assert_eq!(read(&["2", "3", "4", "6", "1", "5"]), before);

        let copy = read(&["7", "8", "9", "10"]);
        for (copied, original) in copy.as_array().unwrap().iter().zip(before.as_array().unwrap()) {
            for same in ["title", "description", "labels", "priority", "milestone"] {
                assert_eq!(copied[same], original[same], "{same}");
            }
            assert_eq!((&copied["comments"], &copied["links"], &copied["assignee"]), (&json!([]), &json!([]), &Value::Null));
            assert!(!copied["progress"].to_string().contains("Half done"), "{copied}");
        }
        assert_eq!(copy[1]["criteria"], json!([{"done": false, "text": "EUR"}, {"done": false, "text": "USD"}]));
        assert_eq!((&copy[1]["parent"], &copy[2]["parent"], &copy[3]["parent"]), (&json!(7), &json!(7), &json!(9)));
        assert_eq!((&copy[2]["blocked_by"], &copy[2]["related"]), (&json!([8]), &json!([8])), "nothing leads outside");

        // A single sub-issue stays with its parent.
        fs::write(desk.folder.join("one.json"), desk.ok(&["show", "6", "--as-plan"])).unwrap();
        desk.ok(&["create-many", "one.json"]);
        assert_eq!(read(&["11"])["parent"], json!(4));
        assert_ne!(desk.ok(&["show", "2", "--as-plan", "--tree"]), plan, "a new print is a new request");
        desk.fails(2, &["show", "2", "--tree"], &["--as-plan"]);
        desk.fails(1, &["show", "99", "--as-plan"], &["PAY-99"]);
    }
}
