#!/usr/bin/env python3
"""Typing latency of this tree against a fixed budget per key.

Types the same keys ROUNDS times on one platform, each round into fresh user
data, and each key keeps its fastest round, which drops interruptions by the
rest of the machine. PLATFORM picks the key path and where it runs:

  desktop  desktop/crates/taigi-desktop-soak/tests/typing_latency.rs, here
  ios      engine/dispatch/tests/typing_latency.rs, in an iPhone simulator
  android  the same test, in the emulator or phone `adb` is connected to
  web      web/scripts/typing-latency.mjs, in Node

Fails (exit 1) when a keystroke group's p95 or slowest key is over the budget.
A group over it is measured for a second batch of rounds first, so one slow
spell of the machine does not fail the run.

What it does not time: drawing, and the platform code around the engine
(docs/architecture/typing-latency.md § Not covered).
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
from pathlib import Path

import typing_latency_report

REPO_ROOT = Path(__file__).resolve().parents[1]
DICTIONARIES = REPO_ROOT / "assets" / "dictionaries"
# A fast typist; the CPU share is reported at this speed.
FAST_KEYS_PER_SECOND = 10
# One round: writes the result of `typing_latency` to the path it is given.
Round = Callable[[Path], None]

# Milliseconds per key, the same on every platform; docs/architecture/typing-latency.md
# § The budget says where they come from. Never raised to hide a slowdown.
BUDGET_MS = {"p95": 16.0, "max": 30.0}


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
def ios() -> Iterator[Round]:
    binary = build_test("engine", "dispatch", "aarch64-apple-ios-sim")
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
        # A simulator process sees the Mac's own files.
        yield lambda out: run(["xcrun", "simctl", "spawn", device["udid"], binary, *TEST_ARGUMENTS],
                              SIMCTL_CHILD_TAIGI_LATENCY_OUT=str(out), SIMCTL_CHILD_TAIGI_LATENCY_DICTIONARIES=str(DICTIONARIES))
    finally:
        if not was_booted:
            clean_up(["xcrun", "simctl", "shutdown", device["udid"]])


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


PLATFORMS = {"desktop": desktop, "ios": ios, "android": android, "web": web}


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
    """Startup, processor and memory use. Reported without a limit."""
    keys = sum(len(group) for group in rounds[0]["groups_us"].values())
    cpu_ms_per_key = min(r["cpu_ms"] for r in rounds) / keys
    return {"startup_ms": min(r["startup_us"] for r in rounds) / 1000,
            "cpu_percent": cpu_ms_per_key * FAST_KEYS_PER_SECOND / 1000 * 100,
            "memory_mb": max(r["memory_bytes"] for r in rounds) / 1e6}


def over_budget(rows: list[dict]) -> list[str]:
    return [f"{row['group']} {measure}: {row[measure]:.1f} ms, budget {budget:.0f} ms"
            for row in rows for measure, budget in BUDGET_MS.items() if row[measure] > budget]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--platform", choices=PLATFORMS, default="desktop")
    parser.add_argument("--rounds", type=int, default=10, help="rounds per batch")
    parser.add_argument("--name", help="the platform's name in the report")
    parser.add_argument("--out", type=Path, help="default: desktop/target/typing-latency/PLATFORM")
    options = parser.parse_args()
    out = options.out or REPO_ROOT / "desktop" / "target" / "typing-latency" / options.platform
    out.mkdir(parents=True, exist_ok=True)

    with PLATFORMS[options.platform]() as one_round, tempfile.TemporaryDirectory(prefix="typing-latency-") as scratch:
        rounds = run_batch(one_round, options.rounds, Path(scratch))
        if over_budget(summarize(fastest(rounds))):
            rounds += run_batch(one_round, options.rounds, Path(scratch))

    rows = summarize(fastest(rounds))
    report = {"name": options.name or options.platform, "rounds": len(rounds), "budget_ms": BUDGET_MS, "groups": rows,
              "failures": over_budget(rows), **resources(rounds)}
    (out / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    text = typing_latency_report.markdown(report)
    (out / "report.md").write_text(text, encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    print(text)
    return 1 if report["failures"] else 0


if __name__ == "__main__":
    sys.exit(main())
