# Composing Manager

> **Type**: Feature
> **Keywords**: `Composing`, `rawInput`, `composingText`, `ComposingManager`, `Intent`
> **Related**: [continuous-commit-and-display.md](continuous-commit-and-display.md), [continuous-candidate-display.md](continuous-candidate-display.md), [tone.md](tone.md)

---

## Summary

- The engine keeps the typed ASCII buffer (`raw`, numeric tones) and derives the displayed pre-edit from it: `gua2` → `guá`.
- The whole composition (nailed segments + pending tail) is one pre-edit — [continuous-commit-and-display.md §10.2](continuous-commit-and-display.md#102-display-contract).

---

## Core Operations

`Intent` ([`engine/composing/src/api.rs`](../../engine/composing/src/api.rs)) — one per `ComposingRequest` method in [`composing.proto`](../../engine/protos/proto/composing.proto):

| Intent | Description |
|---|---|
| `Start`, `Append`, `AppendHyphen` | Edit the pending `raw` at the caret; the display is re-derived |
| `DeleteBackward` | See below |
| `CommitRaw` | Enter: commit the whole composition |
| `CommitPreeditThenInsertExternal` | Commit the preedit as shown and append external text without candidate acceptance or auto spacing; idle inserts the text |
| `ConfirmCompositionThenInsert` | Desktop: accept an optional candidate, finalize the whole composition and append a mapped literal with auto spacing in one write; rejected picks, idle state and empty literals change nothing |
| `Reset` | Abort: drop the composition, nothing written |
| `FetchAtPos` | Read-only candidate fetch |
| `CommitContinuous` | Pick a candidate: nail a prefix or finalize the composition |
| `CommitPrediction` | Mobile: a NextWord prediction tap — the document text it writes and its usage; the composition is untouched |
| `EditBoundaryBeforeSuffix` | Mobile GoodTaigi: atomically insert or remove a single ASCII `-` immediately before `suffix` at the end of `raw` and place the caret at the end, emitting one `UpdatePreedit` + `RefreshCandidates` |
| `MoveCaret` | Step the caret inside the pending tail, or jump to its start / end. Outside a TPS Hanji conversion, moving emits `UpdatePreedit` + `RefreshCandidates` and stepping left from `0` with segments nailed un-nails with `UnnailedCaret::AfterIt`; under a TPS Hanji conversion (§59), plain caret moves emit `UpdatePreedit` only, while stepping left from `0` with a segment nailed re-opens with `UnnailedCaret::BeforeIt` and emits `RefreshCandidates`. `Start` never un-nails |
| `TelexKey`, `TpsKey` | Desktop Telex key; TPS key at the caret (every platform) |
| `TpsCycle` | Mobile: the ↻ key of a TPS custom layout turns the glyph before the caret into the next of its key's ring, as typed |
| `TpsManualConvert` | Web: tapping Shift inside an active TPS buffer converts the glyph or tone mark before the caret via the manual conversion table, as typed |
| `CommitAsShown`, `CommitAsTyped` | Desktop, under a Hanji conversion |

`FetchAtPos` and `CommitContinuous` resolve their active slice via `ListingScope` (`engine/composing/src/api.rs`): desktop TPS inline Hanji conversion (`Conversion(WordListStart)`), standard caret-scoped prefix (`CaretPrefix(caret)`, listing `raw[..caret]` with `ListShape::Sentence`, returning an empty list at `|tail` when nothing is nailed), or in-composition reselection (`LastNailedSegment` when `caret == 0` with segments nailed, listing only `nailed.last().raw_text` with `ListShape::Sentence`). `ContinuousResponse.listing_token` carries a non-zero 63-bit deterministic fingerprint of `ListingBasis` (`raw`, `nailed`, `scope`); when echoed in `CommitContinuous.listing_token`, a mismatch ignores the pick (`COMMIT_OUTCOME_IGNORED`). On a pick in `CaretPrefix` or `LastNailedSegment`, an empty `new_pending` finalizes the whole composition; a partial pick leaves the caret at `scope_len - consumed_bytes`; a completed scope jumps the caret to `new_pending.len()`. Every `Preedit` carries `raw_caret` (UTF-8 byte offset in `0..=raw_input.len()`, `0` when Idle) alongside `caret_utf16`. `GoodTaigiStroke.composing` keeps the GoodTaigi space/next key in candidate mode even when `raw` is empty during all-nailed reselection.

### deleteBackward Flow

Engine `delete_backward_continuous` (`engine/composing/src/transition.rs`) edits `raw` only; the display text is re-derived, never edited.

1. Pending tail non-empty: drop the raw char before the caret (at `caret == 0` outside a TPS Hanji conversion with segments nailed, un-nail the last segment keeping `pending` after the caret via `UnnailedCaret::AfterIt`; otherwise no-op) and re-render; pending and nailed both empty → exit to Idle
2. Pending empty, nailed non-empty: unnail the last segment — its `raw_text` becomes the new pending tail
3. Pending and nailed empty: exit to Idle

---

## Character Combinations (POJ Only)

| Input | Output | Unicode |
|-------|--------|---------|
| `oo` | `o͘` | U+006F + U+0358 |
| `nn` | `ⁿ` | U+207F |

- TL mode: no conversion, keeps original

---

## Tone Handling

TL / POJ pre-edit (`phonetics::api::normalize_tone`, permissive placement):

| Tone | Handling | Example |
|------|----------|---------|
| 1, 4 | Digit consumed, no mark (hidden) | `gua1`→`gua` |
| 2,3,5,6,7,8,9 | Convert to diacritic | `gua2`→`guá` |

The hidden digit stays in `raw` and in the learning key (`literal_learning_text`): `a1i1` and `ai1` both show `ai` but keep separate keys.

---

## Ownership

| Item | Location |
|------|----------|
| State machine (`Phase × Intent → (state', Effect[])`) | Rust `engine/composing` (`api.rs`, `transition.rs`, `derived.rs`) |
| FFI singleton + generation guard | Rust `engine/composing::EngineHandle` (read-only intents never reset — see below) |
| Tone-mark application + POJ doubletap (`oo→o͘`, `nn→ⁿ`) | Rust `engine/phonetics` |
| iOS bridge | `Engine/RustEngineBridge+Composing.swift` — one engine call per keystroke |
| iOS platform wrapper | `Input/Composing/ComposingManager.swift` (Observation + KeyboardKit context wiring) |
| iOS effect interpreter | `Input/Composing/ComposingDelegate.swift` (`UITextDocumentProxy`) |
| Android bridge | `engine/ComposingBridge.kt` |
| Android platform wrapper | `ime/text/composing/ComposingManager.kt` |
| Android effect interpreter | `ime/text/composing/ComposingDelegate.kt` (`InputConnection`; **must zero composing region via `setComposingText("", 1)` before `finishComposingText()`** to honor `clearPreeditWithoutCommit` semantics) |

**Read-only intents and threading.** `Intent::is_read_only()` (only `FetchAtPos`) never mutates composing state: `EngineHandle` answers them from a clone of the engine with the mutex released, then records the whole-buffer abbreviation rows it listed beside the state (`composing::ListedAbbreviations`) only while the generation and the composing state still match, and a generation mismatch on one returns `Engine::idle_snapshot` **without** resetting state or recording the generation — only the next mutating intent resets. This lets Android run the candidate fetch on `Dispatchers.Default` (`CandidateUpdateCoordinator`): a stale worker fetch can never wipe a newer context, and the coordinator re-validates `ComposingManager.stateToken()` (`rawInput`, `displayText`, `engineCaretUtf16`, `rawCaretBytes`, and `generation`) on Main before touching the strip. `engineCaretUtf16` tracks the engine's offset separately from the host-applied `composingCaretUtf16` so effect-free transitions never clobber the actual editor caret. `rawCaretBytes` disambiguates hidden tone digits where `engineCaretUtf16` aliases (e.g., `ka2|` vs `ka|2`), and `rawInput == ""` (non-null) stays eligible to fetch reselection candidates while `rawInput == null` clears the strip. `SmartbarManager` also records the published strip's `StateToken` so `CandidateClickHandler` drops stale taps before dispatching to the engine. A GoodTaigi key that picks by position (Next, Enter, hold to choose) finishes an outstanding fetch on Main first (`settleTaigiCandidates`). iOS / macOS / Windows fetch synchronously on their main threads and mirror the returned snapshot; the mismatch response they see is unchanged (Idle). `lexicon::EngineHandle` state is an `RwLock`, so a worker fetch's dictionary scan and the main thread's `Append` display render (compound-hyphen oracle) read concurrently.

Architectural contract — including Effect ordering rules + Android binding addendum — lives in [`architecture/composing-state-boundary.md`](../architecture/composing-state-boundary.md).

## Tests

| Platform | File | Coverage |
|----------|------|----------|
| Rust engine | `engine/composing/tests/{intent_coverage,invariants,lifecycle,proptest_sequences,continuous_phase}.rs` | State machine semantics + property-based tests |
| iOS wrapper | `TaigiKeyboardTests/ComposingManagerTests.swift` | Effect-execution order per intent |

| Input sequence | raw | Pre-edit |
|----------------|-----|----------|
| g u a | `gua` | `gua` |
| g u a 2 | `gua2` | `guá` |
| g u a 1 | `gua1` | `gua` |
| h o o 2 (POJ) | `hoo2` | `hó͘` |
