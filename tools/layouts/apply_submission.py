#!/usr/bin/env python3
# Turns one layout-submission issue (.github/ISSUE_TEMPLATE/layout.yml) into a record file,
# docs/community-layouts/<issue number>.md.
# Run by .github/workflows/layout-submission.yml on the default branch; the issue body is untrusted.
#
# Reads the issue from $GITHUB_EVENT_PATH, and what contributors changed on the website since from the
# folder $LAYOUT_EDITS (the website repository's layout-edits/), and writes `status` to $GITHUB_OUTPUT:
#   skip    — the body is not a layout submission form (any other issue)
#   invalid — the contributor's input was rejected; the reason goes to stderr (the run log)
#   ok      — the record was written; `path` is written too
# The share code is checked only as far as the record needs: the format the app writes
# (docs/architecture/custom-layouts-roadmap.md § Sharing) and a known base. The app's own checks
# still judge the layout when someone imports it.

import base64
import binascii
import json
import os
import re
import sys
import unicodedata
from datetime import datetime, timedelta, timezone
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
RECORDS = Path("docs") / "community-layouts"
REPO_URL = "https://github.com/taigikeyboard/taigikeyboard"
# A record's submission date is the day in Taiwan (no daylight saving).
TAIWAN = timezone(timedelta(hours=8))

# The form's fields in form order, id → label, as GitHub renders them into `### <label>` body headings
# (every field, `_No response_` when left empty). Labels are NFC. Keep in step with layout.yml
# (test_apply_submission.py checks) and with assets/layout.js (website repository), whose URL
# parameters are these ids.
FORM_FIELDS = {
    "code": "Share code（分享碼）",
    "name": "Layout name（佈局名稱）",
    "description": "Description（說明）",
}
FIELD_BY_LABEL = {label: field for field, label in FORM_FIELDS.items()}
# The first field: its heading marks an issue as this form (the workflow's `if:` checks the same).
FIRST_FIELD = next(iter(FORM_FIELDS))
NO_RESPONSE = "_No response_"
HEADING_RE = re.compile(r"^### (" + "|".join(re.escape(label) for label in FORM_FIELDS.values()) + r")[ \t]*$", re.M)

# The share text the app writes: CustomLayoutLink.swift / CustomLayoutLink.kt.
CODE_RE = re.compile(r"taigi-layout:v1\.([A-Za-z0-9_-]+)")
# Base names both apps store (custom-layouts-roadmap.md § Sharing).
BASES = {"phahTaigi", "qwerty", "moe1", "moe2", "tps"}
# Same limits as assets/layout-record.js (website repository). The app's own name cap is 40.
MAX_NAME = 40
MAX_DESCRIPTION = 1000
# A record is a few hundred bytes; the page refuses a URL past 8,000 characters anyway.
MAX_CODE = 8000
# Control, invisible, private-use and unassigned characters could hide text in the record
# (the same categories tools/i18n/apply_suggestion.py refuses).
REJECTED_CATEGORIES = {"Cc", "Cf", "Zl", "Zp", "Cs", "Co", "Cn"}
# GitHub logins: letters, digits, single hyphens, at most 39.
LOGIN_RE = re.compile(r"[A-Za-z0-9](?:[A-Za-z0-9-]{0,37}[A-Za-z0-9])?")
# CommonMark lets a backslash escape any ASCII punctuation, so escaped text renders as plain text:
# no HTML, links, headings, lists or emphasis.
MARKDOWN_PUNCTUATION_RE = re.compile(r"([!-/:-@\[-`{-~])")


class SubmissionError(ValueError):
    """The contributor's input was rejected; the message goes to the run log."""


def parse_body(body: str):
    """Returns {field: text} for every form field, or None when the first field is absent."""
    body = body.replace("\r\n", "\n").replace("\r", "\n")
    parts = HEADING_RE.split(body)
    sections = {}
    # parts = [preamble, label1, value1, label2, value2, ...]
    for label, value in zip(parts[1::2], parts[2::2]):
        field = FIELD_BY_LABEL[label]
        # A form heading typed into a field would make the field boundaries ambiguous.
        if field in sections:
            raise SubmissionError(f"The heading `### {label}` appears more than once; remove the copy typed into a field.")
        value = value.strip()
        sections[field] = "" if value == NO_RESPONSE else value
    return sections if FIRST_FIELD in sections else None


def is_hidden(char: str) -> bool:
    return unicodedata.category(char) in REJECTED_CATEGORIES


def check_text(text: str, field: str, limit: int, multiline: bool) -> None:
    label = FORM_FIELDS[field]
    if not text:
        raise SubmissionError(f"The {label} field is empty.")
    if len(text) > limit:
        raise SubmissionError(f"The {label} field is longer than {limit} characters.")
    if not multiline and "\n" in text:
        raise SubmissionError(f"The {label} field must be one line.")
    for char in text:
        if char != "\n" and is_hidden(char):
            raise SubmissionError(f"The {label} field contains an invisible or control character (U+{ord(char):04X}).")


def share_record(text: str) -> tuple[str, dict]:
    """The `taigi-layout:v1.<payload>` share text inside `text` and the layout record it holds, once
    the payload reads as a layout. Only the matched text is kept: base64url, safe inside a fence."""
    if len(text) > MAX_CODE:
        raise SubmissionError(f"The share code is longer than {MAX_CODE} characters.")
    match = CODE_RE.search(text)
    if match is None:
        raise SubmissionError("No share code found: copy it from the layout card's Share menu, starting with `taigi-layout:v1.`.")
    payload = match.group(1)
    # A deeply nested payload raises RecursionError. Python reads what JSON does not have (NaN, a number
    # past the double range, half a surrogate pair); in the index it would stop the website's build, so
    # the record must write back out as strict JSON in UTF-8.
    try:
        record = json.loads(base64.urlsafe_b64decode(payload + "=" * (-len(payload) % 4)))
        json.dumps(record, ensure_ascii=False, allow_nan=False).encode()
    except (binascii.Error, ValueError, RecursionError):
        raise SubmissionError("The share code is cut off or changed: copy it again from the app.") from None
    if (
        not isinstance(record, dict)
        or record.get("base") not in BASES
        or not isinstance(record.get("keys"), list)
        or not isinstance(record.get("name"), str)
    ):
        raise SubmissionError("The share code does not hold a layout: copy it again from the app.")
    return match.group(0), record


def imported_name(name: str) -> str:
    """The name the app saves on import (CustomLayout.imported()): the plain space stays, every other
    whitespace and hidden character goes. The app's 40-grapheme cap is left out: names made in the
    app already fit it, and a code-point cut could split a tone mark from its letter."""
    return "".join(char for char in name if char == " " or not (char.isspace() or is_hidden(char)))


def escape_markdown(text: str) -> str:
    return MARKDOWN_PUNCTUATION_RE.sub(r"\\\1", text)


def submission_date(created_at: str) -> str:
    """The Taiwan day (YYYY-MM-DD) of an issue's `created_at`, e.g. 2026-12-23T16:10:06Z → 2026-12-24."""
    return datetime.fromisoformat(created_at).astimezone(TAIWAN).date().isoformat()


def record_text(
    number: int, login: str, account: int, submitted: str, name: str, description: str, code: str, app_name: str
) -> str:
    # Each description line is its own paragraph, as the contributor wrote it.
    paragraphs = "\n\n".join(escape_markdown(line.strip()) for line in description.split("\n") if line.strip())
    return (
        f"# {escape_markdown(name)}\n\n"
        f"{paragraphs}\n\n"
        # Import keeps the name inside the code, which may differ from the submitted title.
        f"Name in the app: {escape_markdown(app_name)}\n\n"
        # The numeric id stays the contributor's when the login changes hands: the website lets that account
        # alone edit and delete the layout there.
        f"Contributor: [@{login}](https://github.com/{login}) (GitHub ID {account}) · "
        f"[Issue #{number}]({REPO_URL}/issues/{number})\n\n"
        f"Submitted: {submitted}\n\n"
        f"```text\n{code}\n```\n"
    )


# A record file as record_text writes it.
RECORD_RE = re.compile(
    r"# (?P<title>[^\n]*)\n\n"
    r"(?P<description>.+?)\n\n"
    r"Name in the app: (?P<app_name>[^\n]*)\n\n"
    rf"Contributor: \[@(?P<login>{LOGIN_RE.pattern})\]\(https://github\.com/(?P=login)\) \(GitHub ID (?P<account>[1-9]\d*)\) · "
    rf"\[Issue #(?P<number>\d+)\]\({re.escape(REPO_URL)}/issues/(?P=number)\)\n\n"
    r"Submitted: (?P<submitted>\d{4}-\d{2}-\d{2})\n\n"
    r"```text\n(?P<code>[^\n]*)\n```\n",
    re.S,
)
# A backslash before any character escape_markdown escapes.
MARKDOWN_ESCAPE_RE = re.compile(r"\\" + MARKDOWN_PUNCTUATION_RE.pattern)


def unescape_markdown(text: str) -> str:
    return MARKDOWN_ESCAPE_RE.sub(r"\1", text)


def read_record(text: str) -> dict:
    """The fields of a record file (record_text's output) as plain text, with the layout its share
    code holds; ValueError when the text is not such a record."""
    match = RECORD_RE.fullmatch(text)
    if match is None:
        raise ValueError("not a layout record as tools/layouts/apply_submission.py writes it")
    try:
        code, layout = share_record(match["code"])
    except SubmissionError:
        raise ValueError("its share code does not hold a layout") from None
    # The writer keeps only the share text; anything around it was added later.
    if code != match["code"]:
        raise ValueError("its share code line holds more than the share code")
    return {
        "number": int(match["number"]),
        "title": unescape_markdown(match["title"]),
        "description": [unescape_markdown(paragraph) for paragraph in match["description"].split("\n\n")],
        "appName": unescape_markdown(match["app_name"]),
        "contributor": match["login"],
        "contributorId": int(match["account"]),
        "submitted": match["submitted"],
        "code": code,
        "layout": layout,
    }


def current_layout(record: Path, edits_dir: Path) -> dict | None:
    """The layout the website shows for a record: its contributor's edit when there is one, None once it
    is deleted (it may then be submitted again)."""
    edit = edits_dir / f"{record.stem}.json"
    if not edit.exists():
        return read_record(record.read_text(encoding="utf-8"))["layout"]
    code = json.loads(edit.read_text(encoding="utf-8")).get("code")
    return code and share_record(code)[1]


def apply(repo_root: Path, edits_dir: Path, number: int, login: str, account: int, created_at: str, body: str) -> dict:
    sections = parse_body(body)
    if sections is None:
        return {"status": "skip"}
    if not LOGIN_RE.fullmatch(login):
        raise SubmissionError("The issue author is not a GitHub user.")
    code, record = share_record(sections.get("code", ""))
    app_name = imported_name(record["name"])
    name = sections.get("name", "")
    description = sections.get("description", "")
    check_text(name, "name", MAX_NAME, multiline=False)
    check_text(description, "description", MAX_DESCRIPTION, multiline=True)

    records = repo_root / RECORDS
    for existing in sorted(records.glob("[0-9]*.md")):
        # The layouts, not the codes: iOS and Android write a record's keys in different orders.
        if current_layout(existing, edits_dir) == record:
            raise SubmissionError(f"This layout is already on the website, as {existing.stem}.")

    path = RECORDS / f"{number}.md"
    (repo_root / path).write_text(
        record_text(number, login, account, submission_date(created_at), name, description, code, app_name), encoding="utf-8"
    )
    return {"status": "ok", "path": path.as_posix()}


def main() -> int:
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text(encoding="utf-8"))
    issue = event["issue"]
    try:
        outputs = apply(
            REPO_ROOT,
            Path(os.environ["LAYOUT_EDITS"]),
            int(issue["number"]),
            str(issue["user"]["login"]),
            int(issue["user"]["id"]),
            str(issue["created_at"]),
            issue.get("body") or "",
        )
    except SubmissionError as exc:
        print(f"layout submission rejected: {exc}", file=sys.stderr)
        outputs = {"status": "invalid"}
    # Every value is single-line by construction: a fixed status word, a path built from the issue number.
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as output:
        for key, value in outputs.items():
            output.write(f"{key}={value}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
