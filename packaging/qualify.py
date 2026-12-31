"""Try an archive as its user would, in a folder of its own, and remove that folder again (PK-02).

Exit code 0: all checks passed. 1: a check failed. 3: nothing failed, but a check was not run.
"""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tarfile
import tempfile
import time

import distribution

CHECKS = ("version", "help", "guide", "handover", "manuals")
MAN = "/usr/bin/man"


def call(command, environment, folder):
    result = subprocess.run(command, env=environment, cwd=folder, stdin=subprocess.DEVNULL, capture_output=True,
                            text=True, errors="replace", timeout=60)
    if result.returncode:
        words = " ".join([Path(command[0]).name, *command[1:]])
        raise ValueError(f"{words} exited {result.returncode}: {(result.stdout + result.stderr).strip()[:300]}")
    return result.stdout


def expect(text, part):
    if part not in text:
        raise ValueError(f"expected {part!r}, got {text.strip()[:300]!r}")


def isolate(prefix, work):
    """An empty home, and a search path that holds the installed program and git, nothing else."""
    (work / "tools").mkdir()
    (work / "tools/git").symlink_to(Path(shutil.which("git")).resolve())
    environment = {"LC_ALL": "C", "TRK_MEMBER": "qualify", "PATH": f"{prefix / 'bin'}{os.pathsep}{work / 'tools'}"}
    for variable in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME", "TMPDIR"):
        (work / variable).mkdir()
        environment[variable] = str(work / variable)
    (work / "project").mkdir()
    return environment


def exercise(prefix, work, version):
    """Run each check against the files below prefix and return (name, status, detail) for each."""
    environment = isolate(prefix, work)

    def trk(*args):
        return call([str(prefix / "bin/trk"), *args], environment, work / "project")

    def handover():
        trk("init", "demo", "--key", "PAY", "--backend", "sqlite")
        trk("new", "Refund currency", "--criterion", "Receipt shows EUR", "--state", "todo")
        expect(trk("next"), "PAY-1 In Progress")
        trk("note", "1", "Checked the receipt template")
        expect(trk("finish", "1", "Checked EUR", "--met", "1"), "PAY-1 Review")
        issue = json.loads(trk("show", "1", "--json", "state,criteria"))
        if issue["state"] != "Review" or not all(point["done"] for point in issue["criteria"]):
            raise ValueError(f"the stored issue differs from the handover: {issue}")

    def manuals():
        pages = str(prefix / "share/man")
        plain = environment | {"PATH": "/usr/bin:/bin", "MANPAGER": "cat", "PAGER": "cat"}
        for name in ["trk", *(f"trk-{command}" for command in distribution.manuals.inventory(trk("--help")))]:
            found = Path(call([MAN, "-M", pages, "-w", name], plain, work).strip())
            if not found.resolve().is_relative_to(prefix.resolve()):
                raise ValueError(f"man found {name} outside the archive: {found}")
        # man marks bold text by printing a letter, a backspace and the letter again.
        expect(re.sub(r".\x08", "", call([MAN, "-M", pages, "trk"], plain, work)), "WORK ON AN ISSUE")

    steps = {"version": lambda: expect(trk("--version"), f"trk {version}\n"), "help": lambda: expect(trk("--help"), "trk next"),
             "guide": lambda: expect(trk("guide"), "tour"), "handover": handover, "manuals": manuals}
    results = []
    for name in CHECKS:
        if name == "manuals" and not Path(MAN).exists():
            results.append((name, "not run", f"{MAN} is not installed"))
            continue
        started = time.monotonic()
        try:
            steps[name]()
            results.append((name, "passed", f"{time.monotonic() - started:.2f} s"))
        except (OSError, ValueError, KeyError, subprocess.TimeoutExpired) as error:
            results.append((name, "failed", str(error)))
    return results


def qualify(archive, allow_local_paths=False):
    try:
        record, files = distribution.verify(archive, allow_local_paths)
    except (OSError, ValueError, KeyError, tarfile.TarError) as error:
        return [("contents", "failed", str(error))]
    warning = f"; WARNING {record['finding']}" if record["finding"] else ""
    results = [("contents", "passed", f"{record['target']}, source {record['source_revision']}{warning}")]
    host, git = distribution.host_target(), shutil.which("git")
    if record["target"] != host or not git:
        why = f"needs {record['target']}, this machine is {host or 'not supported'}" if record["target"] != host else "git is missing"
        return results + [(name, "not run", why) for name in CHECKS]
    with tempfile.TemporaryDirectory(prefix="trk-qualify-") as temporary:
        prefix = Path(temporary) / "prefix"
        distribution.unpack(files, prefix)
        results += exercise(prefix, Path(temporary), record["version"])
    results.append(("removed", "failed" if Path(temporary).exists() else "passed", "temporary folder"))
    return results


def exit_code(results):
    statuses = {status for _, status, _ in results}
    return 1 if "failed" in statuses else 3 if "not run" in statuses else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--allow-local-paths", action="store_true")
    args = parser.parse_args()
    # Without this a stopped run would leave its folder behind.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    started = time.monotonic()
    results = qualify(args.archive.resolve(), args.allow_local_paths)
    for name, status, detail in results:
        print(f"{status:8} {name:9} {detail}")
    counts = ", ".join(f"{sum(s == status for _, s, _ in results)} {status}" for status in ("passed", "failed", "not run"))
    print(f"{counts}, {time.monotonic() - started:.1f} s")
    sys.exit(exit_code(results))


if __name__ == "__main__":
    main()
