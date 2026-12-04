#!/usr/bin/env python3
"""Run `swift test` with concise summary output by default.

Suppresses routine SwiftPM build chatter and per-test pass/skip lines while
preserving compiler/linker diagnostics, full failure output, mid-test crash
context, and the final test-suite summary line.
"""

from __future__ import annotations

import collections
import re
import subprocess
import sys
from typing import Iterable, TextIO

BUILD_PROGRESS_RE = re.compile(
    r"^(?:"
    r"Building for (?:debugging|production)\.\.\.$"
    r"|Planning build$"
    r"|\[(?:Constructing description|Planning deferred tasks|Using on-disk description)\]$"
    r"|Build complete! \([^)]+\)$"
    r"|\[(?:[A-Za-z][A-Za-z0-9 _-]*\s+)?\d+\s*/\s*\d+\](?:\s|$)"
    r"|(?:Fetching|Fetched|Computing version|Computed|Creating working copy|Working copy of|Updating|Updated)\b"
    r")"
)

TEST_SUITE_START_RE = re.compile(r"^Test Suite '(.+)' started at .+$")
TEST_SUITE_END_RE = re.compile(r"^Test Suite '(.+)' (passed|failed) at .+$")
EXECUTED_RE = re.compile(r"^\s+Executed \d+ tests?,.*seconds\.?$")

TEST_CASE_START_RE = re.compile(r"^Test Case '(.+)' started\.$")
TEST_CASE_END_RE = re.compile(
    r"^Test Case '(.+)' (passed|failed|skipped) \([^)]+\)\.$"
)
TEST_CASE_DIAG_RE = re.compile(r"(-\[[^\]]+\])")

SWIFT_TESTING_START_RE = re.compile(
    r"^(?:"
    r"Test run started\.$"
    r"|Testing Library Version:"
    r"|[◇✔✘]\s+(?:Suite|Test)\b"
    r")"
)
SWIFT_TESTING_ROUTINE_RE = re.compile(
    r"^(?:"
    r"(?:◇\s+)?Test run started\.$"
    r"|(?:↳\s+)?Testing Library Version:\s"
    r"|(?:↳\s+)?Target Platform:\s"
    r"|[◇✔]\s+(?:Suite\b|Test\s+(?!run\b))"
    r"|(?:Suite|Test)\s+(?!run\b).*\b(?:started\.|passed after\b|skipped\b)"
    r")"
)
SWIFT_TESTING_FAIL_START_RE = re.compile(
    r"^(?:✘\s+(?!Test run\b)|Test\s+(?!run\b).*\bfailed after\b)"
)
SWIFT_TESTING_SUMMARY_RE = re.compile(r"^(?:[✔✘]\s+Test run\b|Test run with\b)")
SWIFT_TESTING_ZERO_PASS_RE = re.compile(r"^(?:✔\s+)?Test run with 0 tests\b.*\bpassed\b")
ISSUE_LINE_RE = re.compile(r"^[^:]+:\d+:")


def _is_top_level_suite(name: str) -> bool:
    return name in ("All tests", "Selected tests") or name.endswith(".xctest")


class SwiftTestFilter:
    """Line-oriented filter over combined `swift test` stdout/stderr."""

    def __init__(self, out: TextIO = sys.stdout) -> None:
        self.out = out
        self.seen_test_output = False
        self.raw_build_lines: list[str] = []
        self.build_diagnostics: list[str] = []
        self.in_build_diag = False
        self.fallback_lines: collections.deque[str] = collections.deque(maxlen=200)

        self.active_cases: dict[str, list[str]] = {}
        self.last_started_case: str | None = None
        self.suite_had_case_failure = False
        self.suite_stray_lines: list[str] = []
        self.pending_suite: tuple[str, str, str] | None = None
        self.suite_summaries: list[tuple[str, str, str, str]] = []
        self.swift_testing_zero_summary: str | None = None
        self.emitted_swift_testing_summary = False
        self.in_swift_testing_failure = False
        self.emitted_failure = False

    def _emit(self, line: str) -> None:
        self.out.write(line + "\n")

    def _emit_and_flush(self, lines: Iterable[str]) -> None:
        wrote = False
        for line in lines:
            self._emit(line)
            wrote = True
        if wrote:
            self.out.flush()

    def _flush_build_diagnostics(self) -> None:
        while self.build_diagnostics and self.build_diagnostics[-1] == "":
            self.build_diagnostics.pop()
        if self.build_diagnostics:
            self._emit_and_flush(self.build_diagnostics)
        self.build_diagnostics.clear()
        self.raw_build_lines.clear()

    def _flush_pending_suite_if_orphaned(self) -> None:
        if self.pending_suite is None:
            return
        name, status, header_line = self.pending_suite
        self.pending_suite = None
        self.suite_summaries.append((name, status, header_line, ""))
        if (
            status == "failed"
            and not _is_top_level_suite(name)
            and not self.suite_had_case_failure
        ):
            self._emit_and_flush([*self.suite_stray_lines, header_line])
            self.emitted_failure = True
        if not _is_top_level_suite(name):
            self.suite_had_case_failure = False
            self.suite_stray_lines.clear()

    def _is_first_test_line(self, line: str) -> bool:
        return bool(
            TEST_SUITE_START_RE.match(line)
            or TEST_CASE_START_RE.match(line)
            or SWIFT_TESTING_START_RE.match(line)
        )

    def feed(self, raw_line: str) -> None:
        line = raw_line.rstrip("\r\n")
        self.fallback_lines.append(line)

        if not self.seen_test_output:
            if self._is_first_test_line(line):
                self.seen_test_output = True
                self._flush_build_diagnostics()
            else:
                self.raw_build_lines.append(line)
                if BUILD_PROGRESS_RE.match(line):
                    self.in_build_diag = False
                elif line == "":
                    if self.in_build_diag:
                        self.build_diagnostics.append(line)
                else:
                    self.in_build_diag = True
                    self.build_diagnostics.append(line)
                return

        if self.pending_suite is not None:
            if m := EXECUTED_RE.match(line):
                del m
                name, status, header_line = self.pending_suite
                self.pending_suite = None
                self.suite_summaries.append((name, status, header_line, line))
                if (
                    status == "failed"
                    and not _is_top_level_suite(name)
                    and not self.suite_had_case_failure
                ):
                    self._emit_and_flush([*self.suite_stray_lines, header_line, line])
                    self.emitted_failure = True
                if not _is_top_level_suite(name):
                    self.suite_had_case_failure = False
                    self.suite_stray_lines.clear()
                return
            self._flush_pending_suite_if_orphaned()

        if m := TEST_SUITE_START_RE.match(line):
            self.in_swift_testing_failure = False
            if not _is_top_level_suite(m.group(1)):
                self.suite_had_case_failure = False
                self.suite_stray_lines.clear()
            return

        if m := TEST_SUITE_END_RE.match(line):
            self.in_swift_testing_failure = False
            self.pending_suite = (m.group(1), m.group(2), line)
            return

        if m := TEST_CASE_START_RE.match(line):
            self.in_swift_testing_failure = False
            name = m.group(1)
            self.active_cases[name] = [line]
            self.last_started_case = name
            return

        if m := TEST_CASE_END_RE.match(line):
            self.in_swift_testing_failure = False
            name, status = m.group(1), m.group(2)
            buf = self.active_cases.pop(name, [])
            self.last_started_case = next(reversed(self.active_cases), None)
            if status == "failed":
                self._emit_and_flush([*buf, line])
                self.emitted_failure = True
                self.suite_had_case_failure = True
            return

        if SWIFT_TESTING_SUMMARY_RE.match(line):
            self.in_swift_testing_failure = False
            if SWIFT_TESTING_ZERO_PASS_RE.match(line):
                self.swift_testing_zero_summary = line
            else:
                self._emit_and_flush([line])
                self.emitted_swift_testing_summary = True
            return

        if SWIFT_TESTING_FAIL_START_RE.match(line):
            self.in_swift_testing_failure = True
            self._emit_and_flush([line])
            self.emitted_failure = True
            return

        if SWIFT_TESTING_ROUTINE_RE.match(line):
            self.in_swift_testing_failure = False
            return

        if self.active_cases:
            target = None
            if diag_match := TEST_CASE_DIAG_RE.search(line):
                candidate = diag_match.group(1)
                if candidate in self.active_cases:
                    target = candidate
            if target is None:
                target = self.last_started_case
            if target is not None and target in self.active_cases:
                self.active_cases[target].append(line)
                return

        if self.in_swift_testing_failure:
            if (
                line == ""
                or line.startswith((" ", "\t", "↳", "✘"))
                or ISSUE_LINE_RE.match(line)
            ):
                self._emit_and_flush([line])
                return
            self.in_swift_testing_failure = False

        self.suite_stray_lines.append(line)

    def finish(self, returncode: int) -> None:
        if not self.seen_test_output:
            if returncode != 0:
                self._emit_and_flush(self.raw_build_lines)
            else:
                self._flush_build_diagnostics()
            return

        self._flush_pending_suite_if_orphaned()

        if returncode != 0 and self.active_cases:
            for buf in self.active_cases.values():
                self._emit_and_flush(buf)
            self.active_cases.clear()
            self.emitted_failure = True

        top_summaries = [
            s for s in self.suite_summaries if s[0] in ("All tests", "Selected tests")
        ]
        if not top_summaries:
            top_summaries = [
                s for s in self.suite_summaries if s[0].endswith(".xctest")
            ]
        if not top_summaries and self.suite_summaries:
            top_summaries = [self.suite_summaries[-1]]

        for _, _, header_line, executed_line in top_summaries:
            self._emit(header_line)
            if executed_line:
                self._emit(executed_line)
        if top_summaries:
            self.out.flush()
        elif (
            not self.emitted_swift_testing_summary
            and self.swift_testing_zero_summary is not None
        ):
            self._emit_and_flush([self.swift_testing_zero_summary])

        if returncode != 0 and not self.emitted_failure:
            self._emit_and_flush(self.fallback_lines)


def run_swift_test(
    args: list[str],
    *,
    cmd: list[str] | None = None,
    out: TextIO | None = None,
) -> int:
    """Invoke `swift test` (or `cmd` in tests) through `SwiftTestFilter`."""
    stream = sys.stdout if out is None else out
    command = ["swift", "test", *args] if cmd is None else cmd
    filt = SwiftTestFilter(stream)

    with subprocess.Popen(
        command,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        encoding="utf-8",
        errors="replace",
    ) as proc:
        try:
            assert proc.stdout is not None
            for raw_line in proc.stdout:
                filt.feed(raw_line)
            proc.wait()
        except KeyboardInterrupt:
            proc.terminate()
            proc.wait()
            filt.finish(130)
            return 130

    code = 128 + (-proc.returncode) if proc.returncode < 0 else proc.returncode
    filt.finish(code)
    return code


def main(argv: list[str] | None = None) -> int:
    return run_swift_test(sys.argv[1:] if argv is None else argv)


if __name__ == "__main__":
    sys.exit(main())
