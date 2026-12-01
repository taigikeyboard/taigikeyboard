"""Linux soak driver: plays a soak plan (e2e/soak/plan.py, through
e2e/soak/player.py) against the INSTALLED input method in the VM's real,
logged-in session, while sampling CPU / RSS and capturing logs.

Runs over ssh on the VM, as the logged-in user, after the package under test
was installed (e2e/soak/run.py does both):

  python3 e2e/drivers/linux/soak.py --framework ibus --plan plan.json --out run/ --minutes 30

Unlike desktop.py, nothing is swapped: the session's own IBus / Fcitx5 loads
the system package, and a leftover e2e test-build swap is undone before
anything starts. The orchestrator installs a clean copy (package purged,
settings and user data removed) before and after the run, so settings.json
is written freely here and never put back.

Writes into --out what player.py writes, plus logs/*.log (the user journal,
Fcitx5's own output) and logs/crash.log (our processes' crash reports).
"""

from __future__ import annotations

import argparse
import contextlib
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

import desktop
from driver import INPUT_METHOD_NAME, STARTUP_TIMEOUT_S, ScenarioError, wait_until

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "soak"))
import player  # noqa: E402

HOST_SCRIPT = Path(__file__).with_name("soak_host.py")
SETTINGS_PATH = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "taigikeyboard" / "settings.json"
# Processes sampled, by executable name (/proc/<pid>/exe's base name, which
# a helper under a `fcitx5/` directory or a script's argument never matches).
WATCHED = ("ibus-engine-taigikeyboard", "taigikeyboard-popup", "taigikeyboard-settings", "fcitx5")
# /proc is scanned every RESCAN_EVERY samples, or at once when a watched process went away.
RESCAN_EVERY = 5
APP_SWITCH_TIMEOUT_S = 2.0


class LinuxBackend:
    remaps_keyboard_layout = False

    def __init__(self, framework: str, out: Path, session_env: dict[str, str]) -> None:
        self.framework = framework
        self.out = out
        self.env = {**os.environ, **session_env}
        self.children: list[subprocess.Popen] = []
        self.hosts: list[player.LineHost] = []
        self.ticks = os.sysconf("SC_CLK_TCK")
        self.watched: list[tuple[str, int]] = []
        self.samples_taken = 0
        self.started = time.time()
        self.write_settings = player.JsonSettings(SETTINGS_PATH).write_values
        (out / "logs").mkdir(parents=True, exist_ok=True)

    def run(self, command: list[str]) -> subprocess.CompletedProcess:
        return subprocess.run(command, env=self.env, capture_output=True, text=True, timeout=STARTUP_TIMEOUT_S, check=False)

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
            raise player.StepError("no fcitx5 running in the session")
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

    # --- Backend ---

    def start(self) -> None:
        try:
            self.restart_framework()
            self.children.append(subprocess.Popen(
                ["journalctl", "--user", "-f", "-o", "short-iso", "--since", "now"], env=self.env,
                stdout=(self.out / "logs" / "journal-user.log").open("w", encoding="utf-8"), stderr=subprocess.DEVNULL))
            # The window app-switches go to, opened first so the host ends up on top.
            # Waiting for it to take focus first keeps a late-mapping `other` from
            # stealing focus back from the host.
            self.other = self.spawn_host("soakother")
            wait_until(lambda: self.other.ask("state").get("focused"), STARTUP_TIMEOUT_S, "the app-switch window to map")
            self.host = self.spawn_host("soakhost")
            wait_until(lambda: self.state().get("focused"), STARTUP_TIMEOUT_S, "the soak host window to get keyboard focus")
            wait_until(self.activate, STARTUP_TIMEOUT_S, "the input method to be active on the focused field")
        except ScenarioError as error:
            raise player.StepError(str(error)) from None
        self.keyboard = desktop.start_uinput()
        self.children.append(self.keyboard)

    def stop(self) -> None:
        for host in self.hosts:
            host.close()
        for process in reversed(self.children):
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
        self.write_coredumps()

    def spawn_host(self, title: str) -> player.LineHost:
        host = player.LineHost([sys.executable, str(HOST_SCRIPT), title], env=self.env)
        self.hosts.append(host)
        return host

    def state(self) -> dict:
        return self.host.ask("state")

    def clear(self) -> None:
        self.host.ask("clear")

    def send(self, command: str) -> None:
        try:
            desktop.send_uinput(self.keyboard, command)
        except ScenarioError as error:
            raise player.StepError(str(error)) from None

    def refocus(self) -> None:
        self.host.ask("present")
        time.sleep(0.5)
        if not self.state().get("focused"):
            self.send("chord alt+tab")
            time.sleep(0.5)

    def tap(self, wait_s: float, character: str) -> None:
        self.send(f"tap {wait_s:.3f} {character}")

    def press(self, name: str, shift: bool) -> None:
        # `tap` adds no gap after the key, so a timed press measures the input method, not uinput.
        self.send(f"chord shift+{name}" if shift else f"tap 0 {name}")

    def chord(self, mods: list[str], key: str) -> None:
        self.send(f"chord {'+'.join(mods)}+{key}")

    def move(self, at: str) -> bool:
        return bool(self.host.ask(f"move {at}").get("moved"))

    def away(self, kind: str) -> None:
        if kind == "ime":
            self.deactivate()
            time.sleep(0.5)
            try:
                wait_until(self.activate, STARTUP_TIMEOUT_S, "the input method to come back")
            except ScenarioError as error:
                raise player.StepError(str(error)) from None
            return
        # Away = the host lost focus; back = it has it again (or the player's focus guard recovers it).
        self.send("chord alt+tab")
        with contextlib.suppress(ScenarioError):
            wait_until(lambda: not self.state().get("focused"), APP_SWITCH_TIMEOUT_S, "the other window to take focus")
        self.send("chord alt+tab")
        with contextlib.suppress(ScenarioError):
            wait_until(lambda: self.state().get("focused"), APP_SWITCH_TIMEOUT_S, "the host to take focus back")

    def screenshot(self, path: Path) -> None:
        subprocess.run(["gnome-screenshot", "-f", str(path)], env=self.env, capture_output=True,
                       timeout=STARTUP_TIMEOUT_S, check=False)

    def processes(self) -> list[tuple[str, int, float, int]]:
        if self.samples_taken % RESCAN_EVERY == 0:
            self.watched = self.scan()
        self.samples_taken += 1
        found = []
        for name, pid in self.watched:
            try:
                fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
                status = Path(f"/proc/{pid}/status").read_text()
            except OSError:
                self.samples_taken = 0
                continue
            cpu_seconds = (int(fields[11]) + int(fields[12])) / self.ticks
            rss_kb = next((int(line.split()[1]) for line in status.splitlines() if line.startswith("VmRSS:")), 0)
            found.append((name, pid, cpu_seconds, rss_kb))
        return found

    def scan(self) -> list[tuple[str, int]]:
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

    def describe(self) -> dict:
        shown = subprocess.run(["dpkg-query", "-W", "-f", "${Version}", "taigikeyboard"], capture_output=True, text=True, check=False)
        return {"framework": self.framework, "installed": shown.stdout.strip()}

    def write_coredumps(self) -> None:
        """Crashes since the run started: systemd-coredump's list when it is
        installed, plus apport's /var/crash reports (Ubuntu's default)."""
        lines = []
        if shutil.which("coredumpctl"):
            listed = subprocess.run(["coredumpctl", "list", "--no-pager", "--since", f"@{int(self.started)}"],
                                    capture_output=True, text=True, check=False)
            lines += [line for line in listed.stdout.splitlines()[1:] if line.strip()]
        crash_dir = Path("/var/crash")
        if crash_dir.is_dir():
            lines += [str(report) for report in crash_dir.glob("*.crash") if report.stat().st_mtime >= self.started]
        # Only our processes' crashes: crash.log is every line a failure (checks.py).
        ours = [line for line in lines if any(name in line for name in (*WATCHED, "ibus-daemon"))]
        (self.out / "logs" / "crash.log").write_text("\n".join(ours) + "\n", encoding="utf-8")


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

    desktop.restore()  # a leftover e2e test-build swap would test the wrong binary
    session_env, reason = desktop.wait_for_graphical_session()
    if session_env is None:
        (args.out / "driver.json").write_text(json.dumps({"skipped": reason}), encoding="utf-8")
        print(f"skipped: {reason}")
        return 0
    summary = player.run(LinuxBackend(args.framework, args.out, session_env), plan, minutes, args.out)
    print(json.dumps(summary, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
