#!/usr/bin/env python3
# Tests for build_index.py and apply_submission.read_record. Run: python3 -m unittest discover -s tools/layouts -p 'test_*.py'

import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

from apply_submission import BASES, RECORDS, REPO_ROOT, read_record, record_text
from build_index import build_index, main
from test_apply_submission import CODE, RECORD, share_code


class ReadRecordTest(unittest.TestCase):
    def test_reads_back_what_record_text_writes(self):
        # Markdown punctuation, a backslash, CJK and blank lines between paragraphs all come back as typed.
        title = "Left-hand *QWERTY* <b>\\</b> [x](y)"
        description = "第一段：拍字。\n\n  # not a heading  \nsecond `code` line\n"
        text = record_text(42, "octo-cat", 583231, "2026-12-24", title, description, CODE, "iOS qwerty TL")
        self.assertEqual(
            read_record(text),
            {
                "number": 42,
                "title": title,
                "description": ["第一段：拍字。", "# not a heading", "second `code` line"],
                "appName": "iOS qwerty TL",
                "contributor": "octo-cat",
                "contributorId": 583231,
                "submitted": "2026-12-24",
                "code": CODE,
                "layout": RECORD,
            },
        )

    def test_text_shaped_like_the_record_lines_reads_back(self):
        # escape_markdown escapes `:`, `[` and backticks, so typed text never matches the record's own lines.
        description = "Name in the app: x\nContributor: [@a](https://github.com/a)\n```text"
        record = read_record(record_text(3, "a", 583231, "2026-12-24", "```text", description, CODE, "Name in the app: y"))
        self.assertEqual(record["title"], "```text")
        self.assertEqual(record["description"], description.split("\n"))
        self.assertEqual(record["appName"], "Name in the app: y")

    def test_empty_app_name_reads_back(self):
        self.assertEqual(read_record(record_text(1, "a", 583231, "2026-12-24", "T", "D", CODE, ""))["appName"], "")

    def test_refuses_other_text(self):
        valid = record_text(42, "octo-cat", 583231, "2026-12-24", "T", "D", CODE, "N")
        cases = {
            "missing fence": valid.replace("```text\n", ""),
            "issue link to another number": valid.replace("issues/42", "issues/43"),
            "no account id": valid.replace(" (GitHub ID 583231)", ""),
            "no submission date": valid.replace("Submitted: 2026-12-24\n\n", ""),
            "trailing text": valid + "more\n",
            "changed code": valid.replace(CODE, CODE[:-4]),
            "text beside the code": valid.replace(CODE, f"{CODE} extra"),
        }
        for case, text in cases.items():
            with self.subTest(case), self.assertRaises(ValueError):
                read_record(text)


class BuildIndexTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.records = Path(self.temp.name)

    def tearDown(self):
        self.temp.cleanup()

    def write(self, name, text):
        (self.records / name).write_text(text, encoding="utf-8")

    def test_newest_first_and_readme_skipped(self):
        self.write("7.md", record_text(7, "a", 583231, "2026-12-24", "Seven", "D", CODE, "N"))
        self.write("12.md", record_text(12, "b", 583231, "2026-12-24", "Twelve", "D", share_code(dict(RECORD, name="M")), "M"))
        self.write("README.md", "# Community layouts\n")
        self.assertEqual([entry["number"] for entry in build_index(self.records)], [12, 7])

    def test_same_layout_keeps_the_earliest_submission(self):
        # 100 sorts before 7 as text: the issue number decides, not the file name.
        self.write("100.md", record_text(100, "b", 583231, "2026-12-24", "Copy", "D", CODE, "N"))
        self.write("7.md", record_text(7, "a", 583231, "2026-12-24", "Seven", "D", CODE, "N"))
        with patch("sys.stderr", io.StringIO()) as log:
            self.assertEqual([entry["number"] for entry in build_index(self.records)], [7])
        self.assertIn("#100 left out: the same layout as #7", log.getvalue())

    def test_bad_record_names_its_file(self):
        self.write("7.md", "# Seven\n")
        with self.assertRaisesRegex(ValueError, "7.md"):
            build_index(self.records)

    def test_file_name_must_match_its_issue(self):
        self.write("8.md", record_text(7, "a", 583231, "2026-12-24", "Seven", "D", CODE, "N"))
        with self.assertRaisesRegex(ValueError, "8.md: names issue #7"):
            build_index(self.records)

    def test_missing_folder_fails(self):
        with self.assertRaises(FileNotFoundError):
            build_index(self.records / "absent")

    def test_committed_records_read(self):
        records = REPO_ROOT / RECORDS
        index = build_index(records)
        self.assertEqual(
            sorted(entry["number"] for entry in index),
            sorted(int(path.stem) for path in records.glob("*.md") if path.stem.isdigit()),
        )
        for entry in index:
            with self.subTest(entry["number"]):
                self.assertIn(entry["layout"]["base"], BASES)

    def test_main_writes_the_index_with_no_raw_less_than(self):
        output = self.records / "index.json"
        with patch("build_index.build_index", return_value=[{"title": "</script>"}]):
            self.assertEqual(main(["build_index.py", str(output)]), 0)
        text = output.read_text(encoding="utf-8")
        self.assertNotIn("<", text)
        self.assertEqual(json.loads(text), [{"title": "</script>"}])


if __name__ == "__main__":
    unittest.main()
