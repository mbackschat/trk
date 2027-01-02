"""What runs before a commit follows from the changes. Chosen by hand, it once left a broken document on main for most of a day (2027-01-01)."""

from pathlib import Path
import subprocess
import tempfile
import unittest

import affected

ONE = """use crate::kit;

fn helper() -> u32 {
    1
}

/// IS-22
#[test]
fn is_22_first() {
    assert!(true);
}

#[test]
#[ignore = "for people"]
fn for_people() {}

#[test]
fn second() {
    if true {
        helper();
    }
}
"""


class Affected(unittest.TestCase):
    def choose(self, texts, numbers=None, suite=None, history=None, most=100, waiting=()):
        return affected.choose(numbers or {}, texts, suite or self.suite, history or {}, most, waiting)

    @classmethod
    def setUpClass(cls):
        cls.suite = affected.suite()
        cls.history = affected.together()

    def test_finds_each_test_with_its_lines(self):
        found = [(name, first, last) for name, first, last, _ in affected.tests_in(ONE)]
        self.assertEqual(found, [("is_22_first", 8, 11), ("second", 17, 22)])

    def test_takes_changed_tests_and_those_of_changed_checks(self):
        suite = {"one": affected.tests_in(ONE), "screen::two": affected.tests_in(ONE.replace("is_22", "is_221"))}
        chosen, _ = self.choose({"tests/suite/one.rs": []}, {"tests/suite/one.rs": {20}}, suite, most=1)
        self.assertEqual(chosen, ["one::second"])
        chosen, _ = self.choose({"docs/specs/x.md": ["| IS-22 | something |"]}, suite=suite, most=0)
        self.assertEqual(chosen, ["one::is_22_first"])

    def test_what_had_no_room_waits_and_takes_the_nearest_first(self):
        suite = {"one": affected.tests_in(ONE), "many": affected.tests_in(ONE)}
        history = {"src/a.rs": {"many": 9, "one": 1}}
        self.assertEqual(self.choose({"src/a.rs": []}, suite=suite, history=history, most=3)[1], ["one::second"])
        self.assertEqual(self.choose({"src/one.rs": []}, suite=suite, history=history, most=2), (["one::is_22_first", "one::second"], ["many::is_22_first", "many::second"]))

    def test_those_that_wait_come_after_the_nearest_and_before_the_others(self):
        suite = {name: affected.tests_in(ONE) for name in ["near", "late", "usual"]}
        history = {"src/near.rs": {"usual": 1}}
        waiting = ["late::second", "gone::test"]
        chosen, left = self.choose({"src/near.rs": []}, suite=suite, history=history, most=3, waiting=waiting)
        self.assertEqual(chosen, ["near::is_22_first", "near::second", "late::second"])
        self.assertEqual(left, ["usual::is_22_first", "usual::second"])
        # What does not fit again goes on waiting, and a check gets no longer by it.
        chosen, left = self.choose({"src/near.rs": []}, suite=suite, history=history, most=2, waiting=waiting)
        self.assertEqual((len(chosen), left[0]), (2, "late::second"))

    def test_a_module_that_changed_along_once_does_not_wait(self):
        suite = {name: affected.tests_in(ONE) for name in ["usual", "once"]}
        history = {"src/a.rs": {"usual": 99, "once": 0.1}, "src/b.rs": {"once": 99}}
        self.assertEqual(self.choose({"src/a.rs": []}, suite=suite, history=history, most=0)[1], ["usual::is_22_first", "usual::second"])

    def test_only_what_has_passed_is_taken_off_the_list(self):
        with tempfile.TemporaryDirectory() as folder:
            place = Path(folder) / "waiting.json"
            self.assertEqual((affected.waits(place), affected.ran(["a"], place), place.exists()), ([], [], False))
            place.write_text('["screen::rows::ui_1_a", "cli::claims::b"]')
            self.assertEqual(affected.ran(["ui_1", "other"], place), ["cli::claims::b"])
            self.assertEqual(affected.waits(place), ["cli::claims::b"])
            # Without a filter everything has run.
            self.assertEqual((affected.ran([], place), affected.waits(place)), ([], []))

    def test_a_changed_document_runs_everything_that_reads_documents(self):
        chosen, _ = self.choose({"docs/specs/cli.md": ["a sentence"]}, most=0)
        modules = {name.rsplit("::", 1)[0] for name in chosen}
        self.assertLessEqual({"architecture", "vocabulary", "guides", "screen::keys", "screen::typing"}, modules)
        self.assertTrue(any("ui_21" in name for name in chosen), chosen)
        self.assertEqual(self.choose({"docs/research/notes.md": ["IS-22"]}, most=0)[0], [])

    def test_every_source_file_has_tests(self):
        files = [path.relative_to(affected.ROOT).as_posix() for path in (affected.ROOT / "src").rglob("*.rs")]
        without = [path for path in files if not self.choose({path: []}, history=self.history)[0]]
        self.assertEqual(without, [])

    def test_reads_the_changes_also_of_new_files(self):
        with tempfile.TemporaryDirectory() as place:
            root = Path(place)
            run = lambda *words: subprocess.run(["git", "-c", "user.name=a", "-c", "user.email=a@example.org", *words], cwd=root, check=True, capture_output=True)
            run("init", "-q")
            (root / "a.md").write_text("one\ntwo\nthree\nfour\n")
            run("add", ".")
            run("commit", "-qm", "first")
            (root / "a.md").write_text("one\nTWO\nthree\n")
            (root / "b.md").write_text("new\n")
            numbers, texts = affected.changes(root)
        self.assertEqual((numbers["a.md"], texts["a.md"]), ({2, 3}, ["two", "TWO", "four"]))
        self.assertEqual(texts["b.md"], ["new", ""])


if __name__ == "__main__":
    unittest.main()
