"""PK-06: the npm package holds the programs of a release and starts the right one."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

import distribution
from fixtures import ARM, INTEL, MAC, members, program, release
import npm


class Package(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.place = Path(temporary.name)

    def made(self, **kwargs):
        dist = self.place / f"dist{len(list(self.place.iterdir()))}"
        dist.mkdir()
        return npm.package(release(dist, **kwargs), "0.0.0")

    def test_PK_06_has_the_bytes_of_the_release_and_runs_nothing_when_installed(self):
        name, data = self.made()
        self.assertEqual(name, "trk-cli-0.0.0.tgz")
        self.assertEqual(self.made()[1], data)
        found = {info.name: (info.mode, content) for info, content in members(data)}
        for target in (MAC, INTEL, ARM):
            self.assertEqual(found[f"package/programs/{target}/trk"], (0o755, program(target)))
            self.assertIn(f"package/programs/{target}/THIRD_PARTY_NOTICES.txt", found)
        self.assertEqual(found["package/bin/trk"][0], 0o755)
        about = json.loads(found["package/package.json"][1])
        self.assertEqual((about["name"], about["version"], about["bin"]), ("trk-cli", "0.0.0", {"trk": "bin/trk"}))
        self.assertEqual((about["os"], about["cpu"]), (["darwin", "linux"], ["arm64", "x64"]))
        # Nothing runs at installation and nothing else is fetched. Sandboxes forbid both.
        self.assertFalse({"scripts", "dependencies", "optionalDependencies"} & set(about))
        for page in about["man"]:
            self.assertIn("package/" + page.removeprefix("./"), found)
        self.assertTrue({"package/README.md", "package/LICENSE"} <= set(found))

    def test_PK_06_refuses_what_is_not_one_release(self):
        with self.assertRaises((ValueError, OSError)):
            self.made(targets=(MAC, ARM))
        dist = release(self.place)
        with self.assertRaises((ValueError, OSError)):
            npm.package(dist, "0.0.1")
        other = next(self.place.glob(f"*{ARM}*"))
        other.write_bytes(other.read_bytes()[:-1] + b"x")
        with self.assertRaisesRegex(ValueError, "checksum"):
            npm.package(dist, "0.0.0")

    def installed(self):
        """As npm does it: a relative link in a folder on the path leads to the package."""
        package = self.place / "lib/node_modules/trk-cli"
        for target in (MAC, INTEL, ARM):
            (package / "programs" / target).mkdir(parents=True)
            stand_in = package / "programs" / target / "trk"
            stand_in.write_text(f'#!/bin/sh\necho "{target}"\nprintf "<%s>" "$@"\nexit 7\n')
            stand_in.chmod(0o755)
        for folder in (package / "bin", self.place / "bin", self.place / "fake"):
            folder.mkdir()
        (package / "bin/trk").write_bytes(npm.LAUNCHER.read_bytes())
        (package / "bin/trk").chmod(0o755)
        (self.place / "bin/trk").symlink_to("../lib/node_modules/trk-cli/bin/trk")
        # A second link with a full address, as in a folder of the user.
        (self.place / "own").symlink_to(self.place / "bin/trk")

    def start(self, link, system):
        fake = self.place / "fake/uname"
        fake.write_text(f"#!/bin/sh\necho '{system}'\n")
        fake.chmod(0o755)
        environment = {"PATH": f"{fake.parent}{os.pathsep}{os.defpath}"}
        return subprocess.run([link, "note", "two words", ""], capture_output=True, text=True, env=environment, cwd="/")

    def test_PK_06_starts_the_program_for_the_system_with_all_arguments(self):
        self.installed()
        systems = {"Darwin arm64": MAC, "Linux x86_64": INTEL, "Linux aarch64": ARM}
        for link in (self.place / "bin/trk", self.place / "own"):
            for system, target in systems.items():
                done = self.start(link, system)
                self.assertEqual((done.returncode, done.stdout, done.stderr), (7, f"{target}\n<note><two words><>", ""), system)

    def test_PK_06_an_unknown_system_gets_a_clear_message(self):
        self.installed()
        done = self.start(self.place / "bin/trk", "Darwin x86_64")
        self.assertEqual((done.returncode, done.stdout), (1, ""))
        self.assertEqual(done.stderr, "error: there is no trk for Darwin x86_64\n")


if __name__ == "__main__":
    unittest.main()
