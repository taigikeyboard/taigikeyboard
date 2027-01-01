# Typing latency — a fixed budget per key

Every night `.github/workflows/typing-latency.yml` checks on Linux, Windows,
macOS, iOS, Android and the web version that the engine of `main` answers each
key within a fixed time, and on macOS and the web version that the key is on
screen within one. Every run on `main` posts the result to the Discord channel
#performance, through the repository-level secret `DISCORD_PERFORMANCE_WEBHOOK`
(without it the run warns and posts nothing); a failed run also posts to
#ci-alerts. The same check runs locally:

```sh
make typing-latency                        # the desktop key path, 10 rounds
make typing-latency PLATFORM=ios ROUNDS=3  # or android, web
make typing-latency PLATFORM=web-ui ROUNDS=1  # or macos-ui, after `make macos-libs`
```

`tools/typing_latency.py` holds the method and the numbers,
`tools/typing_latency_report.py` the wording of the reports.

## The budget

The goal is typing that nobody notices as delayed. No study we found measures
that threshold for a keyboard; the nearest, on a mouse, puts it at 34–137 ms
with a mean of 65 ms, from key to screen. The application and the display take
about 35 ms of that (editors measure 30–45 ms with no input method), which
leaves an input method about 30 ms.

A result passes when it is under its limit.

| What | Limit | Why |
|---|---|---|
| Engine, p95 | 16 ms | One frame at 60 Hz, which leaves the other half for drawing the candidate window |
| Engine, slowest key | 30 ms | The whole share of the input method |
| Key to screen, p95 | 30 ms | The whole share of the input method: the mean of 65 ms, less the 35 ms |
| Key to screen, slowest key | 100 ms | The top of the range, 137 ms, less the 35 ms: nearly everyone notices more |
| Startup | 200 ms | One short wait, at the first key |
| CPU | 10 % | A tenth of one core while typing fast |
| Memory | 50 MB | Leaves room for the keyboard under the 64 MB an iOS extension may use |
| Memory, web | 300 MB | The browser's JavaScript heap is in the number |

The last four are chosen, not derived from a study. They were set on 2027-01-01,
when the highest of three hosted runs was 22 ms (web 152), 4.3 %, 42 MB and, on
the web, 252 MB.

- Startup: loading the dictionaries and answering the first key. The files are already in the system's cache, so a first launch after a restart is slower. The desktops open the user data on another thread, which is not counted.
- CPU: processor time per key over every thread, as the share of one core at 10 keys a second.
- Memory: resident memory added since before loading, read after the last key. The dictionary pages in use count, and on the web the JavaScript heap with its garbage.

## What it types

The keystrokes are fixed: `typing_latency_keys.json` in
`desktop/crates/taigi-desktop-soak/tests/`, 80 corpus sentences in four groups
(TL, TL with tone digits, POJ, TPS), over the shipped dictionaries and real
user-data stores. The target is the engine: a key goes in, and the clock stops
when the candidates are ready.

| Platform | Timed call | Runs in |
|---|---|---|
| Linux, Windows, macOS | `session::process_key` (`typing_latency.rs` beside the keys) | The hosted runner |
| iOS | `dispatch::process_request`, once for the key and once for the candidates, as both apps send them (`engine/dispatch/tests/typing_latency.rs`) | An iPhone simulator |
| Android | The same test | An x86_64 emulator; the app ships arm only |
| Web | `Session.keyDown` of the shipped wasm (`web/scripts/typing-latency.mjs`) | Node, the JavaScript engine of Chrome |

Linux and the web version run `process_key` in production; Windows and macOS
have their own entry points over the same classifier and executor
(`ComposingKeyIntent::intent`, `perform_intent`).

Each key counts at its fastest round, so a stall that misses a key in even one
round is not seen.

Key to screen types the same keys through the real UI, engine included:

| Platform | Timed | Runs in |
|---|---|---|
| macOS | `TaigiInputController.handle`, then the layout and drawing of the windows it changed (`macos/Tests/TaigiInputMethodCoreTests/TypingLatencyTests.swift`, a release build) | The hosted runner |
| Web | The page's `keydown` handlers, then the style, layout and paint of the next frame, without the wait for that frame (`web/scripts/typing-latency-ui.mjs`) | Chromium without a window |

Bopomofo shows no candidate window until the user opens one with Down, so its
group times the text alone.

## Reading the result

- The budget is the same on every platform, so a slow machine can go over it where a fast one does not. Compare times only between runs on the same kind of machine.
- A change can make typing several times slower and stay within the budget. The times of every night are in the run's summary and its `typing-latency-<platform>` artifact.
- After a failure, one slow group points at that input mode; every group slow points at shared code, or at the runner when the night before was fine on the same commit.

## Not covered

- The UI of Linux, Windows, iOS and Android: drawing the keyboard and the candidate window, and the platform code around the engine (TSF, Swift, Kotlin, Fcitx5, IBus).
- The host application's own time, the macOS window server, the browser's compositor and the display.
- Next-word prediction, which the phone apps ask for after a word.
- Large user data: every round starts with empty stores, so slowness that grows with learned words or a custom dictionary does not show.
- Real phones: the simulator and the emulator run on a server's processor, which is faster than most phones.
