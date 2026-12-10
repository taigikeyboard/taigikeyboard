# i18n codegen

Canonical app-UI string sources live in `i18n/*.json` (one file per namespace, ARB-shaped). This
tool generates the platform artifacts; **do not hand-edit the generated files.**

## Commands

| Command | Effect |
|---|---|
| `make i18n` | Regenerate all artifacts from `i18n/*.json` (commit the result). |
| `make i18n-test` | Run every `tools/i18n/test_*.py` (codegen core and suggestion apply). |

Translation suggestions: an issue filled from the translation form (`.github/ISSUE_TEMPLATE/translation.yml`,
linked from taigikeyboard.tw/translate) becomes a PR through `.github/workflows/i18n-suggestion.yml`, which runs
`apply_suggestion.py` (validates the input, changes every language the contributor edited for that one text in place,
in `i18n/*.json` or `i18n/content/*.json`, so one text's languages arrive as one PR)
and `generate.py`.

Staleness is guarded automatically by `tools/i18n/check.py` (fails when any committed artifact differs
from what `i18n/*.json` generates):

- **CI** — the `i18n` job of `.github/workflows/codegen-lint.yml` runs every `tools/i18n/test_*.py` and
  `check.py` on every PR / push that touches `i18n/**`, `tools/i18n/**`, `ios/Localizable.xcstrings` or the
  translation issue form. This is the only
  gate for iOS, which has no build-time guard.
- **Root lint** — `make lint` (`make lint-i18n`) runs `tools/i18n/check.py`.
- **Android** — the Gradle `checkI18nGenerated` task runs `check.py` on `preBuild`, so
  Android Studio / archive / `assemble` builds cannot link stale output.
- **macOS** — `macos/Makefile`'s `i18n-check` is a prerequisite of `build` and `test`, and
  `macos/scripts/bundle-app.sh` runs the same check itself (it invokes its own `swift build`, so
  `make bundle` / `make install` / calling the script directly are all gated).
- **Windows / Linux / desktop crates** — `windows/Makefile`, `linux/Makefile` and `desktop/Makefile`
  each have an `i18n-check` target that `test` (and so `check`) depends on.

## Generated artifacts (Android)

- `android/app/src/main/res/values/strings_i18n.xml` — Hanji default (the native-resource path).
- `android/app/src/main/java/com/siansiansu/taigikeyboard/i18n/generated/` — `StringKey`,
  `GeneratedTaigiStrings` (TL/POJ map), `L10n`
  (typed Compose accessors for plain keys), `StringResolverFormats` (typed non-Compose
  `StringResolver.<key>(args)` accessors for format keys). Excluded from spotless via `**/generated/**`.

## Generated artifacts (iOS)

- `ios/Localizable.xcstrings` — native English/Japanese String Catalog localizations only.
- `ios/Sources/TaigiKeyboard/Strings/Generated/GeneratedTaigiStrings.swift` — Hanji, Tâi-lô,
  and Pe̍h-ōe-jī maps. These are product display languages rather than Apple bundle locales, so they
  must not produce `.lproj` directories in an App Store archive.
- `StringKey.swift` and `StringResolverFormats.swift` — typed keys and format accessors shared by the
  native-bundle and generated-map resolver paths.

## Generated artifacts (macOS)

- `macos/Sources/TaigiInputMethodCore/Strings/Generated/` — `StringKey.swift` (with `var infoKey: StringKey?` for paired captions), `GeneratedStrings.swift`
  (**all five** production languages), `StringResolverFormats.swift`.
- macOS maps every language rather than splitting catalog + map like iOS: the input method is a
  hand-assembled SwiftPM bundle installed to `~/Library/Input Methods`, so the App Store constraint
  that forbids `.lproj` directories for product display languages does not apply, and the package
  declares no resources at all. Storage differs; resolution behavior does not (see
  `docs/architecture/behavioral-invariants.md` §37).
- A Swift platform scoped to zero keys is rejected by `make i18n` / `check.py`: `enum StringKey: String {}`
  is not legal Swift, so an empty scope would emit a package that cannot compile.

## Generated artifacts (Windows + Linux)

- `desktop/crates/taigi-desktop-core/src/strings/generated.rs` — one Rust module covering every key scoped `windows` or `linux` (both desktops link this crate): `StringKey` enum, `StringKey::info_key(self, platform: DesktopPlatform) -> Option<StringKey>` (dispatched per `DesktopPlatform` so single-platform captions never leak across Windows and Linux),
  a per-language `fn hanji(key)` … `fn en(key)` table for **all five** production languages, and one
  typed `StringResolver` method per format key. The hand-written `strings/mod.rs` beside it owns
  `DisplayLanguage`, `StringResolver` (including `StringResolver::caption(&self, key, platform)`), and the `{N}` positional formatter the generated methods call.
- Same shape as macOS (every language a map, no resource bundle); the input method is a Rust
  workspace, so the emitter targets Rust instead of Swift. Resolution behavior is identical
  (`docs/architecture/behavioral-invariants.md` §37).
- Format keys lower to `{N}` positional slots (0-based, base-text order); there is no printf
  conversion char to pick, and the message grammar cannot author a literal brace, so none needs escaping.

- Rust accessors are snake_case (`desktop_update_available_message`); the validator rejects a Rust
  keyword and two keys whose camelCase names collapse to one snake_case name.
- `windows/Makefile`, `linux/Makefile` and `desktop/Makefile` `i18n-check` gate the generated file exactly like the macOS one.
- `windows/installer/Messages.iss` — the Inno Setup `[CustomMessages]` fragment for the
  windows-scoped `desktop.installer*` keys, `#include`d by `windows/installer/TaigiKeyboard.iss`.
  Languages = the macOS bundle's system localizations (Hanji → `chinesetraditional`, `english`,
  `japanese`); Tâi-lô / POJ have no Inno base language. Inno escaping (`%n`, `%%`, `%1`…) is the
  generator's; a `{placeholder}` becomes a positional argument for `FmtMessage`.

## Generated artifacts (web)

- `web/src/generated/strings.js` — `STRINGS` (a `namespace.key` map per production language, for keys
  scoped `web`) and `CAPTIONS` (a `namespace.key` → caption `namespace.key` map for web-scoped pairs).
  `{name}` placeholders stay as authored and `web/src/i18n.js` fills them. A plural in
  a web key fails generation: the page has no runtime for one.

## Source schema

```jsonc
{
  "namespace": "settings",
  "keys": {
    "inputMode": {
      "comment": "translator context",
      "captionFor": "settings.example",     // optional; targets "<namespace>.<key>" on another row
      "scope": { "platforms": ["android", "ios", "macos", "windows", "linux"], "surfaces": ["host", "extension"] },
      "placeholders": { "count": "int" },   // optional; named {count}, never %d
      "values": {
        "hanji": "輸入模式",                 // required base language
        "tailo": "su-ji̍p bôo-sik",          // authored (Tâi-lô)
        "poj": "su-ji̍p bô͘-sek",            // hand-authored alongside tailo (POJ rendering)
        "ja": "入力モード",                   // authored per language phase
        "en": "Input Mode"
        // a key omitting tailo/poj falls back to Hanji (the pair must be present together)
      }
    }
  }
}
```

Rules enforced by the generator (the lint config disables `MissingTranslation`, so completeness is
the generator's job):

- Duplicate JSON keys are rejected (not silently last-wins).
- `scope.platforms` ⊆ {ios, android, macos, windows, linux, web}, `scope.surfaces` ⊆ {host, extension}, both non-empty.
  A key reaches only the platforms it is scoped to; adding a platform to an existing key's scope is
  byte-neutral for the artifacts of the other platforms.
- Every key must define the base language (`hanji`).
- **Production completeness**: every key must author all user-selectable production languages
  (`hanji`, `en`, `ja`, `tailo`, `poj` — mirrors the platform `DisplayLanguage.productionLanguages`
  roster), so a picker option never renders a silent Hanji fallback. Because `tailo` and `poj` are both
  production languages, this one completeness gate also enforces
  the `tailo`↔`poj` pair (a half-authored pair fails as a missing production language — no separate gate).
  Enforced by `make i18n` / `check.py` / Gradle `checkI18nGenerated` (not by the generic `build_outputs`,
  which tests drive with partial fixtures).
- Every authored language must carry the same `{placeholder}` set as the base (order may differ —
  substitution is by name, not position, so a reordered translation is allowed).
- **Sentence-final punctuation parity**: when `hanji` ends with `。`, `ja` must end with `。` / `）` / `」`
  and `tailo` / `poj` / `en` must end with `.` / `?` / `!` / `)` / `”` / `"`.

### Inline captions

A setting row or picker option pairs with a secondary caption whenever either:

1. A `<key>Info` sibling exists in the same namespace and overlaps on platform scope, or
2. Another entry declares `"captionFor": "<namespace>.<key>"` (useful for platform-divergent captions such as desktop vs mobile).

Rules enforced for caption keys:

- `captionFor` must be `<namespace>.<key>` with lowerCamelCase parts, cannot target itself, must resolve to an existing key, and that target key must include every platform in the caption's `scope.platforms`.
- Paired caption keys must not use `{placeholder}` slots (`placeholders`), and a caption key cannot itself be targeted as another caption's base key.
- At most one caption key may target a given base key on any platform (overlapping-platform duplicates across `<key>Info` and/or `captionFor` are rejected).
- When `windows` and `linux` share `desktop/crates/taigi-desktop-core/src/strings/generated.rs`, each caption arm is emitted per `DesktopPlatform` (`StringKey::info_key(platform)` / `StringResolver::caption(key, platform)`), so platform-specific captions do not leak between Windows and Linux.

### Format keys (placeholders)

- A key whose base text contains `{placeholder}` spans MUST declare `placeholders` (name → type).
  The only supported type today is `int`; the name must be a lowerCamelCase non-keyword identifier.
- The canonical positional order (`%1$d`, `%2$d`, …) comes from first appearance in the base text;
  every language substitutes by name, so a translation may reorder the placeholders.
- Format keys do NOT get an `L10n` Compose getter (that would expose the raw `%1$d` template). They
  get a typed `StringResolver.<accessor>(name: Int, …)` function in `StringResolverFormats.kt`, backed
  by the hand-written `StringResolver.formatString` helper — call sites never touch a raw `%d`.

### POJ (Pe̍h-ōe-jī)

POJ is the Pe̍h-ōe-jī rendering of the same reading as TL (ts→ch, tsh→chh, oo→o͘, nn→ⁿ, ua→oa, ...). It is
**hand-authored** as the `poj` value in `i18n/*.json`, alongside `tailo`, exactly like every other
language; `make i18n` emits it directly. The maintainer authors and proofreads POJ by hand (POJ↔TL is a
mechanical correspondence, easy to verify by eye), so there is no derive tool or Node dependency in the
codegen path. tailo and poj are authored as a pair; since both are production languages,
`validate_production_completeness` already rejects a key missing either (no separate lockstep gate).
