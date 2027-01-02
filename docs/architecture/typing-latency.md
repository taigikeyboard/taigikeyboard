# Typing latency — at least as fast as RIME

Every night `.github/workflows/typing-latency.yml` checks on Linux, Windows,
macOS, iOS and Android that the engine of `main` answers each key as fast as
RIME does, and on macOS that the key is on screen as fast. The web version is
measured the same way, but held to no limit and not marked. Every run on `main`
but a `baseline` one posts the result to the Discord channel #performance,
through the repository-level secret `DISCORD_PERFORMANCE_WEBHOOK` (without it
the run warns and posts nothing). The report is for reference: a
result well over its limit is marked there and fails nothing, and no run posts to
#ci-alerts. The same check runs locally:

```sh
make typing-latency                        # the desktop key path, 10 rounds
make typing-latency PLATFORM=ios ROUNDS=3  # or android, web
make typing-latency PLATFORM=web-ui ROUNDS=1  # or macos-ui, after `make macos-libs`
```

`tools/typing_latency.py` holds the method and the numbers,
`tools/typing_latency_report.py` the wording of the reports.

## The limits

The goal is typing at least as fast as RIME with the
[rime-phah-taibun](https://github.com/soanseng/rime-phah-taibun) scheme, the
other open-source Taigi input method. The limit is RIME's own time; § Reading the result says what is marked.

| What | Limit | RIME's nine results |
|---|---|---|
| Engine, p95 | 5.6 ms | 3.4, 4.6, 4.8, 5.0, 5.6, 5.8, 5.9, 6.6, 7.3 |
| Engine, slowest key | 13.8 ms | 9.1, 11.9, 12.3, 12.4, 13.8, 14.3, 14.5, 15.2, 18.3 |
| Key to screen, p95 | 17.6 ms | 11.9, 15.6, 15.6, 16.1, 17.6, 20.1, 20.1, 20.3, 22.0 |
| Key to screen, slowest key | 30.3 ms | 19.4, 26.3, 27.4, 28.8, 30.3, 34.4, 34.8, 37.7, 43.2 |
| Startup | 41 ms | 32, 39, 39, 41, 41, 51, 51, 51, 51 |
| CPU | 2.4 % | 1.7, 2.3, 2.3, 2.3, 2.4, 2.8, 2.9, 3.0, 3.3 |
| Memory | 49 MB | 48.4, 48.4, 48.4, 48.4, 48.5, 48.5, 48.5, 48.7, 50.6 |

Measured on 2027-01-01 and 2027-01-02 in three runs of three runners each:
53150461228 and 53293716961 with librime 1.19.0, 53302471321 with 1.19.2, all
with the scheme's v1.2.4. The two librime versions are as fast on the same
processor. Each speed is at RIME's slowest input method, and the limit is the
middle result, memory rounded up. Only a new measurement of RIME changes a limit, never a slowdown
of ours.

To measure again, by hand and when there is time: run the workflow on a branch
with `baseline` ticked. It builds the newest release of librime and of the
scheme (`tools/rime_baseline/build.sh`), whose versions are in the run's
summary. Then put the middle values in `tools/typing_latency.py` and here. On a
branch, because that code is not pinned and a run on `main` can write the build
caches the releases restore.

- The same keys go through both, and the same code counts them. RIME commits a sentence with Space where ours takes Enter. Its scheme has no Bopomofo, so ours is held to the limit of the others.
- RIME's engine is timed until its first page of candidates is read (`tools/rime_baseline/main.c`).
- RIME's key to screen is its own web page (`web/scripts/typing-latency-rime.mjs`), which carries a smaller dictionary than its desktop version. It is the limit of the macOS candidate window, for want of a RIME window to time there. When a sentence is committed the page saves what it learned before it draws, which the slowest key can include.
- A result of ours over its limit by more than the error is measured for a second batch of rounds, and each key then counts at its fastest of twice as many as RIME had. Near a limit that leans our way.

What the numbers of both are:

- Startup: loading the dictionaries and answering the first key. The files are already in the system's cache, so a first launch after a restart is slower. The desktops open the user data on another thread, which is not counted.
- CPU: processor time per key over every thread, as the share of one core at 10 keys a second.
- Memory: resident memory added since before loading, read after the last key. The dictionary pages in use count, and on the web the JavaScript heap with its garbage, which RIME's number has none of.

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

- 🟢 is normal: as fast as RIME, or slower by no more than the error of the measurement. 🟡 is slower than that, and a `>` stands before the number. ⚪ is a platform without a result. It is a reference, not a contest.
- The error is 20 % of the limit (`TOLERANCE` in `tools/typing_latency_report.py`), and nothing for memory, which hardly moves. It covers the usual spread of the hosted runners, not the slowest one: over the nine results of RIME in runs 53150461228, 53293716961 and 53302471321, the 90th percentile is 15 to 29 % over the middle, depending on the measure, and the worst 43 %. The price is that a slowdown of ours inside it is not marked.
- The limits are the same on every platform that has them and the hosted runners differ: the slowest of the nine took about twice as long as the fastest. A result near its limit can pass one night and miss it the next on the same commit, and a phone or a Mac is held to a limit from Linux.
- The times of every night are in the run's summary and its `typing-latency-<platform>` artifact.
- When a result is over, one slow group points at that input mode; every group slow points at shared code, or at the runner when the night before was fine on the same commit.

## Not covered

- The UI of Linux, Windows, iOS and Android: drawing the keyboard and the candidate window, and the platform code around the engine (TSF, Swift, Kotlin, Fcitx5, IBus).
- macOS ordering the candidate window out. A key that hides the window makes it see-through, which is timed; the window leaves the screen list once the key is done, and the input method waits about 10 ms for the window server there.
- The host application's own time, the macOS window server, the browser's compositor and the display.
- Next-word prediction, which the phone apps ask for after a word.
- Large user data: every round starts with empty stores, so slowness that grows with learned words or a custom dictionary does not show.
- Real phones: the simulator and the emulator run on a server's processor, which is faster than most phones.
