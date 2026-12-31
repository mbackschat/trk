#!/usr/bin/env python3
"""Exercise the executable examples with disposable checkouts and real tools."""

import json
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile
import unittest

from record_handover import LARGEST, RECORDING, agreed, legible, replies
from walkthrough import PAGES, REFUND_CRITERIA, REFUND_STEPS, WalkthroughError, examples


ROOT = Path(__file__).resolve().parents[1]
SOURCES = ("README.md", "docs/walkthrough.md", "docs/scripts.md")
FRESH_OUTPUT = "PAY-1 Review\n"
OLD_OUTPUT = "PAY-1 Reviewed\n"


class WalkthroughTests(unittest.TestCase):
    def setUp(self):
        scratch = ROOT / "target/scratch/ex01"
        scratch.mkdir(parents=True, exist_ok=True)
        temporary = tempfile.TemporaryDirectory(prefix="test-tour-", dir=scratch)
        self.addCleanup(temporary.cleanup)
        self.checkout = Path(temporary.name)
        for name in (*SOURCES, "scripts/walkthrough.sh", "scripts/walkthrough.py"):
            source = ROOT / name
            if source.exists():
                target = self.checkout / name
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(source, target)
        self.run_tool("git", "init", "-q", check=True)
        self.trk = ROOT / "target/debug/trk"
        self.binary = self.checkout / "target/debug/trk"
        self.binary.parent.mkdir(parents=True)
        self.binary.symlink_to(self.trk)

    def run_tool(self, *args, **kwargs):
        return subprocess.run(args, cwd=self.checkout, stdout=subprocess.PIPE,
                              stderr=subprocess.STDOUT, text=True, **kwargs)

    def run_tour(self, *args, diagnostic=None, env=None):
        result = self.run_tool("scripts/walkthrough.sh", *args, env=env)
        if diagnostic is None:
            self.assertEqual(result.returncode, 0, result.stdout)
        else:
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn(diagnostic, result.stdout)
        return result.stdout

    def replace(self, name, old, new):
        path = self.checkout / name
        content = path.read_text()
        self.assertIn(old, content)
        path.write_text(content.replace(old, new, 1))

    def originals(self):
        return [(self.checkout / name).read_bytes() for name in SOURCES]

    def shim(self, condition, body):
        self.binary.unlink()
        real = shlex.quote(str(self.trk))
        self.binary.write_text(f'#!/bin/sh\nif {condition}; then\n{body.format(real=real)}\nfi\nexec {real} "$@"\n')
        self.binary.chmod(0o755)

    def test_EX_01_success(self):
        before = self.originals()
        self.run_tour()
        self.assertEqual(self.originals(), before)

    def test_EX_01_refusal_status_with_identical_output(self):
        self.shim('[ "$1" = finish ] && [ "$#" = 3 ] && [ "$3" = "Refund receipts show the currency" ]',
                  '{real} "$@"\nexit 0')
        self.run_tour(diagnostic="unexpected status")

    def test_EX_01_a_refusal_must_keep_the_claim(self):
        self.shim('[ "$1" = finish ] && [ "$#" = 3 ] && [ "$3" = "Refund receipts show the currency" ]',
                  '{real} "$@"\nstatus=$?\n{real} release 1 >/dev/null\nexit $status')
        self.run_tour(diagnostic="unexpected stored state after refused")

    def test_EX_01_review_reply_requires_stored_marks(self):
        self.shim('[ "$1" = finish ] && [ "$#" = 5 ] && [ "$4" = --met ]',
                  "printf 'PAY-1 Review\\n'\nexit 0")
        self.run_tour(diagnostic="unexpected stored state")

    def test_EX_01_missing_prerequisite(self):
        only = self.checkout / "tools"
        only.mkdir()
        for tool in ("dirname", "git", "jq", "python3", "sh", "sed", "xargs", "grep", "awk", "sort"):
            path = shutil.which(tool)
            self.assertIsNotNone(path, tool)
            (only / tool).symlink_to(path)
        self.run_tour(diagnostic="missing prerequisite: mdrun", env=dict(os.environ, PATH=str(only)))

    def test_EX_01_stale_excerpt(self):
        self.replace("README.md", FRESH_OUTPUT, OLD_OUTPUT)
        self.run_tour(diagnostic="stale or invalid excerpt")

    def test_EX_01_malformed_selected_input(self):
        self.replace("docs/scripts.md", "```output\nPAY-1 Todo", "```text\nPAY-1 Todo")
        self.run_tour(diagnostic="invalid input")

    def test_EX_01_examples_parse_in_dash(self):
        dash = shutil.which("dash")
        if dash is None:
            self.skipTest("dash is unavailable; replay still uses /bin/sh")
        for page in SOURCES[1:]:
            for block in examples(self.checkout / page, page):
                result = self.run_tool(dash, "-n", "-c", block.code)
                self.assertEqual(result.returncode, 0, f"{page}:{block.line}: {result.stdout}")

    def test_EX_02_record_validates_and_shows_changes(self):
        self.replace("docs/walkthrough.md", FRESH_OUTPUT, OLD_OUTPUT)
        self.run_tool("mdrun", "sync", "README.md", check=True)
        self.run_tour(diagnostic="output difference")
        output = self.run_tour("record")
        self.assertIn("-PAY-1 Reviewed", output)
        self.assertIn("+PAY-1 Review", output)
        self.assertIn("README.md", output)
        after = self.originals()
        self.run_tour()
        self.assertEqual(self.originals(), after)

    def test_EX_02_failed_record_preserves_all_sources(self):
        self.replace("docs/walkthrough.md", FRESH_OUTPUT, OLD_OUTPUT)
        self.replace("docs/scripts.md", "trk ls --all | grep -i export | awk '{print $1}' | sort",
                     "trk ls --all | grep -i export | awk '{print $1}' | sort\nexit 7")
        before = self.originals()
        self.run_tour("record", diagnostic="recording failed: unexpected status")
        self.assertEqual(self.originals(), before)

    def test_EX_02_a_failed_final_write_restores_all_sources(self):
        self.replace("docs/walkthrough.md", FRESH_OUTPUT, OLD_OUTPUT)
        self.run_tool("mdrun", "sync", "README.md", check=True)
        before = self.originals()
        tools = self.checkout / "tools"
        tools.mkdir()
        shim = tools / "git"
        real = shlex.quote(shutil.which("git"))
        shim.write_text('#!/bin/sh\ncase "$*" in\n"apply -p2 --whitespace=nowarn") printf broken > README.md; exit 1 ;;\nesac\n'
                        f'exec {real} "$@"\n')
        shim.chmod(0o755)
        env = dict(os.environ, PATH=f"{tools}{os.pathsep}{os.environ['PATH']}")
        self.run_tour("record", diagnostic="could not replace reviewed sources", env=env)
        self.assertEqual(self.originals(), before)

    def test_EX_03_the_picture_alone_proves_nothing(self):
        def stage(state, done, end, run="r1"):
            points = [{"text": text, "done": done} for text in REFUND_CRITERIA]
            return {"name": "PAY-1", "assignee": "anna", "state": state, "criteria": points,
                    "runs": [{"id": run, "member": "anna", "ended": end, "end": end}]}

        held, reviewed = stage("In Progress", False, None), stage("Review", True, "finished")
        with tempfile.TemporaryDirectory() as folder:
            def seen(statuses, *stages):
                (Path(folder) / "statuses").write_text("\n".join(statuses))
                for number, issue in enumerate(stages, 2):
                    (Path(folder) / f"{number}.json").write_text(json.dumps(issue))
                agreed(Path(folder))

            seen("0010", held, held, reviewed)
            for statuses, *stages in (("0000", held, held, reviewed), ("001", held, held, reviewed),
                                      ("0010", held, reviewed, reviewed), ("0010", held, held, held),
                                      ("0010", held, held, stage("Review", True, "finished", "r2"))):
                with self.assertRaises(WalkthroughError):
                    seen(statuses, *stages)

    def test_EX_04_every_reply_is_legible_and_nothing_private_is_shown(self):
        page = ROOT / PAGES[0]
        shown = "\n".join(f"> {step[0]}\n{reply}" for step, reply in zip(REFUND_STEPS, replies(page)))
        legible(f"> trk\n────\n{shown}\n────\n", page, ["/Users/"])
        for frames in (shown.replace("--met 1,2.", ""), f"/Users/anna\n────\n{shown}", f"{shown}\n────\n> clear"):
            with self.assertRaises(WalkthroughError):
                legible(frames, page, ["/Users/"])
        recording = ROOT / RECORDING
        self.assertEqual(recording.read_bytes()[:3], b"GIF")
        self.assertLess(recording.stat().st_size, LARGEST)
        self.assertNotIn("vhs", (ROOT / "scripts/check.sh").read_text())


if __name__ == "__main__":
    unittest.main()
