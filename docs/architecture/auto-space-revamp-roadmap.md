# Auto-Space & Han-Lo Spacing Revamp — Roadmap

> **Type**: Design record + roadmap
> **Keywords**: `auto-space`, `han-lo spacing`, `hanLoAutoSpaceEnabled`, `hanLoInWordHyphenEnabled`, `autoSpaceEnabled`, `host cursor context`, `provenance`, `composing`, `syllable separator`, `ChromeOS`
> **Status**: Complete (issue #1416) — decisions D1–D14 settled 2026-12-22; Phases 0–4 merged, follow-ups #1509–#1511 and Phase 5 cleanup (#1430) completed in #1512–#1515. Base: `main` (`ddbdf69cde2e`).
> **Siblings**: `behavioral-invariants.md` (§23, §49), `bracket-annotation-roadmap.md`, `composing-state-boundary.md`, `../engine/composing.md`, `../engine/rust-core-proto.md`.

---

## Summary

- **Goal**: Replace the single, platform-fragmented Auto-Space toggle with an engine-owned 3-switch cascade — `羅馬字自動空白` (Romanization Auto-Space), `漢羅自動空白` (Han-Lo Auto-Space), and `漢羅詞中連字符` (Han-Lo In-Word Hyphen) — moving spacing, provenance tracking, swallow, and punctuation-swap verdicts into `engine/composing` and word-aware Han-Lo boundary formatting into `engine/phonetics`, `engine/composing`, and `engine/nextword`.
- **Why**: Today auto-space logic is duplicated across `desktop/crates/taigi-desktop-core`, iOS, Android, macOS, Windows, Linux, and Web / Browser Extension / ChromeOS with diverging guards:
  - ChromeOS sends `can_delete_surrounding: true` with `TextBeforeCaret::Unreported` without subscribing to `chrome.input.ime.onSurroundingTextChanged`, risking blind deletions after cursor jumps or reset storms.
  - Mobile touch-caret moves inside the same field do not clear armed space state.
  - No insertion site reads text after the cursor (`char_after`) to avoid doubling whitespace or inserting a space before attaching punctuation.
  - No path inserts Hanji↔Latin spacing inside dictionary or custom-dictionary entries, across learned phrases, or across consecutive commits.
- **Scope**: Phase 0 is this design record and roadmap. No engine, proto, or platform code changes in this PR. Stop for maintainer review before Phase 1.

## Decisions (2026-12-22)

Settled across Q1–Q15 before writing this roadmap.

| # | Area | Decision |
|---|---|---|
| D1 | 3-switch cascade | `羅馬字自動空白` (`autoSpaceEnabled`, reused) → `漢羅自動空白` (`hanLoAutoSpaceEnabled`, implies Switch 1) → `漢羅詞中連字符` (`hanLoInWordHyphenEnabled`, sub-option of Switch 2, inert/disabled when Switch 2 is effectively OFF). Four effective states: `(OFF, *, *)`, `(ON, OFF, *)`, `(ON, ON, OFF)`, `(ON, ON, ON)`. |
| D2 | In-word hyphen character | `漢羅詞中連字符` follows `SyllableSeparator` (`音節分隔`): `'-'` under Hyphen, `' '` under Space, `""` under None. This treats an in-entry Hanji↔Latin boundary as a syllable boundary (§49). |
| D3 | Defaults & migration | All three switches default to `false`. Reusing `autoSpaceEnabled` carries existing `true` users over as `(ON, OFF, OFF)` with zero migration script and zero `.taigi` backup breakage. Dimmed child rows preserve their stored values when a parent toggles OFF→ON. |
| D4 | UI surfaces | All three toggles appear in every platform's host Settings pane; inactive child rows stay visible and dimmed/disabled (matching `outputBothScripts` and `tpsAutoCorrect` disabled styling rather than hiding). Mobile in-keyboard quick overlays (`SettingsSelectionOverlay.swift`, `SettingsOverlayContent.kt`) show Switches 1 & 2 only (omit Switch 3). |
| D5 | TPS exemption | `input_mode == "tps"` is fully exempt from all three switches: no Roman auto-space, no Han-Lo spacing or hyphenation, and all three rows dimmed under TPS on desktop (matching `SyllableSeparator`). |
| D6 | Script classes | **Alphabet** = all Latin letters (ASCII `A–Z`/`a–z`, precomposed or decomposed with combining diacritics, POJ nasal `ⁿ` U+207F / `ᴺ` U+1D3A). **Hanji** = CJK Unified Ideographs (basic block + Extensions A–I + Compatibility Ideographs, including supplementary-plane characters such as `𣍐` U+2334D). Single-entry dictionary formatting (`BoundaryScript` / `format_han_lo_boundaries`) excludes digits `0–9`, Bopomofo, punctuation, and symbols (`3C 產品` / `3C-產品`; single dictionary entry `角1` untouched). Cursor look-around Han-Lo spacing across commits and idle keys additionally includes ASCII digits `0–9` (`100|` + `箍` → `100 箍`, `第` + `1` + `名` → `第 1 名`, `我|` + `110` → `我 110`). |
| D7 | Word-aware boundary classification | Three rules distinguish in-entry vs cross-word Hanji↔Latin boundaries: (1) preserve any explicit space or hyphen already present in stored entries (`gá-suh 爐`, `tso̍h--日`, `厚 tshì-sìr`, `--tńg-來`, `邊--a`, `oo-mú 卵`) without doubling or rewriting; (2) continuous walker sentences (`walk.rs`) and nailed multi-segment joins (`nailed.rs`) treat separate words as cross-word (`' '`); (3) learned phrases (`learned_phrases.db`) and multi-word entries check `canonical_tl` syllable alignment so word-space boundaries (`我tsia̍h` / `guá tsia̍h`, `記khí-lâi` / `kì khí-lâi`) receive `' '`, while in-word boundaries (`啥mih` / `siánn-mih`, `m̄知影` / `m̄-tsai-iánn`, `OK球` / `ok-kiû`, `hip相` / `hip-siòng`, `iah是` / `iah-sī`, `又koh` / `iū-koh`, `昨hng` / `tsa-hng`, and unaligned custom entries such as `iPhone殼`) receive the `漢羅詞中連字符` joiner. |
| D8 | WYSIWYG display vs identity | Apply formatting consistently to the candidate list, NextWord strip, preedit, and committed document text. Keep all canonical identity keys (`display_text`, `canonical_tl`, `user_frequency.db`, `user_association.db`, `learned_phrases.db`, `custom_dictionary.db`) untouched (Core Principle #6, §49). |
| D9 | Engine ownership | All three switches travel in `AppConfig` (`engine/protos/proto/envelope.proto`). `engine/composing` owns the logical 2-slot provenance FSM (`idle_arm` / `composing_arm` ∈ `None | RomanSpace | BracketSpace | BareHanji`) and all commit + idle auto-space verdicts given platform-supplied `HostCursorContext`. Platforms hold only OS-native caret anchors and call the engine on idle keys only when armed (or in mobile English mode for Han-Lo look-behind). |
| D10 | Asymmetric hybrid host-context model | **Destructive swallows** (`Roman␣ + Hanji` when `漢羅=OFF`, leading `'-'`, idle attaching-punctuation swap, idle bare-Space swallow) strictly require both a provenance arm and host verification — never delete user-typed spaces. **Non-destructive leading-space prepend** (when `漢羅=ON`) checks host look-behind (`char_before`) first for both `Hanji|→Roman` and `Roman|→Hanji` (never `Roman|→Roman`), falling back to the `BareHanji` provenance arm when the host lacks surrounding text (e.g. Linux terminals). **Best-effort 1-char host look-ahead** (`char_after`) suppresses trailing auto-space when the next character is whitespace (including `\u00A0` NBSP) or attaching punctuation, degrading to normal append when unavailable. |
| D11 | Neutral-tone & Annotate in Brackets | Neutral-tone `--` / `·` stays attached under Hyphen/None (`我--ah`, `我·ah`, `tso̍h--日`), and takes `' '` before `·` only under `SyllableSeparator = Space` (`我 ·ah`, §49). `Annotate in Brackets` (`台語 (tâi-gí)`) arms `BracketSpace` so the inter-unit space before a Hanji-starting commit (`台語 (tâi-gí) 我 (guá)`) is never swallowed when `漢羅=OFF` (it swallows only on attaching punctuation, idle Space, or leading `'-'`). Mixed Han-Lo cross-commit follows actual leading/trailing script under `(ON, OFF, *)`: `guá␣ + 啥mih → guá啥mih␣`, `guá␣ + m̄好 → guá m̄好`, `啥mih␣ + 代誌 → 啥mih代誌`. |
| D12 | ChromeOS surrounding text | Wire `chrome.input.ime.onSurroundingTextChanged` in `web/chromeos/worker.js` into `HostCursorContext`, fixing the current blind `deleteSurroundingText` behavior. |
| D13 | Mobile English mode | Mobile English mode reads `autoSpaceEnabled` for English picks and punctuation swaps, and respects `hanLoAutoSpaceEnabled` look-behind after Hanji (`我|` → `我 hello`). |
| D14 | Mobile mid-composition punctuation | Keep existing mobile raw-commit + plain-char behavior. Do not unify with desktop `ConfirmCompositionThenInsert` in this revamp. |

## Behavioral Matrix & Boundary Rules

### Effective-state matrix

Rows assume `input_mode != "tps"` (under TPS, every row is inert per D5) and `SyllableSeparator = Hyphen` unless noted.

| Scenario | `(OFF, *, *)` | `(ON, OFF, *)` | `(ON, ON, OFF)` | `(ON, ON, ON)` |
|---|---|---|---|---|
| In-entry Han-Lo (in-word: `啥mih`, `iPhone殼`, `OK球`) | `啥mih` / `iPhone殼` / `OK球` | `啥mih` / `iPhone殼` / `OK球` | `啥 mih` / `iPhone 殼` / `OK 球` | `啥-mih` / `iPhone-殼` / `OK-球` *(Space→`' '`, None→`""`)* |
| In-entry Han-Lo with explicit separator (`gá-suh 爐`, `tso̍h--日`, `厚 tshì-sìr`, `--tńg-來`, `邊--a`, `oo-mú 卵`) | unchanged | unchanged | unchanged | unchanged *(explicit separator preserved)* |
| Multi-word / nailed / word-aligned phrase (`我tsia̍h` / `guá tsia̍h`, `記khí-lâi` / `kì khí-lâi`) | unchanged *(nailed follows existing rules)* | unchanged | `我 tsia̍h` / `記 khí-lâi` | `我 tsia̍h` / `記 khí-lâi` *(cross-word stays `' '`)* |
| In-entry digit↔Hanji / digit↔Latin (`角1`, `3C產品`) | unchanged | unchanged | `3C 產品`; single-entry `角1` unchanged | `3C-產品`; single-entry `角1` unchanged *(D6 single-entry formatting excludes digits)* |
| Cross-commit / idle digit↔Hanji (`100\|` + `箍`, `第` + `1` + `名`, `我\|` + `110`) | no prepend | no prepend | `100 箍`, `第 1 名`, `我 110` *(no trailing space or `RomanSpace` on digits)* | same as `(ON, ON, OFF)` |
| `Digit\|` + Roman-starting commit (`100\|` + `khoo` / `guá` / `m̄好`, host look-behind only) | no prepend | prepends `' '` → `100 khoo␣` / `100 guá␣` / `100 m̄好` | prepends `' '` → `100 khoo␣` / `100 guá␣` / `100 m̄好` | same as `(ON, ON, OFF)` |
| Trailing auto-space after Roman-ending commit (`guá`, `啥mih`) | none | appends `' '`, arms `RomanSpace` | appends `' '`, arms `RomanSpace` | appends `' '`, arms `RomanSpace` |
| `RomanSpace` (`guá␣`) + Hanji-starting commit (`人` / `啥mih`) | no arm | swallows `' '` → `guá人` / `guá啥mih␣` | keeps `' '` → `guá 人` / `guá 啥 mih␣` | keeps `' '` → `guá 人` / `guá 啥-mih␣` |
| `RomanSpace` (`guá␣`) + Roman-starting commit (`m̄好`) | no arm | keeps `' '` → `guá m̄好` | keeps `' '` → `guá m̄好` | keeps `' '` → `guá m̄好` |
| `Hanji\|` + Roman-starting or digit-opening commit (`我\|` + `guá` / `hello` / `110`) | no prepend | no prepend | prepends `' '` via `char_before` (or `BareHanji` fallback) → `我 guá␣` / `我 hello` / `我 110` | same as `(ON, ON, OFF)` |
| `Hanji\|` + idle non-composing alphanumeric key (`q`/`w` under Telex, ASCII `0`–`9`, mobile English) | no prepend | no prepend | prepends `' '` via `char_before` (or `BareHanji` fallback once), no trailing space or arm → `我 qw` / `我 10` | same as `(ON, ON, OFF)` |
| `Roman\|` or `Digit\|` + Hanji-starting commit (no arm, e.g. after caret move, pasted Latin, or typed digits) | no prepend | no prepend | prepends `' '` via `char_before` → `goá 人` / `100 箍` | same as `(ON, ON, OFF)` |
| Bare `Latin\|` + Roman/digit commit, or `Digit\|` + digit commit (`goá\|` + `guá`, `iPhone\|` + `16`, `100\|` + `110`), or idle `Digit\|` + Latin key (`3C`, `3d`) | no prepend | no prepend | no prepend *(never auto-prepend bare `Latin\|→Alnum`, `Digit\|→Digit`, or idle `Digit\|→Latin`)* | no prepend |
| `Annotate in Brackets` (`台語 (tâi-gí)␣`) + Hanji-starting commit (`我 (guá)`) | existing D2 bracket spacing | keeps `' '` (`BracketSpace` never swallows before Hanji) | keeps `' '` | keeps `' '` |
| Armed space (`RomanSpace` / `BracketSpace`) + leading `'-'` commit (`--ah`, `-siann`) | no arm | swallows `' '` if host verifies `' '` | swallows `' '` if host verifies `' '` | swallows `' '` if host verifies `' '` |
| Armed space + idle attaching punctuation (`,`, `.`, `，`, `。`, etc.) | no arm | swaps `' '` for punctuation if host verifies `' '` | same | same |
| Armed space + idle bare Space | no arm | swallows extra `' '` if host verifies `' '` | same | same |
| Commit when `char_after` is whitespace (incl. `\u00A0`) or attaching punctuation | none | suppresses trailing `' '` | suppresses trailing `' '` | suppresses trailing `' '` |
| Neutral-tone `--` / `·` (`我--ah`, `我·ah`, `tso̍h--日`) | attached | attached | attached *(except `' ·ah'` under `SyllableSeparator = Space`)* | attached *(except `' ·ah'` under `SyllableSeparator = Space`)* |

### Script classification (D6)

- **Alphabet (Latin)**: ASCII `A–Z` / `a–z`, Unicode Latin precomposed letters and base Latin letters followed by combining diacritical marks (e.g. U+0300–U+036F, U+0358), plus POJ nasal markers `ⁿ` (U+207F) and `ᴺ` (U+1D3A). Combining marks belong to the same grapheme/character class as their preceding base letter so boundary inspection never splits a decomposed syllable.
- **Hanji**: CJK Unified Ideographs basic block (`U+4E00..=U+9FFF`), Extensions A–I, and CJK Compatibility Ideographs (including supplementary-plane ideographs such as `𣍐` U+2334D).
- **Excluded**: Digits `0–9`, Bopomofo, spaces, hyphens, middle dots, and all other punctuation or symbols.

### Word-aware boundary classification (D7)

When `han_lo_auto_space_enabled` is effectively ON and a string contains an adjacent `(Hanji, Latin)` or `(Latin, Hanji)` pair with no separator between them:

1. **Explicit separator preservation**: If an explicit `' '`, `'-'`, `'--'`, or `'·'` already sits between the characters (e.g. `gá-suh 爐`, `tso̍h--日`, `厚 tshì-sìr`, `--tńg-來`, `邊--a`, `oo-mú 卵`), leave it untouched. Never double separators or rewrite explicit hyphens/spaces.
2. **Cross-word synthesis sites**: Walker sentences (`engine/composing/src/continuous/walk.rs`) and nailed multi-segment joins (`engine/composing/src/nailed.rs`) know where distinct words join and always insert `' '` at cross-word Hanji↔Latin boundaries.
3. **`canonical_tl` syllable alignment (in-entry & learned phrases)**: When formatting a single entry or learned phrase that has a `canonical_tl` reading, align each Hanji character / Latin run against `canonical_tl`'s syllable separators:
   - If the corresponding boundary in `canonical_tl` is whitespace (`' '`), it is a **cross-word** boundary → always insert `' '` (e.g. `我tsia̍h` / `guá tsia̍h` → `我 tsia̍h`, `記khí-lâi` / `kì khí-lâi` → `記 khí-lâi`).
   - If the corresponding boundary in `canonical_tl` is a hyphen (`'-'`), or if alignment fails / no `canonical_tl` exists (e.g. unaligned custom entry `iPhone殼`), it is an **in-word** boundary → insert the D2 joiner (`'-'` when `han_lo_in_word_hyphen_enabled` and `SyllableSeparator = Hyphen`, `' '` under Space or when `han_lo_in_word_hyphen_enabled = false`, `""` under None).
   - Verified dictionary samples in `dictionary/output/dictionary.csv`:
     - In-word (`latin_hanji`): `('OK球', 'ok-kiû')`, `('hip相', 'hip-siòng')`, `('iah是', 'iah-sī')`.
     - In-word (`hanji_latin`): `('啥mih', 'siánn-mih')`, `('又koh', 'iū-koh')`, `('昨hng', 'tsa-hng')`.
     - Explicit separator kept: `('--tńg-來', '--tńg-lâi')`, `('tso̍h--日', 'tso̍h--ji̍t')`, `('邊--a', 'pinn--a')`, `('gá-suh 爐', 'gá-suh-lôo')`, `('oo-mú 卵', 'oo-mú-nn̄g')`, `('厚 tshì-sìr', 'kāu tshì-sìr')`.
     - Excluded digit boundary: `('角1', 'kak-it')`.

## Engine-Level Architecture & Proto Schema

### Protobuf additions (verified on `ddbdf69cde2e`)

> Note: On `main` (`ddbdf69cde2e`), PR #1385 claimed `AppConfig` tag `22` (`tps_auto_correct_rules`). The new auto-space switches therefore start at tag `23`.

**`engine/protos/proto/envelope.proto` — `AppConfig`** (highest existing field = `22` `tps_auto_correct_rules`):

```protobuf
// Auto-space and Han-Lo spacing cascade (auto-space-revamp-roadmap.md D1–D5).
// All three default to false; TPS mode ignores all three.
bool auto_space_enabled = 23;
bool han_lo_auto_space_enabled = 24;
bool han_lo_in_word_hyphen_enabled = 25;
```

**`engine/protos/proto/composing.proto`**:

- `ComposingRequest.oneof method` (highest existing = `46` `tps_cycle`):
  - `ResolveIdleKey resolve_idle_key = 47;` — asks the engine whether an idle key (punctuation, Space, or external/English text) swaps, swallows, or prepends a space relative to the current `idle_arm` and `host_cursor`.
  - `DisarmAutoSpace disarm_auto_space = 48;` — clears `idle_arm` / `composing_arm` on caret jumps, field resets, focus loss, or mode switches.
  - `RecordExternalCommit record_external_commit = 49;` — informs the engine after an external commit (e.g. mobile English word or paste) so `idle_arm` updates cleanly (e.g. `BareHanji` or `None`).
- `ComposingRequest` envelope (highest existing = `50` `next_word_context`):
  - `optional HostCursorContext host_cursor = 51;`
- New supporting messages / enums:

```protobuf
enum HostContextAvailability {
  HOST_CONTEXT_UNSPECIFIED = 0;
  HOST_CONTEXT_AVAILABLE = 1;
  HOST_CONTEXT_UNAVAILABLE = 2;
  HOST_CONTEXT_SELECTION = 3;
}

message HostCursorContext {
  HostContextAvailability availability = 1;
  bool caret_matches_arm = 2;
  string char_before = 3;
  string char_after = 4;
  bool can_delete_surrounding = 5;
}

enum AutoSpaceArmKind {
  AUTO_SPACE_ARM_NONE = 0;
  AUTO_SPACE_ARM_ROMAN_SPACE = 1;
  AUTO_SPACE_ARM_BRACKET_SPACE = 2;
  AUTO_SPACE_ARM_BARE_HANJI = 3;
}

enum IdleAutoSpaceAction {
  IDLE_AUTO_SPACE_NONE = 0;
  IDLE_AUTO_SPACE_SWAP_PRECEDING_SPACE_WITH_TEXT = 1;
  IDLE_AUTO_SPACE_SWALLOW_PRECEDING_SPACE_ONLY = 2;
  IDLE_AUTO_SPACE_PREPEND_LEADING_SPACE_TO_TEXT = 3;
}

message IdleAutoSpaceResolution {
  IdleAutoSpaceAction action = 1;
  string replacement_text = 2;
  AutoSpaceArmKind next_arm = 3;
}
```

- `CommitResolution` (highest existing = `7` `swallows_preceding_auto_space`):
  - `bool prepends_leading_space = 8;`
  - `bool appends_trailing_space = 9;`
  - `AutoSpaceArmKind next_arm = 10;`
- `ComposingResponse` (highest existing = `6` `commit`):
  - `optional IdleAutoSpaceResolution idle_auto_space = 7;`
- **Retired**: `ConfirmCompositionThenInsert` legacy tags `3` (`auto_space_enabled`) and `4` (`candidate_spacing_enabled`) are retired (`reserved`) in Phase 5 (#1430) now that every caller populates `AppConfig` tags `23–25` and supplies `HostCursorContext`.
- **Follow-ups (#1509–#1511)**: `HOST_CONTEXT_SELECTION = 3` suppresses swallows and `BareHanji` prepend on active selections; composing `Space` yields `AutoSpaceArmNone` (never deletes user-typed space); `CommitPreeditThenInsertExternal` honors `host_cursor`; idle khinsiann `·` joiner runs in `engine/composing` `resolve_idle_key`; `TextBeforeCaret`, dead `policies::auto_space::is_gate_active`, and unused mobile `engineRomanSpaceArmed` shadows are removed.
- **Follow-up (alphanumeric Han-Lo cursor look-around prepend)**: `should_prepend_han_lo_space` (shared by `resolve_commit_auto_space` and `resolve_idle_key`) uses `phonetics::api::is_han_lo_alphanumeric_boundary` / `starts_with_han_lo_alphanumeric` so cursor look-around treats D6 Latin letters plus ASCII digits `0`–`9` symmetrically opposite Hanji across commits and idle keys (`100|` + `箍` → `100 箍`, `第` + `1` + `名` → `第 1 名`, `我|` + `110` → `我 110`, `我` + `q`/`1` → `我 q`/`我 1`). Digits never earn trailing auto-space or `RomanSpace`, bare `Latin|→Alnum` and `Digit|→Digit` never prepend, and D6 `BoundaryScript` / single-entry formatting stays Latin↔Hanji only (`角1` unchanged, `3C產品` formats only `C`↔`產`). Mobile English mode widens D13 look-behind to ASCII digits; desktop Shift-tap English mode remains pure pass-through.
- **Follow-up (digit-to-roman commit prepend, mid-composition Han-Lo insert, and multi-segment digit joins)**:
  - `resolve_commit_auto_space` additionally prepends `' '` via `should_prepend_digit_to_roman_space` (gated on `effective_auto_space()`, Switch 1, non-TPS, host look-behind `HostContextAvailable` only — no `BareDigit` arm) when a finalizing Taigi commit opens with a D6 Latin letter immediately after an ASCII digit `0`–`9` (`100|` + `khoo` → `100 khoo `, `100|` + `m̄好` → `100 m̄好`, `100|` + `tâi-gí (台語)` → `100 tâi-gí (台語) `). `(OFF, *, *)` (including with Annotate in Brackets ON) and TPS do not prepend; `100|` + `--ah` / `-siann` / `·ah` / `110` stay unprepended; `resolve_idle_key` keeps idle `Digit|→Latin` unspaced (`3C`, `5G`, `2nd`, `100px`, `3d`).
  - `ConfirmCompositionThenInsert` (`external_insert::augment_insert_with_after`) spaces Hanji↔alphanumeric boundaries when `effective_han_lo_auto_space()` is on (`我` + `0` → `我 0`, `110` + `箍` → `110 箍`).
  - Multi-segment continuous WYSIWYG joins (`nailed.rs` `SegmentText::Display` / `join_nailed_prefix_and_tail` and `continuous/walk.rs` `sentence_hanji`) space Hanji↔alphanumeric boundaries when `effective_han_lo_auto_space()` is on (`打 110`, `110 電話`, `角1 錢`) and non-TPS Latin↔ASCII-digit word boundaries (`phah 110`, `110 tiān-uē`, `角1 tsînn`), while canonical identity (`display_text`, `learned_composition`, `spaces_romanized_words`) and single-entry formatting (`角1`, `3C`, `第1名`, `100箍`) stay untouched.

### Unified decision flow

```mermaid
flowchart TD
    A["Commit or idle key event"] --> B{"input_mode == 'tps'?"}
    B -- Yes --> C["Exempt: no spacing, disarm both slots"]
    B -- No --> D{"Event kind"}

    D -- "Commit finalize" --> E["Format text with Han-Lo boundary rules (D6, D7, D2)"]
    E --> F{"Previous arm == RomanSpace or BracketSpace?"}
    F -- Yes --> G{"Swallow condition: leading '-' OR (RomanSpace AND HanLo OFF AND starts Hanji)?"}
    G -- Yes --> H{"Host verified char_before == ' ' AND caret_matches_arm AND can_delete_surrounding?"}
    H -- Yes --> I["swallows_preceding_auto_space = true"]
    H -- No --> J["Decline swallow (never eat user space)"]
    G -- No --> K["Keep preceding space"]
    F -- No --> L{"(HanLo ON and Hanji <-> Alnum) OR (AutoSpace ON and Digit| -> Roman)?"}
    L -- Yes --> M{"host_cursor available?"}
    M -- Yes --> N{"char_before / commit-start matches boundary?"}
    N -- Yes --> O["prepends_leading_space = true"]
    N -- No --> P["No leading space"]
    M -- No --> Q{"HanLo ON and arm == BareHanji and commit starts Alnum?"}
    Q -- Yes --> O
    Q -- No --> P
    I --> R{"Trailing space eligible (ends Roman + AutoSpace ON, OR BracketSpace)?"}
    J --> R
    K --> R
    O --> R
    P --> R
    R -- Yes --> S{"char_after is whitespace/NBSP OR attaching punct?"}
    S -- Yes --> T["Suppress trailing space"]
    S -- No --> U["appends_trailing_space = true"]
    R -- No --> V["No trailing space"]
    T --> W["Update idle_arm (RomanSpace / BracketSpace / BareHanji / None)"]
    U --> W
    V --> W

    D -- "Idle key (armed or mobile EN)" --> X{"Action check"}
    X -- "Attaching punct" --> Y{"Armed space AND host verified ' ' + caret_matches_arm + can_delete?"}
    Y -- Yes --> Z["SWAP_PRECEDING_SPACE_WITH_TEXT"]
    Y -- No --> AA["IDLE_AUTO_SPACE_NONE"]
    X -- "Bare Space" --> AB{"Armed space AND host verified ' ' + caret_matches_arm + can_delete?"}
    AB -- Yes --> AC["SWALLOW_PRECEDING_SPACE_ONLY"]
    AB -- No --> AA
    X -- "External / idle Alnum or Hanji text" --> AD{"HanLo ON and Hanji <-> Alnum (or BareHanji -> Alnum)?"}
    AD -- Yes --> AE["PREPEND_LEADING_SPACE_TO_TEXT"]
    AD -- No --> AA
```

### Rust crate touchpoints

| Crate | Planned changes |
|---|---|
| `engine/phonetics` | Add script-class predicates (`is_latin_letter`, `is_hanji`, grapheme-safe combining/nasal handling) and word-aware Han-Lo boundary formatter beside `display_rewrite.rs` / `separators.rs`; export via `phonetics::api`. |
| `engine/protos` | Add `AppConfig` fields `23–25` and `composing.proto` messages/fields above; add helper projections `effective_auto_space()`, `effective_han_lo_auto_space()`, and `effective_han_lo_in_word_joiner()` respecting the TPS fold. |
| `engine/composing` | Add `engine/composing/src/auto_space.rs` owning the 2-slot provenance FSM (`idle_arm` / `composing_arm`) and commit/idle verdict resolvers. Wire into `commit_text.rs`, `nailed.rs`, `continuous/walk.rs`, `continuous/assemble.rs`, `continuous/listing.rs`, `transition.rs`, `external_insert.rs`, and `api.rs`. |
| `engine/nextword` | Apply WYSIWYG Han-Lo formatting in `filter.rs` to `EnginePrediction.text` / `hanji` while keeping `display_text` and `tl` canonical. |
| `engine/dispatch` | Route `ResolveIdleKey`, `DisarmAutoSpace`, and `RecordExternalCommit`, forwarding `ComposingRequest.host_cursor` into `engine/composing`. |

## Per-Platform Adapter Specs & Known Residuals

Every platform supplies `HostCursorContext` from its native API, stores only OS-native caret anchors (e.g. UTF-16 offset or `ITfRange`), executes the engine's `CommitResolution` / `IdleAutoSpaceResolution`, and calls `DisarmAutoSpace` when the OS reports focus loss, reset, or caret movement.

| Platform | Key adapter files | Host context & adapter contract | Known residuals / edge cases |
|---|---|---|---|
| `desktop-core` | `desktop/crates/taigi-desktop-core/src/policies/auto_space.rs`, `session/executor.rs`, `session/state.rs`, `session/key.rs`, `session/global.rs`, `composing/intent_executor.rs`, `composing/manager.rs` | Replace verdict logic in `policies/auto_space.rs` with engine-returned `CommitResolution` / `IdleAutoSpaceResolution`; keep only thin surface-action dispatch and settings projection. | Transitional `ConfirmCompositionThenInsert` fallback fields `3`/`4` retired in Phase 5 (#1515). |
| macOS | `macos/Sources/TaigiInputMethodCore/Controller/TaigiInputController+AutoSpace.swift`, `TaigiInputController+SymbolPicker.swift`, `TaigiInputController.swift`, `Composing/ComposingBackend.swift`, `macos/crates/taigi-macos-ffi/src/session.rs` | Track computed `AutoSpaceCaretAnchor` (`writeStart + writtenUTF16` plus optional `\u{FEFF}` `sentinelIndex` for Slate `[data-slate-zero-width]` `-1` shift with non-Slate BOM guard, avoiding Chromium/Electron lagged `selectedRange()`). Keep `compositionStartAnchor` (captured before the first `setMarkedText` of each composition and in `presentSymbolPicker`, preferring `lastCommittedCaretAnchor` when `openSymbolPicker` just committed so lagging Chromium `selectedRange()` cannot override it; cleared in `dismissSymbolPicker` when the placeholder is cleared, surviving passed-through keys like digits, Space, and `Shift+Enter`) and `lastCommittedCaretAnchor` as fallback hints under Chromium's stale `_markedRange.location`, consulted before accepting a stale candidate holding matching text (reduplication), without ever setting `caretMatchesArm`. Promote own trailing `\u{00A0}` → `' '` only when `caretMatchesArm == true`. Probe 1 char before/after via `attributedSubstring(forProposedRange:)`; `NSNotFound` or `nil` maps to `HOST_CONTEXT_UNAVAILABLE`. | Fast keypress before Chromium/Electron renderer catches up declines swap/swallow. Symbol picker uses a 1-space marked placeholder cleared before `insertSymbol` (must stay outside auto-space arming). |
| Windows (TSF) | `windows/crates/taigi-windows-tsf/src/composition.rs`, `session/surface.rs`, `session/mod.rs` | Anchor with `ITfRange` (`TF_GRAVITY_BACKWARD`; Chromium `OnTextChange` shifts live ranges when Slate removes `\u{FEFF}`). Probe 1 char backward and forward via range shifts. Promote own trailing `\u{00A0}` → `' '` when `caret_matches_arm == true` (`is_armed_space_utf16`, `normalize_armed_char_before`). | No selection, `ShiftStart(-1)` region boundary, `TF_E_SYNCHRONOUS`, or `TS_SD_READONLY` maps to `HOST_CONTEXT_UNAVAILABLE` and fails safe without swallowing. Host-only compile/unit checks do not substitute for real-Windows verification. |
| Linux (IBus + Fcitx5) | `linux/fcitx5/src/engine.cpp`, `linux/crates/taigikeyboard-ibus/src/engine.rs`, `linux/crates/taigi-linux-core/src/session.rs` | Boolean arm (no offset anchor). Read surrounding text when `CAP_SURROUNDING_TEXT` is present; send `HOST_CONTEXT_UNAVAILABLE` otherwise so `BareHanji` fallback enables non-destructive `Hanji\|→Roman` prepend while destructive swaps/swallows decline. Keep strict ASCII `' '` check (matching engine D10). Preserve `coalesce_commits` on GNOME Wayland + IBus. | Terminals lack `CAP_SURROUNDING_TEXT` (no punctuation swap or leading-`'-'` swallow; `SwallowOnly` idle Space residual if a terminal mutates its buffer asynchronously). Post-write `outdate()` means non-GTK clients that omit post-commit `SetSurroundingText` refuse swap/swallow. |
| Web & Browser Extension | `web/crates/taigi-web/src/session.rs`, `web/src/ime.js`, `web/src/surface.js`, `web/extension/typing.js`, `web/extension/field.js` | Read 1 char before/after caret on `<textarea>`, `<input>`, and supported `contenteditable` surfaces; treat `\u00A0` NBSP as whitespace in `char_after` look-ahead (keep ASCII `' '` check strict for destructive swallows, except `EditableWrites` promoting its own trailing `' '` rendered as `\u00A0`). | Canvas/EditContext/Shadow-DOM editors (Google Docs, Sheets, Monaco) cannot supply surrounding text (`HOST_CONTEXT_UNAVAILABLE`). CodeMirror 5 (`inputStyle: "textarea"`) always reports `char_after: ""` (and `Unavailable` when its hidden textarea is emptied on cursor moves/resets), so look-ahead suppression does not apply there. Slate async React re-render race and CodeMirror 6 macOS `selectionchange` dispatch remain host-level timing residuals. |
| ChromeOS | `web/chromeos/worker.js`, `web/chromeos/calls.js` | **D12**: Subscribe to `chrome.input.ime.onSurroundingTextChanged(engineID, surroundingInfo)` (`text` up to 100 chars each direction, `anchor`, `focus`). Maintain cached surrounding text and caret offset (`SurroundingTracker`), track `sentinelAbsIndex` across coalesced pending writes (rejecting `"exact"` when `isSentinelKnownGone` holds for 1-unit writes) and across `"exact"` confirmations for two-step asynchronous removal in both idle and composing states to tolerate Slate `\u{FEFF}` removal `-1` shift with non-Slate BOM guard (plus Case A 1-unit preedit collision fallback and Case B `pendingWrites`/`pendingClearCaret`/`preCompAbsCaret` shift cleared on removal confirmation), promote own trailing `\u{00A0}` → `' '` at `ownTrailingSpaceCaret`, emit `DisarmAutoSpace` on caret jump or reset, and feed `HostCursorContext` into `taigi-web`. | Replaces today's blind `can_delete_surrounding: true` + `TextBeforeCaret::Unreported` bug on in-field clicks and reset storms (Docs/X). Reset storms on Google Docs / X disarm auto-space on every `onReset` (safe against blind deletes, trading off post-commit swap/swallow and `BareHanji` fallback when a storm arrives before the next clean snapshot). Real-ChromeOS device verification remains required. **Residual** (accepted): if a host confirms an `"exact"` snapshot with `\uFEFF` still intact and then removes `\uFEFF` right before a late stale preedit or `clearComposition` echo arrives (Case C, Case D, or post-confirm echo checks), the unshifted echo check fails safe by disarming once (keeping the space, never deleting foreign text). |
| iOS | `ios/Sources/TaigiKeyboard/Actions/ActionHandler.swift`, `ActionHandler+Suggestions.swift`, `ActionHandler+KeyActions.swift`, `HostTextWriter.swift`, `KeyboardExtension/KeyboardViewController.swift`, `KeyboardViewController+Setup.swift`, `KeyboardViewController+Cleanup.swift` | Populate `char_before` / `char_after` from `documentContextBeforeInput` / `documentContextAfterInput`. Tolerate Slate `\u{FEFF}` removal in `HostTextWriter` (`strippedBeforeTail`, `strippedTextBeforeCaret`, non-Slate BOM guard) and promote own trailing `\u{00A0}` → `' '` only when armed (`expectsTrailingSpace`, `pendingCommitAllowsOwnNbsp`, `plainSpaceWasOwnNbsp` for double-space-to-period; pure `makeCursorContext` and `shouldSwallowIdleSpace` stay strict). Wire English mode (D13). Keep mid-composition punctuation behavior (D14). | Touch caret move inside the same `UITextInput` does not reliably clear the arm (`textDidChange` gap). Two-turn swallow commit in `HostTextWriter` can drop Turn 2 if the active field switches during the single main run-loop tick. |
| Android | `android/app/src/main/java/com/siansiansu/taigikeyboard/ime/core/TaigiKeyboard.kt`, `text/TextInputManager.kt`, `text/candidates/CandidateClickHandler.kt`, `text/keyboard/TextInputKeyHandler.kt`, `text/composing/AutoSpaceHostTracker.kt`, `text/composing/HostCursorProbe.kt`, `text/composing/ComposingDelegate.kt`, `text/composing/ComposingManager.kt` | Populate `char_before` / `char_after` via `InputConnection.getTextBeforeCursor(1, 0)` / `getTextAfterCursor(1, 0)`; under Compose `RecordingInputConnection`, read `getTextBeforeCursor(len + 1, 0)` **pre-mutation** inside the batch edit. Track `WriteBaseAnchor` (`sentinelCharIndex`) to tolerate Slate `\u{FEFF}` removal `-1` shift with non-Slate BOM guard and shifted-offset lock-in. Promote own trailing `\u{00A0}` → `' '` only when `CaretArmMatch.VERIFIED` / `isCompositionCaretVerified` (hosts lacking `getExtractedText` or `armedCaretOffset` leave `\u{00A0}` untouched; `shouldSwallowIdleSpace` stays strict) and normalize verified own NBSP in `doubleSpacePeriod` (`wasPlainSpaceOwnNbsp`). Call `DisarmAutoSpace` from `onUpdateSelection` on non-expected caret moves. Wire English mode (D13). Keep mid-composition punctuation behavior (D14). | Null or truncated `InputConnection` degrades to `HOST_CONTEXT_UNAVAILABLE` and skips destructive swallows. |

## Settings, i18n & Migration

### Persisted keys & reset lists

| Concept | Shared key (desktop / iOS / Web) | Android `PreferenceKeys.kt` convention | Default |
|---|---|---|---|
| Romanization Auto-Space | `autoSpaceEnabled` *(reused)* | match existing `auto_space_enabled` / `autoSpaceEnabled` key | `false` |
| Han-Lo Auto-Space | `hanLoAutoSpaceEnabled` | matching snake_case/camelCase twin | `false` |
| Han-Lo In-Word Hyphen | `hanLoInWordHyphenEnabled` | matching snake_case/camelCase twin | `false` |

- **Upgrade path (D3)**: Existing `autoSpaceEnabled = true` users automatically land on `(ON, OFF, OFF)`. No migration script, no retired-key sweep, and no `.taigi` schema change.
- **Reset lists**: Add `hanLoAutoSpaceEnabled` and `hanLoInWordHyphenEnabled` to `desktop/crates/taigi-desktop-core/src/settings/keys.rs` `GENERAL_KEYS` (currently `34` entries on `ddbdf69cde2e`, growing to `36`), macOS `SettingsStore.swift` `resetGeneralSettings()`, and mobile Reset to Defaults.

### `i18n/settings.json` keys

Update existing `autoSpace*` strings to clarify Romanization scope, and add the two new toggle groups across all five locales (`hanji`, `tailo`, `poj`, `en`, `ja`), then run `make i18n` (`docs/contributing/i18n.md`):

- `autoSpace` / `autoSpaceInfo` / `autoSpaceHelp` — updated wording for `羅馬字自動空白` / Romanization Auto-Space.
- `hanLoAutoSpace` / `hanLoAutoSpaceInfo` / `hanLoAutoSpaceHelp` — `漢羅自動空白` / Han-Lo Auto-Space.
- `hanLoInWordHyphen` / `hanLoInWordHyphenInfo` / `hanLoInWordHyphenHelp` — `漢羅詞中連字符` / Han-Lo In-Word Hyphen.

### Cascade dimming (D4, D5)

- Host Settings panes on every platform display all three rows in order. When `input_mode == "tps"`, all three are disabled/dimmed. Otherwise Switch 2 is disabled when Switch 1 is OFF, and Switch 3 is disabled when Switch 2 is effectively OFF (or Switch 1 is OFF). Stored child values are preserved (unlike PR #1385's nested TPS per-rule toggles in `web/src/settings.js`, which set `hidden = true`, Switch 2 and Switch 3 stay visible and dimmed to match `outputBothScripts` and `tpsAutoCorrect`).
- Mobile in-keyboard quick overlays (`SettingsSelectionOverlay.swift`, `SettingsOverlayContent.kt`) expose Switches 1 & 2 only (no Switch 3).

## Phased PR Plan

| Phase | Scope | Stale-artifact gate | Verification |
|---|---|---|---|
| **0 (this PR, #1425)** | Design record & roadmap (`docs/architecture/auto-space-revamp-roadmap.md`, `docs/README.md`, `docs/roadmap.md`) | None | `make lint-doc-paths`, `python3 tools/invariant_labels.py`, `make scan-branch` |
| **1 — Engine core & proto schema (#1426)** | `engine/phonetics` (script classes + word-aware Han-Lo formatter), `engine/protos` (`envelope.proto` tags `23–25`, `composing.proto` ops `47–49`, field `51`, `CommitResolution` `8–10`, `ComposingResponse` `7`), `engine/composing` (`auto_space.rs` 2-slot provenance FSM + commit/idle verdicts + WYSIWYG rendering), `engine/nextword` (WYSIWYG predictions), `engine/dispatch` | `make protos` then `make build` | `make test` + unit/invariant tests for auto-space provenance and Han-Lo boundary rules |
| **2 — Desktop core + macOS / Windows / Linux (#1427)** | `taigi-desktop-core` settings/keys/bridge/session migration to engine verdicts, `i18n/settings.json` (`make i18n`; scope new `hanLo*` keys to `["macos", "windows", "linux"]` first — widening `"web"` in Phase 3 and `"ios"`/`"android"` in Phase 4 because `web/tests/chromeos-options.test.mjs` asserts every `web`-scoped caption exists in `web/src/index.html`), desktop host Settings 3-row cascade, macOS/Windows/Linux 1-char look-behind & look-ahead `HostCursorContext` adapters, temporary compat shim in `web/crates/taigi-web/src/session.rs` until Phase 3 so `make web-check` stays green, E2E scenarios in `e2e/scenarios/` (beside `s853-mixed-han-lo-auto-space.json`, `s866-swap-after-auto-space.json`). macOS (`taigi-macos-ffi`, High risk) can be peeled into a separate PR if Phase 2 grows too large. | `make protos`, `make build` / `make macos-libs` | `make desktop-check`, `make macos-rust-check`, `make -C macos test`, `make windows-check`, `make linux-check`, `make web-check`, Linux E2E scenarios |
| **3 — Web, Browser Extension & ChromeOS (#1429)** | `taigi-web` wiring (replacing Phase 2 shim), `web/src/settings.js` + `web/chromeos/options-form.mjs` 3-switch cascade UI, widen `i18n/settings.json` `hanLo*` keys to `"web"` + update caption tests, DOM/field look-behind & look-ahead `HostCursorContext`, ChromeOS `chrome.input.ime.onSurroundingTextChanged` (D12) | `make build` (if engine changed) | `make web-check`, `make web-e2e` |
| **4 — iOS & Android (#1428)** | Settings persistence, host Settings 3 rows + mobile quick overlay 2 rows, widen `i18n/settings.json` `hanLo*` keys to `"ios"`/`"android"`, `HostCursorContext` look-behind & look-ahead (incl. Compose `RecordingInputConnection` pre-mutation read), touch-caret disarm tightening (`onUpdateSelection` / `textDidChange`), mobile English mode (D13), preserve D14 mid-composition punctuation | `make ios-libs`, `make android-libs` | iOS `xcodebuild -project ios/TaigiKeyboard.xcodeproj -scheme TaigiKeyboardTests -destination 'platform=iOS Simulator,name=<device>' test`, Android `android/gradlew -p android :app:testDebugUnitTest` |
| **5 — Cleanup, proto retirement & invariants (#1430)** | Retire `ConfirmCompositionThenInsert` tags `3` & `4` (`reserved`), remove temporary `host_cursor: None` fallbacks, remove `TextBeforeCaret`, dead `policies::auto_space::is_gate_active`, and unused mobile `engineRomanSpaceArmed` shadows, update `docs/architecture/behavioral-invariants.md` §23, `docs/architecture/composing-state-boundary.md`, and `docs/engine/rust-core-proto.md` (after #1509–#1511 follow-ups) | `make protos` then `make build` | Full `make test`, `make lint`, and per-platform checks |

## Best practices alignment

| Choice | Reference | Note |
|---|---|---|
| Provenance FSM and spacing verdicts in Rust | `AGENTS.md` § Design principles (shared logic lives in the engine) | One verdict implementation replaces duplicated platform auto-space state machines |
| No blind fallback deletion | `AGENTS.md` § Design principles (no redundant fallback); `docs/architecture/behavioral-invariants.md` §23 | Destructive swallows require provenance arm + host verification; missing host context declines cleanly |
| Display formatting separate from canonical identity | `AGENTS.md` Core Principle #6; `docs/architecture/behavioral-invariants.md` §49 | Han-Lo spacing/hyphenation never mutates `display_text`, `canonical_tl`, or SQLite user stores |
| Intended behavior aligned, OS adapters native | `docs/contributing/cross-platform-alignment.md` | Each platform supplies `HostCursorContext` and applies verdicts via its native caret API |
| Context-aware spacing in CJK/Latin IMEs | `docs/references/mainstream-ime-comparison.md` | Standard surrounding-text probes are best-effort; engines degrade safely when host apps omit surrounding text (terminals, canvas editors) |

## Deliberately not adopted

- **Single-entry dictionary formatting for digit↔Hanji** (`角1`): D6 restricts `BoundaryScript` / `format_han_lo_boundaries` to Latin letters and CJK ideographs; single dictionary entries like `角1` stay untouched (while cursor look-around across commits and idle keys separates Hanji from ASCII digits `0`–`9`: `100|` + `箍` → `100 箍`, `第` + `1` + `名` → `第 1 名`, `我|` + `110` → `我 110`).
- **Spacing inside recalled learned phrases containing digits** (`打` + `110` → learns `打110`): keeping canonical `(漢字, canonical-TL)` identity and single-entry formatting untouched means picking `打` + `110` under Han-Lo ON writes `打 110` and learns canonical `打110`; recalling that learned phrase as a single entry displays `打110` (matching single-entry dictionary forms like `角1` and `100箍`).
- **Auto-space or Han-Lo spacing under TPS** (D5): Bopomofo/TPS mode stays fully exempt.
- **Rewriting existing explicit separators in dictionary or custom entries** (D7): entries like `gá-suh 爐`, `tso̍h--日`, or `厚 tshì-sìr` keep the separator their source chose.
- **Blindly deleting user-typed spaces without provenance** (D10): destructive swallows always require both an armed provenance slot and host verification.
- **Auto-prepending a space between two Romanization words via host look-behind** (D10): `Roman|→Roman` without a `RomanSpace` arm is never auto-spaced (avoids breaking deliberate Latin edits, abbreviations, and suffixes).
- **Hiding Switch 2/3 or placing Switch 3 in the mobile in-keyboard quick overlay** (D4): host Settings keeps disabled rows visible; mobile quick overlays stay compact with Switches 1 & 2 only.
- **Unifying mobile mid-composition punctuation with desktop `ConfirmCompositionThenInsert`** (D14): deferred out of this revamp to avoid coupling mobile punctuation routing changes with spacing semantics.
