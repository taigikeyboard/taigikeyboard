"""Plays a soak plan (plan.py) on the target machine through a platform
backend, while sampling CPU / RSS. Shared by every driver
(e2e/drivers/<platform>/soak.py), which supplies the backend: how a key is
pressed, how the host field is read, which processes are the input method.

Runs on the target, stdlib only, next to keys.py. A driver calls `run`:

  summary = player.run(backend, plan, minutes, out)

Writes into `out`: events.jsonl (`segment`, `window`, `error`, `read`),
samples.csv, shots/ (through the backend), driver.json (the summary).
"""

from __future__ import annotations

import csv
import json
import os
import subprocess
import threading
import time
import traceback
from pathlib import Path
from typing import Protocol

import keys

READ_TIMEOUT_S, READ_SETTLE_S = 2.0, 0.25
# Continuous input commits one word per confirm; a long composition runs to ~48 syllables.
DRAIN_LIMIT = 60
# How long a confirm may take to change the composition before the next press.
CHANGE_TIMEOUT_S = 1.0
FOCUS_RECOVERY_TRIES = 3
REFOCUS_TIMEOUT_S = 1.0
SAMPLE_INTERVAL_S = 2.0
# The input method reloads settings on its own schedule and reports nothing to wait on.
SETTINGS_SETTLE_S = 0.3


class StepError(Exception):
    """A step could not be played; the run stops and the summary says why."""


class Backend(Protocol):
    """What a platform driver provides. `state()` answers {text: committed
    text, preedit: the open composition, focused: whether the host field has
    keyboard focus}; key methods raise StepError when they cannot be sent."""

    # Windows and macOS read `keyboardLayout` and remap keys; Linux follows the session layout.
    remaps_keyboard_layout: bool

    def start(self) -> None: ...
    def write_settings(self, values: dict) -> None: ...  # value None = remove the key (= its default)
    def stop(self) -> None: ...
    def state(self) -> dict: ...
    def clear(self) -> None: ...
    def refocus(self) -> None: ...
    def tap(self, wait_s: float, character: str) -> None: ...
    def press(self, name: str, shift: bool) -> None: ...
    def chord(self, mods: list[str], key: str) -> None: ...
    def move(self, at: str) -> bool: ...
    def away(self, kind: str) -> None: ...
    def screenshot(self, path: Path) -> None: ...  # returns once the picture is taken
    def processes(self) -> list[tuple[str, int, float, int]]: ...  # (name, pid, cpu_seconds, rss_kb)
    def describe(self) -> dict: ...  # installed version and anything else for driver.json


class LineHost:
    """A host window process that answers one JSON line per command line on
    its stdin (the Linux and macOS hosts); an answer with `error` raises."""

    def __init__(self, argv: list[str], env: dict | None = None) -> None:
        self.process = subprocess.Popen(argv, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.DEVNULL, text=True)

    def ask(self, command: str) -> dict:
        if self.process.poll() is not None:
            raise StepError(f"the soak host exited (code {self.process.returncode}) — a crash in the input method?")
        self.process.stdin.write(command + "\n")
        self.process.stdin.flush()
        answer = json.loads(self.process.stdout.readline() or "{}")
        if "error" in answer:
            raise StepError(f"soak host: {answer['error']} ({command!r})")
        return answer

    def close(self) -> None:
        if self.process.poll() is None:
            self.process.stdin.close()
            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()


class JsonSettings:
    """settings.json read-merge-write with the revision raised every time
    (desktop/crates/taigi-desktop-core/src/settings/document.rs: the
    revision is what the input method compares before reloading) — the
    Windows and Linux backends' `write_settings`."""

    def __init__(self, path: Path) -> None:
        self.path = path

    def read(self) -> dict:
        try:
            return json.loads(self.path.read_text(encoding="utf-8-sig"))
        except (OSError, ValueError):
            return {}

    def write_values(self, values: dict) -> None:
        document = self.read()
        merged = document.setdefault("values", {})
        for key, value in values.items():
            if value is None:
                merged.pop(key, None)
            else:
                merged[key] = value
        document["revision"] = int(document.get("revision", 0)) + 1
        self.path.parent.mkdir(parents=True, exist_ok=True)
        temporary = self.path.with_suffix(".soak-tmp")
        temporary.write_text(json.dumps(document, ensure_ascii=False), encoding="utf-8")
        os.replace(temporary, self.path)


class Monitor(threading.Thread):
    """Samples the backend's processes into samples.csv; the player sets
    `phase` to `idle` during planned pauses."""

    def __init__(self, backend: Backend, path: Path) -> None:
        super().__init__(daemon=True)
        self.backend = backend
        self.path = path
        self.phase = "typing"
        self.stopping = threading.Event()
        self.previous: dict[int, tuple[float, float]] = {}

    def run(self) -> None:
        start = time.monotonic()
        with self.path.open("w", newline="", encoding="utf-8") as out:
            writer = csv.writer(out)
            writer.writerow(["time", "phase", "process", "pid", "cpu_pct", "rss_kb"])
            while not self.stopping.wait(SAMPLE_INTERVAL_S):
                now = time.monotonic()
                for name, pid, cpu_seconds, rss_kb in self.backend.processes():
                    before = self.previous.get(pid)
                    self.previous[pid] = (now, cpu_seconds)
                    cpu_pct = 0.0 if before is None else 100.0 * (cpu_seconds - before[1]) / max(now - before[0], 1e-6)
                    writer.writerow([f"{now - start:.1f}", self.phase, name, pid, f"{cpu_pct:.1f}", rss_kb])
                out.flush()


class Player:
    def __init__(self, backend: Backend, out: Path) -> None:
        self.backend = backend
        self.out = out
        self.monitor = Monitor(backend, out / "samples.csv")
        self.events = (out / "events.jsonl").open("a", encoding="utf-8")
        self.caps_lock_on = False
        # What the keys are read in now: the segment's settings, tracked for the remap.
        self.input_mode, self.keyboard_layout = "tl", "qwerty"

    def log(self, event: dict) -> None:
        self.events.write(json.dumps({"time": round(time.time(), 2), **event}, ensure_ascii=False) + "\n")
        self.events.flush()

    def ensure_focus(self, state: dict | None = None) -> None:
        """Keys go only to our own field: refocus it, or stop the run.
        `state` = a state just read, saving a round trip."""
        if (state or self.backend.state()).get("focused"):
            return
        for _ in range(FOCUS_RECOVERY_TRIES):
            self.backend.refocus()
            deadline = time.monotonic() + REFOCUS_TIMEOUT_S
            while time.monotonic() < deadline:
                if self.backend.state().get("focused"):
                    return
                time.sleep(0.05)
        raise StepError("the soak host window lost keyboard focus and could not get it back")

    def physical(self, characters: str) -> str:
        if not self.backend.remaps_keyboard_layout or self.input_mode == "tps":
            return characters
        return keys.physical_keys(characters, self.keyboard_layout)

    def play(self, step: dict, where: dict) -> None:
        kind = step["t"]
        if kind in ("text", "key", "chord"):
            self.ensure_focus()
        if kind == "text":
            for character, gap_ms in zip(self.physical(step["keys"]), step["gaps_ms"]):
                self.backend.tap(gap_ms / 1000, character)
        elif kind == "key":
            self.backend.press(step["name"], step.get("shift", False))
            if step["name"] == "capslock":
                self.caps_lock_on = not self.caps_lock_on
        elif kind == "chord":
            # The TIP reads a chord at the layout's position too (windows/.../preserved_keys.rs),
            # unless the plan marks it a key-code chord (macOS Carbon hotkeys).
            key = self.physical(step["key"]) if step.get("positional", True) else step["key"]
            self.backend.chord(step["mods"], key)
            self.input_mode = step.get("mode_after", self.input_mode)
        elif kind == "pause":
            self.monitor.phase = "idle"
            time.sleep(step["ms"] / 1000)
            self.monitor.phase = "typing"
        elif kind == "settings":
            self.backend.write_settings(step["values"])
            self.input_mode = step["values"].get("inputMode", self.input_mode)
            self.keyboard_layout = step["values"].get("keyboardLayout", self.keyboard_layout)
            time.sleep(SETTINGS_SETTLE_S)
        elif kind == "window":
            self.log({"t": "window", "at": step["at"], "moved": self.backend.move(step["at"]), **where})
        elif kind == "away":
            self.backend.away(step["kind"])
            self.ensure_focus()
        elif kind == "read":
            self.read(step, where)

    def press_and_wait(self, name: str, shift: bool, timeout_s: float, before: dict | None = None) -> int | None:
        """Press one key; ms until the field or the composition changed, or None.
        `before` = a state just read, saving a round trip."""
        before = before or self.backend.state()
        self.ensure_focus(before)
        start = time.monotonic()
        self.backend.press(name, shift)
        while time.monotonic() - start < timeout_s:
            now = self.backend.state()
            if (now.get("text"), now.get("preedit")) != (before.get("text"), before.get("preedit")):
                return round((time.monotonic() - start) * 1000)
            time.sleep(0.02)
        return None

    def drain(self, key: str) -> int:
        """Confirm word by word until no composition is left — each press only
        after the previous one changed it, so none lands on an empty one."""
        presses = 0
        while (state := self.backend.state()).get("preedit") and presses < DRAIN_LIMIT:
            self.press_and_wait(key, False, CHANGE_TIMEOUT_S, state)
            presses += 1
        return presses

    def read(self, step: dict, where: dict) -> None:
        latency = None
        # The composition with its candidate window, just before it is committed.
        self.screenshot(self.out / "shots" / f"s{where['segment']}-c{where['clause']}.png")
        if step.get("press"):
            press = step["press"]
            latency = self.press_and_wait(press["name"], press.get("shift", False), READ_TIMEOUT_S)
        presses = self.drain(step["drain"]) if step.get("drain") else 0
        if step.get("then"):
            self.ensure_focus()
            self.backend.press(step["then"], False)
        time.sleep(READ_SETTLE_S)  # a late second commit would land here
        state = self.backend.state()
        self.log({"t": "read", **where, "text": state.get("text", ""), "preedit": state.get("preedit", ""),
                  "latency_ms": latency, "drain_presses": presses, "check": step["check"]})
        self.backend.clear()

    def play_plan(self, plan: dict, minutes: float) -> dict:
        deadline = time.monotonic() + minutes * 60
        done = {"segments": 0, "clauses": 0, "keys": 0}
        for segment in plan["segments"]:
            if time.monotonic() >= deadline:
                break
            self.log({"t": "segment", "segment": segment["id"], "combo": segment["combo"]})
            for step in segment["settings"]:
                self.play(step, {"segment": segment["id"]})
            for clause_index, clause in enumerate(segment["clauses"]):
                if time.monotonic() >= deadline:
                    break
                for step_index, step in enumerate(clause["steps"]):
                    where = {"segment": segment["id"], "clause": clause_index, "step": step_index}
                    try:
                        self.play(step, where)
                    except StepError as error:
                        self.log({"t": "error", **where, "error": str(error)})
                        raise
                    done["keys"] += len(step.get("keys", "")) + (step["t"] in ("key", "chord"))
                done["clauses"] += 1
            done["segments"] += 1
        return done

    def screenshot(self, path: Path) -> None:
        """Taken before the commit key and waited for: the candidate window
        closes on that key, and a screenshot tool takes a few hundred ms to
        start. A shot that fails is a missing PNG, never a failed run."""
        try:
            self.backend.screenshot(path)
        except Exception:
            pass

    def close(self) -> None:
        if self.caps_lock_on:
            self.backend.press("capslock", False)
        self.events.close()


def run(backend: Backend, plan: dict, minutes: float, out: Path) -> dict:
    """Start the backend, play the plan until `minutes` pass, stop, and write
    driver.json; every failure ends up in the summary, never as an exception."""
    (out / "shots").mkdir(parents=True, exist_ok=True)
    player = Player(backend, out)
    started = time.time()
    summary: dict = {"seed": plan["seed"], "minutes": minutes}
    try:
        backend.start()
        summary.update(backend.describe())
        player.monitor.start()
        summary["done"] = player.play_plan(plan, minutes)
    except StepError as error:
        summary["aborted"] = str(error)
    except Exception as error:  # a harness bug: keep its traceback in the summary
        summary["aborted"] = f"{type(error).__name__}: {error}"
        summary["traceback"] = traceback.format_exc()
    finally:
        player.monitor.stopping.set()
        for cleanup in (player.close, backend.stop):
            try:
                cleanup()
            except Exception as error:
                summary.setdefault("cleanup_errors", []).append(f"{type(error).__name__}: {error}")
        summary["elapsed_s"] = round(time.time() - started)
        (out / "driver.json").write_text(json.dumps(summary, ensure_ascii=False), encoding="utf-8")
    return summary
