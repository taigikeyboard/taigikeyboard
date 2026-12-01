"""Judges a soak run: every `read` event the driver logged against the check
its plan step carried, plus the resource samples and the logs.

Runs on the Mac after the run (needs node for convert.mjs). Input is a
platform's run dir as the driver leaves it:

  events.jsonl   `segment`, `window`, `error` and `read` events; a read
                 carries {text, preedit, latency_ms, check, segment, clause, step}
  samples.csv    time, phase, process, pid, cpu_pct, rss_kb
  logs/*.log     the platform's log capture

A finding is `fail` (a product bug unless the harness is at fault) or
`warn` (worth a look, never a verdict on its own).
"""

from __future__ import annotations

import csv
import json
import re
import statistics
import sys
import unicodedata
from dataclasses import asdict, dataclass, field
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "analyzer"))
import analyze  # noqa: E402
import keys  # noqa: E402
SLOW_COMMIT_MS = 500
IDLE_CPU_PCT = 5.0
BUSY_CPU_PCT, BUSY_CPU_SECONDS = 50.0, 10
RSS_GROWTH_RATIO = 1.5
RSS_WINDOW_SECONDS = 300
LOG_FATAL = re.compile(r"panic|segfault|core dump|SIGSEGV|SIGABRT", re.I)
LOG_PROBLEM = re.compile(rf"{LOG_FATAL.pattern}|\berror\b|\bcritical\b|assert", re.I)
# A session log holds every app's lines; only ours count. Linux names; a
# later driver passes its own.
LOG_OURS = re.compile(r"taigi|ibus|fcitx", re.I)


@dataclass
class Finding:
    severity: str  # fail / warn
    kind: str
    detail: str
    segment: int | None = None
    clause: int | None = None
    step: int | None = None
    evidence: dict = field(default_factory=dict)


def letters_only(text: str) -> str:
    """Lowercase ASCII letters of a romanization: o͘ → oo, ⁿ → nn, marks,
    digits and separators dropped."""
    text = unicodedata.normalize("NFD", text.replace("ⁿ", "nn").replace("ᴺ", "nn"))
    text = text.replace("o͘", "oo").replace("O͘", "oo")
    return "".join(c for c in text.lower() if "a" <= c <= "z")


def typed_tones(tl_num: str) -> list[tuple[str, str]]:
    """(letters, tone) per syllable, lowercased; the tone is "" where nothing
    was typed for it (tones 1 / 4 and the neutral tone, keys.py)."""
    return [(letters, "" if neutral or tone in ("", "1", "4") else tone)
            for letters, tone, neutral in keys.split_syllables(tl_num)]


def roman_problem(committed_tl: str, expected_tl: str, toned: bool) -> str | None:
    """Why a romanization commit does not match its source, or None. Letters
    are compared as one string — the engine's syllable split may differ from
    the source's (ti-an / tian); tones only on syllables whose tone key was
    typed, and only when both sides split the same way."""
    if letters_only(committed_tl) != letters_only(expected_tl):
        return f"letters {letters_only(committed_tl)!r}, source {letters_only(expected_tl)!r}"
    if not toned:
        return None
    got, want = typed_tones(committed_tl), typed_tones(expected_tl)
    if [letters for letters, _ in got] != [letters for letters, _ in want]:
        return None
    for (letters, tone_got), (_, tone_want) in zip(got, want):
        if tone_want and tone_got != tone_want:
            return f"{letters} typed with tone {tone_want}, written with tone {tone_got or '1/4'}"
    return None


def is_doubled(text: str) -> bool:
    half = len(text) // 2
    return len(text) >= 2 and len(text) % 2 == 0 and text[:half] == text[half:]


def check_reads(events: list[dict]) -> tuple[list[Finding], dict]:
    reads = [e for e in events if e.get("t") == "read"]
    findings: list[Finding] = []
    stats = {"reads": len(reads), "passed": 0, "by_kind": {}}
    # Romanization commits are converted to TL in one batch.
    roman = [(i, e) for i, e in enumerate(reads) if e["check"].get("kind") in ("roman", "literal")]
    converted = dict(zip((i for i, _ in roman), (c["tl_num"] for c in keys.convert([(e["text"], e["check"]["system"]) for _, e in roman]))))

    for i, event in enumerate(reads):
        check, text, preedit = event["check"], event.get("text", ""), event.get("preedit", "")
        kind = check.get("kind", "clean")
        where = {"segment": event.get("segment"), "clause": event.get("clause"), "step": event.get("step")}
        evidence = {"text": text, "preedit": preedit, "check": check}
        before = len(findings)

        def fail(name: str, detail: str, severity: str = "fail") -> None:
            findings.append(Finding(severity, name, detail, evidence=evidence, **where))

        if preedit:
            fail("stuck-preedit", f"composition {preedit!r} still open after the commit")
        elif is_doubled(text) and not check.get("may_double"):
            fail("double-commit", f"{text[: len(text) // 2]!r} written twice")
        elif kind == "empty":
            if text:
                fail("cancel-wrote-text", f"Escape should cancel; {text!r} was written")
        elif kind in ("hanji", "hanlo"):
            if not text:
                fail("nothing-committed", "confirm wrote nothing")
            elif re.search(r"\d", text):
                fail("tone-digit-leak", f"digit in committed {text!r}")
            elif kind == "hanji" and not analyze.is_hanji(text):
                fail("no-hanji", f"Hanji output wrote no Hanji: {text!r}", "warn")
        elif kind == "roman":
            if not text:
                fail("nothing-committed", "confirm wrote nothing")
            elif problem := roman_problem(converted[i], check["expected_tl"], check.get("toned", False)):
                fail("roman-mismatch", f"wrote {text!r}: {problem}")
        elif kind == "literal":
            # Commit as Typed writes the keys as typed (Telex tone letters
            # included) or their marked spelling; either way no letter is lost.
            if letters_only(text) != letters_only(check["typed"]) and \
                    letters_only(converted[i]) != letters_only(check["expected_tl"]):
                fail("literal-mismatch", f"Commit as Typed wrote {text!r}; typed {check['typed']!r}")
        elif kind == "tps_literal":
            if text.replace(" ", "") != check["expected"]:
                fail("tps-literal-mismatch", f"wrote {text!r}, typed glyphs {check['expected']!r}")
        latency = event.get("latency_ms")
        if latency is not None and latency > SLOW_COMMIT_MS:
            fail("slow-commit", f"{latency} ms from the last key to the text", "warn")
        tally = stats["by_kind"].setdefault(kind, {"pass": 0, "fail": 0})
        failed = any(f.severity == "fail" for f in findings[before:])
        tally["fail" if failed else "pass"] += 1
        stats["passed"] += 0 if failed else 1
    return findings, stats


def read_samples(path: Path) -> list[dict]:
    if not path.exists():
        return []
    with path.open(encoding="utf-8") as rows:
        return [{**row, "time": float(row["time"]), "cpu_pct": float(row["cpu_pct"]), "rss_kb": int(row["rss_kb"])}
                for row in csv.DictReader(rows)]


def check_samples(samples: list[dict]) -> tuple[list[Finding], dict]:
    findings: list[Finding] = []
    summary: dict = {}
    for process in sorted({s["process"] for s in samples}):
        rows = [s for s in samples if s["process"] == process]
        pids = list(dict.fromkeys(s["pid"] for s in rows))
        last_seen = {pid: max(s["time"] for s in rows if s["pid"] == pid) for pid in pids}
        first_seen = {pid: min(s["time"] for s in rows if s["pid"] == pid) for pid in pids}
        # Restarted = a pid stopped being seen and another appeared after it;
        # two live processes of one name are not a restart.
        gone = [pid for pid in pids if any(first_seen[other] > last_seen[pid] for other in pids if other != pid)]
        if gone:
            findings.append(Finding("fail", "process-restarted", f"{process} pid {', '.join(gone)} went away and "
                                    f"another took its place ({' → '.join(pids)}): a crash or a restart"))
        rss = [s["rss_kb"] for s in rows]
        cpu = [s["cpu_pct"] for s in rows]
        start, end = rows[0]["time"], rows[-1]["time"]
        first = [s["rss_kb"] for s in rows if s["time"] - start <= RSS_WINDOW_SECONDS]
        last = [s["rss_kb"] for s in rows if end - s["time"] <= RSS_WINDOW_SECONDS]
        if end - start >= 2 * RSS_WINDOW_SECONDS and statistics.median(last) > RSS_GROWTH_RATIO * statistics.median(first):
            findings.append(Finding("warn", "rss-growth",
                                    f"{process} RSS median {statistics.median(first) // 1024} MB in the first 5 min, "
                                    f"{statistics.median(last) // 1024} MB in the last 5 min"))
        # A sample's CPU covers the interval before it, so the first idle
        # sample after typing still carries typing.
        idle = [s["cpu_pct"] for previous, s in zip(rows, rows[1:]) if s["phase"] == "idle" and previous["phase"] == "idle"]
        if idle and statistics.mean(idle) > IDLE_CPU_PCT:
            findings.append(Finding("warn", "idle-cpu", f"{process} averages {statistics.mean(idle):.1f}% CPU while nothing is typed"))
        streak = longest = 0.0
        for previous, current in zip(rows, rows[1:]):
            streak = streak + current["time"] - previous["time"] if current["cpu_pct"] > BUSY_CPU_PCT else 0.0
            longest = max(longest, streak)
        if longest >= BUSY_CPU_SECONDS:
            findings.append(Finding("warn", "busy-cpu", f"{process} above {BUSY_CPU_PCT:.0f}% CPU for {longest:.0f} s"))
        summary[process] = {
            "pids": pids,
            "rss_mb": {"min": min(rss) / 1024, "median": statistics.median(rss) / 1024, "max": max(rss) / 1024},
            "cpu_pct": {"median": statistics.median(cpu), "p95": analyze.percentile(sorted(cpu), 0.95), "max": max(cpu)},
            "series": [(round(s["time"] - start, 1), s["rss_kb"], s["cpu_pct"]) for s in rows],
        }
    return findings, summary


def check_logs(log_dir: Path, ours: re.Pattern = LOG_OURS) -> list[Finding]:
    findings = []
    for log in sorted(log_dir.glob("*.log")) if log_dir.exists() else []:
        lines = [line for line in log.read_text(encoding="utf-8", errors="replace").splitlines()
                 if LOG_PROBLEM.search(line) and ours.search(line)]
        for line in dict.fromkeys(lines):
            severity = "fail" if LOG_FATAL.search(line) else "warn"
            findings.append(Finding(severity, f"log:{log.stem}", line.strip()[:400]))
    return findings


def judge(platform_dir: Path) -> dict:
    events_path = platform_dir / "events.jsonl"
    events = [json.loads(line) for line in events_path.read_text(encoding="utf-8").splitlines() if line] if events_path.exists() else []
    read_findings, read_stats = check_reads(events)
    read_findings += [Finding("fail", "driver-error", e["error"], e.get("segment"), e.get("clause"), e.get("step"))
                      for e in events if e.get("t") == "error"]
    sample_findings, resources = check_samples(read_samples(platform_dir / "samples.csv"))
    log_findings = check_logs(platform_dir / "logs")
    findings = read_findings + sample_findings + log_findings
    return {
        "reads": read_stats,
        "resources": resources,
        "findings": [asdict(f) for f in findings],
    }
