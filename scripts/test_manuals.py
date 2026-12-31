"""PK-01 manual inventory and candidate help checks."""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import manuals


ROOT_HELP = """trk: project task tracker for coding agents

All commands, details with trk COMMAND --help or trk guide TOPIC
  next [ID], ls [text]  Find work

Errors use the same exit conventions.
"""


def help_for(name):
    return f"""Example description for {name}

Usage: trk {name} [OPTIONS] [ID]

Arguments:
  [ID]  Select a single example

Options:
      --foo <TEXT>
          .literal \\ slash

      --bar[=<MODE>]
          Optional mode

  -h, --help
          Print help

See another reference.
"""


class PK01Fixtures(unittest.TestCase):
    def setUp(self):
        self.metadata = {
            name: {"args": ["--foo", "You said 'go'", "--bar=fast"], "guide": ["tour", "start"], "effect": "One synthetic effect."}
            for name in ("next", "ls", "guide")
        }
        self.replies = {(name, "--help"): help_for(name) for name in self.metadata}
        self.replies.update({
            ("--help",): ROOT_HELP,
            ("guide", "tour", "--section", "start"): "## Start\n\nExample guide.\n",
            ("guide", "tour", "--section", "the-agent-takes-an-issue"): "## The agent takes an issue\n",
        })

    def generate(self):
        with tempfile.TemporaryDirectory() as work:
            metadata = Path(work) / "manuals.json"
            metadata.write_text(json.dumps(self.metadata), encoding="utf-8")
            with patch.object(manuals, "METADATA", metadata), patch.object(manuals, "_command", side_effect=self.reply):
                return manuals.manuals(Path(sys.executable))

    def reply(self, _binary, _directory, *args):
        return self.replies[args]

    def test_PK_01_inventory_and_escaping(self):
        pages = self.generate()
        self.assertEqual(set(pages), {"trk.1", "trk-next.1", "trk-ls.1", "trk-guide.1"})
        next_page = pages["trk-next.1"].decode("utf-8")
        self.assertIn("[OPTIONS] [ID]", next_page)
        self.assertIn(r"\-\-bar[=<MODE>]", next_page)
        self.assertIn(r"\&.literal \e slash", next_page)
        self.assertIn(r"trk guide tour \-\-section start", next_page)
        self.assertIn("'You said '\"'\"'go'\"'\"''", next_page)

    def test_PK_01_missing_or_private_command_fails_inventory(self):
        listed = self.metadata.pop("next")
        with self.assertRaisesRegex(ValueError, "missing.*next"):
            self.generate()
        self.metadata["next"] = listed
        self.metadata["record"] = self.metadata["ls"]
        with self.assertRaisesRegex(ValueError, "record"):
            self.generate()
        self.replies["--help",] = ROOT_HELP.replace("Find work", "  Find work").replace("[text]", "[text], record")
        with self.assertRaisesRegex(ValueError, "record"):
            self.generate()

    def test_PK_01_candidate_help_must_match_command(self):
        self.replies["next", "--help"] = help_for("ls")
        with self.assertRaisesRegex(ValueError, "next.*Usage"):
            self.generate()
        self.replies["--help",] = ROOT_HELP.replace("All commands, details", "Commands and details")
        with self.assertRaisesRegex(ValueError, "command listing"):
            self.generate()

    def test_PK_01_rejects_stale_example_option(self):
        self.replies["next", "--help"] = help_for("next").replace("--foo", "--renamed")
        with self.assertRaisesRegex(ValueError, "next.*--foo"):
            self.generate()

    def test_PK_01_guide_must_return_a_section(self):
        self.replies["guide", "tour", "--section", "start"] = "# A whole guide\n"
        with self.assertRaisesRegex(ValueError, "tour.*start"):
            self.generate()
        self.replies["guide", "tour", "--section", "start"] = "## Another section\n"
        with self.assertRaisesRegex(ValueError, "tour.*start"):
            self.generate()


class PK01Candidate(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.pages = manuals.manuals(cls.binary)

    def test_PK_01_candidate_inventory_and_guides(self):
        self.assertIn("trk.1", self.pages)
        self.assertIn("trk-guide.1", self.pages)
        self.assertIn("trk-next.1", self.pages)
        self.assertNotIn("trk-record.1", self.pages)
        self.assertNotIn("trk-claim.1", self.pages)
        self.assertIn(rb"trk\-claim", self.pages["trk-next.1"])
        main = Path(__file__).resolve().parents[1] / "docs/man/trk.1"
        self.assertTrue(self.pages["trk.1"].startswith(main.read_bytes()))
        self.assertIn(b".SH EXIT STATUS", self.pages["trk.1"])
        self.assertIn(rb"trk guide plans \-\-section retry", self.pages["trk-create-many.1"])

    @unittest.skipUnless(shutil.which("mandoc"), "mandoc unavailable")
    def test_PK_01_candidate_manuals_render_with_help_options(self):
        with tempfile.TemporaryDirectory() as work:
            environment = {"HOME": work, "PATH": os.defpath, "LC_ALL": "C"}
            for filename, page in self.pages.items():
                with self.subTest(page=filename):
                    subprocess.run(["mandoc", "-Tlint"], input=page, check=True, timeout=5)
                    result = subprocess.run(["mandoc", "-Tutf8"], input=page, capture_output=True, check=True, timeout=5)
                    rendered = re.sub(r".\x08", "", result.stdout.decode("utf-8"))
                    self.assertFalse(result.stderr, result.stderr.decode("utf-8"))
                    self.assertIn("SYNOPSIS", rendered)
                    self.assertIn("OFFLINE GUIDE", rendered)
                    if filename == "trk.1":
                        self.assertIn("EXIT STATUS", rendered)
                        continue
                    name = filename.removeprefix("trk-").removesuffix(".1")
                    self.assertIn(f"trk {name}", rendered)
                    help_text = subprocess.run([self.binary, name, "--help"], cwd=work, env=environment,
                                               capture_output=True, check=True, timeout=5).stdout.decode("utf-8")
                    options = re.findall(r"^\s+(?:-\w, )?(--[\w-]+)", help_text, flags=re.MULTILINE)
                    self.assertIn("--help", options)
                    for option in options:
                        self.assertIn(option, rendered)
            self.assertEqual(list(Path(work).iterdir()), [])


if __name__ == "__main__":
    PK01Candidate.binary = Path(sys.argv.pop(1) if len(sys.argv) > 1 else shutil.which("trk") or "trk").resolve(strict=True)
    unittest.main()
