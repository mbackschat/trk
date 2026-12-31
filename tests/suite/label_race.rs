use crate::{cli::World, kit::git};
use serde_json::{Value, json};
use std::{env, fs};

#[test]
fn lg_04_bu_26_a_newly_found_issue_keeps_its_first_labels_across_a_stale_push() {
    let (world, anna) = World::new("git");
    anna.ok(&["label", "--group", "Risk", "Low", "Medium", "High"]);
    let bob = world.joins(&anna, "bob", "codex");
    assert!(bob.ok(&["label"]).contains("Risk (single): High, Low, Medium"));

    // At Bob's first push with the revision that introduced Low, let Anna publish High before Git checks Bob's lease.
    let bin = world.root.0.join("bin");
    fs::create_dir(&bin).unwrap();
    let wrapper = bin.join("git");
    crate::kit::program(
        &wrapper,
        r#"#!/bin/sh
set -e
PATH=${PATH#*:}
export PATH
for argument in "$@"; do
    if [ "$argument" = "$TRK_TEST_LOW_LEASE" ] && [ ! -e "$TRK_TEST_WINNER_REPLY" ]; then
        (
            cd "$TRK_TEST_WINNER_FOLDER"
            XDG_CONFIG_HOME="$TRK_TEST_WINNER_CONFIG" XDG_DATA_HOME="$TRK_TEST_WINNER_DATA" TRK_MEMBER=anna TRK_AGENT=claude \
                "$TRK_TEST_PROGRAM" set "$TRK_TEST_NUMBER" --label High
        ) > "$TRK_TEST_WINNER_REPLY" 2>&1
    fi
done
exec git "$@"
"#,
    );
    let path = env::join_paths(std::iter::once(bin).chain(env::split_paths(&env::var_os("PATH").unwrap()))).unwrap();
    let remote = world.root.0.join("remote.git");

    for (number, flag) in [("1", "--labels"), ("2", "--label")] {
        anna.ok(&["new", "Choice", "--label", "Low"]);
        let revision = git(&remote, &["rev-parse", "refs/heads/trk"]);
        let winner_reply = world.root.0.join(format!("winner-{number}"));
        let command = ["set", number, flag, "Medium"];
        let output = bob
            .command(&command)
            .env("PATH", &path)
            .env("TRK_TEST_LOW_LEASE", format!("--force-with-lease=refs/heads/trk:{revision}"))
            .env("TRK_TEST_WINNER_REPLY", &winner_reply)
            .env("TRK_TEST_WINNER_FOLDER", &anna.folder)
            .env("TRK_TEST_WINNER_CONFIG", anna.home.join("config"))
            .env("TRK_TEST_WINNER_DATA", anna.home.join("data"))
            .env("TRK_TEST_PROGRAM", env!("CARGO_BIN_EXE_trk"))
            .env("TRK_TEST_NUMBER", number)
            .output()
            .unwrap();
        let winner = fs::read_to_string(&winner_reply).expect("Bob must first attempt to publish against the Low revision");
        assert!(winner.contains("labels High\n"), "{winner}");
        assert_eq!(output.stdout, output.stderr, "{command:?}: {output:?}");
        let refusal = String::from_utf8(output.stdout).unwrap();
        let name = format!("PAY-{number}");
        assert_eq!(output.status.code(), Some(1), "{command:?}: {refusal}");
        assert!(refusal.contains(&name) && refusal.contains("High"), "{refusal}");

        let labels = || serde_json::from_str::<Value>(&anna.ok(&["show", number, "--fresh", "--json", "labels"])).unwrap();
        assert_eq!(labels(), json!({"labels":["High"]}));
        let saved = bob.ok(&command);
        assert!(saved.contains("labels Medium\n") && refusal.len() + saved.len() <= 310, "{refusal}{saved}");
        assert_eq!(labels(), json!({"labels":["Medium"]}));
    }
}
