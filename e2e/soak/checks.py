"""Judges a soak run: every `read` event the driver logged against the check
its plan step carried, plus the resource samples and the logs.

Runs on the Mac after the run. Input is a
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
# A session log holds every app's lines; only ours count.
LOG_OURS = re.compile(r"taigi|ibus|fcitx", re.I)
# A tone digit after a letter / Hanji (combining marks allowed) reached the document.
# Warn after an interrupt: with no composition a Telex slot digit lands as text (keys/intent.rs).
TONE_DIGIT_AFTER_LETTER = re.compile(r"[^\W\d_][\u0300-\u036f]*\d")


@dataclass
class Finding:
    severity: str  # fail / warn
    kind: str
    detail: str
    segment: int | None = None
    clause: int | None = None
    step: int | None = None
    evidence: dict = field(default_factory=dict)


def fold_poj(text: str) -> str:
    """NFD with POJ's ⁿ as `nn` and o͘'s dot as a second `o`. In NFD a tone
    mark (class 230) sorts before U+0358 (class 232), so the dot is replaced
    on its own rather than as `o` + U+0358."""
    return unicodedata.normalize("NFD", text.replace("ⁿ", "nn").replace("ᴺ", "nn")).replace("\u0358", "o")


def letters_only(text: str) -> str:
    """Lowercase ASCII letters of a romanization: o͘ → oo, ⁿ → nn, marks,
    digits and separators dropped."""
    return "".join(c for c in fold_poj(text).lower() if "a" <= c <= "z")


# Combining mark → tone (engine/phonetics/src/tables.rs: TL and POJ share them,
# tone 9 is U+0306 in POJ and U+030B in TL).
MARK_TONES = {"\u0301": "2", "\u0300": "3", "\u0302": "5", "\u030c": "6", "\u0304": "7", "\u030d": "8",
              "\u0306": "9", "\u030b": "9"}


def written_tones(text: str, syllable_letters: list[str]) -> list[str] | None:
    """The tone written on each syllable of `text`, split by the source's
    syllable letters (no separator needed: Commit as Typed writes none). A
    tone mark follows its letter in NFD, so it belongs to that letter's
    syllable; an unmarked syllable reads "". None when the letters differ."""
    text = fold_poj(text)
    owner = [index for index, letters in enumerate(syllable_letters) for _ in letters]
    tones = [""] * len(syllable_letters)
    seen = 0
    for character in text.lower():
        if "a" <= character <= "z":
            seen += 1
        elif character in MARK_TONES and 0 < seen <= len(owner):
            tones[owner[seen - 1]] = MARK_TONES[character]
    return tones if seen == len(owner) else None


def roman_problem(committed: str, expected: str, toned: bool) -> str | None:
    """Why a romanization commit does not match its source, or None. Both are
    in the typed system; letters are compared as one string (the engine's word
    split need not be the source's). Tones only where a tone key was typed: an
    untyped tone (1, 4, neutral, keys.py) lets the engine pick any reading."""
    if letters_only(committed) != letters_only(expected):
        return f"letters {letters_only(committed)!r}, source {letters_only(expected)!r}"
    if not toned:
        return None
    syllables = keys.split_syllables(expected)
    written = written_tones(committed, [letters for letters, _, _ in syllables]) or []
    for (letters, tone, neutral), got in zip(syllables, written):
        if tone not in ("", "1", "4") and not neutral and got != tone:
            return f"{letters} typed with tone {tone}, written with tone {got or '1/4'}"
    return None


def is_doubled(text: str) -> bool:
    half = len(text) // 2
    return len(text) >= 2 and len(text) % 2 == 0 and text[:half] == text[half:]


def check_reads(events: list[dict]) -> tuple[list[Finding], dict]:
    reads = [e for e in events if e.get("t") == "read"]
    findings: list[Finding] = []
    stats = {"reads": len(reads), "passed": 0, "by_kind": {}}
    for event in reads:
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
        elif kind in ("clean", "roman") and not check.get("as_typed") and TONE_DIGIT_AFTER_LETTER.search(text):
            fail("tone-digit-leak", f"tone digit in committed {text!r}", "warn" if check.get("interrupted") else "fail")
        elif kind == "roman":
            if not text:
                fail("nothing-committed", "confirm wrote nothing")
            elif problem := roman_problem(text, check["expected"], check.get("toned", False)):
                fail("roman-mismatch", f"wrote {text!r}: {problem}")
        elif kind == "literal":
            # Commit as Typed writes the keys as typed (Telex tone letters
            # included) or their marked spelling; either way no letter is lost.
            if letters_only(text) not in (letters_only(check["typed"]), letters_only(check["expected"])):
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


def check_logs(log_dir: Path) -> list[Finding]:
    """A driver's logs/, by file name: every line of crash.log is a crash of
    an input-method process (fail), every line of errors.log an error it
    logged (warn); any other log is a capture of the session, of which only
    our processes' problem lines count."""
    findings = []
    for log in sorted(log_dir.glob("*.log")) if log_dir.exists() else []:
        lines = [line.strip() for line in log.read_text(encoding="utf-8", errors="replace").splitlines() if line.strip()]
        if log.name == "crash.log":
            findings += [Finding("fail", "crash", line[:400]) for line in dict.fromkeys(lines)]
        elif log.name == "errors.log":
            findings += [Finding("warn", "log:errors", line[:400]) for line in dict.fromkeys(lines)]
        else:
            for line in dict.fromkeys(line for line in lines if LOG_PROBLEM.search(line) and LOG_OURS.search(line)):
                findings.append(Finding("fail" if LOG_FATAL.search(line) else "warn", f"log:{log.stem}", line[:400]))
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
