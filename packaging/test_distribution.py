"""PK-02: the archive holds exactly what was checked, for the right machine and without local paths."""

import json
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import distribution
from fixtures import ARM, INTEL, MAC, archive, elf, files, macho, members, release, repack

TOP = "trk-0.0.0-aarch64-apple-darwin"


def entry(name, content=b"x", kind=tarfile.REGTYPE, link=""):
    info = tarfile.TarInfo(name)
    info.type, info.linkname, info.mode = kind, link, 0o644
    return info, content


def inspect(name, data, **kwargs):
    return distribution.inspect(data, name, own=kwargs.pop("own", {}), **kwargs)


class PK02Content(unittest.TestCase):
    def test_PK_02_same_input_gives_same_bytes(self):
        name, data = archive()
        backwards = dict(reversed(list(files(macho()).items())))
        self.assertEqual(distribution.assemble(MAC, "0.0.0", backwards, "unknown"), (name, data))
        record, content = inspect(name, data)
        self.assertEqual((record["target"], record["version"], record["source_revision"]), (MAC, "0.0.0", "unknown"))
        self.assertEqual(record["binary_sha256"], distribution.sha(content["bin/trk"]))
        infos = [info for info, _ in members(data)]
        self.assertEqual([info.name for info in infos], sorted(info.name for info in infos))
        self.assertEqual({(info.uid, info.gid, info.mtime, info.uname) for info in infos}, {(0, 0, 0, "")})

    def test_PK_02_refuses_any_other_content(self):
        name, data = archive()
        good = members(data)
        page = f"{TOP}/share/man/man1/trk-next.1"
        readme = f"{TOP}/share/doc/trk/README.md"

        def with_(path, content=None, **attributes):
            result = []
            for info, old in members(data):
                if info.name == path:
                    old = old if content is None else content
                    for key, value in attributes.items():
                        setattr(info, key, value)
                result.append((info, old))
            return result

        cases = {
            "missing": ([item for item in good if item[0].name != page], "missing.*trk-next.1"),
            "additional": (good + [entry(f"{TOP}/share/doc/trk/notes.txt")], "unexpected.*notes.txt"),
            "duplicated": (good + [good[0]], "twice"),
            "changed": (with_(readme, b"other\n"), "changed.*README.md"),
            "mode": (with_(f"{TOP}/bin/trk", mode=0o644), "order, owner, mode or time"),
            "time": (with_(readme, mtime=5), "order, owner, mode or time"),
            "order": (good[::-1], "order, owner, mode or time"),
            "symbolic link": (good + [entry(f"{TOP}/share/x", b"", tarfile.SYMTYPE, "/etc/passwd")], "link"),
            "hard link": (good + [entry(f"{TOP}/share/x", b"", tarfile.LNKTYPE, readme)], "link"),
            "folder entry": (good + [entry(f"{TOP}/share", b"", tarfile.DIRTYPE)], "not a regular file"),
            "absolute": (good + [entry("/tmp/x")], "unsafe path"),
            "parent": (good + [entry(f"{TOP}/../x")], "unsafe path"),
            "second top": (good + [entry("other/x")], "unsafe path"),
        }
        for label, (entries, message) in cases.items():
            with self.subTest(label), self.assertRaisesRegex(ValueError, message):
                inspect(name, repack(entries))

    def test_PK_02_refuses_a_declared_file_that_has_no_place(self):
        name, data = archive(**{"etc/hook.sh": b"x"})
        with self.assertRaisesRegex(ValueError, "unexpected.*etc/hook.sh"):
            inspect(name, data)

    def test_PK_02_refuses_the_wrong_program_for_the_target(self):
        cases = {
            "Mach-O in Linux": (INTEL, macho()),
            "arm in x86": (INTEL, elf(183)),
            "x86 in arm": (ARM, elf(62)),
            "ELF on macOS": (MAC, elf(183)),
            "Intel Mac": (MAC, macho(cpu=0x01000007)),
            "universal": (MAC, b"\xca\xfe\xba\xbe" + b"\0" * 60),
            "foreign library": (MAC, macho(dylib="/opt/homebrew/lib/libssl.dylib")),
            "interpreter": (INTEL, elf(interpreter=True)),
            "needed library": (INTEL, elf(needed=True)),
            "cut off": (INTEL, elf()[:80]),
        }
        for label, (target, binary) in cases.items():
            with self.subTest(label), self.assertRaisesRegex(ValueError, "executable"):
                inspect(*archive(target, binary))
        for target in (MAC, INTEL, ARM):
            inspect(*archive(target))

    def test_PK_02_refuses_local_paths_unless_asked_and_then_records_them(self):
        leaking = macho(tail=b"/Users/somebody/.cargo/registry/src/x.rs\0")
        with self.assertRaisesRegex(ValueError, "1 path.*home folder"):
            inspect(*archive(binary=leaking))
        record, _ = inspect(*archive(binary=leaking), allow_local_paths=True)
        self.assertEqual(record["local_paths_in_binary"], 1)
        named, own = archive(binary=macho(tail=b"by zebedee\0")), {"user name": b"zebedee"}
        with self.assertRaisesRegex(ValueError, "user name"):
            inspect(*named, own=own)
        self.assertIn("user name", inspect(*named, own=own, allow_local_paths=True)[0]["finding"])
        self.assertEqual(inspect(*archive(), own=own)[0]["finding"], "")
        # The public addresses are in the program, because it says how to install and update. Any other place of this user is not.
        address = archive(binary=macho(tail=b"brew install mbackschat/tap/trk, github.com/mbackschat/trk/releases"))
        self.assertEqual(inspect(*address, own={"user name": b"mbackschat"})[0]["finding"], "")
        with self.assertRaisesRegex(ValueError, "user name"):
            inspect(*archive(binary=macho(tail=b"mbackschat/notes")), own={"user name": b"mbackschat"})

    def test_PK_02_never_accepts_local_paths_in_texts(self):
        name, data = archive(**{"share/doc/trk/README.md": b"see /home/somebody/notes\n"})
        with self.assertRaisesRegex(ValueError, "README.md"):
            inspect(name, data, allow_local_paths=True)

    def test_PK_02_refuses_a_record_that_does_not_describe_the_archive(self):
        name, data = archive()
        for field, value in (("target", INTEL), ("version", "0.0.1"), ("local_paths_in_binary", 7), ("binary_sha256", "0" * 64)):
            entries = []
            for info, content in members(data):
                if info.name.endswith("BUILD.json"):
                    content = json.dumps(json.loads(content) | {field: value}).encode()
                entries.append((info, content))
            with self.subTest(field), self.assertRaisesRegex(ValueError, "BUILD.json"):
                inspect(name, repack(entries))

    def test_PK_02_checksum_list_must_name_the_archive(self):
        with tempfile.TemporaryDirectory() as work:
            folder = release(Path(work), [MAC])
            path = folder / f"{TOP}.tar.gz"
            distribution.verify(path, own={})
            path.write_bytes(path.read_bytes() + b"\0")
            with self.assertRaisesRegex(ValueError, "checksum"):
                distribution.verify(path, own={})
            (folder / "SHA256SUMS").write_text("")
            with self.assertRaisesRegex(ValueError, "checksum"):
                distribution.verify(path, own={})


class PK02Build(unittest.TestCase):
    def setUp(self):
        self.work = tempfile.TemporaryDirectory()
        self.addCleanup(self.work.cleanup)
        self.folder = Path(self.work.name)
        for target, content in ((MAC, macho()), (INTEL, elf())):
            (self.folder / target).write_bytes(content)
        patches = (
            patch.object(distribution.manuals, "manuals", lambda binary: {"trk.1": b".TH TRK 1\n"}),
            patch.object(distribution, "version_of", lambda binary: "trk 0.0.0\n"),
            patch.object(distribution, "cargo_version", lambda *_: "0.0.0"),
            patch.object(distribution.notices, "third_party", lambda root, target, binary: b"notices\n"),
            patch.object(distribution, "personal", dict),
        )
        for item in patches:
            item.start()
            self.addCleanup(item.stop)

    def build(self, **binaries):
        inputs = {target: self.folder / name for target, name in binaries.items()}
        distribution.build(inputs, self.folder / "out", "a" * 40, manuals_from=self.folder / MAC)
        return self.folder / "out"

    def test_PK_02_writes_nothing_until_every_input_passed(self):
        with self.assertRaisesRegex(ValueError, "executable"):
            self.build(**{MAC: MAC, ARM: INTEL})
        self.assertFalse((self.folder / "out").exists())
        out = self.build(**{MAC: MAC, INTEL: INTEL})
        listed = distribution.checksums((out / "SHA256SUMS").read_text())
        self.assertEqual(len(listed), 2)
        for name in listed:
            distribution.verify(out / name, own={})
        with self.assertRaises(FileExistsError):
            self.build(**{MAC: MAC})

    def test_PK_02_manuals_come_from_the_same_version(self):
        with patch.object(distribution, "version_of", lambda binary: "trk 9.9.9\n"), self.assertRaisesRegex(ValueError, "9.9.9"):
            self.build(**{MAC: MAC})

    def test_PK_02_refuses_an_unknown_target_and_a_loose_revision(self):
        with self.assertRaisesRegex(ValueError, "unsupported target.*aarch64-apple-darwin"):
            self.build(**{"x86_64-apple-darwin": MAC})
        with self.assertRaisesRegex(ValueError, "revision"):
            distribution.assemble(MAC, "0.0.0", files(macho()), "HEAD")

    def test_PK_02_release_build_remaps_the_builders_folders(self):
        command, environment = distribution.build_command(INTEL, Path("/work/trk"), {"HOME": "/Users/somebody"}, host=INTEL)
        self.assertEqual(command, ["cargo", "build", "--release", "--locked", "--target", INTEL])
        remaps = environment["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
        for place in ("/Users/somebody", "/Users/somebody/.cargo", "/Users/somebody/.rustup", "/work/trk"):
            self.assertTrue(any(flag.startswith(f"--remap-path-prefix={place}=") for flag in remaps), place)
            self.assertIn(f"-ffile-prefix-map={place}=", environment["CFLAGS"])
        self.assertFalse(distribution.LOCAL_PATH.search(" ".join(flag.rsplit("=", 1)[1] + "/x/" for flag in remaps).encode()))

    def test_PK_02_a_mac_builds_for_linux_with_the_c_library_of_rust(self):
        home = {"HOME": "/Users/somebody"}
        _, environment = distribution.build_command(ARM, Path("/work/trk"), home, host=MAC, sysroot="/rust")
        flags = environment["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
        self.assertIn("-Clinker=/rust/lib/rustlib/aarch64-apple-darwin/bin/rust-lld", flags)
        self.assertIn("-Clink-self-contained=yes", flags)
        self.assertEqual(environment["TRK_ZIG_TARGET"], "aarch64-linux-musl")
        self.assertTrue(environment["CC_aarch64_unknown_linux_musl"].endswith("packaging/zig.sh cc"))
        # The program for the building machine itself needs nothing of this.
        _, own = distribution.build_command(MAC, Path("/work/trk"), home, host=MAC, sysroot="/rust")
        self.assertFalse(any("linker" in flag for flag in own["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")) or "TRK_ZIG_TARGET" in own)


if __name__ == "__main__":
    unittest.main()
