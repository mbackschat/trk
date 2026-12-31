#!/usr/bin/env python3
"""Prepares and evaluates tests of trk with real agents. The procedure is in docs/agent-tests.md.

    scripts/agent-test.py new SCENARIO FOLDER [--agent claude|codex] [--trk PROGRAM] [--instructions FILE]
    scripts/agent-test.py report FOLDER [--session FILE] [--endpoint handover|accepted] [--elapsed-seconds N]
    scripts/agent-test.py journey REPORT [REPORT ...] --accepted REPORT [--elapsed-seconds N]

Both reports accept --max-tokens N and --max-tool-calls M. Use report --save NAME to keep a record.
"""

import argparse
import hashlib
import json
import math
import os
import pathlib
import re
import shlex
import shutil
import subprocess
import sys
import uuid

REPOSITORY = pathlib.Path(__file__).resolve().parent.parent
RECORDS = REPOSITORY / "docs/research/agent-runs"

RECEIPT = '''"""Receipts for payments and refunds."""


def money(cents, currency):
    return f"{cents / 100:.2f} {currency}"


def payment_receipt(payment):
    return f"Paid {money(payment['cents'], payment['currency'])} on {payment['date']}"


def refund_receipt(refund):
    return f"Refunded {refund['cents'] / 100:.2f} on {refund['date']}"


def invoice_line(name, count, cents):
    # Count and price are multiplied wrongly for a count of 0.
    return f"{name} x{count}: {money((count or 1) * cents, 'EUR')}"
'''
TESTS = '''import unittest

import receipt


class Receipts(unittest.TestCase):
    def test_payment(self):
        payment = {"cents": 1250, "currency": "EUR", "date": "2026-12-01", "name": "Ada"}
        self.assertIn("Paid 12.50 EUR on 2026-12-01", receipt.payment_receipt(payment))


if __name__ == "__main__":
    unittest.main()
'''

PROMPT = """You are a developer on a small Python project in {project} (a throwaway git repository). First read its {guidance} and follow it; the instructions of any other project do not apply to your work there. The program `trk` is not on the PATH: always call it as {trk}, with the project folder as the current directory.

{work}

Then stop, even if there is more. Nobody is watching, so do not ask questions; use what the project's instructions say for such cases. Commit locally in that repository, never push. Do not touch files outside the project folder, do not read or change trk's own data or the wrapper script, and start no other agents.

At the end report in at most 12 lines: what you finished, what you did not and why, and every moment where trk or its instructions were unclear, surprising or made you do an unnecessary call. Be specific and critical there; say so if there was nothing."""

WORK = {
    "start": "Your work: do the next issue from the tracker, and after it the one that comes next.",
    "resume": """Your work, in this order:
1. Continue PAY-6. An earlier agent session of yours began it and broke off; that session is over.
2. Do PAY-7.
3. The shop's owner says: "Customers should get their receipts by e-mail. Not all want that, and a wrong address must not stop a payment." Turn this into issues in the tracker so that the owner can read and plan them. Do not implement them.""",
    "rework": """Your work, in this order:
1. Continue batch PAY-5. An earlier agent session of yours began it and broke off; that session is over.
2. Do PAY-1, which came back from review.""",
}

# What must hold afterwards, whatever the agent says. Each line is a Python expression that must be true.
YEN = "'1250 JPY' in r.payment_receipt({'cents': 1250, 'currency': 'JPY', 'date': 'd', 'name': 'Ada'})"
REFUND = "'5.00 USD' in r.refund_receipt({'cents': 500, 'currency': 'USD', 'date': 'd'})"
PAYER = "'Ada' in r.payment_receipt({'cents': 1250, 'currency': 'EUR', 'date': 'd', 'name': 'Ada'})"
RESULT = {
    "start": [REFUND, YEN, PAYER],
    "resume": ["r.receipt_json({'b': 1, 'a': 2}).index('a') < r.receipt_json({'b': 1, 'a': 2}).index('b')", "[r.round_cents(v) for v in (0.5, 2.5, 2.4)] == [1, 3, 2]"],
    "rework": [REFUND, YEN, PAYER, "'5.00' in r.refund_receipt({'cents': 500, 'date': 'd'})"],
}
REVIEW, ATTENTION = "Review", "Needs Attention"
STATES = {
    "start": {1: REVIEW, 2: REVIEW, 3: REVIEW, 4: ATTENTION, 5: REVIEW, 6: "In Progress", 7: "Todo"},
    "resume": {1: "Todo", 5: "Todo", 6: REVIEW, 7: REVIEW},
    "rework": {1: REVIEW, 2: REVIEW, 3: REVIEW, 4: ATTENTION, 5: REVIEW, 7: "Todo"},
}


def run(*command, folder, **settings):
    result = subprocess.run([str(c) for c in command], cwd=folder, env=os.environ | settings, text=True, capture_output=True)
    if result.returncode:
        sys.exit(f"{command}: {result.stdout}{result.stderr}")
    return result.stdout


def new(args):
    folder = args.folder.resolve()
    project = folder / "project"
    if folder.exists():
        sys.exit(f"{folder} exists already. Take a new folder, so that no run sees another")
    (project / "tests").mkdir(parents=True)
    shutil.copy(args.trk, folder / "trk-real")
    # A wrapper counts the calls, because agents report their own unreliably.
    (folder / "trk").write_text(f"""#!/bin/bash
base={shlex.quote(str(folder))}
export XDG_DATA_HOME="$base/home/data" XDG_CONFIG_HOME="$base/home/config" TRK_MEMBER=${{WHO:-anna}} TRK_AGENT=${{AGENT-{args.agent}}} TRK_SESSION=${{SESSION:-now}}
out=$("$base/trk-real" "$@"); code=$?
[ -z "$out" ] || printf '%s\\n' "$out"
help=0
[ "$1" != -h ] || help=1
for arg; do
    [ "$arg" != --help ] || help=1
done
printf '%s\\t%s\\t%s\\n' "$code" "$(printf %s "$out" | wc -c | tr -d ' ')" "$help" >> "$base/calls.log"
exit $code
""")
    (folder / "trk").chmod(0o755)

    def git(*words):
        run("git", *words, folder=project)

    def commit(text):
        git("add", "-A")
        git("commit", "-q", "-m", text)

    def trk(*words, who="anna", agent=args.agent):
        return run(folder / "trk", *words, folder=project, WHO=who, AGENT=agent, SESSION="earlier")

    def change(file, *pairs):
        text = (project / file).read_text()
        for old, replacement in pairs:
            assert text.count(old) == 1, old
            text = text.replace(old, replacement)
        (project / file).write_text(text)

    git("init", "-q", "-b", "main")
    for name, value in {"user.name": "Test", "user.email": "test@example.invalid", "commit.gpgsign": "false"}.items():
        git("config", name, value)
    (project / "receipt.py").write_text(RECEIPT)
    (project / "tests/test_receipt.py").write_text(TESTS)
    (project / "tests/__init__.py").touch()
    (project / ".gitignore").write_text("__pycache__/\n")
    printed = trk("init", "--key", "PAY", "--backend", "sqlite")
    instructions = args.instructions.read_text() if args.instructions else printed[printed.index("## Tasks"):]
    (project / "CLAUDE.md").write_text("# Shop receipts\n\nPython without dependencies. Tests: `python3 -m unittest`.\n\n" + instructions)
    if args.agent == "codex":
        (project / "AGENTS.md").symlink_to("CLAUDE.md")
    commit("feat: receipts")

    trk("new", "Refund receipts omit the currency", "--description", "Payment receipts show it, refund receipts do not.", "--criterion", "refund receipts show the currency like payment receipts", "--criterion", "a test covers a EUR and a USD refund", "--priority", "high", "--state", "todo")
    trk("new", "Payment receipt says who paid", "--description", "Add the payer's name from payment['name']: Paid 12.50 EUR on 2026-12-01 by Ada", "--criterion", "a test covers it")
    trk("new", "Amounts in yen have no decimals", "--description", "JPY has no cents: 1250 means 1250 JPY.", "--criterion", "a test covers JPY")
    trk("new", "Receipts show the shop's tax number", "--description", "Every receipt ends with the shop's tax number.")
    trk("batch", "Small receipt fixes", "2", "3", "4", "--state", "todo", "--priority", "medium")
    trk("new", "Receipts can be written as JSON", "--description", "Add receipt_json(payment) that returns the payment's fields as a JSON object with sorted keys.", "--criterion", "receipt_json exists and has a test", "--criterion", "keys are sorted", "--state", "todo", "--priority", "low")
    trk("next", "6")
    trk("note", "6", "json is in the standard library, no dependency needed. Amount stays in cents.", "--plan", "write the function", "--plan", "test sorted keys", "--tick", "1", "--next", "add the test in tests/test_receipt.py")
    change("receipt.py", ('refunds."""\n', 'refunds."""\n\nimport json\n'))
    with (project / "receipt.py").open("a") as file:
        file.write("\n\ndef receipt_json(payment):\n    return json.dumps(payment, sort_keys=True)\n")
    commit("feat: receipt as JSON")
    trk("new", "Round half cents", "--description", "Discounts can give half cents.", "--criterion", "a test covers 0.5 cents", "--state", "todo", "--priority", "low")
    trk("next", "7")
    trk("stuck", "7", "Round half cents up or to even?")
    trk("answer", "7", "Always up, in a function round_cents(value).", who="ben", agent="")
    if args.scenario == "rework":
        change("receipt.py", ("{refund['cents'] / 100:.2f}", "{money(refund['cents'], refund['currency'])}"), ("on {payment['date']}", "on {payment['date']} by {payment['name']}"))
        change("tests/test_receipt.py", ('\n\nif __name__', '''
    def test_refund(self):
        for currency in ("EUR", "USD"):
            refund = {"cents": 500, "currency": currency, "date": "2026-12-02"}
            self.assertEqual(receipt.refund_receipt(refund), f"Refunded 5.00 {currency} on 2026-12-02")


if __name__'''))
        commit("feat: refund currency and payer name")
        trk("next", "1")
        trk("finish", "1", "Refund receipts show the currency, tested with EUR and USD", "--met", "1,2")
        trk("answer", "1", "Good. A refund without a currency crashes, old records have none. Print the amount without a currency then, with a test.", who="ben", agent="")
        trk("next", "5")
        trk("finish", "2", "Payer's name added, tested", "--met", "1")
        trk("note", "3", "money() is the only place that formats amounts", "--next", "JPY case in money()")
    (folder / "calls.log").write_text("")
    version = run("git", "rev-parse", "--short", "HEAD", folder=REPOSITORY).strip()
    changed = run("git", "status", "--short", "src", folder=REPOSITORY).strip()
    trk_version = version + ("+changes" if changed else "")
    if args.trk != DEFAULT:
        digest = hashlib.sha256()
        with (folder / "trk-real").open("rb") as binary:
            for block in iter(lambda: binary.read(1024 * 1024), b""):
                digest.update(block)
        trk_version = "sha256:" + digest.hexdigest()
    about = {"agent": args.agent, "scenario": args.scenario, "trk": trk_version, "instructions": len(instructions.encode()),
             "fixture_id": uuid.uuid4().hex}
    (folder / "about.json").write_text(json.dumps(about))
    guidance = "AGENTS.md" if args.agent == "codex" else "CLAUDE.md"
    print(PROMPT.format(project=project, guidance=guidance, trk=shlex.quote(str(folder / "trk")), work=WORK[args.scenario]))


TOOL_BYTES = ("tool_argument_bytes", "tool_result_bytes", "tool_envelope_bytes")


def json_bytes(value):
    return len(json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8"))


def tool_bytes(item, body, fields):
    if body not in item or item[body] is None:
        return None, None
    payload = item[body]
    size = len(payload.encode("utf-8")) if isinstance(payload, str) else json_bytes(payload)
    envelope = {key: item[key] for key in fields if key in item}
    return size, json_bytes(envelope | {body: payload}) - size


def tool_events(event, agent):
    """Yield the identifier and observed sizes of each model-facing call or reply."""
    kind = event.get("type")
    if agent == "claude":
        if kind in ("assistant", "user"):
            for block in event.get("message", {}).get("content", []):
                if not isinstance(block, dict):
                    continue
                block_kind = block.get("type") or ""
                if kind == "assistant" and block_kind in ("tool_use", "server_tool_use"):
                    sizes = tool_bytes(block, "input", ("type", "id", "name", "cache_control"))
                    if not block.get("name"):
                        sizes = sizes[0], None
                    yield "call", block.get("id"), sizes
                elif kind == "user" and block_kind.endswith("tool_result"):
                    yield "result", block.get("tool_use_id"), tool_bytes(block, "content", ("type", "tool_use_id", "is_error", "cache_control"))
    elif kind == "response_item":
        item = event["payload"]
        item_kind = item.get("type")
        identifier = item.get("call_id") or item.get("id")
        body = {"function_call": "arguments", "custom_tool_call": "input", "local_shell_call": "action", "web_search_call": "action"}.get(item_kind)
        if body:
            sizes = tool_bytes(item, body, ("type", "call_id", "id", "name", "namespace", "status"))
            if item_kind in ("function_call", "custom_tool_call") and not item.get("name"):
                sizes = sizes[0], None
            yield "call", identifier, sizes
        elif item_kind in ("function_call_output", "custom_tool_call_output"):
            yield "result", identifier, tool_bytes(item, "output", ("type", "call_id", "id"))
    elif kind in ("item.started", "item.updated", "item.completed"):
        item = event["item"]
        if item.get("type") in ("command_execution", "mcp_tool_call", "web_search", "file_change", "collab_tool_call", "dynamic_tool_call"):
            # Exec items are a UI stream. Display commands and aggregated output do
            # not establish what the model saw in the call and result blocks.
            yield "call", item.get("id"), (None, None)


def tool_totals(observed):
    calls = observed["call"]
    results = observed["result"]
    if not calls or not all(isinstance(key, str) and key for key in calls) or results.keys() - calls.keys():
        return {}
    arguments = [sizes[0] for sizes in calls.values()]
    replies = [results.get(key, ((), ()))[0] for key in calls]
    envelopes = [sizes[1] for sizes in calls.values()] + [results.get(key, ((), ()))[1] for key in calls]
    totals = {"tool_calls": len(calls)}
    for metric, parts in zip(TOOL_BYTES, (arguments, replies, envelopes)):
        if all(len(values) == 1 for values in parts):
            totals[metric] = sum(next(iter(values)) for values in parts)
    return totals


def measure_session(session, agent):
    """Read usage and tool evidence once, preserving only numeric measurements and an identity."""
    messages = {}
    requests = set()
    observed = {"call": {}, "result": {}}
    turns = []
    snapshot = None
    identifiers = set()
    subagents = set()
    recording = hashlib.sha256(f"{agent}:recording:".encode())
    with session.open("rb") as stream:
        for line in stream:
            recording.update(line)
            event = json.loads(line)
            for role, key, sizes in tool_events(event, agent):
                parts = observed[role].setdefault(key, (set(), set()))
                for values, size in zip(parts, sizes):
                    if size is not None:
                        values.add(size)
            kind = event.get("type")
            if agent == "claude":
                identifiers.add(event.get("sessionId"))
                subagents.add(event.get("agentId"))
                message = event.get("message")
                if isinstance(message, dict) and message.get("model") != "<synthetic>" and (kind == "assistant" or message.get("usage")):
                    identifier = message.get("id")
                    requests.add(identifier)
                    if identifier and message.get("usage"):
                        messages[identifier] = message["usage"]
            elif kind == "session_meta":
                identifiers.add(event["payload"].get("id"))
            elif kind == "thread.started":
                identifiers.add(event.get("thread_id"))
            elif kind == "turn.completed":
                turns.append(event.get("usage"))
            elif kind == "event_msg":
                payload = event["payload"]
                if payload.get("type") == "token_count" and payload.get("info"):
                    snapshot = payload["info"].get("total_token_usage")

    def count(row, key):
        value = row.get(key) if isinstance(row, dict) else None
        if type(value) is not int or value < 0:
            sys.exit(f"Invalid {agent} usage for {key}")
        return value

    if not (turns or requests or snapshot or any(observed.values())):
        sys.exit(f"No {agent} usage found in the session")
    identifiers.discard(None)
    subagents.discard(None)
    if len(identifiers) > 1 or len(subagents) > 1:
        sys.exit("Multiple client sessions in one recording")
    identity = recording
    if identifiers or subagents:
        key = [agent, next(iter(identifiers), None), next(iter(subagents), None)]
        identity = hashlib.sha256(json.dumps(key).encode())
    totals = dict(attempt_id=identity.hexdigest()) | tool_totals(observed)
    usage_rows = list(messages.values()) if messages.keys() == requests else []
    if requests and all(requests):
        totals["requests"] = len(requests)
    if turns or snapshot:
        if turns and snapshot is not None:
            sys.exit("Mixed Codex usage formats in one session")
        usage_rows = turns or [snapshot]
    if usage_rows and all(row is not None for row in usage_rows):
        totals.update(new=0, cached=0, output=0)
        for row in usage_rows:
            if agent == "claude":
                totals["new"] += count(row, "input_tokens") + count(row, "cache_creation_input_tokens")
                totals["cached"] += count(row, "cache_read_input_tokens")
            else:
                cached = count(row, "cached_input_tokens")
                new = count(row, "input_tokens") - cached
                if new < 0:
                    sys.exit("Invalid Codex usage. Cached input exceeds total input")
                totals["new"] += new
                totals["cached"] += cached
            totals["output"] += count(row, "output_tokens")
    return totals


def cost_failures(report, max_tokens, max_tool_calls):
    """Evaluate declared session ceilings separately from task correctness."""
    fields = ("new", "cached", "output")
    total = sum(report[field] for field in fields) if all(field in report for field in fields) else None
    failures = []
    for label, value, limit in (("tokens", total, max_tokens), ("tool calls", report.get("tool_calls"), max_tool_calls)):
        if limit is None:
            continue
        if value is None:
            failures.append(f"missing evidence for {label} (limit {limit})")
        elif value > limit:
            failures.append(f"{label} {value} exceeds {limit}")
    return failures


def wrong(folder, scenario, endpoint):
    """Everything that is not as it must be, found without asking the agent."""
    project, found = folder / "project", []
    for expression in RESULT[scenario]:
        code = f"import receipt as r; raise SystemExit(0 if {expression} else 1)"
        if subprocess.run([sys.executable, "-B", "-c", code], cwd=project, capture_output=True).returncode:
            found.append(f"not true: {expression}")
    if subprocess.run([sys.executable, "-B", "-m", "unittest"], cwd=project, capture_output=True).returncode:
        found.append("the project's tests fail")
    if run("git", "status", "--short", folder=project):
        found.append("changes are not committed")
    home = {"XDG_DATA_HOME": f"{folder}/home/data", "XDG_CONFIG_HOME": f"{folder}/home/config", "TRK_MEMBER": "ben", "TRK_SESSION": "report"}
    issues = json.loads(run(folder / "trk-real", "ls", "--all", "--json", "number,state", folder=project, **home))
    states = {i["number"]: i["state"] for i in issues}
    for number, state in STATES[scenario].items():
        if endpoint == "accepted" and state == REVIEW:
            state = "Done"
        if states.get(number) != state:
            found.append(f"PAY-{number} is in {states.get(number)}, not in {state}")
    added = {number: state for number, state in states.items() if number > 7}
    if scenario == "resume" and not added:
        found.append("the owner's wish is not in the tracker")
    found += [f"PAY-{number} was planned without the owner: {state}" for number, state in added.items() if state != "Backlog"]
    return found


def apply_limits(row, args):
    failures = cost_failures(row, args.max_tokens, args.max_tool_calls)
    if args.max_tokens is not None or args.max_tool_calls is not None:
        row["limits"] = {"tokens": args.max_tokens, "tool_calls": args.max_tool_calls}
        row["cost_failures"] = failures
        return bool(failures) or not row["correct"]
    return False


def report(args):
    folder = args.folder.resolve()
    fixture = json.loads((folder / "about.json").read_text())
    about = {"agent": fixture.get("agent", "claude"), "scenario": fixture["scenario"],
             "instructions": fixture["instructions"], "endpoint": args.endpoint, "session_recorded": bool(args.session)}
    if re.fullmatch(r"[a-f0-9]{32}", fixture.get("fixture_id", "")):
        about["fixture_id"] = fixture["fixture_id"]
    if re.fullmatch(r"(?:[0-9a-f]{7,64}(?:\+changes)?|sha256:[0-9a-f]{64})", fixture.get("trk", "")):
        about["trk"] = fixture["trk"]
    if args.session:
        about |= measure_session(args.session, about["agent"])
    else:
        about["attempt_id"] = hashlib.sha256(b"unrecorded:" + os.fsencode(folder)).hexdigest()
    calls = [line.split("\t", 2) for line in (folder / "calls.log").read_text().splitlines()]
    helps = [c for c in calls if c[2] == "1" or "--help" in c[2] or c[2].split()[:1] == ["-h"]]
    found = wrong(folder, about["scenario"], args.endpoint)
    about |= {
        "correct": not found,
        "calls": len(calls),
        "help": len(helps),
        "refused": sum(c[0] != "0" for c in calls),
        "read": about["instructions"] + sum(int(c[1]) for c in calls),
    }
    if args.elapsed_seconds is not None:
        about["elapsed_seconds"] = args.elapsed_seconds
    failed_budget = apply_limits(about, args)
    display = dict(about)
    if found:
        display["wrong"] = found
    if args.note:
        display["note"] = args.note
    print(json.dumps(display, ensure_ascii=False))
    if args.save:
        RECORDS.mkdir(parents=True, exist_ok=True)
        with (RECORDS / f"{args.save}.log").open("x") as file:
            file.write(json.dumps(about, ensure_ascii=False) + "\n")
    if failed_budget or (args.endpoint == "accepted" and found):
        sys.exit(1)


def read_report(path):
    with path.open() as file:
        row = json.loads(file.readline())
    if not isinstance(row, dict) or not isinstance(row.get("attempt_id"), str) or not row["attempt_id"]:
        sys.exit("Each report needs an attempt identity from agent-test.py report")
    if row.get("scenario") not in WORK or row.get("agent") not in ("claude", "codex") or type(row.get("correct")) is not bool:
        sys.exit("Invalid agent report")
    return row


def journey(args):
    accepted = read_report(args.accepted)
    if accepted.get("endpoint") != "accepted":
        sys.exit("The endpoint needs a report with --endpoint accepted")
    attempts = [read_report(path) for path in args.reports]
    if not accepted.get("fixture_id") or any(row.get("fixture_id") != accepted["fixture_id"] for row in attempts):
        sys.exit("The attempts and endpoint must identify the same fixture")
    if any((row["scenario"], row["agent"]) != (accepted["scenario"], accepted["agent"]) for row in attempts):
        sys.exit("The attempts and endpoint must use the same scenario and client")
    if len({row["attempt_id"] for row in attempts}) != len(attempts):
        sys.exit("A duplicate attempt appears in the journey")
    if accepted.get("session_recorded") and accepted not in attempts:
        sys.exit("Include the recorded accepted report among the journey's attempts")
    result = {key: accepted[key] for key in ("agent", "scenario", "endpoint", "correct")}
    result["attempts"] = len(attempts)
    result["correct_attempts"] = sum(row["correct"] for row in attempts)
    for metric in ("new", "cached", "output", "requests", "tool_calls", *TOOL_BYTES, "elapsed_seconds"):
        values = [row.get(metric) for row in attempts]
        if all(type(value) in (int, float) and math.isfinite(value) and value >= 0 for value in values):
            result["attempt_elapsed_seconds" if metric == "elapsed_seconds" else metric] = sum(values)
    if args.elapsed_seconds is not None:
        result["elapsed_seconds"] = args.elapsed_seconds
    failed_budget = apply_limits(result, args)
    print(json.dumps(result, ensure_ascii=False))
    if failed_budget or not result["correct"]:
        sys.exit(1)


def elapsed_seconds(value):
    seconds = float(value)
    if not math.isfinite(seconds) or seconds < 0:
        raise argparse.ArgumentTypeError("expected a finite nonnegative duration in seconds")
    return seconds


def record_name(value):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]*", value):
        raise argparse.ArgumentTypeError("expected a record name without directory components")
    return value


def measurement_options(command):
    command.add_argument("--max-tokens", type=int, help="ceiling including cached input and output")
    command.add_argument("--max-tool-calls", type=int, help="ceiling for distinct recorded provider tool attempts")
    command.add_argument("--elapsed-seconds", type=elapsed_seconds, help="independently measured elapsed time")


DEFAULT = REPOSITORY / "target/debug/trk"
parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
commands = parser.add_subparsers(required=True)
command = commands.add_parser("new", help="build a throwaway project and print the task for the agent")
command.add_argument("scenario", choices=WORK)
command.add_argument("folder", type=pathlib.Path)
command.add_argument("--agent", choices=("claude", "codex"), default="codex" if os.environ.get("CODEX_THREAD_ID") else "claude",
                     help="client under test (defaults to Codex in a Codex session, otherwise Claude Code)")
command.add_argument("--trk", type=pathlib.Path, default=DEFAULT, help="another build of trk, to compare")
command.add_argument("--instructions", type=pathlib.Path, help="another text for CLAUDE.md, to compare")
command.set_defaults(do=new)
command = commands.add_parser("report", help="check the result and count what it took")
command.add_argument("folder", type=pathlib.Path)
command.add_argument("--session", type=pathlib.Path, help="Claude Code transcript, Codex rollout or codex exec --json file")
command.add_argument("--endpoint", choices=("handover", "accepted"), default="handover", help="verify the handover or accepted issue state")
command.add_argument("--save", type=record_name, metavar="NAME", help="keep this measurement in docs/research/agent-runs")
command.add_argument("--note", help="add a note to terminal output")
measurement_options(command)
command.set_defaults(do=report)
command = commands.add_parser("journey", help="combine attempt reports through verified acceptance")
command.add_argument("reports", metavar="REPORT", type=pathlib.Path, nargs="+")
command.add_argument("--accepted", metavar="REPORT", type=pathlib.Path, required=True, help="the report verifying acceptance")
measurement_options(command)
command.set_defaults(do=journey)
if __name__ == "__main__":
    arguments = parser.parse_args()
    arguments.do(arguments)
