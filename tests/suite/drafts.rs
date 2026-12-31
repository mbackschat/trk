//! Issues that only their author sees. IDs refer to `docs/specs/drafts.md`.

use crate::cli::{Desk, World};
use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::PathBuf};

const LONG: &str = "The receipt is gone after a restart. ";

fn files(world: &World) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![world.root.0.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.parent().unwrap().ends_with("drafts/new") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn person(kind: &'static str) -> (World, Desk) {
    let (world, anna) = World::new(kind);
    (world, anna.person())
}

#[test]
fn df_01_a_draft_stays_on_this_computer_and_with_its_member() {
    let (world, anna) = person("git");
    let remote = world.root.0.join("remote.git");
    let state = || crate::kit::git(&remote, &["rev-parse", "trk"]);
    let before = state();
    // The remote is not even asked.
    fs::rename(&remote, world.root.0.join("away")).unwrap();
    let saved =
        anna.ok(&["new", "Receipt is lost", "--description", LONG, "--criterion", "It can be printed", "--priority", "high", "--lead", "me", "--draft"]);
    assert_eq!(saved, "D1 saved, only for you on this computer. Publish it with trk draft D1 --publish\n");
    anna.ok(&["draft", "D1", "--criterion", "Twice too", "--title", "Receipt is gone"]);
    let shown = anna.ok(&["draft", "D1"]);
    assert!(shown.contains("title: Receipt is gone") && shown.contains("also lead: anna") && shown.contains("- [ ] Twice too"), "{shown}");
    assert!(anna.ok(&["draft"]).starts_with("D1 2") && anna.ok(&["draft", "--json"]).contains(r#""draft":"D1""#));
    fs::rename(world.root.0.join("away"), &remote).unwrap();
    assert_eq!(state(), before);
    for path in files(&world) {
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600, "{}", path.display());
        assert_eq!(fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    }
    assert_eq!(files(&world).len(), 1);
    // Another member at the same place, as on a shared computer.
    let ben = world.joins(&anna, "ben", "").at(anna.folder.clone(), anna.home.clone());
    assert!(ben.ok(&["draft"]).starts_with("no drafts"));
    ben.fails(1, &["draft", "D1", "--publish"], &["you have no draft D1"]);
    assert!(ben.ok(&["new", "Of ben", "--draft"]).starts_with("D2 "));
    assert!(!anna.ok(&["ls", "--all"]).contains("Receipt") && anna.ok(&["mine"]).contains("1 draft that only you see"));
}

#[test]
fn df_02_publishing_creates_once_and_a_mistake_nothing() {
    let (world, anna) = person("server");
    anna.ok(&["new", "Receipt", "--label", "api", "--draft"]);
    anna.fails(1, &["draft", "D1", "--check"], &["unknown label", "D1 is unchanged"]);
    anna.fails(1, &["draft", "D1", "--publish"], &["unknown label", "D1 is unchanged"]);
    assert!(anna.ok(&["ls", "--all"]).starts_with("no issue"));
    anna.ok(&["label", "api"]);
    let shared = anna.ok(&["draft", "D1", "--json"]);
    assert!(anna.ok(&["draft", "D1", "--check"]).contains("1 valid issues"));
    assert_eq!(anna.ok(&["draft", "D1", "--publish"]), "PAY-1 Backlog D1\n");
    // The reply was lost, and then a colleague has the same file.
    assert_eq!(anna.ok(&["draft", "D1", "--publish"]), "already created\nPAY-1 Backlog D1\n");
    let ben = world.joins(&anna, "ben", "");
    fs::write(ben.folder.join("receipt.json"), shared).unwrap();
    ben.ok(&["draft", "--from", "receipt.json"]);
    assert!(ben.ok(&["draft", "D1", "--publish"]).starts_with("already created\nPAY-1"));
    assert!(anna.ok(&["draft", "--all"]).contains("published as PAY-1") && anna.ok(&["draft"]).starts_with("no drafts"));
    anna.fails(1, &["draft", "D1", "--title", "Other"], &["D1 is published as PAY-1", "--restore"]);
    // Independent copies of one text.
    anna.ok(&["new", "Rotate the keys", "--draft"]);
    for number in ["PAY-2", "PAY-3"] {
        assert_eq!(anna.ok(&["draft", "D2", "--publish", "--keep"]), format!("{number} Backlog D2\n"));
    }
    assert!(anna.ok(&["draft"]).contains("Rotate the keys"));
}

#[test]
fn df_03_a_refused_text_is_corrected_without_sending_it_again() {
    let (world, anna) = World::new("sqlite");
    let text = LONG.repeat(20);
    let create = ["new", "Receipt", "--description", &text, "--label", "api"];
    let (code, said) = anna.run(&create);
    assert!(code == 1 && said.contains("unknown label") && said.contains("The text is kept as D1"), "{said}");
    // The same mistake again does not make a second one.
    anna.run(&create);
    assert_eq!(files(&world).len(), 1);
    anna.ok(&["label", "ui"]);
    let publish = ["draft", "D1", "--label", "ui", "--publish"];
    assert!(publish.join(" ").len() + 4 <= 60);
    anna.ok(&publish);
    let issue: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "description,labels"])).unwrap();
    assert_eq!((issue["description"].as_str().unwrap(), &issue["labels"]), (text.trim_end(), &serde_json::json!(["ui"])));
    // Whoever repeats the whole command instead leaves nothing behind either.
    anna.run(&["new", "Second", "--description", &text, "--label", "api"]);
    assert!(anna.ok(&["draft"]).contains("Second"));
    anna.ok(&["new", "Second", "--description", &text, "--label", "ui"]);
    assert!(anna.ok(&["draft"]).starts_with("no drafts"));
    // A short one is sent again as quickly.
    anna.fails(1, &["new", "Third", "--label", "api"], &["unknown label"]);
    assert!(anna.ok(&["draft"]).starts_with("no drafts"));
}

#[test]
fn df_04_an_interrupted_text_and_a_discarded_draft_come_back() {
    let (_world, anna) = person("sqlite");
    let edit = |id: &[&str], script: &str| {
        let editor = format!("sh -c '{script}' x");
        anna.run(&[&["draft"], id, &["--editor", &editor]].concat())
    };
    let (code, out) = edit(&[], r#"sed -i.bak "s/^title:.*/title: Receipt/" "$1""#);
    assert_eq!((code, out.contains("Receipt")), (0, true), "{out}");
    // The computer stops while the text is open, and the text has a mistake.
    let (code, said) = edit(&["D1"], r#"sed -i.bak "s/^state:.*/status: x/" "$1"; exit 1"#);
    assert!(code == 2 && said.contains("Your text is kept"), "{said}");
    anna.fails(2, &["draft", "D1", "--publish"], &["unknown field \"status\"", "trk draft D1 --edit"]);
    let (code, said) = edit(&["D1"], r#"sed -i.bak "s/^status:.*/priority2/; /^priority2/d" "$1""#);
    assert_eq!(code, 0, "{said}");
    anna.ok(&["draft", "D1", "--discard"]);
    anna.fails(1, &["draft", "D1", "--comment-on", "1"], &["D1 is discarded"]);
    assert!(anna.ok(&["draft", "D1", "--restore"]).contains("Receipt"));
    assert_eq!(anna.ok(&["draft", "D1", "--publish"]), "PAY-1 Backlog D1\n");
    // As a new one, because the first was published.
    anna.ok(&["draft", "D1", "--restore"]);
    assert_eq!(anna.ok(&["draft", "D1", "--publish"]), "PAY-2 Backlog D1\n");
}

#[test]
fn df_05_plans_copies_and_comments() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Tax", "--description", "Print it", "--criterion", "On the receipt", "--state", "todo"]);
    anna.ok(&["new", "Rate", "--parent", "1", "--state", "todo"]);
    anna.ok(&["next", "2"]);
    anna.ok(&["comment", "2", "Seen in Berlin"]);
    let plan = anna.ok(&["show", "1", "--as-plan", "--tree"]);
    fs::write(anna.folder.join("plan.json"), &plan).unwrap();
    assert!(anna.ok(&["draft", "--from", "plan.json"]).contains("Tax (2 issues)"));
    let json = |text: &str| serde_json::from_str::<Value>(text).unwrap();
    assert_eq!(json(&anna.ok(&["draft", "D1", "--json"])), json(&plan));
    anna.fails(2, &["draft", "D1", "--priority", "high"], &["has 2 issues", "--from FILE"]);
    anna.ok(&["draft", "D1", "--publish"]);
    let original = json(&anna.ok(&["show", "3", "--json", "title,criteria"]));
    assert_eq!((original["title"].as_str(), &original["criteria"][0]["done"]), (Some("Tax"), &false.into()));
    let copy = json(&anna.ok(&["show", "4", "--json", "title,state,assignee,comments,runs"]));
    assert_eq!((copy["title"].as_str(), copy["state"].as_str(), &copy["assignee"]), (Some("Rate"), Some("Backlog"), &Value::Null));
    assert_eq!((copy["comments"].as_array().unwrap().len(), copy["runs"].as_array().unwrap().len()), (0, 0));
    anna.ok(&["new", "Also in Vienna", "--description", "With 20 %", "--criterion", "Rounded", "--draft"]);
    anna.ok(&["draft", "D2", "--comment-on", "1"]);
    assert!(json(&anna.ok(&["show", "1", "--json", "comments"])).to_string().contains("Also in Vienna\\n\\nWith 20 %\\n\\n- Rounded"));
    assert!(anna.ok(&["draft", "--all"]).contains("D2 2") && anna.ok(&["draft", "--all"]).contains("a comment on PAY-1"));
    anna.fails(2, &["new", "x", "--blocks", "1", "--draft"], &["makes no other issue wait"]);
}

/// Drafts of Backlog.md are private there only until somebody pushes them.
#[test]
fn df_05_drafts_of_backlog_md_stay_private() {
    let (_world, anna) = World::new("sqlite");
    let folder = anna.folder.join("backlog/drafts");
    fs::create_dir_all(&folder).unwrap();
    let text = "---\nid: DRAFT-2\ntitle: Raise prices\nstatus: Draft\npriority: high\ndependencies:\n  - TASK-1\n---\n\n## Description\n\nTell nobody\n\n## Acceptance Criteria\n\n- [ ] #1 Agreed\n";
    fs::write(folder.join("draft-2 - Raise-prices.md"), text).unwrap();
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/from-backlog.py");
    let output = std::process::Command::new("python3").arg("-B").arg(script).arg(anna.folder.join("backlog")).arg("--only-drafts").output().unwrap();
    assert!(output.status.success() && String::from_utf8_lossy(&output.stderr).contains("dependencies of DRAFT-2"), "{output:?}");
    fs::write(anna.folder.join("plan.json"), output.stdout).unwrap();
    anna.ok(&["draft", "--from", "plan.json"]);
    let shown = anna.ok(&["draft", "D1"]);
    assert!(shown.contains("priority: high") && shown.contains("Tell nobody") && shown.contains("- [ ] Agreed"), "{shown}");
    assert!(anna.ok(&["ls", "--all"]).starts_with("no issue"));
}

/// Each of these once published, lost or replaced a text that nobody had asked for.
#[test]
fn df_02_df_04_nothing_is_published_or_overwritten_by_the_way() {
    let (world, anna) = person("sqlite");
    let edit = |script: &str, more: &[&str]| {
        let editor = format!("sh -c '{script}' x");
        anna.run(&[&["draft", "D1"], more, &["--editor", &editor]].concat())
    };
    anna.ok(&["new", "Receipt", "--description", "Old", "--draft"]);
    // An editor that returns at once has shown nothing yet.
    assert_eq!(edit("true", &["--publish"]).0, 2);
    assert!(edit("true", &[]).1.contains("If the editor is still open"));
    anna.ok(&["draft", "D1", "--description", "New"]);
    assert_eq!(edit("true", &["--criterion", "Printed"]).0, 0);
    let text = anna.ok(&["draft", "D1"]);
    assert!(text.contains("New") && text.contains("Printed") && !text.contains("Old"), "{text}");
    // Saved after the command had ended.
    let path = files(&world)[0].with_extension("md");
    fs::write(path, "---\ntitle: From the window\n---\n\nLate\n").unwrap();
    assert!(anna.ok(&["draft", "D1"]).contains("From the window"));
    anna.ok(&["draft", "D1", "--discard"]);
    anna.fails(1, &["draft", "D1", "--publish"], &["D1 is discarded", "--restore"]);
    assert!(anna.ok(&["ls", "--all"]).starts_with("no issue"));
    // The computer has stopped after taking the number.
    fs::write(files(&world)[0].with_file_name("D7.json"), "").unwrap();
    assert!(anna.ok(&["draft", "--all"]).starts_with("D1 ") && anna.ok(&["new", "Next", "--draft"]).starts_with("D8 "));
}

#[test]
fn df_03_every_refusal_keeps_the_text_and_no_other_one() {
    let (_world, anna) = World::new("sqlite");
    let (first, second) = (LONG.repeat(10), "Something else entirely. ".repeat(20));
    fs::write(anna.folder.join("a.txt"), "a").unwrap();
    let (code, said) = anna.run(&["new", "Receipt", "--description", &first, "--priority", "hihg", "--attach", "a.txt"]);
    assert!(code != 0 && said.contains("kept as D1") && said.contains("--attach, --blocks"), "{said}");
    anna.run(&["new", "Receipt", "--description", &second, "--label", "none such"]);
    assert_eq!(anna.ok(&["draft"]).lines().count(), 2);
    anna.ok(&["new", "Receipt", "--description", &second]);
    assert!(anna.ok(&["draft", "D1", "--priority", "high", "--publish"]).contains("PAY-2"));
}

/// The first editor waits for a file, so that others can act while it is open.
#[test]
fn df_02_what_is_open_in_an_editor_belongs_to_it() {
    let (_world, anna) = person("sqlite");
    anna.ok(&["new", "Receipt", "--description", "Old", "--draft"]);
    let script =
        "printf -- \"---\\ntitle: Half\\n---\\n\" > $1; touch open; while [ ! -e go ]; do sleep 0.05; done; printf -- \"---\\ntitle: Whole\\n---\\n\" > $1";
    let editor = format!("sh -c '{script}' x");
    let mut editing = anna.command(&["draft", "D1", "--editor", &editor]).spawn().unwrap();
    let since = std::time::Instant::now();
    while !anna.folder.join("open").exists() {
        assert!(since.elapsed().as_secs() < 20, "the editor did not start");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    for change in [&["--publish"][..], &["--comment-on", "1"], &["--label", "api"], &["--discard"]] {
        anna.fails(1, &[&["draft", "D1"], change].concat(), &["D1 is open in an editor"]);
    }
    assert!(anna.ok(&["draft", "D1"]).contains("Old"), "it can still be read");
    fs::write(anna.folder.join("go"), "").unwrap();
    assert!(editing.wait().unwrap().success());
    anna.ok(&["draft", "D1", "--publish"]);
    assert!(anna.ok(&["show", "1"]).contains("Whole"));
    // A published draft no longer stops a move, an open one does.
    let moved = || anna.run(&["move", "main", "other", "--backend", "sqlite", "--preview"]).1;
    assert!(!moved().contains("draft"), "{}", moved());
    anna.ok(&["new", "Another", "--draft"]);
    assert!(moved().contains("trk draft"), "{}", moved());
}

#[test]
fn df_04_a_point_of_several_lines_goes_through_the_editor() {
    let (_world, anna) = person("sqlite");
    anna.ok(&["new", "Receipt", "--criterion", "First\nsecond", "--draft"]);
    anna.ok(&["draft", "D1", "--editor", "sh -c 'sed s/Receipt/Bill/ $1 > new; cat new > $1' x"]);
    let shown = anna.ok(&["draft", "D1"]);
    assert!(shown.contains("title: Bill") && shown.contains("- [ ] First second"), "{shown}");
}
