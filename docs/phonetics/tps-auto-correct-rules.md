# TPS Auto-Correct Rules (方音符號自動校正規則)

Cross-referenced with `taigi-phonetics-reference.md` and the codebase implementations.

**Scope**: TPS input only, on every platform. Every platform sends one `TpsKey` per key under the TPS input mode (`engine/composing/src/transition.rs` `tps_key` → `phonetics::tps_input_adjust_with_rules`). POJ / TL / English input is unaffected.

---

## Overview

TPS auto-correct handles cases where:
1. The keyboard has one physical key for multiple context-dependent symbols
2. A nasal or entering-tone glyph depends on whether the preceding glyph is an initial (`A`) or a vowel/final (`B` / `B1`)
3. The display form (`rawInput`) should accurately reflect standard TPS notation

All 16 rules operate purely by character class on the character immediately before the caret (`raw_input.chars().last()`) at keystroke time, with no phonotactic gate. Every rule has an independent switch in `AppConfig.tps_auto_correct_rules`, surfaced as nested per-rule switches under **「方音符號自動校正」** (`tpsAutoCorrect`) in General on Web (`AppConfig.tps_auto_correct_disabled` + `AppConfig.tps_auto_correct_rules`).

---

## Definitions (定義)

- **A. 聲母 (Initials)**: `ㄅ ㄆ ㄇ ㆠ ㄉ ㄊ ㄋ ㄌ ㄍ ㄎ ㄫ ㆣ ㄐ ㄑ ㄒ ㆢ ㄗ ㄘ ㄙ ㆡ ㄏ` (21 symbols)
  - **A1. 鼻音聲母**: `ㄇ ㄋ ㄫ`
  - **A2. 舌尖前音**: `ㄗ ㄘ ㄙ ㆡ`
  - **A3. 舌面音**: `ㄐ ㄑ ㄒ ㆢ`
- **B. 入聲以外韻母 (Non-entering finals)**: `ㄧ ㄨ ㆨ ㄚ ㄛ ㄜ ㄝ ㄞ ㆤ ㄠ ㆦ ㆪ ㆫ ㆩ ㆥ ㆧ ㆮ ㆯ ㆬ ㄣ ㄥ ㆰ ㄢ ㄤ ㆱ ㆲ ㆭ` (plus `ㆳ` alias of `ㆪ`)
  - **B1. 口腔元音 (Oral vowels)**: `ㄧ ㄨ ㆨ ㄚ ㄛ ㄜ ㄝ ㄞ ㆤ ㄠ ㆦ`
  - **B2. 鼻化元音 (Nasalized vowels)**: `ㆪ ㆫ ㆩ ㆥ ㆧ ㆮ ㆯ` (plus `ㆳ`)
  - **B3. 鼻音韻尾 (Nasal codas)**: `ㆬ ㄣ ㄥ`
  - **B4. 鼻音韻母 (Precomposed nasal finals)**: `ㆰ ㄢ ㄤ ㆱ ㆲ`
  - **B5. 韻化聲母 (Syllabic nasals)**: `ㆬ ㆭ`
- **C. 聲調記號 (Non-entering tone marks)**: `ˋ ˪ ˊ ˇ ˫` (plus tone-9 `ˆ`, produced from digit `9` before rule look-back)

---

## Rules (16 個規則)

### 1. 顎化 (Palatalization)
- **1**: `A2 + ㄧ/ㆪ/ㆳ` → `A3 + ㄧ/ㆪ/ㆳ` (`ㄗㄘㄙㆡ` → `ㄐㄑㄒㆢ` via `replace_last`)
  - Config key: `tpsAutoCorrectPalatalizationEnabled`

### 2. 入聲韻 (Entering-Tone Codas)
- **2-1**: `B1 + ㄅ` → `B1 + ㆴ` (`tpsAutoCorrectStopPEnabled`)
- **2-2**: `B1 + ㄉ` → `B1 + ㆵ` (`tpsAutoCorrectStopTEnabled`)
- **2-3**: `B1 + ㄍ` → `B1 + ㆻ` (`tpsAutoCorrectStopKEnabled`)
- **2-4**: `B + ㄏ` → `B + ㆷ` (`tpsAutoCorrectStopHEnabled`)

### 3. 鼻音韻 (Nasal Codas)
- **3-1**: `B1 + ㄇ` → `B1 + ㆬ` (`tpsAutoCorrectNasalMEnabled`)
- **3-2**: `B1 + ㄋ` → `B1 + ㄣ` (`tpsAutoCorrectNasalNEnabled`)
- **3-3**: `B1 + ㄫ` → `B1 + ㄥ` (`tpsAutoCorrectNasalNgEnabled`)
- **3-4**: `B1 + ㆭ` → `B1 + ㄥ` (`tpsAutoCorrectNasalSyllabicNgEnabled`)

> Note: `am`, `an`, `ang`, `om`, `ong` remain stored as precomposed `ㆰ`, `ㄢ`, `ㄤ`, `ㆱ`, `ㆲ` in the engine dictionary.

### 4. 聲母韻化 (Syllabic Nasals)
- **4-1**: `A + ㄇ` → `A + ㆬ` (`tpsAutoCorrectSyllabicMAfterInitialEnabled`)
- **4-2**: `A + ㄋ` → `A + ㄣ` (`tpsAutoCorrectSyllabicNAfterInitialEnabled`)
- **4-3**: `A + ㄫ` → `A + ㆭ` (`tpsAutoCorrectSyllabicNgAfterInitialEnabled`)
- **4-4**: `ㄇ + C` → `ㆬ + C` (`tpsAutoCorrectSyllabicMBeforeToneEnabled`, via `replace_last`)
- **4-5**: `ㄫ + C` → `ㆭ + C` (`tpsAutoCorrectSyllabicNgBeforeToneEnabled`, via `replace_last`)

### 5. 鼻化韻 (Nasalized Diphthong)
- **5**: `ㄧ + ㆮ` → `ㄧ + ㆯ` (`tpsAutoCorrectNasalizedDiphthongEnabled`)

### 6. 入聲第八調 (Entering Tone 8)
- **6**: `ㆴㆵㆻㆷ + ˙` → `ㆴ̇ㆵ̇ㆻ̇ㆷ̇` (`U+02D9` → `U+0307`, `tpsAutoCorrectToneEightDotEnabled`)

---

## Input Pipeline Execution Order

All auto-correct rules run in one engine call, `engine/phonetics/src/tps_adjust.rs::adjust_with_rules` (called via `Method::TpsKey` inside `engine/composing/src/transition.rs`):

```
User taps key
  │
  ├─ 1. CaseTransformer (caps handling, platform)
  │
  └─ 2. tps_adjust::adjust_with_rules(incoming, raw_input, rules) → (adjusted, replace_last?)
        ├─ adjust_tone_nine_digit()   ← 9 → ˆ after non-stop Bopomofo char (always active)
        ├─ adjust_incoming_glyph()    ← Rules 6, 2-1..2-4, 3-1..3-4, 4-1..4-3, 5
        └─ replacement_for_last()     ← Rules 1, 4-4, 4-5
```

When `AppConfig.tps_auto_correct_disabled` is `true`, all 16 rules (1 through 6) are skipped while tone-9 digit normalization stays active. When `tps_auto_correct_disabled` is `false`, each rule is independently gated by its field in `AppConfig.tps_auto_correct_rules`.

---

## Cycle Key ↻ (Mobile Custom Layouts, Not Auto-Correct)

A TPS custom layout may carry a ↻ key (`Method::TpsCycle` → `composing::transition::tps_cycle`). It turns the glyph before the caret into the next glyph of its key's ring — the key's label, then its long-press list — written as typed: auto-correct does not run, so a folded glyph comes back. Ring rules: the `TpsCycle` proto comment.

---

## Manual Symbol Conversion (Web and macOS Shift Tap, Not Auto-Correct)

On Web and macOS, tapping either Shift key inside an active TPS buffer with **「方音符號手動轉換」** (`tpsManualConversionEnabled`, default ON) enabled sends `Method::TpsManualConvert` → `composing::transition::tps_manual_convert` → `phonetics::tps_manual_convert_with_inn_variant`. It replaces the single glyph or tone mark immediately before the caret literally without re-running keystroke auto-correct; idle buffers, caret at index 0, and unmapped glyphs (such as `ㄇ` and `ㄤ`) are no-ops. When idle, outside TPS, or with the toggle OFF, Shift-tap keeps the standard Taigi ↔ English switch on Web and does nothing on macOS. A click on a `⇧` cap of the Web key panel only converts: it never switches to English.

A nested Web and macOS selector under Manual Symbol Conversion — **「ㄧ循環」** (`tpsManualConversionInnVariantEnabled`, default `false` = `ㄧ↔ㆪ`; visible only when Input Mode is TPS and Manual Symbol Conversion is ON) — sets `TpsManualConvert.include_inn_variant` to switch the `ㄧ` cycle between `ㄧ↔ㆪ` (with `ㆳ → ㄧ`) and `ㄧ→ㆪ→ㆳ→ㄧ`.

43-entry conversion table:

| Group | Mappings |
|---|---|
| Stop / voiced cycles | `ㄅ → ㆠ → ㆴ → ㄅ`, `ㄍ → ㆣ → ㆻ → ㄍ`, `ㄉ ↔ ㆵ`, `ㄏ ↔ ㆷ` |
| Other consonants | `ㄎ ↔ ㄫ`, `ㄐ ↔ ㆢ`, `ㄗ ↔ ㆡ` |
| Oral ↔ nasalized vowels | `ㄧ ↔ ㆪ` (`ㆳ`, its duplicate encoding, → `ㄧ`; or `ㄧ → ㆪ → ㆳ → ㄧ` when `tpsManualConversionInnVariantEnabled` is ON), `ㄨ ↔ ㆫ`, `ㄚ ↔ ㆩ`, `ㄞ ↔ ㆮ`, `ㆤ ↔ ㆥ`, `ㄠ ↔ ㆯ`, `ㆦ ↔ ㆧ` |
| Nasal finals | `ㄢ ↔ ㆰ`, `ㄣ ↔ ㆬ`, `ㆭ ↔ ㄥ`, `ㆲ ↔ ㆱ` |
| Tone marks | `˪ ↔ ˇ`, `ˊ ↔ ˆ` |
