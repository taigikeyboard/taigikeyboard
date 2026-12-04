# Building TaigiKeyboard

How to go from a fresh clone to a build and a test run on one platform. You do
not need every toolchain: pick the row you work on.

| You work on | Host | Minimum to build and test |
| --- | --- | --- |
| Shared engine (`engine/`) | macOS, Linux or Windows | Rust, protoc |
| Android | macOS or Linux | engine + JDK 17, Android SDK, NDK r25+, cargo-ndk |
| iOS | macOS | engine + Xcode, swift-protobuf |
| macOS input method | macOS | engine + Xcode, swift-protobuf |
| Windows input method | Windows for the DLL; macOS or Linux for the compile gate (its `check-box` step needs the maintainer's Windows box) | engine + MSVC (Windows) or mingw-w64 (gate) |
| Linux input method | Linux; macOS for the compile gate | engine + the distribution packages below |
| Dictionary | any | Python 3.13+, Node 22+ |

## 1. Get the source

```sh
git clone --recurse-submodules --filter=blob:none \
  https://github.com/taigikeyboard/taigikeyboard.git
```

- `--filter=blob:none` fetches old file versions on demand. The full history is
  about 800 MB, almost all of it dictionary artifacts that are no longer
  tracked.
- `--recurse-submodules` fills `taigi-converter/` (the canonical TL / POJ / TPS
  converter, needed by `make dict`) and `corpus/taigi-typing/` (real sentences
  for manual testing; never a build input). Cloned without it:
  `git submodule update --init taigi-converter`. The large
  `corpus/taigi-corpus/` submodule stays empty unless fetched explicitly
  (`corpus/README.md`).

## 2. Install the tools

Rust comes from [rustup](https://rustup.rs). One Rust version is pinned for
every workspace, every CI job and every release build: the root
`rust-toolchain.toml` names it, and each Rust workspace (`engine/`, `desktop/`,
`macos/`, `windows/`, `linux/`, `web/`) repeats it in its own
`rust-toolchain.toml` beside its cross targets, so rustup installs both on
first use. Local clippy and rustfmt are therefore CI's. `make lint` fails when a
file names another version, or when your shell resolves another `rustc` (a
`RUSTUP_TOOLCHAIN` or `rustup override` of your own): `tools/rust-toolchain.sh
check`. To move to a new Rust, change every file in one pull request, together
with the fixes its new lints ask for.

`engine/rust-toolchain.toml` lists the iOS, macOS and Android targets, so the
first `cargo` run there downloads all of them. For engine-only work on Linux or
Windows, skip that with `RUSTUP_TOOLCHAIN=$(tools/rust-toolchain.sh)` (the
pinned version, host target only) — which is what CI does
(`.github/actions/setup-rust`).

Build tools and the Node major used by CI are pinned in
[`mise.toml`](../mise.toml):

```sh
mise install        # protoc, protoc-gen-swift (macOS), gitleaks, swiftformat, zig, cargo-zigbuild, cargo-ndk, uv, wasm-bindgen, wasm-opt, pyftsubset, biome, Node 22 (npm + npx)
```

Run it after installing Rust: `cargo-ndk` compiles with it. On macOS
`protoc-gen-swift` compiles too, with Xcode's Swift, so the first run takes a few
minutes.

You don't need to activate mise in your shell. `make`, `python3
tools/test_select.py --run`, the commit hook and `tools/secret-scan/gitleaks-scan.sh`
put these tools first on `PATH` through `tools/mise-path-prefix.sh`. It names each
tool, so your global mise tools stay out: a global `rust` under `mise exec` would
override `rust-toolchain.toml`. mise stops reading `mise.toml` when the file changes,
so run `mise trust` if `make` warns about it. For direct CLI calls to mise-pinned
tools (`node`, `swiftformat`, `biome`, `protoc`, `gitleaks`) in non-interactive shells
where mise is not activated, prefix the command with
`PATH="$(sh tools/mise-path-prefix.sh)$PATH"`.

Node 22 supplies `node`, `npm` and `npx` for web builds and `taigi-converter/`.
Python stays unpinned so mise does not shadow the interpreter holding your
dictionary pipeline packages.

Without [mise](https://mise.jdx.dev), install the same versions by hand. Each
entry point then uses what `PATH` finds. The
one that matters is **protoc 36.2**: it must match `protobuf-javalite` in
`android/app/build.gradle.kts` (javalite `4.36.2` is emitted by libprotoc
`36.2`). With any other protoc, `make protos` skips the Android Java and iOS
Swift binding regeneration and prints `protoc version drift — SKIPPING platform
proto regeneration` (the macOS Swift bindings are still regenerated). The
committed bindings stay valid, so the rest of the build still runs; you only
need 36.2 to change a `.proto` file.

Per platform, on top of that:

| Platform | Install |
| --- | --- |
| Android | JDK 17; Android SDK with platform 36; NDK r25+ (`sdkmanager`) |
| iOS / macOS | Xcode 26.6 (Swift 6.3.3) or newer (iOS 17 / macOS 14 deployment targets) — see below |
| Windows gate on macOS | `brew install mingw-w64` — see [`windows/README.md`](../windows/README.md) |
| Windows DLL | Windows 10 1809+ x64 with MSVC — see [`architecture/windows-release.md`](architecture/windows-release.md) |
| Linux | the packages in [`linux/README.md`](../linux/README.md) § System packages |
| Dictionary | Python 3.13+ with `python3 -m pip install -r dictionary/requirements.txt pytest`; Node 22+ for `taigi-converter/` (provided by `mise install`) |

**Minimum Xcode = the Xcode CI builds with.** The oldest supported Xcode is the
one `DEVELOPER_DIR` pins in `.github/workflows/macos-build.yml`, because that is
the only version CI ever compiles the Swift with; anything older is untested,
and an older Swift type checker can reject code a newer one accepts. Each Swift
target enforces it at compile time: `ios/Sources/TaigiKeyboard/Engine/ToolchainFloor.swift`
and `macos/Sources/TaigiInputMethodCore/Bootstrap/ToolchainFloor.swift` stop an
older Xcode with `TaigiKeyboard needs Xcode 26.6 (Swift 6.3.3) or newer`. When
CI moves to a newer Xcode, raise both files, this section and the
troubleshooting row in § Build setup in the same pull request.

## 3. One-time setup

```sh
make hooks          # gitleaks + personal-data checks on staged changes and the commit message
```

`core.hooksPath` is shared by every worktree of a clone. See
[`CONTRIBUTING.md`](../CONTRIBUTING.md) § Secrets.

## 4. Build and test

`make help` lists every root target.

| Platform | Build | Test |
| --- | --- | --- |
| Engine | `cargo build --workspace --manifest-path engine/Cargo.toml` | `make test` (`cargo test --workspace` in `engine/`) |
| Android | native libraries: `make android-libs`; app: `android/gradlew -p android :app:assembleDebug` | `android/gradlew -p android :app:testDebugUnitTest` |
| iOS | `make ios-libs`, then open `ios/TaigiKeyboard.xcodeproj` and build the keyboard extension | `xcodebuild -project ios/TaigiKeyboard.xcodeproj -scheme TaigiKeyboardTests -destination 'platform=iOS Simulator,name=<an installed iPhone simulator>' test` |
| macOS | `make macos-libs`, then `make -C macos build` | `make -C macos test` |
| Windows | on Windows: [`architecture/windows-release.md`](architecture/windows-release.md); elsewhere: `make windows-check` — its `check-box` step runs on the maintainer's Windows box over ssh and fails without it; run the box-free steps in [`windows/README.md`](../windows/README.md) instead | included in `make windows-check` |
| Linux | on Linux: `make -C linux build` (packages: `make -C linux deb`); on macOS: `make linux-check` | included in `make linux-check` |
| Web | `make web-check` (`mise install` first: `wasm-bindgen`, `wasm-opt`, `biome`, Node 22) · `make web-serve` (`pyftsubset` too) | `make web-e2e` (`pyftsubset` too; downloads Playwright's browsers on first run) |
| Desktop-shared crates | `make desktop-check` | included |
| macOS Rust workspace (`macos/crates`, the archive the app links) | `make macos-rust-check` | included |
| Dictionary | `make dict` | `python3 -m pytest tests`, run inside `dictionary/` (needs the `taigi-converter` submodule) |
| taigi-converter | — | `npm test` in `taigi-converter/` |

`make test-changed` runs only the rows the branch's changes need
(`tools/test_select.py`: engine crates plus their reverse dependencies, and
each touched platform); `BASE=<ref>` diffs against another base,
`PLATFORM=engine,macos` narrows it, and the script without `--run` only prints
the selection. Its iOS command names the maintainer's simulator; use the table's
command with your own.

The `cargo test` Makefile targets (`make test`, `make desktop-check`, etc.),
`make -C macos test`, and the `cargo test` / `swift test` steps run by
`make test-changed` print quiet/summary output by default (other selected
runners such as iOS `xcodebuild`, Android `gradlew`, and `make web-e2e` keep
their standard output); pass `VERBOSE=1` to restore full per-test output (and
`SWIFT_TEST_ARGS="--filter Foo"` to forward flags to `swift test` under
`make -C macos test`).

Before opening a pull request, run `make lint` — rustfmt, clippy, SwiftFormat and
Spotless, the same checks CI runs (`make fmt` applies the formatters).

Notes:

- `make build` runs `make protos`, `ios-libs`, `android-libs` and `macos-libs`
  in that order, so it needs macOS with every tool above. On one platform, run
  only that platform's target from the table.
- The Android JVM unit tests do not load the native library, so
  `:app:testDebugUnitTest` runs without it; installing or running the app does
  need it. The Swift and Java protobuf bindings are committed, so only a
  `.proto` change needs them regenerated (protoc 36.2, § 2). The engine's own
  Rust build always needs protoc.
- iOS signing: the project names the maintainer's development team. Pick your
  own team under *Signing & Capabilities* for a device build, and leave that
  change out of your commits.

## 5. Keep native artifacts in step with the engine

iOS, Android and macOS link pre-built engine binaries. After changing Rust or
dictionary sources, rebuild them before testing a platform, or the tests run
against the old engine and pass for the wrong reason:

| Your change touches | Run before platform tests |
| --- | --- |
| `engine/` (Rust, `Cargo.toml`) | the platform's native build from § 4 (`make ios-libs` / `android-libs` / `macos-libs`; `make build` on macOS does all of them) |
| a `.proto` file | `make protos` first (protoc 36.2), then as above |
| `dictionary/` | `make dict`, then as above |
| `desktop/`, `macos/crates/`, `macos/Cargo.*` | `make macos-libs` (or `make build`) before macOS tests — the archive the app links |
| platform-only Swift / Kotlin, docs | nothing |

Details and timings: [`architecture/build-artifacts.md`](architecture/build-artifacts.md).

## 6. Troubleshooting

### macOS input-method switching

Debug builds retain session handovers and key-delivery transitions in the
macOS unified log. These use Notice (and Error for rejected delivery), which
macOS [stores on disk within its retention limit](https://developer.apple.com/documentation/os/generating-log-messages-from-your-code).
Release builds still emit no application logs.

After a failure, read the recent history without needing a stream running
beforehand:

```sh
/usr/bin/log show --last 30m --style compact --predicate 'process == "TaigiInputMethod" AND (category == "InputController" OR category == "SessionCoordinator" OR category == "ComposingBackend")'
```

`session` is a process-local numeric identity; `tenure` changes on activation
and teardown. Follow `activate begin/end`, `claim`, `end begin/complete` and
`release` to reconstruct ownership. Activation makes a controller eligible
for input; it does not prove exclusive focus. `activation waiting` means an
additional controller left the current composition alone; `key selects`
records a handover confirmed by a key delivered to another active controller.
After the owner ends, a sole waiting controller resumes before the first key;
several waiting controllers require key delivery to select one.
`end superseded` records a teardown that yielded to a reactivation;
`replay discarded` records a stale reply.
The first delivered key after a lifecycle change records `key delivery ready`
or a rejection reason (`inactiveSession` / `missingClient`), and only a change
in that delivery state produces another record. No key contents, composition
text, document data or client queries are added by these diagnostics.

For verbose live output, use `make -C macos log`. Record the approximate
failure time and whether another switch restored input; retention is bounded
by macOS, so inspect the history soon after an incident.

### Build setup

| Message | Cause | Fix |
| --- | --- | --- |
| `protoc version drift — SKIPPING platform proto regeneration` | protoc is not 36.2 | `mise install`, or install protoc 36.2; harmless unless you changed a `.proto` |
| `mise cannot read mise.toml` | the file changed since you last trusted it | `mise trust`, then `mise install` for any new pin |
| `protoc-gen-swift not found` | swift-protobuf missing | `mise install`, or install the version in `macos/Package.resolved` |
| `TaigiKeyboard needs Xcode 26.6 (Swift 6.3.3) or newer` | the selected Xcode is older | install Xcode 26.6+ and `sudo xcode-select -s` it (or set `DEVELOPER_DIR`); then delete `macos/.build` and the project's DerivedData so no artifact built by the old Swift is reused |
| `cannot find 'AutocompleteEngineCollection' in scope` (or another missing KeyboardKit symbol after a package update) | Xcode reused a precompiled module from `DerivedData` built against an older KeyboardKit version | delete the project's `DerivedData/.../SourcePackages` and `Build/Intermediates.noindex/SwiftExplicitPrecompiledModules` (or **Product → Clean Build Folder**), then run `xcodebuild -resolvePackageDependencies -project ios/TaigiKeyboard.xcodeproj` |
| `cargo-ndk not found` | Android native build without cargo-ndk | `mise install`, or `cargo install cargo-ndk --locked` |
| `gitleaks is not installed` | `make scan-secrets` / the hook without gitleaks | `mise install`, or install gitleaks 8.30.1 — the version `.gitleaks-scanned` records |
| rustup downloads Apple / Android targets on Linux | `engine/rust-toolchain.toml` target list | `RUSTUP_TOOLCHAIN=$(tools/rust-toolchain.sh)` for engine-only work |
