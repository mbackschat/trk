#!/usr/bin/env python3
"""Warn the agent and the user when scratch data grows over a limit.

Claude Code passes the folder in `scratchpad_dir`, because it differs between sessions and machines (https://code.claude.com/docs/en/hooks,
seen in 2.1.358). Codex has no such field, so its hook passes the checkout's target/scratch explicitly
(https://learn.chatgpt.com/docs/hooks#common-input-fields). Never scan the shared system temp directory.
"""

import json, pathlib, subprocess, sys, tempfile, time

LIMIT_MB = 500
INTERVAL_SECONDS = 60


def megabytes(*paths: pathlib.Path) -> dict[str, int]:
    if not paths:
        return {}
    # Files may vanish while du reads, so its exit code says nothing.
    lines = subprocess.run(["du", "-skx", *map(str, paths)], capture_output=True, text=True).stdout.splitlines()
    return {pathlib.Path(path).name: int(size) // 1024 for size, path in (line.split("\t", 1) for line in lines)}


event = json.load(sys.stdin)
path = sys.argv[1] if len(sys.argv) > 1 else event.get("scratchpad_dir")
if not path:
    sys.exit()
folder = pathlib.Path(path)
stamp = pathlib.Path(tempfile.gettempdir()) / f"scratchpad-size-{event['session_id']}"
if not folder.is_dir() or folder.is_symlink() or stamp.exists() and time.time() - stamp.stat().st_mtime < INTERVAL_SECONDS:
    sys.exit()
stamp.touch()
size = sum(megabytes(folder).values())
if size > LIMIT_MB:
    largest = sorted(megabytes(*folder.iterdir()).items(), key=lambda p: -p[1])[:3]
    text = f"The scratchpad {folder} has {size} MB, over the limit of {LIMIT_MB} MB. Largest: {', '.join(f'{name} {mb} MB' for name, mb in largest)}."
    advice = " Remove only your own unneeded scratch data. Throwaway Cargo builds belong in target/scratch."
    print(json.dumps({"systemMessage": text, "hookSpecificOutput": {"hookEventName": event["hook_event_name"], "additionalContext": text + advice}}))
