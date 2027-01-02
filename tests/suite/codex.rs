//! What the add-on for Codex CLI calls. `integrations/codex/test.py` runs it in Codex itself.
use crate::cli::{Desk, World};
use serde_json::{Value, json};
use std::{io::Write, process::Stdio};

fn reports(desk: &Desk, event: &str) {
    let mut trk = desk.command(&["codex", "tokens"]).stdin(Stdio::piped()).spawn().unwrap();
    trk.stdin.take().unwrap().write_all(event.as_bytes()).unwrap();
    let output = trk.wait_with_output().unwrap();
    assert!(output.status.success() && output.stdout.is_empty() && output.stderr.is_empty(), "{event} {output:?}");
}

/// CT-11: an error would stand in the conversation at each request, and an output is something that Codex shows.
#[test]
fn ct_11_the_requests_of_a_codex_session_are_counted_without_a_word() {
    let (_world, desk) = World::new("sqlite");
    for title in ["Export", "Print"] {
        desk.ok(&["new", title, "--state", "todo"]);
    }
    let event = |session: &str, usage: &Value| {
        json!({"hook_event_name": "PostModelRequest", "session_id": session, "thread_id": "t9", "token_usage": usage}).to_string()
    };
    let used = |input: u64, cached: u64, output: u64| json!({"input_tokens": input, "cached_input_tokens": cached, "cache_write_input_tokens": 0, "output_tokens": output, "reasoning_output_tokens": 1, "total_tokens": input + output});
    // A subagent has a thread of its own and works for the session of its parent.
    let of = |thread: &str, args: &[&str]| {
        let output = desk.command(args).env("CODEX_SESSION_ID", "s1").env("CODEX_THREAD_ID", thread).output().unwrap();
        assert!(output.status.success(), "{args:?} {output:?}");
    };
    reports(&desk, &json!({"hook_event_name": "SessionStart", "session_id": "s1", "source": "startup"}).to_string());
    of("s1", &["next", "1"]);
    reports(&desk, &event("s1", &used(1000, 900, 7)));
    reports(&desk, &event("s1", &Value::Null));
    reports(&desk, &event("other", &used(5000, 0, 5)));
    reports(&desk, &event("s1", &used(2000, 1900, 3)));
    for broken in ["", "no JSON", "{}", "{\"session_id\": 1}"] {
        reports(&desk, broken);
    }
    of("t2", &["finish", "1", "done"]);
    let issue: Value = serde_json::from_str(&desk.ok(&["show", "1", "--json", "runs"])).unwrap();
    assert_eq!(issue["runs"][0]["tokens"], json!({"input": 200, "cached": 2800, "output": 10}));
    // In a folder without a tracker, too.
    reports(&desk.at(desk.home.clone(), desk.home.clone()), &event("s1", &used(1, 0, 1)));
}

/// CT-11: what Codex installs calls a command that exists.
#[test]
fn ct_11_the_parts_of_the_add_on_fit_together() {
    let market: Value = serde_json::from_str(include_str!("../../integrations/codex/.agents/plugins/marketplace.json")).unwrap();
    let plugin: Value = serde_json::from_str(include_str!("../../integrations/codex/trk-tokens/.codex-plugin/plugin.json")).unwrap();
    assert_eq!((&market["plugins"][0]["name"], &market["plugins"][0]["source"]["path"]), (&plugin["name"], &json!("./trk-tokens")));
    let hooks: Value = serde_json::from_str(include_str!("../../integrations/codex/trk-tokens/hooks/hooks.json")).unwrap();
    for event in ["SessionStart", "PostModelRequest"] {
        assert_eq!(hooks["hooks"][event][0]["hooks"][0]["command"], "trk codex tokens 2>/dev/null || true");
    }
}
