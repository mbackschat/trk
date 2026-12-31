"""The build folder stays small: the owner found 4.6 GB in it on 2026-12-31, because only target/debug was watched."""

from pathlib import Path
import os
import subprocess
import tempfile
import unittest

TIDY = Path(__file__).with_name("tidy.sh")


class Tidy(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.place = Path(temporary.name)
        self.target = self.place / "target"
        for folder in ("scratch/copy", "aarch64-apple-darwin/release", "x86_64-unknown-linux-musl/release", "debug", "release", "tools"):
            (self.target / folder).mkdir(parents=True)
        tools = self.place / "bin"
        tools.mkdir()
        # Sizes come from files here, and what cargo would clean is only written down.
        for name, text in {"du": 'cat "$2/size" 2>/dev/null || echo "1 $2"', "cargo": f'echo "$@" >> "{self.place}/cleaned"'}.items():
            (tools / name).write_text(f"#!/bin/sh\n{text}\n")
            (tools / name).chmod(0o755)
        self.environment = {"PATH": f"{tools}{os.pathsep}{os.defpath}"}

    def tidy(self, **sizes):
        for folder, size in sizes.items():
            (self.target / folder / "size").write_text(f"{size}\t{folder}\n")
        done = subprocess.run([TIDY, self.target], capture_output=True, text=True, env=self.environment, check=True)
        self.assertEqual(done.stderr, "")
        cleaned = self.place / "cleaned"
        return cleaned.read_text().splitlines() if cleaned.exists() else []

    def test_removes_throwaway_copies_and_builds_of_releases_only(self):
        self.assertEqual(self.tidy(debug=2100, release=700), [])
        self.assertEqual(sorted(path.name for path in self.target.iterdir()), ["debug", "release", "tools"])

    def test_each_profile_has_its_own_limit(self):
        cleaned = self.tidy(debug=2100, release=1100)
        self.assertEqual({line.split("--profile ")[1].split()[0] for line in cleaned}, {"release"})
        # Our own code first, and everything only if that was not enough.
        self.assertTrue(cleaned[0].endswith("--package trk") and cleaned[1].endswith("--profile release"), cleaned)

    def test_works_without_a_build_folder(self):
        done = subprocess.run([TIDY, self.place / "none"], capture_output=True, text=True, env=self.environment)
        self.assertEqual((done.returncode, done.stdout, done.stderr), (0, "", ""))


if __name__ == "__main__":
    unittest.main()
