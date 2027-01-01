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
# What the engine runs for one timed key, in order.
ENGINE_STEPS = "Spelling → dictionary search → your learned and custom words → ranking"
TESTED = "⚙️ **Engine: tested**"
NOT_TESTED = "🖼️ **UI: not tested** (drawing the keyboard and candidate window)"
# Reported without a limit: (report key, table heading, unit, decimals, what it is).
RESOURCES = (("startup_ms", "startup", " ms", 0, "loading the dictionaries and answering the first key"),
             ("cpu_percent", "CPU", "%", 1, "share of one processor core at 10 keys a second"),
             ("memory_mb", "memory", " MB", 0, "what the engine holds after about 3,500 keys"))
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
    lines += [f"- {heading[0].upper()}{heading[1:]}: {report[key]:.{decimals}f}{unit} ({meaning})"
              for key, heading, unit, decimals, meaning in RESOURCES]
    return "\n".join(lines) + "\n"


def icon(report: dict | None) -> str:
    return MISSING if report is None else FAIL if over(report) else PASS


def speed_table(reports: dict[str, dict | None], budget: dict[str, float]) -> str:
    """A line per platform: its slowest input method, against the limits.

    Narrow enough for a phone, which wraps a code block at about 40 characters.
    """
    # An icon and its space take the width of three characters.
    width = max(map(len, reports)) + 3
    rows = [" " * width + "".join(f"{heading:>9}" for heading in ("95% keys", "slowest")),
            f"{'Limit':{width}}" + "".join(f"{limit:9.0f}" for limit in budget.values())]
    for name, report in reports.items():
        worst = [max(row[measure] for row in report["groups"]) for measure in budget] if report else []
        cells = "".join(f"{value:9.1f}" for value in worst) or f"{'no result':>11}"
        rows.append(f"{icon(report)} {name:{width - 3}}{cells}")
    return "```\n" + "\n".join(rows) + "\n```"


def resource_table(reports: dict[str, dict]) -> str:
    width = max(map(len, reports))
    rows = [" " * width + "".join(f"{heading:>9}" for _, heading, *_ in RESOURCES)]
    rows += [f"{name:{width}}" + "".join(f"{f'{report[key]:.{decimals}f}{unit}':>9}" for key, _, unit, decimals, _ in RESOURCES)
             for name, report in reports.items()]
    return "```\n" + "\n".join(rows) + "\n```"


def discord(reports: dict[str, dict | None], url: str, commit: str) -> dict:
    """The webhook payload for one run; `None` is a platform without a report."""
    finished = {name: report for name, report in reports.items() if report}
    missing = [f"{MISSING} **{name}**: the test did not finish" for name in reports if name not in finished]
    failures = missing + [f"{FAIL} **{name}**: {failure}" for name, report in finished.items() for failure in over(report)]
    passed = sum(not over(report) for report in finished.values())
    fields = []
    if failures:
        fields.append({"name": "Needs a look", "value": "\n".join(failures)[:1024]})
    fields.append({"name": "Target", "value": f"{TESTED}\n{NOT_TESTED}"})
    if finished:
        budget = next(iter(finished.values()))["budget_ms"]
        fields += [{"name": "Typing speed, in milliseconds per key", "value": speed_table(reports, budget)},
                   {"name": "Startup, CPU and memory (no limit yet)", "value": resource_table(finished)}]
    fields.append({"name": "What the engine does in that time", "value": ENGINE_STEPS})
    return {"allowed_mentions": {"parse": []},
            "embeds": [{"title": f"{FAIL if failures else PASS} Engine speed: {passed} of {len(reports)} platforms passed",
                        "url": url, "description": f"`{commit[:9]}` · open the title for every input method",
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
