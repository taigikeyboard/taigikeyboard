"""Windows soak driver: plays a soak plan (e2e/soak/plan.py, through
e2e/soak/player.py) against the INSTALLED TSF input method on the
maintainer's Windows box, in a WPF TextBox host (soak_host.ps1).

Must run in the logged-in session, never session 0 (ssh): e2e/soak/run.py
starts it as a scheduled task (`schtasks /IT /RL LIMITED`) under pythonw.exe,
which opens no console to steal focus:

  pythonw <root>\\e2e\\drivers\\windows\\soak.py [--plan <root>\\plan.json] [--out <root>\\run] [--minutes 30]

Keys go through SendInput as US virtual keys (the TIP reads keys on KBDUS,
windows/.../layout_remap.rs), and only while the host window is in the
foreground: every key checks first, so nothing lands in another window.

Writes into --out what player.py writes, plus logs/eventlog.log (Application
log errors and warnings since the start) and logs/crash.log (the faults
naming TaigiKeyboard).
"""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import subprocess
import sys
import time
import traceback
import winreg
from ctypes import wintypes
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "soak"))
import keys  # noqa: E402
import player  # noqa: E402

try:
    from PIL import ImageGrab
except ImportError:  # the run goes on without screenshots; driver.json says so
    ImageGrab = None

HOST_SCRIPT = Path(__file__).with_name("soak_host.ps1")
# The copy run.py makes on the box: <root>/e2e/drivers/windows/soak.py, <root>/plan.json, <root>/run/.
# Defaults keep the scheduled task's command line short (schtasks /TR holds 261 characters).
ROOT = Path(__file__).resolve().parents[3]
SETTINGS_PATH = Path(os.environ["APPDATA"]) / "TaigiKeyboard" / "settings.json"
INSTALL_DIR = Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "TaigiKeyboard"
# windows/crates/taigi-windows-tsf/src/guids.rs
CLSID_TEXT_SERVICE = "{32C28A51-8939-4C8F-8F29-037F9FD3CF0A}"
GUID_PROFILE = "{DCC522F5-B3FC-4D81-98DD-E4E0FD965DC8}"
LANGID_ZH_TW = 0x0404
TF_PROFILETYPE_INPUTPROCESSOR, TF_PROFILETYPE_KEYBOARDLAYOUT = 1, 2
TF_IPPMF_FORSESSION = 0x20000000
CLSID_PROFILE_MGR = "{33C53A50-F456-4884-B049-85FD643ECFED}"
IID_PROFILE_MGR = "{71C6E74C-0F28-11D8-A82A-00065B84435C}"
# activate_profile arguments for this TIP.
OUR_TIP = (TF_PROFILETYPE_INPUTPROCESSOR, LANGID_ZH_TW, CLSID_TEXT_SERVICE, GUID_PROFILE, 0)
CREATE_NO_WINDOW = 0x08000000
# Sampled processes are looked up again every RESCAN_EVERY samples, or when one went away.
RESCAN_EVERY = 5
STARTUP_TIMEOUT_S = 30
COMMAND_TIMEOUT_S = 5
# Sampled besides the two hosts (the DLL runs inside them): the settings app and the TSF manager.
WATCHED_EXES = ("TaigiKeyboardSettings.exe", "ctfmon.exe")

VK = {"enter": 0x0D, "space": 0x20, "backspace": 0x08, "escape": 0x1B, "tab": 0x09, "capslock": 0x14,
      "left": 0x25, "up": 0x26, "right": 0x27, "down": 0x28, "home": 0x24, "end": 0x23,
      "ctrl": 0x11, "alt": 0x12, "shift": 0x10}
EXTENDED = {0x23, 0x24, 0x25, 0x26, 0x27, 0x28}
# The US (KBDUS) key of every unshifted printable character the plans type: a
# letter's or digit's virtual key is its uppercase code; punctuation uses the
# OEM keys. Shifted characters go through keys.us_base.
US_PUNCTUATION = {"`": 0xC0, "-": 0xBD, "=": 0xBB, "[": 0xDB, "]": 0xDD, "\\": 0xDC, ";": 0xBA, "'": 0xDE,
                  ",": 0xBC, ".": 0xBE, "/": 0xBF, " ": 0x20}

user32, kernel32, ole32 = ctypes.windll.user32, ctypes.windll.kernel32, ctypes.windll.ole32
ctypes.windll.shcore.SetProcessDpiAwareness(2)


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [("wVk", wintypes.WORD), ("wScan", wintypes.WORD), ("dwFlags", wintypes.DWORD),
                ("time", wintypes.DWORD), ("dwExtraInfo", ctypes.c_size_t)]


class INPUT(ctypes.Structure):
    class _Union(ctypes.Union):
        # MOUSEINPUT is the union's largest member; padding to its size keeps sizeof(INPUT) right.
        _fields_ = [("ki", KEYBDINPUT), ("padding", ctypes.c_byte * 32)]

    _fields_ = [("type", wintypes.DWORD), ("u", _Union)]


class GUID(ctypes.Structure):
    _fields_ = [("a", ctypes.c_ulong), ("b", ctypes.c_ushort), ("c", ctypes.c_ushort), ("d", ctypes.c_ubyte * 8)]


class PROCESS_MEMORY_COUNTERS(ctypes.Structure):
    _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD)] + [
        (name, ctypes.c_size_t) for name in ("PeakWorkingSetSize", "WorkingSetSize", "QuotaPeakPagedPoolUsage",
                                             "QuotaPagedPoolUsage", "QuotaPeakNonPagedPoolUsage",
                                             "QuotaNonPagedPoolUsage", "PagefileUsage", "PeakPagefileUsage")]


def guid(text: str) -> GUID:
    value = GUID()
    ole32.CLSIDFromString(ctypes.c_wchar_p(text), ctypes.byref(value))
    return value


def us_key(character: str) -> tuple[int, bool]:
    """(virtual key, needs Shift) on the US layout."""
    base, shifted = keys.us_base(character)
    if base.isascii() and base.isalnum():
        return ord(base.upper()), shifted
    if base in US_PUNCTUATION:
        return US_PUNCTUATION[base], shifted
    raise player.StepError(f"no US key types {character!r}")


def send_key(vk: int, up: bool) -> None:
    flags = (2 if up else 0) | (1 if vk in EXTENDED else 0)
    event = INPUT(type=1)
    event.u.ki = KEYBDINPUT(vk, user32.MapVirtualKeyW(vk, 0), flags, 0, 0)
    if user32.SendInput(1, ctypes.byref(event), ctypes.sizeof(INPUT)) != 1:
        raise player.StepError(f"SendInput refused virtual key {vk:#x}")


def foreground_pid() -> int:
    pid = wintypes.DWORD()
    user32.GetWindowThreadProcessId(user32.GetForegroundWindow(), ctypes.byref(pid))
    return pid.value


def window_of(pid: int, title: str) -> int | None:
    found: list[int] = []

    def visit(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        buffer = ctypes.create_unicode_buffer(256)
        user32.GetWindowTextW(hwnd, buffer, 256)
        if owner.value == pid and buffer.value == title and user32.IsWindowVisible(hwnd):
            found.append(hwnd)
        return True

    user32.EnumWindows(ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)(visit), 0)
    return found[0] if found else None


def bring_to_front(hwnd: int) -> None:
    """SetForegroundWindow from a background process needs the foreground thread's input attached."""
    foreground_thread = user32.GetWindowThreadProcessId(user32.GetForegroundWindow(), None)
    me = kernel32.GetCurrentThreadId()
    user32.AttachThreadInput(me, foreground_thread, True)
    user32.ShowWindow(hwnd, 5)
    user32.BringWindowToTop(hwnd)
    user32.SetForegroundWindow(hwnd)
    user32.AttachThreadInput(me, foreground_thread, False)


def activate_profile(profile_type: int, langid: int, clsid: str | None, profile: str | None, hkl: int) -> int:
    """ITfInputProcessorProfileMgr::ActivateProfile for the session (vtable slot 3)."""
    ole32.CoInitialize(None)
    manager = ctypes.c_void_p()
    hr = ole32.CoCreateInstance(ctypes.byref(guid(CLSID_PROFILE_MGR)), None, 1,
                                ctypes.byref(guid(IID_PROFILE_MGR)), ctypes.byref(manager))
    if hr != 0:
        raise player.StepError(f"creating ITfInputProcessorProfileMgr failed: hr={hr & 0xFFFFFFFF:#x}")
    vtable = ctypes.cast(ctypes.cast(manager, ctypes.POINTER(ctypes.c_void_p))[0], ctypes.POINTER(ctypes.c_void_p))
    prototype = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, wintypes.DWORD, wintypes.WORD,
                                   ctypes.POINTER(GUID), ctypes.POINTER(GUID), ctypes.c_void_p, wintypes.DWORD)
    null = GUID()
    return prototype(vtable[3])(manager, profile_type, langid, ctypes.byref(guid(clsid) if clsid else null),
                                ctypes.byref(guid(profile) if profile else null), ctypes.c_void_p(hkl), TF_IPPMF_FORSESSION) & 0xFFFFFFFF


def other_input_method() -> tuple | None:
    """The first input method in the user's language list that is not ours, as
    activate_profile arguments: a TIP (`0404:{CLSID}{PROFILE}`) or a keyboard
    layout (`0409:00000409`, HKL = layout id in the high word, language in the low)."""
    listed = subprocess.run(["powershell", "-NoProfile", "-Command",
                             "Get-WinUserLanguageList | ForEach-Object { $_.InputMethodTips }"],
                            capture_output=True, text=True, check=False, creationflags=CREATE_NO_WINDOW).stdout.split()
    for tip in listed:
        language, _, rest = tip.partition(":")
        if CLSID_TEXT_SERVICE.upper() in rest.upper():
            continue
        if rest.startswith("{"):
            clsid, profile = "{" + rest[1:].split("}{")[0] + "}", "{" + rest.split("}{")[1]
            return TF_PROFILETYPE_INPUTPROCESSOR, int(language, 16), clsid, profile, 0
        return TF_PROFILETYPE_KEYBOARDLAYOUT, int(language, 16), None, None, (int(rest, 16) << 16) | int(language, 16)
    return None


def process_name(pid: int) -> str:
    handle = kernel32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not handle:
        return ""
    try:
        buffer = ctypes.create_unicode_buffer(1024)
        size = wintypes.DWORD(1024)
        return Path(buffer.value).name if kernel32.QueryFullProcessImageNameW(handle, 0, buffer, ctypes.byref(size)) else ""
    finally:
        kernel32.CloseHandle(handle)


def process_usage(pid: int) -> tuple[float, int] | None:
    """(CPU seconds, working set KB), or None once the process is gone."""
    handle = kernel32.OpenProcess(0x1000 | 0x0010, False, pid)  # QUERY_LIMITED_INFORMATION | VM_READ
    if not handle:
        return None
    try:
        created, exited, kernel, user = (wintypes.FILETIME() for _ in range(4))
        if not kernel32.GetProcessTimes(handle, ctypes.byref(created), ctypes.byref(exited), ctypes.byref(kernel), ctypes.byref(user)):
            return None
        counters = PROCESS_MEMORY_COUNTERS(cb=ctypes.sizeof(PROCESS_MEMORY_COUNTERS))
        ctypes.windll.psapi.GetProcessMemoryInfo(handle, ctypes.byref(counters), counters.cb)
        ticks = sum((t.dwHighDateTime << 32) | t.dwLowDateTime for t in (kernel, user))
        return ticks / 1e7, counters.WorkingSetSize // 1024
    finally:
        kernel32.CloseHandle(handle)


def all_pids() -> list[int]:
    pids = (wintypes.DWORD * 4096)()
    returned = wintypes.DWORD()
    ctypes.windll.psapi.EnumProcesses(ctypes.byref(pids), ctypes.sizeof(pids), ctypes.byref(returned))
    return list(pids[: returned.value // ctypes.sizeof(wintypes.DWORD)])


class Host:
    """One soak_host.ps1 window, talked to through its state / command files."""

    def __init__(self, folder: Path, title: str) -> None:
        self.title = title
        self.state_path = folder / f"{title}.state.json"
        self.command_path = folder / f"{title}.cmd"
        self.sequence = 0
        self.state_path.unlink(missing_ok=True)
        self.process = subprocess.Popen(
            ["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", str(HOST_SCRIPT), str(folder), title],
            creationflags=CREATE_NO_WINDOW)
        deadline = time.monotonic() + STARTUP_TIMEOUT_S
        while not self.state_path.exists() or not window_of(self.process.pid, title):
            if time.monotonic() > deadline or self.process.poll() is not None:
                raise player.StepError(f"the {title} window never came up")
            time.sleep(0.2)
        self.hwnd = window_of(self.process.pid, title)

    def state(self) -> dict:
        deadline = time.monotonic() + COMMAND_TIMEOUT_S
        while True:
            if self.process.poll() is not None:
                raise player.StepError(f"the {self.title} host exited (code {self.process.returncode}) — a crash in the input method?")
            try:
                return json.loads(self.state_path.read_text(encoding="utf-8"))
            except (OSError, ValueError):
                # Caught between the host's write and rename.
                if time.monotonic() > deadline:
                    raise player.StepError(f"the {self.title} host's state file stayed unreadable") from None
                time.sleep(0.01)

    def command(self, text: str) -> None:
        self.sequence += 1
        temporary = self.command_path.with_suffix(".tmp")
        temporary.write_text(f"{self.sequence} {text}", encoding="utf-8")
        os.replace(temporary, self.command_path)
        deadline = time.monotonic() + COMMAND_TIMEOUT_S
        while self.state().get("ack") != self.sequence:
            if time.monotonic() > deadline:
                raise player.StepError(f"the {self.title} host did not run {text!r}")
            time.sleep(0.015)


class WindowsBackend:
    remaps_keyboard_layout = True

    def __init__(self, out: Path) -> None:
        self.out = out
        self.folder = out / "hosts"
        self.started = time.time()
        self.write_settings = player.JsonSettings(SETTINGS_PATH).write_values
        self.watched: list[tuple[str, int]] = []
        self.samples_taken = 0
        (out / "logs").mkdir(parents=True, exist_ok=True)
        self.folder.mkdir(parents=True, exist_ok=True)

    def start(self) -> None:
        registered = self.registered_dll()
        if Path(registered).parent.resolve() != INSTALL_DIR.resolve():
            raise player.StepError(f"the TIP is registered from {registered}, not the installed {INSTALL_DIR} — "
                                   "a dev registration would test the wrong binary")
        self.other_method = other_input_method()
        self.other = Host(self.folder, "soakother")
        self.host = Host(self.folder, "soakhost")
        self.refocus()
        result = activate_profile(*OUR_TIP)
        if result != 0:
            raise player.StepError(f"activating the TIP failed: hr={result:#x}")

    def stop(self) -> None:
        for host in (getattr(self, "host", None), getattr(self, "other", None)):
            if host and host.process.poll() is None:
                host.process.kill()
        self.write_event_log()

    # --- keys, only into our own window ---

    def guard(self) -> None:
        if foreground_pid() != self.host.process.pid:
            self.refocus()
            if foreground_pid() != self.host.process.pid:
                raise player.StepError(f"the foreground window is pid {foreground_pid()}, not the soak host")

    def key(self, vk: int, mods: tuple[int, ...] = ()) -> None:
        held: list[int] = []
        try:
            for mod in mods:
                self.guard()
                send_key(mod, False)
                held.append(mod)
            self.guard()
            send_key(vk, False)
            time.sleep(0.01)
            send_key(vk, True)
        finally:
            # A modifier left down would type into whatever has focus next.
            for mod in reversed(held):
                send_key(mod, True)

    def tap(self, wait_s: float, character: str) -> None:
        time.sleep(wait_s)
        vk, shift = us_key(character)
        self.key(vk, (VK["shift"],) if shift else ())

    def press(self, name: str, shift: bool) -> None:
        self.key(VK[name], (VK["shift"],) if shift else ())

    def chord(self, mods: list[str], key: str) -> None:
        vk = VK.get(key) or us_key(key)[0]
        self.key(vk, tuple(VK[mod] for mod in mods))

    # --- the host field ---

    def state(self) -> dict:
        return self.host.state()

    def clear(self) -> None:
        self.host.command("clear")

    def refocus(self) -> None:
        bring_to_front(self.host.hwnd)
        self.host.command("present")

    def move(self, at: str) -> bool:
        self.host.command(f"move {at}")
        return True

    def away(self, kind: str) -> None:
        if kind == "ime":
            # To another input method of the user's and back to the TIP, as a language-bar switch does.
            if self.other_method is None:
                raise player.StepError("no other input method in the box's language list to switch to")
            result = activate_profile(*self.other_method)
            if result != 0:
                raise player.StepError(f"switching to {self.other_method} failed: hr={result:#x}")
            time.sleep(0.5)
            result = activate_profile(*OUR_TIP)
            if result != 0:
                raise player.StepError(f"switching back to the TIP failed: hr={result:#x}")
            return
        bring_to_front(self.other.hwnd)
        deadline = time.monotonic() + 2
        while foreground_pid() != self.other.process.pid and time.monotonic() < deadline:
            time.sleep(0.05)
        self.refocus()

    def screenshot(self, path: Path) -> None:
        if ImageGrab is not None:
            # Fast PNG compression: the encode shares the interpreter with the typing loop.
            ImageGrab.grab(all_screens=True).save(path, compress_level=1)

    def processes(self) -> list[tuple[str, int, float, int]]:
        if self.samples_taken % RESCAN_EVERY == 0:
            self.watched = [("soakhost (TaigiKeyboard.dll)", self.host.process.pid)]
            self.watched += [(name, pid) for pid in all_pids() if (name := process_name(pid)) in WATCHED_EXES]
        self.samples_taken += 1
        found = []
        for name, pid in self.watched:
            usage = process_usage(pid)
            if usage is None:
                self.samples_taken = 0
                continue
            found.append((name, pid, *usage))
        return found

    # --- what was tested, what happened ---

    @staticmethod
    def registered_dll() -> str:
        try:
            with winreg.OpenKey(winreg.HKEY_CLASSES_ROOT, rf"CLSID\{CLSID_TEXT_SERVICE}\InprocServer32") as key:
                return winreg.QueryValueEx(key, "")[0]
        except OSError:
            return "(not registered)"

    def describe(self) -> dict:
        version = subprocess.run(
            ["powershell", "-NoProfile", "-Command", f"(Get-Item '{INSTALL_DIR / 'TaigiKeyboard.dll'}').VersionInfo.ProductVersion"],
            capture_output=True, text=True, check=False, creationflags=CREATE_NO_WINDOW).stdout.strip()
        return {"installed": version, "registered": self.registered_dll(), "screenshots": ImageGrab is not None}

    def write_event_log(self) -> None:
        since = time.strftime("%Y-%m-%dT%H:%M:%S", time.localtime(self.started))
        script = (f"Get-WinEvent -FilterHashtable @{{LogName='Application'; Level=1,2,3; StartTime=[datetime]'{since}'}} -EA 0 | "
                  "ForEach-Object { \"$($_.TimeCreated.ToString('s')) $($_.ProviderName) $($_.Id): $($_.Message -replace '\\s+',' ')\" }")
        listed = subprocess.run(["powershell", "-NoProfile", "-Command", script], capture_output=True, text=True,
                                encoding="mbcs", errors="replace", check=False,
                                creationflags=CREATE_NO_WINDOW).stdout.splitlines()
        # A fault naming the DLL is a crash (crash.log, every line a failure); the rest is filtered by checks.py.
        crashes = [line for line in listed if "Application Error" in line and "TaigiKeyboard" in line]
        (self.out / "logs" / "crash.log").write_text("\n".join(crashes) + "\n", encoding="utf-8")
        (self.out / "logs" / "eventlog.log").write_text("\n".join(line for line in listed if line not in crashes) + "\n",
                                                        encoding="utf-8")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--plan", type=Path, default=ROOT / "plan.json")
    parser.add_argument("--out", type=Path, default=ROOT / "run")
    parser.add_argument("--minutes", type=float, default=None, help="default: the plan's")
    args = parser.parse_args(argv)
    args.out.mkdir(parents=True, exist_ok=True)
    # The orchestrator's proof that the scheduled task really started the driver.
    (args.out / "started").write_text(str(os.getpid()), encoding="utf-8")
    try:
        plan = json.loads(args.plan.read_text(encoding="utf-8"))
        minutes = args.minutes if args.minutes is not None else plan["minutes"]
        player.run(WindowsBackend(args.out), plan, minutes, args.out)
    except Exception as error:  # pythonw has no console: whatever happens lands in driver.json
        (args.out / "driver.json").write_text(json.dumps({"aborted": f"{type(error).__name__}: {error}",
                                                          "traceback": traceback.format_exc()}), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
