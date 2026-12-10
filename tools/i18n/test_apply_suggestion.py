#!/usr/bin/env python3
# Tests for apply_suggestion.py. Run: python3 tools/i18n/test_apply_suggestion.py

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unicodedata
import unittest
from unittest import mock
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import apply_suggestion
from apply_suggestion import (
    FIRST_LANGUAGE,
    FORM_FIELDS,
    TITLE_PREFIX,
    TITLE_RE,
    SuggestionError,
    apply,
    parse_body,
    unexpected_changes,
)
from i18n_lib import PRODUCTION_LANGUAGES

REPO_ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = REPO_ROOT / ".github" / "ISSUE_TEMPLATE" / "translation.yml"
WORKFLOW = REPO_ROOT / ".github" / "workflows" / "i18n-suggestion.yml"

# Any real key works; the tests read its current values from the copied sources, so a later wording
# change to it (including one this automation opens) keeps them green.
KEY = "nav.tabHome"


def title(key=KEY):
    # The title the translate page fills in (assets/translate.js in the website repository).
    return f"{TITLE_PREFIX}{key}"


def form_body(suggestion="Start page", newline="\n", language="en", **others):
    # The shape GitHub renders an issue form into: every field, `_No response_` when left empty.
    # `suggestion` fills `language`; `others` fill more languages by id.
    texts = dict(others, **{language: suggestion})
    return "".join(
        f"### {label}{newline}{newline}{texts.get(field, '_No response_')}{newline}{newline}"
        for field, label in FORM_FIELDS.items()
    )


class FormLabelsTest(unittest.TestCase):
    def test_labels_match_the_issue_template(self):
        template = TEMPLATE.read_text(encoding="utf-8")
        self.assertEqual(tuple(re.findall(r"^\s+label: (.+)$", template, re.M)), tuple(FORM_FIELDS.values()))
        # The field ids are the languages, the prefill parameters the translate page sends.
        self.assertEqual(tuple(re.findall(r"^\s+id: (.+)$", template, re.M)), tuple(FORM_FIELDS))

    def test_fields_are_the_production_languages(self):
        self.assertEqual(set(FORM_FIELDS), set(PRODUCTION_LANGUAGES))

    def test_labels_are_nfc(self):
        # A decomposed ō in one of the YAML / Python pair would never match the rendered heading.
        for label in FORM_FIELDS.values():
            self.assertEqual(label, unicodedata.normalize("NFC", label))

    def test_template_title_is_the_prefix_the_script_parses(self):
        template_title = re.search(r'^title: "(.*)"$', TEMPLATE.read_text(encoding="utf-8"), re.M).group(1)
        self.assertEqual(template_title, TITLE_PREFIX)
        self.assertIsNotNone(TITLE_RE.fullmatch(title()))

    def test_workflow_starts_only_for_the_form(self):
        # The job's `if:` matches the first heading; a rename that misses it would silence the workflow.
        self.assertIn(f"contains(github.event.issue.body, '### {FORM_FIELDS[FIRST_LANGUAGE]}')", WORKFLOW.read_text(encoding="utf-8"))


class ParseBodyTest(unittest.TestCase):
    def test_sections_and_no_response(self):
        sections = parse_body(form_body(tailo="Thâu-iah"))
        self.assertEqual(sections, {"hanji": "", "tailo": "Thâu-iah", "poj": "", "en": "Start page", "ja": ""})

    def test_crlf_and_lone_cr_become_line_feeds(self):
        sections = parse_body(form_body(suggestion="one\rtwo", newline="\r\n"))
        self.assertEqual(sections["en"], "one\ntwo")

    def test_blank_issue_is_not_a_form(self):
        self.assertIsNone(parse_body("The keyboard crashes when I type."))

    def test_body_without_the_first_heading_is_not_a_form(self):
        self.assertIsNone(parse_body(f"### {FORM_FIELDS['en']}\n\nStart page\n"))

    def test_other_headings_stay_in_the_text(self):
        sections = parse_body(form_body(suggestion="### Start\npage"))
        self.assertEqual(sections["en"], "### Start\npage")

    def test_a_form_heading_typed_into_a_field_is_refused(self):
        # Either direction: an earlier field's heading in a later field, or a later one in an earlier field.
        for language, typed_label in (("en", "hanji"), ("hanji", "en")):
            with self.subTest(field=language, heading=typed_label), self.assertRaises(SuggestionError) as caught:
                parse_body(form_body(suggestion=f"Start\n### {FORM_FIELDS[typed_label]}\n\nOther", language=language))
            self.assertIn(FORM_FIELDS[typed_label], str(caught.exception))


class ApplyTest(unittest.TestCase):
    # One copy of i18n/ for the class; each test restores nav.json, the only file apply() writes here.
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.tmp.name)
        shutil.copytree(REPO_ROOT / "i18n", cls.root / "i18n")
        cls.nav = cls.root / "i18n" / "nav.json"
        cls.original = cls.nav.read_text(encoding="utf-8")

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def tearDown(self):
        self.nav.write_text(self.original, encoding="utf-8")

    def current(self, language="en"):
        return json.loads(self.nav.read_text(encoding="utf-8"))["keys"]["tabHome"]["values"][language]

    def assert_rejected(self, body, fragment, issue_title=None):
        with self.assertRaises(SuggestionError) as caught:
            apply(self.root, issue_title or title(), body)
        self.assertIn(fragment, str(caught.exception))
        self.assertEqual(self.nav.read_text(encoding="utf-8"), self.original)

    def test_changes_only_that_value(self):
        old = self.current()
        new = old + " page"
        outputs = apply(self.root, title(), form_body(suggestion=new))
        self.assertEqual(outputs, {"status": "ok", "key": KEY, "languages": "en", "path": "i18n/nav.json"})
        # Same bytes except the one value: the hand formatting survives.
        expected = self.original.replace(
            f'"en": {json.dumps(old, ensure_ascii=False)}', f'"en": {json.dumps(new, ensure_ascii=False)}', 1
        )
        self.assertEqual(self.nav.read_text(encoding="utf-8"), expected)

    def test_several_languages_change_together_in_form_order(self):
        old = {language: self.current(language) for language in ("tailo", "poj", "en")}
        new = {language: value + "-a" for language, value in old.items()}
        # Passed in another order; the outputs follow the form.
        outputs = apply(self.root, title(), form_body(suggestion=new["en"], poj=new["poj"], tailo=new["tailo"]))
        self.assertEqual(outputs["languages"], "tailo, poj, en")
        expected = self.original
        for language, value in old.items():
            expected = expected.replace(
                f'"{language}": {json.dumps(value, ensure_ascii=False)}',
                f'"{language}": {json.dumps(new[language], ensure_ascii=False)}', 1
            )
        self.assertEqual(self.nav.read_text(encoding="utf-8"), expected)

    def test_unchanged_and_empty_fields_are_left_alone(self):
        outputs = apply(self.root, title(), form_body(suggestion="Start page", tailo=self.current("tailo"), ja="  "))
        self.assertEqual(outputs["languages"], "en")

    def test_one_rejected_field_rejects_every_field(self):
        self.assert_rejected(form_body(suggestion="Start page", ja="a" * 3001), "Japanese")

    def test_title_surrounding_space_is_ignored(self):
        self.assertEqual(apply(self.root, f"  [i18n] {KEY} ", form_body())["key"], KEY)

    def test_escapes_quotes_and_backslashes(self):
        apply(self.root, title(), form_body(suggestion='Start "main" \\ page'))
        self.assertEqual(self.current(), 'Start "main" \\ page')

    def test_non_form_is_skipped(self):
        self.assertEqual(apply(self.root, title(), "Some other report"), {"status": "skip"})

    def test_unknown_namespace(self):
        self.assert_rejected(form_body(), "title", title(key="../secrets.tabHome"))

    def test_unknown_key(self):
        self.assert_rejected(form_body(), "title", title(key="nav.noSuchKey"))

    def test_content_files_are_not_keys(self):
        self.assert_rejected(form_body(), "title", title(key="content.faqs"))

    def test_old_title_with_a_language_is_refused(self):
        self.assert_rejected(form_body(), "title", f"[i18n] {KEY} (en)")

    def test_edited_title(self):
        self.assert_rejected(form_body(), "title", "Please fix the home tab")

    def test_every_field_empty(self):
        self.assert_rejected(form_body(suggestion="_No response_"), "changes no text")

    def test_same_as_current(self):
        self.assert_rejected(form_body(suggestion=self.current()), "changes no text")

    def test_too_long(self):
        self.assert_rejected(form_body(suggestion="a" * 3001), "longer")

    def test_rejects_invisible_control_and_unassigned_characters(self):
        # NUL, tab, NEL, line separator, right-to-left override, zero-width space, noncharacter.
        for char in ("\x00", "\t", "\u0085", " ", "‮", "​", "￿"):
            with self.subTest(codepoint=f"U+{ord(char):04X}"):
                self.assert_rejected(form_body(suggestion=f"Start{char}page"), "character")

    def test_generator_rule_is_reported_and_reverted(self):
        # A placeholder that no other language carries fails the generator's placeholder check.
        self.assert_rejected(form_body(suggestion="Start {count}"), "app text rule")


class OneValueGuardTest(unittest.TestCase):
    def test_edit_landing_elsewhere_is_refused(self):
        # If the textual replace ever hit another occurrence, the parsed result would not match.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            shutil.copytree(REPO_ROOT / "i18n", root / "i18n")
            original = (root / "i18n" / "nav.json").read_text(encoding="utf-8")
            with mock.patch.object(apply_suggestion, "replace_value", lambda text, *_: text.replace('"en": "', '"en": "x', 1)):
                with self.assertRaises(RuntimeError):
                    apply(root, title(key="nav.tabTheme"), form_body(suggestion="Looks"))
            self.assertEqual((root / "i18n" / "nav.json").read_text(encoding="utf-8"), original)


class ContentApplyTest(unittest.TestCase):
    # i18n/content/*.json: nested FAQ / feature text, addressed as content.<file>.<item id>.<field>.
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.tmp.name)
        shutil.copytree(REPO_ROOT / "i18n", cls.root / "i18n")
        cls.faq = cls.root / "i18n" / "content" / "faq.json"
        cls.original = cls.faq.read_text(encoding="utf-8")
        cls.item = json.loads(cls.original)["faqs"][0]

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def tearDown(self):
        self.faq.write_text(self.original, encoding="utf-8")

    def key(self, field):
        return f"content.faq.{self.item['id']}.{field}"

    def test_title_changes_only_that_value(self):
        new = self.item["title"]["en"] + " now"
        outputs = apply(self.root, title(self.key("title")), form_body(suggestion=new))
        self.assertEqual(outputs["path"], "i18n/content/faq.json")
        wanted = json.loads(self.original)
        wanted["faqs"][0]["title"]["en"] = new
        # Canonical form kept, so the diff is that one line.
        self.assertEqual(self.faq.read_text(encoding="utf-8"), json.dumps(wanted, ensure_ascii=False, indent=2))

    def test_several_languages_change_together(self):
        new = {language: self.item["title"][language] + " now" for language in ("hanji", "ja")}
        outputs = apply(self.root, title(self.key("title")), form_body(suggestion=new["ja"], language="ja", hanji=new["hanji"]))
        self.assertEqual(outputs["languages"], "hanji, ja")
        wanted = json.loads(self.original)
        wanted["faqs"][0]["title"].update(new)
        self.assertEqual(self.faq.read_text(encoding="utf-8"), json.dumps(wanted, ensure_ascii=False, indent=2))

    def test_paragraph_is_one_based(self):
        apply(self.root, title(self.key("paragraph1")), form_body(suggestion="First paragraph."))
        self.assertEqual(json.loads(self.faq.read_text(encoding="utf-8"))["faqs"][0]["paragraphs"][0]["text"]["en"], "First paragraph.")

    def test_attachment_text(self):
        number = next(index for index, paragraph in enumerate(self.item["paragraphs"], 1) if "text" in (paragraph.get("attachment") or {}))
        apply(self.root, title(self.key(f"paragraph{number}.attachment")), form_body(suggestion="See the steps."))
        paragraph = json.loads(self.faq.read_text(encoding="utf-8"))["faqs"][0]["paragraphs"][number - 1]
        self.assertEqual(paragraph["attachment"]["text"]["en"], "See the steps.")

    def test_single_line_fields_reject_line_breaks(self):
        for field in ("title", "paragraph1.attachment"):
            if field.endswith("attachment") and "text" not in (self.item["paragraphs"][0].get("attachment") or {}):
                continue
            with self.subTest(field=field), self.assertRaises(SuggestionError) as caught:
                apply(self.root, title(self.key(field)), form_body(suggestion="one\ntwo"))
            self.assertIn("line break", str(caught.exception))

    def test_paragraph_keeps_line_breaks(self):
        apply(self.root, title(self.key("paragraph1")), form_body(suggestion="one\ntwo"))
        self.assertEqual(json.loads(self.faq.read_text(encoding="utf-8"))["faqs"][0]["paragraphs"][0]["text"]["en"], "one\ntwo")

    def test_non_canonical_file_is_an_internal_error(self):
        self.faq.write_text(self.original + "\n", encoding="utf-8")
        with self.assertRaises(RuntimeError):
            apply(self.root, title(self.key("title")), form_body(suggestion="Changed"))

    def test_unknown_item_field_or_paragraph(self):
        for key_id in ("content.faq.noSuchItem.title", self.key("icon"), self.key("paragraph0"),
                       self.key(f"paragraph{len(self.item['paragraphs']) + 1}"), "content.nofile.x.title"):
            with self.subTest(key_id=key_id), self.assertRaises(SuggestionError):
                apply(self.root, title(key_id), form_body())
        self.assertEqual(self.faq.read_text(encoding="utf-8"), self.original)


class ChangeGuardTest(unittest.TestCase):
    def test_source_and_artifacts_pass(self):
        changed = {"i18n/nav.json", "a.kt"}
        self.assertEqual(unexpected_changes(changed, {"i18n/nav.json", "a.kt", "b.swift"}, "i18n/nav.json"), [])

    def test_other_files_are_reported(self):
        changed = {"i18n/nav.json", "Makefile"}
        self.assertEqual(unexpected_changes(changed, {"i18n/nav.json"}, "i18n/nav.json"), ["Makefile"])

    def test_missing_source_is_reported(self):
        changed = {"a.kt"}
        self.assertEqual(unexpected_changes(changed, {"i18n/nav.json", "a.kt"}, "i18n/nav.json"), ["(missing i18n/nav.json)"])


class MainTest(unittest.TestCase):
    # The workflow reads `status`, `key`, `languages`, `path` from $GITHUB_OUTPUT; a rejection's
    # reason goes to stderr only. One scratch repo for the class: the cases below never change a file.
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.tmp.name)
        scripts = cls.root / "repo" / "tools" / "i18n"
        scripts.mkdir(parents=True)
        for name in ("apply_suggestion.py", "i18n_lib.py"):
            shutil.copy(Path(__file__).resolve().parent / name, scripts / name)
        shutil.copytree(REPO_ROOT / "i18n", cls.root / "repo" / "i18n")
        cls.script = scripts / "apply_suggestion.py"

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def run_main(self, issue_title, body):
        event, output = (self.root / name for name in ("event.json", "output.txt"))
        event.write_text(json.dumps({"issue": {"title": issue_title, "body": body}}), encoding="utf-8")
        output.write_text("", encoding="utf-8")
        environment = dict(os.environ, GITHUB_EVENT_PATH=str(event), GITHUB_OUTPUT=str(output))
        run = subprocess.run([sys.executable, str(self.script)], check=True, env=environment, capture_output=True, text=True)
        outputs = dict(line.split("=", 1) for line in output.read_text(encoding="utf-8").splitlines())
        return outputs, run.stderr

    def test_invalid_writes_only_the_status_and_logs_the_reason(self):
        outputs, log = self.run_main(title(key="nav.noSuchKey"), form_body())
        self.assertEqual(outputs, {"status": "invalid"})
        self.assertIn("title", log)

    def test_non_form_is_skipped(self):
        outputs, log = self.run_main("Crash on start", "Not a form")
        self.assertEqual(outputs, {"status": "skip"})
        self.assertEqual(log, "")


if __name__ == "__main__":
    unittest.main()
