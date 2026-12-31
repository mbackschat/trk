"""CL-38 project fixtures. These never open a real tracker or make a network request."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import check_proposals as check


ACTIVE = '| <a name="sample"></a>[An example](sample.md) | `ab12cab` | TRK-9 | EX-01 | Guide |'
OLD = '| <a name="old"></a>Former task | `ef12ccc` | TRK-10 | EX-02 | Guide |'
INDEX = "### Approved designs\n\n" + ACTIVE + "\n\n### Retired designs\n\n" + OLD + "\n"


def record(number, key="", *, parent=None, state="Todo", batch=False):
    links = [{"kind": "other", "url": "https://example.test/other"}]
    if key:
        links.append({"kind": "other", "url": check.PREFIX + key})
    return dict(name=f"TRK-{number}", parent=parent, links=links, state=state, batch=batch)


class Associations(unittest.TestCase):
    def setUp(self):
        self.decisions = check.register(INDEX)
        self.rows = [record(9, "sample"), record(10, "old", state="Done"), record(11, parent=9)]

    def test_one_link_for_a_family_or_an_individual(self):
        self.assertEqual(check.compare(self.decisions, self.rows), [])
        self.assertEqual(self.decisions["old"].revision, "ef12ccc")
        self.rows.extend([record(12, parent=11), record(13, parent=10, state="Done")])
        self.assertEqual(check.compare(self.decisions, self.rows), [])

    def test_wrong_missing_stray_and_redundant_links(self):
        self.rows[0] = record(9, "old")
        self.rows += [record(12, "typo"), record(13, "old", parent=10, state="Done")]
        errors = "\n".join(check.compare(self.decisions, self.rows))
        for word in ["sample", "TRK-9", "old", "typo", "TRK-12", "TRK-13"]:
            self.assertIn(word, errors)
        self.rows[0]["name"] = "OTHER-9"
        with self.assertRaises(ValueError):
            check.compare(self.decisions, self.rows)

    def test_retirement_requires_acceptance_including_descendants(self):
        for row in [record(10, "old", state="Review"), record(10, "old", state="Canceled"),
                    record(9, "sample", batch=True), record(9, "sample", parent=10)]:
            changed = [r for r in self.rows if r["name"] != row["name"]] + [row]
            self.assertTrue(check.compare(self.decisions, changed), row)
        self.rows.extend([record(12, parent=10, state="Done"), record(13, parent=12)])
        self.assertIn("TRK-13", "\n".join(check.compare(self.decisions, self.rows)))

    def test_invalid_or_duplicate_rows_do_not_disappear(self):
        for changed in [INDEX.replace("TRK-10", "TRK-9", 1), INDEX.replace("TRK-9", "9", 1),
                        INDEX.replace('name="old"', 'name="sample"'), INDEX.replace('<a name="sample"></a>', ""),
                        INDEX.replace("sample.md", "other.md"), INDEX.replace("ab12cab", "revision"),
                        "### Approved designs\n"]:
            with self.assertRaises(ValueError, msg=changed):
                check.register(changed)

    def test_lasting_references_lead_to_an_existing_section(self):
        rows = INDEX.replace("| Guide |", "| [Guide](../guide.md#use-trk-ls---all) |")
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary) / "proposals"
            folder.mkdir()
            page = folder.parent / "guide.md"
            self.assertIn("does not exist", "\n".join(check.references(check.register(rows), folder)))
            page.write_text("# Guide\n\n## Use `trk ls --all`\n", encoding="utf-8")
            self.assertEqual(check.references(check.register(rows), folder), [])
            page.write_text("# Guide\n", encoding="utf-8")
            self.assertIn("no such section", "\n".join(check.references(check.register(rows), folder)))
            self.assertIn("names no lasting reference", "\n".join(check.references(check.register(INDEX), folder)))

    @patch("check_proposals.subprocess.run")
    def test_one_complete_fresh_read_and_a_refusal_on_failure(self, run):
        records = self.rows
        run.return_value.stdout = json.dumps(records)
        self.assertEqual(check.issues(), records)
        self.assertEqual(run.call_count, 1)
        args = run.call_args.args[0]
        self.assertEqual(args[:2], ["trk", "ls"])
        self.assertTrue({"--all", "--fresh", "name,parent,batch,state,links"} <= set(args))
        self.assertTrue(run.call_args.kwargs["check"])
        run.side_effect = subprocess.CalledProcessError(3, args)
        with self.assertRaises(subprocess.CalledProcessError):
            check.issues()


if __name__ == "__main__":
    unittest.main()
