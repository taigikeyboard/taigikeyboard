# Cross-Platform Alignment (iOS ↔ Android)

iOS and Android are two shells over one Rust engine. Align them on **intended behaviour**, not on API calls; logic both phones need belongs in the engine (`rust-migration-policy.md`). Observable contracts live in `docs/architecture/behavioral-invariants.md`; the Rust / native ownership inventory in `docs/engine/migration-inventory.csv`.

## 1. Refactors freeze behaviour

A refactor may move code; it does not change what the user sees or what is persisted. Two exceptions, each named in the PR:

### 1a. Emergency

Security hole, reproducible crash, or loss of user data (custom dictionary, frequency, settings). Mirror the fix on the other platform or say why not; if it changes an invariant, update `behavioral-invariants.md` and its test in the same PR. Performance, UX glitches and "while we're here" fixes are not emergencies — they get their own round.

### 1b. Parity correction

A refactor exposes an existing iOS / Android divergence and forces a choice. Correct toward the documented invariant, describe before / after on both platforms, pin the result with a test on both, and keep it out of unrelated refactor work. Not a route for feature work.

### 1c. Shared-core candidates

A file marked `// MARK: - Shared-Core Candidate` (Swift) or `// region Shared-Core Candidate` (Kotlin) is pure platform logic with no platform dependency. The marker is a dependency contract, not a claim that the logic is in the engine. Roster: `native_keep` rows of `migration-inventory.csv`; marker syntax in `ios-architecture.md` §5 / `android-guidelines.md` §1.

| Criterion | Swift | Kotlin |
|---|---|---|
| Framework imports | Foundation only | Kotlin stdlib only (+ the project's `engine/*Bridge.kt`) |
| Engine calls | `RustEngineBridge` allowed | `engine/*Bridge.kt` allowed |
| Singletons | no `*.shared`, no KeyboardKit settings store; settings arrive as `EngineSettingsProvider` | no `object` / companion mutable state, no `Application` / `BuildConfig` reach-in; settings arrive as `EngineSettingsProvider` |
| I/O | no `FileManager`, App Group, `Bundle`, DB | no `File`, DB, SharedPreferences, DataStore |
| Clock | caller passes the time | caller passes `nowMs` |
| Concurrency / side effects | no `NotificationCenter`, `Timer`, `DispatchQueue.main`, `@MainActor` / `@Published` / `ObservableObject` | no coroutines / `Dispatchers`, no `java.util.concurrent` |
| Logging | `LoggerBackend` protocol only | `LoggerBackend` interface only |
| External | no URL building, no network | same |

A new tunable constant in a candidate is mirrored on the other platform in the same PR (§3a).

## 2. Where each concept lives

Same concept, different names — check both columns before porting. Paths: iOS under `ios/Sources/TaigiKeyboard/`, Android under `android/app/src/main/java/com/siansiansu/taigikeyboard/`.

| Concept | iOS | Android |
|---|---|---|
| Engine bridge | `Engine/RustEngineBridge+<Domain>.swift` | `engine/<Domain>Bridge.kt` (DTOs top-level in the same file; Kotlin cannot nest them into `RustEngineBridge` from another file) |
| Composing executor | `Input/Composing/ComposingManager`, `ComposingDelegate` | `ime/text/composing/ComposingManager`, `ComposingDelegate` |
| Key events | `Actions/ActionHandler` + `+KeyActions` | `ime/text/keyboard/TextInputKeyHandler`, `ime/text/TextInputManager` |
| Candidate taps | `Actions/ActionHandler+Suggestions` | `ime/text/candidates/CandidateClickHandler` |
| Candidate strip | `Candidates/Views/CandidateView` | `ime/text/candidates/CandidateStrip`, `ime/text/smartbar/` |
| Autocomplete | `Candidates/Services/{Taigi,English}AutocompleteService` | `ime/text/candidates/{Taigi,English}AutocompleteService` |
| Next word | `NextWord/NextWordController` | `ime/text/nextword/NextWordController` |
| Dictionary / user data clients | `Lexicon/Services/` | `ime/dictionary/` |
| Settings store | `Settings/SharedSettings` (`SettingsKey`) | `ime/settings/PrefHelper` (`PreferenceKeys`) |
| Engine settings | `Settings/EngineSettings`, `EngineSettingsProvider` | `ime/settings/EngineSettings`, `EngineSettingsProvider` |
| Service graph | `ServiceGraph/CompositionRoot` | `ime/core/CompositionRoot` |
| Keyboard theme | `Theme/` (model) + `Styling/` (render) | `ime/theme/` + `ime/text/keyboard/KeyContent` |
| Keyboard layouts | `Layout/TaigiLayouts.swift` (code tables) | `assets/ime/text/` JSON + `ime/text/layout/LayoutManager` |
| Long-press callouts | `Callouts/` | `ime/popup/` + `LayoutManager` tone marks (engine `GetToneVariations`) |
| Overlays | `Overlays/` | `ime/text/overlays/` |
| App tabs | `App/Tabs/<Tab>/` (`*Tab`, `*View`) | `ui/tabs/<tab>/` (`*Screen`) + `settings/*Activity` |
| i18n runtime | `Strings/` | `i18n/` |

## 3. Name every divergence

When the same behaviour needs different code, the PR names the divergence and classes it **intentional** (platform-imposed, keep) or **pending** (to reconcile). Silent divergence is what this rule prevents.

Intentional today:

- Key-press haptics: Android drives `Vibrator` directly; iOS cannot bypass the System Haptics master (`behavioral-invariants.md` §36 `INVARIANT_KEYPRESS_FEEDBACK_APP_TOGGLE_GATE`).
- Emoji palette: iOS vendored `ISEmojiView`; Android Compose palette (`docs/ui/emoji.md`).
- Layouts and callouts: Swift tables on iOS, JSON assets on Android (loader modeled on FlorisBoard's).
- Settings UI: SwiftUI `Form` + SF Symbols on iOS; the `ui/components/` row kit + `TaigiIcons` on Android; native toggle colours on each (`ui-style-guide.md` § Switch / Toggle).
- Committed-text deletion: Android sends a raw key only to `TYPE_NULL` editors (`android-guidelines.md` §5); iOS always uses `deleteBackward()`.
- Default keyboard font: iOS `system`, Android `openHuninn` — iOS bundles rare-character fonts Android does not (maintainer 2026-10-12).
- Spacebar: iOS long-press drags the cursor (KeyboardKit); Android horizontal swipe moves the cursor and long-press opens the IME picker (Gboard / FlorisBoard convention). While composing, the Android spacebar ignores the swipe.
- Layout conventions: Android English bottom row carries `,` `.` and the number row has fraction / superscript popups; iOS symbols bottom row has the emoji key where Android has the numeric-pad key. Letter-page bottom rows with a `,` key put it after the emoji key on iOS (`123 😊 ,`, the iOS keyboard's emoji-next-to-123 slot) and before it on Android (`?123 , 😊`, Gboard's order); custom layouts keep the same stored order and each platform renders its own.
- Split keyboard, odd rows: Android repeats the center key in both halves (`g` on the 9-key home rows, `v` on the Shift rows, Gboard-style); iOS gives the extra key to the left half (`a s d f g | h j k l`) and puts an invisible hit zone at each half's inner edge, half a letter key wide and at most a quarter of the gap, typing the other half's nearest key (`SplitKeyboardLayout.innerHitZoneWidth`). The far thumb reaches the key either way; iOS does not show a key twice. A repeated space bar is the same on both.
- Feedback and pickers: Settings reset gives a haptic on iOS and nothing on Android (a failure toast only); a dictionary search result opens an action sheet on iOS, expands inline on Android.

Pending today (the feature ships on one mobile platform and the other is to follow; when it does, it becomes an `INVARIANT_*` entry in `behavioral-invariants.md` with a test on both platforms):

- Space-bar flick: iOS only, Android to follow. With Flick Space Bar to Switch EN / Taigi on (off by default), a quick left or right flick on the space bar switches between English and the Taigi input mode used last; Android's horizontal swipe moves the cursor, so the switch needs its own gesture there. Keep the switch itself: English from any Taigi mode, from English the Taigi mode English was entered from, a flick while composing commits the composition as it stands (no space, no TPS syllable boundary) and then switches, nothing switches under a panel, and a touch ends as a space or a switch, never both.
- Split keyboard: iOS here, Android in #1272 (#1005); both follow Android `SplitKeyboardPolicy`. One Split Keyboard toggle, on by default, stored under `keyboard__split_keyboard_enabled` on both. The rows split by themselves when the keyboard is at least 600 pt/dp wide on a large screen (smaller screen side at least 600) or, on Android only, with a vertical fold, only on the letters and the two symbol pages; the gap is max(18% of the width, 96, width − 2 × 300), capped so each half keeps 180, else no split. A space bar at or before index max(`(count + 1) / 2`, 4) repeats at the inner edge of both halves; other rows break at the midpoint (TPS's late-space bottom row too), with the odd-row difference listed under Intentional. Keys of a half take Android's split ratios in letter keys, the same in portrait and landscape: Shift / Backspace 1.2, Return 1.2, the 文 key 1.2, the bottom-row system keys 0.95 (`KeyboardLayoutSolver` SPLIT_*). The label is Hun-khui (分開), from the shared `i18n/` tables. One-handed mode takes precedence without clearing the setting; the in-keyboard settings panel shows the toggle only where the window can split, the host Settings always. The toolbar keyboard callout offers Split on Android only where the window can split and the current page can split (#1272); iOS offers it for the pages that split wherever a tap can split the keys: where the window splits by itself it toggles the setting, elsewhere it forces a split that is never stored and lasts until tapped off, a one-handed side is picked, or the screen size changes (fold / unfold, rotation), with the same gap narrowed to keep halves of 200 pt but no narrower than 64 pt, and halves of at least 180 pt (iOS-only constants, Android has no forced split: 66 pt and 200 pt halves on the 466 pt outer screen of a book-style foldable in portrait, 64 pt on a 430 / 440 pt iPhone in portrait). On a keyboard under 424 pt (the narrower iPhones in portrait) not even the forced split fits, so the callout hides the cell (`SplitKeyboardTrigger.canOfferSplit(metrics:)`). Other iOS-only differences: no hinge detection or hinge clearance, on purpose (Android reads the fold because it runs on many foldable shapes; on the one foldable iPhone so far the size rule already decides, its outer screen, 466 × 678 pt, never splitting by itself and its unfolded inner screen, 626 pt and up, splitting, and the centred gap covers the crease; iOS 27.1's `UIView.ReservedRegion` (`.division`) and `UIHingeInteraction` are the counterpart to revisit when there is more than one foldable iPhone), and the key-press preview balloon keeps KeyboardKit's size where Android sizes popups in portrait proportion. Keep `SplitKeyboardLayout` / `SplitKeyboardTrigger` constants, all but the iOS-only `manual*` ones, equal to `SplitKeyboardPolicy`'s.

### 3a. Invariants: constants, tests and docs move together

- Behaviour that must match carries an `INVARIANT_*` label in `behavioral-invariants.md`. A rule both platforms compute belongs in the engine (examples: `IsAttachingPunctuation`, `ExternalLookupDigitForm`, `DictionarySearchRow.sources`); a mirrored platform pair is the fallback for what cannot move.
- A mirrored constant carries `// CROSS-PLATFORM INVARIANT — mirrors <other file>[:<symbol>]. Drift causes silent divergence.`
- The pinning test names its label: a `// INVARIANT_<LABEL> (<doc> §N)` comment above it, or a name prefix (`fn invariant_<label>_…` / `func testINVARIANT_<label>_…` / `fun INVARIANT_<label>_…`). CI `INVARIANT labels` (`tools/invariant_labels.py`) fails when a documented label is in no test; `tools/invariant_labels_pending.txt` only shrinks.
- Changing an invariant constant updates iOS source, Android source, `behavioral-invariants.md` and the test in one PR.

### 3b. Verify a divergence before asserting it

Before writing "iOS does X, Android does Y", grep both sides case-insensitively for `(matches|mirrors) (the )?(iOS|Android)` and `CROSS-PLATFORM INVARIANT`. Such a comment means parity was intended — an observable difference there is a bug, not a design choice.

## 4. Boundaries

### 4.1 Engine non-goals

The engine never owns, and these stay in Swift / Kotlin:

- Candidate UI navigation, layout and styling — the engine returns neutral candidate values (as `khiin-rs/protos/src/command.proto:114` leaves display to the client).
- Platform text-region types (`NSRange`, `UITextDocumentProxy`, `InputConnection`, `EditorInfo`, view types) — protos carry strings, numbers and engine value types only.
- KeyboardKit / Android IME bindings.
- Asset copy and path resolution (`Bundle.main`, `filesDir`, `AssetManager`) — the engine receives a path or handle (`docs/architecture/data-artifacts-portability.md` §7).
