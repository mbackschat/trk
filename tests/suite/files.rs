//! Files on issues, `docs/specs/issues.md#attachments`.

use crate::{
    cli::{Desk, World},
    kit::git,
    retry::unread,
};
use serde_json::{Value, json};
use std::fs;

const KINDS: [&str; 3] = ["git", "sqlite", "server"];

/// A diagnosis with what belongs to it. The two screenshots have the same name.
fn evidence(desk: &Desk) -> Vec<(&'static str, Vec<u8>)> {
    let files = vec![
        ("diagnosis.md", b"# Found\n\nThe flush is lost.\n".to_vec()),
        ("trace.json", br#"{"steps":[1,2]}"#.to_vec()),
        ("server.log", b"12:00 \xff\0 raw\r\n".to_vec()),
        ("one/shot.png", b"\x89PNG\r\n\x1a\n before".to_vec()),
        ("two/shot.png", b"\x89PNG\r\n\x1a\n after".to_vec()),
        ("photo.jpeg", vec![0xff, 0xd8, 0xff, 0]),
    ];
    for (path, content) in &files {
        let path = desk.folder.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    files
}

fn json_of(desk: &Desk, words: &[&str]) -> Value {
    serde_json::from_str(&desk.ok(words)).unwrap()
}

#[test]
fn at_01_bu_63_evidence_of_several_kinds_is_attached_and_read_in_one_call_each() {
    for kind in KINDS {
        let (world, anna) = World::new(kind);
        let files = evidence(&anna);
        let options: Vec<_> = files.iter().flat_map(|(path, _)| ["--attach", path]).collect();
        let pushes = || if kind == "git" { git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]) } else { String::new() };
        let before = pushes();
        anna.ok(&[&["new", "The flush is lost", "--state", "todo"], &options[..]].concat());
        assert!(kind != "git" || pushes().parse::<u32>().unwrap() == before.parse::<u32>().unwrap() + 1);
        for (path, _) in &files {
            fs::remove_file(anna.folder.join(path)).unwrap();
        }
        let ben = world.joins(&anna, "ben", "codex");
        // Reading the issue costs a line and no content.
        let shown = ben.ok(&["show", "1"]);
        let line = shown.lines().find(|l| l.starts_with("files ")).unwrap();
        assert!(line.contains("A4 shot.png 15 B, A5 shot.png 14 B") && line.len() < 180, "{line}");
        let wrote = ben.ok(&["files", "1", "--get"]);
        assert_eq!(wrote.lines().count(), 6);
        for (path, (name, content)) in wrote.lines().zip(&files) {
            assert!(path.starts_with(".trk/files/PAY-1/A") && path.ends_with(name.rsplit('/').next().unwrap()), "{path}");
            assert_eq!(fs::read(ben.folder.join(path)).unwrap(), *content);
        }
        assert!(kind != "git" || git(&ben.folder, &["status", "--porcelain"]).lines().all(|l| !l.contains("files")));
        let found = json_of(&ben, &["files", "1", "A5", "--json"]);
        assert_eq!((&found[0]["name"], &found[0]["type"], &found[0]["size"]), (&json!("shot.png"), &json!("image/png"), &json!(14)));
        assert!(found[0]["by"].as_str().unwrap().contains("anna") && found[0]["at"].is_string());
        assert_eq!(json_of(&ben, &["ls", "--has", "attachments", "--json", "number"]), json!([{"number": 1}]));
        assert!(ben.ok(&["doctor"]).starts_with("no problems"));
    }
}

#[test]
fn at_02_a_repeated_command_attaches_nothing_twice() {
    let (_world, anna) = World::new("git");
    evidence(&anna);
    unread(&anna, &["new", "Lost", "--attach", "trace.json"]);
    anna.ok(&["new", "Lost", "--attach", "trace.json"]);
    assert_eq!(json_of(&anna, &["ls", "--all", "--json", "number"]), json!([{"number": 1}]));
    unread(&anna, &["set", "1", "--attach", "trace.json", "--attach", "server.log"]);
    anna.ok(&["set", "1", "--attach", "trace.json", "--attach", "server.log"]);
    let ids = |desk: &Desk| json_of(desk, &["files", "1", "--json"]).as_array().unwrap().iter().map(|a| a["id"].clone()).collect::<Vec<_>>();
    assert_eq!(ids(&anna), ["A1", "A2"]);
    // Without its file the same words cannot create another identity, and one missing file holds back all.
    fs::remove_file(anna.folder.join("trace.json")).unwrap();
    anna.fails(
        1,
        &["set", "1", "--attach", "trace.json", "--attach", "photo.jpeg", "--attach", "x=."],
        &["nothing was attached", "trace.json", ". is not a file"],
    );
    assert_eq!(ids(&anna), ["A1", "A2"]);
    fs::write(anna.folder.join("big.bin"), vec![0; 20 * 1024 * 1024 + 1]).unwrap();
    anna.fails(1, &["set", "1", "--attach", "big.bin"], &["larger than 20.0 MB"]);
}

#[test]
fn at_03_texts_refer_to_a_file_and_never_to_another_one() {
    let (world, anna) = World::new("sqlite");
    evidence(&anna);
    anna.fails(1, &["new", "x", "--attach", "one/shot.png", "--attach", "two/shot.png", "--description", "[a](attachment:shot.png)"], &["Name them apart"]);
    anna.fails(1, &["new", "x", "--attach", "trace.json", "--description", "[a](attachment:trace.jsn)"], &["attaches trace.json"]);
    let text = "Compare [before](attachment:before) with [after](attachment:after). As in `[x](attachment:some)`";
    // The last one names nothing that is attached, and here it would be a typing error.
    anna.fails(1, &["new", "x", "--attach", "before=one/shot.png", "--attach", "after=two/shot.png", "--description", text], &["attachment:some"]);
    let text = "Compare [before](attachment:before) with [after](attachment:after)";
    let options = ["--attach", "before=one/shot.png", "--attach", "after=two/shot.png", "--criterion", "[after](attachment:after) is gone"];
    anna.ok(&[&["new", "Flicker", "--description", text], &options[..]].concat());
    let found = json_of(&anna, &["show", "1", "--json", "description,criteria"]);
    assert_eq!(found["description"], "Compare [before](attachment:A1) with [after](attachment:A2)");
    assert_eq!(found["criteria"][0]["text"], "[after](attachment:A2) is gone");
    anna.ok(&["comment", "1", "Also [here](attachment:trace.json), like [before](attachment:a1)", "--attach", "trace.json"]);
    let said = json_of(&anna, &["show", "1", "--json", "comments"]);
    assert_eq!(said["comments"][0]["text"], "Also [here](attachment:A3), like [before](attachment:A1)");
    anna.fails(1, &["comment", "1", "[no](attachment:A9)"], &["no attachment A9", "A1 before"]);
    // Text about attachments is only text.
    anna.ok(&["comment", "1", "Write [error](attachment:NAME)"]);
    // A removed number is not given again, so the text cannot point to something else.
    anna.ok(&["files", "1", "A3", "--remove"]);
    anna.ok(&["set", "1", "--attach", "photo.jpeg"]);
    let ben = world.joins(&anna, "ben", "");
    assert_eq!(
        json_of(&ben, &["files", "1", "--json"]).as_array().unwrap().iter().map(|a| a["id"].as_str().unwrap()).collect::<Vec<_>>(),
        ["A1", "A2", "A3", "A4"]
    );
    ben.fails(1, &["files", "1", "A3", "--get"], &["A3 trace.json was removed", "--restore"]);
}

#[test]
fn at_04_removing_keeps_the_rest_and_only_compact_deletes() {
    for kind in KINDS {
        let (world, anna) = World::new(kind);
        evidence(&anna);
        anna.ok(&["new", "One", "--attach", "trace.json", "--attach", "server.log"]);
        anna.ok(&["new", "Two", "--attach", "trace.json", "--attach", "photo.jpeg"]);
        let cleaned = |desk: &Desk| {
            world.age_files();
            desk.ok(&["compact"])
        };
        anna.ok(&["files", "1", "A1", "A2", "--remove"]);
        assert!(anna.folder.join("server.log").exists());
        assert!(!anna.ok(&["show", "1"]).contains("trace.json"));
        assert!(anna.ok(&["files", "1", "A2", "--restore"]).contains("A1 trace.json  removed"));
        anna.fails(1, &["undo", "9"], &["PAY-9"]);
        anna.ok(&["files", "1", "A2", "--remove"]);
        anna.fails(1, &["undo", "1"], &["trk files PAY-1 A2 --restore"]);
        assert!(cleaned(&anna).contains("1 removed attachments deleted"));
        anna.fails(1, &["files", "1", "A2", "--restore"], &["deleted by trk compact"]);
        // The other issue needs the same content still.
        anna.ok(&["files", "1", "A1", "--restore"]);
        let ben = world.joins(&anna, "ben", "");
        assert_eq!(ben.ok(&["files", "2", "--to", "here"]).lines().collect::<Vec<_>>(), ["here/A1-trace.json", "here/A2-photo.jpeg"]);
        fs::write(ben.folder.join("here/A1-trace.json"), "mine").unwrap();
        ben.fails(1, &["files", "2", "--to", "here"], &["only these were written", "A1-trace.json exists already with another content"]);
        assert_eq!(fs::read(ben.folder.join("here/A1-trace.json")).unwrap(), b"mine");
        assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    }
}

#[test]
fn at_05_a_duplicate_brings_its_files_once_and_takes_them_back() {
    let (_world, anna) = World::new("sqlite");
    evidence(&anna);
    anna.ok(&["new", "Original", "--attach", "trace.json"]);
    anna.ok(&["new", "Copy", "--attach", "trace.json", "--attach", "photo.jpeg", "--attach", "server.log"]);
    anna.ok(&["set", "2", "--duplicate-of", "1"]);
    let live = |id: &str| {
        let found = json_of(&anna, &["show", id, "--json", "attachments"]);
        found["attachments"].as_array().unwrap().iter().map(|a| format!("{} {}", a["id"].as_str().unwrap(), a["name"].as_str().unwrap())).collect::<Vec<_>>()
    };
    assert_eq!(live("1"), ["A1 trace.json", "A2 photo.jpeg", "A3 server.log"]);
    assert_eq!(json_of(&anna, &["files", "1", "A2", "--json"])[0]["from"], "2/A2");
    // Whatever came later or was there before stays.
    anna.ok(&["set", "1", "--attach", "diagnosis.md"]);
    anna.ok(&["set", "2", "--duplicate-of", "none"]);
    assert_eq!(live("1"), ["A1 trace.json", "A4 diagnosis.md"]);
    assert_eq!(live("2"), ["A1 trace.json", "A2 photo.jpeg", "A3 server.log"]);
    // Also what somebody attaches to the original although the duplicate has brought it already.
    anna.ok(&["set", "2", "--duplicate-of", "1"]);
    anna.ok(&["set", "1", "--attach", "photo.jpeg"]);
    anna.ok(&["set", "2", "--duplicate-of", "none"]);
    assert_eq!(live("1"), ["A1 trace.json", "A4 diagnosis.md", "A5 photo.jpeg"]);
}

#[test]
fn at_06_files_survive_a_move_and_loss_is_reported() {
    let (world, anna) = World::new("git");
    let files = evidence(&anna);
    let options: Vec<_> = files.iter().flat_map(|(path, _)| ["--attach", path]).collect();
    anna.ok(&[&["new", "Evidence"], &options[..]].concat());
    anna.ok(&["move", "main", "shared", "--backend", "git", "--branch", "tasks"]);
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    let paths = anna.ok(&["files", "1", "--get"]);
    for (path, (_, content)) in paths.lines().zip(&files) {
        assert_eq!(fs::read(anna.folder.join(path)).unwrap(), *content);
    }
    // Somebody deletes one behind the tracker's back.
    let remote = world.root.0.join("remote.git");
    let one = json_of(&anna, &["files", "1", "A2", "--json"])[0]["sha256"].as_str().unwrap().to_owned();
    git(&remote, &["update-ref", "-d", &format!("refs/trk-files/tasks/{one}")]);
    // The clone that has fetched it can give it back.
    anna.fails(1, &["doctor"], &["PAY-1", "A2 trace.json", "--repair"]);
    anna.ok(&["doctor", "--repair"]);
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    git(&remote, &["update-ref", "-d", &format!("refs/trk-files/tasks/{one}")]);
    let ben = world.joins(&anna, "ben", "");
    ben.fails(1, &["files", "1", "--get"], &["A1-diagnosis.md", "A2 trace.json: the content is not in the tracker's storage"]);
    anna.ok(&["move", "shared", "alone", "--backend", "sqlite"]);
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
    fs::remove_dir_all(anna.folder.join(".trk/files")).unwrap();
    assert_eq!(anna.ok(&["files", "1", "--get"]), paths);
}

#[test]
fn at_07_a_handover_carries_its_evidence() {
    let (world, anna) = World::new("git");
    evidence(&anna);
    anna.ok(&["new", "Fix it", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    let before: u32 = git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).parse().unwrap();
    unread(&anna, &["finish", "1", "Fixed, see the photo", "--attach", "photo.jpeg"]);
    anna.ok(&["finish", "1", "Fixed, see the photo", "--attach", "photo.jpeg"]);
    assert_eq!(git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).parse::<u32>().unwrap(), before + 1);
    assert_eq!(json_of(&anna, &["show", "1", "--json", "attachments"])["attachments"].as_array().unwrap().len(), 1);
    // Evidence that was forgotten is not dropped without a word.
    anna.fails(1, &["finish", "1", "Fixed, see the photo", "--attach", "trace.json"], &["trk set PAY-1 --attach"]);
    // An ordinary clone of the code and a fetch of the issues bring no content.
    let ben = world.joins(&anna, "ben", "");
    ben.ok(&["show", "1"]);
    assert_eq!(git(&ben.folder, &["for-each-ref", "refs/trk-files"]), "");
}

/// While the remote takes a push, somebody else is faster by a moment. `also` runs with it.
fn overtaken(world: &World, also: &str) {
    let remote = world.root.0.join("remote.git");
    let script = format!(
        "#!/bin/sh\n[ -e raced ] && exit 0\ntouch raced\nexport GIT_AUTHOR_NAME=B GIT_AUTHOR_EMAIL=b@example.invalid GIT_COMMITTER_NAME=B GIT_COMMITTER_EMAIL=b@example.invalid\ngit update-ref refs/heads/trk $(git commit-tree -p trk -m other 'trk^{{tree}}')\n{also}\n"
    );
    let _ = fs::remove_file(remote.join("raced"));
    crate::kit::program(&remote.join("hooks/update"), &script);
}

#[test]
fn at_10_a_race_neither_fails_nor_loses_a_file() {
    let (world, anna) = World::new("git");
    evidence(&anna);
    fs::copy(anna.folder.join("trace.json"), anna.folder.join("same.json")).unwrap();
    anna.ok(&["new", "One"]);
    overtaken(&world, "");
    anna.ok(&["set", "1", "--attach", "trace.json", "--attach", "same.json"]);
    assert!(world.root.0.join("remote.git/raced").exists() && anna.ok(&["doctor"]).starts_with("no problems"));
    // Deleted by another clone at the moment in which it is wanted back.
    anna.ok(&["files", "1", "A1", "A2", "--remove"]);
    let sha = json_of(&anna, &["files", "1", "--json"])[0]["sha256"].as_str().unwrap().to_owned();
    overtaken(&world, &format!("git update-ref -d refs/trk-files/trk/{sha}"));
    anna.fails(1, &["files", "1", "A1", "--restore"], &["deleted by trk compact"]);
    assert!(anna.ok(&["doctor"]).starts_with("no problems"));
}

/// A document of the project is linked and stays where it is, whatever happens to the files beside it.
#[test]
fn at_12_files_and_references_of_one_issue_do_not_touch_each_other() {
    let (world, anna) = World::new("git");
    evidence(&anna);
    fs::create_dir(anna.folder.join("docs")).unwrap();
    fs::write(anna.folder.join("docs/plan.md"), "# The plan\n").unwrap();
    let files = ["--attach", "before=one/shot.png", "--attach", "after=two/shot.png", "--attach", "diagnosis.md"];
    anna.ok(&[&["new", "Flicker", "--link", "[Plan](docs/plan.md)"], &files[..]].concat());
    let linked = || json_of(&anna, &["show", "1", "--json", "links"])["links"].clone();
    let before = linked();
    let stored = || git(&world.root.0.join("remote.git"), &["for-each-ref", "refs/trk-files"]).lines().count();
    assert_eq!((stored(), before.as_array().unwrap().len()), (3, 1), "only what was attached is stored: {before}");
    anna.ok(&["files", "1", "A1", "A3", "--remove"]);
    anna.ok(&["compact"]);
    anna.ok(&["files", "1", "--get"]);
    assert_eq!((stored(), linked()), (1, before));
    // The same address again changes its title and adds nothing.
    anna.ok(&["set", "1", "--link", "[Newer plan](docs/plan.md)"]);
    let after = linked();
    assert!(after.as_array().unwrap().len() == 1 && after.to_string().contains("Newer plan") && !after.to_string().contains("[Plan]"), "{after}");
    assert_eq!(fs::read_to_string(anna.folder.join("docs/plan.md")).unwrap(), "# The plan\n");
}
