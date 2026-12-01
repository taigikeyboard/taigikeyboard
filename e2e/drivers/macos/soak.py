"""macOS soak driver: plays a soak plan (e2e/soak/plan.py, through
e2e/soak/player.py) against the INSTALLED input method on this Mac, in an
AppKit host (soak_host.swift) that also posts the keys.

Runs on the Mac itself, from the orchestrator (e2e/soak/run.py), after the
package under test was installed:

  python3 e2e/drivers/macos/soak.py --plan plan.json --out run/ --minutes 30

The Mac cannot be used during the run: the host takes the foreground, and
every key checks it still has it. The terminal that runs this needs the
Accessibility permission (posting keys) and Screen Recording (screenshots).

Settings are written into the input method's own preferences domain by the
host, all keys of a step at once; the running input method reads them live
(SettingsStore.swift: every getter reads UserDefaults, KVO catches outside
writes).

Writes into --out what player.py writes, plus logs/errors.log (the input
method's errors and faults from the unified log) and logs/crash.log (its
crash reports) — checks.py's log-file convention.
"""

from __future__ import annotations

import argparse
import json
import plistlib
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "soak"))
import keys  # noqa: E402
import player  # noqa: E402

HOST_SOURCE = Path(__file__).with_name("soak_host.swift")
# macos/App/Info.plist is the bundle's identity (macos/scripts/lib/bundle-identity.sh reads it too).
with (Path(__file__).resolve().parents[3] / "macos" / "App" / "Info.plist").open("rb") as _plist:
    _info = plistlib.load(_plist)
BUNDLE_ID = _info["CFBundleIdentifier"]
EXECUTABLE = _info["CFBundleExecutable"]
# The input source's TIS id is the bundle id: the bundle declares no input modes — spiked 2026-12-01.
INPUT_SOURCE_ID = BUNDLE_ID
# The pkg installs into the user's home (installer-package.sh enable_currentUserHome).
APP_PATH = Path.home() / "Library" / "Input Methods" / f"{_info['CFBundleName']}.app"
# macos/Sources/TaigiInputMethodCore/Storage/UserDataDirectory.swift
DATA_DIR = Path.home() / "Library" / "Application Support" / BUNDLE_ID
STARTUP_TIMEOUT_S = 30
APP_SWITCH_TIMEOUT_S = 2.0
# A screenshot covers the host window and the room a candidate window takes
# above or below it — never the rest of the maintainer's screen.
SHOT_MARGIN_X, SHOT_MARGIN_Y = 300, 450


def cpu_seconds(cputime: str) -> float:
    """`ps -o time` ([[dd-]hh:]mm:ss.ss) in seconds."""
    days, _, clock = cputime.rpartition("-")
    seconds = 0.0
    for part in clock.split(":"):
        seconds = seconds * 60 + float(part)
    return seconds + (int(days) * 86400 if days else 0)


class MacBackend:
    # The IME overrides the keyboard with Dvorak / Colemak (TaigiInputController.swift
    # applyKeyboardLayout), so keys are pressed at the US position of each character.
    remaps_keyboard_layout = True

    def __init__(self, out: Path) -> None:
        self.out = out
        self.started = time.time()
        self.host = self.other = None
        self.previous_source = self.other_source = None
        (out / "logs").mkdir(parents=True, exist_ok=True)

    def start(self) -> None:
        binary = self.out / "soak_host"
        built = subprocess.run(["swiftc", "-O", "-o", str(binary), str(HOST_SOURCE)], capture_output=True, text=True, check=False)
        if built.returncode != 0:
            raise player.StepError(f"building soak_host failed: {built.stderr.strip()[-400:]}")
        # The app-switch target, filling the screen behind the host (soak_host.swift).
        self.other = player.LineHost([str(binary), "backdrop"])
        time.sleep(1)
        self.host = player.LineHost([str(binary), "soakhost"])
        deadline = time.monotonic() + STARTUP_TIMEOUT_S
        while not self.host.ask("state").get("focused"):
            if time.monotonic() > deadline:
                raise player.StepError("the soak host never got keyboard focus — is the Mac locked?")
            self.host.ask("present")
            time.sleep(0.3)
        self.previous_source = self.host.ask("current").get("current")
        current = self.host.ask(f"select {INPUT_SOURCE_ID} probe").get("current")
        if current != INPUT_SOURCE_ID:
            raise player.StepError(f"selecting {INPUT_SOURCE_ID} left {current!r} active — is the input method enabled?")
        others = self.host.ask(f"others {INPUT_SOURCE_ID}").get("sources", [])
        # The away step switches to ABC / U.S. when enabled, else to any other source.
        self.other_source = next((s for s in others if s.endswith((".ABC", ".US"))), others[0] if others else None)

    def stop(self) -> None:
        # Back to the input source the maintainer had before the run.
        if self.host and self.previous_source and self.previous_source != INPUT_SOURCE_ID:
            try:
                self.host.ask(f"select {self.previous_source}")
            except player.StepError:
                pass
        for host in (self.host, self.other):
            if host:
                host.close()
        self.write_logs()

    def write_settings(self, values: dict) -> None:
        # null removes a key (= its default), as `defaults delete` would.
        self.host.ask(f"prefs {BUNDLE_ID} {json.dumps(values, ensure_ascii=False)}")

    def state(self) -> dict:
        return self.host.ask("state")

    def clear(self) -> None:
        self.host.ask("clear")

    def refocus(self) -> None:
        self.host.ask("present")

    def tap(self, wait_s: float, character: str) -> None:
        base, shifted = keys.us_base(character)
        self.host.ask(f"tap {wait_s:.3f} {int(shifted)} {base}")

    def press(self, name: str, shift: bool) -> None:
        self.host.ask(f"press {name} {int(shift)}")

    def chord(self, mods: list[str], key: str) -> None:
        base, shifted = keys.us_base(key) if len(key) == 1 else (key, False)
        self.host.ask(f"chord {'+'.join(mods + (['shift'] if shifted else []))} {base}")

    def move(self, at: str) -> bool:
        self.host.ask(f"move {at}")
        return True

    def away(self, kind: str) -> None:
        if kind == "ime":
            if self.other_source is None:
                raise player.StepError("no other input source is enabled to switch to")
            self.host.ask(f"select {self.other_source}")
            current = self.host.ask(f"select {INPUT_SOURCE_ID} probe").get("current")
            if current != INPUT_SOURCE_ID:
                raise player.StepError(f"switching back to {INPUT_SOURCE_ID} left {current!r} active")
            return
        self.other.ask("present")
        deadline = time.monotonic() + APP_SWITCH_TIMEOUT_S
        while self.host.ask("state").get("focused") and time.monotonic() < deadline:
            time.sleep(0.05)
        self.host.ask("present")

    def screenshot(self, path: Path) -> None:
        # The host frame plus margins, cut to the backdrop, which hides the rest of the screen.
        frame, wall = self.host.ask("frame"), self.other.ask("frame")
        left = max(frame["x"] - SHOT_MARGIN_X, wall["x"])
        top = max(frame["y"] - SHOT_MARGIN_Y, wall["y"])
        right = min(frame["x"] + frame["width"] + SHOT_MARGIN_X, wall["x"] + wall["width"])
        bottom = min(frame["y"] + frame["height"] + SHOT_MARGIN_Y, wall["y"] + wall["height"])
        region = f"{left:.0f},{top:.0f},{right - left:.0f},{bottom - top:.0f}"
        subprocess.run(["screencapture", "-x", "-R", region, str(path)], capture_output=True,
                       timeout=STARTUP_TIMEOUT_S, check=False)

    def processes(self) -> list[tuple[str, int, float, int]]:
        listed = subprocess.run(["ps", "-axco", "pid=,comm=,time=,rss="], capture_output=True, text=True, check=False).stdout
        found = []
        for line in listed.splitlines():
            fields = line.split()
            if len(fields) == 4 and fields[1] == EXECUTABLE:
                found.append((EXECUTABLE, int(fields[0]), cpu_seconds(fields[2]), int(fields[3])))
        return found

    def describe(self) -> dict:
        try:
            with (APP_PATH / "Contents" / "Info.plist").open("rb") as plist:
                info = plistlib.load(plist)
            installed = f"{info.get('CFBundleShortVersionString')} ({info.get('CFBundleVersion')})"
        except OSError:
            installed = "(not installed)"
        return {"installed": installed, "away_source": self.other_source}

    def write_logs(self) -> None:
        since = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(self.started))
        shown = subprocess.run(["log", "show", "--style", "compact", "--start", since, "--predicate",
                                f'process == "{EXECUTABLE}" AND (messageType == error OR messageType == fault)'],
                               capture_output=True, text=True, check=False)
        # Already only our process's errors and faults: errors.log, every line a finding.
        lines = [line for line in shown.stdout.splitlines()[1:] if line.strip()]
        (self.out / "logs" / "errors.log").write_text("\n".join(lines) + "\n", encoding="utf-8", errors="replace")
        reports = Path.home() / "Library" / "Logs" / "DiagnosticReports"
        crashes = [report.name for report in reports.glob(f"{EXECUTABLE}*")
                   if report.stat().st_mtime >= self.started] if reports.is_dir() else []
        (self.out / "logs" / "crash.log").write_text("\n".join(crashes) + "\n", encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--minutes", type=float, default=None, help="default: the plan's")
    args = parser.parse_args(argv)
    plan = json.loads(args.plan.read_text(encoding="utf-8"))
    minutes = args.minutes if args.minutes is not None else plan["minutes"]
    args.out.mkdir(parents=True, exist_ok=True)
    summary = player.run(MacBackend(args.out), plan, minutes, args.out)
    print(json.dumps(summary, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
