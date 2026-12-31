"""Record the refused and corrected handover of the tour, and check it apart from the picture.

Needs vhs, ttyd and ffmpeg. Nothing else of the project does. Usage: python3 -B scripts/record_handover.py
"""

import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from walkthrough import PAGES, REFUND_STEPS, WalkthroughError, capture, examples, fixture, refund_run, require

RECORDING = "docs/media/handover.gif"
LARGEST = 500_000
# Seconds to read what follows each command.
PAUSES = (4, 6, 6)

TAPE = """Output "{gif}"
Output "{text}"
Set Shell bash
Set FontSize 20
Set Width 1220
Set Height 400
Set Padding 24
Set TypingSpeed 35ms
Set Framerate 15
Set Theme "GitHub Dark"
Sleep 1s
"""

# Runs before each prompt, so it sees the status and the stored issue without appearing on screen.
OBSERVE = """#!/bin/sh
printf '%s\\n' "$1" >> "$SEEN/statuses"
stage=$(wc -l < "$SEEN/statuses" | tr -d ' ')
TRK_SESSION=recording-probe trk show PAY-1 --json name,state,assignee,criteria,runs > "$SEEN/$stage.json"
"""


def replies(page):
    """The reviewed reply of each step, from the tour."""
    text = page.read_text(encoding="utf-8")
    found = []
    for command, _, _ in REFUND_STEPS:
        after = text.split(f"```sh\n{command}\n```", 1)[1]
        found.append(after.split("```output\n", 1)[1].split("\n```", 1)[0])
    return found


def record(root, trk, place):
    page = root / PAGES[0]
    checkout, env = fixture(place, trk, os.environ)
    require(capture(["sh", "-c", examples(page, PAGES[0])[0].code], checkout, env), "the issue was not created")
    before = capture(["git", "status", "--short"], checkout, env).stdout
    seen = place / "seen"
    seen.mkdir()
    observe = place / "bin/observe"
    observe.write_text(OBSERVE, encoding="utf-8")
    observe.chmod(0o700)
    gif, text = place / "handover.gif", place / "handover.txt"
    tape = TAPE.format(gif=gif, text=text)
    for (command, _, _), pause in zip(REFUND_STEPS, PAUSES):
        tape += f"Type `{command}`\nSleep 700ms\nEnter\nSleep {pause}s\n"
    script = place / "handover.tape"
    script.write_text(tape, encoding="utf-8")
    shown = dict(env, SEEN=str(seen), PROMPT_COMMAND='observe "$?"')
    require(capture(["vhs", script], checkout, shown, timeout=180), "vhs failed")

    agreed(seen)
    if capture(["git", "status", "--short"], checkout, env).stdout != before:
        raise WalkthroughError("the recording changed files of the project")
    legible(text.read_text(encoding="utf-8"), page, (str(Path.home()), Path.home().name, str(place), str(root)))
    if gif.stat().st_size > LARGEST:
        raise WalkthroughError(f"the recording has {gif.stat().st_size} bytes, more than {LARGEST}")
    return gif


def agreed(seen):
    """One claim, one refusal that kept it and one handover, by the exit statuses and the stored issue."""
    statuses = (seen / "statuses").read_text().split()
    if statuses != ["0", *(str(status) for _, status, _ in REFUND_STEPS)]:
        raise WalkthroughError(f"unexpected exit statuses in the recording: {statuses}")
    runs = {refund_run((seen / f"{number}.json").read_text(), stage) for number, (_, _, stage) in enumerate(REFUND_STEPS, 2)}
    if len(runs) != 1:
        raise WalkthroughError("the issue was claimed more than once")


def legible(frames, page, hidden):
    """The last frame still shows every command and every reviewed reply, and no frame shows what is private."""
    # A long line is wrapped at the edge of the terminal.
    last = "".join(frames.rstrip("\n─").rsplit("─\n", 1)[-1].split())
    for (command, _, _), reply in zip(REFUND_STEPS, replies(page)):
        for line in (command, *reply.splitlines()):
            if "".join(line.split()) not in last:
                raise WalkthroughError(f"the last frame does not show: {line}")
    if any(private in shown for private in hidden for shown in (frames, "".join(frames.split()))):
        raise WalkthroughError("a private path or name is on screen")


def main():
    root = Path(__file__).resolve().parents[1]
    trk = root / "target/debug/trk"
    try:
        for tool in ("vhs", "ttyd", "ffmpeg", "git"):
            if not shutil.which(tool):
                raise WalkthroughError(f"missing prerequisite: {tool}")
        if not trk.is_file():
            raise WalkthroughError("missing prerequisite: target/debug/trk (build it with cargo build --locked)")
        scratch = root / "target/scratch"
        scratch.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix="recording-", dir=scratch) as temporary:
            gif = record(root, trk, Path(temporary))
            target = root / RECORDING
            target.parent.mkdir(exist_ok=True)
            shutil.copyfile(gif, target)
            print(f"{RECORDING} has {target.stat().st_size} bytes")
    except (WalkthroughError, OSError, UnicodeError, ValueError, subprocess.TimeoutExpired) as error:
        print(f"nothing recorded: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
