#!/usr/bin/env python3
# Tests for apply_submission.py. Run: python3 -m unittest discover -s tools/layouts -p 'test_*.py'

import base64
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from apply_submission import FIRST_FIELD, FORM_FIELDS, RECORDS, SubmissionError, apply, parse_body

REPO_ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = REPO_ROOT / ".github" / "ISSUE_TEMPLATE" / "layout.yml"
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "layout-submission.yml"

# A record iOS writes (CustomLayoutLinkTest.kt `iosRecords[2]`, captured 2026-12-01).
RECORD = {
    "base": "qwerty",
    "callouts": {"w": ["1", "2"]},
    "functionKeys": ["shift", "backspace", "numeric", "emoji", "space", "translate", "return"],
    "hasEmojiKey": False,
    "isUniversal": False,
    "keys": ["w", "q", None, "r", "t", "y", "u", "i", "o", "p", "a", "s", "d", "f", "g", "h", "j", "k", "l",
             "z", "x", "c", "v", "b", "n", "m", ",", "-"],
    "name": "iOS qwerty TL",
    "script": "tl",
}


def share_code(record=RECORD):
    payload = base64.urlsafe_b64encode(json.dumps(record).encode()).rstrip(b"=").decode()
    return f"taigi-layout:v1.{payload}"


CODE = share_code()
# 00:10 the next day in Taiwan.
CREATED_AT = "2026-12-23T16:10:06Z"


def form_body(code=CODE, name="Left-hand QWERTY", description="Swaps q and w.", newline="\n"):
    # The shape GitHub renders an issue form into: every field, `_No response_` when left empty.
    texts = {"code": code, "name": name, "description": description}
    return "".join(
        f"### {label}{newline}{newline}{texts[field] or '_No response_'}{newline}{newline}"
        for field, label in FORM_FIELDS.items()
    )


class FormLabelsTest(unittest.TestCase):
    def test_labels_and_ids_match_the_issue_template(self):
        template = TEMPLATE.read_text(encoding="utf-8")
        self.assertEqual(tuple(re.findall(r"^\s+label: (.+)$", template, re.M)), tuple(FORM_FIELDS.values()))
        self.assertEqual(tuple(re.findall(r"^\s+id: (.+)$", template, re.M)), tuple(FORM_FIELDS))

    def test_workflow_checks_the_first_heading(self):
        self.assertIn(f"'### {FORM_FIELDS[FIRST_FIELD]}'", WORKFLOW.read_text(encoding="utf-8"))


class ApplyTest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        (self.root / RECORDS).mkdir(parents=True)
        self.edits = self.root / "layout-edits"

    def tearDown(self):
        self.temp.cleanup()

    def record(self, number=7):
        return (self.root / RECORDS / f"{number}.md").read_text(encoding="utf-8")

    def test_writes_the_record(self):
        outputs = apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, form_body(code=f"Here: {CODE} thanks"))
        self.assertEqual(outputs, {"status": "ok", "path": "docs/community-layouts/7.md"})
        self.assertEqual(
            self.record(),
            "# Left\\-hand QWERTY\n\n"
            "Swaps q and w\\.\n\n"
            "Name in the app: iOS qwerty TL\n\n"
            "Contributor: [@octo-cat](https://github.com/octo-cat) (GitHub ID 583231) · "
            "[Issue #7](https://github.com/taigikeyboard/taigikeyboard/issues/7)\n\n"
            "Submitted: 2026-12-24\n\n"
            f"```text\n{CODE}\n```\n",
        )

    def test_windows_line_endings_parse(self):
        self.assertEqual(parse_body(form_body(newline="\r\n"))["name"], "Left-hand QWERTY")

    def test_other_issues_are_skipped(self):
        self.assertEqual(apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, "### Describe the bug\n\nCrash"), {"status": "skip"})

    def test_markup_renders_as_text(self):
        apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, form_body(name="<img src=x>", description="# Title\n[link](https://x)\n\n- item"))
        record = self.record()
        self.assertIn("# \\<img src\\=x\\>\n", record)
        self.assertIn("\\# Title\n\n\\[link\\]\\(https\\:\\/\\/x\\)\n\n\\- item\n", record)

    def test_rejected_input(self):
        # Each case names the reason it must fail for, so an earlier check cannot mask it.
        cases = {
            "no code": (form_body(code="taigi-layout:"), "No share code found"),
            "bad base64": (form_body(code="taigi-layout:v1.a"), "cut off or changed"),
            "not json": (form_body(code="taigi-layout:v1." + base64.urlsafe_b64encode(b"hello").decode()), "cut off or changed"),
            "nested too deep": (form_body(code="taigi-layout:v1." + base64.urlsafe_b64encode(b"[" * 5000).decode()), "cut off or changed"),
            "number JSON lacks": (form_body(code=share_code(dict(RECORD, x=float("nan")))), "cut off or changed"),
            "half a surrogate pair": (form_body(code=share_code(dict(RECORD, x="\ud800"))), "cut off or changed"),
            "unknown base": (form_body(code=share_code(dict(RECORD, base="dvorak"))), "does not hold a layout"),
            "no keys": (form_body(code=share_code({k: v for k, v in RECORD.items() if k != "keys"})), "does not hold a layout"),
            "empty name": (form_body(name=""), "Layout name.* is empty"),
            "long name": (form_body(name="x" * 41), "Layout name.* longer than 40"),
            "two-line name": (form_body(name="a\nb"), "Layout name.* one line"),
            "empty description": (form_body(description=""), "Description.* is empty"),
            "long description": (form_body(description="x" * 1001), "Description.* longer than 1000"),
            "hidden character": (form_body(name="a\u200bb"), "U\\+200B"),
            "heading typed twice": (form_body(description="### Layout name（佈局名稱）\n\nx"), "appears more than once"),
        }
        for case, (body, reason) in cases.items():
            with self.subTest(case), self.assertRaisesRegex(SubmissionError, reason):
                apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, body)
        self.assertEqual(list((self.root / RECORDS).iterdir()), [])

    def test_multiline_description_with_crlf(self):
        apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, form_body(description="first\r\n\r\nsecond", newline="\r\n"))
        self.assertIn("first\n\nsecond\n\nName in the app", self.record())

    def test_app_name_matches_what_import_saves(self):
        # trace: U+200B (Cf), \n and U+3000 (whitespace) dropped; plain spaces kept as they are.
        apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, form_body(code=share_code(dict(RECORD, name="a\u200bb\n#\u3000c  d"))))
        self.assertIn("Name in the app: ab\\#c  d\n", self.record())

    def test_code_spans_and_links_stay_text(self):
        # tools/doc_paths.py checks backtick paths and relative links in docs/**; escaped, there are none.
        apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, form_body(description="`engine/nope` [x](nope.md)"))
        self.assertIn("\\`engine\\/nope\\` \\[x\\]\\(nope\\.md\\)", self.record())

    def test_bad_login_is_rejected(self):
        with self.assertRaises(SubmissionError):
            apply(self.root, self.edits, 7, "../x", 583231, CREATED_AT, form_body())

    def test_recorded_code_is_rejected(self):
        apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, form_body())
        with self.assertRaises(SubmissionError):
            reordered = share_code(dict(reversed(RECORD.items())))
            apply(self.root, self.edits, 8, "other", 583231, CREATED_AT, form_body(name="Copy", code=reordered))
        self.assertFalse((self.root / RECORDS / "8.md").exists())

    def test_what_the_website_shows_now_decides_a_repeat(self):
        apply(self.root, self.edits, 7, "octo-cat", 583231, CREATED_AT, form_body())
        self.edits.mkdir()
        edited = share_code(dict(RECORD, name="Edited"))
        (self.edits / "7.json").write_text(json.dumps({"name": "n", "description": "d", "code": edited}), encoding="utf-8")
        with self.assertRaisesRegex(SubmissionError, "already on the website, as 7"):
            apply(self.root, self.edits, 8, "other", 583231, CREATED_AT, form_body(code=edited))
        (self.edits / "7.json").write_text('{"deleted": true}', encoding="utf-8")
        for number, code in ((9, CODE), (10, edited)):
            self.assertEqual(apply(self.root, self.edits, number, "octo-cat", 583231, CREATED_AT, form_body(code=code))["status"], "ok")


if __name__ == "__main__":
    unittest.main()
