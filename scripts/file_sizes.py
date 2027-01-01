#!/usr/bin/env python3
"""Refuses source files that are too long to read and to change safely. Lines of code are those of LOCmetry, without comments and blank lines."""

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# From which size on a changed file is named, and which size no file may exceed. The same as in LOCmetry itself.
LIMITS = {"production": (600, 1000), "test": (1000, 2000)}


def judge(files, changed):
    """What is refused, and which changed files come near the limit."""
    refused, long = [], []
    for file in files:
        path, code = file["path"], file["counts"]["code"]
        if file["kind"] != "source" or file["purpose"] not in LIMITS:
            continue
        soft, hard = LIMITS[file["purpose"]]
        if code > hard:
            refused.append(f"{path}: {code} lines of code, at most {hard}. Move a topic of its own into a file beside it")
        elif code > soft and path in changed:
            long.append(f"{path}: {code} lines of code, from {hard} on it is refused. New topics go into a file of their own")
    return refused, long


def changes():
    """What the next commit may contain. Everything else has been named before, and nobody needs to read it again."""
    listed = [["git", "diff", "--name-only", "HEAD"], ["git", "ls-files", "--others", "--exclude-standard"]]
    return {line for command in listed for line in subprocess.run(command, cwd=ROOT, check=True, capture_output=True, text=True).stdout.splitlines()}


def main(program="locmetry"):
    try:
        run = subprocess.run([program, "--no-user-config", "--files", "--output", "-"], cwd=ROOT, capture_output=True, text=True)
    except FileNotFoundError:
        print("The check of file sizes needs LOCmetry: brew install mbackschat/tap/locmetry", file=sys.stderr)
        return 1
    if run.returncode:
        print(f"LOCmetry cannot measure: {run.stderr.strip()}", file=sys.stderr)
        return 1
    refused, long = judge(json.loads(run.stdout)["files"], changes())
    for line in long + refused:
        print(line, file=sys.stderr)
    return 1 if refused else 0


if __name__ == "__main__":
    sys.exit(main())
