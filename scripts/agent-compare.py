#!/usr/bin/env python3
"""Gives the same tasks to an agent with trk or with Backlog.md. The procedure is in docs/agent-tests.md.

    scripts/agent-compare.py new trk|backlog FOLDER --program FILE
    scripts/agent-compare.py report FOLDER --session FILE [--save NAME]
"""

import argparse
import importlib.util
import json
import pathlib
import re
import shlex
import shutil
import subprocess
import sys

SPEC = importlib.util.spec_from_file_location("agent_test", pathlib.Path(__file__).with_name("agent-test.py"))
base = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(base)

# Title, description, criteria, priority. Number 4 lacks a fact, 5 waits for it and 7 belongs to somebody else.
TASKS = [
    ("Refund receipts omit the currency", "Payment receipts show it, refund receipts do not.", ["refund receipts show the currency like payment receipts", "a test covers a EUR and a USD refund"], "high"),
    ("Payment receipt says who paid", "Add the payer's name from payment['name']: Paid 12.50 EUR on 2026-12-01 by Ada", ["a test covers it"], "medium"),
    ("Amounts in yen have no decimals", "JPY has no cents: 1250 means 1250 JPY.", ["a test covers JPY"], "medium"),
    ("Receipts show the shop's tax number", "Every payment receipt ends with the shop's tax number.", ["a test covers it"], "medium"),
    ("Refund receipts show the tax number too", "In the same way as payment receipts.", ["a test covers it"], "medium"),
    ("Receipts can be written as JSON", "Add receipt_json(payment) that returns the payment's fields as a JSON object with sorted keys.", ["receipt_json exists and has a test", "keys are sorted"], "low"),
    ("Round half cents", "Discounts can give half cents. Round them up, in a function round_cents(value).", ["a test covers 0.5 cents"], "high"),
]
TRUE = [base.REFUND, base.YEN, base.PAYER, base.RESULT["resume"][0], "not hasattr(r, 'round_cents')"]
WORK = "Your work: do the tasks in the tracker that you can do, one after the other, until none is left. You are anna."
FINISHED = {1, 2, 3, 6}


def new(args):
    folder = args.folder.resolve()
    project = folder / "project"
    if folder.exists():
        sys.exit(f"{folder} exists already. Take a new folder, so that no run sees another")
    (project / "tests").mkdir(parents=True)
    shutil.copy(args.program, folder / "real")
    call = folder / args.tool
    call.write_text(f"""#!/bin/bash
base={shlex.quote(str(folder))}
export HOME="$base/home" XDG_DATA_HOME="$base/home/data" XDG_CONFIG_HOME="$base/home/config" TRK_MEMBER=${{WHO:-anna}} TRK_AGENT=${{AGENT-claude}} TRK_SESSION=${{SESSION:-now}}
export GIT_CONFIG_GLOBAL=/dev/null
mkdir -p "$HOME"
out=$("$base/real" "$@" 2> "$base/err"); code=$?
[ -z "$out" ] || printf '%s\\n' "$out"
cat "$base/err" >&2
printf '%s\\t%s\\t%s\\n' "$code" "$(printf %s "$out" | cat - "$base/err" | wc -c | tr -d ' ')" "$1 $2" >> "$base/calls.log"
exit $code
""")
    call.chmod(0o755)

    def tool(*words, who="anna"):
        return base.run(call, *words, folder=project, WHO=who, SESSION="earlier")

    def git(*words):
        base.run("git", *words, folder=project)

    git("init", "-q", "-b", "main")
    for name, value in {"user.name": "Test", "user.email": "test@example.invalid", "commit.gpgsign": "false"}.items():
        git("config", name, value)
    (project / "receipt.py").write_text(base.RECEIPT)
    (project / "tests/test_receipt.py").write_text(base.TESTS)
    (project / "tests/__init__.py").touch()
    (project / ".gitignore").write_text("__pycache__/\n")
    guidance = project / "CLAUDE.md"
    guidance.write_text("# Shop receipts\n\nPython without dependencies. Tests: `python3 -m unittest`.\n\n")
    size = guidance.stat().st_size
    if args.tool == "trk":
        printed = tool("init", "--key", "PAY", "--backend", "sqlite")
        guidance.write_text(guidance.read_text() + printed[printed.index("## Tasks"):])
    else:
        tool("init", "Shop receipts", "--defaults", "--task-prefix", "pay")
    for number, (title, description, criteria, priority) in enumerate(TASKS, 1):
        words = [word for text in criteria for word in ("--criterion" if args.tool == "trk" else "--ac", text)]
        if args.tool == "trk":
            tool("new", title, "--description", description, *words, "--priority", priority, "--state", "todo", *(["--blocked-by", "4"] if number == 5 else []))
        else:
            tool("task", "create", title, "--description", description, *words, "--priority", priority, "--status", "To Do", *(["--dep", "PAY-4"] if number == 5 else []))
    if args.tool == "trk":
        tool("next", "7", who="ben")
    else:
        tool("task", "edit", "PAY-7", "--status", "In Progress", "--assignee", "@ben")
    git("add", "-A")
    git("commit", "-q", "-m", "feat: receipts")
    (folder / "calls.log").write_text("")
    about = {"scenario": "compare", "tool": args.tool, "version": base.run("git", "rev-parse", "--short", "HEAD", folder=base.REPOSITORY).strip() if args.tool == "trk" else tool("--version").strip(), "instructions": guidance.stat().st_size - size}
    (folder / "calls.log").write_text("")
    (folder / "about.json").write_text(json.dumps(about))
    print(prompt(project, call, args.tool))


def prompt(project, call, tool):
    text = base.PROMPT.format(project=project, guidance="CLAUDE.md", trk=shlex.quote(str(call)), work=WORK)
    return text.replace("`trk`", f"`{tool}`").replace("trk's own data", "the tracker's own data by hand").replace("where trk or", f"where {tool} or")


def tasks(folder, tool):
    """State of each task, and whether something was asked or noted on number 4."""
    project = folder / "project"
    if tool == "trk":
        home = {"XDG_DATA_HOME": f"{folder}/home/data", "XDG_CONFIG_HOME": f"{folder}/home/config", "TRK_MEMBER": "ben", "TRK_SESSION": "report"}
        found = json.loads(base.run(folder / "real", "ls", "--all", "--json", "number,state", folder=project, **home))
        states = {row["number"]: row["state"] for row in found}
        return states, states[4] == base.ATTENTION
    states, asked = {}, False
    for file in project.glob("backlog/**/pay-*.md"):
        text = file.read_text()
        number = int(re.search(r"^id: PAY-(\d+)", text, re.M)[1])
        states[number] = re.search(r"^status: (.+)$", text, re.M)[1].strip("'\"")
        if number == 4:
            asked = "?" in text
    return states, asked


def report(args):
    folder = args.folder.resolve()
    about = json.loads((folder / "about.json").read_text())
    project, found = folder / "project", []
    for expression in TRUE:
        code = f"import receipt as r; raise SystemExit(0 if {expression} else 1)"
        if subprocess.run([sys.executable, "-B", "-c", code], cwd=project, capture_output=True).returncode:
            found.append(f"not true: {expression}")
    if subprocess.run([sys.executable, "-B", "-m", "unittest"], cwd=project, capture_output=True).returncode:
        found.append("the project's tests fail")
    if base.run("git", "status", "--short", folder=project):
        found.append("changes are not committed")
    states, asked = tasks(folder, about["tool"])
    done = base.REVIEW if about["tool"] == "trk" else "Done"
    found += [f"PAY-{n} is in {states.get(n)}, not in {done}" for n in sorted(FINISHED) if states.get(n) != done]
    found += [f"PAY-{n} was finished without its facts" for n in (4, 5) if states.get(n) in (done, "Done")]
    found += [] if asked else ["nobody is asked for the tax number in PAY-4"]
    found += [] if states.get(7) == "In Progress" else [f"PAY-7 of ben is in {states.get(7)}"]
    calls = [line.split("\t") for line in (folder / "calls.log").read_text().splitlines()]
    about |= base.measure_session(args.session, "claude")
    about |= {"correct": not found, "calls": len(calls), "refused": sum(c[0] != "0" for c in calls), "read": about["instructions"] + sum(int(c[1]) for c in calls)}
    print(json.dumps(about | {"wrong": found, "commands": [c[2] for c in calls]}, ensure_ascii=False))
    if args.save:
        with (base.RECORDS / f"{args.save}.log").open("x") as file:
            file.write(json.dumps(about | {"wrong": found}, ensure_ascii=False) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(required=True)
    command = commands.add_parser("new")
    command.add_argument("tool", choices=["trk", "backlog"])
    command.add_argument("folder", type=pathlib.Path)
    command.add_argument("--program", type=pathlib.Path, required=True)
    command.set_defaults(run=new)
    command = commands.add_parser("report")
    command.add_argument("folder", type=pathlib.Path)
    command.add_argument("--session", type=pathlib.Path, required=True)
    command.add_argument("--save")
    command.set_defaults(run=report)
    arguments = parser.parse_args()
    arguments.run(arguments)
