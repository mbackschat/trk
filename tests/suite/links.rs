//! Exact link lookup, including associations that outlive a project proposal (CL-38).
use crate::cli::World;
use serde_json::{Value, json};
use std::process::Command;

#[test]
fn cl_38_bu_40_one_query_finds_every_issue_with_an_exact_link() {
    const KEY: &str = "docs/proposals/README.md#note-flush";
    for backend in ["sqlite", "server"] {
        let (_world, desk) = World::new(backend);
        desk.ok(&["label", "Storage"]);
        desk.ok(&["new", "Idea", "--link", KEY]);
        desk.ok(&["new", "Active", "--state", "todo", "--link", "https://example.test/a?b=1,c=2"]);
        desk.ok(&["new", "Reviewed", "--state", "todo"]);
        desk.ok(&["next", "3"]);
        desk.ok(&["finish", "3", "Verified"]);
        desk.ok(&["set", "3", "--state", "done"]);
        desk.ok(&["new", "Prefix", "--link", &format!("{KEY}-extra"), "--state", "todo"]);
        desk.ok(&["new", &format!("Text mentions {KEY}"), "--state", "todo"]);
        desk.ok(&["set", "2", "3", "--link", KEY]);
        desk.ok(&["set", "2", "3", "--link", KEY]);
        desk.ok(&["set", "2", "--pr", KEY, "--label", "Storage"]);
        desk.ok(&["set", "4", "5", "--parent", "2"]);
        assert_eq!(desk.ok(&["ls", "--link", KEY, "--all", "--label", "Storage", "--json", "number"]).trim(), r#"[{"number":2}]"#);
        let parent = desk.ok(&["show", "2"]);
        assert!(parent.contains(KEY) && parent.contains("PAY-4") && parent.contains("PAY-5") && parent.len() <= 384, "{parent}");
        assert_eq!(desk.ok(&["ls", "--link", KEY, "--ready", "--json", "number"]).trim(), "[]");
        desk.ok(&["set", "4", "5", "--parent", "none"]);
        let all = desk.ok(&["ls", "--link", KEY, "--all", "--fresh", "--json", "number"]);
        let found: Value = serde_json::from_str(&all).unwrap();
        let mut ids = found.as_array().unwrap().iter().map(|r| r["number"].as_u64().unwrap()).collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, [1, 2, 3], "{all}");
        assert!(all.len() <= 48, "{all}");
        assert_eq!(desk.ok(&["ls", "--link", KEY, "--ready", "--json", "number"]).trim(), r#"[{"number":2}]"#);
        assert_eq!(desk.ok(&["ls", "--link", KEY, "--state", "done", "--json", "number"]).trim(), r#"[{"number":3}]"#);
        assert_eq!(desk.ok(&["ls", "--link", KEY, "--state", "backlog", "--json", "number"]).trim(), r#"[{"number":1}]"#);
        assert_eq!(desk.ok(&["ls", "--link", "https://example.test/a?b=1,c=2", "--json", "number"]).trim(), r#"[{"number":2}]"#);
        assert_eq!(desk.ok(&["ls", "--link", &KEY.to_uppercase(), "--all", "--json", "number"]).trim(), "[]");
        assert_eq!(desk.ok(&["ls", "mentions", "--link", KEY, "--all", "--json", "number"]).trim(), "[]");
        desk.fails(2, &["ls", "--link", KEY, "--all", "--limit", "2", "--json", "number"], &["3 issues"]);
        desk.fails(2, &["ls", "--link", "   "], &["--link"]);
        let row: Value = serde_json::from_str(&desk.ok(&["show", "2", "--json", "links"])).unwrap();
        assert_eq!(row["links"].as_array().unwrap().iter().filter(|l| l["kind"] == "other" && l["url"] == KEY).count(), 1);
        assert!(row["links"].as_array().unwrap().contains(&json!({"kind":"pr","url":KEY})));
        let brief = desk.ok(&["ls", "--brief", "--link", KEY, "--all", "--state", "todo"]);
        assert_eq!(brief.lines().count(), 1);
        assert!(brief.contains("Active") && !brief.contains(KEY), "{brief}");
    }
}

#[test]
fn cl_38_bu_40_project_workflow_can_check_both_directions_offline() {
    let output = Command::new("python3").args(["-B", "scripts/test_proposals.py"]).current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
    assert!(output.status.success(), "{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
}
