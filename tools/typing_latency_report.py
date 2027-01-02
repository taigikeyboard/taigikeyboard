#!/usr/bin/env python3
"""Words for the typing latency reports `tools/typing_latency.py` writes.

Run as a script, it prints the Discord message for one nightly run:

  typing_latency_report.py --url RUN_URL "Linux=reports/Linux" ... --ui "Web=reports/Web-UI" ...

Each argument is a platform's name and the folder of its report.json; a folder
without one is a platform that did not finish. `--ui` names the reports that
time a key until the screen is drawn; the others time the engine.
"""

from __future__ import annotations

import argparse
import json
from collections.abc import Callable, Iterable
from pathlib import Path

# A reference, not a contest: no cross and no warning sign.
NORMAL, SLOWER, MISSING = "🟢", "🟡", "⚪"
# The error of a measurement, for hosted runners differ in speed: the 90th
# percentile of nine results of RIME is 15 to 29% over their middle, by measure,
# and the worst 43%. Memory hardly moves (docs/architecture/typing-latency.md § Reading the result).
TOLERANCE = 1.2
EXACT = {"memory_mb"}
GROUPS = {"tl": "TL", "tl-digits": "TL with tone numbers", "poj": "POJ", "tps": "Bopomofo (TPS)"}
SPEED = ("p95", "max")
# Report key -> (its name, unit, decimals, what the number stands for).
RESOURCES = {"startup_ms": ("startup", " ms", 0, "loading the dictionaries and answering the first key"),
             "cpu_percent": ("CPU", "%", 1, "share of one processor core at 10 keys a second"),
             "memory_mb": ("memory", " MB", 0, "what the engine holds after the last key")}
DECIMALS = {**dict.fromkeys(SPEED, 1), **{measure: decimals for measure, (_, _, decimals, _) in RESOURCES.items()}}
GRAY = 0x95A5A6
Reports = dict[str, dict | None]
Numbers = dict[str, float]


def heading(name: str, measure: str, limits: Numbers) -> str:
    """A column's name, with its limit when it has one."""
    return f"{name} < {limits[measure]:g}" if measure in limits else name


def is_late(measure: str, values: Numbers, limits: Numbers) -> bool:
    """Whether the value is over its limit by more than the error of the measurement."""
    return measure in limits and values[measure] > limits[measure] * (1 if measure in EXACT else TOLERANCE)


def mark(measures: Iterable[str], values: Numbers, limits: Numbers) -> str:
    """Empty for numbers without a limit."""
    if not limits:
        return ""
    return SLOWER if any(is_late(measure, values, limits) for measure in measures) else NORMAL


def number(measure: str, values: Numbers, limits: Numbers, decimals: int) -> str:
    """The value, after a `>` when it is over its limit, beyond the error."""
    return f"{'>' if is_late(measure, values, limits) else ''}{values[measure]:.{decimals}f}"


def slowest(report: dict) -> Numbers:
    """Each speed measure at the platform's slowest input method."""
    return {measure: max(row[measure] for row in report["groups"]) for measure in SPEED}


def over(report: dict) -> bool:
    """Whether any result is over its limit, beyond the error."""
    return (any(is_late(measure, slowest(report), report["budget_ms"]) for measure in SPEED)
            or any(is_late(measure, report, report.get("resource_budget", {})) for measure in RESOURCES))


def markdown(report: dict) -> str:
    """The run's summary of one platform."""
    budget = report["budget_ms"]
    target = "engine" if "resource_budget" in report else "key to screen"
    rule = f" {SLOWER} is more than {TOLERANCE - 1:.0%} over RIME{', any amount for memory' if 'resource_budget' in report else ''}." if budget else ""
    lines = [f"### Performance report: {report['name']}, {target}", "",
             f"Milliseconds per key, {report['rounds']} rounds.{rule}", "",
             f"| | Input | Keys | Half of keys | {heading('95%', 'p95', budget)} | 99% of keys | {heading('Slowest', 'max', budget)} |",
             "|---|---|---:|---:|---:|---:|---:|"]
    for row in report["groups"]:
        lines.append(f"| {mark(SPEED, row, budget)} | {GROUPS[row['group']]} | {row['keys']} | {row['p50']:.2f} "
                     f"| {number('p95', row, budget, 2)} | {row['p99']:.2f} | {number('max', row, budget, 2)} |")
    if "resource_budget" in report:
        limits = report["resource_budget"]
        lines.append("")
        for measure, (name, unit, decimals, meaning) in RESOURCES.items():
            limit = f", limit {limits[measure]:g}" if measure in limits else ""
            lines.append(" ".join(filter(None, ("-", mark([measure], report, limits),
                                                f"{name}: {number(measure, report, limits, decimals)}{unit}{limit} ({meaning})"))))
    return "\n".join(lines) + "\n"


def table(reports: Reports, headings: dict[str, str], values: Callable[[dict], Numbers], limits: Callable[[dict], Numbers]) -> str:
    """A line per platform under `heading < limit`; platforms without limits get a part of their own.

    Narrow enough for a phone, which wraps a code block at about 40 characters.
    """
    # An icon and its space take the width of three characters.
    width = max(map(len, reports)) + 3
    parts: dict[tuple[str, ...], list[str]] = {}
    for name, report in reports.items():
        if report is None:
            continue
        budget, measured = limits(report), values(report)
        icon = mark(headings, measured, budget)
        cells = "".join(f"{number(measure, measured, budget, DECIMALS[measure]):>11}" for measure in headings)
        columns = tuple(heading(words, measure, budget) for measure, words in headings.items())
        parts.setdefault(columns, []).append(f"{f'{icon} ' if icon else '   '}{name:{width - 3}}{cells}")
    blocks = [[" " * width + "".join(f"{column:>11}" for column in columns), *rows] for columns, rows in parts.items()]
    lost = [f"{MISSING} {name:{width - 3}}{'no result':>11}" for name, report in reports.items() if report is None]
    return "```\n" + "\n\n".join("\n".join(block) for block in [*blocks, *([lost] if lost else [])]) + "\n```"


def discord(engine: Reports, ui: Reports, url: str) -> dict:
    """The webhook payload for one run; `None` is a platform without a report."""
    speed = ({"p95": "95%", "max": "max"}, slowest, lambda report: report["budget_ms"])
    finished = {name: report for name, report in engine.items() if report}
    fields = [(title, table(reports, *speed)) for title, reports in
              (("⚙️ Engine latency (ms per key)", engine), ("🖼️ Key-to-screen latency (ms per key)", ui)) if reports]
    if finished:
        fields += [(title, table(finished, headings, lambda report: report, lambda report: report["resource_budget"])) for title, headings in
                   (("🚀 Startup (ms) and CPU (%)", {"startup_ms": "ms", "cpu_percent": "%"}), ("💾 Memory (MB)", {"memory_mb": "MB"}))]
    return {"allowed_mentions": {"parse": []},
            "embeds": [{"title": "Performance report", "url": url, "color": GRAY,
                        "fields": [{"name": title, "value": text} for title, text in fields]}]}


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
    parser.add_argument("engine", nargs="+", metavar="NAME=FOLDER")
    parser.add_argument("--ui", nargs="+", default=[], metavar="NAME=FOLDER")
    options = parser.parse_args()
    print(json.dumps(discord(read(options.engine), read(options.ui), options.url)))


if __name__ == "__main__":
    main()
