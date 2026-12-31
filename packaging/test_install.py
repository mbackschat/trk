"""PK-05: one command installs and updates trk, and nothing half finished or unchecked replaces a working program."""

import hashlib
import io
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import tempfile
import unittest

import distribution

SCRIPT = Path(__file__).with_name("install.sh")
TARGET = distribution.host_target()
# Stands for GitHub: answers `curl -fsSL -o FILE ADDRESS`, or the same of wget, from a folder.
DOWNLOAD = """#!/bin/sh
while [ $# -gt 1 ]; do case $1 in -o | -O) file=$2 ;; esac; shift; done
echo "$1" >> "$RELEASES/calls"
case $1 in
    https://github.com/mbackschat/trk/releases/latest/download/*) cp "$RELEASES/latest/${1##*/}" "$file" ;;
    https://github.com/mbackschat/trk/releases/download/v*) rest=${1#*/releases/download/}; cp "$RELEASES/$rest" "$file" ;;
    *) exit 2 ;;
esac 2>/dev/null
"""


def pack(folder, version, pages=("trk.1", "trk-next.1"), target=TARGET, program=None):
    """An archive with a script in place of the program."""
    folder.mkdir(parents=True, exist_ok=True)
    top = f"trk-{version}-{target}"
    files = {"bin/trk": program or f"#!/bin/sh\necho trk {version}\n", "share/doc/trk/README.md": "Read\n", **{f"share/man/man1/{page}": page for page in pages}}
    data = io.BytesIO()
    with tarfile.open(fileobj=data, mode="w:gz") as tar:
        for name, text in files.items():
            info = tarfile.TarInfo(f"{top}/{name}")
            info.size, info.mode = len(text), 0o755 if name == "bin/trk" else 0o644
            tar.addfile(info, io.BytesIO(text.encode()))
    (folder / f"{top}.tar.gz").write_bytes(data.getvalue())
    digest = hashlib.sha256(data.getvalue()).hexdigest()
    (folder / "SHA256SUMS").write_text(f"{'0' * 64}  trk-{version}-another-system.tar.gz\n{digest}  {top}.tar.gz\n")


@unittest.skipUnless(TARGET, f"no trk for {platform.platform()}")
class PK05Install(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name).resolve()
        self.releases, self.tools, self.home = self.root / "releases", self.root / "tools", self.root / "home of anna"
        for path in (self.releases, self.tools, self.home, self.root / "tmp"):
            path.mkdir()
        self.tool("curl", DOWNLOAD)

    def tool(self, name, text):
        (self.tools / name).write_text(text)
        (self.tools / name).chmod(0o755)

    def run_it(self, *arguments, path=None):
        environment = {"HOME": str(self.home), "PATH": path or f"{self.home}/.local/bin:{self.tools}:/usr/bin:/bin", "RELEASES": str(self.releases), "TMPDIR": str(self.root / "tmp")}
        # Read from standard input, as in the documented command.
        ran = subprocess.run(["sh", "-s", "--", *arguments], input=SCRIPT.read_text(), text=True, capture_output=True, env=environment)
        self.assertEqual(os.listdir(self.root / "tmp"), [], "temporary files stay behind")
        return ran.returncode, ran.stdout + ran.stderr

    def version(self):
        return subprocess.run([self.home / ".local/bin/trk"], text=True, capture_output=True).stdout.strip()

    def test_PK_05_installs_updates_and_repeats_with_one_command(self):
        pack(self.releases / "latest", "0.1.0", ("trk.1", "trk-old.1"))
        code, text = self.run_it()
        self.assertEqual((code, self.version()), (0, "trk 0.1.0"), text)
        self.assertIn("trk 0.1.0 is installed", text)
        self.assertEqual(self.run_it()[1], "trk 0.1.0 is up to date\n")
        (self.releases / "latest" / f"trk-0.1.0-{TARGET}.tar.gz").unlink()
        pack(self.releases / "latest", "0.2.0")
        code, text = self.run_it()
        self.assertEqual((code, self.version()), (0, "trk 0.2.0"), text)
        self.assertIn("before: trk 0.1.0", text)
        # Pages of commands that no longer exist go, and so does nothing else.
        self.assertEqual(sorted(os.listdir(self.home / ".local/share/man/man1")), ["trk-next.1", "trk.1"])
        self.assertEqual(sorted(os.listdir(self.home / ".local/bin")), ["trk"])

    def test_PK_05_takes_only_the_archive_of_this_system_and_a_named_version(self):
        pack(self.releases / "v0.1.0", "0.1.0")
        code, text = self.run_it("--version", "0.1.0")
        self.assertEqual(code, 0, text)
        address = "https://github.com/mbackschat/trk/releases/download/v0.1.0"
        self.assertEqual((self.releases / "calls").read_text().split(), [f"{address}/SHA256SUMS", f"{address}/trk-0.1.0-{TARGET}.tar.gz"])
        code, text = self.run_it("--version", "0.1.9")
        self.assertEqual(code, 1)
        self.assertIn("there is no release at", text)

    def test_PK_05_a_folder_needs_no_download_and_a_slim_system_only_wget(self):
        pack(self.root / "stick", "0.1.0")
        pack(self.releases / "latest", "0.2.0")
        (self.tools / "curl").unlink()
        # Only what the script calls, as in a small image.
        slim = self.root / "slim"
        slim.mkdir()
        for name in ("sh", "uname", "mktemp", "rm", "sed", "grep", "tar", "gzip", "dirname", "mkdir", "cp", "chmod", "mv", "cat", "shasum", "sha256sum"):
            if found := shutil.which(name, path="/usr/bin:/bin"):
                (slim / name).symlink_to(found)
        path = f"{self.home}/.local/bin:{self.tools}:{slim}"
        code, text = self.run_it("--from", str(self.root / "stick"), path=path)
        self.assertEqual((code, self.version()), (0, "trk 0.1.0"), text)
        code, text = self.run_it(path=path)
        self.assertEqual((code, self.version()), (1, "trk 0.1.0"), text)
        self.assertIn("neither curl nor wget", text)
        self.tool("wget", DOWNLOAD)
        code, text = self.run_it(path=path)
        self.assertEqual((code, self.version()), (0, "trk 0.2.0"), text)
        # Without a word about a missing program, such as cmp in the image of Fedora (2026-12-31).
        self.assertEqual(self.run_it(path=path)[1], "trk 0.2.0 is up to date\n")

    def test_PK_05_a_second_name_of_the_folder_is_not_another_trk(self):
        pack(self.releases / "latest", "0.1.0")
        # Fedora has /usr/local/sbin as a link to /usr/local/bin, and first on the path.
        (self.home / ".local/bin").mkdir(parents=True)
        (self.home / ".local/sbin").symlink_to("bin")
        text = self.run_it(path=f"{self.home}/.local/sbin:{self.home}/.local/bin:{self.tools}:/usr/bin:/bin")[1]
        self.assertNotIn("Another trk", text)

    def test_PK_05_what_is_altered_broken_or_missing_replaces_nothing(self):
        latest = self.releases / "latest"
        pack(latest, "0.1.0")
        self.run_it()
        name = f"trk-0.2.0-{TARGET}.tar.gz"
        (latest / f"trk-0.1.0-{TARGET}.tar.gz").unlink()

        def altered():
            pack(latest, "0.2.0")
            (latest / name).write_bytes((latest / name).read_bytes() + b"x")

        def unlisted():
            pack(latest, "0.2.0")
            (latest / "SHA256SUMS").write_text(f"{'0' * 64}  other.tar.gz\n")

        def does_not_start():
            pack(latest, "0.2.0", program="#!/bin/sh\nexit 1\n")

        def another_version():
            pack(latest, "0.2.0", program="#!/bin/sh\necho trk 9.9.9\n")

        def missing():
            (latest / name).unlink()

        for prepare, cause in [(altered, "checksum"), (unlisted, "no archive"), (does_not_start, "does not run"), (another_version, "does not run"), (missing, "no archive")]:
            with self.subTest(cause=prepare.__name__):
                prepare()
                code, text = self.run_it()
                self.assertEqual((code, self.version()), (1, "trk 0.1.0"), text)
                self.assertIn(cause, text)
                self.assertIn("Nothing was changed", text)

    def test_PK_05_says_if_another_program_would_run_or_none(self):
        pack(self.releases / "latest", "0.1.0")
        text = self.run_it(path=f"{self.tools}:/usr/bin:/bin")[1]
        self.assertIn("not on your PATH", text)
        self.tool("trk", "#!/bin/sh\necho trk 0.0.0\n")
        text = self.run_it(path=f"{self.tools}:{self.home}/.local/bin:/usr/bin:/bin")[1]
        self.assertIn(f"{self.tools}/trk", text)

    def test_PK_05_another_system_is_refused_by_name(self):
        self.tool("uname", "#!/bin/sh\n[ \"$1\" = -m ] && echo x86_64 || echo Darwin\n")
        code, text = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn("Darwin x86_64", text)


if __name__ == "__main__":
    unittest.main()
