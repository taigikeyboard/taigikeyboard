#!/usr/bin/env python3
"""Words for the typing latency reports `tools/typing_latency.py` writes.

Run as a script, it prints the Discord message for one nightly run:

  typing_latency_report.py --url RUN_URL --commit SHA "Linux=reports/Linux" ... --ui "Web=reports/Web-UI" ...

Each argument is a platform's name and the folder of its report.json; a folder
without one is a platform that did not finish. `--ui` names the reports that
time a key until the screen is drawn; the others time the engine.
"""

from __future__ import annotations

import argparse
import json
from collections.abc import Callable
from pathlib import Path

PASS, FAIL, MISSING = "✅", "❌", "⚠️"
GROUPS = {"tl": "TL", "tl-digits": "TL with tone numbers", "poj": "POJ", "tps": "Bopomofo (TPS)"}
# Report key -> (its words in a sentence, unit, decimals).
MEASURES = {"p95": ("95% of keys", " ms", 1), "max": ("slowest key", " ms", 1), "startup_ms": ("startup", " ms", 0),
            "cpu_percent": ("CPU", "%", 1), "memory_mb": ("memory", " MB", 0)}
# What the resource numbers stand for, in the run's summary.
RESOURCES = {"startup_ms": "loading the dictionaries and answering the first key",
             "cpu_percent": "share of one processor core at 10 keys a second",
             "memory_mb": "what the engine holds after about 3,500 keys"}
GREEN, RED = 0x2ECC71, 0xE74C3C
Reports = dict[str, dict | None]


def amount(measure: str, value: float) -> str:
    _, unit, decimals = MEASURES[measure]
    return f"{value:.{decimals}f}{unit}"


def heading(name: str, measure: str, budget: dict[str, float]) -> str:
    """A column's name, with its limit when it has one."""
    return f"{name} < {budget[measure]:g}" if measure in budget else name


def slowest(report: dict) -> dict[str, float]:
    """Each speed measure at the platform's slowest input method."""
    return {measure: max(row[measure] for row in report["groups"]) for measure in report["budget_ms"]}


def over(report: dict) -> list[str]:
    """Every result that is not under its limit."""
    keys = [f"{GROUPS[row['group']]}, {MEASURES[measure][0]}: {amount(measure, row[measure])} (limit {limit:g})"
            for row in report["groups"] for measure, limit in report["budget_ms"].items() if row[measure] >= limit]
    return keys + [f"{MEASURES[measure][0]}: {amount(measure, report[measure])} (limit {limit:g})"
                   for measure, limit in report.get("resource_budget", {}).items() if report[measure] >= limit]


def markdown(report: dict) -> str:
    """The run's summary of one platform."""
    failures, budget = over(report), report["budget_ms"]
    target = "engine" if "resource_budget" in report else "key to screen"
    lines = [f"### {FAIL if failures else PASS} Typing latency: {report['name']}, {target}", "",
             *(f"- {FAIL} {failure}" for failure in failures), *([""] if failures else []),
             f"Milliseconds per key, {report['rounds']} rounds.", "",
             f"| | Input | Keys | Half of keys | {heading('95%', 'p95', budget)} | 99% of keys | {heading('Slowest', 'max', budget)} |",
             "|---|---|---:|---:|---:|---:|---:|"]
    for row in report["groups"]:
        mark = PASS if all(row[measure] < limit for measure, limit in budget.items()) else FAIL
        lines.append(f"| {mark} | {GROUPS[row['group']]} | {row['keys']} | {row['p50']:.2f} | {row['p95']:.2f} "
                     f"| {row['p99']:.2f} | {row['max']:.2f} |")
    limits = report.get("resource_budget", {})
    lines += [""] if "resource_budget" in report else []
    for measure, meaning in RESOURCES.items() if "resource_budget" in report else ():
        limit = f", limit {limits[measure]:g}" if measure in limits else ""
        mark = FAIL if limit and report[measure] >= limits[measure] else PASS
        lines.append(f"- {mark} {MEASURES[measure][0]}: {amount(measure, report[measure])}{limit} ({meaning})")
    return "\n".join(lines) + "\n"


def table(reports: Reports, headings: dict[str, str], values: Callable[[dict], dict[str, float]],
          limits: Callable[[dict], dict[str, float]]) -> str:
    """A line per platform under `heading < limit`; platforms with limits of their own get a part of their own.

    Narrow enough for a phone, which wraps a code block at about 40 characters.
    """
    # An icon and its space take the width of three characters.
    width = max(map(len, reports)) + 3
    parts: dict[tuple[float, ...], list[str]] = {}
    for name, report in reports.items():
        if report is None:
            continue
        budget, measured = limits(report), values(report)
        late = {measure: measured[measure] >= budget[measure] for measure in headings}
        cells = "".join(f"{('>' if late[measure] else '') + f'{measured[measure]:.{MEASURES[measure][2]}f}':>11}" for measure in headings)
        parts.setdefault(tuple(budget[measure] for measure in headings), []).append(
            f"{FAIL if any(late.values()) else PASS} {name:{width - 3}}{cells}")
    blocks = [[" " * width + "".join(f"{f'{name} < {limit:g}':>11}" for name, limit in zip(headings.values(), budget, strict=True)), *rows]
              for budget, rows in parts.items()]
    lost = [f"{MISSING} {name:{width - 3}}{'no result':>11}" for name, report in reports.items() if report is None]
    return "```\n" + "\n\n".join("\n".join(block) for block in [*blocks, *([lost] if lost else [])]) + "\n```"


def headline(engine: Reports, ui: Reports) -> str:
    reports = [*engine.items(), *ui.items()]
    late = list(dict.fromkeys(name for name, report in reports if report and over(report)))
    lost = list(dict.fromkeys(name for name, report in reports if report is None))
    problems = [f"{', '.join(late)} slower than RIME"] * bool(late) + [f"no result from {', '.join(lost)}"] * bool(lost)
    return f"{FAIL if problems else PASS} Typing speed: {'; '.join(problems) or 'all passed'}"


def discord(engine: Reports, ui: Reports, url: str, commit: str) -> dict:
    """The webhook payload for one run; `None` is a platform without a report."""
    title = headline(engine, ui)
    speed = ({"p95": "95%", "max": "max"}, slowest, lambda report: report["budget_ms"])
    finished = {name: report for name, report in engine.items() if report}
    fields = [(heading, table(reports, *speed)) for heading, reports in
              (("⚙️ Engine (ms per key)", engine), ("🖼️ Key to screen (ms per key)", ui)) if reports]
    if finished:
        fields += [(heading, table(finished, headings, lambda report: report, lambda report: report["resource_budget"])) for heading, headings in
                   (("🚀 Startup (ms) and CPU (%)", {"startup_ms": "ms", "cpu_percent": "%"}), ("💾 Memory (MB)", {"memory_mb": "MB"}))]
    return {"allowed_mentions": {"parse": []},
            "embeds": [{"title": title, "url": url, "description": f"`{commit[:9]}`", "color": GREEN if title.startswith(PASS) else RED,
                        "fields": [{"name": heading, "value": text} for heading, text in fields]}]}


def read(arguments: list[str]) -> Reports:
    reports: Reports = {}
    for argument in arguments:
        name, folder = argument.split("=", 1)
        path = Path(folder) / "report.json"
        reports[name] = json.loads(path.read_text(encoding="utf-8")) if path.exists() else None
    return reports


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--url", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("engine", nargs="+", metavar="NAME=FOLDER")
    parser.add_argument("--ui", nargs="+", default=[], metavar="NAME=FOLDER")
    options = parser.parse_args()
    print(json.dumps(discord(read(options.engine), read(options.ui), options.url, options.commit)))


if __name__ == "__main__":
    main()
