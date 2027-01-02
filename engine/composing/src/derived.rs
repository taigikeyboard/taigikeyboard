//! Compute the display form for a raw composition buffer.
//!
//! TPS inputs are already display-ready (return as-is). POJ/TL inputs go
//! through the full `phonetics::api::normalize_tone` chain (POJ doubletap
//! preprocessing → permissive tone-mark placement → nasal-marker case
//! adjustment) per plan §3.2a.
//!
//! This is the rendering primitive behind [`crate::api::Phase::raw_input`] —
//! see `docs/engine/continuous-commit-and-display.md` §10.2 / §10.3 clarification β
//! for the `rawInput` contract. Each tone digit closes a segment and marks it
//! (`tai5gi2` → `tâigí`); under TL/POJ user-typed hyphens and spaces are
//! preserved and the engine never inserts a separator of its own
//! (behavioral-invariants §30). Under Sok-phah (`InputMode::Sh`), hosts may opt
//! in to visual syllable spaces via `AppConfig.sh_preedit_syllable_spaces`
//! (`#1607`, behavioral-invariants §67); those spaces exist only in preedit
//! display and never enter raw input or commits.

use protos::engine::AppConfig;

pub(crate) fn derived_display(raw: &str, config: &AppConfig) -> String {
    if raw.is_empty() {
        return String::new();
    }
    if phonetics::api::contains_tps(raw) {
        return strip_tps_separator_markers(raw);
    }
    if config.is_sh_layout() {
        if config.sh_preedit_syllable_spaces {
            return insert_sh_syllable_spaces(raw);
        }
        return raw.to_string();
    }
    phonetics::api::normalize_tone(raw, config)
}

/// Inserts ASCII spaces at Sok-phah phonetic syllable boundaries so
/// single-string native preedit hosts display visual breaks without altering
/// the raw buffer (`#1607`).
fn insert_sh_syllable_spaces(raw: &str) -> String {
    let boundaries = phonetics::sh_syllable_boundaries(raw);
    if boundaries.is_empty() {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len() + boundaries.len());
    let mut last = 0;
    for boundary in boundaries {
        out.push_str(&raw[last..boundary]);
        out.push(' ');
        last = boundary;
    }
    out.push_str(&raw[last..]);
    out
}

/// The tail text written when committing a pending tail directly (Design X, D7b):
/// Sok-phah decodes the raw shorthand buffer to TL or POJ; other modes match
/// [`derived_display`].
pub(crate) fn commit_tail_display(raw: &str, config: &AppConfig) -> String {
    if raw.is_empty() {
        return String::new();
    }
    if phonetics::api::contains_tps(raw) {
        return strip_tps_separator_markers(raw);
    }
    if config.is_sh_layout() {
        return phonetics::decode_sh_buffer(
            raw,
            config.renders_poj(),
            phonetics::case_transform::nasal_marker_case_mode(config),
        );
    }
    derived_display(raw, config)
}

/// The text a raw buffer is learned under — what [`derived_display`]
/// returned before permissive rendering, so a hidden tone boundary
/// (`tai5gi2` shows `tâigí`, `a1i1` shows `ai`) keeps its existing frequency
/// and association key (behavioral-invariants §34).
pub(crate) fn learning_text(raw: &str, config: &AppConfig) -> String {
    if phonetics::api::contains_tps(raw) {
        return strip_tps_separator_markers(raw);
    }
    if config.is_sh_layout() {
        return phonetics::sh_canonical_tl_from_raw(raw);
    }
    phonetics::api::literal_learning_text(raw, config)
}

/// The mode `raw` composes under: TPS once the buffer carries a Bopomofo
/// glyph, whatever `input_mode` says (v3.5.9 C-3b mode upgrade), else
/// `composing_mode`, which reads the TPS layout as TL until that glyph.
pub(crate) fn buffer_input_mode(raw: &str, config: &AppConfig) -> phonetics::InputMode {
    if phonetics::api::contains_tps(raw) {
        phonetics::InputMode::Tps
    } else {
        phonetics::api::composing_mode(config)
    }
}

/// §41 — drop the TPS separator markers from `raw`.
///
/// The keyboard's ASCII space in a TPS buffer is the tone-1 /
/// syllable-boundary MARKER, not text the user typed: it is appended so the
/// next dual-form consonant stays an onset (`phonetics::tps_adjust`), the
/// shadow records it as a lattice barrier
/// (`shadow::build_separator_shadow`), and §41 reads that barrier to pin the
/// unmarked tone. It therefore stays in the raw buffer and must be absent
/// from everything the raw buffer FEEDS the outside world: the pre-edit, the
/// text a commit writes, and the romanization handed to NextWord. Every TPS
/// glyph, tone mark included, passes through untouched; only `U+0020` goes,
/// and only for a buffer that actually carries TPS (a TL / POJ space is a
/// literal word boundary and survives).
pub(crate) fn strip_tps_separator_markers(raw: &str) -> String {
    if phonetics::api::contains_tps(raw) {
        return tps_slice_display(raw);
    }
    raw.to_string()
}

/// A slice of a buffer already known to be TPS, without the separator
/// markers (§41). The slice need not hold a glyph itself (`- `), which
/// [`strip_tps_separator_markers`] would read as romanization.
pub(crate) fn tps_slice_display(tps_slice: &str) -> String {
    tps_slice.replace(' ', "")
}

/// Where a caret sitting at raw byte offset `caret` lands inside `display`
/// (the [`derived_display`] of the same `raw`), as a UTF-16 offset — the unit
/// both desktop hosts take (`NSRange` for `setMarkedText`, `cch` for
/// `ITfRange::ShiftEnd`).
///
/// Deriving the display of `raw[..caret]` alone and taking its length is NOT
/// this: `ng|5` renders `n̂g`, whose prefix `ng` is two code units but whose
/// caret belongs after the `g` at three. Later tone digits can also change
/// marks on letters before the caret, so use the full rendered buffer. Thus
/// the raw and display strings are walked in lockstep, relying on what the
/// derivation chain does to a character and nothing else:
///
/// - it inserts combining marks (tone marks, the POJ dot) after a letter —
///   a matched letter consumes the nonzero-CCC marks that follow it, so the
///   caret never lands between a letter and its marks;
/// - it drops a raw character: the trailing tone digit and a TPS separator
///   marker have no display counterpart, so a raw character that does not
///   match the next display letter is one the chain dropped and maps right
///   after the display character before it;
///   permissive tone digits use explicit renderer decisions because a later
///   identical literal digit could otherwise match the hidden one;
/// - it folds a POJ double tap, `oo` → `o\u{0358}` / `nn` → `ⁿ` (`ᴺ` after a
///   capital vowel). Both taps
///   are the same letter, so the second one cannot be told from a later
///   `o` / `n` by matching alone (`hoo|on` would land after the third `o`);
///   the fold is recognised by its signature instead — the matched `o` carries
///   the dot, or the matched letter IS a nasal marker — together with the next raw
///   character being that same letter, and the second tap is consumed there.
///
/// Typed case is preserved (`taI2` → `táI`, `Tai5` → `Tâi`); letters are
/// still compared case-insensitively so the map never depends on it.
///
/// Folded positions (`ho|o`, `tin|n`, the digit) share a display offset with
/// their neighbour; the caret takes no visible step there. `caret` past the
/// end clamps to the end; off a char boundary it lands after the character
/// holding that byte.
///
/// The "never adds a base letter" premise is pinned where it can break, in
/// `phonetics::tone_render` (`normalize_tone_never_adds_a_base_letter`).
pub(crate) fn display_caret_utf16(
    raw: &str,
    display: &str,
    caret: usize,
    config: &AppConfig,
) -> usize {
    if caret >= raw.len() {
        return display.encode_utf16().count();
    }
    if config.is_sh_layout() && config.sh_preedit_syllable_spaces {
        // Match the lockstep walk below: count every character starting strictly
        // before `caret` (clamping an off-boundary byte offset to the end of its
        // character) plus every virtual space inserted strictly before `caret`.
        // Strict `< caret` keeps a caret sitting right at a syllable boundary
        // BEFORE the virtual space (`tj5| gi2`), matching Web's `.preedit-caret`
        // before `.preedit-gap`.
        let raw_utf16: usize = raw
            .char_indices()
            .take_while(|&(offset, _)| offset < caret)
            .map(|(_, c)| c.len_utf16())
            .sum();
        let inserted_spaces = phonetics::sh_syllable_boundaries(raw)
            .into_iter()
            .filter(|&b| b < caret)
            .count();
        return raw_utf16 + inserted_spaces;
    }
    let mut display_chars = display.chars().peekable();
    let consumed_digits = if phonetics::api::contains_tps(raw) || config.is_sh_layout() {
        Vec::new()
    } else {
        phonetics::api::consumed_tone_digit_offsets(raw, config)
    };
    let mut display_utf16 = 0;
    let mut raw_chars = raw.char_indices().peekable();
    while let Some((raw_offset, raw_char)) = raw_chars.next() {
        if raw_offset >= caret {
            break;
        }
        display_utf16 += absorb_marks(&mut display_chars).utf16_len;
        if consumed_digits.binary_search(&raw_offset).is_ok() {
            continue;
        }
        let Some(&display_char) = display_chars.peek() else {
            continue;
        };
        if !same_base_scalar(raw_char, display_char) {
            continue;
        }
        display_chars.next();
        display_utf16 += display_char.len_utf16();
        let marks = absorb_marks(&mut display_chars);
        display_utf16 += marks.utf16_len;

        let is_fold_signature = (marks.has_poj_dot && raw_char.eq_ignore_ascii_case(&'o'))
            || (NASAL_MARKERS.contains(&display_char) && raw_char.eq_ignore_ascii_case(&'n'));
        let next_is_second_tap = raw_chars
            .peek()
            .is_some_and(|&(_, next)| next.eq_ignore_ascii_case(&raw_char));
        if is_fold_signature && next_is_second_tap {
            let (second_tap_offset, _) = raw_chars.next().unwrap();
            if second_tap_offset >= caret {
                break;
            }
        }
    }
    display_utf16
}

/// `ⁿ` and its capital `ᴺ` (what `adjust_nasal_marker_case` writes after an
/// upper-case vowel) — the display side of a folded `nn`.
const NASAL_MARKERS: [char; 2] = ['\u{207f}', '\u{1d3a}'];

struct AbsorbedMarks {
    utf16_len: usize,
    has_poj_dot: bool,
}

/// Consumes the run of combining marks (nonzero canonical combining class)
/// at the front of `chars`.
fn absorb_marks(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> AbsorbedMarks {
    let mut absorbed = AbsorbedMarks {
        utf16_len: 0,
        has_poj_dot: false,
    };
    while let Some(&c) = chars.peek() {
        if unicode_normalization::char::canonical_combining_class(c) == 0 {
            break;
        }
        absorbed.utf16_len += c.len_utf16();
        absorbed.has_poj_dot |= c == '\u{0358}';
        chars.next();
    }
    absorbed
}

/// `raw_char` and `display_char` share their first compatibility-decomposed
/// scalar, case aside: `a` ↔ `â`, `I` ↔ `i`, `n` ↔ `ⁿ`.
fn same_base_scalar(raw_char: char, display_char: char) -> bool {
    use unicode_normalization::UnicodeNormalization;
    let raw_base = raw_char.nfkd().next().unwrap_or(raw_char);
    let display_base = display_char.nfkd().next().unwrap_or(display_char);
    raw_base.to_lowercase().eq(display_base.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{NailedSegment, Phase};

    fn config_tl() -> AppConfig {
        AppConfig {
            input_mode: "tl".to_string(),
            oo_doubletap_enabled: false,
            nn_doubletap_enabled: false,
            is_hanji_first: false,
            output_both_scripts: false,
            candidate_display_mode: 0,
            syllable_separator: 0,
            force_lowercase_nasal_marker: false,
            tps_or_maps_to_er: false,
            hanji_conversion: None,
            dictionary_sources: None,
            custom_dictionary_disabled: false,
            c_types_affricate: false,
            f_types_hyphen: false,
            khinsiann_in_hanji: false,
            han_lo_mixed: false,
            tps_auto_correct_disabled: false,
            tps_auto_correct_rules: None,
            auto_space_enabled: false,
            han_lo_auto_space_enabled: false,
            han_lo_in_word_hyphen_enabled: false,
            nasal_marker_case_mode: 0,
            learning_paused: false,
            prefer_poj_output: false,
            sh_preedit_syllable_spaces: false,
        }
    }

    fn config_poj() -> AppConfig {
        AppConfig {
            input_mode: "poj".to_string(),
            ..config_tl()
        }
    }

    fn config_poj_doubletap() -> AppConfig {
        AppConfig {
            oo_doubletap_enabled: true,
            nn_doubletap_enabled: true,
            ..config_poj()
        }
    }

    /// Every char boundary of `raw` → the display offset the caret gets there.
    fn caret_map(raw: &str, config: &AppConfig) -> (String, Vec<usize>) {
        let display = derived_display(raw, config);
        let boundaries = raw
            .char_indices()
            .map(|(offset, _)| offset)
            .chain(std::iter::once(raw.len()))
            .map(|offset| display_caret_utf16(raw, &display, offset, config))
            .collect();
        (display, boundaries)
    }

    #[test]
    fn display_caret_tone_digit_folds_into_the_marked_vowel() {
        // trace: raw t|a|i|5, display "tâi" (t, â, i: 3 units). t→1; a matches
        // â→2; i→3; 5 unmatched (dropped) → stays 3; end → 3.
        let (display, boundaries) = caret_map("tai5", &config_tl());
        assert_eq!(display, "t\u{e2}i");
        assert_eq!(boundaries, vec![0, 1, 2, 3, 3]);
    }

    #[test]
    fn display_caret_syllabic_nasal_keeps_the_caret_after_the_marked_letter() {
        // Codex counterexample `ng|5`: display is n + U+0302 + g (no
        // precomposed form). trace: n matches n→1, then the mark is
        // absorbed→2; g→3; 5 dropped→3. Prefix-derivation would have said 2.
        let (display, boundaries) = caret_map("ng5", &config_tl());
        assert_eq!(display, "n\u{302}g");
        assert_eq!(boundaries, vec![0, 2, 3, 3]);
    }

    #[test]
    fn display_caret_literal_buffer_is_identity() {
        // Zero is not a tone digit, so it remains visible and consumes an
        // ordinary display position.
        let (display, boundaries) = caret_map("ka0i", &config_tl());
        assert_eq!(display, "ka0i");
        assert_eq!(boundaries, vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn display_caret_permissive_tones_map_each_dropped_digit() {
        let config = config_tl();
        let (display, boundaries) = caret_map("tai5gi2", &config);
        assert_eq!(display, "tâigí");
        assert_eq!(boundaries, vec![0, 1, 2, 3, 3, 4, 5, 5]);
        let (display, boundaries) = caret_map("ka2i", &config);
        assert_eq!(display, "kái");
        assert_eq!(boundaries, vec![0, 1, 2, 2, 3]);
        // A hidden `2` and a visible `2`: the renderer's decision, not the
        // digit's value, says which one has no display position.
        let (display, boundaries) = caret_map("a2b2", &config);
        assert_eq!(display, "áb2");
        assert_eq!(boundaries, vec![0, 1, 1, 2, 3]);
        let (display, boundaries) = caret_map("2a2", &config);
        assert_eq!(display, "2á");
        assert_eq!(boundaries, vec![0, 1, 2, 2]);
        let poj = config_poj_doubletap();
        let (display, boundaries) = caret_map("hoo2b2", &poj);
        assert_eq!(display, "hó͘b2");
        assert_eq!(boundaries, vec![0, 1, 3, 3, 3, 4, 5]);
    }

    #[test]
    fn display_caret_digit_runs_are_one_to_one() {
        // trace: a digit next to a digit is never a tone, so every digit of
        // the run keeps its display position; `tai55gi2` still marks `gí`.
        let config = config_tl();
        for raw in ["a22", "a23", "a01b2", "a10b2"] {
            let (display, boundaries) = caret_map(raw, &config);
            assert_eq!(display, raw);
            assert_eq!(boundaries, (0..=raw.len()).collect::<Vec<_>>(), "{raw}");
        }
        let (display, boundaries) = caret_map("tai55gi2", &config);
        assert_eq!(display, "tai55gí");
        assert_eq!(boundaries, vec![0, 1, 2, 3, 4, 5, 6, 7, 7]);
        let (display, boundaries) = caret_map("hoo22", &config_poj_doubletap());
        assert_eq!(display, "ho͘22");
        assert_eq!(boundaries, vec![0, 1, 3, 3, 4, 5]);
    }

    #[test]
    fn permissive_tones_keep_earlier_marks_while_typing_and_backspacing() {
        use crate::api::{Engine, Intent};
        let config = config_tl();
        let mut engine = Engine::new();
        engine.apply(
            Intent::Start {
                text: "tai5".into(),
            },
            &config,
        );
        for (ch, expected) in [("g", "tâig"), ("i", "tâigi"), ("2", "tâigí")] {
            let response = engine.apply(Intent::Append { ch: ch.into() }, &config);
            assert_eq!(response.preedit.unwrap().display_text, expected);
        }
        for expected in ["tâigi", "tâig", "tâi", "tai"] {
            let response = engine.apply(Intent::DeleteBackward, &config);
            assert_eq!(response.preedit.unwrap().display_text, expected);
        }
    }

    #[test]
    fn permissive_repeated_digit_caret_matches_insertion() {
        use crate::api::{CaretDirection, Engine, Intent};
        let config = config_tl();
        let mut engine = Engine::new();
        engine.apply(
            Intent::Start {
                text: "a2b2".into(),
            },
            &config,
        );
        let response = engine.apply(
            Intent::MoveCaret {
                direction: Some(CaretDirection::Left),
            },
            &config,
        );
        let preedit = response.preedit.unwrap();
        assert_eq!(preedit.display_text, "áb2");
        assert_eq!(preedit.caret_utf16, 2);
        let response = engine.apply(Intent::Append { ch: "t".into() }, &config);
        let preedit = response.preedit.unwrap();
        assert_eq!(preedit.display_text, "ábt2");
        assert_eq!(preedit.caret_utf16, 3);
    }

    #[test]
    fn display_caret_hyphen_and_case_are_one_to_one() {
        // trace: "Tai5-gI2" → "Tâi-gÍ" (typed capital kept). T~T→1, a~â→2,
        // i→3, 5 dropped→3, -→4, g→5, I~Í→6, 2 dropped→6.
        let (display, boundaries) = caret_map("Tai5-gI2", &config_tl());
        assert_eq!(display, "T\u{e2}i-g\u{cd}");
        assert_eq!(boundaries, vec![0, 1, 2, 3, 3, 4, 5, 6, 6]);
    }

    #[test]
    fn display_caret_poj_double_o_shares_one_offset_across_the_fold() {
        // POJ doubletap: "hoon" → "ho͘n" (h, o, U+0358, n: 4 units). trace:
        // h→1; first o matches o→2 then absorbs U+0358→3; the dot + next raw
        // `o` is the fold signature → second o consumed, stays 3; n→4. So `h|oo`=1, `ho|o`=3, `hoo|`=3,
        // and the caret before the trailing n is 3, not the end.
        let (display, boundaries) = caret_map("hoon", &config_poj_doubletap());
        assert_eq!(display, "ho\u{358}n");
        assert_eq!(boundaries, vec![0, 1, 3, 3, 4]);
    }

    #[test]
    fn display_caret_poj_nasal_double_n_matches_the_first_tap() {
        // POJ doubletap: "tinn" → "tiⁿ" (U+207F, NFKD `n`). trace: t→1, i→2,
        // first n matches ⁿ→3, the fold signature consumes the second n→3.
        let (display, boundaries) = caret_map("tinn", &config_poj_doubletap());
        assert_eq!(display, "ti\u{207f}");
        assert_eq!(boundaries, vec![0, 1, 2, 3, 3]);
    }

    #[test]
    fn display_caret_poj_tone_on_double_o_never_splits_the_cluster() {
        // "koo2" → k + ó + U+0358 (POJ puts the mark between o and the dot;
        // NFC keeps ó precomposed). trace: k→1; o matches ó→2, absorbs
        // U+0358→3; o dropped→3; 2 dropped→3.
        let (display, boundaries) = caret_map("koo2", &config_poj_doubletap());
        assert_eq!(display, "k\u{f3}\u{358}");
        assert_eq!(boundaries, vec![0, 1, 3, 3, 3]);
    }

    #[test]
    fn display_caret_tps_separator_marker_takes_no_step() {
        // TPS: the U+0020 marker is dropped from the display. trace over
        // "ㄉㄞ ㄍ" (raw bytes 3+3+1+3): ㄉ→1, ㄞ→2, ' ' dropped→2, ㄍ→3.
        let (display, boundaries) = caret_map("\u{3109}\u{311e} \u{310d}", &config_tl());
        assert_eq!(display, "\u{3109}\u{311e}\u{310d}");
        assert_eq!(boundaries, vec![0, 1, 2, 2, 3]);
    }

    #[test]
    fn display_caret_past_the_end_clamps_and_off_boundary_lands_after_the_char() {
        assert_eq!(display_caret_utf16("tai5", "t\u{e2}i", 99, &config_tl()), 3);
        // Byte 1 sits inside the 3-byte ㄉ: the walk consumes ㄉ (boundary 0
        // is below the caret) and stops at ㄞ (boundary 3 is not), so the
        // caret lands after ㄉ.
        assert_eq!(
            display_caret_utf16("\u{3109}\u{311e}", "\u{3109}\u{311e}", 1, &config_tl()),
            1
        );
        assert_eq!(display_caret_utf16("", "", 0, &config_tl()), 0);
    }

    #[test]
    fn display_caret_folded_double_o_does_not_steal_a_later_o() {
        // Codex post-impl counterexample: "hooon" folds only the first pair →
        // "ho͘on". trace: h→1; o matches o, absorbs the dot→3, the dot + next
        // raw `o` is the fold signature → second tap consumed, still 3;
        // third o matches the display o→4; n→5. So `hoo|on` is 3 and typing
        // `k` there gives `ho͘kon` with the caret where the host showed it.
        let (display, boundaries) = caret_map("hooon", &config_poj_doubletap());
        assert_eq!(display, "ho\u{358}on");
        assert_eq!(boundaries, vec![0, 1, 3, 3, 4, 5]);
    }

    #[test]
    fn display_caret_typed_poj_dot_is_not_a_fold() {
        // The user typed o͘ themselves (custom key): raw "ho\u{358}o" is
        // already the display. trace: h→1; o matches o, absorbs the typed
        // dot→3, but the next raw char is the dot, not `o` → no fold; the raw
        // dot matches no letter → dropped, 3; the second o matches→4.
        let raw = "ho\u{358}o";
        let (display, boundaries) = caret_map(raw, &config_poj_doubletap());
        assert_eq!(display, raw);
        assert_eq!(boundaries, vec![0, 1, 3, 3, 4]);
    }

    #[test]
    fn display_caret_capital_nasal_marker_is_a_fold_too() {
        // Codex re-review: after a capital vowel the chain writes ᴺ (U+1D3A),
        // whose NFKD is `N`. "TINNN" → "TIᴺN". trace: T→1, I→2, N matches
        // ᴺ→3 and the next raw N is the second tap → consumed, 3; N→4.
        let (display, boundaries) = caret_map("TINNN", &config_poj_doubletap());
        assert_eq!(display, "TI\u{1d3a}N");
        assert_eq!(boundaries, vec![0, 1, 2, 3, 3, 4]);
    }

    #[test]
    fn display_caret_folded_nasal_does_not_steal_a_later_n() {
        // "tinnn" → "tiⁿn" (the pair folds, the third n stays). trace: t→1,
        // i→2, n matches ⁿ→3 and the next raw n is the second tap → consumed,
        // 3; third n matches n→4.
        let (display, boundaries) = caret_map("tinnn", &config_poj_doubletap());
        assert_eq!(display, "ti\u{207f}n");
        assert_eq!(boundaries, vec![0, 1, 2, 3, 3, 4]);
    }

    /// A composition with nothing nailed — what `raw_input` derives from.
    fn pending(raw: &str) -> Phase {
        Phase::Continuous {
            raw: raw.to_string(),
            caret: raw.len(),
            nailed: Vec::new(),
            conversion: None,
        }
    }

    #[test]
    fn raw_input_idle_is_empty() {
        assert_eq!(Phase::Idle.raw_input(&config_tl()), "");
    }

    #[test]
    fn raw_input_composing_empty_is_empty() {
        let phase = pending("");
        assert_eq!(phase.raw_input(&config_tl()), "");
    }

    // INVARIANT_TL_INPUT_LITERAL_NO_POJ_SPELLING_FOLD (behavioral-invariants.md §30)
    #[test]
    fn raw_input_composing_tl_is_literal_no_poj_spelling_fold() {
        // TL composing display is literal (2026-06-05): the tone mark lands
        // on the typed letters with NO spelling fold. POJ-style `goa2` keeps
        // `goa` (mark on `a` per TL rule → `goá`), NOT canonicalized to `guá`.
        // `ai3`→`ài`, `li2`→`lí`; hyphens preserved.
        let phase = pending("goa2-ai3-li2");
        assert_eq!(phase.raw_input(&config_tl()), "go\u{e1}-\u{e0}i-l\u{ed}");
    }

    #[test]
    fn raw_input_composing_tl_preserves_special_final_eng() {
        // Regression for the `téng` bug: the TL special nasal final `eng`
        // [ɛŋ] must NOT be folded to `ing` [iŋ]. `teng2` → `téng`, NOT `tíng`.
        let phase = pending("teng2");
        assert_eq!(phase.raw_input(&config_tl()), "t\u{e9}ng");
    }

    // INVARIANT_TL_INPUT_LITERAL_NO_POJ_SPELLING_FOLD (behavioral-invariants.md §30)
    #[test]
    fn raw_input_composing_poj_is_literal_no_spelling_fold() {
        // POJ composing display is ALSO literal (2026-06-05): the tone mark
        // lands on the typed letters, NO spelling conversion. A user typing TL
        // spelling in POJ mode keeps it: `ting2` → `tíng` (NOT `téng`). POJ-
        // spelled input is likewise verbatim with POJ tone placement:
        // `goa2` → `góa` (mark on `o`), `teng2` → `téng`.
        assert_eq!(pending("ting2").raw_input(&config_poj()), "t\u{ed}ng");
        assert_eq!(pending("goa2").raw_input(&config_poj()), "g\u{f3}a");
        assert_eq!(pending("teng2").raw_input(&config_poj()), "t\u{e9}ng");
    }

    #[test]
    fn raw_input_composing_caps_lock_keeps_every_capital() {
        // Caps Lock `SIANN5` must read `SIÂᴺ`, not `Siâⁿ` (Discord report
        // 2026-09-14): the preedit is also what a commit writes.
        assert_eq!(
            pending("SIANN5").raw_input(&config_poj_doubletap()),
            "SI\u{c2}\u{1d3a}"
        );
    }

    #[test]
    fn raw_input_composing_poj_applies_both_doubletap_affordances() {
        // The preedit is what the user sees AND what a commit writes to the
        // document, so pin the fix on the real display path, not just on
        // `normalize_tone` in isolation: with both toggles on, typing
        // `h o o n n` must read `ho͘ⁿ`, not `ho͘nn`.
        let config = AppConfig {
            oo_doubletap_enabled: true,
            nn_doubletap_enabled: true,
            ..config_poj()
        };
        assert_eq!(pending("hoonn").raw_input(&config), "ho\u{0358}\u{207f}");
        assert_eq!(pending("hoonnh").raw_input(&config), "ho\u{0358}\u{207f}h");
        // Canonical spelling unchanged.
        assert_eq!(pending("honn").raw_input(&config), "ho\u{207f}");
    }

    #[test]
    fn raw_input_composing_tl_marks_unseparated_syllables_without_adding_hyphens() {
        // Each tone closes its typed segment; no syllable separators are
        // inferred or inserted.
        let phase = pending("goa2ai3li2");
        assert_eq!(phase.raw_input(&config_tl()), "goáàilí");
    }

    #[test]
    fn raw_input_composing_poj_uses_poj_diacritics() {
        let phase = pending("goa2");
        assert_eq!(phase.raw_input(&config_poj()), "góa");
    }

    #[test]
    fn raw_input_continuous_returns_pending_tail_only() {
        // Mid-commit state: "tsua" already nailed, "li2" still pending.
        let phase = Phase::Continuous {
            raw: "li2".to_string(),
            caret: 0,
            nailed: vec![NailedSegment {
                display_text: "紙".to_string(),
                canonical_text: "紙".to_string(),
                raw_text: "tsua".to_string(),
                association_tl: "tsuá".to_string(),
                hanji: None,
                raw_span: (0, 4),
                syllable_count: 1,
                is_picked: true,
                picked_while_paused: false,
            }],
            conversion: None,
        };
        assert_eq!(phase.raw_input(&config_tl()), "lí");
    }

    #[test]
    fn raw_input_continuous_empty_pending_is_empty() {
        let phase = Phase::Continuous {
            raw: String::new(),
            caret: 0,
            nailed: vec![NailedSegment {
                display_text: "紙".to_string(),
                canonical_text: "紙".to_string(),
                raw_text: "tsua".to_string(),
                association_tl: "tsuá".to_string(),
                hanji: None,
                raw_span: (0, 4),
                syllable_count: 1,
                is_picked: true,
                picked_while_paused: false,
            }],
            conversion: None,
        };
        assert_eq!(phase.raw_input(&config_tl()), "");
    }

    #[test]
    fn raw_input_tps_glyphs_pass_through_verbatim() {
        let phase = pending("ㄍㄨㄚˋ");
        assert_eq!(phase.raw_input(&config_tl()), "ㄍㄨㄚˋ");
    }

    // §41 — the separator marker is hidden at the display seam. Trailing
    // (`ㄒㄧ` + space, the reported case), interior (`ㄍㄠ`␣`ㄉㄞ`), and
    // repeated separators all render as the bare glyph run.
    #[test]
    fn raw_input_tps_hides_the_trailing_separator_marker() {
        let phase = pending("ㄒㄧ ");
        assert_eq!(phase.raw_input(&config_tl()), "ㄒㄧ");
    }

    #[test]
    fn raw_input_tps_hides_an_interior_separator_marker() {
        let phase = pending("ㄍㄠ ㄉㄞ");
        assert_eq!(phase.raw_input(&config_tl()), "ㄍㄠㄉㄞ");
    }

    #[test]
    fn raw_input_tps_hides_repeated_separator_markers() {
        let phase = pending("ㄍㄠ  ㄉㄞ ");
        assert_eq!(phase.raw_input(&config_tl()), "ㄍㄠㄉㄞ");
    }

    #[test]
    fn raw_input_tps_keeps_tone_marks_while_hiding_the_separator() {
        let phase = pending("ㄉㄞˊ ㆣㄧˋ");
        assert_eq!(phase.raw_input(&config_tl()), "ㄉㄞˊㆣㄧˋ");
    }

    // A TL/POJ space is a literal word boundary and must survive — the
    // hide rule is TPS-only, keyed on the buffer actually carrying TPS.
    #[test]
    fn raw_input_tl_keeps_a_literal_space() {
        let phase = pending("tai uan");
        assert_eq!(phase.raw_input(&config_tl()), "tai uan");
    }

    // INVARIANT_sh_preedit_syllable_spaces (§67)
    #[test]
    fn derived_display_sh_inserts_syllable_spaces_only_when_enabled() {
        let off = AppConfig {
            input_mode: "sh".to_string(),
            sh_preedit_syllable_spaces: false,
            ..config_tl()
        };
        let on = AppConfig {
            sh_preedit_syllable_spaces: true,
            ..off.clone()
        };
        for (raw, expected_on) in [
            ("tj5gi2", "tj5 gi2"),
            ("tjwzn", "tj wzn"),
            ("tj5-gi2", "tj5-gi2"),
            ("---", "---"),
            ("tj", "tj"),
        ] {
            assert_eq!(derived_display(raw, &on), expected_on, "enabled: {raw}");
            assert_eq!(derived_display(raw, &off), raw, "disabled: {raw}");
        }
    }

    // INVARIANT_sh_preedit_syllable_spaces (§67)
    #[test]
    fn display_caret_sh_steps_across_virtual_syllable_spaces() {
        let on = AppConfig {
            input_mode: "sh".to_string(),
            sh_preedit_syllable_spaces: true,
            ..config_tl()
        };
        let (display, boundaries) = caret_map("tj5gi2", &on);
        assert_eq!(display, "tj5 gi2");
        // caret=3 sits right at the boundary before the virtual space.
        assert_eq!(boundaries, vec![0, 1, 2, 3, 5, 6, 7]);

        let (display, boundaries) = caret_map("tjwzn", &on);
        assert_eq!(display, "tj wzn");
        assert_eq!(boundaries, vec![0, 1, 2, 4, 5, 6]);
    }
}
