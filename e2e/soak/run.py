"""Soak-tests an installed desktop build on every target at once: fetch the
installers, install them, play a plan for --minutes of typing on each target
in parallel, collect, judge, report. Install and collection time is not part
of --minutes.

  python3 e2e/soak/run.py beta                       # every target, 30 min
  python3 e2e/soak/run.py 2026.12.0 --targets linux-gnome-ibus --minutes 5 --seed 7
  python3 e2e/soak/run.py main --accept-stale        # last night's build even if main moved
  python3 e2e/soak/run.py beta --extra-segments mine.json   # plus segments the agent wrote

Targets (`--targets`, default all):
  linux-gnome-ibus   UTM arm64 Ubuntu, GNOME Wayland + IBus     (this Mac)
  linux-kde-fcitx5   VirtualBox amd64 Ubuntu, KDE X11 + Fcitx5  (the `win` box, headless)
  windows            the maintainer's Windows box (`ssh win`), WPF host in the logged-in session
  macos              this Mac: the real .pkg, an AppKit host posting CGEvents (the Mac is
                     unusable during the run; the terminal needs Accessibility + Screen Recording)

Exit 3 = `main` asked and the nightly is behind origin/main (nothing ran):
the caller decides between --accept-stale and a nightly rebuild.
"""

from __future__ import annotations

import argparse
import datetime
import json
import random
import shlex
import shutil
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import checks  # noqa: E402
import fetch  # noqa: E402
import plan as planner  # noqa: E402
import report  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "drivers" / "macos"))
import soak as mac_driver  # noqa: E402  (the bundle identity, read from macos/App/Info.plist)

REPO_ROOT = Path(__file__).resolve().parents[2]
REMOTE = "taigi-soak"
UTMCTL = "/Applications/UTM.app/Contents/MacOS/utmctl"
VBOXMANAGE = "'C:\\Program Files\\Oracle\\VirtualBox\\VBoxManage.exe'"
VM_BOOT_WAIT_S = 240
# The driver's own timeout beyond --minutes: framework restart, the last
# clause, log collection.
DRIVER_SLACK_S = 600
# One ssh connection per host, reused by every ssh / rsync call of a run
# (each new one through the `win` jump host costs a second or two).
SSH_OPTIONS = ["-o", "ControlMaster=auto", "-o", "ControlPath=~/.ssh/cm-soak-%C", "-o", "ControlPersist=120"]
SSH = ["ssh", *SSH_OPTIONS]
# The platform-neutral modules every driver imports on its target.
ON_TARGET = ("player.py", "keys.py")
# How often the orchestrator looks for the Windows driver's driver.json.
WINDOWS_POLL_S = 20


def ssh_ok(ssh: list[str]) -> bool:
    # `exit 0` means the same to sh and to the Windows box's PowerShell.
    probe = [*ssh[:1], "-o", "ConnectTimeout=5", "-o", "BatchMode=yes", *ssh[1:], "exit 0"]
    return subprocess.run(probe, capture_output=True, check=False).returncode == 0


def ssh_run(ssh: list[str], command: str, timeout: float | None = None, log: Path | None = None) -> subprocess.CompletedProcess:
    out = log.open("a", encoding="utf-8") if log else subprocess.PIPE
    return subprocess.run([*ssh, command], stdout=out, stderr=subprocess.STDOUT, text=True, timeout=timeout, check=False)


def rsync(ssh: list[str], source: str | list[str], target: str, check: bool = True) -> None:
    """`REMOTE:` in any path names the target host."""
    transport = " ".join(shlex.quote(part) for part in ssh[:-1])
    host = ssh[-1]
    sources = [path.replace("REMOTE:", f"{host}:") for path in ([source] if isinstance(source, str) else source)]
    target = target.replace("REMOTE:", f"{host}:")
    subprocess.run(["rsync", "-a", "-e", transport, *sources, target], capture_output=not check, check=check)


def scp(sources: list[str], target: str, check: bool = True) -> None:
    subprocess.run(["scp", "-q", "-r", *SSH_OPTIONS, *sources, target], capture_output=not check, check=check)


def wait_or_interrupt(process: subprocess.Popen, timeout_s: float) -> None:
    """Wait for a driver; past `timeout_s`, SIGINT (its `finally` closes its
    hosts and writes driver.json), then kill if that hangs too."""
    try:
        process.wait(timeout=timeout_s)
    except subprocess.TimeoutExpired:
        process.send_signal(signal.SIGINT)
        try:
            process.wait(timeout=60)
        except subprocess.TimeoutExpired:
            process.kill()


class Target:
    """One soak target. run_target drives every target through the same steps:
    reach it, pick its package, stage the harness, clean-install, drive, collect,
    clean-install again. A step answers why it could not run, or None."""

    def __init__(self, out: Path) -> None:
        self.out = out
        self.log = out / "orchestrator.log"

    def reach(self) -> str | None: return None
    def package(self, build: dict) -> dict | None: raise NotImplementedError
    def stage(self, package: dict, plan_path: Path) -> None: raise NotImplementedError
    def install(self, first: bool) -> bool: raise NotImplementedError
    def drive(self, minutes: float) -> str | None: raise NotImplementedError
    def collect(self) -> None: pass


class LinuxTarget(Target):
    VMS = {
        "linux-gnome-ibus": {"ssh": [*SSH, "utm-linux"], "framework": "ibus", "installer": "deb-arm64",
                             "start": [UTMCTL, "start", "Linux"]},
        "linux-kde-fcitx5": {"ssh": [*SSH, "-J", "win", "-p", "2222", "taigi@127.0.0.1"], "framework": "fcitx5",
                             "installer": "deb-amd64",
                             "start": ["ssh", "-o", "ConnectTimeout=5", "win", f"& {VBOXMANAGE} startvm taigi-linux --type headless"]},
    }

    def __init__(self, name: str, out: Path) -> None:
        super().__init__(out)
        self.vm = self.VMS[name]
        self.ssh = self.vm["ssh"]

    def reach(self) -> str | None:
        if not ssh_ok(self.ssh):
            subprocess.run(self.vm["start"], capture_output=True, check=False)
            deadline = time.monotonic() + VM_BOOT_WAIT_S
            while not ssh_ok(self.ssh) and time.monotonic() < deadline:
                time.sleep(5)
        return None if ssh_ok(self.ssh) else "VM unreachable over ssh"

    def package(self, build: dict) -> dict | None:
        arch = subprocess.run([*self.ssh, "dpkg --print-architecture"], capture_output=True, text=True, check=False).stdout.strip()
        return build["files"].get(f"deb-{arch}")

    def stage(self, package: dict, plan_path: Path) -> None:
        ssh_run(self.ssh, f"rm -rf {REMOTE}/run && mkdir -p {REMOTE}/e2e/drivers {REMOTE}/e2e/soak")
        # The driver imports e2e/analyzer through its path, so the tree keeps e2e/'s shape.
        rsync(self.ssh, f"{REPO_ROOT}/e2e/drivers/linux/", f"REMOTE:{REMOTE}/e2e/drivers/linux/")
        rsync(self.ssh, f"{REPO_ROOT}/e2e/analyzer/", f"REMOTE:{REMOTE}/e2e/analyzer/")
        rsync(self.ssh, [str(REPO_ROOT / "e2e" / "soak" / name) for name in ON_TARGET], f"REMOTE:{REMOTE}/e2e/soak/")
        rsync(self.ssh, package["path"], f"REMOTE:{REMOTE}/")
        rsync(self.ssh, str(plan_path), f"REMOTE:{REMOTE}/plan.json")
        self.deb = Path(package["path"]).name

    def install(self, first: bool) -> bool:
        """Purge the package and the user's settings and data, then install
        the .deb fresh: every run starts from the same state, and none of the
        soak's typing stays in the learned words."""
        script = (f"sudo -n apt-get purge -y taigikeyboard >/dev/null 2>&1; "
                  f"rm -rf ~/.config/taigikeyboard ~/.local/share/taigikeyboard && "
                  f"sudo -n apt-get install --reinstall -y ./{REMOTE}/{self.deb}")
        return ssh_run(self.ssh, script, timeout=600, log=self.log).returncode == 0

    def drive(self, minutes: float) -> str | None:
        driver = (f"python3 {REMOTE}/e2e/drivers/linux/soak.py --framework {self.vm['framework']} "
                  f"--plan {REMOTE}/plan.json --out {REMOTE}/run --minutes {minutes}")
        try:
            ssh_run(self.ssh, driver, timeout=minutes * 60 + DRIVER_SLACK_S, log=self.log)
        except subprocess.TimeoutExpired:
            # SIGINT, not SIGTERM: the driver's `finally` stops its helpers and writes driver.json.
            ssh_run(self.ssh, "pkill -INT -f '[s]oak.py'; sleep 15", log=self.log)
        return None

    def collect(self) -> None:
        rsync(self.ssh, f"REMOTE:{REMOTE}/run/", f"{self.out}/", check=False)


class WindowsTarget(Target):
    """The driver must run in the logged-in session, so it is a scheduled task
    (interactive, limited rights) started over ssh and watched for its driver.json."""

    ssh = [*SSH, "win"]
    START = f"powershell -NoProfile -ExecutionPolicy Bypass -File {REMOTE}\\e2e\\drivers\\windows\\start.ps1"

    def reach(self) -> str | None:
        return None if ssh_ok(self.ssh) else "the Windows box is unreachable over ssh"

    def package(self, build: dict) -> dict | None:
        return build["files"].get("windows")

    def stage(self, package: dict, plan_path: Path) -> None:
        host = self.ssh[-1]
        ssh_run(self.ssh, f"Remove-Item -Recurse -Force {REMOTE} -EA 0; New-Item -ItemType Directory -Force "
                          f"{REMOTE}\\e2e\\drivers, {REMOTE}\\e2e\\soak | Out-Null")
        scp([str(REPO_ROOT / "e2e" / "drivers" / "windows")], f"{host}:{REMOTE}/e2e/drivers/")
        scp([str(REPO_ROOT / "e2e" / "soak" / name) for name in ON_TARGET], f"{host}:{REMOTE}/e2e/soak/")
        scp([str(REPO_ROOT / "windows" / "scripts" / "smoke-installer.ps1")], f"{host}:{REMOTE}/e2e/drivers/windows/")
        self.installer = Path(package["path"]).name
        scp([package["path"]], f"{host}:{REMOTE}/{self.installer}")
        scp([str(plan_path)], f"{host}:{REMOTE}/plan.json")

    def install(self, first: bool) -> bool:
        """e2e/drivers/windows/install.ps1, elevated over ssh: uninstall, wipe
        settings and learned data, install the staged installer."""
        script = (f"powershell -NoProfile -ExecutionPolicy Bypass -File {REMOTE}\\e2e\\drivers\\windows\\install.ps1 "
                  f"-Installer $HOME\\{REMOTE}\\{self.installer}")
        return ssh_run(self.ssh, script, timeout=900, log=self.log).returncode == 0

    def drive(self, minutes: float) -> str | None:
        if ssh_run(self.ssh, f"{self.START} -Minutes {minutes}", timeout=120, log=self.log).returncode != 0:
            return "the driver did not start on the box (see orchestrator.log)"
        # Polling starts once the typing time is up: every poll starts PowerShell on the box being measured.
        time.sleep(minutes * 60)
        deadline = time.monotonic() + DRIVER_SLACK_S
        while time.monotonic() < deadline:
            time.sleep(WINDOWS_POLL_S)
            if "True" in ssh_run(self.ssh, f"Test-Path {REMOTE}\\run\\driver.json").stdout:
                break
        # Ends a driver still running past its slack, before its files are copied.
        ssh_run(self.ssh, f"{self.START} -Minutes 0 -Stop", timeout=60, log=self.log)
        return None

    def collect(self) -> None:
        copied = self.out / "_run"
        scp([f"{self.ssh[-1]}:{REMOTE}/run"], str(copied), check=False)
        for entry in copied.iterdir() if copied.is_dir() else []:
            entry.rename(self.out / entry.name)
        shutil.rmtree(copied, ignore_errors=True)


class MacTarget(Target):
    """This Mac. The bundle identity comes from macos/App/Info.plist, through the driver."""

    def package(self, build: dict) -> dict | None:
        return build["files"].get("macos")

    def stage(self, package: dict, plan_path: Path) -> None:
        self.pkg, self.plan_path = package["path"], plan_path

    def install(self, first: bool) -> bool:
        """Uninstall (macos/scripts/install-app.sh), remove the settings domain
        and the user data, install the .pkg into the user's home (no admin
        rights: it enables only CurrentUserHomeDirectory, installer-package.sh),
        then stop the running copy so the next key starts the new one. The
        first install keeps a backup of the maintainer's own settings and data."""
        install_app = str(REPO_ROOT / "macos" / "scripts" / "install-app.sh")
        with self.log.open("a", encoding="utf-8") as out:
            # Stopped and removed before the wipe, so the old process writes nothing in between.
            subprocess.run([install_app, "uninstall"], stdout=out, stderr=out, check=False)
            if first and not self.back_up(out):
                return False
            subprocess.run(["defaults", "delete", mac_driver.BUNDLE_ID], stdout=out, stderr=out, check=False)
            shutil.rmtree(mac_driver.DATA_DIR, ignore_errors=True)
            installed = subprocess.run(["installer", "-pkg", self.pkg, "-target", "CurrentUserHomeDirectory"],
                                       stdout=out, stderr=out, check=False).returncode == 0
            subprocess.run([install_app, "reload"], stdout=out, stderr=out, check=False)
        return installed and mac_driver.APP_PATH.is_dir()

    def back_up(self, out) -> bool:
        backup = self.out / "backup"
        backup.mkdir(parents=True, exist_ok=True)
        has_domain = subprocess.run(["defaults", "read", mac_driver.BUNDLE_ID], capture_output=True, check=False).returncode == 0
        exported = subprocess.run(["defaults", "export", mac_driver.BUNDLE_ID, str(backup / "defaults.plist")],
                                  stdout=out, stderr=out, check=False).returncode == 0
        if has_domain and not exported:
            print("exporting the settings for the backup failed — nothing was wiped", file=out)
            return False
        if mac_driver.DATA_DIR.is_dir():
            shutil.copytree(mac_driver.DATA_DIR, backup / "Application Support", dirs_exist_ok=True)
        return True

    def drive(self, minutes: float) -> str | None:
        driver = [sys.executable, str(REPO_ROOT / "e2e" / "drivers" / "macos" / "soak.py"),
                  "--plan", str(self.plan_path), "--out", str(self.out), "--minutes", str(minutes)]
        with self.log.open("a", encoding="utf-8") as output:
            wait_or_interrupt(subprocess.Popen(driver, stdout=output, stderr=subprocess.STDOUT),
                              minutes * 60 + DRIVER_SLACK_S)
        return None


TARGETS = {**{name: (lambda out, name=name: LinuxTarget(name, out)) for name in LinuxTarget.VMS},
           "windows": WindowsTarget, "macos": MacTarget}
INSTALLER_ROLE = {**{name: vm["installer"] for name, vm in LinuxTarget.VMS.items()}, "windows": "windows", "macos": "macos"}
ALL_TARGETS = list(TARGETS)


def run_target(name: str, build: dict, plan_path: Path, out: Path, minutes: float) -> dict:
    out.mkdir(parents=True, exist_ok=True)
    target = TARGETS[name](out)
    if reason := target.reach():
        return {"skipped": reason}
    package = target.package(build)
    if package is None:
        return {"skipped": f"no {name} installer in {build['label']}"}
    target.stage(package, plan_path)
    if not target.install(first=True):
        return {"skipped": f"installing {Path(package['path']).name} failed (see orchestrator.log)"}
    if reason := target.drive(minutes):
        target.install(first=False)
        return {"skipped": reason}
    target.collect()
    driver_json = out / "driver.json"
    result = json.loads(driver_json.read_text(encoding="utf-8")) if driver_json.exists() else {"aborted": "the driver wrote no driver.json"}
    # Leave the target on a clean copy of the build under test (USER 2026-12-01: no going back to the previous version).
    result["left_clean"] = target.install(first=False)
    return result


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("version", help="beta | <version> (2026.12.0) | main")
    parser.add_argument("--targets", default=",".join(ALL_TARGETS))
    parser.add_argument("--minutes", type=float, default=30)
    parser.add_argument("--seed", type=int, default=None)
    parser.add_argument("--run-dir", type=Path, default=None)
    parser.add_argument("--accept-stale", action="store_true", help="with `main`: test the nightly even if main moved")
    parser.add_argument("--extra-segments", type=Path, default=None,
                        help="JSON list of segments the agent wrote (plan.py step vocabulary), mixed into every target's plan")
    args = parser.parse_args(argv)

    targets = [t.strip() for t in args.targets.split(",") if t.strip()]
    unknown = [t for t in targets if t not in ALL_TARGETS]
    if unknown:
        parser.error(f"unknown target(s) {unknown}; known: {ALL_TARGETS}")
    seed = args.seed if args.seed is not None else random.SystemRandom().randrange(1 << 31)
    stamp = datetime.datetime.now().strftime("%Y%m%d-%H%M")
    run_dir = args.run_dir or REPO_ROOT / "e2e" / "runs" / f"soak-{args.version}-{stamp}"
    run_dir.mkdir(parents=True, exist_ok=True)

    try:
        roles = {INSTALLER_ROLE[t] for t in targets}
        build = fetch.fetch(args.version, run_dir / "artifacts", roles, args.accept_stale)
    except fetch.StaleNightly as stale:
        print(stale)
        return 3
    print(f"testing {build['label']} @ {build['commit']}: {', '.join(Path(f['path']).name for f in build['files'].values())}")

    extra = json.loads(args.extra_segments.read_text(encoding="utf-8")) if args.extra_segments else None
    results: dict[str, dict] = {}
    threads = []
    for name in targets:
        plan_path = run_dir / name / "plan.json"
        plan_path.parent.mkdir(parents=True, exist_ok=True)
        built = planner.build(name, args.minutes, seed, extra)
        plan_path.write_text(json.dumps(built, ensure_ascii=False), encoding="utf-8")

        def work(name: str = name, plan_path: Path = plan_path) -> None:
            try:
                results[name] = run_target(name, build, plan_path, run_dir / name, args.minutes)
            except Exception as error:  # one target's failure never stops the others
                results[name] = {"aborted": f"{type(error).__name__}: {error}"}

        thread = threading.Thread(target=work)
        thread.start()
        threads.append(thread)
    for thread in threads:
        thread.join()

    judged: dict[str, dict | None] = {}
    for name in targets:
        try:
            judged[name] = checks.judge(run_dir / name) if (run_dir / name / "events.jsonl").exists() else None
        except Exception as error:  # the raw run dir stays for a rerun of the checks
            judged[name] = None
            results[name]["judge_error"] = f"{type(error).__name__}: {error}"
    summary = {"build": build, "seed": seed, "minutes": args.minutes, "targets": results, "judged": judged}
    (run_dir / "report.json").write_text(json.dumps(summary, ensure_ascii=False, indent=1), encoding="utf-8")
    (run_dir / "report.md").write_text(report.markdown(summary, run_dir), encoding="utf-8")
    print(f"report: {run_dir / 'report.md'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
