# Typing latency — a fixed budget per key

Every night `.github/workflows/typing-latency.yml` checks on Linux, Windows,
macOS, iOS, Android and the web version that the engine of `main` answers each
key within a fixed time. Every run on `main` posts the result to the Discord channel
#performance, through the repository-level secret `DISCORD_PERFORMANCE_WEBHOOK`
(without it the run warns and posts nothing); a failed run also posts to
#ci-alerts. The same check runs locally:

```sh
make typing-latency                        # the desktop key path, 10 rounds
make typing-latency PLATFORM=ios ROUNDS=3  # or android, web
```

`tools/typing_latency.py` holds the method and the numbers,
`tools/typing_latency_report.py` the wording of the reports.

## The budget

The goal is typing that nobody notices as delayed. No study we found measures
that threshold for a keyboard; the nearest, on a mouse, puts it at 34–137 ms
with a mean of 65 ms, from key to screen. The application and the display take
about 35 ms of that (editors measure 30–45 ms with no input method), which
leaves an input method about 30 ms.

| Limit | Value | Why |
|---|---|---|
| p95 | 16 ms | One frame at 60 Hz, which leaves the other half for drawing the candidate window |
| Slowest key | 30 ms | The whole share of the input method |

Startup, processor and memory use are reported without a limit, until enough
nights show what each platform's normal is:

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

## Reading the result

- The budget is the same on every platform, so a slow machine can go over it where a fast one does not. Compare times only between runs on the same kind of machine.
- A change can make typing several times slower and stay within the budget. The times of every night are in the run's summary and its `typing-latency-<platform>` artifact.
- After a failure, one slow group points at that input mode; every group slow points at shared code, or at the runner when the night before was fine on the same commit.

## Not covered

- The UI: drawing the keyboard and the candidate window, and the host application's own time.
- The platform layers around the engine: Windows `key_down` and TSF, the macOS FFI session, Swift, Kotlin, Fcitx5, IBus and the page.
- Next-word prediction, which the phone apps ask for after a word.
- Large user data: every round starts with empty stores, so slowness that grows with learned words or a custom dictionary does not show.
- Real phones: the simulator and the emulator run on a server's processor, which is faster than most phones.
