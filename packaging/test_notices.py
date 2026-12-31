"""PK-02: the notices name everything that is linked, or the build stops."""

import io
import tarfile
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import notices
from fixtures import INTEL, MAC

TOOL = {"release": "1.98.0", "commit": "c" * 40, "documents": {"COPYRIGHT-library.html": b"std authors"}}


def package(name, license="MIT", kind="lib"):
    return {"id": name, "name": name, "version": "1.0.0", "license": license, "license_file": None, "targets": [{"kind": [kind]}]}


def render(packages, sources, target=MAC, tool=TOOL):
    keyed = {(p["name"], p["version"]): sources.get(p["name"], {}) for p in packages}
    return notices.render(target, packages, keyed, tool).decode()


class PK02Notices(unittest.TestCase):
    def test_PK_02_linked_leaves_out_build_dev_and_macro_dependencies(self):
        def dependency(name, kind=None):
            return {"pkg": name, "dep_kinds": [{"kind": kind}]}

        nodes = {
            "trk": [dependency("a"), dependency("builder", "build"), dependency("tester", "dev"), dependency("macro")],
            "a": [dependency("b")],
            "macro": [dependency("parser")],
        }
        metadata = {
            "packages": [package(n, kind="proc-macro" if n == "macro" else "lib") for n in ("trk", "a", "b", "builder", "tester", "macro", "parser")],
            "resolve": {"root": "trk", "nodes": [{"id": n, "deps": nodes.get(n, [])} for n in ("trk", "a", "b", "builder", "tester", "macro", "parser")]},
        }
        self.assertEqual([p["name"] for p in notices.linked(metadata)], ["a", "b"])

    def test_PK_02_a_dependency_without_a_text_stops_unless_reviewed(self):
        with self.assertRaisesRegex(ValueError, "no license text for bare 1.0.0"):
            render([package("bare")], {"bare": {"src/license.rs": b"code", "src/notice_board.rs": b"code"}})
        with patch.dict(notices.EXCEPTIONS, {("bare", "1.0.0"): "upstream put the grant in its manifest"}):
            self.assertIn("exception: upstream put the grant in its manifest", render([package("bare")], {}))

    def test_PK_02_an_unreviewed_license_stops(self):
        sources = {"a": {"LICENSE": b"text"}}
        for expression in ("GPL-3.0-only", "MIT AND GPL-3.0-only", None):
            with self.subTest(expression), self.assertRaisesRegex(ValueError, "unreviewed license of a"):
                render([package("a", expression)], sources)
        render([package("a", "GPL-3.0-only OR MIT")], sources)

    def test_PK_02_prints_a_shared_text_once_and_names_both_users(self):
        text = render([package("a"), package("b")], {"a": {"LICENSE": b"same grant\n"}, "b": {"COPYING": b"same grant\n"}})
        self.assertEqual(text.count("same grant"), 1)
        self.assertIn("a 1.0.0 LICENSE", text)
        self.assertIn("b 1.0.0 COPYING", text)

    def test_PK_02_bundled_sqlite_has_its_own_mention(self):
        header = b'/*\n** The author disclaims copyright to this source code.\n** never taking more than you give.\n*/\n#define SQLITE_VERSION "3.1.4"\n'
        sources = {"libsqlite3-sys": {"LICENSE": b"MIT text", "sqlite3/sqlite3.h": header}}
        text = render([package("libsqlite3-sys")], sources)
        self.assertIn("SQLite 3.1.4", text)
        self.assertIn("disclaims copyright", text)
        with self.assertRaisesRegex(ValueError, "SQLite"):
            render([package("libsqlite3-sys")], {"libsqlite3-sys": {"LICENSE": b"MIT text", "sqlite3/sqlite3.h": b"new text"}})

    def test_PK_02_ring_source_notices_are_kept(self):
        header = b"// Copyright 2026 A Person.\n// Permission is granted.\n"
        sources = {"ring": {"LICENSE": b"l", "src/a.rs": header + b"\nfn a() {}\n", "crypto/b.c": header + b"\nint b;\n"}}
        text = render([package("ring", "Apache-2.0 AND ISC")], sources)
        self.assertEqual(text.count("Copyright 2026 A Person"), 1)
        self.assertIn("crypto/b.c, src/a.rs", text)
        self.assertNotIn("fn a()", text)
        with self.assertRaisesRegex(ValueError, "ring"):
            render([package("ring", "ISC")], {"ring": {"LICENSE": b"l"}})

    def test_PK_02_standard_library_and_musl(self):
        linux, mac = render([], {}, INTEL), render([], {}, MAC)
        for text in (linux, mac):
            self.assertIn("std authors", text)
            self.assertIn("compiler-builtins", text)
        self.assertIn("musl 1.2.5", linux)
        self.assertNotIn("musl 1.2.5", mac)
        with self.assertRaisesRegex(ValueError, "1.99.0"):
            render([], {}, INTEL, TOOL | {"release": "1.99.0"})

    def test_PK_02_a_changed_bundled_text_stops(self):
        with patch.dict(notices.PINNED, {"musl-1.2.5-NOTICES.txt": "0" * 64}), self.assertRaisesRegex(ValueError, "musl"):
            render([], {}, INTEL)

    def test_PK_02_the_program_must_come_from_the_described_toolchain(self):
        with patch.object(notices, "toolchain", lambda: TOOL), self.assertRaisesRegex(ValueError, "another Rust"):
            notices.third_party(Path("."), MAC, b"/rustc/" + b"d" * 40 + b"/library/std")

    def test_PK_02_crate_must_match_the_lock(self):
        with tempfile.TemporaryDirectory() as work:
            registry = Path(work) / "registry"
            source = registry / "src/index/a-1.0.0"
            source.mkdir(parents=True)
            (registry / "cache/index").mkdir(parents=True)
            with tarfile.open(registry / "cache/index/a-1.0.0.crate", "w:gz") as tar:
                info = tarfile.TarInfo("a-1.0.0/LICENSE")
                info.size = 4
                tar.addfile(info, io.BytesIO(b"text"))
            found = {"manifest_path": str(source / "Cargo.toml")}
            digest = notices.sha((registry / "cache/index/a-1.0.0.crate").read_bytes())
            self.assertEqual(notices.crate(found, digest), {"LICENSE": b"text"})
            with self.assertRaisesRegex(ValueError, "Cargo.lock"):
                notices.crate(found, "0" * 64)


if __name__ == "__main__":
    unittest.main()
