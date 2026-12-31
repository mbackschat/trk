"""PK-02: qualification tries the program, says what it could not try and leaves nothing behind."""

import shutil
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import distribution
import qualify
from fixtures import INTEL, MAC, release

FAKE = """#!/bin/sh
case "$1" in
--version) echo "trk 0.0.0" ;;
--help) printf '  $ trk next\\n\\nAll commands, details with trk COMMAND --help or trk guide TOPIC\\n  next [ID]  take work\\n\\n' ;;
guide) echo "tour  A day with trk" ;;
init|new|note) echo ok ;;
next) echo "PAY-1 In Progress qualify  Refund currency" ;;
finish) FINISH ;;
show) echo '{"state":"Review","criteria":[{"done":true}]}' ;;
esac
"""


class PK02Qualification(unittest.TestCase):
    def setUp(self):
        self.work = tempfile.TemporaryDirectory()
        self.addCleanup(self.work.cleanup)
        self.folder = Path(self.work.name)
        self.scratch = self.folder / "scratch"
        self.scratch.mkdir()

    def prefix(self, finish):
        prefix = self.folder / "prefix"
        (prefix / "bin").mkdir(parents=True)
        (prefix / "share/man/man1").mkdir(parents=True)
        (prefix / "bin/trk").write_text(FAKE.replace("FINISH", finish))
        (prefix / "bin/trk").chmod(0o755)
        for page in ("trk", "trk-next", "trk-guide"):
            (prefix / f"share/man/man1/{page}.1").write_text(f'.TH {page.upper()} 1\n.SH "WORK ON AN ISSUE"\nbody\n')
        return prefix

    def statuses(self, results):
        return {name: status for name, status, _ in results}

    @unittest.skipUnless(shutil.which("git") and Path("/usr/bin/man").exists(), "needs git and man")
    def test_PK_02_runs_the_installed_program_and_its_manuals(self):
        results = qualify.exercise(self.prefix('echo "PAY-1 Review"'), self.scratch, "0.0.0")
        self.assertEqual(self.statuses(results), dict.fromkeys(qualify.CHECKS, "passed"), results)

    @unittest.skipUnless(shutil.which("git") and Path("/usr/bin/man").exists(), "needs git and man")
    def test_PK_02_a_refused_handover_and_a_missing_manual_fail(self):
        prefix = self.prefix("echo refused; exit 1")
        (prefix / "share/man/man1/trk-next.1").unlink()
        statuses = self.statuses(qualify.exercise(prefix, self.scratch, "0.0.0"))
        self.assertEqual((statuses["version"], statuses["handover"], statuses["manuals"]), ("passed", "failed", "failed"))

    def test_PK_02_another_machine_is_not_run_and_never_passed(self):
        folder = release(self.folder, [INTEL])
        with patch.object(distribution, "host_target", lambda: MAC), patch.object(distribution, "personal", dict):
            results = qualify.qualify(folder / f"trk-0.0.0-{INTEL}.tar.gz")
        statuses = self.statuses(results)
        self.assertEqual(statuses.pop("contents"), "passed")
        self.assertEqual(statuses, dict.fromkeys(qualify.CHECKS, "not run"))
        self.assertEqual(qualify.exit_code(results), 3)

    def test_PK_02_removes_its_folder_after_a_failure(self):
        folder = release(self.folder, [MAC])
        with patch.object(distribution, "host_target", lambda: MAC), patch.object(distribution, "personal", dict), \
                patch.object(tempfile, "tempdir", str(self.scratch)):
            results = qualify.qualify(folder / f"trk-0.0.0-{MAC}.tar.gz")
        self.assertEqual(self.statuses(results)["version"], "failed")
        self.assertEqual(self.statuses(results)["removed"], "passed")
        self.assertEqual(list(self.scratch.iterdir()), [])
        self.assertEqual(qualify.exit_code(results), 1)

    def test_PK_02_an_altered_archive_is_not_run_at_all(self):
        folder = release(self.folder, [MAC])
        path = folder / f"trk-0.0.0-{MAC}.tar.gz"
        path.write_bytes(path.read_bytes() + b"\0")
        results = qualify.qualify(path)
        self.assertEqual(self.statuses(results)["contents"], "failed")
        self.assertEqual(qualify.exit_code(results), 1)


if __name__ == "__main__":
    unittest.main()
