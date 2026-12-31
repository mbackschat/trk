//! Output for people and for other programs. IDs refer to `docs/specs/cli.md`.

use crate::cli::World;

/// The lines that a Markdown reader takes for headings, code blocks aside.
fn headings(text: &str) -> Vec<&str> {
    let mut code = false;
    let mut found = Vec::new();
    for line in text.lines() {
        if line.starts_with("```") {
            code = !code;
        } else if !code && line.starts_with('#') {
            found.push(line);
        }
    }
    assert!(!code, "a code block is still open at the end: {text}");
    found
}

#[test]
fn cl_12_an_issue_is_a_document_whatever_its_texts_contain() {
    let (_world, anna) = World::new("sqlite");
    let description = "# Why\n\nIt fails.\n\nDetails\n=======\n\n```sh\n# not a heading\nrun";
    anna.ok(&["new", "Parse Vec<String> | fast", "--description", description, "--criterion", "a test covers <T>", "--priority", "high", "--state", "todo"]);
    anna.ok(&["new", "Other", "--blocked-by", "1"]);
    anna.ok(&["next", "1"]);
    anna.ok(&["note", "1", "reproduced", "--plan", "read", "--plan", "write", "--tick", "1", "--next", "write it"]);
    anna.ok(&["comment", "1", "# Loud\n```\nunclosed"]);
    anna.ok(&["finish", "1", "Done, with a test", "--met", "1"]);
    let text = anna.ok(&["show", "1", "--markdown", "--history"]);
    assert_eq!(
        headings(&text),
        [
            "# PAY-1 Parse Vec\\<String> \\| fast",
            "## Description",
            "### Why",
            "### Details",
            "## Done when",
            "## Plan",
            "## Notes",
            "## Comments",
            "## History"
        ]
    );
    for part in
        ["| State | Review |", "| Priority | High |", "- [x] a test covers \\<T>", "- [x] read\n- [x] write", "- reproduced", "> # Loud", "> Done, with a test"]
    {
        assert!(text.contains(part), "{part} is missing: {text}");
    }
    let other = anna.ok(&["show", "2", "--markdown"]);
    assert!(other.contains("| Relations | blocked by PAY-1 Review |") && !other.contains("## "), "nothing empty is shown: {other}");
    anna.fails(2, &["show", "1", "--markdown", "--json", "title"], &["--markdown", "--json"]);
}

#[test]
fn cl_12_a_list_is_a_table_with_every_filter() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a | b", "--state", "todo"]);
    anna.ok(&["new", "idea"]);
    let list = anna.ok(&["ls", "--markdown"]);
    assert!(list.starts_with("| Issue | State | Priority | Assignee | Title |\n| --- | --- | --- | --- | --- |\n| PAY-1 | Todo |  |  | a \\| b |\n"), "{list}");
    assert!(list.contains("1 more in Backlog"), "{list}");
    assert!(anna.ok(&["ls", "idea", "--markdown"]).contains("| PAY-2 | Backlog |"));
    // The table is empty rather than missing, so that a report keeps its form.
    assert!(anna.ok(&["ls", "nothing", "--markdown"]).contains("no issue matches"));
}

#[test]
fn cl_13_a_period_is_given_in_days_or_as_a_date() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    for since in ["1h", "7d", "2w", "2020-01-31"] {
        assert!(anna.ok(&["ls", "--since", since]).starts_with("PAY-1"), "{since}");
        anna.ok(&["stats", "--since", since]);
    }
    assert!(anna.ok(&["ls", "--since", "2999-01-01"]).starts_with("no issue matches"));
    for wrong in ["soon", "7", "d", "2026-02-30", "99999999999999999999d"] {
        anna.fails(2, &["ls", "--since", wrong], &["7d", "2026-12-01"]);
    }
}

#[test]
fn bu_03_unknown_tokens_are_no_zero() {
    let (world, anna) = World::new("sqlite");
    assert!(anna.ok(&["stats"]).contains("0 finished"));
    anna.ok(&["new", "a", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.ok(&["finish", "1", "done"]);
    anna.ok(&["set", "1", "--state", "done"]);
    let ben = world.joins(&anna, "ben", "codex");
    ben.ok(&["new", "b", "--state", "todo"]);
    ben.ok(&["next"]);
    ben.ok(&["stuck", "2", "which one?"]);
    let all = anna.ok(&["stats"]);
    for part in ["2 created, 1 finished", "2 ended: 1 handed over, 1 stuck", "1 accepted, 0 sent back", "tokens: unknown for all 2 runs"] {
        assert!(all.contains(part), "{part} is missing: {all}");
    }
    let members = anna.ok(&["stats", "--by", "member"]);
    assert!(members.contains("anna: 1 finished") && members.contains("ben: 0 finished") && members.contains("1 stuck"), "{members}");
    for by in ["agent", "label", "week", "batch"] {
        anna.ok(&["stats", "--by", by]);
    }
    assert!(anna.ok(&["stats", "--by", "agent", "--markdown"]).contains("| codex | 0 |"));
    let rows: serde_json::Value = serde_json::from_str(&anna.ok(&["stats", "--by", "member", "--json"])).unwrap();
    assert_eq!((&rows[0]["name"], &rows[0]["finished"], &rows[0]["tokens"]), (&"anna".into(), &1.into(), &serde_json::Value::Null));
}

#[test]
fn cl_14_a_failure_in_a_pipe_is_seen_and_is_no_data() {
    let (_world, anna) = World::new("sqlite");
    let both = |script: &str| {
        let output = anna.sh(script);
        (String::from_utf8(output.stdout).unwrap(), String::from_utf8(output.stderr).unwrap())
    };
    let (data, seen) = both("trk ls --state nope --json name | cat");
    assert!(data.is_empty() && seen.starts_with("error: "), "{data} / {seen}");
    // Wrong usage is found before the command is known.
    let (data, seen) = both("trk ls --nonsense --json=name | cat");
    assert!(data.is_empty() && seen.starts_with("error: "), "{data} / {seen}");
    // Without this, an agent would conclude that there is no such issue.
    let (data, seen) = both("trk ls --state nope | grep Refund");
    assert!(data.is_empty() && seen.starts_with("error: "), "{data} / {seen}");
    // Agents often drop standard error, and must not read everything twice if they do not.
    let (text, _) = both("trk ls --state nope 2>/dev/null");
    assert!(text.starts_with("error: "), "{text}");
    let (text, _) = both("trk ls --state nope 2>&1");
    assert_eq!(text.matches("error: ").count(), 1, "{text}");
}

#[test]
fn cl_15_json_has_every_field_that_was_asked_for() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "bare"]);
    let lists = "criteria,labels,blocked_by,related,links,comments,runs,history";
    let found: serde_json::Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", &format!("{lists},progress,batch,description,parent")])).unwrap();
    for list in lists.split(',') {
        assert!(found[list].is_array(), "{list}: {found}");
    }
    assert_eq!(found["progress"], serde_json::json!({ "plan": [], "notes": [], "next": "" }));
    assert_eq!((&found["batch"], &found["description"], &found["parent"]), (&false.into(), &"".into(), &serde_json::Value::Null));
}
