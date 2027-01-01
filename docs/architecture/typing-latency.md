# Typing latency — a fixed budget per key

Every night `.github/workflows/typing-latency.yml` checks on Linux, Windows and
macOS that `main` answers each key within a fixed time. Every run posts its
times to the Discord channel #performance, through the repository-level secret
`DISCORD_PERFORMANCE_WEBHOOK` (without it the run warns and posts nothing); a
failed run also posts to #ci-alerts. The same check runs locally:

```sh
make typing-latency             # 10 rounds
make typing-latency ROUNDS=3
```

`tools/typing_latency.py` holds the method and the numbers.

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

## What it types

The keystrokes are fixed: `typing_latency_keys.json` in
`desktop/crates/taigi-desktop-soak/tests/`, 80 corpus sentences in four groups
(TL, TL with tone digits, POJ, TPS). `typing_latency.rs` beside it types them
through `session::process_key` over the shipped dictionaries and real user-data
stores. Linux and the web version run that function; Windows and macOS have
their own entry points over the same classifier and executor
(`ComposingKeyIntent::intent`, `perform_intent`).

Each key counts at its fastest round, so a stall that misses a key in even one
round is not seen.

## Reading the result

- The budget is the same on every platform, so a slow machine can go over it where a fast one does not. Compare times only between runs on the same kind of machine.
- A change can make typing several times slower and stay within the budget. The times of every night are in the run's summary and its `typing-latency-<os>` artifact.
- After a failure, one slow group points at that input mode; every group slow points at shared code, or at the runner when the night before was fine on the same commit.

## Not covered

- Drawing the candidate window, and the host application's own time.
- The platform layers around the shared code: Windows `key_down` and TSF, the macOS FFI session and Swift, Fcitx5 and IBus.
- Large user data: every round starts with empty stores, so slowness that grows with learned words or a custom dictionary does not show.
- iOS, Android and the web version, which run the same engine through their own shells.
