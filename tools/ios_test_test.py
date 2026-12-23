#!/usr/bin/env python3
"""Unit tests for tools/ios-test.sh, driven with fake xcodebuild and xcrun on PATH."""

from __future__ import annotations

import json
import os
import stat
import subprocess
import tempfile
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "tools/ios-test.sh"


def _make_action_log(
    pids: list[int],
    *,
    launch_section_count: int | None = None,
    crash_messages: list[str] | None = None,
    worker_titles: list[str] | None = None,
) -> dict[str, object]:
    """Build a minimal xcresult action-log JSON matching Xcode's real schema.

    Every ActivityLogMessage mirrors `title` into `shortTitle`, guarding
    against raw-text regex double-counting regressions.
    """
    section_count = len(pids) if launch_section_count is None else launch_section_count
    subsections = []
    for idx in range(section_count):
        msgs = [
            {
                "type": "notice",
                "title": "Successfully launched TaigiKeyboardTests",
                "shortTitle": "Successfully launched TaigiKeyboardTests",
                "annotations": [],
            }
        ]
        if idx < len(pids):
            text = f"Process with pid {pids[idx]} launched"
            msgs.append(
                {
                    "type": "notice",
                    "title": text,
                    "shortTitle": text,
                    "annotations": [],
                }
            )
        subsections.append(
            {
                "domainType": "com.apple.dt.IDE.LogSection",
                "title": "Launch TaigiKeyboardTests",
                "duration": 1.0,
                "result": "succeeded",
                "messages": [],
                "attachments": [],
                "subsections": [
                    {
                        "domainType": "com.apple.dt.IDE.LogSection",
                        "title": "Launching TaigiKeyboardTests",
                        "duration": 1.0,
                        "result": "succeeded",
                        "messages": msgs,
                        "attachments": [],
                        "subsections": [],
                    }
                ],
            }
        )
    test_messages = [
        {
            "type": "test failure",
            "title": msg,
            "shortTitle": msg,
            "annotations": [],
        }
        for msg in (crash_messages or [])
    ]
    root_subsections: list[dict[str, object]] = [
        {
            "domainType": "Xcode.IDEActivityLogDomainType.LaunchLog",
            "title": "Launch actions",
            "duration": 1.0,
            "result": "succeeded",
            "messages": [],
            "attachments": [],
            "subsections": subsections,
        }
    ]
    if worker_titles is not None:
        root_subsections.append(
            {
                "domainType": "com.apple.dt.unit.cocoaUnitTest",
                "title": "Test target TaigiKeyboardTests",
                "duration": 1.0,
                "result": "succeeded",
                "messages": [],
                "attachments": [],
                "subsections": [
                    {
                        "domainType": "com.apple.dt.IDE.UnitTestLogSection.Worker",
                        "title": wt,
                        "duration": 1.0,
                        "result": "succeeded",
                        "testDetails": {
                            "runnableUTI": "com.apple.application-bundle",
                            "wasSkipped": False,
                        },
                        "messages": [],
                        "attachments": [],
                        "subsections": [],
                    }
                    for wt in worker_titles
                ],
            }
        )
    return {
        "domainType": "com.apple.dt.unit.cocoaUnitTest",
        "title": "Test TaigiKeyboardTests",
        "duration": 2.0,
        "result": "succeeded",
        "messages": test_messages,
        "attachments": [],
        "subsections": root_subsections,
    }


def _make_ips(
    proc_name: str = "TaigiKeyboard",
    pid: int = 12668,
    *,
    capture_time: str | None = None,
) -> str:
    if capture_time is None:
        capture_time = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%S.%f %z")
    header = {
        "app_name": proc_name,
        "timestamp": capture_time,
        "bundleID": f"com.siansiansu.{proc_name}",
        "bug_type": "309",
    }
    payload = {
        "procName": proc_name,
        "pid": pid,
        "captureTime": capture_time,
        "exception": {"type": "EXC_CRASH", "signal": "SIGABRT"},
        "termination": {
            "code": 6,
            "namespace": "SIGNAL",
            "indicator": "Abort trap: 6",
        },
        "faultingThread": 0,
        "threads": [
            {
                "triggered": True,
                "queue": "com.apple.main-thread",
                "frames": [
                    {
                        "imageIndex": 0,
                        "symbol": "swift::swift_abortRetainUnowned(void const*)",
                    },
                    {
                        "imageIndex": 1,
                        "symbol": "closure #1 in KeyboardViewController.viewWillSetupKeyboardView()",
                        "sourceFile": "KeyboardViewController.swift",
                    },
                    {
                        "imageIndex": 2,
                        "symbol": "Keyboard.RootView.body.getter",
                        "sourceFile": "Keyboard+RootView.swift",
                        "sourceLine": 30,
                    },
                ],
            }
        ],
        "usedImages": [
            {"name": "libswiftCore.dylib", "path": "/usr/lib/swift/libswiftCore.dylib"},
            {"name": f"{proc_name}.debug.dylib", "path": f"/app/{proc_name}.debug.dylib"},
            {"name": "KeyboardKit", "path": "/frameworks/KeyboardKit"},
        ],
    }
    return json.dumps(header) + "\n" + json.dumps(payload, indent=2) + "\n"


class IosTestWrapperTests(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.bin = self.tmp / "bin"
        self.bin.mkdir()
        self.reports = self.tmp / "reports"
        self.reports.mkdir()
        self.args_file = self.tmp / "xcodebuild-args.json"
        self.action_log_file = self.tmp / "action-log.json"

    def _write_exec(self, name: str, body: str) -> None:
        path = self.bin / name
        path.write_text(body, encoding="utf-8")
        path.chmod(path.stat().st_mode | stat.S_IEXEC)

    def _install_fakes(
        self,
        *,
        xcodebuild_rc: int = 0,
        create_bundle: bool = True,
        new_ips: dict[str, str] | None = None,
        action_log: dict[str, object] | None = None,
        xcrun_rc: int = 0,
        xcrun_stderr: str = "",
        xcrun_raw_stdout: str | None = None,
    ) -> None:
        new_ips_dir = self.tmp / "new-ips"
        if new_ips:
            new_ips_dir.mkdir(exist_ok=True)
            for fname, content in new_ips.items():
                (new_ips_dir / fname).write_text(content, encoding="utf-8")

        self._write_exec(
            "xcodebuild",
            f"""#!/usr/bin/env python3
import json, os, shutil, sys
args = sys.argv[1:]
with open({str(self.args_file)!r}, "w", encoding="utf-8") as fh:
    json.dump(args, fh)
bundle = None
for i, a in enumerate(args):
    if a == "-resultBundlePath" and i + 1 < len(args):
        bundle = args[i + 1]
if {create_bundle!r} and bundle:
    os.makedirs(bundle, exist_ok=True)
if os.path.isdir({str(new_ips_dir)!r}):
    for name in os.listdir({str(new_ips_dir)!r}):
        shutil.copy2(os.path.join({str(new_ips_dir)!r}, name), os.path.join({str(self.reports)!r}, name))
sys.exit({xcodebuild_rc!r})
""",
        )

        if action_log is not None:
            self.action_log_file.write_text(json.dumps(action_log), encoding="utf-8")
        elif not self.action_log_file.exists():
            self.action_log_file.write_text(
                json.dumps(_make_action_log([20017])), encoding="utf-8"
            )

        self._write_exec(
            "xcrun",
            f"""#!/usr/bin/env python3
import sys
if {xcrun_rc!r} != 0:
    sys.stderr.write({xcrun_stderr!r})
    sys.exit({xcrun_rc!r})
raw = {xcrun_raw_stdout!r}
if raw is not None:
    sys.stdout.write(raw)
else:
    with open({str(self.action_log_file)!r}, "r", encoding="utf-8") as fh:
        sys.stdout.write(fh.read())
""",
        )

    def _run_wrapper(
        self, *args: str, extra_env: dict[str, str] | None = None
    ) -> subprocess.CompletedProcess[str]:
        env = dict(os.environ)
        for key in (
            "IOS_SIMULATOR",
            "IOS_DIAGNOSTIC_REPORTS_DIR",
            "IOS_TEST_IPS_SETTLE_SECONDS",
            "IOS_TEST_KEEP_RESULT_BUNDLE",
        ):
            env.pop(key, None)
        env.update(
            {
                "PATH": f"{self.bin}{os.pathsep}{os.environ.get('PATH', '')}",
                "IOS_DIAGNOSTIC_REPORTS_DIR": str(self.reports),
                "IOS_TEST_IPS_SETTLE_SECONDS": "0",
                "TMPDIR": str(self.tmp),
            }
        )
        if extra_env:
            env.update(extra_env)
        return subprocess.run(
            ["bash", str(SCRIPT), *args],
            env=env,
            capture_output=True,
            text=True,
            check=False,
        )

    def _recorded_args(self) -> list[str]:
        return json.loads(self.args_file.read_text(encoding="utf-8"))

    def test_clean_pass_verifies_defaults_no_double_count_and_cleans_bundle(self) -> None:
        self._install_fakes(action_log=_make_action_log([20017]))
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 0, res.stderr)
        self.assertIn(
            "ios-test: OK — 1 test-host launch (pid 20017), 0 new crash reports",
            res.stdout,
        )
        args = self._recorded_args()
        self.assertEqual(
            args[:8],
            [
                "-project",
                str(ROOT / "ios/TaigiKeyboard.xcodeproj"),
                "-scheme",
                "TaigiKeyboardTests",
                "-destination",
                "platform=iOS Simulator,name=iPhone 17",
                "-parallel-testing-enabled",
                "NO",
            ],
        )
        self.assertEqual(args[8], "-resultBundlePath")
        bundle_path = Path(args[9])
        self.assertEqual(args[-1], "test")
        self.assertFalse(bundle_path.exists(), "auto-created .xcresult should be cleaned up")

    def test_silent_respawn_fails_and_reports_both_pids(self) -> None:
        self._install_fakes(action_log=_make_action_log([61589, 63563]))
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 1)
        self.assertIn("61589", res.stderr)
        self.assertIn("63563", res.stderr)
        self.assertIn("respawned", res.stderr)

    def test_multiple_launch_sections_with_single_pid_fails(self) -> None:
        self._install_fakes(
            action_log=_make_action_log([20017], launch_section_count=2)
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 1)
        self.assertIn("launched 2 times in Launch actions", res.stderr)

    def test_new_host_ips_fails_and_dumps_faulting_frames(self) -> None:
        self._install_fakes(
            action_log=_make_action_log([12668]),
            new_ips={"TaigiKeyboard-2026-12-22-195850.ips": _make_ips()},
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 1)
        for token in (
            "TaigiKeyboard-2026-12-22-195850.ips",
            "EXC_CRASH",
            "SIGABRT",
            "Abort trap: 6",
            "swift::swift_abortRetainUnowned",
            "KeyboardViewController.swift",
            "Keyboard+RootView.swift:30",
        ):
            self.assertIn(token, res.stderr)

    def test_new_extension_ips_fails_and_dumps_frames(self) -> None:
        self._install_fakes(
            action_log=_make_action_log([22222]),
            new_ips={
                "TaigiKeyboardExtension-2026-12-22-195850.ips": _make_ips(
                    proc_name="TaigiKeyboardExtension", pid=22223
                )
            },
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 1)
        self.assertIn("TaigiKeyboardExtension-2026-12-22-195850.ips", res.stderr)
        self.assertIn("TaigiKeyboardExtension", res.stderr)
        self.assertIn("swift::swift_abortRetainUnowned", res.stderr)

    def test_preexisting_and_unrelated_ips_are_ignored(self) -> None:
        (self.reports / "TaigiKeyboard-2026-12-22-122457.ips").write_text(
            _make_ips(), encoding="utf-8"
        )
        self._install_fakes(
            action_log=_make_action_log([20017]),
            new_ips={"OtherApp-2026-12-22-210000.ips": _make_ips("OtherApp", 999)},
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 0, res.stderr)
        self.assertIn("0 new crash reports", res.stdout)

    def test_malformed_new_ips_still_fails_with_raw_preview(self) -> None:
        self._install_fakes(
            action_log=_make_action_log([20017]),
            new_ips={"TaigiKeyboard-broken.ips": "not-json header\nraw crash text\n"},
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 1)
        self.assertIn("TaigiKeyboard-broken.ips", res.stderr)
        self.assertIn("unparseable .ips", res.stderr)
        self.assertIn("raw crash text", res.stderr)

    def test_xcodebuild_failure_with_new_ips_preserves_exit_code_and_dumps_trace(self) -> None:
        self._install_fakes(
            xcodebuild_rc=65,
            action_log=_make_action_log([12668]),
            new_ips={"TaigiKeyboard-2026-12-22-195850.ips": _make_ips()},
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 65)
        self.assertIn("xcodebuild exited 65", res.stderr)
        self.assertIn("swift::swift_abortRetainUnowned", res.stderr)

    def test_xcodebuild_failure_without_bundle_preserves_exit_code_without_spurious_error(
        self,
    ) -> None:
        self._install_fakes(xcodebuild_rc=65, create_bundle=False)
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 65)
        self.assertIn("xcodebuild exited 65", res.stderr)
        self.assertNotIn("result bundle missing", res.stderr)

    def test_missing_bundle_xcrun_failure_and_zero_launches_fail_closed(self) -> None:
        with self.subTest(case="missing bundle on exit 0"):
            self._install_fakes(xcodebuild_rc=0, create_bundle=False)
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 1)
            self.assertIn("result bundle missing", res.stderr)

        with self.subTest(case="xcrun error on exit 0"):
            self._install_fakes(
                xcodebuild_rc=0,
                create_bundle=True,
                xcrun_rc=1,
                xcrun_stderr="boom xcresulttool\n",
            )
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 1)
            self.assertIn("xcrun xcresulttool failed", res.stderr)
            self.assertIn("boom xcresulttool", res.stderr)

        with self.subTest(case="zero pid launches on exit 0"):
            self._install_fakes(
                xcodebuild_rc=0,
                create_bundle=True,
                action_log=_make_action_log([], launch_section_count=0),
            )
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 1)
            self.assertIn("no test-host launch recorded", res.stderr)

    def test_xcode26_launch_log_without_pid_notice_passes(self) -> None:
        with self.subTest(case="single worker with pid"):
            self._install_fakes(
                action_log=_make_action_log(
                    [],
                    launch_section_count=1,
                    worker_titles=["TaigiKeyboard (10690)"],
                )
            )
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn(
                "ios-test: OK — 1 test-host launch (pid 10690), 0 new crash reports",
                res.stdout,
            )

        with self.subTest(case="worker with pid plus pid-less worker"):
            self._install_fakes(
                action_log=_make_action_log(
                    [],
                    launch_section_count=1,
                    worker_titles=["TaigiKeyboard (10690)", "TaigiKeyboard"],
                )
            )
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn("(pid 10690)", res.stdout)

        with self.subTest(case="launch section without worker pid"):
            self._install_fakes(
                action_log=_make_action_log([], launch_section_count=1)
            )
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn(
                "ios-test: OK — 1 test-host launch, 0 new crash reports",
                res.stdout,
            )

    def test_xcode26_respawn_without_pid_notice_fails(self) -> None:
        with self.subTest(case="two launch sections without pid notices"):
            self._install_fakes(
                action_log=_make_action_log(
                    [],
                    launch_section_count=2,
                    worker_titles=["TaigiKeyboard (10690)"],
                )
            )
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 1)
            self.assertIn("launched 2 times in Launch actions", res.stderr)

        with self.subTest(case="two distinct worker pids"):
            self._install_fakes(
                action_log=_make_action_log(
                    [],
                    launch_section_count=1,
                    worker_titles=["TaigiKeyboard (10690)", "TaigiKeyboard (10999)"],
                )
            )
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 1)
            self.assertIn("respawned", res.stderr)
            self.assertIn("10690", res.stderr)
            self.assertIn("10999", res.stderr)

        with self.subTest(case="launch pid differs from worker pid"):
            self._install_fakes(
                action_log=_make_action_log(
                    [10690],
                    launch_section_count=1,
                    worker_titles=["TaigiKeyboard (10999)"],
                )
            )
            res = self._run_wrapper()
            self.assertEqual(res.returncode, 1)
            self.assertIn("respawned", res.stderr)
            self.assertIn("10690", res.stderr)
            self.assertIn("10999", res.stderr)

    def test_action_log_crash_failure_message_fails(self) -> None:
        crash_title = "Crash: TaigiKeyboard at +[XCTFailableInvocation invokeStandardConventionInvocation:completion:]"
        self._install_fakes(
            action_log=_make_action_log([12668], crash_messages=[crash_title])
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 1)
        self.assertIn(crash_title, res.stderr)

    def test_cli_overrides_and_validation(self) -> None:
        self._install_fakes(action_log=_make_action_log([20017]))

        with self.subTest(case="IOS_SIMULATOR env"):
            res = self._run_wrapper(extra_env={"IOS_SIMULATOR": "iPhone 17 Pro"})
            self.assertEqual(res.returncode, 0, res.stderr)
            self.assertIn("platform=iOS Simulator,name=iPhone 17 Pro", self._recorded_args())

        with self.subTest(case="explicit destination, only-testing, resultBundlePath kept"):
            explicit_bundle = self.tmp / "explicit.xcresult"
            res = self._run_wrapper(
                "-destination",
                "platform=iOS Simulator,id=ABC-123",
                "-only-testing:TaigiKeyboardTests/FooTests",
                "-resultBundlePath",
                str(explicit_bundle),
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            args = self._recorded_args()
            self.assertEqual(args.count("-destination"), 1)
            self.assertIn("platform=iOS Simulator,id=ABC-123", args)
            self.assertIn("-only-testing:TaigiKeyboardTests/FooTests", args)
            self.assertEqual(args.count("-resultBundlePath"), 1)
            self.assertTrue(explicit_bundle.exists(), "explicit result bundle must be kept")

        with self.subTest(case="test-without-building does not append test"):
            res = self._run_wrapper("test-without-building")
            self.assertEqual(res.returncode, 0, res.stderr)
            args = self._recorded_args()
            self.assertIn("test-without-building", args)
            self.assertNotIn("test", args)

        with self.subTest(case="-scheme test still appends test"):
            res = self._run_wrapper("-scheme", "test")
            self.assertEqual(res.returncode, 0, res.stderr)
            args = self._recorded_args()
            self.assertEqual(args.count("-scheme"), 1)
            self.assertEqual(args[-1], "test")

        with self.subTest(case="-parallel-testing-enabled YES rejected"):
            res = self._run_wrapper("-parallel-testing-enabled", "YES")
            self.assertEqual(res.returncode, 2)
            self.assertIn("must be NO", res.stderr)

        with self.subTest(case="-parallel-testing-enabled NO accepted without duplication"):
            res = self._run_wrapper("-parallel-testing-enabled", "no")
            self.assertEqual(res.returncode, 0, res.stderr)
            args = self._recorded_args()
            self.assertEqual(args.count("-parallel-testing-enabled"), 1)

        with self.subTest(case="--help exits 0"):
            res = self._run_wrapper("--help")
            self.assertEqual(res.returncode, 0)
            self.assertIn("Usage: tools/ios-test.sh", res.stdout)

        with self.subTest(case="-retry-tests-on-failure takes no value"):
            res = self._run_wrapper(
                "-retry-tests-on-failure",
                "-destination",
                "platform=iOS Simulator,id=XYZ",
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            args = self._recorded_args()
            self.assertEqual(args.count("-destination"), 1)
            self.assertIn("platform=iOS Simulator,id=XYZ", args)

            res = self._run_wrapper(
                "-retry-tests-on-failure",
                "-parallel-testing-enabled",
                "YES",
            )
            self.assertEqual(res.returncode, 2)
            self.assertIn("must be NO", res.stderr)

    def test_delayed_ips_is_caught_within_settle_window(self) -> None:
        self._install_fakes(action_log=_make_action_log([20017]))
        delayed_src = self.tmp / "delayed-source.ips"
        delayed_src.write_text(_make_ips(pid=20017), encoding="utf-8")
        delayed_path = self.reports / "TaigiKeyboard-delayed.ips"
        writer_code = (
            "import shutil, time\n"
            "time.sleep(0.3)\n"
            f"shutil.copy2({str(delayed_src)!r}, {str(delayed_path)!r})\n"
        )
        self._write_exec(
            "xcodebuild",
            f"""#!/usr/bin/env python3
import json, os, subprocess, sys
args = sys.argv[1:]
with open({str(self.args_file)!r}, "w", encoding="utf-8") as fh:
    json.dump(args, fh)
for i, a in enumerate(args):
    if a == "-resultBundlePath" and i + 1 < len(args):
        os.makedirs(args[i + 1], exist_ok=True)
subprocess.Popen(
    [sys.executable, "-c", {writer_code!r}],
    stdin=subprocess.DEVNULL,
    stdout=subprocess.DEVNULL,
    stderr=subprocess.DEVNULL,
    start_new_session=True,
)
sys.exit(0)
""",
        )
        res = self._run_wrapper(extra_env={"IOS_TEST_IPS_SETTLE_SECONDS": "2"})
        self.assertEqual(res.returncode, 1, res.stderr)
        self.assertIn("TaigiKeyboard-delayed.ips", res.stderr)
        self.assertIn("swift::swift_abortRetainUnowned", res.stderr)

    def test_prerun_capture_time_ips_is_ignored_while_fresh_fails(self) -> None:
        stale_ts = (datetime.now(timezone.utc) - timedelta(seconds=60)).strftime(
            "%Y-%m-%d %H:%M:%S.%f %z"
        )
        self._install_fakes(
            action_log=_make_action_log([20017]),
            new_ips={
                "TaigiKeyboard-stale.ips": _make_ips(pid=11111, capture_time=stale_ts)
            },
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 0, res.stderr)
        self.assertIn("0 new crash reports", res.stdout)

        self._install_fakes(
            action_log=_make_action_log([20017]),
            new_ips={"TaigiKeyboard-fresh.ips": _make_ips(pid=20017)},
        )
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 1)
        self.assertIn("TaigiKeyboard-fresh.ips", res.stderr)

    def test_auto_result_bundle_preserved_on_failure_and_deleted_when_opted_out(
        self,
    ) -> None:
        self._install_fakes(action_log=_make_action_log([61589, 63563]))
        res = self._run_wrapper()
        self.assertEqual(res.returncode, 1)
        args = self._recorded_args()
        bundle_path = Path(args[args.index("-resultBundlePath") + 1])
        self.assertTrue(bundle_path.exists(), "failed run must preserve auto-created bundle")
        self.assertIn("result bundle preserved at", res.stderr)

        res = self._run_wrapper(extra_env={"IOS_TEST_KEEP_RESULT_BUNDLE": "0"})
        self.assertEqual(res.returncode, 1)
        args = self._recorded_args()
        bundle_path = Path(args[args.index("-resultBundlePath") + 1])
        self.assertFalse(
            bundle_path.exists(),
            "IOS_TEST_KEEP_RESULT_BUNDLE=0 must delete auto-created bundle even on failure",
        )


if __name__ == "__main__":
    unittest.main()
