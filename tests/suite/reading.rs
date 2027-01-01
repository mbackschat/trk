//! Output for people and for other programs. IDs refer to `docs/specs/cli.md`.

use crate::{
    cli::{Desk, World},
    screen::terminal::Terminal,
};
use serde_json::Value;
use std::fs;
use trk::rules::Time;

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

/// What a command prints at a terminal of its own, in this zone. Wide, so that a reply for a program is not broken.
fn at_terminal(desk: &Desk, zone: &str, arguments: &[&str]) -> String {
    Terminal::with(desk, arguments, (200, 300), &[("TZ", zone)]).printed()
}

/// The same into a pipe.
fn piped(desk: &Desk, zone: &str, arguments: &[&str]) -> String {
    String::from_utf8(desk.command(arguments).env("TZ", zone).output().unwrap().stdout).unwrap()
}

#[test]
fn cl_77_a_person_at_a_terminal_reads_local_times_and_all_others_utc() {
    const BERLIN: &str = "Europe/Berlin";
    // A time of day with a Z behind it, in any of its forms.
    let utc = |text: &str| text.as_bytes().windows(2).any(|pair| pair[0].is_ascii_digit() && pair[1] == b'Z');
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    // An import sets the instants of creation, so that one lies in winter and one in summer.
    let table = "id,title,status,created\n1,Winter,Needs attention,2026-01-15T23:30:00Z\n2,Summer,Needs attention,2026-07-15T12:00:00Z\n";
    fs::write(anna.folder.join("old.csv"), table).unwrap();
    anna.ok(&["import", "old.csv", "--from", "csv", "--map", r#"{"name": "old"}"#]);
    anna.ok(&["set", "1", "--snooze", "2030-01-15T10:00:00Z"]);
    anna.ok(&["set", "2", "--snooze", "2030-07-15T10:00:00Z"]);

    let person = |zone: &str, arguments: &[&str], parts: &[&str]| {
        let mut terminal = Terminal::with(&anna, arguments, (200, 300), &[("TZ", zone), ("NO_COLOR", "1")]);
        terminal.printed();
        // Long lines are broken between words.
        let text = terminal.text().split_whitespace().collect::<Vec<_>>().join(" ");
        for part in parts {
            assert!(text.contains(part), "{arguments:?}: {part} is missing in:\n{}", terminal.text());
        }
        assert!(!utc(&text), "{arguments:?} has a time in UTC:\n{}", terminal.text());
    };
    person(BERLIN, &["show", "1"], &["Created: 2026-01-16 00:30", "Put off until: 2030-01-15 11:00"]);
    person(BERLIN, &["show", "2"], &["Created: 2026-07-15 14:00", "Put off until: 2030-07-15 12:00"]);
    person(BERLIN, &["show", "1", "--history"], &["snoozed none → 2030-01-15 11:00"]);
    person(BERLIN, &["show", "1", "2", "--history"], &["snoozed none → 2030-01-15 11:00", "snoozed none → 2030-07-15 12:00"]);
    person(BERLIN, &["stats", "--since", "2026-01-10"], &["since 2026-01-10 00:00:"]);
    person(BERLIN, &["stats", "--since", "2026-07-10"], &["since 2026-07-10 00:00:"]);
    // On this day the clocks there went from midnight to one.
    person("America/Sao_Paulo", &["stats", "--since", "2018-11-04"], &["since 2018-11-04 01:00:"]);

    // Since when an issue is held is said by the rules. It is now, so the zone is one that no computer has: 5:45 ahead of UTC.
    claude.ok(&["new", "Held", "--state", "todo", "--description", "d"]);
    // With a session, so that the person in the same clone is somebody else.
    assert!(claude.command(&["next", "3"]).env("TRK_SESSION", "one").output().unwrap().status.success());
    assert!(claude.command(&["ask", "3", "Up or down?"]).env("TRK_SESSION", "one").output().unwrap().status.success());
    let runs: Value = serde_json::from_str(&anna.ok(&["show", "3", "--json", "runs"])).unwrap();
    let started: Time = runs["runs"][0]["started"].as_str().unwrap().parse().unwrap();
    let since = format!("since {}. trk next", started.plus(5 * 3600 + 45 * 60).to_string()[..16].replace('T', " "));
    person("XXX-05:45", &["next", "3"], &[&since]);
    person("XXX-05:45", &["next", "3", "2"], &[&since]);
    person("XXX-05:45", &["impact", "3"], &[&since]);

    // What is kept or read by programs is the same for a person at a terminal as in a pipe, and in UTC.
    let export = |kind| ["ls", "--all", "--export", kind, "--with", "history,questions"];
    for (arguments, stored) in [
        (&["show", "1", "--json", "created,snoozed"][..], r#""snoozed":"2030-01-15T10:00:00Z""#),
        (&["impact", "3", "--json"], &format!("since {started}")),
        (&["show", "1", "--markdown", "--history"], "| Put off until | 2030-01-15 10:00 (UTC) |"),
        (&["show", "1", "--markdown", "--history"], "snoozed none → 2030-01-15 10:00 (UTC)"),
        (&export("md"), "| Created | 2026-07-15 12:00 (UTC) |"),
        (&export("html"), "<dd>2026-07-15 12:00 (UTC)</dd>"),
        (&["ls", "--all", "--export", "csv"], "2026-07-15T12:00:00Z"),
        (&["ls", "--all", "--export", "json"], "\"created\": \"2026-07-15T12:00:00Z\""),
    ] {
        let kept = piped(&anna, BERLIN, arguments);
        assert!(kept.contains(stored), "{arguments:?}: {stored} is missing in:\n{kept}");
        assert_eq!(at_terminal(&anna, BERLIN, arguments), kept, "{arguments:?}");
    }
    // A pipe and an agent, also at a terminal, read the short forms as before.
    for (desk, read) in [(&anna, piped as fn(&Desk, &str, &[&str]) -> String), (&claude, piped), (&claude, at_terminal)] {
        let text = read(desk, BERLIN, &["show", "1", "--history"]);
        for part in ["put off until 2030-01-15 10:00Z", "snoozed none → 2030-01-15T10:00:00Z"] {
            assert!(text.contains(part), "{part} is missing in:\n{text}");
        }
        let refused = read(desk, BERLIN, &["impact", "3"]);
        assert!(refused.contains(&format!("since {started}")), "{refused}");
    }

    // A terminal in UTC says so, and with an unknown zone the system falls back to it.
    for zone in ["UTC", "Nowhere/Town"] {
        person(zone, &["show", "1", "--history"], &["Created: 2026-01-15 23:30 (UTC)", "snoozed none → 2030-01-15 10:00 (UTC)"]);
        person(zone, &["impact", "3"], &[&format!("since {} (UTC)", started.to_string()[..16].replace('T', " "))]);
    }
}

#[test]
fn cl_78_a_day_typed_by_a_person_at_a_terminal_begins_at_their_midnight() {
    const BERLIN: &str = "Europe/Berlin";
    let (world, claude) = World::new("sqlite");
    let anna = world.joins(&claude, "anna", "");
    let table = "id,title,status,created\n1,Before,Needs attention,2026-07-14T21:59:00Z\n2,After,Needs attention,2026-07-14T22:00:00Z\n";
    fs::write(anna.folder.join("old.csv"), table).unwrap();
    anna.ok(&["import", "old.csv", "--from", "csv", "--map", r#"{"name": "old"}"#]);
    let snoozed = || anna.ok(&["show", "1", "--json", "snoozed"]);

    at_terminal(&anna, BERLIN, &["set", "1", "--snooze", "2030-07-15"]);
    assert!(snoozed().contains("2030-07-14T22:00:00Z"), "{}", snoozed());
    piped(&anna, BERLIN, &["set", "1", "--snooze", "2030-07-16"]);
    assert!(snoozed().contains("2030-07-16T00:00:00Z"), "{}", snoozed());
    // A time with its zone is what it says.
    at_terminal(&anna, BERLIN, &["set", "1", "--snooze", "2030-07-17T00:00:00Z"]);
    assert!(snoozed().contains("2030-07-17T00:00:00Z"), "{}", snoozed());

    // One was created a minute before the day begins in Berlin and one as it begins. Both lie before it in UTC.
    let figures = ["stats", "--since", "2026-07-15"];
    assert!(at_terminal(&anna, BERLIN, &figures).contains(": 1 created"), "{}", at_terminal(&anna, BERLIN, &figures));
    for read in [piped(&anna, BERLIN, &figures), at_terminal(&claude, BERLIN, &figures)] {
        assert!(read.contains("since 2026-07-15 00:00Z: 0 created"), "{read}");
    }
}
