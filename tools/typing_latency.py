#!/usr/bin/env python3
"""Typing latency of this tree against a fixed budget per key.

Runs `desktop/crates/taigi-desktop-soak/tests/typing_latency.rs` ROUNDS times.
Every round types the same keys into fresh user data, and each key keeps its
fastest round, which drops interruptions by the rest of the machine.

Fails (exit 1) when a keystroke group's p95 or slowest key is over the budget.
A group over it is measured for a second batch of rounds first, so one slow
spell of the machine does not fail the run.

What it does not time: the candidate window and the host application.
Used by .github/workflows/typing-latency.yml; locally `make typing-latency`.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
TARGET_DIR = REPO_ROOT / "desktop" / "target"

# Milliseconds per key, the same on every platform; docs/architecture/typing-latency.md
# § The budget says where they come from. Never raised to hide a slowdown.
BUDGET_MS = {"p95": 16.0, "max": 30.0}


def build() -> Path:
    """The release-mode test binary."""
    lines = subprocess.run(
        ["cargo", "test", "--release", "--manifest-path", str(REPO_ROOT / "desktop" / "Cargo.toml"), "-p", "taigi-desktop-soak",
         "--test", "typing_latency", "--no-run", "--message-format=json-render-diagnostics"],
        check=True, stdout=subprocess.PIPE, encoding="utf-8", env={**os.environ, "CARGO_TARGET_DIR": str(TARGET_DIR)}).stdout.splitlines()
    binaries = [m["executable"] for m in map(json.loads, lines)
                if m.get("reason") == "compiler-artifact" and m["target"]["name"] == "typing_latency" and m.get("executable")]
    return Path(binaries[-1])


def run_batch(binary: Path, count: int, scratch: Path) -> list[dict]:
    rounds = []
    for _ in range(count):
        out = scratch / "round.json"
        done = subprocess.run([str(binary), "--ignored", "--exact", "typing_latency"], stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                              text=True, errors="replace", env={**os.environ, "TAIGI_LATENCY_OUT": str(out)}, check=False)
        if done.returncode != 0:
            raise SystemExit(f"{binary} failed:\n{done.stdout}")
        rounds.append(json.loads(out.read_text(encoding="utf-8")))
    return rounds


def fastest(rounds: list[dict]) -> dict[str, list[float]]:
    """Each group's keys in ms, every key at its fastest round."""
    return {name: [min(key) / 1000 for key in zip(*(r["groups_us"][name] for r in rounds), strict=True)]
            for name in rounds[0]["groups_us"]}


def summarize(groups: dict[str, list[float]]) -> list[dict]:
    rows = []
    for name, keys in groups.items():
        ordered = sorted(keys)
        rows.append({"group": name, "keys": len(keys),
                     **{f"p{percent}": ordered[(len(ordered) - 1) * percent // 100] for percent in (50, 95, 99)},
                     "max": ordered[-1]})
    return rows


def over_budget(rows: list[dict]) -> list[str]:
    return [f"{row['group']} {measure}: {row[measure]:.1f} ms, budget {budget:.0f} ms"
            for row in rows for measure, budget in BUDGET_MS.items() if row[measure] > budget]


def markdown(report: dict) -> str:
    lines = [f"### Typing latency: {report['commit']}", "",
             f"{report['rounds']} rounds, {sys.platform}. Milliseconds per key; "
             f"the budget is p95 {BUDGET_MS['p95']:.0f} ms and slowest key {BUDGET_MS['max']:.0f} ms.", "",
             "| Group | Keys | p50 | p95 | p99 | Slowest |", "|---|---:|---:|---:|---:|---:|"]
    lines += [f"| {row['group']} | {row['keys']} | {row['p50']:.2f} | {row['p95']:.2f} | {row['p99']:.2f} | {row['max']:.2f} |"
              for row in report["groups"]]
    lines += ["", f"Loading the dictionaries on the first key (no budget): {report['setup_ms']:.1f} ms.", ""]
    lines += [f"**Over budget:** {failure}" for failure in report["failures"]] or ["Every group is within the budget."]
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--rounds", type=int, default=10, help="rounds per batch")
    parser.add_argument("--out", type=Path, default=TARGET_DIR / "typing-latency")
    options = parser.parse_args()

    options.out.mkdir(parents=True, exist_ok=True)
    binary = build()
    with tempfile.TemporaryDirectory(prefix="typing-latency-") as scratch:
        rounds = run_batch(binary, options.rounds, Path(scratch))
        if over_budget(summarize(fastest(rounds))):
            rounds += run_batch(binary, options.rounds, Path(scratch))

    rows = summarize(fastest(rounds))
    commit = subprocess.run(["git", "-C", str(REPO_ROOT), "describe", "--always", "--dirty", "--exclude=*"],
                            check=True, stdout=subprocess.PIPE, text=True).stdout.strip()
    report = {"commit": commit, "rounds": len(rounds), "budget_ms": BUDGET_MS, "groups": rows, "failures": over_budget(rows),
              "setup_ms": min(r["setup_us"] for r in rounds) / 1000}
    (options.out / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    (options.out / "report.md").write_text(markdown(report), encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    print(markdown(report))
    return 1 if report["failures"] else 0


if __name__ == "__main__":
    sys.exit(main())
