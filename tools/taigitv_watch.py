#!/usr/bin/env python3
"""Read the PTS Taigi new-word list, compare it with the committed capture and report changes."""

from __future__ import annotations

import argparse
import hashlib
import html
import json
import re
import time
import urllib.request
from collections.abc import Callable
from datetime import UTC, datetime
from http.client import HTTPException
from pathlib import Path

from kautian_watch import bounded, discord_text, embed_payload, github, safe

LIST_URL = "https://www.taigitv.org.tw/taigi-words"
TITLE = "chore(dictionary): PTS Taigi new words have changed"
ANNOUNCEMENT = "公視台語新詞有更新"
ROOT = Path(__file__).parents[1]
CAPTURE = ROOT / "dictionary/sources/official/taigitv/data/raw/taigitv.json"
SOURCES = ROOT / "dictionary/docs/SOURCES.md"
CARD, PAGER = '<div class="col-lg-4 mb-20">', '<nav class="pag-nav">'
# The site answers 200 requests per window (x-ratelimit-limit); the list is about 180 pages.
PAUSE_SECONDS = 0.5
ATTEMPTS = 4
# One capture entry: id, title (Hanji), pn (TL readings), zh (Mandarin), tags.
Entry = dict


def plain(fragment: str) -> str:
    return html.unescape(re.sub(r"<[^>]+>", "", fragment)).strip()


def parse_page(page: str) -> list[Entry]:
    # The pager follows the last card, so a page without it was cut off.
    if PAGER not in page:
        raise ValueError("No pager; the page is cut off or the site layout has changed")
    entries = []
    for card in page.split(PAGER)[0].split(CARD)[1:]:
        link = re.search(r'/taigi-words/(\d+)" title="([^"]*)"', card)
        readings = re.findall(r'<p class="eng[^"]*">(.*?)</p>', card, re.DOTALL)
        mandarin = re.search(r"對應華語：</div>\s*<div[^>]*>(.*?)</div>", card, re.DOTALL)
        # The site leaves out a row that has no value; a row it does show must parse.
        if (
            not link
            or ("音讀：" in card and not readings)
            or ("對應華語：" in card and not mandarin)
        ):
            raise ValueError("Unreadable word card; the site layout has changed")
        tags = re.findall(r'/taigi-words/tag/(\d+)"\s*title="#([^"]*)"', card)
        entries.append(
            {
                "id": int(link[1]),
                # Not stripped: some titles end in a space, in the committed capture too.
                "title": html.unescape(link[2]),
                "pn": [plain(reading) for reading in readings],
                "zh": plain(mandarin[1]) if mandarin else "",
                "tags": [
                    {"id": int(number), "title": html.unescape(name)}
                    for number, name in sorted(tags, key=lambda tag: int(tag[0]))
                ],
            }
        )
    return entries


def download(number: int) -> str:
    request = urllib.request.Request(
        f"{LIST_URL}?page={number}", headers={"User-Agent": "Mozilla/5.0 (compatible)"}
    )
    for attempt in range(1, ATTEMPTS + 1):
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                return response.read().decode("utf-8")
        except (OSError, HTTPException) as error:
            if attempt == ATTEMPTS:
                raise
            print(f"Page {number}, attempt {attempt}: {error}; retrying")
            time.sleep(20 * attempt)
    raise AssertionError("unreachable")


def fetch(page: Callable[[int], str] = download) -> list[Entry]:
    """Every entry, oldest first. Raises rather than return an incomplete list."""
    first = page(1)
    newest = parse_page(first)
    last = max(map(int, re.findall(r"/taigi-words\?page=(\d+)", first)), default=0)
    if not newest or not last:
        raise ValueError("No words or page links on page 1; the site layout has changed")
    # The list is newest first, so an addition or a removal while it is read shifts
    # the pages after it. An addition changes page 1; a removal changes the last page.
    oldest = parse_page(page(last))
    entries = list(newest)
    for number in range(2, last + 1):
        time.sleep(PAUSE_SECONDS)
        found = parse_page(page(number))
        if not found or (number < last and len(found) != len(newest)):
            raise ValueError(f"Page {number} of {last} has {len(found)} words")
        entries += found
    unique = len({entry["id"] for entry in entries})
    if found != oldest or parse_page(page(1)) != newest or unique != len(entries):
        raise ValueError("The list changed while it was read; run the check again")
    return sorted(entries, key=lambda entry: entry["id"])


def compare(before: list[Entry], after: list[Entry]) -> dict[str, list]:
    old, new = ({entry["id"]: entry for entry in side} for side in (before, after))
    changed = [(old[key], new[key]) for key in sorted(old.keys() & new.keys())]
    difference = {
        "added": [new[key] for key in sorted(new.keys() - old.keys())],
        "removed": [old[key] for key in sorted(old.keys() - new.keys())],
        "modified": [[left, right] for left, right in changed if left != right],
    }
    if 2 * (len(difference["removed"]) + len(difference["modified"])) > len(old):
        raise ValueError(
            f"{len(difference['removed'])} words removed and {len(difference['modified'])} "
            "changed, over half the capture; the site layout has probably changed"
        )
    return difference


def word(entry: Entry) -> str:
    mandarin = f"（華語：{entry['zh']}）" if entry["zh"] not in ("", entry["title"]) else ""
    return f"{entry['title']} {' / '.join(entry['pn'])}".strip() + mandarin


def sections(difference: dict[str, list]) -> list[tuple[str, list[str]]]:
    """(heading, plain-text items) per kind of change."""
    edits, tag_edits = [], 0
    for before, after in difference["modified"]:
        fields = [
            f"{label} {old or '（空的）'} → {new or '（空的）'}"
            for label, old, new in (
                ("漢字", before["title"], after["title"]),
                ("音讀", " / ".join(before["pn"]), " / ".join(after["pn"])),
                ("華語", before["zh"], after["zh"]),
            )
            if old != new
        ]
        if fields:
            edits.append(f"{before['title']}：{'；'.join(fields)}")
        tag_edits += before["tags"] != after["tags"]
    found = [
        ("增加的詞", [word(entry) for entry in difference["added"]]),
        ("刪掉的詞", [word(entry) for entry in difference["removed"]]),
        ("修改的詞", edits),
    ]
    result = [(f"{title}（{len(items)}）", items) for title, items in found if items]
    # Tags do not reach the dictionary, and one renamed tag touches many words.
    return result + ([("其他改變", [f"標籤改 {tag_edits} 項"])] if tag_edits else [])


def markdown(difference: dict[str, list], *, brief: bool) -> str:
    return "\n\n".join(
        f"**{title}**\n\n"
        + "\n".join(bounded([f"- {safe(item)}" for item in items], len(items), brief=brief))
        for title, items in sections(difference)
    )


def discord_payload(difference: dict[str, list], repo: str, number: int) -> dict[str, object]:
    lines: list[str] = []
    for title, items in sections(difference):
        lines += ["", f"**{title}**", *(f"• {discord_text(safe(item))}" for item in items)]
    return embed_payload(ANNOUNCEMENT, lines[1:], repo, number)


def publish(
    difference: dict[str, list], repo: str, *, artifact_url: str, run_url: str
) -> int | None:
    """Returns the issue number when these changes were not in the issue yet."""
    if not any(difference.values()):
        print("No changes")
        return None
    identity = hashlib.sha256(json.dumps(difference, sort_keys=True).encode()).hexdigest()
    marker = f"<!-- taigitv-watch:data:{identity} -->"
    endpoint = f"repos/{repo}/issues"
    pages = github(
        f"{endpoint}?state=open&creator=github-actions%5Bbot%5D&per_page=100",
        "--paginate",
        "--slurp",
    )
    matches = [
        issue
        for page in pages
        for issue in page
        if issue["title"] == TITLE and "pull_request" not in issue
    ]
    if len(matches) > 1:
        raise ValueError("Multiple matching watch issues; refusing ambiguous update")
    if matches and marker in (matches[0]["body"] or ""):
        print("Issue already has these changes")
        return None
    body = (
        f"{marker}\n公視台語台的台語新詞辭庫有更新：{LIST_URL}\n\n"
        f"{markdown(difference, brief=True)}\n\n"
        f"[完整報告佮新掠的 JSON]({artifact_url}) · [檢查記錄]({run_url})\n"
    )
    if matches:
        number = matches[0]["number"]
        github(f"{endpoint}/{number}", "--method", "PATCH", payload={"body": body})
        print(f"Updated issue #{number}")
        return number
    issue = github(endpoint, "--method", "POST", payload={"title": TITLE, "body": body})
    print(f"Created issue #{issue['number']}")
    return issue["number"]


def adopt(report: Path) -> None:
    """Make the report's new capture the committed one and record its time."""
    [scrape] = report.glob("scrape-*.json")
    captured = datetime.strptime(scrape.stem, "scrape-%Y%m%dT%H%M%SZ")
    text, count = re.subn(
        r"(- \*\*Captured\*\*: `data/raw/taigitv\.json`) → .*",
        rf"\1 → {captured:%Y-%m-%d %H:%M} UTC",
        SOURCES.read_text(encoding="utf-8"),
    )
    if count != 1:
        raise ValueError("Expected exactly one Taigitv capture line in SOURCES.md")
    CAPTURE.write_bytes(scrape.read_bytes())
    SOURCES.write_text(text, encoding="utf-8")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    check = commands.add_parser("check", help="read the site and write the report directory")
    check.add_argument("committed", type=Path)
    check.add_argument("--output", type=Path, required=True)
    publication = commands.add_parser("publish")
    publication.add_argument("report", type=Path)
    publication.add_argument("--repo", required=True)
    publication.add_argument("--artifact-url", required=True)
    publication.add_argument("--run-url", required=True)
    publication.add_argument("--github-output", type=Path, required=True)
    discord = commands.add_parser("discord", help="print the webhook payload")
    discord.add_argument("report", type=Path)
    discord.add_argument("--repo", required=True)
    discord.add_argument("--issue", type=int, required=True)
    adoption = commands.add_parser("adopt", help="replace the committed capture")
    adoption.add_argument("report", type=Path, help="report directory written by check")
    arguments = parser.parse_args()
    if arguments.command == "check":
        captured = datetime.now(UTC)
        entries = fetch()
        difference = compare(json.loads(arguments.committed.read_text("utf-8")), entries)
        arguments.output.mkdir(parents=True, exist_ok=True)
        # The committed capture's own format, ready to replace it.
        (arguments.output / f"scrape-{captured:%Y%m%dT%H%M%SZ}.json").write_text(
            json.dumps(entries, ensure_ascii=False, indent=1), encoding="utf-8"
        )
        (arguments.output / "report.json").write_text(
            json.dumps(difference, ensure_ascii=False, indent=1), encoding="utf-8"
        )
        report = markdown(difference, brief=False) or "無改變。"
        (arguments.output / "diff.md").write_text(report + "\n", encoding="utf-8")
        print(f"{len(entries)} words\n{report}")
        return
    if arguments.command == "adopt":
        adopt(arguments.report)
        return
    difference = json.loads(arguments.report.read_text("utf-8"))
    if arguments.command == "publish":
        number = publish(
            difference,
            arguments.repo,
            artifact_url=arguments.artifact_url,
            run_url=arguments.run_url,
        )
        with arguments.github_output.open("a", encoding="utf-8") as output:
            output.write(f"changed={str(any(difference.values())).lower()}\n")
            if number is not None:
                output.write(f"new_data_issue={number}\n")
    else:
        print(json.dumps(discord_payload(difference, arguments.repo, arguments.issue)))


if __name__ == "__main__":
    main()
