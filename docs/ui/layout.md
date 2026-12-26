# Keyboard Layout

> **Type**: Feature
> **Keywords**: `Layout`, `KeyDef`, `LayoutConverter`, `CustomLayoutService`, `LayoutManager`
> **Related**: ../architecture/system-overview.md, ../contributing/cross-platform-alignment.md §2

---

## Where layouts live

| | iOS (`ios/Sources/TaigiKeyboard/Layout/`) | Android |
|---|---|---|
| Definitions | `TaigiLayouts.swift` — each layout is a full `[[KeyDef]]` | `android/app/src/main/assets/ime/text/<type>/<name>.json` |
| Selection / loading | `CustomLayoutService.swift` → `LayoutConverter.swift` | `ime/text/layout/LayoutManager.kt` (merges main + modifier + extension layers) |
| Key model | `KeyDef.swift` | `ime/text/key/KeyData.kt` |

Concept → file map for both platforms: [cross-platform-alignment.md §2](../contributing/cross-platform-alignment.md#2-where-each-concept-lives).

## Alphabetic layouts

| Layout | Notes |
|---|---|
| PhahTaigi | `!` `?` replace `q` `w`; `,` `.` replace `z` `x`; digit top row |
| QWERTY | TL and POJ variants |
| QWERTY English | used in English input mode |
| TPS (方音符號) | always used in TPS input mode, whatever layout is selected |
| MOE1 (教育部輸入法佈局1) | TL and POJ variants |
| MOE2 (教育部輸入法佈局2) | TL and POJ variants |

## Custom layouts

A user rearranges a romanization layout in the Layout tab's editor — swaps keys (function keys within their row), trades one for a spare letter (multi-letter keys included) or symbol, removes one (the emoji key too) — and saves it under a name (up to 10). The record is base-relative — `CustomLayout { base, script, keys, functionKeys, hasEmojiKey }`: `keys` and `functionKeys` fill, in reading order, the character and function keys below the digit row of the `base` × `script` table (nil key = removed); the digit row stays the base's, and globe goes right after 123. Selecting one stores `keyboardLayoutType = base` plus `selectedCustomLayoutId`, so every behaviour keyed on the layout id and the key label follows the moved keys. Tâi-lô, Pe̍h-ōe-jī and Phonetic Symbols each have their own layout: a built-in card replaces its shelf's script's only, while a custom layout's card, and saving in the editor, set every script the layout shows in. The Phonetic Symbols table is a base too: its table has no digit row, so every row is editable, and its selection is a slot of its own (`tpsCustomLayoutId`, Android `keyboard__tps_custom_layout_id`), so entering and leaving TPS keeps both. A TPS layout may also place a ↻ key: while composing it turns the glyph before the caret into the next one of its key's ring (the label, then its long-press list), as typed, so a glyph the auto-correct changed can be turned back. Design, selection contract and phases: [`custom-layouts-roadmap.md`](../architecture/custom-layouts-roadmap.md).

The create card asks which kind to make: a regular keyboard, as above, or a GoodTaigi one, whose editor moves keys and assigns the flick slots of the keys that take any ([`good-taigi.md`](../architecture/good-taigi.md) § Custom layouts). Both editors share their callout bubble (`LayoutCalloutStrip.swift` / `.kt`), chips, action row and tray (`LayoutEditorControls.swift` / `.kt`).

Non-alphabetic pages: **Numeric** (common punctuation, quotes, CJK brackets) and **Symbolic** (programming brackets, arrows, currency, math); they do not overlap.

## Globe key (iOS)

Each iOS layout has an `_iPhone` form and a derived `_withGlobe` form (`.globe` inserted at bottom-row index 1). `CustomLayoutService.needsGlobeKey`: English mode → globe on iPad and Touch ID iPhones (`DeviceConfiguration`); TPS mode → never; otherwise the user's globe-key toggle.

`ScreenSizeClass` (`DeviceConfiguration.swift`: < 375 pt compact, 375–413 regular, ≥ 414 large, iPad) only picks the per-device candidate font base in `CandidateTheme`.

## Full-width / half-width punctuation

Half-width by default; the full-width punctuation setting switches `。，？！` etc. iOS: a key declares both forms (`.char(half, fullWidth: full)`) and `LayoutConverter` picks one; TPS is always full-width. Android: separate `*_fullwidth` / `*_halfwidth` JSON files chosen by `LayoutManager`. Programming, currency and math symbols have no full-width form.
