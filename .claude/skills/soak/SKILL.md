---
name: soak
description: Soak-test an installed desktop build (the staged beta, a named version, or main's nightly) — install it on every desktop target, type randomly drawn corpus clauses for 30 minutes per target in parallel the way a person types (typos, candidate browsing, interrupted compositions, mid-word settings and shortcut changes, TL / POJ / TPS, Telex, Hanji / romanization / Han-Lo output, candidate layouts, themes, keyboard layouts), sample CPU / memory and capture logs, then publish the findings. Use when asked to "soak test", 「測 beta」, 「跑 soak」, or to check a desktop release candidate before it ships. Args: version (`beta` default | `2026.12.0` | `main`), optional targets, `--minutes`, `--seed`. Reports findings; never opens a fix round itself.
disable-model-invocation: false
---

# Desktop soak test

Harness: `e2e/soak/` (planner, checks, report, orchestrator, and `player.py`, which plays a plan on the target) and one backend per platform, `e2e/drivers/<platform>/soak.py`. Every module's docstring is its contract; read `e2e/soak/plan.py` for the step vocabulary and `player.py` `Backend` before writing or changing a driver.

| Target | Where | Status |
|---|---|---|
| `linux-gnome-ibus` | UTM arm64 Ubuntu, GNOME Wayland + IBus (this Mac) | available |
| `linux-kde-fcitx5` | VirtualBox amd64 Ubuntu, KDE X11 + Fcitx5, headless on the `win` box | available |
| `windows` | the maintainer's Windows box (`ssh win`): WPF `TextBox` host in the logged-in session, driver started as a scheduled task | available |
| `macos` | this Mac: the real `.pkg`, an AppKit host (`e2e/drivers/macos/soak_host.swift`) posting CGEvents | available |

## 1. Run

```sh
python3 e2e/soak/run.py beta                                   # staged draft, every target, 30 min
python3 e2e/soak/run.py 2026.12.0 --targets linux-kde-fcitx5   # a named release
python3 e2e/soak/run.py main                                   # main's nightly build
python3 e2e/soak/run.py beta --seed 1234 --minutes 5           # replay a run's text and actions
```

Run it in the background; it prints the report path when done. `--minutes` counts typing only — download, install and collection come on top (a few minutes). The run dir defaults to `e2e/runs/soak-<version>-<stamp>/` (gitignored).

- **`main`** tests `https://nightly.taigikeyboard.tw/`. Exit 3 means the nightly is behind `origin/main`; the output lists the missing commits. Ask the maintainer: test it anyway (`--accept-stale`) or rebuild (`gh workflow run desktop-nightly.yml -f force=true` uploads to the public nightly bucket — only on their yes), then rerun once the nightly run finishes.
- **Installs are real and clean.** Before and after the typing, each target is purged (package, `settings.json`, user data) and the build under test installed fresh, so every run starts from the same state and the soak's typing never stays in the learned words. The previous version is not put back (maintainer 2026-12-01). The session's own framework is restarted onto the package; a leftover `/e2e` test-build swap is undone first.
- A VM that is off is started; unreachable after four minutes → that target is skipped, not failed.
- **Windows**: the box must be logged in and unlocked; do not use it during the run (every key checks the foreground window: the driver takes focus back for its host, and stops the run when it cannot). `e2e/drivers/windows/install.ps1` uninstalls and installs through `windows/scripts/smoke-installer.ps1` (which reads back what the box was left with), deletes `%APPDATA%\TaigiKeyboard` and `%LOCALAPPDATA%\TaigiKeyboard`, and installs the `.exe`, which registers the TIP from Program Files — replacing a dev registration (`windows/scripts/install-dev.ps1 install` puts the dev build back). The driver refuses to type when the TIP is registered from anywhere else. Needs Python 3 with Pillow on the box.
- **macOS**: the Mac is unusable for the run (the host takes the foreground; every key checks it still has it) — ask the maintainer before starting. The terminal running the skill needs Accessibility (posting keys) and Screen Recording (screenshots). The clean install removes the input method from `~/Library/Input Methods` (replacing a dev build there — `make -C macos install` puts it back), deletes its `UserDefaults` domain and `~/Library/Application Support/com.siansiansu.inputmethod.TaigiKeyboard`, and installs the `.pkg` into the user's home (no admin rights). Before the first wipe it exports the settings and copies the user data to `<run>/macos/backup/` — nothing restores them automatically. Screenshots cover only the host window and the room around it, over an opaque backdrop window, so nothing else on the maintainer's screen is captured. macOS has no candidate color theme (that axis is skipped), and its global shortcuts live in the KeyboardShortcuts library, which never sees a write from outside the input method: macOS plans press the shipped ⌃⌘C / ⌃⌘P and remap only the composing chords.
- Prerequisites per VM are the `/e2e` desktop ones (`e2e/drivers/linux-desktop/run.sh` header): autologin, no screen lock, `python3-evdev`, `gnome-screenshot`, passwordless sudo, US keyboard layout, nothing that steals focus. Plans need `node` and `corpus/taigi-typing`; `corpus/taigi-corpus` is optional (opt-in submodule) — without it only the articles and 教典 sentences are drawn.

## 2. What a run does

`plan.py` builds a seeded plan per target: segments, each one settings change (pairwise over input mode × tone scheme × toned / toneless × output × candidate layout × theme incl. custom colors × keyboard layout (Windows / macOS only) × shipped / remapped shortcuts, then random combinations) followed by 3–15 clauses drawn at random — single clauses from random articles, sometimes two or three neighbours, sometimes half a clause abandoned with Escape, sometimes 3–4 clauses run together without a commit. Typing follows a human pace with bursts and pauses, and injects typos, retyped syllables, candidate browsing and slot picks, Commit as Typed, double Enter, Caps Lock, and interrupts of an open composition (app switch, input-method switch, caret move, live settings write, the romanization / TPS shortcuts pressed there and back). The driver stops at the deadline; pairwise segments are short, so a 30-minute run covers most pairs of setting values.

Order and habits change every run: the pairwise combinations are shuffled with random combinations slipped between them, each target draws from its own stream, and the behaviour rates (typos, pauses, interrupts, abandons, browsing, …) are drawn per run within ranges (`plan.py` `PROFILE_RANGES`, recorded as the plan's `profile`). The same `--seed` replays a run exactly.

## 2a. Beyond the script

The harness is the floor, not the ceiling (maintainer 2026-12-01: the skill must not limit the model). Use your own judgment around it:

- **Before the run**, read what changed since the last published desktop release (`git log desktop-<last>..<commit> -- engine desktop linux windows macos`) and write segments that aim at it — a new setting, a touched key path, a fixed bug's neighbourhood — as a JSON list in the plan step vocabulary (`{"name", "settings": [steps], "clauses": [{"steps": [...]}]}`), passed with `--extra-segments`. They land in the first half of every target's plan. A settings step merges into the current settings, so set every axis the segment depends on; the composing and global shortcuts a segment leaves out are reset to the shipped ones.
- **During and after**, look at the screenshots yourself, not only the checks: a clipped candidate, a window in the wrong place, a theme that did not apply are findings no check computes.
- **Chase** anything odd: rerun one target with the same `--seed` and fewer `--minutes`, or a hand-written segment that isolates the keys; read the trace of the code path; vary one setting at a time. Add a check or an edge case to `e2e/soak/` when a run shows the harness missing a class of bug — that is a change for the maintainer's review, like any other.

## 3. Read the report

`<run>/report.md` (and `report.json` with per-process CPU / RSS series). Order of attention:

1. **Aborted / skipped targets** — the reason names the step (focus lost, install failed, VM down). Rule out the harness before anything else.
2. **`fail` findings**:

   | Kind | Means |
   |---|---|
   | `stuck-preedit` | a composition still open after its commit |
   | `double-commit` | the same text written twice |
   | `cancel-wrote-text` | Escape on an open composition wrote text |
   | `nothing-committed` / `tone-digit-leak` | confirm wrote nothing / a tone digit reached the document (warn after an interrupt) |
   | `roman-mismatch` | toned input, romanization output, the committed syllables differ from the source |
   | `roman-letters-mismatch` / `literal-mismatch` / `tps-literal-mismatch` | letters lost or added (a dropped key) |
   | `process-restarted` | an IME process's pid changed — a crash or a restart |
   | `crash` | a crash report of an input-method process (the driver's `logs/crash.log`) |
   | `log:*` with panic / segfault / core dump | crash evidence in a session log |
   | `driver-error` | the harness could not play a step |

3. **`warn` findings** — `log:errors` (an error or fault the input method logged, macOS), `rss-growth`, `idle-cpu`, `busy-cpu`, `slow-commit` (> 500 ms from the confirm key to the first change of the field or the composition), `no-hanji`, error lines in the logs. Context, never a verdict alone.

Each finding lists the segment's settings, the clause (source id, title), the edge cases injected and the last 20 steps, plus `shots/s<segment>-c<clause>.png` (the composition just before its commit).

**Before calling a finding a bug**: reproduce it by hand from the listed keys on the same target, or rerun with `--seed`. Expectations come from the corpus source and the desktop key rules cited in `e2e/soak/keys.py`, never from a run's output. A `roman-mismatch` on a word whose reading the dictionary does not list, or after an interrupt, is a harness question first.

## 4. Report, do not fix

Publish an Artifact page: the build (version, commit, installer sha256), per target the run stats, the check table, a CPU and an RSS line chart per process from `report.json` `resources.<process>.series` (`[seconds, rss_kb, cpu_pct]`), and every `fail` finding with its repro and screenshot, then the `warn`s grouped by kind. Give the maintainer the link plus one line per `fail` in the reply. A confirmed failure is an observed failure: a fix is its own round, opened by the maintainer (`AGENTS.md` Core Principle #4).
