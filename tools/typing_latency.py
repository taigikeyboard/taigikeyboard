#!/usr/bin/env python3
"""Typing latency of this tree against RIME's.

Types the same keys ROUNDS times on one platform, each round into fresh user
data, and each key keeps its fastest round, which drops interruptions by the
rest of the machine. PLATFORM picks the key path and where it runs:

  desktop  desktop/crates/taigi-desktop-soak/tests/typing_latency.rs, here
  ios      engine/dispatch/tests/typing_latency.rs, in an iPhone simulator
  android  the same test, in the emulator or phone `adb` is connected to
  web      web/scripts/typing-latency.mjs, in Node

Those time the engine alone. Three more time a key until the screen is drawn:

  macos-ui  macos/Tests/TaigiInputMethodCoreTests/TypingLatencyTests.swift, here,
            over the engine archive `make macos-libs` built
  ios-ui    ios/TaigiKeyboardTests/TypingLatencyTests.swift, in an iPhone
            simulator, over the engine `make ios-libs` built
  web-ui    web/scripts/typing-latency-ui.mjs, in Chromium

Two measure what the limits come from, RIME, as tools/rime_baseline/build.sh
built it in desktop/target/rime, and hold it to none:

  rime     tools/rime_baseline/main.c, its engine
  rime-ui  web/scripts/typing-latency-rime.mjs, its page in Chromium

The report marks a keystroke group's p95 or slowest key, or the engine's
startup, CPU or memory, that is over its limit by more than the error of the
measurement (TOLERANCE in typing_latency_report.py); the web version and the iOS keyboard have none.
It is for reference: only a measurement that cannot be made fails (exit 1). A
result over a limit is measured for a second batch of rounds first, so one slow
spell of the machine does not show. Memory counts at its highest round, so there it cannot help.

What it does not time: docs/architecture/typing-latency.md § Not covered.
Used by .github/workflows/typing-latency.yml; locally `make typing-latency`.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from collections.abc import Callable, Iterator
from dataclasses import dataclass
from pathlib import Path

import typing_latency_report

REPO_ROOT = Path(__file__).resolve().parents[1]
RIME = REPO_ROOT / "desktop" / "target" / "rime"
KEYS = REPO_ROOT / "desktop" / "crates" / "taigi-desktop-soak" / "tests" / "typing_latency_keys.json"
DICTIONARIES = REPO_ROOT / "assets" / "dictionaries"
# A fast typist; the CPU share is reported at this speed.
FAST_KEYS_PER_SECOND = 10
# One round: writes the result of `typing_latency` to the path it is given.
Round = Callable[[Path], None]

# What a result is marked against: RIME's own times, the middle of nine
# results on hosted Linux runners (docs/architecture/typing-latency.md § The limits). Only a new
# measurement of RIME changes them.
ENGINE_MS = {"p95": 5.6, "max": 13.8}
UI_MS = {"p95": 17.6, "max": 30.3}
RESOURCES = {"startup_ms": 41.0, "cpu_percent": 2.4, "memory_mb": 49.0}

TEST_ARGUMENTS = ["--ignored", "--exact", "typing_latency"]


def run(command: list[str | Path], **environment: str) -> str:
    done = subprocess.run([str(part) for part in command], capture_output=True, encoding="utf-8",
                          errors="replace", env={**os.environ, **environment}, check=False)
    if done.returncode != 0:
        raise SystemExit(f"{command[0]} failed:\n{done.stdout}{done.stderr}")
    return done.stdout


def clean_up(command: list[str]) -> None:
    """Never raises: what failed before it is the error to report."""
    subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)


def build_test(workspace: str, package: str, target: str | None = None, **environment: str) -> Path:
    """The release-mode `typing_latency` test binary of `package`."""
    lines = subprocess.run(
        ["cargo", "test", "--release", "-p", package, *(["--target", target] if target else []),
         "--test", "typing_latency", "--no-run", "--message-format=json-render-diagnostics"],
        check=True, stdout=subprocess.PIPE, encoding="utf-8", cwd=REPO_ROOT / workspace,
        env={**os.environ, **environment}).stdout.splitlines()
    messages = [json.loads(line) for line in lines if line.startswith("{")]
    binaries = [m["executable"] for m in messages
                if m.get("reason") == "compiler-artifact" and m["target"]["name"] == "typing_latency" and m.get("executable")]
    return Path(binaries[-1])


@contextlib.contextmanager
def desktop() -> Iterator[Round]:
    binary = build_test("desktop", "taigi-desktop-soak")
    yield lambda out: run([binary, *TEST_ARGUMENTS], TAIGI_LATENCY_OUT=str(out))


@contextlib.contextmanager
def simulator() -> Iterator[str]:
    """The identifier of a booted iPhone simulator."""
    devices = json.loads(run(["xcrun", "simctl", "list", "devices", "available", "-j"]))["devices"]
    iphones = [device for runtime, found in sorted(devices.items()) if "SimRuntime.iOS" in runtime
               for device in found if "iPhone" in device["name"]]
    if not iphones:
        raise SystemExit("no iPhone simulator is installed")
    device = next((device for device in iphones if device["state"] == "Booted"), iphones[-1])
    was_booted = device["state"] == "Booted"
    if not was_booted:
        run(["xcrun", "simctl", "boot", device["udid"]])
    try:
        run(["xcrun", "simctl", "bootstatus", device["udid"]])
        yield device["udid"]
    finally:
        if not was_booted:
            clean_up(["xcrun", "simctl", "shutdown", device["udid"]])


@contextlib.contextmanager
def ios() -> Iterator[Round]:
    binary = build_test("engine", "dispatch", "aarch64-apple-ios-sim")
    with simulator() as device:
        # A simulator process sees the Mac's own files.
        yield lambda out: run(["xcrun", "simctl", "spawn", device, binary, *TEST_ARGUMENTS],
                              SIMCTL_CHILD_TAIGI_LATENCY_OUT=str(out), SIMCTL_CHILD_TAIGI_LATENCY_DICTIONARIES=str(DICTIONARIES))


@contextlib.contextmanager
def ios_ui() -> Iterator[Round]:
    with simulator() as device:
        # Release, as the app ships; `@testable` needs the flag there.
        xcodebuild = ["xcodebuild", "-project", REPO_ROOT / "ios" / "TaigiKeyboard.xcodeproj", "-scheme", "TaigiKeyboardTests",
                      "-configuration", "Release", "-destination", f"platform=iOS Simulator,id={device}",
                      "-derivedDataPath", REPO_ROOT / "ios" / "build" / "typing-latency"]
        run([*xcodebuild, "build-for-testing", "ENABLE_TESTABILITY=YES", "ONLY_ACTIVE_ARCH=YES"])
        # xcodebuild hands the test what follows TEST_RUNNER_.
        yield lambda out: run([*xcodebuild, "test-without-building", "-parallel-testing-enabled", "NO",
                               "-only-testing:TaigiKeyboardTests/TypingLatencyTests"],
                              TEST_RUNNER_TAIGI_LATENCY_OUT=str(out), TEST_RUNNER_TAIGI_LATENCY_KEYS=str(KEYS))


def ndk_environment(target: str) -> dict[str, str]:
    """The NDK's compiler and linker for `target`, as cargo and the cc crate read them."""
    found = (Path(os.environ["ANDROID_HOME"]) / "ndk").iterdir()
    newest = max(found, key=lambda path: [int(part) for part in path.name.split(".")])
    tools = next((newest / "toolchains" / "llvm" / "prebuilt").iterdir()) / "bin"
    # 28 is the app's minSdk (android/app/build.gradle.kts).
    clang, archiver = str(tools / f"{target}28-clang"), str(tools / "llvm-ar")
    name = target.replace("-", "_")
    return {f"CC_{name}": clang, f"AR_{name}": archiver, f"CARGO_TARGET_{name.upper()}_LINKER": clang}


@contextlib.contextmanager
def android() -> Iterator[Round]:
    abi = run(["adb", "shell", "getprop", "ro.product.cpu.abi"]).strip()
    target = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}[abi]
    binary = build_test("engine", "dispatch", target, **ndk_environment(target))
    folder = "/data/local/tmp/taigi-typing-latency"
    run(["adb", "shell", f"rm -rf {folder} && mkdir -p {folder}"])
    try:
        run(["adb", "push", binary, f"{folder}/typing_latency"])
        run(["adb", "push", *(DICTIONARIES / name for name in ("dictionary.fst", "dictionary.bin", "association.bin", "syllables.fst")), folder])

        def one_round(out: Path) -> None:
            run(["adb", "shell", f"cd {folder} && TAIGI_LATENCY_OUT={folder}/round.json TAIGI_LATENCY_DICTIONARIES={folder} "
                                 f"./typing_latency {' '.join(TEST_ARGUMENTS)}"])
            run(["adb", "pull", f"{folder}/round.json", out])

        yield one_round
    finally:
        clean_up(["adb", "shell", f"rm -rf {folder}"])


@contextlib.contextmanager
def web() -> Iterator[Round]:
    run(["make", "-C", REPO_ROOT / "web", "build"])
    yield lambda out: run([shutil.which("node") or "node", REPO_ROOT / "web" / "scripts" / "typing-latency.mjs"], TAIGI_LATENCY_OUT=str(out))


@contextlib.contextmanager
def macos_ui() -> Iterator[Round]:
    # Release, as the app ships; `@testable` needs the flag there.
    swift = ["--package-path", REPO_ROOT / "macos", "-c", "release", "-Xswiftc", "-enable-testing"]
    run(["swift", "build", "--build-tests", *swift])
    yield lambda out: run(["swift", "test", "--skip-build", *swift, "--filter", "TypingLatencyTests"], TAIGI_LATENCY_OUT=str(out))


@contextlib.contextmanager
def web_ui() -> Iterator[Round]:
    web_root = REPO_ROOT / "web"
    run(["make", "-C", web_root, "site"])
    run(["npm", "--prefix", web_root, "exec", "--", "playwright", "install", "chromium"])
    yield lambda out: run([shutil.which("node") or "node", web_root / "scripts" / "typing-latency-ui.mjs"], TAIGI_LATENCY_OUT=str(out))


@contextlib.contextmanager
def rime() -> Iterator[Round]:
    # RIME's scheme has no Bopomofo.
    groups = [group for group in json.loads(KEYS.read_text(encoding="utf-8")) if group["name"] != "tps"]
    keys = "".join(f"={group['name']}\n{''.join(group['sentences'])}" for group in groups)

    def one_round(out: Path) -> None:
        with tempfile.TemporaryDirectory(prefix="rime-") as scratch, out.open("w", encoding="utf-8") as result:
            # It learns from what it types, so each round has a copy.
            folder = shutil.copytree(RIME / "rime", Path(scratch) / "rime")
            subprocess.run([RIME / "typing_latency", "type", folder], input=keys, stdout=result, encoding="utf-8", check=True)

    yield one_round


@contextlib.contextmanager
def rime_ui() -> Iterator[Round]:
    web_root = REPO_ROOT / "web"
    run(["npm", "--prefix", web_root, "exec", "--", "playwright", "install", "chromium"])
    yield lambda out: run([shutil.which("node") or "node", web_root / "scripts" / "typing-latency-rime.mjs", RIME / "docs"], TAIGI_LATENCY_OUT=str(out))


@dataclass(frozen=True)
class Platform:
    rounds: Callable[[], contextlib.AbstractContextManager[Round]]
    budget_ms: dict[str, float]
    # None: the rounds time keys only.
    resource_budget: dict[str, float] | None


PLATFORMS = {"desktop": Platform(desktop, ENGINE_MS, RESOURCES), "ios": Platform(ios, ENGINE_MS, RESOURCES),
             "android": Platform(android, ENGINE_MS, RESOURCES), "web": Platform(web, {}, {}),
             "macos-ui": Platform(macos_ui, UI_MS, None), "ios-ui": Platform(ios_ui, {}, None), "web-ui": Platform(web_ui, {}, None),
             "rime": Platform(rime, {}, {}), "rime-ui": Platform(rime_ui, {}, None)}


def run_batch(one_round: Round, count: int, scratch: Path) -> list[dict]:
    rounds = []
    for _ in range(count):
        out = scratch / "round.json"
        one_round(out)
        rounds.append(json.loads(out.read_text(encoding="utf-8")))
        out.unlink()
    return rounds


def fastest(rounds: list[dict]) -> dict[str, list[float]]:
    """Each group's keys in ms, every key at its fastest round."""
    return {name: [min(key) / 1000 for key in zip(*(r["groups_us"][name] for r in rounds), strict=True)]
            for name in rounds[0]["groups_us"]}


def summarize(groups: dict[str, list[float]]) -> list[dict]:
    rows = []
    for name, keys in groups.items():
        ordered = sorted(keys)
        rows.append({"group": name, "keys": len(keys),
                     **{f"p{percent}": ordered[(len(ordered) - 1) * percent // 100] for percent in (50, 95, 99)},
                     "max": ordered[-1]})
    return rows


def resources(rounds: list[dict]) -> dict[str, float]:
    """Startup, processor and memory use."""
    keys = sum(len(group) for group in rounds[0]["groups_us"].values())
    cpu_ms_per_key = min(r["cpu_ms"] for r in rounds) / keys
    return {"startup_ms": min(r["startup_us"] for r in rounds) / 1000,
            "cpu_percent": cpu_ms_per_key * FAST_KEYS_PER_SECOND / 1000 * 100,
            "memory_mb": max(r["memory_bytes"] for r in rounds) / 1e6}


def build_report(platform: Platform, name: str, rounds: list[dict]) -> dict:
    return {"name": name, "rounds": len(rounds), "budget_ms": platform.budget_ms, "groups": summarize(fastest(rounds)),
            **({"resource_budget": platform.resource_budget, **resources(rounds)} if platform.resource_budget is not None else {})}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--platform", choices=PLATFORMS, default="desktop")
    parser.add_argument("--rounds", type=int, default=10, help="rounds per batch")
    parser.add_argument("--name", help="the platform's name in the report")
    parser.add_argument("--out", type=Path, help="default: desktop/target/typing-latency/PLATFORM")
    options = parser.parse_args()
    platform, name = PLATFORMS[options.platform], options.name or options.platform
    out = options.out or REPO_ROOT / "desktop" / "target" / "typing-latency" / options.platform
    out.mkdir(parents=True, exist_ok=True)

    with platform.rounds() as one_round, tempfile.TemporaryDirectory(prefix="typing-latency-") as scratch:
        rounds = run_batch(one_round, options.rounds, Path(scratch))
        if typing_latency_report.over(build_report(platform, name, rounds)):
            rounds += run_batch(one_round, options.rounds, Path(scratch))

    report = build_report(platform, name, rounds)
    (out / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    text = typing_latency_report.markdown(report)
    (out / "report.md").write_text(text, encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    print(text)


if __name__ == "__main__":
    main()
