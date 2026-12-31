"""Offline checks for the two clients. No provider sessions or credentials are needed."""

from contextlib import redirect_stdout
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
agent_test = runpy.run_path(ROOT / "scripts/agent-test.py")


def tokens(session, agent):
    measurements = agent_test["measure_session"](session, agent)
    del measurements["attempt_id"]
    return measurements


class AgentTools(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()

    def test_AT_01_only_the_root_supplies_project_instructions(self):
        self.assertEqual(os.readlink(ROOT / "AGENTS.md"), "CLAUDE.md")
        self.assertFalse(any(p.name.lower() == "agents.md" for p in (ROOT / "src/cli").iterdir()))

    def hook(self, config, event):
        group, = json.loads((ROOT / config).read_text())["hooks"][event["hook_event_name"]]
        self.assertRegex(event.get("source", "Bash"), group["matcher"])
        handler, = group["hooks"]
        env = dict(os.environ, CLAUDE_PROJECT_DIR=str(ROOT), TMPDIR=str(self.root),
                   PATH=f"{self.root}:{os.environ['PATH']}")
        return subprocess.check_output(["sh", "-c", handler["command"]], input=json.dumps(event),
                                       cwd=self.root / "sub", text=True, env=env)

    def checkout(self):
        subprocess.run(["git", "init", "-q", self.root], check=True)
        (self.root / "sub").mkdir()
        for name in ("scripts", "CLAUDE.md"):
            (self.root / name).symlink_to(ROOT / name)

    def test_AT_02_refresh_remote_guidance_from_a_subdirectory(self):
        self.checkout()
        rule, = (line for line in (ROOT / "CLAUDE.md").read_text().splitlines() if "private remote" in line)
        for source in ("resume", "compact", "fork"):
            self.assertEqual(self.hook(".codex/hooks.json", {"hook_event_name": "SessionStart", "source": source}).strip(), rule)

    def test_AT_03_clients_measure_only_their_own_scratch_and_throttle_warnings(self):
        self.checkout()
        du = self.root / "du"
        du.write_text('#!/bin/sh\nprintf "513024\\t%s\\n" "$2"\n')
        du.chmod(0o755)
        for config, name in ((".claude/settings.json", "claude"), (".codex/hooks.json", "target/scratch")):
            with self.subTest(config=config):
                folder = self.root / name
                event = dict(session_id=folder.name, hook_event_name="PostToolUse", tool_name="Bash")
                if name == "claude":
                    event["scratchpad_dir"] = str(folder)
                self.assertEqual(self.hook(config, event), "")
                folder.mkdir(parents=True)
                (folder / "large").touch()
                warning = json.loads(self.hook(config, event))
                self.assertIn(str(folder), warning["systemMessage"])
                self.assertIn("large 501 MB", warning["hookSpecificOutput"]["additionalContext"])
                self.assertEqual(self.hook(config, event), "")

    def session(self, *events):
        session = self.root / "session.jsonl"
        session.write_text("".join(json.dumps(e) + "\n" for e in events))
        return session

    def test_AT_04_codex_uses_last_cumulative_total_or_completed_turns(self):
        def usage(n):
            return dict(input_tokens=n, cached_input_tokens=5, output_tokens=2)

        def snapshot(n):
            return dict(type="event_msg", payload=dict(type="token_count", info=dict(total_token_usage=usage(n))))

        rollout = self.session(snapshot(9), snapshot(15), snapshot(15))
        self.assertEqual(tokens(rollout, "codex"), dict(new=10, cached=5, output=2))
        turns = self.session(*(dict(type="turn.completed", usage=usage(n)) for n in (9, 15)))
        self.assertEqual(tokens(turns, "codex"), dict(new=14, cached=10, output=4))

    def test_AT_04_claude_counts_each_message_once_including_uncached_input(self):
        usage = dict(input_tokens=2, cache_creation_input_tokens=8, cache_read_input_tokens=5, output_tokens=2)
        event = dict(message=dict(id="reply", usage=usage))
        data = tokens(self.session(event, event), "claude")
        self.assertEqual(data, dict(new=10, cached=5, output=2, requests=1))

    def test_AT_04_missing_or_mismatched_usage_cannot_be_saved_as_zero(self):
        for event in ({}, dict(type="turn.completed", usage={"output_tokens": 1}),
                      dict(message=dict(id="m", usage=dict(input_tokens=4, output_tokens=1)))):
            with self.assertRaisesRegex(SystemExit, "usage"):
                tokens(self.session(event), "codex")
        with self.assertRaisesRegex(SystemExit, "usage"):
            tokens(self.session({}), "claude")

    def test_AT_06_tools_count_attempts_once_even_when_they_fail(self):
        usage = dict(input_tokens=8, cached_input_tokens=5, output_tokens=2)
        snapshot = dict(type="event_msg", payload=dict(type="token_count", info=dict(total_token_usage=usage)))
        call = dict(type="response_item", payload=dict(type="function_call", call_id="a"))
        patch = dict(type="response_item", payload=dict(type="custom_tool_call", call_id="b"))
        reply = dict(type="response_item", payload=dict(type="function_call_output", call_id="a"))
        rollout = self.session(call, call, reply, patch, snapshot)
        self.assertEqual(tokens(rollout, "codex"), dict(new=3, cached=5, output=2, tool_calls=2))
        shell = dict(type="command_execution", id="a")
        failed = dict(type="item.completed", item=dict(shell, exit_code=1))
        stream = self.session(dict(type="item.started", item=shell), failed,
                              dict(type="item.completed", item=dict(type="agent_message", id="b")),
                              dict(type="item.completed", item=dict(type="mcp_tool_call", id="c")),
                              dict(type="turn.completed", usage=usage))
        self.assertEqual(tokens(stream, "codex")["tool_calls"], 2)
        message = dict(id="m", usage=dict(input_tokens=1, cache_creation_input_tokens=0, cache_read_input_tokens=0, output_tokens=2),
                       content=[dict(type="tool_use", id="a"), dict(type="tool_use", id="b")])
        event = dict(type="assistant", message=message)
        self.assertEqual(tokens(self.session(event, event), "claude"), dict(new=1, cached=0, output=2, requests=1, tool_calls=2))
        unidentified = dict(type="response_item", payload=dict(type="function_call"))
        self.assertNotIn("tool_calls", tokens(self.session(snapshot, call, unidentified), "codex"))

    def test_AT_07_budget_counts_cached_tokens_once_and_rejects_missing_evidence(self):
        check = agent_test["cost_failures"]
        report = dict(new=3, cached=5, output=2, tool_calls=2, calls=4)
        self.assertEqual(check(report, 10, 2), [])
        self.assertEqual(len(check(report, 9, 1)), 2)
        self.assertEqual(len(check(dict(calls=1), 10, 2)), 2)
        self.assertEqual(check({}, None, None), [])

    def test_AT_07_report_requires_both_correct_work_and_affordable_cost(self):
        (self.root / "about.json").write_text(json.dumps(dict(scenario="start", instructions=10, agent="codex")))
        (self.root / "calls.log").write_text("0\t12\tnext\n0\t13\tfinish 1\n")
        usage = dict(input_tokens=8, cached_input_tokens=5, output_tokens=2)
        session = self.session(dict(type="item.completed", item=dict(type="command_execution", id="cmd")),
                               dict(type="turn.completed", usage=usage))
        for problems, limit, calls in [([], 10, 1), ([], 9, 1), ([], 10, 0), (["wrong state"], 10, 1)]:
            args = agent_test["parser"].parse_args(["report", str(self.root), "--session", str(session),
                                                   "--max-tokens", str(limit), "--max-tool-calls", str(calls)])
            out = io.StringIO()
            over = limit < 10 or calls < 1
            with patch.dict(args.do.__globals__, wrong=lambda *_: problems), redirect_stdout(out):
                if over or problems:
                    with self.assertRaises(SystemExit) as result:
                        args.do(args)
                    self.assertEqual(result.exception.code, 1)
                else:
                    args.do(args)
            row = json.loads(out.getvalue())
            self.assertEqual(row["correct"], not problems)
            self.assertEqual(bool(row["cost_failures"]), over)
            self.assertEqual((row["calls"], row["tool_calls"]), (2, 1))

    def test_AT_08_claude_counts_payload_and_envelope_bytes_once(self):
        usage = dict(input_tokens=2, cache_creation_input_tokens=0, cache_read_input_tokens=1, output_tokens=3)
        call = dict(type="tool_use", id="é", name="Bash", input={"command": "été"})
        result = dict(type="tool_result", tool_use_id="é", content="Échec\n", is_error=True)
        assistant = dict(type="assistant", message=dict(id="reply", usage=usage, content=[call]))
        user = dict(type="user", message=dict(content=[result]))
        data = tokens(self.session(assistant, assistant, user, user), "claude")
        self.assertEqual(data["requests"], 1)
        self.assertEqual(data["tool_calls"], 1)
        self.assertEqual(data["tool_argument_bytes"], len('{"command":"été"}'.encode()))
        self.assertEqual(data["tool_result_bytes"], len("Échec\n".encode()))
        envelope = '{"id":"é","input":,"name":"Bash","type":"tool_use"}'
        envelope += '{"content":"\\n","is_error":true,"tool_use_id":"é","type":"tool_result"}'
        self.assertEqual(data["tool_envelope_bytes"], len(envelope.encode()) - len("\n".encode()))

        incomplete = tokens(self.session(assistant), "claude")
        self.assertEqual(incomplete["tool_argument_bytes"], data["tool_argument_bytes"])
        self.assertNotIn("tool_result_bytes", incomplete)
        self.assertNotIn("tool_envelope_bytes", incomplete)

    def test_AT_08_shell_loop_mixed_git_and_retry_use_provider_attempt_ids(self):
        def item(kind, identifier, **fields):
            return dict(type="response_item", payload=dict(type=kind, call_id=identifier, **fields))

        private_command = "for i in 1 2 3; do trk show $i; done; git status"
        retry = "trk finish 1 'private handover'"
        loop = item("function_call", "loop", name="exec_command", arguments=private_command)
        first = item("function_call", "first", name="exec_command", arguments=retry)
        last = item("function_call", "retry", name="exec_command", arguments=retry)
        process = dict(type="event_msg", payload=dict(type="exec_command_end", command=["git", "fetch"]))
        usage = dict(input_tokens=8, cached_input_tokens=5, output_tokens=2)
        snapshot = dict(type="event_msg", payload=dict(type="token_count", info=dict(total_token_usage=usage)))
        session = self.session(loop, loop, item("function_call_output", "loop", output="three issues\n"),
                               first, process, item("function_call_output", "first", output="failed"),
                               last, process, process, item("function_call_output", "retry", output="done"), snapshot)
        (self.root / "about.json").write_text(json.dumps(dict(scenario="start", instructions=10, agent="codex")))
        (self.root / "calls.log").write_text("0\t12\tshow 1\n0\t12\tshow 2\n0\t12\tshow 3\n"
                                             "1\t13\tfinish 1 'private handover'\n0\t13\tfinish 1 'private handover'\n")
        args = agent_test["parser"].parse_args(["report", str(self.root), "--session", str(session), "--save", "shell"])
        records = self.root / "records"
        with patch.dict(args.do.__globals__, wrong=lambda *_: [], RECORDS=records), redirect_stdout(io.StringIO()):
            args.do(args)
        saved = (records / "shell.log").read_text()
        row = json.loads(saved)
        self.assertEqual((row["calls"], row["tool_calls"], row["refused"]), (5, 3, 1))
        self.assertEqual((row["new"], row["cached"], row["output"]), (3, 5, 2))
        self.assertEqual(row["tool_argument_bytes"], len((private_command + retry + retry).encode()))
        self.assertEqual(row["tool_result_bytes"], len("three issues\nfaileddone".encode()))
        for secret in (private_command, "private handover", "git fetch", "three issues", "show 1"):
            self.assertNotIn(secret, saved)

    def test_AT_09_journey_checks_accepted_endpoint_and_combines_failed_attempt_cost(self):
        def save(name, **values):
            path = self.root / f"{name}.log"
            path.write_text(json.dumps(dict(scenario="rework", agent="codex", attempt_id=name, fixture_id=values.pop("fixture_id", "fixture"), **values)))
            return str(path)

        failed = save("failed", correct=False, new=3, cached=5, output=2, tool_calls=2, elapsed_seconds=4)
        restarted = save("restart", correct=True, new=4, cached=5, output=1, tool_calls=1, elapsed_seconds=6)
        review = save("review", correct=False, new=6, cached=5, output=1, tool_calls=2, elapsed_seconds=2)
        acceptance = save("accepted", correct=True, endpoint="accepted", session_recorded=False)
        for limit in (32, 31):
            args = agent_test["parser"].parse_args(["journey", failed, restarted, review, "--accepted", acceptance,
                                                   "--max-tokens", str(limit), "--max-tool-calls", "5", "--elapsed-seconds", "21"])
            out = io.StringIO()
            with redirect_stdout(out):
                if limit == 32:
                    args.do(args)
                else:
                    with self.assertRaises(SystemExit) as result:
                        args.do(args)
                    self.assertEqual(result.exception.code, 1)
            row = json.loads(out.getvalue())
            self.assertTrue(row["correct"])
            self.assertEqual((row["attempts"], row["correct_attempts"], row["tool_calls"]), (3, 1, 5))
            self.assertEqual((row["new"], row["cached"], row["output"]), (13, 15, 4))
            self.assertEqual((row["attempt_elapsed_seconds"], row["elapsed_seconds"]), (12, 21))
            self.assertNotIn("requests", row)
            self.assertEqual(bool(row["cost_failures"]), limit < 32)

        duplicate = self.root / "copy.log"
        duplicate.write_bytes(Path(failed).read_bytes())
        args = agent_test["parser"].parse_args(["journey", failed, str(duplicate), "--accepted", acceptance])
        with self.assertRaisesRegex(SystemExit, "duplicate"):
            args.do(args)
        args = agent_test["parser"].parse_args(["journey", failed, "--accepted", restarted])
        with self.assertRaisesRegex(SystemExit, "accepted"):
            args.do(args)
        missing = save("missing", correct=False, tool_calls=1)
        args = agent_test["parser"].parse_args(["journey", failed, missing, "--accepted", acceptance, "--max-tokens", "20"])
        out = io.StringIO()
        with redirect_stdout(out), self.assertRaises(SystemExit) as result:
            args.do(args)
        self.assertEqual(result.exception.code, 1)
        row = json.loads(out.getvalue())
        self.assertNotIn("new", row)
        self.assertNotIn("attempt_elapsed_seconds", row)
        self.assertEqual(row["tool_calls"], 3)
        self.assertIn("missing evidence", row["cost_failures"][0])

        other = save("other", correct=True, fixture_id="second")
        args = agent_test["parser"].parse_args(["journey", other, "--accepted", acceptance])
        with self.assertRaisesRegex(SystemExit, "fixture"):
            args.do(args)

    def test_AT_09_sibling_claude_agents_share_a_session_but_have_distinct_attempts(self):
        measure = agent_test["measure_session"]
        usage = dict(input_tokens=2, cache_creation_input_tokens=0, cache_read_input_tokens=1, output_tokens=3)
        event = dict(type="assistant", sessionId="parent", agentId="first", message=dict(id="reply", usage=usage))
        first = measure(self.session(event), "claude")
        other = measure(self.session(dict(event, agentId="second")), "claude")
        self.assertNotEqual(first["attempt_id"], other["attempt_id"])
        with self.assertRaisesRegex(SystemExit, "Multiple"):
            measure(self.session(event, dict(event, agentId="second")), "claude")

    def test_AT_09_replayed_or_extended_session_retains_its_identity(self):
        measure = agent_test["measure_session"]
        started = dict(type="thread.started", thread_id="recording")
        usage = dict(type="turn.completed", usage=dict(input_tokens=8, cached_input_tokens=5, output_tokens=2))
        first = measure(self.session(started, usage), "codex")
        extended = measure(self.session(started, usage, usage), "codex")
        self.assertEqual(first["attempt_id"], extended["attempt_id"])
        self.assertNotEqual(first["output"], extended["output"])

    def test_AT_09_acceptance_checks_done_instead_of_waiting_for_review(self):
        check = agent_test["wrong"]
        states = dict(agent_test["STATES"]["start"])

        def replies(*command, **_):
            if command[-1] == "number,state":
                return json.dumps([dict(number=number, state=state) for number, state in states.items()])
            self.assertEqual(command, ("git", "status", "--short"))
            return ""

        with patch.dict(check.__globals__, run=replies), patch.object(subprocess, "run") as project_checks:
            project_checks.return_value.returncode = 0
            self.assertEqual(check(self.root, "start", "handover"), [])
            self.assertTrue(check(self.root, "start", "accepted"))
            states.update({number: "Done" for number, state in states.items() if state == "Review"})
            self.assertEqual(check(self.root, "start", "accepted"), [])
            states[4] = "Done"
            self.assertTrue(check(self.root, "start", "accepted"))

    def test_AT_05_setup_and_agent_share_the_selected_identity(self):
        fake = self.root / "fake"
        fake.write_text('#!/bin/sh\necho "## Tasks $TRK_AGENT"\n')
        fake.chmod(0o755)
        folder = self.root / "test run"
        result = subprocess.run([sys.executable, ROOT / "scripts/agent-test.py", "new", "start", folder,
                                 "--agent", "codex", "--trk", fake], text=True, capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("## Tasks codex", (folder / "project/AGENTS.md").read_text())
        self.assertEqual(os.readlink(folder / "project/AGENTS.md"), "CLAUDE.md")
        fixture = json.loads((folder / "about.json").read_text())
        self.assertEqual(fixture["agent"], "codex")
        self.assertRegex(fixture["fixture_id"], "^[a-f0-9]{32}$")
        self.assertEqual(subprocess.check_output([folder / "trk", "--help", "private"], text=True).strip(), "## Tasks codex")
        self.assertEqual((folder / "calls.log").read_text(), "0\t14\t1\n")


if __name__ == "__main__":
    unittest.main()
