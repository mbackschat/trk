"""PK-03: each platform of the formula gets its own archive and digest, and others are refused."""

import shutil
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import distribution
import verify_homebrew
from fixtures import ARM, INTEL, MAC, archive, release

URL = "https://example.invalid/releases"

FAKE = """#!/bin/sh
case "$1" in
--version) echo "trk VERSION" ;;
ls) echo "PAY-1 Review" ;;
finish) FINISH ;;
*) echo ok ;;
esac
"""


class PK03(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.folder = Path(work.name)
        # The fixtures have a version of their own, whatever the next release is called.
        for name, stand_in in (("personal", dict), ("cargo_version", lambda *_: "0.0.0")):
            patcher = patch.object(distribution, name, stand_in)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.dist = self.folder / "dist"
        self.dist.mkdir()
        release(self.dist)

    def formula(self, url=URL):
        return distribution.formula(self.dist, url, "https://example.invalid/trk")

    def written(self, text):
        path = self.folder / "trk.rb"
        path.write_text(text)
        return path


class PK03Generator(PK03):
    def test_PK_03_every_platform_gets_its_archive_and_digest(self):
        text = self.formula()
        sums = distribution.checksums((self.dist / "SHA256SUMS").read_text())
        for name, digest in sums.items():
            self.assertIn(f'url "{URL}/{name}"\n', text)
            self.assertIn(f'sha256 "{digest}"', text)
        self.assertNotIn("  revision", text)
        shutil.rmtree(self.dist)
        self.dist.mkdir()
        release(self.dist, package_revision=2)
        self.assertIn("\n  revision 1\n", self.formula())
        self.assertNotIn("{{", text)

    def test_PK_03_refuses_a_missing_or_unsupported_platform(self):
        listed = (self.dist / "SHA256SUMS").read_text()
        (self.dist / "SHA256SUMS").write_text("".join(line for line in listed.splitlines(True) if INTEL not in line))
        with self.assertRaisesRegex(ValueError, f"no archive.*{INTEL}"):
            self.formula()
        (self.dist / "SHA256SUMS").write_text(listed + "0" * 64 + "  trk-0.0.0-x86_64-apple-darwin.tar.gz\n")
        with self.assertRaisesRegex(ValueError, "unsupported platform.*x86_64-apple-darwin"):
            self.formula()

    def test_PK_03_refuses_an_altered_archive_and_mixed_builds(self):
        name, data = archive(ARM, source="b" * 40)
        (self.dist / name).write_bytes(data)
        with self.assertRaisesRegex(ValueError, "checksum"):
            self.formula()
        sums = distribution.checksums((self.dist / "SHA256SUMS").read_text()) | {name: distribution.sha(data)}
        (self.dist / "SHA256SUMS").write_text("".join(f"{digest}  {file}\n" for file, digest in sums.items()))
        with self.assertRaisesRegex(ValueError, "different builds"):
            self.formula()

    def test_PK_03_refuses_addresses_that_carry_secrets_or_code(self):
        for url in ("https://user:token@example.invalid/r", "https://example.invalid/r?token=1", "http://example.invalid/r",
                    'https://example.invalid/"#{system}', "/plain/path", "https://example.invalid/r#x"):
            with self.subTest(url), self.assertRaisesRegex(ValueError, "address"):
                self.formula(url)


@unittest.skipUnless(shutil.which("ruby"), "needs ruby")
class PK03Verification(PK03):
    def statuses(self, text):
        return {name: status for name, status, _ in verify_homebrew.check(self.written(text), self.dist, install=False, brew=False)}

    def test_PK_03_accepts_the_generated_formula(self):
        statuses = self.statuses(self.formula(self.dist.as_uri()))
        for name in ("syntax", "macos arm", "linux intel", "linux arm", "macos intel refused"):
            self.assertEqual(statuses[name], "passed", name)
        self.assertEqual(statuses["brew install"], "not run")

    def test_PK_03_finds_a_wrong_digest_address_or_refusal(self):
        text = self.formula()
        sums = distribution.checksums((self.dist / "SHA256SUMS").read_text())
        mac, intel = sums[f"trk-0.0.0-{MAC}.tar.gz"], sums[f"trk-0.0.0-{INTEL}.tar.gz"]
        cases = {
            "linux intel": text.replace(intel, mac),
            "macos arm": text.replace(f"{MAC}.tar.gz", f"{INTEL}.tar.gz"),
            "macos intel refused": text.replace("    depends_on arch: :arm64\n  end\n\n  on_linux", "  end\n\n  on_linux"),
            "syntax": text + "end\n",
        }
        for name, changed in cases.items():
            with self.subTest(name):
                self.assertNotEqual(changed, text)
                self.assertEqual(self.statuses(changed)[name], "failed")

    def test_PK_03_install_and_test_blocks_work_in_a_disposable_prefix(self):
        formula = self.written(self.formula())
        for label, version, finish, works in (("good", "0.0.0", "echo ok", True), ("version", "9.9.9", "echo ok", False),
                                              ("handover", "0.0.0", "exit 1", False)):
            staging = self.folder / label
            (staging / "bin").mkdir(parents=True)
            (staging / "share/man/man1").mkdir(parents=True)
            (staging / "share/doc/trk").mkdir(parents=True)
            (staging / "bin/trk").write_text(FAKE.replace("VERSION", version).replace("FINISH", finish))
            (staging / "bin/trk").chmod(0o755)
            (staging / "share/man/man1/trk.1").write_text(".TH TRK 1\n")
            (staging / "share/doc/trk/README.md").write_text("private\n")
            with self.subTest(label):
                if works:
                    installed = verify_homebrew.stage(formula, staging, self.folder / f"{label}-prefix", "macos", "arm")
                    self.assertEqual(installed, ["bin/trk", "share/doc/trk/README.md", "share/man/man1/trk.1"])
                else:
                    with self.assertRaises(ValueError):
                        verify_homebrew.stage(formula, staging, self.folder / f"{label}-prefix", "macos", "arm")


if __name__ == "__main__":
    unittest.main()
