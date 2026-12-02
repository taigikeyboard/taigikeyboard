# Rust Migration Policy

Rules for any platform impl → Rust engine swap, new Rust slice, `.proto` addition, or platform-mirror delete. Companion to `docs/contributing/rust-best-practices.md` (how the Rust code itself should look).

## 1. Four design goals per slice

Every Rust slice meets these four goals:

1. **High cohesion, low coupling.** Each crate owns one engine concern; dependencies flow one-way down the layer graph (`rust-best-practices.md` §1a) — a domain crate may depend on lower domain/leaf crates (`composing→lexicon/ranking/phonetics`, `lexicon→mmap-host/ranking/phonetics`) plus `protos` for the RPC façade, but **never** upward on `dispatch`/FFI. Cross-module deps minimal and explicit.
2. **Rust idioms.** Typed `thiserror` errors, `prost` proto, sync-only, no `panic!`/`unwrap()`/`expect()` on unvalidated input (use `Result` for recoverable paths). `unsafe_code = "forbid"` on domain crates — `unsafe` is confined to the FFI crates plus the documented `mmap-host` carve-out. Canonical detail: `rust-best-practices.md` §2 (errors) / §3 (crate+type choices) / §8 (non-goals, incl. mutable process state only in `handle.rs` singletons; immutable `Lazy` tables OK) + `rust-ffi-safety.md` §1.3 (`Mutex<Engine>` guard) / §3 (`unsafe`).
3. **Single responsibility naming.** File name = role (`trie.rs` not `util.rs`); function name = action verb (`lookup_prefix` not `process`); variable name = content (`row_ids` not `result`). One file / function / variable = one thing.
4. **Idiomatic file organization.** Defer to Rust convention: tests live inline via `#[cfg(test)] mod tests { }`. Files split by sub-concern (cohesion-driven), not by line count; there is no LOC cap. Use length as a smell signal — "does this file actually own one concern?" — not a blocker. A 650-LOC file with one concern + cohesive tests reads better than 2 files with `#[path]` indirection.

Examples already aligned: `engine/nextword/{lib,api,requests,handle,decide,filter,scorer}.rs` — 7 files for 1 crate, each owning one concern. `engine/composing/{lib,api,requests,handle,transition,derived,conversion,commit_text,telex}.rs` + `continuous/` / `shadow/` / `lattice/` / `syllabifier/` — same pattern. Platform-side bridge files split by slice too (`RustEngineBridge+<Slice>.swift`).

## 2. No slice toggles

Each slice ships as a **direct swap** with no fallback code path. The old Swift/Kotlin implementation is deleted in the same PR. No `useXxxRust: Bool` toggle, no parallel implementations.

- Solo maintainer with direct release control; revert-PR + cut hotfix is the rollback mechanism.
- Dogfood gate is the production gate (S1/S2/S3 + no dismiss + leak-free, defined in `docs/contributing/known-pitfalls.md`).
- Toggle adds permanent cost: dual-path maintenance, doubled test matrix, binary growth, rotting dead code.
- Reference IMEs (McBopomofo, khiin-rs) don't toggle engine implementations.
- If a slice "feels like it needs a toggle", that signals the slice is too large — split it.

## 3. Bridge swap preserves the surrounding pipeline

When swapping `OldHelper.x(...)` → `RustEngineBridge.x(...)`, the bridge op is rarely a 1:1 replacement. The original call site often has:

- Adjacent preprocessing (e.g. NFD normalization before a tone strip).
- Mode/flag mapping that forwards every enum case (e.g. ENGLISH stays ENGLISH instead of collapsing to TL).
- Joiners / separators (iOS `joined(separator: " ")`, Android `joinToString(" ")` — a space, not `""`).
- Per-token decision branches (e.g. `or_maps_to_er` is a per-vowel-token override inside `to_zhuyin`, not a whole-string `.replace("er","or")`).

When the swap drops or collapses these, the bridge call appears to "work" but produces subtly wrong output on edge inputs (POJ `o͘`, multi-syllable, dialect toggles, English mode).

Procedure for each swap:

1. Diff before vs after with 5-10 lines of context, not just the call line.
2. Check NFD / case / mode / joiner / special-case logic preservation.
3. Cross-check iOS vs Android side-by-side — divergence is a strong tell that one swap dropped something.
4. Add regression-prone modules (NFD-before-tone-strip, exhaustive mode `when`/`switch`, per-token vowel overrides, multi-syllable joiner) to the pre-implementation review explicitly.

A symbol grep does not catch this: dropped preprocessing is not a symbol reference.

## 4. Proto generation: triple-touch on new .proto

When adding a new `.proto` file under `engine/protos/proto/`, update all three:

1. `engine/protos/build.rs` (Rust side via `prost`).
2. `engine/scripts/gen-platform-protos.sh` — both `--swift_out` and `--java_out=lite` blocks.
3. Run `make protos` (`make build` runs it first) and commit the regenerated `.pb.swift` (iOS + macOS) + `.java` (Android) files in the same commit or the immediate next commit. Platform bindings are checked into git, not generated at build time.

`engine/scripts/gen-macos-protos.sh` globs `proto/*.proto` and runs as part of `make protos`, so the macOS tree needs neither an edit nor a separate command — only the commit of its regenerated output.

**`protoc` upgrades are a coupled change.** The pinned protoc and the skip-on-drift behaviour: `docs/BUILDING.md` §2 — a changed `.proto` on a drifted machine leaves the bindings **silently stale**. To move the pin, set `TAIGI_ALLOW_PROTOC_DRIFT=1`, bump the javalite pin in `android/app/build.gradle.kts` + `mise.toml` + the digests in `.github/actions/setup-protoc/action.yml` and commit the full regeneration in the same PR, then re-run the Android debug / unit-test / release-R8 gates.

Without this, bridge code references generated types that don't exist; the build silently breaks until next ad-hoc regen.

## 5. Path G — delete platform mirrors when slice migrates

When a slice ships to Rust, delete the Kotlin/Swift mirror sources and their JVM unit tests in the same slice, rather than keeping them as JVM-test compat shims.

- Solo maintainer; real-device dogfood is the production gate; Rust workspace has comprehensive algorithm tests.
- Reference IMEs (`khiin-rs`, `McBopomofo`) ship thin bridges with no platform-side math test coverage.
- iOS XCTest can stay because `xcframework` links statically into the test binary; iOS-side FFI-boundary parity tests (`RustEngineBridgeTests`, `RustEngineBridgeNextWordTests`, etc.) keep their value.

Procedure when slice swaps `PlatformHelper.x()` → `RustEngineBridge.x()`:

1. Delete `PlatformHelper.{swift,kt}` whole file (or migrated functions if the file has out-of-slice helpers).
2. Delete the corresponding `*Test.kt` JVM tests entirely. Verify parity tests in `engine/<crate>/tests/*.rs` cover the deleted JVM cases before deletion.
3. Fold non-migrated platform callers (cold-start fallbacks, URL builders) into the Rust round-trip too.
4. Delete any JVM test that no longer compiles because it references symbols an earlier slice removed — `git grep` the deleted symbols inside `src/test/`.

Out of scope (still platform-owned): UI layer (KeyboardKit / Jetpack Compose), IME lifecycle, settings storage backends, logging sinks, URL semantics in URL builders.

## 6. User-data SQLite is engine-owned

The engine owns the four user-writable stores; the platform supplies only the directory (iOS App Group container, Android app storage, macOS Application Support, `%APPDATA%` / XDG) and the UI:

- `user_association.db` (NextWord user-learned bigrams)
- `user_frequency.db` (per-word selection frequency)
- `custom_dictionary.db` (user-added entries)
- `learned_phrases.db` (engine-learned phrases from consecutive picks)

Schema, migrations, pragmas, capacity / eviction, reset, CSV and `.taigi` serialization are written once in Rust. New platform code never opens these files with a native SQLite API. Migration plan and status: `docs/architecture/user-data-engine-roadmap.md`.

Why one implementation: per-platform stores drift (version namespaces, journal modes, wipe and CSV behaviour diverged when each platform owned its own), and no platform needs a native-only capability (no OS backup of these files, no iCloud KVS, no file protection / SQLCipher; the App Group is only a path).
