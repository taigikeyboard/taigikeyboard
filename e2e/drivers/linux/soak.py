"""Linux soak driver: plays a soak plan (e2e/soak/plan.py) against the
INSTALLED input method in the VM's real, logged-in session, while sampling
CPU / RSS and capturing logs.

Runs over ssh on the VM, as the logged-in user, after the package under test
was installed (e2e/soak/run.py does both):

  python3 drivers/linux/soak.py --framework ibus --plan plan.json --out run/ --minutes 30

Unlike desktop.py, nothing is swapped: the session's own IBus / Fcitx5 loads
the system package, and a leftover e2e test-build swap is undone before
anything starts. The orchestrator installs a clean copy (package purged,
settings and user data removed) before and after the run, so settings.json
is written freely here and never put back.

Writes into --out: events.jsonl (segment starts, every read, errors),
samples.csv, logs/*.log, shots/*.png, driver.json (versions, timing).
"""

from __future__ import annotations

import argparse
import contextlib
import csv
import json
import os
import shutil
import subprocess
import sys
import threading
import time
import traceback
from pathlib import Path

import desktop
from driver import INPUT_METHOD_NAME, STARTUP_TIMEOUT_S, ScenarioError, wait_until

HOST_SCRIPT = Path(__file__).with_name("soak_host.py")
SETTINGS_PATH = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "taigikeyboard" / "settings.json"
SAMPLE_INTERVAL_S = 2.0
RESCAN_TICKS = 5
# Processes sampled, by executable name (/proc/<pid>/exe's base name, which
# a helper under a `fcitx5/` directory or a script's argument never matches).
WATCHED = ("ibus-engine-taigikeyboard", "taigikeyboard-popup", "taigikeyboard-settings", "fcitx5")
READ_TIMEOUT_S, READ_SETTLE_S = 2.0, 0.25
# Continuous input commits one word per confirm; a clause has at most 12 syllables.
DRAIN_LIMIT = 60
# How long a confirm may take to change the composition before the next press.
CHANGE_TIMEOUT_S = 1.0
FOCUS_RECOVERY_TRIES = 3
APP_SWITCH_TIMEOUT_S = 2.0


class Monitor(threading.Thread):
    """Samples CPU% and RSS of the watched processes into samples.csv; the
    driver sets `phase` to `idle` during planned pauses."""

    def __init__(self, path: Path) -> None:
        super().__init__(daemon=True)
        self.path = path
        self.phase = "typing"
        self.stopping = threading.Event()
        self.ticks = os.sysconf("SC_CLK_TCK")
        self.previous: dict[int, tuple[float, float]] = {}
        self.watched: list[tuple[str, int]] = []

    def processes(self) -> list[tuple[str, int]]:
        found = []
        for entry in Path("/proc").iterdir():
            if not entry.name.isdigit():
                continue
            try:
                name = os.path.basename(os.readlink(entry / "exe"))
            except OSError:
                continue
            if name in WATCHED:
                found.append((name, int(entry.name)))
        return found

    def sample(self, pid: int) -> tuple[float, int] | None:
        try:
            fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
            status = Path(f"/proc/{pid}/status").read_text()
        except OSError:
            return None
        cpu_seconds = (int(fields[11]) + int(fields[12])) / self.ticks
        rss_kb = next((int(line.split()[1]) for line in status.splitlines() if line.startswith("VmRSS:")), 0)
        now = time.monotonic()
        before = self.previous.get(pid)
        self.previous[pid] = (now, cpu_seconds)
        if before is None:
            return 0.0, rss_kb
        return 100.0 * (cpu_seconds - before[1]) / max(now - before[0], 1e-6), rss_kb

    def run(self) -> None:
        start = time.monotonic()
        with self.path.open("w", newline="", encoding="utf-8") as out:
            writer = csv.writer(out)
            writer.writerow(["time", "phase", "process", "pid", "cpu_pct", "rss_kb"])
            tick = 0
            while not self.stopping.wait(SAMPLE_INTERVAL_S):
                # /proc is scanned every RESCAN_TICKS samples, or at once when a watched process went away.
                if tick % RESCAN_TICKS == 0:
                    self.watched = self.processes()
                tick += 1
                for name, pid in self.watched:
                    measured = self.sample(pid)
                    if measured is None:
                        tick = 0
                        continue
                    writer.writerow([f"{time.monotonic() - start:.1f}", self.phase, name, pid, f"{measured[0]:.1f}", measured[1]])
                out.flush()


class Settings:
    """settings.json read-merge-write with the revision raised every time
    (desktop/crates/taigi-desktop-core/src/settings/document.rs: the
    revision is what the input method compares before reloading)."""

    @staticmethod
    def read() -> dict:
        try:
            return json.loads(SETTINGS_PATH.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return {}

    @classmethod
    def write_values(cls, values: dict) -> None:
        document = cls.read()
        merged = document.setdefault("values", {})
        for key, value in values.items():
            if value is None:
                merged.pop(key, None)
            else:
                merged[key] = value
        document["revision"] = int(document.get("revision", 0)) + 1
        SETTINGS_PATH.parent.mkdir(parents=True, exist_ok=True)
        temporary = SETTINGS_PATH.with_suffix(".soak-tmp")
        temporary.write_text(json.dumps(document, ensure_ascii=False), encoding="utf-8")
        os.replace(temporary, SETTINGS_PATH)


class SoakSession:
    def __init__(self, framework: str, out: Path, session_env: dict[str, str]) -> None:
        self.framework = framework
        self.out = out
        self.env = {**os.environ, **session_env}
        self.processes: list[subprocess.Popen] = []
        self.caps_lock_on = False
        self.events = (out / "events.jsonl").open("a", encoding="utf-8")
        (out / "logs").mkdir(parents=True, exist_ok=True)
        (out / "shots").mkdir(parents=True, exist_ok=True)

    def run(self, command: list[str]) -> subprocess.CompletedProcess:
        return subprocess.run(command, env=self.env, capture_output=True, text=True, timeout=STARTUP_TIMEOUT_S, check=False)

    def log(self, event: dict) -> None:
        self.events.write(json.dumps({"time": round(time.time(), 2), **event}, ensure_ascii=False) + "\n")
        self.events.flush()

    # --- framework ---

    def restart_framework(self) -> None:
        """Make the session's framework load the freshly installed package."""
        if self.framework == "ibus":
            desktop.restart_ibus()
            wait_until(lambda: INPUT_METHOD_NAME in self.run(["ibus", "list-engine"]).stdout,
                       STARTUP_TIMEOUT_S, "ibus-daemon listing the engine")
            return
        pid = desktop.running_fcitx5()
        if pid is None:
            raise ScenarioError("no fcitx5 running in the session")
        argv = Path(f"/proc/{pid}/cmdline").read_bytes().decode().rstrip("\0").split("\0")
        environ = desktop.parse_assignments(Path(f"/proc/{pid}/environ").read_bytes().decode().split("\0"))
        desktop.stop_fcitx5()
        log = (self.out / "logs" / "fcitx5.log").open("a", encoding="utf-8")
        subprocess.Popen(argv, env=environ, start_new_session=True, stdin=subprocess.DEVNULL, stdout=log, stderr=subprocess.STDOUT)
        wait_until(lambda: desktop.running_fcitx5() is not None, STARTUP_TIMEOUT_S, "fcitx5 to start again")

    def activate(self) -> bool:
        if self.framework == "fcitx5":
            self.run(["fcitx5-remote", "-s", INPUT_METHOD_NAME])
            return self.run(["fcitx5-remote", "-n"]).stdout.strip() == INPUT_METHOD_NAME
        return desktop.ibus_engine(set_to=INPUT_METHOD_NAME) == INPUT_METHOD_NAME

    def deactivate(self) -> None:
        if self.framework == "fcitx5":
            self.run(["fcitx5-remote", "-c"])
        else:
            desktop.ibus_engine(set_to="xkb:us::eng")

    # --- host windows and keyboard ---

    def start(self) -> None:
        self.processes.append(subprocess.Popen(
            ["journalctl", "--user", "-f", "-o", "short-iso", "--since", "now"], env=self.env,
            stdout=(self.out / "logs" / "journal-user.log").open("w", encoding="utf-8"), stderr=subprocess.DEVNULL))
        # The window app-switches go to, opened first so the host ends up on top.
        # Waiting for it to take focus first keeps a late-mapping `other` from
        # stealing focus back from the host.
        self.other = self.spawn_host("soakother")
        wait_until(lambda: self.ask(self.other, "state").get("focused"), STARTUP_TIMEOUT_S, "the app-switch window to map")
        self.host = self.spawn_host("soakhost")
        wait_until(lambda: self.state().get("focused"), STARTUP_TIMEOUT_S, "the soak host window to get keyboard focus")
        wait_until(self.activate, STARTUP_TIMEOUT_S, "the input method to be active on the focused field")
        self.keyboard = desktop.start_uinput()
        self.processes.append(self.keyboard)

    def spawn_host(self, title: str) -> subprocess.Popen:
        host = subprocess.Popen([sys.executable, str(HOST_SCRIPT), title], env=self.env,
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.processes.append(host)
        return host

    def ask(self, host: subprocess.Popen, command: str) -> dict:
        host.stdin.write(command + "\n")
        host.stdin.flush()
        return json.loads(host.stdout.readline() or "{}")

    def state(self) -> dict:
        return self.ask(self.host, "state")

    def type(self, command: str) -> None:
        desktop.send_uinput(self.keyboard, command)

    def ensure_focus(self, state: dict | None = None) -> None:
        """Keys go only to our own field: refocus it, or stop the run.
        `state` = a state just read, saving a round trip."""
        for attempt in range(FOCUS_RECOVERY_TRIES):
            if (state if attempt == 0 and state else self.state()).get("focused"):
                return
            self.ask(self.host, "present")
            time.sleep(0.5)
            if not self.state().get("focused"):
                self.type("chord alt+tab")
                time.sleep(0.5)
        if not self.state().get("focused"):
            raise ScenarioError("the soak host window lost keyboard focus and could not get it back")

    # --- steps ---

    def play(self, step: dict, where: dict, monitor: Monitor) -> None:
        kind = step["t"]
        if kind in ("text", "key", "chord"):
            self.ensure_focus()
        if kind == "text":
            for character, gap_ms in zip(step["keys"], step["gaps_ms"]):
                self.type(f"tap {gap_ms / 1000:.3f} {character}")
        elif kind == "key":
            name = step["name"]
            self.type(key_command(name, step.get("shift", False)))
            if name == "capslock":
                self.caps_lock_on = not self.caps_lock_on
        elif kind == "chord":
            self.type(f"chord {'+'.join(step['mods'])}+{step['key']}")
        elif kind == "pause":
            monitor.phase = "idle"
            time.sleep(step["ms"] / 1000)
            monitor.phase = "typing"
        elif kind == "settings":
            Settings.write_values(step["values"])
            # The input method reloads on its own schedule and reports nothing to wait on.
            time.sleep(0.3)
        elif kind == "window":
            moved = self.ask(self.host, f"move {step['at']}").get("moved")
            self.log({"t": "window", "at": step["at"], "moved": moved, **where})
        elif kind == "away":
            self.away(step["kind"])
        elif kind == "read":
            self.read(step, where)

    def away(self, kind: str) -> None:
        if kind == "ime":
            self.deactivate()
            time.sleep(0.5)
            wait_until(self.activate, STARTUP_TIMEOUT_S, "the input method to come back")
            return
        self.type("chord alt+tab")
        # Away = the host lost focus; back = it has it again (or ensure_focus recovers it).
        with contextlib.suppress(ScenarioError):
            wait_until(lambda: not self.state().get("focused"), APP_SWITCH_TIMEOUT_S, "the other window to take focus")
        self.type("chord alt+tab")
        with contextlib.suppress(ScenarioError):
            wait_until(lambda: self.state().get("focused"), APP_SWITCH_TIMEOUT_S, "the host to take focus back")
        self.ensure_focus()

    def press_and_wait(self, command: str, timeout_s: float) -> int | None:
        """Send one key; ms until the field or the composition changed, or None."""
        before = self.state()
        self.ensure_focus(before)
        start = time.monotonic()
        self.type(command)
        while time.monotonic() - start < timeout_s:
            now = self.state()
            if (now.get("text"), now.get("preedit")) != (before.get("text"), before.get("preedit")):
                return round((time.monotonic() - start) * 1000)
            time.sleep(0.02)
        return None

    def drain(self, key: str) -> int:
        """Confirm word by word until no composition is left — each press only
        after the previous one changed it, so none lands on an empty one."""
        presses = 0
        while self.state().get("preedit") and presses < DRAIN_LIMIT:
            self.press_and_wait(key_command(key, False), CHANGE_TIMEOUT_S)
            presses += 1
        return presses

    def read(self, step: dict, where: dict) -> None:
        check = step["check"]
        latency = None
        # The composition with its candidate window, just before it is committed.
        self.screenshot(f"s{where['segment']}-c{where['clause']}")
        if step.get("press"):
            press = step["press"]
            latency = self.press_and_wait(key_command(press["name"], press.get("shift", False)), READ_TIMEOUT_S)
        presses = self.drain(step["drain"]) if step.get("drain") else 0
        if step.get("then"):
            self.ensure_focus()
            self.type(f"key {step['then']}")
        time.sleep(READ_SETTLE_S)  # a late second commit would land here
        state = self.state()
        self.log({"t": "read", **where, "text": state.get("text", ""), "preedit": state.get("preedit", ""),
                  "latency_ms": latency, "drain_presses": presses, "check": check})
        self.ask(self.host, "clear")

    def screenshot(self, name: str) -> None:
        """Started, not awaited: the typing goes on while it is written."""
        with contextlib.suppress(OSError):
            self.processes.append(subprocess.Popen(["gnome-screenshot", "-f", str(self.out / "shots" / f"{name}.png")],
                                                   env=self.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL))

    def stop(self) -> None:
        if self.caps_lock_on:
            with contextlib.suppress(Exception):
                self.type("key capslock")
        for process in reversed(self.processes):
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
        self.events.close()


def key_command(name: str, shift: bool) -> str:
    """`tap` adds no gap after the key, so a timed press measures the input method, not uinput."""
    return f"chord shift+{name}" if shift else f"tap 0 {name}"


def play_plan(session: SoakSession, plan: dict, minutes: float, monitor: Monitor) -> dict:
    deadline = time.monotonic() + minutes * 60
    done = {"segments": 0, "clauses": 0, "keys": 0}
    for segment in plan["segments"]:
        if time.monotonic() >= deadline:
            break
        session.log({"t": "segment", "segment": segment["id"], "combo": segment["combo"]})
        for step in segment["settings"]:
            session.play(step, {"segment": segment["id"]}, monitor)
        for clause_index, clause in enumerate(segment["clauses"]):
            if time.monotonic() >= deadline:
                break
            steps = clause["steps"]
            for step_index, step in enumerate(steps):
                where = {"segment": segment["id"], "clause": clause_index, "step": step_index}
                try:
                    session.play(step, where, monitor)
                except ScenarioError as error:
                    session.log({"t": "error", **where, "error": str(error)})
                    raise
                done["keys"] += len(step.get("keys", "")) + (step["t"] in ("key", "chord"))
            done["clauses"] += 1
        done["segments"] += 1
    return done


def coredumps(since: float, out: Path) -> None:
    """Crashes since the run started: systemd-coredump's list when it is
    installed, plus apport's /var/crash reports (Ubuntu's default)."""
    lines = []
    if shutil.which("coredumpctl"):
        listed = subprocess.run(["coredumpctl", "list", "--no-pager", "--since", f"@{int(since)}"],
                                capture_output=True, text=True, check=False)
        lines += [f"core dump: {line}" for line in listed.stdout.splitlines()[1:] if line.strip()]
    crash_dir = Path("/var/crash")
    if crash_dir.is_dir():
        lines += [f"core dump: {report}" for report in crash_dir.glob("*.crash") if report.stat().st_mtime >= since]
    (out / "logs" / "coredump.log").write_text("\n".join(lines) + "\n", encoding="utf-8")


def installed_version() -> str:
    shown = subprocess.run(["dpkg-query", "-W", "-f", "${Version}", "taigikeyboard"], capture_output=True, text=True, check=False)
    return shown.stdout.strip()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--framework", choices=("fcitx5", "ibus"), required=True)
    parser.add_argument("--plan", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--minutes", type=float, default=None, help="default: the plan's")
    args = parser.parse_args(argv)
    plan = json.loads(args.plan.read_text(encoding="utf-8"))
    minutes = args.minutes if args.minutes is not None else plan["minutes"]
    args.out.mkdir(parents=True, exist_ok=True)
    summary: dict = {"framework": args.framework, "installed": installed_version(), "seed": plan["seed"], "minutes": minutes}

    desktop.restore()  # a leftover e2e test-build swap would test the wrong binary
    session_env, reason = desktop.wait_for_graphical_session()
    if session_env is None:
        summary["skipped"] = reason
        (args.out / "driver.json").write_text(json.dumps(summary), encoding="utf-8")
        print(f"skipped: {reason}")
        return 0
    session = SoakSession(args.framework, args.out, session_env)
    monitor = Monitor(args.out / "samples.csv")
    started = time.time()
    try:
        session.restart_framework()
        session.start()
        monitor.start()
        summary["done"] = play_plan(session, plan, minutes, monitor)
    except ScenarioError as error:
        summary["aborted"] = str(error)
    except Exception as error:  # a harness bug: keep its traceback in the summary
        summary["aborted"] = f"{type(error).__name__}: {error}"
        summary["traceback"] = traceback.format_exc()
    finally:
        monitor.stopping.set()
        for cleanup in (session.stop, lambda: coredumps(started, args.out)):
            try:
                cleanup()
            except Exception as error:
                summary.setdefault("cleanup_errors", []).append(f"{type(error).__name__}: {error}")
        summary["elapsed_s"] = round(time.time() - started)
        (args.out / "driver.json").write_text(json.dumps(summary, ensure_ascii=False), encoding="utf-8")
    print(json.dumps(summary, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
