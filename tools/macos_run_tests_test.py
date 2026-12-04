#!/usr/bin/env python3
"""Unit tests for macos/scripts/run_tests.py (`SwiftTestFilter` and `run_swift_test`)."""

from __future__ import annotations

import importlib.util
import io
import signal
import sys
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parent.parent
SCRIPT_PATH = ROOT / "macos" / "scripts" / "run_tests.py"

_SPEC = importlib.util.spec_from_file_location("macos_run_tests", SCRIPT_PATH)
assert _SPEC is not None and _SPEC.loader is not None
run_tests = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(run_tests)


def _filter_lines(lines: list[str], *, returncode: int = 0) -> str:
    buf = io.StringIO()
    filt = run_tests.SwiftTestFilter(buf)
    for line in lines:
        filt.feed(line + "\n")
    filt.finish(returncode)
    return buf.getvalue()


class SwiftTestFilterTests(unittest.TestCase):
    def test_passing_multi_suite_run_prints_only_all_tests_summary(self) -> None:
        lines = [
            "Fetching https://github.com/apple/swift-protobuf.git from cache",
            "Fetched https://github.com/apple/swift-protobuf.git from cache (1.10s)",
            "Computing version for https://github.com/apple/swift-protobuf.git",
            "Computed https://github.com/apple/swift-protobuf.git at 1.39.0 (0.20s)",
            "Creating working copy for https://github.com/apple/swift-protobuf.git",
            "Working copy of https://github.com/apple/swift-protobuf.git resolved at 1.39.0",
            "Building for debugging...",
            "[Constructing description]",
            "[Planning deferred tasks]",
            "[Using on-disk description]",
            "[Provisioning 3\u2009/\u200911]",
            "[94\u2009/\u2009150]",
            "[150\u2009/\u2009150] TaigiInputMethodCoreTests-product",
            "Build complete! (0.43 sec)",
            "◇ Test run started.",
            "↳ Testing Library Version: 102",
            "✔ Test run with 0 tests in 0 suites passed after 0.005 seconds.",
            "Test Suite 'All tests' started at 2026-12-05 00:39:46.414.",
            "Test Suite 'TaigiInputMethodCoreTests.xctest' started at 2026-12-05 00:39:46.417.",
            "Test Suite 'AutoSpaceControllerTests' started at 2026-12-05 00:39:46.417.",
            "Test Case '-[TaigiInputMethodCoreTests.AutoSpaceControllerTests testOne]' started.",
            "Test Case '-[TaigiInputMethodCoreTests.AutoSpaceControllerTests testOne]' passed (0.012 seconds).",
            "Test Suite 'AutoSpaceControllerTests' passed at 2026-12-05 00:39:46.430.",
            "\t Executed 1 test, with 0 failures (0 unexpected) in 0.012 (0.013) seconds",
            "Test Suite 'ExpandableCandidatePanelCornerTests' started at 2026-12-05 00:39:46.431.",
            "Test Case '-[TaigiInputMethodCoreTests.ExpandableCandidatePanelCornerTests testCorner]' started.",
            "/abs/ExpandableCandidatePanelCornerTests.swift:25: warning: -[TaigiInputMethodCoreTests.ExpandableCandidatePanelCornerTests testCorner] : Conflicting constraints detected: <private>.",
            "",
            "Will attempt to recover by breaking <private>.",
            "Test Case '-[TaigiInputMethodCoreTests.ExpandableCandidatePanelCornerTests testCorner]' passed (0.045 seconds).",
            "Test Suite 'ExpandableCandidatePanelCornerTests' passed at 2026-12-05 00:39:46.476.",
            "\t Executed 1 test, with 0 failures (0 unexpected) in 0.045 (0.045) seconds",
            "Test Suite 'ManualScreenshotTests' started at 2026-12-05 00:39:46.477.",
            "Test Case '-[TaigiInputMethodCoreTests.ManualScreenshotTests testRender]' started.",
            "/abs/ManualScreenshotTests.swift:54: -[TaigiInputMethodCoreTests.ManualScreenshotTests testRender] : Test skipped - set TAIGI_MANUAL_SHOTS",
            "Test Case '-[TaigiInputMethodCoreTests.ManualScreenshotTests testRender]' skipped (0.001 seconds).",
            "Test Suite 'ManualScreenshotTests' passed at 2026-12-05 00:39:46.478.",
            "\t Executed 1 test, with 1 test skipped and 0 failures (0 unexpected) in 0.001 (0.001) seconds",
            "Test Suite 'TaigiInputMethodCoreTests.xctest' passed at 2026-12-05 00:39:46.480.",
            "\t Executed 3 tests, with 1 test skipped and 0 failures (0 unexpected) in 0.058 (0.063) seconds",
            "Test Suite 'All tests' passed at 2026-12-05 00:39:46.480.",
            "\t Executed 3 tests, with 1 test skipped and 0 failures (0 unexpected) in 0.058 (0.066) seconds",
        ]
        out = _filter_lines(lines, returncode=0)
        self.assertEqual(
            out,
            "Test Suite 'All tests' passed at 2026-12-05 00:39:46.480.\n"
            "\t Executed 3 tests, with 1 test skipped and 0 failures (0 unexpected) in 0.058 (0.066) seconds\n",
        )

    def test_filtered_passing_run_prints_selected_tests_summary(self) -> None:
        lines = [
            "Building for debugging...",
            "Build complete! (0.20 sec)",
            "Test Suite 'Selected tests' started at 2026-12-05 00:40:00.000.",
            "Test Suite 'TaigiInputMethodCoreTests.xctest' started at 2026-12-05 00:40:00.001.",
            "Test Suite 'AutoSpaceControllerTests' started at 2026-12-05 00:40:00.001.",
            "Test Case '-[TaigiInputMethodCoreTests.AutoSpaceControllerTests testOne]' started.",
            "Test Case '-[TaigiInputMethodCoreTests.AutoSpaceControllerTests testOne]' passed (0.005 seconds).",
            "Test Suite 'AutoSpaceControllerTests' passed at 2026-12-05 00:40:00.006.",
            "\t Executed 1 test, with 0 failures (0 unexpected) in 0.005 (0.005) seconds",
            "Test Suite 'TaigiInputMethodCoreTests.xctest' passed at 2026-12-05 00:40:00.007.",
            "\t Executed 1 test, with 0 failures (0 unexpected) in 0.005 (0.006) seconds",
            "Test Suite 'Selected tests' passed at 2026-12-05 00:40:00.007.",
            "\t Executed 1 test, with 0 failures (0 unexpected) in 0.005 (0.007) seconds",
        ]
        out = _filter_lines(lines, returncode=0)
        self.assertEqual(
            out,
            "Test Suite 'Selected tests' passed at 2026-12-05 00:40:00.007.\n"
            "\t Executed 1 test, with 0 failures (0 unexpected) in 0.005 (0.007) seconds\n",
        )

    def test_failing_case_among_passing_siblings_prints_only_failing_block_and_summary(
        self,
    ) -> None:
        lines = [
            "Test Suite 'All tests' started at 2026-12-05 00:40:00.000.",
            "Test Suite 'TaigiInputMethodCoreTests.xctest' started at 2026-12-05 00:40:00.001.",
            "Test Suite 'SuiteA' started at 2026-12-05 00:40:00.001.",
            "Test Case '-[TaigiInputMethodCoreTests.SuiteA testGood]' started.",
            "Test Case '-[TaigiInputMethodCoreTests.SuiteA testGood]' passed (0.001 seconds).",
            "Test Case '-[TaigiInputMethodCoreTests.SuiteA testBad]' started.",
            "/abs/SuiteA.swift:42: error: -[TaigiInputMethodCoreTests.SuiteA testBad] : XCTAssertEqual failed: (\"a\") is not equal to (\"b\")",
            "extra context line",
            "Test Case '-[TaigiInputMethodCoreTests.SuiteA testBad]' failed (0.003 seconds).",
            "Test Case '-[TaigiInputMethodCoreTests.SuiteA testAlsoGood]' started.",
            "Test Case '-[TaigiInputMethodCoreTests.SuiteA testAlsoGood]' passed (0.001 seconds).",
            "Test Suite 'SuiteA' failed at 2026-12-05 00:40:00.006.",
            "\t Executed 3 tests, with 1 failure (0 unexpected) in 0.005 (0.005) seconds",
            "Test Suite 'TaigiInputMethodCoreTests.xctest' failed at 2026-12-05 00:40:00.007.",
            "\t Executed 3 tests, with 1 failure (0 unexpected) in 0.005 (0.006) seconds",
            "Test Suite 'All tests' failed at 2026-12-05 00:40:00.007.",
            "\t Executed 3 tests, with 1 failure (0 unexpected) in 0.005 (0.007) seconds",
        ]
        out = _filter_lines(lines, returncode=1)
        self.assertIn("testBad]' started.", out)
        self.assertIn("XCTAssertEqual failed", out)
        self.assertIn("extra context line", out)
        self.assertIn("testBad]' failed (0.003 seconds).", out)
        self.assertIn("Test Suite 'All tests' failed at 2026-12-05 00:40:00.007.", out)
        self.assertNotIn("testGood", out)
        self.assertNotIn("testAlsoGood", out)
        self.assertNotIn("Test Suite 'SuiteA' failed", out)

    def test_multiple_failing_cases_across_multiple_suites(self) -> None:
        lines = [
            "Test Suite 'All tests' started at 2026-12-05 00:40:00.000.",
            "Test Suite 'SuiteA' started at 2026-12-05 00:40:00.001.",
            "Test Case '-[M.SuiteA testA]' started.",
            "failure A detail",
            "Test Case '-[M.SuiteA testA]' failed (0.001 seconds).",
            "Test Suite 'SuiteA' failed at 2026-12-05 00:40:00.002.",
            "\t Executed 1 test, with 1 failure (0 unexpected) in 0.001 (0.001) seconds",
            "Test Suite 'SuiteB' started at 2026-12-05 00:40:00.003.",
            "Test Case '-[M.SuiteB testB]' started.",
            "failure B detail",
            "Test Case '-[M.SuiteB testB]' failed (0.002 seconds).",
            "Test Suite 'SuiteB' failed at 2026-12-05 00:40:00.005.",
            "\t Executed 1 test, with 1 failure (0 unexpected) in 0.002 (0.002) seconds",
            "Test Suite 'All tests' failed at 2026-12-05 00:40:00.006.",
            "\t Executed 2 tests, with 2 failures (0 unexpected) in 0.003 (0.006) seconds",
        ]
        out = _filter_lines(lines, returncode=1)
        self.assertIn("failure A detail", out)
        self.assertIn("failure B detail", out)
        self.assertIn("Executed 2 tests, with 2 failures", out)

    def test_class_level_suite_failure_with_zero_case_failures(self) -> None:
        lines = [
            "Test Suite 'All tests' started at 2026-12-05 00:40:00.000.",
            "Test Suite 'SetupFailSuite' started at 2026-12-05 00:40:00.001.",
            "/abs/SetupFailSuite.swift:10: error: -[M.SetupFailSuite setUp] : failed in class setUp",
            "Test Suite 'SetupFailSuite' failed at 2026-12-05 00:40:00.002.",
            "\t Executed 0 tests, with 1 failure (0 unexpected) in 0.001 (0.001) seconds",
            "Test Suite 'All tests' failed at 2026-12-05 00:40:00.003.",
            "\t Executed 0 tests, with 1 failure (0 unexpected) in 0.001 (0.003) seconds",
        ]
        out = _filter_lines(lines, returncode=1)
        self.assertIn("failed in class setUp", out)
        self.assertIn("Test Suite 'SetupFailSuite' failed", out)
        self.assertIn("Test Suite 'All tests' failed", out)

    def test_mid_test_crash_flushes_active_case_buffer(self) -> None:
        lines = [
            "Test Suite 'All tests' started at 2026-12-05 00:40:00.000.",
            "Test Suite 'CrashSuite' started at 2026-12-05 00:40:00.001.",
            "Test Case '-[M.CrashSuite testPassed]' started.",
            "Test Case '-[M.CrashSuite testPassed]' passed (0.001 seconds).",
            "Test Case '-[M.CrashSuite testCrash]' started.",
            "Fatal error: unexpectedly found nil",
        ]
        out = _filter_lines(lines, returncode=134)
        self.assertIn("testCrash]' started.", out)
        self.assertIn("Fatal error: unexpectedly found nil", out)
        self.assertNotIn("testPassed", out)

    def test_build_failure_before_tests_run_dumps_full_compiler_error(self) -> None:
        lines = [
            "Building for debugging...",
            "[1 / 3] TaigiInputMethodCore",
            "/abs/Foo.swift:10:12: error: cannot find 'missingSymbol' in scope",
            "    return missingSymbol",
            "           ^~~~~~~~~~~~~",
        ]
        out = _filter_lines(lines, returncode=1)
        self.assertEqual(out, "\n".join(lines) + "\n")

    def test_build_warning_preserved_when_tests_pass(self) -> None:
        lines = [
            "Building for debugging...",
            "/abs/Foo.swift:10:9: warning: variable 'x' was never used",
            "    let x = 1",
            "        ^",
            "[2 / 2] TaigiInputMethodCoreTests",
            "Build complete! (0.80 sec)",
            "Test Suite 'All tests' started at 2026-12-05 00:40:00.000.",
            "Test Case '-[M.Suite testOk]' started.",
            "Test Case '-[M.Suite testOk]' passed (0.001 seconds).",
            "Test Suite 'All tests' passed at 2026-12-05 00:40:00.002.",
            "\t Executed 1 test, with 0 failures (0 unexpected) in 0.001 (0.002) seconds",
        ]
        out = _filter_lines(lines, returncode=0)
        self.assertIn("warning: variable 'x' was never used", out)
        self.assertIn("let x = 1", out)
        self.assertIn("Test Suite 'All tests' passed", out)
        self.assertNotIn("Building for debugging", out)
        self.assertNotIn("Build complete!", out)
        self.assertNotIn("testOk", out)

    def test_list_tests_preserves_listed_names(self) -> None:
        lines = [
            "warning: '--list-tests' option is deprecated; use 'swift test list' instead",
            "Building for debugging...",
            "[Using on-disk description]",
            "[1\u2009/\u20095]",
            "Build complete! (0.50 sec)",
            "TaigiInputMethodCoreTests.SuiteA/testOne",
            "TaigiInputMethodCoreTests.SuiteA/testTwo",
        ]
        out = _filter_lines(lines, returncode=0)
        self.assertIn("TaigiInputMethodCoreTests.SuiteA/testOne", out)
        self.assertIn("TaigiInputMethodCoreTests.SuiteA/testTwo", out)
        self.assertNotIn("Building for debugging", out)
        self.assertNotIn("Build complete!", out)

    def test_nonzero_exit_with_unrecognized_output_after_test_start_uses_safety_net(
        self,
    ) -> None:
        lines = [
            "Test Suite 'All tests' started at 2026-12-05 00:40:00.000.",
            "unexpected runtime failure outside any test case",
        ]
        out = _filter_lines(lines, returncode=1)
        self.assertIn("unexpected runtime failure outside any test case", out)

    def test_swift_testing_pass_and_fail(self) -> None:
        passing = [
            "◇ Test run started.",
            "↳ Testing Library Version: 102",
            "◇ Suite MyTests started.",
            "◇ Test works() started.",
            "✔ Test works() passed after 0.001 seconds.",
            "✔ Suite MyTests passed after 0.002 seconds.",
            "✔ Test run with 1 test passed after 0.003 seconds.",
        ]
        pass_out = _filter_lines(passing, returncode=0)
        self.assertEqual(
            pass_out,
            "✔ Test run with 1 test passed after 0.003 seconds.\n",
        )

        zero_only = [
            "◇ Test run started.",
            "✔ Test run with 0 tests in 0 suites passed after 0.001 seconds.",
        ]
        self.assertEqual(
            _filter_lines(zero_only, returncode=0),
            "✔ Test run with 0 tests in 0 suites passed after 0.001 seconds.\n",
        )

        failing = [
            "◇ Test run started.",
            "↳ Testing Library Version: 102",
            "◇ Test good() started.",
            "✔ Test good() passed after 0.001 seconds.",
            "✘ Test bad() recorded an issue at Foo.swift:12:5: Expectation failed: 1 == 2",
            "  ↳ actual: 1, expected: 2",
            "✘ Test bad() failed after 0.002 seconds with 1 issue.",
            "✘ Test run with 2 tests failed after 0.004 seconds with 1 issue.",
        ]
        fail_out = _filter_lines(failing, returncode=1)
        self.assertIn("✘ Test bad() recorded an issue", fail_out)
        self.assertIn("actual: 1, expected: 2", fail_out)
        self.assertIn("✘ Test bad() failed after", fail_out)
        self.assertIn("✘ Test run with 2 tests failed", fail_out)
        self.assertNotIn("Test good()", fail_out)

    def test_overlapping_parallel_test_cases_attribute_diagnostics_by_name(self) -> None:
        lines = [
            "Test Suite 'All tests' started at 2026-12-05 00:40:00.000.",
            "Test Case '-[M.ParallelSuite testPass]' started.",
            "Test Case '-[M.ParallelSuite testFail]' started.",
            "/abs/P.swift:10: warning: -[M.ParallelSuite testPass] : benign warning",
            "/abs/P.swift:20: error: -[M.ParallelSuite testFail] : XCTFail boom",
            "Test Case '-[M.ParallelSuite testPass]' passed (0.010 seconds).",
            "Test Case '-[M.ParallelSuite testFail]' failed (0.020 seconds).",
            "Test Suite 'All tests' failed at 2026-12-05 00:40:00.030.",
            "\t Executed 2 tests, with 1 failure (0 unexpected) in 0.020 (0.030) seconds",
        ]
        out = _filter_lines(lines, returncode=1)
        self.assertIn("XCTFail boom", out)
        self.assertIn("testFail]' failed", out)
        self.assertNotIn("benign warning", out)
        self.assertNotIn("testPass", out)


class RunSwiftTestSubprocessTests(unittest.TestCase):
    def _run_py(self, script: str) -> tuple[int, str]:
        out = io.StringIO()
        code = run_tests.run_swift_test(
            [],
            cmd=[sys.executable, "-c", script],
            out=out,
        )
        return code, out.getvalue()

    def test_subprocess_exit_zero_and_nonzero_and_invalid_utf8(self) -> None:
        ok_script = (
            "import sys\n"
            "sys.stdout.buffer.write(b'Building for debugging...\\n')\n"
            "sys.stdout.buffer.write(b'Test Suite \\'All tests\\' started at 2026-12-05 00:00:00.000.\\n')\n"
            "sys.stdout.buffer.write(b'Test Case \\'-[S t]\\' started.\\n')\n"
            "sys.stdout.buffer.write(b'noise \\xff\\xfe bytes\\n')\n"
            "sys.stdout.buffer.write(b'Test Case \\'-[S t]\\' passed (0.001 seconds).\\n')\n"
            "sys.stdout.buffer.write(b'Test Suite \\'All tests\\' passed at 2026-12-05 00:00:00.001.\\n')\n"
            "sys.stdout.buffer.write(b'\\t Executed 1 test, with 0 failures (0 unexpected) in 0.001 (0.001) seconds\\n')\n"
        )
        code, out = self._run_py(ok_script)
        self.assertEqual(code, 0)
        self.assertIn("Test Suite 'All tests' passed", out)
        self.assertNotIn("noise", out)

        fail_script = (
            "import sys\n"
            "print(\"Test Suite 'All tests' started at 2026-12-05 00:00:00.000.\")\n"
            "print(\"Test Case '-[S t]' started.\")\n"
            "print('XCTAssertTrue failed')\n"
            "print(\"Test Case '-[S t]' failed (0.001 seconds).\")\n"
            "print(\"Test Suite 'All tests' failed at 2026-12-05 00:00:00.001.\")\n"
            "print(\"\\t Executed 1 test, with 1 failure (0 unexpected) in 0.001 (0.001) seconds\")\n"
            "sys.exit(1)\n"
        )
        code, out = self._run_py(fail_script)
        self.assertEqual(code, 1)
        self.assertIn("XCTAssertTrue failed", out)

    def test_subprocess_signal_termination_maps_to_128_plus_sig(self) -> None:
        sig_script = (
            "import os, signal, sys\n"
            "print(\"Test Suite 'All tests' started at 2026-12-05 00:00:00.000.\", flush=True)\n"
            "print(\"Test Case '-[S t]' started.\", flush=True)\n"
            "print('Fatal error before abort', flush=True)\n"
            "os.kill(os.getpid(), signal.SIGABRT)\n"
        )
        code, out = self._run_py(sig_script)
        self.assertEqual(code, 128 + signal.SIGABRT)
        self.assertIn("Fatal error before abort", out)

    def test_keyboard_interrupt_flushes_active_test_case_before_returning_130(
        self,
    ) -> None:
        class InterruptedLines:
            def __iter__(self):
                yield "Test Suite 'All tests' started at 2026-12-05 00:00:00.000.\n"
                yield "Test Case '-[M.S testHung]' started.\n"
                yield "still running before Ctrl-C\n"
                raise KeyboardInterrupt

        fake_proc = mock.MagicMock()
        fake_proc.stdout = InterruptedLines()
        fake_proc.__enter__.return_value = fake_proc
        fake_proc.__exit__.return_value = False

        out = io.StringIO()
        with mock.patch.object(run_tests.subprocess, "Popen", return_value=fake_proc):
            code = run_tests.run_swift_test([], out=out)

        self.assertEqual(code, 130)
        fake_proc.terminate.assert_called_once_with()
        fake_proc.wait.assert_called_once_with()
        self.assertIn("testHung]' started.", out.getvalue())
        self.assertIn("still running before Ctrl-C", out.getvalue())


if __name__ == "__main__":
    unittest.main()
