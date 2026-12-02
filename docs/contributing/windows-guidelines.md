# Windows Project Guidelines

Rules for the Windows input method (`windows/`, Rust: TSF DLL + settings exe over the
shared engine). Read before modifying Windows code. Design record: `docs/architecture/windows-roadmap.md`.

## Host gates prove compilation

- Development happens on macOS; the Windows box is reached over ssh. Every PR passes `make windows-check`
  (`windows/Makefile` `check`) on the macOS host: the i18n check, `cargo test` for the
  `HOST_TESTABLE` crates (native), `cargo clippy --workspace --all-targets --target
  x86_64-pc-windows-gnu -- -D warnings` (full graph incl. rusqlite via mingw-w64), `cargo check`
  for the `MSVC_CHECKABLE` crates on `x86_64-pc-windows-msvc`, the GNU DLL link + export check
  (`check-dll`), `check-box` over ssh, and `cargo fmt --check`. `taigi-desktop-core` is tested
  in its own workspace (`make -C desktop test`). These gates prove compilation, not behaviour —
  behaviour is the dogfood run-book's job. Never claim "works on Windows".
- Put logic in `taigi-desktop-core` (`unsafe_code = forbid`, host-testable, in the `desktop/`
  workspace shared with Linux and macOS — `linux-roadmap.md` L2) whenever it does not need a
  Win32 handle. `taigi-windows-tsf` and `taigi-windows-settings` are thin shells. A change under
  `desktop/` reaches all three desktops: run `python3 tools/test_select.py --run` (desktop,
  Windows, Linux and both macOS gates, the macOS ones behind `make build`).
- Pin UI-framework versions to what has actually run on the Windows box: `windows-reactor` is a
  git dependency pinned to a commit SHA (W17; crates.io has only placeholders) — bump only in its
  own round, built and smoke-run on the box. The settings crate's real gate is `make -C windows check-box`
  (ssh MSVC clippy); the macOS gnu check is a type-check only (`reactor-setup` refuses gnu).
- The TSF DLL never links or loads WinUI / the Windows App Runtime (release-script import +
  manifest-marker gates). Bumping the `windows-reactor` pin changes the staged runtime set: the
  bump PR must add `[InstallDelete]` entries for every name in the PREVIOUS
  `build-support/windows-app-runtime-files.txt` that the new list drops (Inno never removes files
  a newer `[Files]` wildcard stops covering), and `build-support/resource.rs` must never emit an
  `RT_MANIFEST` (the linker embeds the runtime's). It also changes which runtime images the window
  actually maps: the bump round must re-dump a running settings window's install-directory modules
  ON THE BOX and update `taigi-windows-settings::prewarm`'s `RUNTIME_IMAGES` + its snapshot
  revision (`the_snapshot_belongs_to_the_pinned_reactor` goes red until it does). A name that
  starts loading without being listed costs nothing visible — the window just opens slowly again.
  Reactor exposes no keyboard events: the shortcut recorder uses a THREAD-scoped `WH_KEYBOARD`
  hook in `taigi-windows-platform` (RAII, `catch_unwind`, swallow down+up while recording,
  pass-through otherwise) — never a global hook, never a raw XAML object mutation.
- **A single-child content or slot takes exactly ONE view.** `Border::content`, `Button::content`
  and every non-collection `SlotView::new` resolve to one native root; `View::fragment` /
  `View::keyed_fragment` flatten to one root per child, so a fragment in one of those places is
  `PumpError::StructureUnsupported` — an unhandled `E_FAIL` out of `OnLaunched`, which XAML turns
  into a PROCESS FAIL-FAST with no message anywhere but Windows Error Reporting. Group the
  children in a panel (`StackPanel::keyed_children` to keep their identity); `SlotView::collection`
  only works on slots the reactor marks as collections, which `ExpanderSlot::Content` is not.
  The compile gates cannot see it. `cards::frame` stacks what it is given
  so that one card helper cannot fail this way, and every pane is mounted headlessly by
  `winui::pane_planning` against the reactor's `RecordingRuntime` — **a new pane belongs in that
  test.** The net reaches each pane's LAUNCH state only: a subtree behind user state (a dialog,
  a busy overlay, a search result row) is `View::empty()` there and is still dogfood-only.
- **A DirectWrite object is dropped BEFORE the factory that built it.** A collection, format,
  layout or inline object does not keep its factory alive, and DirectWrite reads factory-owned
  state when a layout resolves a family — so one that outlives its factory faults inside
  `DWrite.dll` (`0xc0000005`), in the HOST process, with nothing of ours on the stack.
  `font_file::load` therefore takes the caller's factory: the TIP passes its own
  `RenderFactory::dwrite`, the same one every text format is made on and the one the bundled
  roster already uses. A violation kills whichever host the user is typing in once a custom
  typeface is selected.
  Corollary: **field order is drop order** — a struct holding both a factory and things built
  from it declares the factory LAST (`RenderFactory`, `CandidateWindow`).

- **An index-valued property must never name a row the render is still inserting.** Reactor plans a
  node's PROPERTIES before its children, so `ListView::selected_index` reaches XAML ahead of the
  items of the same render; an index the native list does not number yet is `E_INVALIDARG`, and
  reactor turns a failed native command into `std::process::abort()` — a silent `0xc0000409` with
  no panic and nothing in the log but Windows Error Reporting (e.g. five rows on screen, the render
  adding a sixth, index 5 selected). Every dynamic list goes through `winui::list_selection`: the render that changes the
  rows draws no selection, an effect reports the rows once the native commands applied, and the
  render after that carries the index — which also means a selection EVENT is resolved through the
  rows XAML holds (`SettledRows::key_at`), never through the model's newer ones. The effect's
  cleanup withdraws the report, so a list rebuilt with its pane starts unsettled. Reactor has the
  same guard on its OWN re-apply path — `with_controlled_collection_preserved` skips an index the
  collection does not number (`native/winui/mod.rs:2986-3013`) — and only the direct `SetProperty`
  at `mod.rs:1955-1977` sets one unchecked; upstream that is a one-comparison fix, but the pin is
  a SHA and a bump is its own round, so `list_selection` is what holds until then. The same hazard
  belongs to every children-fed, index-selected element (`GridView`, `FlipView`, `Pivot`,
  `TabView`, `RadioButtons`) — none is used today; give the next one the same treatment.
- **A lang-bar item's menu is drawn by us, not by TSF.** The Windows 8+ taskbar input indicator
  hosts `GUID_LBI_INPUTMODE` and routes clicks to `ITfLangBarItemButton::OnClick`; it never drives
  `InitMenu`, so a `TF_LBI_STYLE_BTN_MENU` item shows nothing at all there. The item is a
  `TF_LBI_STYLE_BTN_BUTTON` and `lang_bar::show_popup` builds a Win32 popup — mozc
  (`tip_lang_bar.cc:196-240`) and khiin-rs (`lang_bar_indicator.rs:53-58`) both do exactly this.

## desktop-core is the behaviour oracle

- **desktop-core and its tests are the behaviour oracle for the three desktops** — macOS, Windows,
  Linux (`docs/architecture/macos-desktop-core-roadmap.md` D8). A rule lives once in the shared
  crates — `taigi-desktop-core` (key path, settings model, candidates, symbols), with
  `taigi-desktop-storage` / `taigi-desktop-update` for storage and the update check and
  `engine/userdata` for the user-data stores; a platform difference is a `DesktopPlatform` branch
  with a test per platform, or a named shell divergence. Drift between the desktops is a bug.
- macOS keeps some shared behaviour in Swift by design — candidate-window geometry, settings
  storage in `UserDefaults`, the global shortcuts, the update flow (roadmap § Outside this plan).
  There the shared crates' tests are the reference for Windows and Linux; a known macOS difference
  is listed in the roadmap (§ Found while auditing, e.g. candidate metrics) and stays open until
  decided, rather than being "fixed" on either side.
- A rule in the Rust states itself and names its test; it does not cite a Swift file as its
  source. A `*.swift` cite in a Rust comment points at a live Swift twin, a shell port of a macOS
  view, an iOS counterpart or pinned history.
- Named shell divergences: WinUI 3 chrome (not SwiftUI; window frame not persisted, label click does not toggle a switch, 外觀 mode is a native pop-up — macOS has no such row, following the system's appearance (HIG, Dark Mode), the width floor is 600 so `NavigationView` can compact its pane), ⌘→Ctrl / ⌃→Alt modifier mapping, AppContainer
  hosts run on defaults, Windows toast instead of `UNUserNotification`, the `.taigi` backup on
  the Learning Records pane (as on macOS; the phones give it a page of its own).

## TSF / COM discipline

- Every exported COM method body is wrapped in `catch_unwind`; the release profile stays
  `panic = "unwind"`. A panic must never cross into the host process.
- `DllCanUnloadNow` returns `S_FALSE` forever; `DllMain` only stores the HINSTANCE (no threads,
  no COM, no file I/O).
- Engine + dictionaries initialise lazily on the first key the TIP handles, never in `Activate`.
- Edit sessions: `TF_ES_SYNC | TF_ES_READWRITE` from inside the key sink, or from the UI-less
  element's host-initiated `Finalize` / `Abort` (same key path, refused when the engine is busy).
  Never call `RequestEditSession` from a WndProc or timer callback.
- `ITfThreadMgrEventSink::OnSetFocus` (and the other focus / context sinks) only flag state and
  post the window's hide (`PostMessage`), then return. The candidate window is shown / hidden
  after the edit session returned, never inside it.
- Every `HWND` owns nothing: the `PopupWindow` owns the handler box, the window borrows a pointer.
  Monitor / DPI queries, popup creation and placement (`show_at`'s `SetWindowPos`) and the tray
  menu (`TrackPopupMenuEx`) run inside the per-monitor-v2 thread scope (`with_per_monitor_dpi`):
  every TIP call runs on the host's thread, and a DPI-unaware host's context would scale
  physical pixels a second time and bitmap-stretch new windows. The scope restores the host's
  context on drop, so a panic caught at the COM boundary cannot leave the thread switched.
- `OnTestKeyDown` and `OnKeyDown` run the same classifier — terminals skip the former.
- Every `unsafe` block carries a `// SAFETY:` comment (`rust-ffi-safety.md` §3).
- Verify any Win32/TSF API shape against the `windows` crate metadata (`cargo doc` / the crate
  source under `~/.cargo/registry`) before use — parameter shapes (`Ref<T>`, `BOOL`, `PCWSTR`)
  differ between crate versions. `doc-lookup.md` applies: TSF is a framework API. The generated
  SIGNATURE is not the contract: read the wrapper's BODY too (see the next bullet).
- **A Win32 or COM call that FILLS a buffer we read back goes through
  `taigi_windows_platform::os_out_buffer` (free functions) or `taigi-windows-tsf`'s
  `com_out_buffer` (COM methods) — never the `windows` crate's `&mut [T]` wrapper.** Those
  wrappers hand the OS `core::mem::transmute(slice.as_ptr())`, a READ-ONLY provenance; writing
  through it is UB, and an optimized build folds the caller's reads of the buffer back to its
  initializer — e.g. every keyboard modifier reads as "not held" in release builds
  (`os_out_buffer`'s module doc carries the measurement). Invisible to every gate the project runs: it does not reproduce in debug,
  `check-gnu` / `check-msvc` are compile gates, and the host tests cannot reach a Win32 handle.
  `windows/clippy.toml` denies the wrappers already wrapped; add the next one there as it is
  wrapped (the enabled feature set holds ~138 more of the same shape).

## Data + settings

- `%APPDATA%\TaigiKeyboard\` for `settings.json` + the four user DBs (incl. `learned_phrases.db`); the install dir for
  dictionaries and fonts, resolved from the DLL's module path. No registry-stored settings.
- The user DBs are the engine's (`engine/userdata`): one schema per store for every platform
  (`frequency.rs`, `association.rs`, `custom_dictionary.rs`, `learned_phrases.rs`); the desktop
  opens them `JournalMode::Wal` with the reader / writer `busy_timeout`s in
  `userdata/src/database.rs`. Writes are best-effort (AppContainer hosts cannot write).
- Settings are live-read (invariant §11): the TIP re-reads on mtime change; the settings exe
  writes atomically (tmp + rename).

## Release

- The installer is built and staged by the monthly train (`desktop-train.yml` on the 1st) or a hotfix
  `make desktop-patch PLATFORM=windows` (any machine with `gh`), both running the GitHub-hosted
  `windows-build.yml` onto the **draft** `desktop-<version>` release; `make windows-release` (a Windows
  host, Git Bash) is the by-hand path (`docs/architecture/windows-release.md`). Nothing reaches a user
  until the draft is published — `desktop-publish.yml` on the 5th after the maintainer's approval, or
  by hand for a patch (apart from the beta links posted to Discord) — and the publish
  runs the announcement itself (`docs/architecture/desktop-release.md`). Never dispatch any of it
  without the maintainer's explicit release instruction.
- Releases currently ship unsigned — policy and the package admission rule: `docs/architecture/windows-release.md` § Signing status (the single source; do not restate it).
- Signing, when a certificate exists, is by thumbprint (`WINDOWS_SIGNING_THUMBPRINT`); the updater
  pins the signer's LEAF, so a certificate rotation costs the in-app Authenticode check for the
  copies signed with the old one (`windows-release.md` § Notes). Both binaries and the installer
  carry VERSIONINFO `ProductName = TaigiKeyboard` + `ProductVersion = <workspace version>` — the
  updater's package check reads them; keep the `build-support/resource.rs` block and the `.iss`
  `VersionInfo*` directives in step.
- Version source of truth = `windows/Cargo.toml` `[workspace.package] version`, written only by
  `make version-desktop YYYY.M.P` (the desktop train — macOS + Windows + Linux share one number;
  iOS + Android are the separately numbered mobile train).
