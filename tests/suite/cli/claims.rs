//! Who works on what: claiming, taking over, several claims at once and how they end.
use super::*;

/// IS-03 for agents that share one clone, where all of them say the same words at the same moment.
#[test]
fn agents_in_one_clone_get_different_issues() {
    let (_world, anna) = World::new("sqlite");
    for _ in 0..3 {
        anna.ok(&["new", "same", "--state", "todo"]);
    }
    let running: Vec<_> = (0..3).map(|_| anna.command(&["next"]).spawn().unwrap()).collect();
    let mut names: Vec<_> = running
        .into_iter()
        .map(|child| {
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
            String::from_utf8(output.stdout).unwrap().split(' ').next().unwrap().to_owned()
        })
        .collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 3, "{names:?}");
}

/// A run that goes on while its issue is Done or somebody else's would work for nothing.
#[test]
fn is_21_an_agent_moves_no_issue_that_another_run_holds() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "codex");
    anna.ok(&["new", "Held", "--state", "todo", "--criterion", "It works"]);
    anna.ok(&["new", "Free", "--state", "todo"]);
    anna.ok(&["next", "1"]);
    let state = |number| ben.ok(&["show", number, "--fresh", "--json", "state,assignee"]);
    let before = state("1");
    ben.ok(&["show", "1"]);
    for change in [["--state", "done"], ["--state", "backlog"], ["--assignee", "ben"], ["--duplicate-of", "2"], ["--met", "1"], ["--not-met", "1"]] {
        ben.fails(1, &["set", "1", change[0], change[1]], &["anna works on PAY-1", "trk release PAY-1"]);
    }
    // With a free one in the same call, neither changes.
    ben.fails(1, &["set", "2", "1", "--state", "backlog"], &["anna works on PAY-1"]);
    fs::write(ben.folder.join("edits.json"), r#"{"request":"r","edits":[{"id":2,"state":"done"},{"id":1,"state":"done"}]}"#).unwrap();
    ben.fails(1, &["set-many", "edits.json"], &["anna works on PAY-1"]);
    assert_eq!((state("1"), state("2").contains("Todo")), (before, true));
    // Everything else stays open to others, and the run itself and a person may move the issue.
    ben.ok(&["set", "1", "--priority", "high", "--comment", "Seen too"]);
    anna.ok(&["set", "1", "--state", "backlog"]);
    anna.ok(&["set", "1", "--state", "todo"]);
    // Another session of the same member takes nothing back either, but the run itself does.
    let session = |name: &str, args: &[&str]| anna.command(args).env("TRK_SESSION", name).output().unwrap();
    assert!(session("one", &["next", "1"]).status.success());
    assert!(session("one", &["set", "1", "--met", "1"]).status.success());
    let refused = session("another", &["undo", "1"]);
    let error = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(!refused.status.success() && error.contains("anna works on PAY-1"), "{error}");
    assert!(session("one", &["undo", "1"]).status.success());
    ben.person().ok(&["set", "1", "--state", "canceled"]);
}

#[test]
fn is_21_a_part_of_a_held_batch_names_the_batch_and_common_points_count_too() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "codex");
    world.joins(&anna, "nora", "").ok(&["points", "--add", "Notes written"]);
    for title in ["One", "Two"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    anna.ok(&["batch", "Both", "1", "2"]);
    anna.ok(&["set", "3", "--state", "todo"]);
    anna.ok(&["next", "3"]);
    for change in [["--met", "P1"], ["--state", "backlog"]] {
        ben.fails(1, &["set", "1", change[0], change[1]], &["anna works on PAY-1 as part of PAY-3", "trk next PAY-3 --take-over", "trk release PAY-3"]);
    }
    // Without a change there is nothing to say about an issue, also for whoever holds one.
    anna.fails(2, &["set", "1"], &["nothing to change"]);
}

#[test]
fn is_06_an_agent_learns_that_it_lost_its_claim_and_its_notes_survive() {
    for kind in ["git", "server"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "codex");
        anna.ok(&["new", "a", "--state", "todo"]);
        anna.ok(&["next"]);
        anna.ok(&["note", "1", "half of it works"]);
        ben.ok(&["release", "1"]);
        assert!(ben.ok(&["next"]).starts_with("PAY-1 In Progress ben"));
        anna.fails(1, &["finish", "1", "done"], &["no longer holds PAY-1", "ben", "Stop working"]);
        let shown = ben.ok(&["show", "1", "--fresh"]);
        assert!(shown.contains("anna (claude): Note that arrived after the run had ended: half of it works"), "{shown}");
        // Nobody can write for a run on another machine.
        anna.fails(1, &["note", "1", "again"], &["no longer holds"]);
        world.joins(&anna, "carl", "").fails(1, &["stuck", "1", "x"], &["held by ben"]);
    }
}

/// Kills `trk next` at many moments. Whatever the agent did not get to read must be what it gets next.
#[test]
fn cl_03_no_moment_of_a_kill_loses_a_claim() {
    let (_world, anna) = World::new("sqlite");
    for title in 0..12 {
        anna.ok(&["new", &title.to_string(), "--state", "todo"]);
    }
    let mut told = Vec::new();
    for delay in 0..6 {
        let mut child = anna.command(&["next"]).spawn().unwrap();
        // The attempt appears first and goes last, so this covers the whole claim.
        let start = Instant::now();
        while files(&anna.data()).iter().all(|f| !f.parent().unwrap().ends_with("attempts"))
            && start.elapsed() < Duration::from_secs(5)
            && child.try_wait().unwrap().is_none()
        {
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_millis(delay * 6));
        let _ = child.kill();
        told.extend(String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap().split(' ').next().filter(|n| !n.is_empty()).map(str::to_owned));
        told.push(anna.ok(&["next"]).split(' ').next().unwrap().to_owned());
    }
    told.sort();
    let claimed = anna.ok(&["ls", "--state", "in progress", "--json", "name"]).matches("PAY-").count();
    told.dedup();
    assert_eq!(told.len(), claimed, "claimed but never told: only {told:?}");
}

/// Subagents of Claude Code have the session ID of their parent (2.1.358, seen on 2026-12-30).
#[test]
fn is_03_is_06_subagents_with_one_session_id_never_claim_the_same_issue() {
    for kind in ["git", "sqlite"] {
        let (_world, desk) = World::new(kind);
        for title in ["One", "Two", "Three"] {
            desk.ok(&["new", title, "--state", "todo"]);
        }
        let next = || desk.command(&["next", "--json", "name"]).env("TRK_SESSION", "parent").stdout(std::process::Stdio::piped()).spawn().unwrap();
        let both = [next(), next()].map(|child| String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap());
        assert!(both.iter().all(|reply| reply.contains("PAY-")) && both[0] != both[1], "{both:?}");
        let run = |session: &str, args: &[&str]| desk.command(args).env("TRK_SESSION", session).output().unwrap();
        let again = run("parent", &["next", "1"]);
        assert!(!again.status.success(), "{again:?}");
        // One with a session of its own is protected from its siblings and its parent.
        assert!(run("child", &["next", "3"]).status.success());
        assert!(!run("parent", &["finish", "3", "Not mine"]).status.success());
        assert!(run("child", &["finish", "3", "Mine"]).status.success());
    }
}

#[test]
fn is_06_sessions_in_one_clone_do_not_write_into_each_others_runs() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    assert_eq!(session(&anna, "A", &["next"]).0, 0);
    // A person beside the agent: reading must not take away the agent's news.
    anna.ok(&["comment", "1", "stop, use the other API"]);
    anna.ok(&["show", "1"]);
    let (_, reply) = session(&anna, "A", &["note", "1", "going on"]);
    assert!(reply.contains("stop, use the other API"), "{reply}");
    anna.ok(&["release", "1"]);
    assert_eq!(session(&anna, "B", &["next"]).0, 0);
    for command in [&["note", "1", "x"][..], &["finish", "1", "done by A"], &["stuck", "1", "why"]] {
        let (code, reply) = session(&anna, "A", command);
        assert!(code == 1 && (reply.contains("no longer holds PAY-1") || reply.contains("another session")), "{reply}");
    }
    let (code, reply) = session(&anna, "C", &["finish", "1", "done by C"]);
    assert!(code == 1 && reply.contains("another session") && reply.contains("trk next PAY-1 --take-over"), "{reply}");
    // The person at the terminal may.
    assert_eq!(anna.ok(&["finish", "1", "done by hand"]), "PAY-1 Review\n");
    assert!(!anna.ok(&["show", "1"]).contains("done by A"));
}

#[test]
fn a_batch_keeps_its_parts_while_it_is_worked_on() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b", "c"] {
        anna.ok(&["new", title]);
    }
    anna.ok(&["set", "3", "--blocked-by", "2"]);
    anna.ok(&["set", "2", "--blocked-by", "1"]);
    anna.ok(&["batch", "all", "1", "2", "3", "--state", "todo"]);
    anna.ok(&["next"]);
    anna.fails(1, &["set", "1", "--parent", "none"], &["PAY-4", "anna", "trk release PAY-4"]);
    anna.fails(1, &["set", "4", "--batch", "false"], &["trk release PAY-4"]);
    // PAY-3 waits for PAY-2 and cannot be done in this batch either.
    let reply = anna.ok(&["stuck", "2", "which one?"]);
    assert!(reply.contains("PAY-2 Needs Attention\nPAY-3 Todo\n"), "{reply}");
    anna.ok(&["release", "4"]);
    anna.ok(&["answer", "2", "the first"]);
    assert_eq!(anna.ok(&["ls", "--ready"]), "PAY-4 Todo batch  all\n");
    // Dropped and wanted again: the work must be in it.
    anna.ok(&["set", "4", "--state", "canceled"]);
    anna.ok(&["set", "4", "--state", "todo"]);
    assert!(anna.ok(&["show", "4"]).contains("PAY-1 Todo  a\n"));
    // A part of a closed batch is an ordinary issue.
    anna.ok(&["set", "4", "--state", "canceled"]);
    anna.ok(&["set", "1", "--state", "todo", "--priority", "urgent"]);
    assert!(anna.ok(&["next"]).starts_with("PAY-1 In Progress"));
    anna.ok(&["set", "1", "--priority", "low"]);
}

/// CL-03 without luck: the reply cannot be delivered, so the agent never hears of the claim.
#[test]
fn cl_03_a_claim_nobody_could_read_is_given_again() {
    let (_world, anna) = World::new("sqlite");
    for title in ["a", "b"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    let mut child = anna.command(&["next"]).spawn().unwrap();
    drop(child.stdout.take());
    child.wait().unwrap();
    assert!(anna.ok(&["next"]).starts_with("PAY-1 In Progress"));
    assert!(anna.ok(&["next"]).starts_with("PAY-2 In Progress"));
}

/// Found by an agent on 2026-12-27: it could not see that a dead session still held the issue, and between `release` and `next` anybody could have claimed it.
#[test]
fn is_06_a_session_takes_over_from_a_dead_one_in_one_step() {
    let (world, anna) = World::new("server");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    session(&anna, "old", &["next"]);
    session(&anna, "old", &["note", "1", "half done", "--plan", "one", "--plan", "two", "--tick", "1", "--next", "do two"]);
    let (_, seen) = session(&anna, "new", &["show", "1"]);
    assert!(seen.ends_with("claimed by another session on this computer. If it has ended: trk next PAY-1 --take-over\n"), "{seen}");
    assert!(!session(&anna, "old", &["show", "1"]).1.contains("another session"));
    let (code, refused) = session(&anna, "new", &["finish", "1", "done"]);
    assert!(code == 1 && refused.contains("trk next PAY-1 --take-over"), "{refused}");
    let (code, taken) = session(&anna, "new", &["next", "1", "--take-over"]);
    assert!(
        code == 0 && taken.contains("half done") && taken.contains("plan 1/2") && taken.contains("next: do two") && !taken.contains("another session"),
        "{taken}"
    );
    let (code, late) = session(&anna, "old", &["finish", "1", "done"]);
    assert!(code == 1 && late.contains("Stop working on it"), "{late}");
    // On another machine nobody can know whether that session has ended.
    assert!(ben.ok(&["show", "1", "--fresh"]).contains("claimed by anna on "));
    ben.fails(1, &["next", "1", "--take-over"], &["held by anna", "trk release PAY-1"]);
    assert_eq!(session(&anna, "new", &["finish", "1", "done"]).0, 0);
}

/// A run that has ended says nothing about who holds the issue now.
#[test]
fn is_03_a_repeated_claim_does_not_hand_out_what_somebody_else_holds() {
    let (world, anna) = World::new("git");
    let ben = world.joins(&anna, "ben", "");
    anna.ok(&["new", "a", "--state", "todo"]);
    killed_before_the_reply(&world, &anna, &["next"]);
    ben.ok(&["release", "1"]);
    ben.ok(&["next", "1"]);
    let reply = anna.ok(&["next"]);
    assert!(reply.starts_with("nothing is ready"), "{reply}");
}

#[test]
fn cl_03_is_07_bu_16_repeating_an_expired_claim_records_the_end_before_reporting_it() {
    let (world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    let next = ["next", "--run", "original", "--hours", "4"];
    anna.ok(&next);
    crate::repair::tamper(&world, "issues/1", |text| {
        let mut issue: Value = serde_json::from_str(&text).unwrap();
        issue["runs"][0]["started"] = json!("2020-01-01T00:00:00Z");
        issue["runs"][0]["deadline"] = json!("2020-01-01T04:00:00Z");
        Some(issue.to_string())
    });
    for _ in 0..2 {
        let (code, reply) = anna.run(&next);
        assert!(code == 1 && reply.contains("PAY-1") && reply.contains("ended") && reply.len() <= 128, "{code} {reply}");
        let issue: Value = serde_json::from_str(&anna.ok(&["show", "1", "--fresh", "--json", "state,runs,comments"])).unwrap();
        assert_eq!(issue["state"], "Needs Attention", "{issue}");
        assert_eq!(issue["runs"][0]["end"], "expired");
        assert_eq!(issue["comments"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn cl_03_is_03_an_interrupted_claim_keeps_its_identity_after_closure() {
    for explicit in [false, true] {
        let (_world, anna) = World::new("sqlite");
        for title in ["a", "b"] {
            anna.ok(&["new", title, "--state", "todo"]);
        }
        let next = if explicit { &["next", "--run", "original"][..] } else { &["next"] };
        crate::retry::unread(&anna, next);
        anna.ok(&["release", "1"]);
        anna.ok(&["set", "1", "--state", "done"]);
        if explicit {
            anna.fails(1, next, &["PAY-1", "ended"]);
            anna.fails(1, next, &["PAY-1", "ended"]);
            anna.ok(&["next", "2"]);
        } else {
            assert!(anna.ok(next).starts_with("PAY-2 In Progress"));
        }
        let rows: Value = serde_json::from_str(&anna.ok(&["show", "1", "2", "--json", "runs"])).unwrap();
        let runs = |i: usize| rows[i]["runs"].as_array().unwrap();
        assert_eq!((runs(0).len(), runs(1).len()), (1, 1));
        assert_ne!(runs(0)[0]["id"], runs(1)[0]["id"]);
    }
}

#[test]
fn is_06_cl_30_only_the_last_claim_a_session_saw_can_be_replaced() {
    for read in [&["impact", "1"][..], &["impact", "1", "--json"], &["show", "1", "--json", "runs"], &["next", "1"]] {
        let (_world, anna) = World::new("sqlite");
        anna.ok(&["new", "Refund", "--state", "todo"]);
        assert_eq!(session(&anna, "first", &["next"]).0, 0);
        let (code, receipt) = session(&anna, "observer", read);
        assert!(code == i32::from(read[0] == "next") && receipt.contains("anna"), "{read:?} {receipt}");
        assert_eq!(session(&anna, "second", &["next", "1", "--take-over"]).0, 0);
        let (code, refused) = session(&anna, "observer", &["next", "1", "--take-over"]);
        assert!(code == 1 && refused.contains("another session has claimed PAY-1 since"), "{read:?} {refused}");
        assert_eq!(session(&anna, "second", &["note", "1", "Still working"]).0, 0);
    }
}

#[test]
fn is_06_cl_27_a_lost_takeover_refusal_cannot_authorize_the_repeat() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Refund", "--state", "todo"]);
    assert_eq!(session(&anna, "a", &["next"]).0, 0);
    assert_eq!(session(&anna, "c", &["show", "1"]).0, 0);
    let take = ["next", "1", "--take-over"];
    assert_eq!(session(&anna, "b", &take).0, 0);
    let writer = crate::kit::unreadable();
    let lost = anna.command(&take).env("TRK_SESSION", "c").stderr(writer.try_clone().unwrap()).stdout(writer).output().unwrap();
    assert_eq!(lost.status.code(), Some(1));
    let (code, refused) = session(&anna, "c", &take);
    assert!(code == 1 && refused.contains("another session has claimed PAY-1 since"), "{refused}");
    assert_eq!(session(&anna, "b", &["note", "1", "Still working"]).0, 0);
    assert_eq!(session(&anna, "c", &take).0, 0);
}

#[test]
fn is_06_only_the_session_one_was_told_about_is_replaced() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a", "--state", "todo"]);
    session(&anna, "A", &["next"]);
    for id in ["B", "C"] {
        assert!(session(&anna, id, &["show", "1"]).1.contains("--take-over"));
    }
    let (code, reply) = session(&anna, "B", &["next", "1", "--take-over"]);
    assert!(code == 0 && reply.contains("taken over from the session that claimed it"), "{reply}");
    let (code, reply) = session(&anna, "C", &["next", "1", "--take-over"]);
    assert!(code == 1 && reply.contains("another session has claimed PAY-1 since") && reply.contains("repeat"), "{reply}");
    assert_eq!(session(&anna, "B", &["note", "1", "still mine"]).0, 0);
    // B itself broke off and goes on. It was told about A, but the claim is its own.
    let (code, reply) = session(&anna, "B", &["next", "1", "--take-over"]);
    assert!(code == 0 && reply.contains("still mine"), "{reply}");
    // C knows about B's claim now, but not about its latest.
    assert_eq!(session(&anna, "C", &["next", "1", "--take-over"]).0, 1);
    assert_eq!(session(&anna, "C", &["next", "1", "--take-over"]).0, 0);
}

#[test]
fn is_06_an_interrupted_claim_can_be_taken_over_in_the_same_clone() {
    let (world, anna) = World::new("git");
    anna.ok(&["new", "a", "--state", "todo"]);
    let mut next = anna.command(&["next"]);
    next.env("TRK_SESSION", "A");
    killed(&world, next);
    let (_, shown) = session(&anna, "B", &["show", "1", "--fresh"]);
    assert!(shown.contains("trk next PAY-1 --take-over"), "{shown}");
    let (code, reply) = session(&anna, "B", &["next", "1", "--take-over"]);
    assert_eq!(code, 0, "{reply}");
    assert!(session(&anna, "A", &["next"]).1.starts_with("nothing is ready"));
    assert_eq!(session(&anna, "B", &["finish", "1", "done"]).0, 0);
}

/// The evaluation of 0.2.0 on 2027-01-01 could not tell whether an issue with a finished blocker may start.
#[test]
fn cl_81_a_finished_blocker_blocks_no_longer_and_several_claims_come_with_their_whole_handover() {
    let (_world, claude) = World::new("sqlite");
    claude.ok(&["new", "a", "--state", "todo", "--criterion", "x", "--criterion", "y"]);
    claude.ok(&["new", "b", "--state", "todo", "--blocked-by", "1"]);
    claude.ok(&["new", "c", "--state", "todo", "--blocked-by", "1", "--criterion", "z"]);
    assert!(claude.ok(&["show", "2"]).contains("\nblocked by PAY-1 Todo\n"));
    claude.ok(&["new", "d", "--state", "todo"]);
    claude.ok(&["set", "2", "--blocked-by", "4"]);
    claude.ok(&["set", "1", "--state", "done", "--met", "1,2"]);
    assert!(claude.ok(&["show", "2"]).contains("\nblocked by PAY-4 Todo; was blocked by PAY-1 Done\n"), "{}", claude.ok(&["show", "2"]));
    claude.ok(&["set", "4", "--state", "done"]);
    assert!(claude.ok(&["impact", "2"]).starts_with("PAY-2 ready"));
    let claimed = claude.ok(&["next", "2", "3"]);
    assert!(claimed.contains("\nwas blocked by PAY-1 Done, PAY-4 Done\n") && !claimed.contains("\nblocked by"), "{claimed}");
    assert!(claimed.contains(r#"[{"id":2,"summary":"..."},{"id":3,"summary":"...","met":[1]}]"#), "{claimed}");
    // Whoever has checked everything can send it as it is, also with points that every issue has to meet.
    claude.at(claude.folder.clone(), claude.home.clone()).person().ok(&["points", "--add", "Tests pass"]);
    let claimed = claude.ok(&["next", "2", "3"]);
    let (request, _) = claimed.split_once("echo '").unwrap().1.split_once('\'').unwrap();
    fs::write(claude.folder.join("done.json"), request).unwrap();
    assert_eq!(claude.ok(&["finish-many", "done.json"]), "PAY-2 Review\nPAY-3 Review\n", "{request}");
}

/// Two agents in Codex recorded what a person had asked for and were refused when they wanted to start it (2027-01-01).
#[test]
fn cl_74_an_idea_that_a_person_wants_now_starts_with_the_command_from_the_refusal() {
    let (_world, claude) = World::new("sqlite");
    claude.ok(&["new", "a", "--criterion", "b"]);
    claude.fails(1, &["next", "1"], &["PAY-1 is in Backlog, for later", "trk set PAY-1 --state todo && trk next PAY-1"]);
    claude.ok(&["set", "PAY-1", "--state", "todo"]);
    assert!(claude.ok(&["next", "PAY-1"]).starts_with("PAY-1 In Progress"));
}

/// An agent that is taken for a person could decide what only a person may.
#[test]
fn cl_79_an_agent_that_names_itself_is_no_person() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "a"]);
    let cases: &[(&[(&str, &str)], &str)] = &[
        (&[("CLAUDECODE", "1"), ("AI_AGENT", "claude-code_2-1-358_agent")], "anna (claude)"),
        (&[("CODEX_THREAD_ID", "t1")], "anna (codex)"),
        (&[("GEMINI_CLI", "1")], "anna (gemini)"),
        (&[("CURSOR_AGENT", "1")], "anna (cursor)"),
        (&[("OPENCODE", "1")], "anna (opencode)"),
        (&[("COPILOT_CLI", "1")], "anna (copilot)"),
        (&[("AI_AGENT", "amp")], "anna (amp)"),
        (&[("AI_AGENT", "my-tool_1.2")], "anna (my-tool)"),
        (&[("AI_AGENT", "0")], "anna"),
        (&[("AI_AGENT", "off")], "anna"),
        (&[("AI_AGENT", "None")], "anna"),
        // It says that it is one, and not which.
        (&[("AI_AGENT", "1")], "anna (agent)"),
        (&[("AI_AGENT", "true"), ("GEMINI_CLI", "1")], "anna (gemini)"),
        (&[], "anna"),
        // Whoever sets TRK_AGENT decides, also that it is a person.
        (&[("TRK_AGENT", "aider"), ("GEMINI_CLI", "1")], "anna (aider)"),
        (&[("TRK_AGENT", ""), ("GEMINI_CLI", "1")], "anna"),
    ];
    for (i, (variables, _)) in cases.iter().enumerate() {
        let mut command = anna.command(&["comment", "1", &format!("case {i}")]);
        assert!(command.env_remove("TRK_AGENT").envs(variables.iter().copied()).output().unwrap().status.success());
    }
    let said: Value = serde_json::from_str(&anna.ok(&["show", "1", "--json", "comments"])).unwrap();
    for (comment, (variables, by)) in said["comments"].as_array().unwrap().iter().zip(cases) {
        assert_eq!(comment["by"], *by, "{variables:?}");
    }
}

#[test]
fn bu_24_reporting_cannot_reassign_or_damage_a_claim() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Check", "--state", "todo"]);
    let claim = ["next", "--run", "manual", "--hours", "4", "--json", "name"];
    let receipt = anna.ok(&claim);
    let before = anna.ok(&["show", "1", "--json", "runs"]);
    let report = |facts: &str| anna.run(&["record", "1", "--run", "manual", "--facts", facts, "--minutes-left", "30"]);
    let (code, bad) = report(r#"{"id":"other","model":"small"}"#);
    assert!(code == 1 && bad.contains("id") && bad.contains("--facts") && bad.len() <= 128, "{code}: {bad}");
    assert_eq!(anna.ok(&["show", "1", "--fresh", "--json", "runs"]), before);
    for changes in [
        r#"{"added":["x"]}"#,
        r#"{"since":"1","added":"x"}"#,
        r#"{"since":"1","renamed":[["x"]]}"#,
        r#"{"since":"1","planned":[]}"#,
        r#"{"unknown":"x","added":[]}"#,
    ] {
        let (code, bad) = report(&format!(r#"{{"changes":{changes}}}"#));
        assert!(code == 1 && bad.contains("--facts changes"), "{code}: {bad}");
    }
    assert_eq!(anna.ok(&["show", "1", "--fresh", "--json", "runs"]), before);
    let (code, good) = report(r#"{"model":"small","messages":1}"#);
    assert!(code == 0 && good == "1 run recorded\n", "{code}: {good}");
    assert_eq!(anna.ok(&claim), receipt);
    let after: Value = serde_json::from_str(&anna.ok(&["show", "1", "--fresh", "--json", "runs"])).unwrap();
    assert_eq!(after["runs"].as_array().unwrap().len(), 1);
    assert_eq!(after["runs"][0]["id"], "manual");
    assert_eq!(after["runs"][0]["messages"], 1);
    assert_ne!(after["runs"][0]["deadline"], serde_json::from_str::<Value>(&before).unwrap()["runs"][0]["deadline"]);
}

#[test]
fn bu_24_out_of_range_claims_and_extensions_have_no_side_effects() {
    let (_world, anna) = World::new("sqlite");
    anna.ok(&["new", "Check", "--state", "todo"]);
    for hours in ["100000000", "18446744073709551615"] {
        anna.fails(2, &["next", "--run", "manual", "--hours", hours], &["--hours", "9999"]);
    }
    assert!(anna.ok(&["ls", "--ready"]).contains("PAY-1 Todo"));
    let claim = ["next", "--run", "manual", "--hours", "4", "--json", "name"];
    let receipt = anna.ok(&claim);
    let before = anna.ok(&["show", "1", "--json", "runs"]);
    for minutes in ["6000000000", "18446744073709551615"] {
        let (code, reply) = anna.run(&["record", "1", "--run", "manual", "--minutes-left", minutes]);
        assert!(code == 2 && reply.contains("--minutes-left") && reply.contains("9999") && reply.len() <= 128, "{code}: {reply}");
    }
    assert_eq!(anna.ok(&["show", "1", "--fresh", "--json", "runs"]), before);
    assert_eq!(anna.ok(&claim), receipt);
}

#[test]
fn sc_04_bu_25_a_lost_claim_can_be_recovered_after_a_different_selection() {
    let (world, anna) = World::new("git");
    anna.ok(&["label", "db", "ui", "cli"]);
    for labels in ["db,cli", "db,cli", "ui"] {
        anna.ok(&["new", labels, "--state", "todo", "--label", labels]);
    }
    killed_before_the_reply(&world, &anna, &["next", "--label", "db,cli"]);
    assert!(anna.ok(&["next", "--label", "ui"]).starts_with("PAY-3 In Progress"));
    let recovered = anna.ok(&["next", "--label", "CLI", "--label", "db,cli", "--json", "name"]);
    assert_eq!(recovered.trim(), r#"{"name":"PAY-1"}"#);
    assert_eq!(anna.ok(&["ls", "--ready", "--json", "name"]).trim(), r#"[{"name":"PAY-2"}]"#);
}

#[test]
fn bu_27_totals_keep_the_exact_limit_and_do_not_wrap_an_overflowing_dimension() {
    let (_w, d) = World::new("sqlite");
    let stats = || {
        let text = d.ok(&["stats", "--json"]);
        assert!(text.len() <= 320, "{text}");
        serde_json::from_str::<Value>(&text).unwrap()
    };
    d.ok(&["label", "one", "two"]);
    for (n, label, input) in [("1", "one", u64::MAX), ("2", "two", 2)] {
        d.ok(&["new", label, "--label", label, "--state", "todo"]);
        d.ok(&["next", "--run", label, "--hours", "1"]);
        let counts = json!({"tokens":{"input":input,"cached":1_u64<<63,"output":5}});
        d.ok(&["record", n, "--run", label, "--facts", &counts.to_string()]);
        d.ok(&["finish", n, "Recorded"]);
        if n == "1" {
            assert_eq!(stats()["tokens"], counts["tokens"]);
        }
    }
    d.ok(&["new", "Unreported", "--state", "todo"]);
    d.ok(&["next"]);
    d.ok(&["finish", "3", "No report"]);
    let sum = stats();
    assert_eq!(sum["tokens"], json!({"input":"overflow","cached":"overflow","output":10}));
    assert_eq!(sum["runs_without_tokens"], 1);
    let response = d.ok(&["stats"]);
    assert!(
        response.contains("overflow input, overflow cached input, 10 output") && response.contains("unknown for 1 of 3 runs") && response.len() <= 340,
        "{response}"
    );
    assert!(d.ok(&["stats", "--markdown"]).contains("overflow input"));
    let groups: Value = serde_json::from_str(&d.ok(&["stats", "--by", "label", "--json"])).unwrap();
    let first = groups.as_array().unwrap().iter().find(|row| row["name"] == "one").unwrap();
    assert_eq!(first["tokens"]["input"], u64::MAX);
}

/// A new session goes on with everything an ended one held. It knows the issues, so they are not printed again.
#[test]
fn cl_49_bu_56_several_named_issues_are_claimed_together_or_not_at_all() {
    for kind in ["git", "sqlite"] {
        let (world, anna) = World::new(kind);
        let publications =
            || if kind == "git" { git(&world.root.0.join("remote.git"), &["rev-list", "--count", "trk"]).trim().parse::<u32>().unwrap() } else { 0 };
        for title in ["Refund", "Export", "Receipt", "Later"] {
            anna.ok(&["new", title, "--state", "todo", "--criterion", "Shows EUR"]);
        }
        // What waits only for another one of them is no obstacle.
        anna.ok(&["set", "2", "--blocked-by", "1"]);
        anna.ok(&["set", "4", "--blocked-by", "3"]);
        let runs = |id: &str| serde_json::from_str::<Value>(&anna.ok(&["show", id, "--json", "runs"])).unwrap()["runs"].as_array().unwrap().len();
        let before = publications();
        anna.fails(1, &["next", "1", "2", "4"], &["nothing was claimed", "PAY-4", "PAY-3"]);
        assert_eq!((runs("1"), runs("2"), publications()), (0, 0, before));
        let reply = anna.ok(&["next", "1", "2", "3", "2"]);
        assert!(["Refund", "Export", "Receipt"].iter().all(|title| reply.matches(title).count() == 1), "{reply}");
        assert!(reply.contains("trk finish-many -"), "{reply}");
        anna.fails(2, &["next", "1", "2", "--json", "name"], &["trk show 1 2 --json name"]);
        assert_eq!(publications(), before + u32::from(kind == "git"));
        // Said again it shows them again and claims nothing new.
        anna.ok(&["next", "1", "2", "3"]);
        assert_eq!((runs("1"), runs("3"), publications()), (1, 1, before + u32::from(kind == "git")));
        // They count as read, so the handover needs no further look.
        let entries = [1, 2, 3].map(|n| json!({"id": n, "summary": "Done", "met": [1]}));
        let handover = json!({ "issues": entries });
        fs::write(anna.folder.join("handover.json"), handover.to_string()).unwrap();
        anna.ok(&["finish-many", "handover.json"]);
        anna.fails(2, &["next", "1", "2", "--json", "name"], &["several IDs"]);
    }
}

#[test]
fn cl_39_bu_45_several_claims_are_taken_over_together_or_not_at_all() {
    for kind in ["git", "sqlite"] {
        let (world, anna) = World::new(kind);
        let ben = world.joins(&anna, "ben", "");
        for title in ["One", "Two", "Three", "Four", "Five"] {
            anna.ok(&["new", title, "--description", "Print EUR", "--criterion", "EUR", "--state", "todo"]);
        }
        for id in ["1", "2", "3"] {
            assert_eq!(session(&anna, "old", &["next", id]).0, 0);
        }
        session(&ben, "ben", &["next", "4"]);
        let runs = || anna.ok(&["show", "1", "2", "3", "--fresh", "--json", "number,state,runs"]);
        let before = runs();
        // On one machine everybody shares the clone, so this is then the claim of another session.
        let foreign = if kind == "git" { "held by ben" } else { "claimed by other sessions" };
        for (last, reason) in [("4", foreign), ("5", "PAY-5 is not claimed")] {
            let (code, refusal) = session(&anna, "new", &["next", "1", "2", last, "--take-over"]);
            assert!(code == 1 && refusal.contains(reason) && refusal.len() <= 224, "{} {refusal}", refusal.len());
        }
        assert_eq!(runs(), before);

        session(&anna, "new", &["show", "1"]);
        ben.ok(&["show", "1", "--fresh"]);
        ben.ok(&["set", "1", "--description", "Print USD"]);
        let take = ["next", "1", "2,3", "--take-over"];
        let output = anna.command(&take).env("TRK_SESSION", "new").stdout(std::process::Stdio::null()).output().unwrap();
        assert!(output.status.success());
        let after = runs();
        assert_ne!(after, before);
        assert_eq!(session(&anna, "new", &take), (0, "PAY-1, PAY-2, PAY-3 taken over\n".into()));
        assert_eq!(runs(), after, "a repetition takes nothing again");
        assert_eq!(session(&anna, "old", &["note", "2", "Late"]).0, 1);
        assert_eq!(session(&anna, "new", &["finish", "1", "Prints EUR", "--met", "1"]).0, 1, "the description has changed since it was read");
        assert!(anna.ok(&["ls", "--state", "in-progress"]).contains("PAY-1 "));
        assert_eq!(session(&anna, "new", &["note", "2", "Goes on"]).0, 0);
    }
}

/// Of several sessions one may still be at work, so its claims are named once before anybody can call them ended.
#[test]
fn cl_39_claims_of_different_sessions_are_named_before_they_are_replaced() {
    let (_world, anna) = World::new("sqlite");
    for title in ["One", "Two", "Three"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    for id in ["1", "2", "3"] {
        assert_eq!(session(&anna, "old", &["next", id]).0, 0);
    }
    assert_eq!(session(&anna, "busy", &["next", "1", "--take-over"]).0, 0);
    let take = ["next", "1", "2", "3", "--take-over"];
    let (code, refusal) = session(&anna, "new", &take);
    assert!(code == 1 && ["PAY-1 at", "PAY-2 at", "PAY-3 at"].iter().all(|part| refusal.contains(part)) && refusal.len() <= 224, "{refusal}");
    assert_eq!(session(&anna, "busy", &["note", "1", "Still here"]).0, 0);
    // A claim made since then is again unknown, and the others are not taken without it.
    assert_eq!(session(&anna, "third", &["next", "1", "--take-over"]).0, 0);
    let (code, refusal) = session(&anna, "new", &take);
    assert!(code == 1 && refusal.contains("PAY-1 at") && !refusal.contains("PAY-2"), "{refusal}");
    assert_eq!(session(&anna, "new", &take), (0, "PAY-1, PAY-2, PAY-3 taken over\n".into()));
    // An earlier single take-over by somebody else and back again never reuses a run.
    assert_eq!(session(&anna, "busy", &["next", "1", "--take-over"]).0, 0);
    let (code, _) = session(&anna, "new", &take);
    assert_eq!((code, session(&anna, "new", &take).0), (1, 0));
    assert_eq!(session(&anna, "new", &["note", "1", "Goes on"]).0, 0);
    anna.ok(&["set", "1", "--state", "done"]);
    let (code, refusal) = session(&anna, "new", &take);
    assert!(code == 1 && refusal.contains("PAY-1 is in Done") && refusal.contains("Nothing was changed"), "{refusal}");
}

/// Whoever is asked for work now needed `trk new` and `trk next`, two calls and two pushes (evaluation of 0.2.0, 2027-01-01).
#[test]
fn cl_82_bu_81_an_issue_is_created_and_claimed_in_one_change() {
    let (_world, desk) = World::new("sqlite");
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["points", "--add", "Tests pass"]);
    let (_, reply) = desk.run(&["new", "Refund", "--claim", "--description", "Discounts", "--criterion", "EUR", "--criterion", "USD"]);
    // What the agent has just written is not repeated, and what it cannot know is said.
    assert!(reply.starts_with("PAY-1 In Progress anna  Refund\n") && reply.contains("2 \"done when\" points") && reply.contains("P1 Tests pass"), "{reply}");
    assert!(!reply.contains("EUR") && !reply.contains("Discounts") && reply.len() <= 130, "{} {reply}", reply.len());
    let issue: Value = serde_json::from_str(&desk.ok(&["show", "1", "--json", "state,runs,history"])).unwrap();
    assert_eq!((issue["state"].as_str(), issue["runs"].as_array().map(Vec::len)), (Some("In Progress"), Some(1)), "{issue}");
    assert_eq!(desk.ok(&["finish", "1", "Done", "--met", "1,2,P1"]).lines().next(), Some("PAY-1 Review"));
    // The same with --state todo, which the instructions have shown until now.
    assert!(desk.ok(&["new", "Export", "--state", "todo", "--claim", "--criterion", "CSV"]).starts_with("PAY-2 In Progress"));
    assert!(desk.ok(&["new", "No point", "--claim"]).contains("No \"done when\" point yet"));
    // What a template brings has to be read before it can be confirmed.
    std::fs::write(desk.folder.join("bug.json"), r#"{"issue":{"description":"Say what happens","criteria":["A test fails without the fix"]}}"#).unwrap();
    desk.at(desk.folder.clone(), desk.home.clone()).person().ok(&["template", "bug", "--define", "bug.json"]);
    let reply = desk.ok(&["new", "Crash", "--claim", "--template", "bug"]);
    assert!(reply.contains("In Progress") && reply.contains("Say what happens") && reply.contains("[ ]1 A test fails without the fix"), "{reply}");
    desk.ok(&["doctor"]);
}

#[test]
fn cl_82_what_cannot_be_claimed_is_not_created_either() {
    let (_world, desk) = World::new("sqlite");
    let person = desk.at(desk.folder.clone(), desk.home.clone()).person();
    person.ok(&["settings", "--add-member", "ben"]);
    desk.ok(&["new", "First", "--state", "todo"]);
    for (options, reason) in
        [(&["--blocked-by", "1"][..], "blocked by PAY-1"), (&["--assignee", "ben"], "assigned to ben"), (&["--state", "backlog"], "in Backlog")]
    {
        let words: Vec<&str> = ["new", "Second", "--claim"].iter().chain(options).copied().collect();
        // No advice with the number of an issue that does not exist.
        let (code, reply) = desk.run(&words);
        assert!(code == 1 && reply.contains(reason) && reply.contains("nothing was created") && !reply.contains("PAY-2"), "{reply}");
    }
    desk.fails(2, &["new", "Second", "--claim", "--draft"], &["--draft"]);
    desk.fails(2, &["new", "Second", "--claim", "--children", "1"], &["--children"]);
    // Where somebody decides first what agents find, no option goes round that.
    person.ok(&["state", "Triage", "--category", "backlog", "--next", "person", "--first-for", "agents"]);
    for state in [&[][..], &["--state", "todo"]] {
        let words: Vec<&str> = ["new", "Second", "--claim"].iter().chain(state).copied().collect();
        desk.fails(1, &words, &["nothing was created", "Triage", "without --claim"]);
    }
    assert_eq!(serde_json::from_str::<Value>(&desk.ok(&["ls", "--all", "--json", "number"])).unwrap(), serde_json::json!([{"number": 1}]));
    assert!(person.ok(&["new", "By hand", "--claim"]).starts_with("PAY-2 In Progress"));
}

#[test]
fn cl_82_a_lost_reply_neither_creates_nor_claims_twice() {
    let (_world, desk) = World::new("sqlite");
    let words = ["new", "Refund", "--claim", "--criterion", "EUR"];
    // Nobody reads the reply, so the command does not know that it has arrived.
    for _ in 0..2 {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        desk.command(&words).stdout(writer).status().unwrap();
    }
    assert!(desk.ok(&words).starts_with("PAY-1 In Progress anna  Refund"));
    let rows: Value = serde_json::from_str(&desk.ok(&["ls", "--all", "--json", "number,runs"])).unwrap();
    assert_eq!((rows.as_array().unwrap().len(), rows[0]["runs"].as_array().unwrap().len()), (1, 1), "{rows}");
    // Once it has arrived, the same words are a new wish.
    assert!(desk.ok(&words).starts_with("PAY-2 In Progress"));
}

/// CL-84, BU-88: a session that had forgotten its issue got a second one and heard nothing of the first (2027-01-02).
#[test]
fn cl_84_bu_88_a_session_that_claims_again_is_told_what_it_still_holds() {
    let (_world, anna) = World::new("sqlite");
    for title in ["Round", "Export", "Print"] {
        anna.ok(&["new", title, "--state", "todo"]);
    }
    assert!(!session(&anna, "A", &["next"]).1.contains("still hold"));
    // Another session holds nothing else, and whoever names an issue knows what they do.
    assert!(!session(&anna, "B", &["next"]).1.contains("still hold"));
    let (_, second) = session(&anna, "A", &["next"]);
    let line = second.lines().last().unwrap();
    assert_eq!(line, "you still hold PAY-1: trk show PAY-1");
    assert!(line.len() <= 80);
    let (_, none) = session(&anna, "A", &["next"]);
    assert!(none.starts_with("nothing is ready") && none.ends_with("\nyou still hold PAY-1 and 1 more: trk ls --session\n"), "{none}");
    anna.ok(&["new", "Late", "--state", "todo"]);
    let (_, claimed) = session(&anna, "A", &["next", "--json", "number"]);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&claimed).unwrap(), serde_json::json!({ "number": 4, "holds": ["PAY-1", "PAY-3"] }));
    let (_, none) = session(&anna, "A", &["next", "--json", "number"]);
    assert_eq!(serde_json::from_str::<serde_json::Value>(&none).unwrap()["holds"], serde_json::json!(["PAY-1", "PAY-3", "PAY-4"]));
    anna.ok(&["new", "Named", "--state", "todo"]);
    assert!(!session(&anna, "A", &["next", "5"]).1.contains("still hold"));
}
