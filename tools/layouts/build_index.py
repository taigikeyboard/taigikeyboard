#!/usr/bin/env python3
# Builds the layout store's index from the community layout records, docs/community-layouts/<issue>.md.
# Run by the website build (custom-layouts-roadmap.md § Layout store); the index is never committed,
# so two submissions never touch one file.
#
# Usage: build_index.py OUTPUT.json — one entry per layout, newest submission first:
#   number, title, description (paragraphs), appName, contributor (GitHub login), contributorId (its numeric id), submitted (the day in
#   Taiwan, YYYY-MM-DD), code (share code), layout (the record the code holds, as submitted). Every
#   string in an entry, `layout` included, is untrusted contributor text: a page shows it as text
#   (textContent), never as HTML. `<` is written as \u003c, so the JSON stays inert even inline in a
#   <script> element.

import json
import sys
from pathlib import Path

from apply_submission import RECORDS, REPO_ROOT, read_record


def build_index(records_dir: Path) -> list[dict]:
    """Every `<issue>.md` record in `records_dir`, newest first; of records holding the same layout, only
    the earliest submission. A file that does not read as a record stops the build, naming the file."""
    entries = []
    # iterdir, not glob: a missing folder (a checkout without the records) fails instead of giving an empty store.
    for path in records_dir.iterdir():
        if path.suffix != ".md" or not (path.stem.isascii() and path.stem.isdigit()):
            continue
        try:
            entry = read_record(path.read_text(encoding="utf-8"))
        except ValueError as exc:
            raise ValueError(f"{path}: {exc}") from None
        if entry["number"] != int(path.stem):
            raise ValueError(f"{path}: names issue #{entry['number']}, not #{path.stem}")
        entries.append(entry)
    kept = []
    # apply_submission.py refuses a code already recorded; two submissions open at once both get past it.
    for entry in sorted(entries, key=lambda entry: entry["number"]):
        first = next((other for other in kept if other["layout"] == entry["layout"]), None)
        if first is None:
            kept.append(entry)
        else:
            print(f"#{entry['number']} left out: the same layout as #{first['number']}", file=sys.stderr)
    return kept[::-1]


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print("usage: build_index.py OUTPUT.json", file=sys.stderr)
        return 2
    index = build_index(REPO_ROOT / RECORDS)
    Path(argv[1]).write_text(json.dumps(index, ensure_ascii=False).replace("<", "\\u003c"), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
