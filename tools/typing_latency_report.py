#!/usr/bin/env python3
"""Words for the typing latency reports `tools/typing_latency.py` writes.

Run as a script, it prints the Discord message for one nightly run:

  typing_latency_report.py --url RUN_URL --commit SHA "Linux=reports/linux" ...

Each argument is a platform's name and the folder of its report.json; a folder
without one is a platform that did not finish.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path

PASS, FAIL, MISSING = "✅", "❌", "⚠️"
GROUPS = {"tl": "TL", "tl-digits": "TL with tone numbers", "poj": "POJ", "tps": "Bopomofo (TPS)"}
MEASURES = {"p95": "95% of keys", "max": "slowest key"}
# The engine parts one timed key runs, in order.
ENGINE_PARTS = ("Spelling: turns the key into the text being typed", "Dictionary search: finds the matching words",
                "Your words: adds learned and custom words", "Ranking: puts the likeliest word first")
TESTED = "⚙️ **Engine: tested**, from the key press until the candidates are ready"
NOT_TESTED = "🖼️ **UI: not tested**, drawing the keyboard and the candidate window"
# Reported without a limit: (report key, table heading, what it is).
RESOURCES = (("startup_ms", "start ms", "Startup: loading the dictionaries and answering the first key"),
             ("cpu_percent", "CPU %", "CPU: share of one processor core at 10 keys a second"),
             ("memory_mb", "MB", "Memory: what the engine holds after about 3,500 keys"))
GREEN, RED = 0x2ECC71, 0xE74C3C


def mark(row: dict, budget: dict[str, float]) -> str:
    return PASS if all(row[measure] <= limit for measure, limit in budget.items()) else FAIL


def limits(budget: dict[str, float]) -> list[str]:
    return [f"{MEASURES[measure]}: {limit:.0f} ms or less" for measure, limit in budget.items()]


def over(report: dict) -> list[str]:
    return [f"{GROUPS[row['group']]}, {MEASURES[measure]}: {row[measure]:.1f} ms (limit {limit:.0f})"
            for row in report["groups"] for measure, limit in report["budget_ms"].items() if row[measure] > limit]


def markdown(report: dict) -> str:
    budget = report["budget_ms"]
    lines = [f"### {FAIL if over(report) else PASS} Typing latency: {report['name']}, engine", "",
             f"- {TESTED}", f"- {NOT_TESTED}", f"- Passes when {' and '.join(limits(budget))}", "",
             f"Milliseconds per key, {report['rounds']} rounds.", "",
             "| | Input | Keys | Half of keys | 95% of keys | 99% of keys | Slowest key |", "|---|---|---:|---:|---:|---:|---:|"]
    lines += [f"| {mark(row, budget)} | {GROUPS[row['group']]} | {row['keys']} | {row['p50']:.2f} | {row['p95']:.2f} "
              f"| {row['p99']:.2f} | {row['max']:.2f} |" for row in report["groups"]]
    lines += ["", "No limit yet:", ""]
    lines += [f"- {meaning}: {report[key]:.1f} {unit}" for (key, _, meaning), unit in zip(RESOURCES, ("ms", "%", "MB"), strict=True)]
    return "\n".join(lines) + "\n"


def table(reports: dict[str, dict | None], budget: dict[str, float]) -> str:
    """A line per platform: its slowest input method, against the limits.

    Narrow enough for a phone, which wraps a code block at about 40 characters.
    """
    width = max(map(len, [*reports, "Limit"])) + 2
    rows = [" " * width + "".join(f"{header:>9}" for header in ("95% keys", "slowest")),
            f"{'Limit':{width}}" + "".join(f"{limit:9.0f}" for limit in budget.values())]
    for name, report in reports.items():
        if report is None:
            rows.append(f"{name:{width}}{'no result':>18} {MISSING}")
            continue
        worst = (max(row[measure] for row in report["groups"]) for measure in budget)
        rows.append(f"{name:{width}}" + "".join(f"{value:9.1f}" for value in worst) + f" {FAIL if over(report) else PASS}")
    return "```\n" + "\n".join(rows) + "\n```"


def resource_table(reports: dict[str, dict]) -> str:
    width = max(map(len, reports)) + 2
    rows = [" " * width + "".join(f"{heading:>9}" for _, heading, _ in RESOURCES)]
    rows += [f"{name:{width}}" + "".join(f"{report[key]:9.1f}" for key, _, _ in RESOURCES) for name, report in reports.items()]
    return "```\n" + "\n".join(rows) + "\n```"


def discord(reports: dict[str, dict | None], url: str, commit: str) -> dict:
    """The webhook payload for one run; `None` is a platform without a report."""
    finished = {name: report for name, report in reports.items() if report}
    failures = [f"{FAIL} **{name}**: {failure}" for name, report in finished.items() for failure in over(report)]
    failures += [f"{MISSING} **{name}**: the test did not finish" for name in reports if name not in finished]
    passed = sum(not over(report) for report in finished.values())
    fields = [{"name": "What was tested", "value": "\n".join([TESTED, *(f"• {part}" for part in ENGINE_PARTS), NOT_TESTED])}]
    if finished:
        budget = next(iter(finished.values()))["budget_ms"]
        fields += [{"name": "A platform passes when", "value": "\n".join(f"• {limit}" for limit in limits(budget))},
                   {"name": "Engine results in milliseconds (each platform's slowest input method)", "value": table(reports, budget)},
                   {"name": "Startup, CPU and memory of the engine (no limit yet)",
                    "value": "\n".join(f"• {meaning}" for _, _, meaning in RESOURCES) + "\n" + resource_table(finished)}]
    if failures:
        fields.append({"name": "Needs a look", "value": "\n".join(failures)[:1024]})
    return {"allowed_mentions": {"parse": []},
            "embeds": [{"title": f"{FAIL if failures else PASS} Engine typing latency: {passed} of {len(reports)} platforms passed",
                        "url": url, "description": f"Time the engine takes to answer one key. `main` at {commit[:9]}; open the title for every input method.",
                        "color": RED if failures else GREEN, "fields": fields}]}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--url", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("platforms", nargs="+", metavar="NAME=FOLDER")
    options = parser.parse_args()
    reports: dict[str, dict | None] = {}
    for platform in options.platforms:
        name, folder = platform.split("=", 1)
        path = Path(folder) / "report.json"
        reports[name] = json.loads(path.read_text(encoding="utf-8")) if path.exists() else None
    print(json.dumps(discord(reports, options.url, options.commit)))


if __name__ == "__main__":
    main()
