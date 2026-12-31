"""Verify the reviewed CLI examples and prepare candidate recordings."""

from dataclasses import dataclass
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import tempfile


PAGES = ("docs/walkthrough.md", "docs/scripts.md")
SOURCES = ("README.md", *PAGES)
EXCERPT = "docs/walkthrough.md region=refund-handover"
REFUND_STEPS = (
    ('trk next', 0, 'claimed'),
    ('trk finish 1 "Refund receipts show the currency"', 1, 'refused'),
    ('trk finish 1 "Refund receipts show the currency, tested with EUR and USD" --met 1,2', 0, 'reviewed'),
)
REFUND_CRITERIA = ("refund receipts show the currency", "a test covers EUR and USD")
REFUND_QUERY = ("show", "PAY-1", "--json", "name,state,assignee,criteria,runs")
FENCE = re.compile(r" {0,3}(`{3,}|~{3,})(.*)")


class WalkthroughError(Exception):
    pass


def capture(args, cwd, env=None, **options):
    return subprocess.run(args, cwd=cwd, env=env, encoding="utf-8",
                          stderr=subprocess.STDOUT, stdout=subprocess.PIPE, **options)


def require(result, message):
    if result.returncode:
        raise WalkthroughError(f"{message} (status {result.returncode})\n{result.stdout.rstrip()}")


def fixture(place, trk, env):
    """Initialize a fresh PAY checkout and return its path and Anna's environment."""
    place = place.resolve()
    checkout = place / "shop"
    checkout.mkdir(parents=True)
    for folder in ("home", "data", "config", "tmp", "bin"):
        (place / folder).mkdir()
    (place / "bin/trk").symlink_to(trk.absolute())
    clean = dict(
        PATH=str(place / "bin") + os.pathsep + env.get("PATH", os.defpath),
        HOME=str(place / "home"), XDG_DATA_HOME=str(place / "data"),
        XDG_CONFIG_HOME=str(place / "config"), TMPDIR=str(place / "tmp"),
        TRK_MEMBER="anna", TRK_AGENT="", GIT_CONFIG_NOSYSTEM="1", LC_ALL="C", TZ="UTC",
    )
    require(capture(["git", "init", "-q"], checkout, clean), "fixture setup failed")
    require(capture([trk, "init", "--key", "PAY", "--backend", "sqlite"], checkout, clean),
            "fixture setup failed")
    return checkout, clean


def check_refund(trk, checkout, env, stage):
    """Verify the stored refund handover stage and return the single run ID."""
    result = capture([trk, *REFUND_QUERY], checkout, env)
    require(result, f"unexpected stored state after {stage}")
    return refund_run(result.stdout, stage)


def refund_run(data, stage):
    reviewed = stage == "reviewed"
    try:
        issue = json.loads(data)
        run, = issue["runs"]
        criteria = issue["criteria"]
        if (issue["name"] == "PAY-1" and issue["assignee"] == run["member"] == "anna"
                and issue["state"] == ("Review" if reviewed else "In Progress")
                and tuple(point["text"] for point in criteria) == REFUND_CRITERIA
                and all(point["done"] is reviewed for point in criteria)
                and bool(run.get("ended")) == reviewed and run.get("end") == ("finished" if reviewed else None)
                and isinstance(run["id"], str) and run["id"]):
            return run["id"]
    except (ValueError, KeyError, TypeError):
        pass
    raise WalkthroughError(f"unexpected stored state after {stage}: expected PAY-1 held by Anna "
                           f"with both checks {'marked in Review' if reviewed else 'outstanding'}")


@dataclass
class Example:
    line: int
    code: str
    status: int = 0
    stage: str = ""


def examples(source, name):
    """Require each executable shell fence to have a corresponding capture."""
    blocks = []
    fence = None
    status = 0
    position = 0
    pending = None
    step = 0
    for line, text in enumerate(source.read_text(encoding="utf-8").splitlines(), 1):
        marker = FENCE.fullmatch(text)
        if fence is not None:
            if marker and marker[1][0] == fence[0] and len(marker[1]) >= len(fence) and not marker[2].strip():
                if pending is None:
                    code = "\n".join(body)
                    if not code.strip():
                        raise WalkthroughError(f"invalid input: {name}:{position} has an empty command")
                    pending = Example(position, code, status)
                    if name == PAGES[0] and step < len(REFUND_STEPS) and code == REFUND_STEPS[step][0]:
                        _, pending.status, pending.stage = REFUND_STEPS[step]
                        step += 1
                else:
                    blocks.append(pending)
                    pending = None
                status = 0
                fence = None
            else:
                body.append(text)
        elif marker:
            language = marker[2].strip()
            if language != ("sh" if pending is None else "output"):
                raise WalkthroughError(f"invalid input: {name}:{line} expected "
                                       f"{'a shell command' if pending is None else 'recorded output'}")
            fence, position, body = marker[1], line, []
        elif text.startswith("<!-- walkthrough:exit="):
            expected = re.fullmatch(r"<!-- walkthrough:exit=([1-9][0-9]*) -->", text)
            if pending is not None or status or not expected or int(expected[1]) > 255:
                raise WalkthroughError(f"invalid input: {name}:{line} has an invalid exit annotation")
            status = int(expected[1])
        elif text.strip() and (pending is not None or status):
            raise WalkthroughError(f"invalid input: {name}:{line} interrupts an example")

    if fence or pending is not None or status or not blocks or (name == PAGES[0] and step != len(REFUND_STEPS)):
        raise WalkthroughError(f"invalid input: {name} has missing or unclosed executable examples")
    return blocks


def instrument_shell(place, trk, blocks):
    """Observe mdrun's sequential shell blocks without changing their captures."""
    checked = []
    stages = []
    for index, block in enumerate(blocks, 1):
        patterns = "|".join(shlex.quote(block.code + end) for end in ("", "\n"))
        checked.append(f'  {index}) case "$2" in {patterns}) ;; *) exit 125 ;; esac ;;')
        if block.stage:
            path = shlex.quote(str(place / f"issue-{index}"))
            # As a session of its own, or this look would count as the reader's own and hide a claim that shows too little.
            command = shlex.join(("env", "TRK_SESSION=walkthrough-probe", str(trk), *REFUND_QUERY))
            stages.append(f'  {index}) {command} > {path} 2>&1 || : > {path}.failed ;;')
    counter = shlex.quote(str(place / "counter"))
    statuses = shlex.quote(str(place / "statuses"))
    script = f'''#!/bin/sh
[ "$#" -eq 2 ] && [ "$1" = -c ] || exit 125
index=0
[ ! -f {counter} ] || read -r index < {counter}
index=$((index + 1))
case "$index" in
{os.linesep.join(checked)}
  *) exit 125 ;;
esac
printf '%s\\n' "$index" > {counter} || exit 125
record_result() {{
    status=$?
    trap - EXIT
    set +e
    printf '%s\\n' "$status" >> {statuses} || exit 125
    case "$index" in
{os.linesep.join(stages)}
    esac
    exit "$status"
}}
code=$2
set --
trap record_result EXIT
set -e
eval "$code"
'''
    wrapper = place / "bin/sh"
    wrapper.write_text(script, encoding="utf-8")
    wrapper.chmod(0o700)


def replay(mdrun, trk, root, name, place, output=None):
    path = root / name
    blocks = examples(path, name)
    checkout, env = fixture(place, trk, os.environ)
    instrument_shell(place, trk, blocks)
    command = [mdrun, "--workdir", checkout, "verify", name]
    if output is not None:
        command += ["--output", output]
    comparison = capture(command, root, env)
    journal = place / "statuses"
    statuses = journal.read_text().splitlines() if journal.exists() else []
    run = None
    for index, (block, status) in enumerate(zip(blocks, statuses), 1):
        if status != str(block.status):
            raise WalkthroughError(f"unexpected status: {name}:{block.line} exited {status}, expected {block.status}")
        if block.stage:
            if (place / f"issue-{index}.failed").exists():
                raise WalkthroughError(f"unexpected stored state after {block.stage}: could not read PAY-1")
            current = refund_run((place / f"issue-{index}").read_text(encoding="utf-8"), block.stage)
            if run is not None and run != current:
                raise WalkthroughError(f"unexpected stored state after {block.stage}: PAY-1 changed runs")
            run = current
    if len(statuses) != len(blocks):
        raise WalkthroughError(f"replay failed: {name} ran {len(statuses)} of {len(blocks)} expected blocks\n"
                               f"{comparison.stdout.rstrip()}")
    if output is not None and not output.is_file():
        raise WalkthroughError(f"replay failed: mdrun did not write a candidate for {name}\n{comparison.stdout.rstrip()}")
    if comparison.returncode:
        if output is not None and comparison.returncode == 1 and path.read_bytes() != output.read_bytes():
            return comparison.stdout
        require(comparison, f"replay failed: {name}")
    return None


def sync(mdrun, directory, update=False):
    if update:
        require(capture([mdrun, "sync", "README.md"], directory), "excerpt update failed")
    require(capture([mdrun, "sync", "--check", "--require-include", EXCERPT, "README.md"], directory),
            "stale or invalid excerpt")


def verify(mdrun, trk, source, candidate, scratch, recording):
    for index, name in enumerate(PAGES):
        difference = replay(mdrun, trk, source, name, scratch / str(index), candidate / name)
        if difference is not None and not recording:
            raise WalkthroughError(f"output difference: {name}\n{difference.rstrip()}")


def publish(root, old, candidate, place):
    diff = capture(["git", "diff", "--no-index", "--no-ext-diff", "--no-textconv", "--no-color", "--no-renames", "--",
                    old.name, candidate.name], place)
    if diff.returncode == 0:
        return
    if diff.returncode != 1 or not diff.stdout.startswith("diff --git "):
        require(diff, "could not show candidate diff")
    if any((root / name).read_bytes() != (old / name).read_bytes() for name in SOURCES):
        raise WalkthroughError("reviewed sources changed during recording")
    command = ["git", "apply", "-p2", "--whitespace=nowarn"]
    require(capture([*command, "--check"], root, input=diff.stdout), "candidate does not apply")
    print(diff.stdout, end="", flush=True)
    written = capture(command, root, input=diff.stdout)
    if written.returncode:
        for name in SOURCES:
            (root / name).write_bytes((old / name).read_bytes())
    require(written, "could not replace reviewed sources")


def main(argv):
    if argv not in ([], ["record"]):
        print("Usage: scripts/walkthrough.sh [record]", file=sys.stderr)
        return 2
    recording = bool(argv)
    try:
        root = Path(__file__).resolve().parents[1]
        for tool in ("mdrun", "jq", "git", "sh", "sed", "xargs", "grep", "awk", "sort"):
            if not shutil.which(tool):
                raise WalkthroughError(f"missing prerequisite: {tool}")
        mdrun = Path(shutil.which("mdrun")).absolute()
        trk = root / "target/debug/trk"
        if not trk.is_file() or not os.access(trk, os.X_OK):
            raise WalkthroughError("missing prerequisite: target/debug/trk (build it with cargo build --locked)")
        scratch = root / "target/scratch"
        scratch.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix="walkthrough-", dir=scratch) as temporary:
            place = Path(temporary)
            old, candidate = place / "before", place / "candidate"
            for directory in (old, candidate):
                (directory / "docs").mkdir(parents=True)
            for name in SOURCES:
                shutil.copyfile(root / name, old / name)
            for name in PAGES:
                examples(old / name, name)
            if not recording:
                sync(mdrun, old)
            shutil.copyfile(old / "README.md", candidate / "README.md")
            verify(mdrun, trk, old, candidate, place / "replay", recording)
            if recording:
                sync(mdrun, candidate, update=True)
                for index, name in enumerate(PAGES):
                    replay(mdrun, trk, candidate, name, place / "validate" / str(index))
                publish(root, old, candidate, place)
    except (WalkthroughError, OSError, UnicodeError) as error:
        print(f"{'recording failed: ' if recording else ''}{error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
