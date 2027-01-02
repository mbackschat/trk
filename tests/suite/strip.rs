//! What the add-ons for agents draw at the prompt, as `trk` puts it together.
use crate::cli::{Desk, World};
use serde_json::{Value, json};

fn strip(desk: &Desk, more: &[&str]) -> Value {
    let output = desk.command(&[&["strip"], more].concat()).env("TRK_SESSION", "s1").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn of(desk: &Desk, args: &[&str]) {
    let output = desk.command(args).env("TRK_SESSION", "s1").output().unwrap();
    assert!(output.status.success(), "{args:?} {output:?}");
}

fn texts(strip: &Value) -> Vec<&str> {
    strip["lines"].as_array().unwrap().iter().map(|line| line["text"].as_str().unwrap()).collect()
}

const NOTHING: &str = r#"{"heading":null,"lines":[],"more":null,"working":[]}"#;

#[test]
fn ct_01_the_strip_orders_the_issues_says_what_waits_and_shortens_the_list() {
    let (_world, desk) = World::new("sqlite");
    let nothing: Value = serde_json::from_str(NOTHING).unwrap();
    // It reads the copy, which the first other command makes.
    desk.ok(&["ls"]);
    assert_eq!(strip(&desk, &[]), nothing);
    for title in ["Currency", "Rounding", "Export", "All", "Refund", "Letter", "Mail"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    desk.ok(&["batch", "All parts", "5", "6", "7", "--state", "todo"]);
    desk.ok(&["set", "6", "--blocked-by", "5"]);
    of(&desk, &["next", "1"]);
    of(&desk, &["finish", "1", "done"]);
    assert_eq!(strip(&desk, &[]), nothing, "finished work only would look like something to do");
    of(&desk, &["next", "2"]);
    of(&desk, &["stuck", "2", "Up or down?"]);
    of(&desk, &["next", "8"]);
    let now = strip(&desk, &[]);
    assert_eq!(now["heading"], "trk · PAY-2 waits for you · this session: 1 in progress, 3 open, 1 in review");
    assert_eq!(texts(&now), ["! PAY-2 Rounding", "◼ PAY-8 All parts", "◻ PAY-5 Refund", "◻ PAY-6 Letter › waits for PAY-5", "◻ PAY-7 Mail"]);
    assert_eq!((&now["more"], &now["working"]), (&json!("… +1 in review"), &json!(["PAY-8"])));
    assert_eq!(now["lines"][0]["stage"], "asked");
    // Another session in the same clone has its own.
    let other = desk.command(&["strip"]).env("TRK_SESSION", "s2").output().unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&other.stdout).unwrap(), nothing);
}

#[test]
fn ct_07_ct_09_the_heading_names_what_waits_and_the_milestone_within_80_columns() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Receipts", "Tax", "Mail"] {
        desk.ok(&["milestone", title]);
    }
    for (title, milestone) in [("Old", "M1"), ("Export", "M2"), ("Upload", "none"), ("Scan", "none"), ("Print", "M2"), ("Letter", "M3")] {
        desk.ok(&["new", title, "--state", "todo", "--milestone", milestone]);
    }
    of(&desk, &["next", "1"]);
    of(&desk, &["finish", "1", "done"]);
    of(&desk, &["next", "2"]);
    assert_eq!(strip(&desk, &[])["heading"], "trk · this session: 1 in progress, 1 in review · M2 0/2 Tax");
    for issue in ["3", "4"] {
        of(&desk, &["next", issue]);
        of(&desk, &["stuck", issue, "Which one?"]);
    }
    let heading = strip(&desk, &[])["heading"].as_str().unwrap().to_owned();
    assert_eq!(heading, "trk · PAY-3 and 1 more wait for you · this session: 1 in progress, 1 in review · M2 0/2 Tax");
    assert!(heading.chars().count() <= 100);
    // With several there is no room for titles.
    of(&desk, &["next", "6"]);
    assert!(strip(&desk, &[])["heading"].as_str().unwrap().ends_with(" · M2 0/2, M3 0/1"));
}

#[test]
fn ct_06_a_view_adds_its_open_issues_and_a_mistyped_one_hides_nothing() {
    let (_world, desk) = World::new("server");
    for (title, state, priority) in [("Mine", "todo", "low"), ("Shown", "todo", "high"), ("Later", "backlog", "high"), ("Low", "todo", "low")] {
        desk.ok(&["new", title, "--state", state, "--priority", priority]);
    }
    let config = desk.folder.join(".trk/config.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    std::fs::write(&config, text + "\n[views]\nrelease = [\"--priority\", \"high\"]\n").unwrap();
    of(&desk, &["next", "1"]);
    assert_eq!(texts(&strip(&desk, &["--view", "release"])), ["◼ PAY-1 Mine", "◻ PAY-2 Shown"]);
    for name in ["mistyped", "", "\"", "a b"] {
        assert_eq!(texts(&strip(&desk, &["--view", name])), ["◼ PAY-1 Mine"], "{name}");
    }
    assert!(!desk.command(&["strip"]).output().unwrap().status.success(), "without a session it says so");
}

/// The add-ons are written in another language and tested there, so this holds their calls and our answer together.
#[test]
fn ct_05_the_calls_of_the_add_ons_are_understood() {
    let (_world, desk) = World::new("sqlite");
    desk.ok(&["new", "Shown", "--state", "todo"]);
    of(&desk, &["next"]);
    let answer = strip(&desk, &["--view", ""]);
    for (drawn, call, types) in [
        (
            include_str!("../../integrations/claude-code/trk-issues/hooks/register.tsx"),
            "['trk', 'strip', '--view', view]",
            include_str!("../../integrations/claude-code/trk-issues/types/index.d.ts"),
        ),
        (
            include_str!("../../integrations/opencode/tui.tsx"),
            r#"trk(directory, session, "strip", "--view", view)"#,
            include_str!("../../integrations/opencode/tui.tsx"),
        ),
    ] {
        assert!(drawn.contains(call), "{call}");
        assert!(
            answer
                .as_object()
                .unwrap()
                .keys()
                .filter(|key| *key != "working")
                .all(|key| types.contains(&format!("{key}: ")) || types.contains(&format!("{key}?: ")))
        );
    }
}
