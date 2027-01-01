//! Files for people outside the tracker. IDs refer to `docs/specs/export.md`.

use crate::cli::World;
use serde_json::{Value, json};
use std::fs;

#[test]
fn xp_01_xp_05_an_export_holds_the_selection_and_says_what_is_missing() {
    let (world, anna) = World::new("git");
    let anna = anna.person();
    for numbers in [1..=30, 31..=60] {
        let request = numbers.start().to_string();
        let issues: Vec<Value> =
            numbers.map(|n| json!({"ref": n.to_string(), "title": format!("Part {n}"), "state": "todo", "description": "x".repeat(400)})).collect();
        fs::write(anna.folder.join("plan.json"), json!({"request": request, "issues": issues}).to_string()).unwrap();
        anna.ok(&["create-many", "plan.json"]);
    }
    anna.ok(&["new", "Secret outside"]);
    anna.ok(&["new", "Hidden draft", "--draft"]);
    anna.ok(&["set", "1", "--blocked-by", "61", "--link", "https://example.invalid/1"]);
    anna.ok(&["comment", "1", "Only for us"]);
    let reply = anna.ok(&["ls", "--state", "todo", "--export", "all.json"]);
    assert!(reply.starts_with("all.json: 60 issues, ") && reply.len() < 600, "{reply}");
    for part in ["left out: 1 comment, ", "refers to issues that are not in it: PAY-61\n", "1 link, whose"] {
        assert!(reply.contains(part), "{part}: {reply}");
    }
    let text = fs::read_to_string(anna.folder.join("all.json")).unwrap();
    let data: Value = serde_json::from_str(&text).unwrap();
    assert_eq!((data["count"].as_u64(), data["issues"].as_array().unwrap().len()), (Some(60), 60));
    assert_eq!((&data["format"], &data["selection"], &data["outside"]), (&json!("trk-export-1"), &json!("trk ls --state todo"), &json!(["PAY-61"])));
    assert_eq!((&data["left_out"]["comments"], &data["issues"][0]["blocked_by"]), (&json!(1), &json!(["PAY-61"])));
    for secret in ["Secret outside", "Hidden draft", "Only for us"] {
        assert!(!text.contains(secret), "{secret}");
        for kind in ["csv", "md"] {
            assert!(!anna.ok(&["ls", "--export", kind]).contains(secret), "{kind} {secret}");
        }
    }
    let limited = anna.ok(&["ls", "--limit", "2", "--export", "two.json"]);
    assert!(limited.contains("--limit left out 58 of 60. 1 more in Backlog"), "{limited}");
    assert!(anna.ok(&["show", "1", "--export", "json", "--with", "comments"]).contains("Only for us"));
    anna.fails(2, &["ls", "--count", "--export", "json"], &["takes no other form"]);
    anna.fails(1, &["ls", "no such words", "--export", "none.csv"], &["nothing was exported"]);
    // Without the tracker the copy grows old, and nobody could tell from the file.
    fs::rename(world.root.0.join("remote.git"), world.root.0.join("away")).unwrap();
    anna.fails(1, &["ls", "--fresh", "--export", "late.csv"], &[]);
    assert!(!anna.folder.join("late.csv").exists() && !anna.folder.join("none.csv").exists());
}

#[test]
fn xp_02_the_same_bytes_and_texts_that_stay_texts() {
    let (_world, anna) = World::new("sqlite");
    let text = "=HYPERLINK(\"x\")\nsecond, line\n\n# Not a heading of the document\n```\nopen";
    anna.ok(&["new", "+1|2, \"quoted\"", "--description", text, "--criterion", "a", "--estimate", "3", "--lead", "me"]);
    let csv = anna.ok(&["show", "1", "--export", "csv"]);
    assert!(csv.starts_with("ID,Title,State,Category,") && csv.contains("\r\nPAY-1,\"'+1|2, \"\"quoted\"\"\",Backlog,backlog,,3,"), "{csv}");
    assert!(csv.contains("\"'=HYPERLINK(\"\"x\"\")\nsecond, line") && csv.contains(",[ ] a,"), "{csv}");
    assert!(anna.ok(&["show", "1", "--export", "one.csv"]).contains("2 texts would start a formula"));
    let markdown = anna.ok(&["show", "1", "--export", "md"]);
    let (_, after) = markdown.split_once("open\n").unwrap();
    assert!(after.starts_with("```\n") && after.contains("\n## Done when\n") && markdown.contains("\n### Not a heading"), "{markdown}");
    assert!(markdown.contains(" (UTC)") && markdown.contains("From `trk show 1`"), "{markdown}");
    for kind in ["json", "csv", "md"] {
        let file = format!("again.{kind}");
        anna.ok(&["show", "1", "--export", &file]);
        // Exactly what it is already.
        anna.ok(&["show", "1", "--fresh", "--export", &file]);
        assert_eq!(fs::read_to_string(anna.folder.join(&file)).unwrap().trim_end(), anna.ok(&["show", "1", "--export", kind]).trim_end());
    }
}

#[test]
fn xp_03_attachments_come_only_on_request() {
    let (_world, anna) = World::new("sqlite");
    fs::write(anna.folder.join("error.txt"), "it broke").unwrap();
    anna.ok(&["new", "Crash", "--attach", "error.txt"]);
    let without: Value = serde_json::from_str(&anna.ok(&["show", "1", "--export", "json"])).unwrap();
    assert_eq!((&without["issues"][0]["attachments"][0]["included"], &without["left_out"]["files"]), (&json!(false), &json!(1)));
    assert!(anna.ok(&["show", "1", "--export", "md"]).contains("A1 error.txt (not included)"));
    let reply = anna.ok(&["show", "1", "--export", "crash.md", "--with", "files"]);
    assert!(reply.contains("crash-files/: 1 file, 8 B"), "{reply}");
    assert_eq!(fs::read_to_string(anna.folder.join("crash-files/PAY-1/A1-error.txt")).unwrap(), "it broke");
    assert!(fs::read_to_string(anna.folder.join("crash.md")).unwrap().contains("(crash-files/PAY-1/A1-error.txt)"));
    // Somebody has changed the copy.
    fs::write(anna.folder.join("crash-files/PAY-1/A1-error.txt"), "mine").unwrap();
    anna.fails(1, &["show", "1", "--export", "crash.json", "--with", "files"], &["nothing was exported", "another content"]);
    assert!(!anna.folder.join("crash.json").exists());
    anna.fails(2, &["show", "1", "--export", "crash.csv", "--with", "files"], &["no place for --with"]);
}

#[test]
fn xp_04_nothing_of_others_is_replaced() {
    let (world, anna) = World::new("sqlite");
    anna.ok(&["new", "One"]);
    for (name, own) in [("own.json", "{\"format\": 1}"), ("own.csv", "a,b"), ("own.md", "# Mine")] {
        let path = anna.folder.join(name);
        fs::write(&path, own).unwrap();
        anna.fails(1, &["show", "1", "--export", name], &["exists already", "--replace"]);
        anna.fails(1, &["show", "1", "--export", name, "--replace"], &["is no earlier export"]);
        assert_eq!(fs::read_to_string(&path).unwrap(), own);
        let earlier = name.replace("own", "earlier");
        anna.ok(&["show", "1", "--export", &earlier]);
        let before = fs::read_to_string(anna.folder.join(&earlier)).unwrap();
        anna.ok(&["set", "1", "--title", &format!("Changed for {name}")]);
        anna.fails(1, &["show", "1", "--export", &earlier], &["exists already"]);
        anna.ok(&["show", "1", "--export", &earlier, "--replace"]);
        assert_ne!(fs::read_to_string(anna.folder.join(&earlier)).unwrap(), before);
    }
    let outside = world.root.0.join("outside.json");
    fs::create_dir_all(anna.folder.join(".claude")).unwrap();
    for path in [outside.to_str().unwrap(), "../outside.json", ".claude/settings.json", ".hidden.json"] {
        anna.fails(2, &["show", "1", "--export", path], &["an agent exports into the checkout"]);
    }
    anna.fails(2, &["show", "1", "--export", "one.txt"], &["ends in .html, .md, .csv or .json"]);
    anna.person().ok(&["show", "1", "--export", outside.to_str().unwrap()]);
}

#[test]
fn xp_03_xp_04_attachments_do_not_follow_a_link_out_of_the_checkout() {
    let (world, anna) = World::new("sqlite");
    fs::write(anna.folder.join("a.txt"), "a").unwrap();
    anna.ok(&["new", "One", "--attach", "a.txt"]);
    let outside = world.root.0.join("outside");
    fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, anna.folder.join("out-files")).unwrap();
    fs::create_dir(anna.folder.join("two-files")).unwrap();
    std::os::unix::fs::symlink(&outside, anna.folder.join("two-files/PAY-1")).unwrap();
    for name in ["out.md", "two.md"] {
        anna.fails(1, &["show", "1", "--export", name, "--with", "files"], &["is no folder"]);
        assert!(!anna.folder.join(name).exists());
    }
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
    // The attachments are not written either if the document is somebody else's.
    fs::write(anna.folder.join("mine.md"), "# Mine").unwrap();
    anna.fails(1, &["show", "1", "--export", "mine.md", "--with", "files"], &["exists already"]);
    assert!(!anna.folder.join("mine-files").exists());
}

#[test]
fn xp_04_an_export_is_whole_or_nothing_and_names_what_it_left_from_before() {
    let (_world, anna) = World::new("sqlite");
    for (id, name) in [("1", "a.txt"), ("2", "secret.txt")] {
        fs::write(anna.folder.join(name), name).unwrap();
        anna.ok(&["new", id, "--attach", name]);
    }
    let export = |more: &[&str]| anna.run(&[&["ls", "--all", "--export", "out.md", "--with", "files"], more].concat());
    fs::create_dir(anna.folder.join("out-files")).unwrap();
    fs::write(anna.folder.join("out-files/PAY-2"), "in the way").unwrap();
    assert_eq!(export(&[]).0, 1);
    assert!(!anna.folder.join("out-files/PAY-1").exists() && !anna.folder.join("out.md").exists());
    fs::remove_file(anna.folder.join("out-files/PAY-2")).unwrap();
    assert!(!export(&[]).1.contains("not from this export"));
    anna.ok(&["files", "2", "A1", "--remove"]);
    let (code, said) = export(&["--replace"]);
    assert!(code == 0 && said.contains("delete them before you pass the folder on: out-files/PAY-2/A1-secret.txt\n"), "{said}");
}
