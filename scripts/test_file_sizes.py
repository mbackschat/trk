#!/usr/bin/env python3
"""The size limits of source files, with a measurement made up for each case."""

import contextlib
import io
import unittest

import file_sizes


def source(path, code, purpose="production", kind="source"):
    return {"path": path, "kind": kind, "purpose": purpose, "counts": {"code": code}}


class FileSizes(unittest.TestCase):
    def judge(self, *files, changed=()):
        return file_sizes.judge(files, set(changed))

    def test_a_file_beyond_the_limit_of_its_kind_is_refused_also_if_unchanged(self):
        refused, long = self.judge(source("src/a.rs", 1001), source("src/b.rs", 1000), source("tests/c.rs", 2001, "test"), source("tests/d.rs", 2000, "test"))
        self.assertEqual([line.split(":")[0] for line in refused], ["src/a.rs", "tests/c.rs"])
        self.assertIn("1001 lines of code, at most 1000", refused[0])
        self.assertEqual(long, [])

    def test_a_changed_file_is_named_before_it_reaches_the_limit(self):
        files = [source("src/a.rs", 601), source("src/b.rs", 601), source("src/c.rs", 600), source("tests/d.rs", 1001, "test"), source("tests/e.rs", 1000, "test")]
        refused, long = self.judge(*files, changed=[file["path"] for file in files if file["path"] != "src/b.rs"])
        self.assertEqual(refused, [])
        self.assertEqual([line.split(":")[0] for line in long], ["src/a.rs", "tests/d.rs"])

    def test_documents_and_data_have_no_limit(self):
        self.assertEqual(self.judge(source("docs/a.md", 5000, kind="prose"), source("src/help.json", 5000, kind="data"), source("x.js", 5000, "other")), ([], []))

    def test_without_locmetry_it_says_how_to_get_it(self):
        with contextlib.redirect_stderr(io.StringIO()) as said:
            self.assertEqual(file_sizes.main(program="no-such-locmetry"), 1)
        self.assertIn("brew install mbackschat/tap/locmetry", said.getvalue())


if __name__ == "__main__":
    unittest.main()
