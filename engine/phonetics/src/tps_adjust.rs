//! TPS keystroke auto-correct — the rules the composing `TpsKey` op runs on
//! every TPS key (every platform sends `TpsKey`; no platform runs these
//! itself). The caller gates by TPS input mode; `adjust` does not.
//!
//! Trigger sets for syllabic-nasal (`{ㄇ, ㄫ}`) and palatalization
//! (`{ㄗ, ㄘ, ㄙ, ㆡ}`) are disjoint by `lastChar`, so the `?:` short-circuit
//! is observationally equivalent to running both checks unconditionally.

use crate::tps::fold_tps_glyph_alias;
use once_cell::sync::Lazy;
use std::collections::HashSet;

/// The entering-tone stop codas: TL `p` `t` `k` `h` finals.
const STOP_CODAS: [char; 4] = ['ㆴ', 'ㆵ', 'ㆻ', 'ㆷ'];

// Syllable-boundary chars: end the current syllable so a new dual-form
// initial after one of these stays as the initial form. Includes tone
// marks, entering-tone finals, syllabic nasals, precomposed nasal-coda
// compound finals, and nasalized vowel finals — all sourced from
// `tps::ZHUYIN_VOWELS`. (Space is handled separately by the inline
// `last == ' '` check at the call site.)
//
// Pure-vowel finals (ㄚ ㄧ ㄨ ㄛ ㄜ ㄞ ㄠ etc.) are INTENTIONALLY excluded:
// they are syllable-end-ambiguous and the entering-tone auto-correct
// (ㄍㄚ + ㄉ → ㄍㄚㆵ for `kat`) depends on Rule 2 treating them as non-boundary.
//
// Nasalized vowel + ㄏ also forms the legal nasalized checked final `-nnh`
// (annh, ennh, innh, iannh per §3.2.5; ainnh, aunnh per §3.2.6 dialectal),
// but local look-back cannot distinguish that from cross-syllable
// `<nasalized-vowel> + ㄏ-initial` like `ㄏㄨㆩㄏㄧ` (歡喜 = huann-hi).
// Continuous-input correctness wins — `-nnh` checked syllables are rare
// and the dictionary stores them in precomposed `ㆷ` form, so users reach
// them via dictionary lookup rather than auto-correct.
static SYLLABLE_BOUNDARY_CHARS: Lazy<HashSet<char>> = Lazy::new(|| {
    // Checked-tone finals (entering-tone consonants — end syllable). Tone
    // marks are read by [`is_syllable_boundary`] from the canonical set.
    let mut set: HashSet<char> = STOP_CODAS.into_iter().collect();
    // Syllabic nasals (ㆬ ㄣ ㆭ = m/n/ng in ZHUYIN_VOWELS) + contextual
    // `ㄥ` (ㄫ after ㄧ — see adjust_initial_key).
    for c in ['ㆬ', 'ㄣ', 'ㆭ', 'ㄥ'] {
        set.insert(c);
    }
    // Precomposed nasal-coda compound finals (am/an/ang/om/ong per
    // `ZHUYIN_VOWELS` lines 51-64).
    for c in ['ㆰ', 'ㄢ', 'ㄤ', 'ㆱ', 'ㆲ'] {
        set.insert(c);
    }
    // Nasalized vowel finals (ainn/aunn/ann/enn/inn/onn/unn per
    // `ZHUYIN_VOWELS` lines 44-50). Vowel + inherent nasalization = complete
    // syllable; next dual-form initial starts a new syllable.
    for c in ['ㆪ', 'ㆥ', 'ㆧ', 'ㆫ', 'ㆩ', 'ㆮ', 'ㆯ'] {
        set.insert(c);
    }
    set
});

/// Whether `c` closes a syllable: a tone mark ([`crate::tps::is_tps_tone_mark`],
/// incl. the combining tone-8 dot stored over a stop coda) or one of
/// [`SYLLABLE_BOUNDARY_CHARS`], reading the ㆳ glyph alias as ㆪ
/// ([`fold_tps_glyph_alias`]).
fn is_syllable_boundary(c: char) -> bool {
    crate::tps::is_tps_tone_mark(c) || SYLLABLE_BOUNDARY_CHARS.contains(&fold_tps_glyph_alias(c))
}

/// Returns context-adjusted TPS character for keys with dual initial/final
/// forms. At syllable start → keep initial form. Not at syllable start →
/// final form (with ㄫ context-aware: after ㄧ → ㄥ, otherwise → ㆭ).
fn adjust_initial_key(char_str: &str, raw_input: &str) -> String {
    let Some(first) = char_str.chars().next() else {
        return char_str.to_string();
    };
    if !matches!(first, 'ㄇ' | 'ㄋ' | 'ㄫ' | 'ㄅ' | 'ㄉ' | 'ㄍ' | 'ㄏ') {
        return char_str.to_string();
    }
    if raw_input.is_empty() {
        return char_str.to_string();
    }
    let last = raw_input.chars().last().unwrap();
    if last == ' ' || is_syllable_boundary(last) {
        return char_str.to_string();
    }
    if pending_open_syllable(raw_input).bytes().all(|b| b == b'-') {
        return char_str.to_string();
    }
    // Phonotactic gate (all dual-form finals — STOPS ㄅㄉㄍㄏ → ㆴㆵㆻㆷ AND
    // NASALS ㄇㄋㄫ → ㆬㄣㆭ/ㄥ): a dual-form final can attach only to specific
    // nuclei per the entering-tone finals (§3.2.4) + nasal-coda finals
    // (§3.2.3) tables (`taigi-phonetics-reference.md` / `tables.rs::TL_FINALS`).
    // `au` admits NO stop coda (no aut/aup/auk — only `-h`, e.g. auh 搯) and
    // NO nasal coda (no aum/aun/aung); `u` admits no `-m` (no `um`). The
    // blanket "convert after any pure vowel" rule therefore mis-builds
    // `ㄍㄠ`+`ㄉ` → `ㄍㄠㆵ` (kaut) and `ㄍㄨ`+`ㄇ` → `ㄍㄨㆬ` (kum) — both
    // non-syllables — stranding the NEXT syllable's initial; first tone has
    // no tone mark to delimit, so nothing stops it (the `第一調穩死` bug:
    // 交代 kau-tài, 龜毛 ku-môo). When the current open syllable cannot take
    // this final, keep the INITIAL form so it begins the next syllable; the
    // existing lattice then segments `ㄍㄠㄉㄞ` → 交代, `ㄍㄨㄇㆦ` → 龜毛.
    //
    // Gate only when the boundary-suffix is itself exactly ONE valid
    // syllable (a vowel-final open syllable, or a syllabic `m`/`ng`) AND
    // `<suffix><coda>` is NOT a valid syllable. A multi-syllable no-space
    // suffix (`ㄍㄠㄉㄚ`) is not one syllable → fall through to the legacy
    // convert (unchanged behaviour, no regression); an ambiguous-but-valid
    // coda (`ㄚ`+`ㄉ`=kat) converts as before (the alternate next-initial
    // reading is reached via the boundary space). Validity is decided by
    // `TL_FINALS` (+ the production dict): `uat`/`uak` are codas (convert)
    // but `uap` is NOT. The §3.2.4 "(rare)" note for `uap` is contradicted
    // by the authoritative MOE §4 table (which lists `uat`, not `uap`) and
    // is absent from every code table and the dict (only 鬱懊癖's `tl_abbrev`
    // "uap" exists — an acronym, not a final), so `ㄍㄨㄚ`+`ㄅ` correctly
    // keeps the initial.
    // Rule 2b (syllabic-nasal, `syllabic_nasal_replacement`) interaction:
    // when the gate now keeps `ㄇ`/`ㄫ` an initial after a vowel and a TONE
    // MARK follows, Rule 2b retroactively folds it to ㆬ/ㆭ. For `ㄇ` this
    // reconstructs byte-identically the same invalid `kum` the old blanket
    // fold produced; for `ㄋ`/`ㄫ` the glyph differs but the syllable is
    // still invalid TL — no working-word regression, since those
    // `<vowel><nasal><tone>` sequences map to no dict word either way. The
    // improvement is the `<vowel><nasal><vowel>` next-syllable case (龜毛).
    // (`dual_final_form` is the single glyph source for both the gate test
    // and the conversion below — see its doc comment.)
    let Some(coda) = dual_final_form(first, last) else {
        return char_str.to_string();
    };
    let pending = pending_open_syllable(raw_input);
    let pending_is_open = crate::is_valid_syllable(&crate::tps_to_tl(pending));
    let coda_valid = crate::is_valid_syllable(&crate::tps_to_tl(&format!("{pending}{coda}")));
    if pending_is_open && !coda_valid {
        return char_str.to_string();
    }
    coda.to_string()
}

/// The final/coda glyph for a dual-form initial — STOPS (`ㄅ→ㆴ`, `ㄉ→ㆵ`,
/// `ㄍ→ㆻ`, `ㄏ→ㆷ`) and NASALS (`ㄇ→ㆬ`, `ㄋ→ㄣ`, `ㄫ→ㄥ/ㆭ`) — or `None`
/// for any other char. `ㄫ` is context-dependent: after `ㄧ` it is `ㄥ`
/// (the `-ing` rhyme), otherwise `ㆭ`; `last` is therefore a parameter so
/// the phonotactic gate in [`adjust_initial_key`] tests validity against
/// the EXACT glyph that will be emitted — one glyph source for both the
/// gate test and the conversion, no gate/conversion drift.
fn dual_final_form(initial: char, last: char) -> Option<char> {
    match initial {
        'ㄅ' => Some('ㆴ'),
        'ㄉ' => Some('ㆵ'),
        'ㄍ' => Some('ㆻ'),
        'ㄏ' => Some('ㆷ'),
        'ㄇ' => Some('ㆬ'),
        'ㄋ' => Some('ㄣ'),
        'ㄫ' => Some(if last == 'ㄧ' { 'ㄥ' } else { 'ㆭ' }),
        _ => None,
    }
}

/// The trailing run of open (vowel-final) syllables currently being typed:
/// `raw_input` after the last syllable-boundary char (tone mark, stop /
/// nasal coda, nasalized-vowel final — all in [`SYLLABLE_BOUNDARY_CHARS`]
/// — or a literal space). Boundary chars terminate a syllable, so the
/// remainder is onset+vowel material with no internal boundary. The caller
/// checks whether it is exactly ONE valid open syllable before using it as
/// the coda-attachment target (a multi-syllable run like `ㄍㄠㄉㄚ` is not
/// one open syllable, so the gate falls through to the legacy convert).
fn pending_open_syllable(raw_input: &str) -> &str {
    let mut start = 0;
    for (idx, ch) in raw_input.char_indices() {
        if ch == ' ' || is_syllable_boundary(ch) {
            start = idx + ch.len_utf8();
        }
    }
    &raw_input[start..]
}

/// Auto-correct `ㆮ` → `ㆯ` when preceded by `ㄧ`. "iainn" is invalid;
/// only "iaunn" exists.
fn adjust_nasalized_vowel_key(char_str: &str, raw_input: &str) -> String {
    if char_str != "ㆮ" {
        return char_str.to_string();
    }
    let Some(last) = raw_input.chars().last() else {
        return char_str.to_string();
    };
    if last == 'ㄧ' {
        "ㆯ".to_string()
    } else {
        char_str.to_string()
    }
}

/// Auto-correct `ㆭ` → `ㄥ` when preceded by `ㄧ`: the `-ing` rhyme is
/// written `ㄧㄥ` in TPS (`tps::to_zhuyin` rule 5b, `taigi-converter/src/zhuyin.js`;
/// `taigi-phonetics-reference.md` §3.2.3), matching `dual_final_form`'s
/// `ㄧ` + `ㄫ` → `ㄥ`. Elsewhere `ㆭ` stays `ㆭ` (bare syllabic `ng`,
/// consonant + `ㆭ` such as `ㄍㆭ` `kng`, `ㄨㆭ` `ung`, `ㆨㆭ` `irng`).
fn adjust_ing_coda_key(char_str: &str, raw_input: &str) -> String {
    if char_str == "ㆭ" && raw_input.chars().last() == Some('ㄧ') {
        "ㄥ".to_string()
    } else {
        char_str.to_string()
    }
}

/// Convert the TPS digit-popup `9` to the tone-9 mark `ˆ` (U+02C6) when a
/// toneable syllable is pending. Tone-9 is the ONLY Taiwanese tone with no
/// dedicated TPS mark key — neither layout exposes `ˆ`, so its sole input
/// affordance is the digit-`9` popup (Android) / numeric pad (iOS). Without
/// this normalization the literal `9` dangles as a non-syllable char and the
/// tone-9 dictionary words (昨昏 `ㄗㄤˆ`, 才 `ㄘㄞˆ`, the Japanese loanword set) stay
/// unreachable.
///
/// Fires only when `raw_input` ends in a TPS syllable body that can carry a
/// non-entering tone — a Bopomofo nucleus / nasal-coda / nasalized-vowel
/// final. Kept as a literal `9` when:
///   - `raw_input` is empty (standalone digit → committed verbatim upstream),
///   - the last char is already a tone mark (no double-toning),
///   - the last char is an entering-tone stop coda `ㆴㆵㆻㆷ` (tone 4/8 only),
///   - the last char is a space / non-Bopomofo (literal-digit context).
///
/// Mirrors the non-entering tone marks (ˋˊˇ˫˪) the user types via dedicated
/// keys; tone-9 alone must be reconstructed from the digit. Runs first in
/// [`adjust`] so the produced `ˆ` feeds [`syllabic_nasal_replacement`]
/// identically to a directly-typed mark (Rule 2b parity).
fn adjust_tone_nine_digit(char_str: &str, raw_input: &str) -> String {
    if char_str != "9" {
        return char_str.to_string();
    }
    let Some(last) = raw_input.chars().last() else {
        return char_str.to_string();
    };
    // Entering-tone stop codas are part of a tone-4/8 syllable body and cannot
    // take tone-9. Every other Bopomofo body char (nucleus / nasal coda /
    // nasalized-vowel final) is a valid tone-9 attachment point.
    if crate::tps::is_tps_char(last) && !STOP_CODAS.contains(&last) {
        return "\u{02c6}".to_string();
    }
    char_str.to_string()
}

/// Store the tone-8 dot typed right after a stop coda `ㆴㆵㆻㆷ` as the
/// combining dot above (U+0307), so it sits over the coda as the canonical
/// form writes it (`ZHUYIN_TONES` `p8` / `t8` / `k8` / `h8`; taigi-converter
/// `tables.js`). Keyboards type the spacing dot U+02D9 (˙), which renders
/// beside the coda. Anywhere else the dot stays as typed — there is no coda
/// for a combining mark to sit on. Lookups fold both dots to U+0307
/// (`tps::normalize_tps_lookup_scalar`), so the stored form changes no key.
fn adjust_tone_eight_dot(char_str: &str, raw_input: &str) -> String {
    if char_str == "\u{02d9}"
        && raw_input
            .chars()
            .last()
            .is_some_and(|last| STOP_CODAS.contains(&last))
    {
        return "\u{0307}".to_string();
    }
    char_str.to_string()
}

/// Returns syllabic replacement for `lastRawChar`, or None.
fn syllabic_nasal_replacement(incoming: &str, last_raw_char: Option<char>) -> Option<String> {
    let last = last_raw_char?;
    let first = incoming.chars().next()?;
    if !crate::tps::is_tps_tone_mark(first) {
        return None;
    }
    match last {
        'ㄇ' => Some("ㆬ".to_string()),
        'ㄫ' => Some("ㆭ".to_string()),
        _ => None,
    }
}

/// Returns palatalized replacement for `lastRawChar`, or None.
fn palatalization_replacement(incoming: &str, last_raw_char: Option<char>) -> Option<String> {
    let last = last_raw_char?;
    let first = incoming.chars().next()?;
    if !matches!(fold_tps_glyph_alias(first), 'ㄧ' | 'ㆪ') {
        return None;
    }
    match last {
        'ㄗ' => Some("ㄐ".to_string()),
        'ㄘ' => Some("ㄑ".to_string()),
        'ㄙ' => Some("ㄒ".to_string()),
        'ㆡ' => Some("ㆢ".to_string()),
        _ => None,
    }
}

/// The adjusted `incoming` glyph against `raw_input` (the composition before
/// the caret), plus the glyph to put in place of its last character when a
/// rule asks for one: `(adjusted, replace_last?)`.
pub fn adjust(incoming: &str, raw_input: &str) -> (String, Option<String>) {
    adjust_with_auto_correct(incoming, raw_input, true)
}

/// [`adjust`] gated by `auto_correct`: when `false`, consonant and vowel
/// substitutions (Rules 1, 2, 2b, 3 and 3b) are skipped so the typed glyph enters
/// `raw_input` verbatim, while Rule 4 (the combining tone-8 dot over a stop
/// coda) and the tone-9 digit still normalize.
pub fn adjust_with_auto_correct(
    incoming: &str,
    raw_input: &str,
    auto_correct: bool,
) -> (String, Option<String>) {
    let mut adjusted = adjust_tone_nine_digit(incoming, raw_input);
    adjusted = adjust_tone_eight_dot(&adjusted, raw_input);
    if !auto_correct {
        return (adjusted, None);
    }
    adjusted = adjust_initial_key(&adjusted, raw_input);
    adjusted = adjust_nasalized_vowel_key(&adjusted, raw_input);
    adjusted = adjust_ing_coda_key(&adjusted, raw_input);

    let last_char = raw_input.chars().last();
    let replace_last = syllabic_nasal_replacement(&adjusted, last_char)
        .or_else(|| palatalization_replacement(&adjusted, last_char));

    (adjusted, replace_last)
}

#[cfg(test)]
mod tests {
    use super::{adjust_initial_key, adjust_tone_nine_digit};

    // INVARIANT_TPS_STOPCODA_PHONOTACTIC_GATE — a dual-form STOP (ㄅㄉㄍㄏ)
    // after a pure vowel converts to its entering-tone coda ONLY when the
    // resulting final is phonotactically valid (§3.2.4 / TL_FINALS). When
    // it is not, the stop stays an INITIAL so it starts the next syllable
    // (no-space first-tone continuous input: ㄍㄠ + ㄉ → keep ㄉ → 交代).

    #[test]
    fn stop_after_vowel_with_valid_coda_converts() {
        // a/i/o/u nuclei that DO take the stop coda (kat, kap, kak, op, ok,
        // it, ut) — unchanged from the legacy blanket rule.
        for (incoming, raw, expected) in [
            ("ㄉ", "ㄍㄚ", "ㆵ"),   // kat 結/甲
            ("ㄅ", "ㄍㄚ", "ㆴ"),   // kap
            ("ㄍ", "ㄍㄚ", "ㆻ"),   // kak
            ("ㄅ", "ㄛ", "ㆴ"),     // op 欲
            ("ㄍ", "ㄛ", "ㆻ"),     // ok 惡
            ("ㄉ", "ㄒㄧ", "ㆵ"),   // sit
            ("ㄉ", "ㄍㄨ", "ㆵ"),   // kut
            ("ㄉ", "ㄍㄨㄚ", "ㆵ"), // kuat (uat IS a final — MOE §4 #69 + TL_FINALS)
            ("ㄍ", "ㄍㄨㄚ", "ㆻ"), // kuak (uak IS a final — TL_FINALS + dict)
        ] {
            assert_eq!(
                adjust_initial_key(incoming, raw),
                expected,
                "{raw}+{incoming} has a valid coda → must convert",
            );
        }
    }

    #[test]
    fn stop_after_vowel_with_impossible_coda_keeps_initial() {
        // `au` takes NO stop coda (no aut/aup/auk); `o`+t (ot) and `io`+t
        // (iot) / `iau`+t (iaut) likewise do not exist. The stop must stay
        // an initial — this is the 交代 (ㄍㄠ|ㄉㄞ) fix.
        for (incoming, raw) in [
            ("ㄉ", "ㄍㄠ"),   // kaut ✗ → 交代
            ("ㄅ", "ㄍㄠ"),   // kaup ✗
            ("ㄍ", "ㄍㄠ"),   // kauk ✗
            ("ㄉ", "ㄛ"),     // ot ✗
            ("ㄉ", "ㄍㄧㄠ"), // kiaut ✗ (multi-char nucleus iau)
            ("ㄉ", "ㄠ"),     // aut ✗ (zero onset)
            ("ㄅ", "ㄧㄛ"),   // iop ✗
            ("ㄅ", "ㄍㄨㄚ"), // kuap ✗ — uap is NOT a final (absent from MOE §4,
                              // TL_FINALS, and the dict); contrast kuat/kuak above
        ] {
            assert_eq!(
                adjust_initial_key(incoming, raw),
                incoming,
                "{raw}+{incoming} has an impossible coda → must keep initial",
            );
        }
    }

    #[test]
    fn h_coda_after_au_still_converts() {
        // `au`+h = auh (搯) IS valid, so ㄏ still converts after ㄠ — the
        // gate is coda-specific, not "keep all consonants after au".
        assert_eq!(adjust_initial_key("ㄏ", "ㄍㄠ"), "ㆷ");
        assert_eq!(adjust_initial_key("ㄏ", "ㄍㄧㄠ"), "ㆷ"); // kiauh valid
    }

    #[test]
    fn multi_syllable_no_space_suffix_falls_through_to_convert() {
        // `ㄍㄠㄉㄚ` (no boundary) is NOT one open syllable, so the gate does
        // not fire — the trailing `ㄉㄚ`(ta) legitimately takes -t (tat), and
        // the legacy convert produces it. (No regression for the chained
        // valid-coda case; the rare chained impossible-coda case stays
        // default-convert, same as before, disambiguated via the space.)
        assert_eq!(adjust_initial_key("ㄉ", "ㄍㄠㄉㄚ"), "ㆵ");
    }

    #[test]
    fn nasals_with_valid_coda_convert() {
        // Nasals (ㄇㄋㄫ) now go through the SAME phonotactic gate as stops.
        // A valid nasal-coda final still converts (unchanged): am/an/ang,
        // ing (ㄧ+ㄫ→ㄥ), un. (knowledge §3.2.3 / TL_FINALS).
        assert_eq!(adjust_initial_key("ㄇ", "ㄚ"), "ㆬ"); // am
        assert_eq!(adjust_initial_key("ㄋ", "ㄚ"), "ㄣ"); // an
        assert_eq!(adjust_initial_key("ㄫ", "ㄚ"), "ㆭ"); // ang
        assert_eq!(adjust_initial_key("ㄫ", "ㄧ"), "ㄥ"); // ing (ㄫ→ㄥ after ㄧ)
        assert_eq!(adjust_initial_key("ㄋ", "ㄍㄨ"), "ㄣ"); // kun valid
        assert_eq!(adjust_initial_key("ㄋ", "ㄒㄧ"), "ㄣ"); // sin valid
    }

    // INVARIANT_TPS_NASALCODA_PHONOTACTIC_GATE (behavioral-invariants.md §32)
    #[test]
    fn nasal_after_vowel_with_impossible_coda_keeps_initial() {
        // The 龜毛 fix: a nasal whose coda would be a non-syllable stays an
        // INITIAL so it begins the next syllable. `um`/`aum`/`aun`/`aung`/
        // `uing` are NOT in TL_FINALS.
        assert_eq!(adjust_initial_key("ㄇ", "ㄍㄨ"), "ㄇ"); // kum ✗ → 龜毛 ku-môo
        assert_eq!(adjust_initial_key("ㄇ", "ㄍㄠ"), "ㄇ"); // kaum ✗
        assert_eq!(adjust_initial_key("ㄋ", "ㄍㄠ"), "ㄋ"); // kaun ✗
        assert_eq!(adjust_initial_key("ㄫ", "ㄍㄠ"), "ㄫ"); // kaung ✗ (ㆭ glyph, last≠ㄧ)
        assert_eq!(adjust_initial_key("ㄫ", "ㄍㄨㄧ"), "ㄫ"); // kuing ✗ (ㄥ glyph, last=ㄧ)
    }

    #[test]
    fn nasal_rule2b_interaction_is_benign() {
        // Gate keeps `ㄇ` after `ㄍㄨ` (kum invalid). If a tone mark then
        // arrives, Rule 2b (`adjust`) folds the kept `ㄇ` to ㆬ →
        // byte-identical to the pre-fix blanket fold (`ㄍㄨㆬ`); still the
        // same invalid syllable, no working-word regression.
        assert_eq!(adjust_initial_key("ㄇ", "ㄍㄨ"), "ㄇ"); // kept by gate
        let (adjusted, replace_last) = super::adjust("\u{02cb}", "ㄍㄨㄇ"); // tone 2 after kept ㄇ
        assert_eq!(adjusted, "\u{02cb}");
        assert_eq!(replace_last.as_deref(), Some("ㆬ")); // Rule 2b reconstructs the coda
    }

    // INVARIANT_TPS_TONE9_DIGIT_TO_MARK — the digit `9` is the only input
    // affordance for tone-9 (no `ˆ` key in either layout); convert it to the
    // `ˆ` mark when a toneable syllable body is pending so tone-9 dictionary
    // words (昨昏 ㄗㄤˆ, 才 ㄘㄞˆ) become reachable.

    #[test]
    fn tone_nine_digit_becomes_mark_after_syllable_body() {
        // Nucleus / nasal-coda / nasalized-vowel finals all carry tone-9.
        for raw in [
            "ㄗㄤ",   // tsang → 昨昏
            "ㄘㄞ",   // tshai → 才
            "ㄗㄨ",   // tsu → 喌
            "ㄒㄧㄢ", // sian (an nasal-coda final) → Japanese loanword せんせい
            "ㄍㄚ",   // bare onset+vowel
            "ㆦ",     // zero-onset vowel
        ] {
            assert_eq!(
                adjust_tone_nine_digit("9", raw),
                "\u{02c6}",
                "{raw}+9 should become the ˆ tone-9 mark",
            );
        }
    }

    #[test]
    fn tone_nine_digit_stays_literal_when_not_toneable() {
        // No pending syllable, already toned, entering-tone stop coda, space,
        // or non-Bopomofo context → keep the literal `9`.
        for raw in [
            "",             // standalone digit (committed verbatim upstream)
            "ㄗㄤ\u{02c6}", // already tone-9 — no double-toning
            "ㄍㄚ\u{02cb}", // already tone-2
            "ㄍㄚㆵ",       // kat — entering-tone stop coda (tone 4/8 only)
            "ㄗㄤ ",        // after a space boundary
            "abc",          // non-Bopomofo
        ] {
            assert_eq!(
                adjust_tone_nine_digit("9", raw),
                "9",
                "{raw:?}+9 should stay the literal digit",
            );
        }
    }

    #[test]
    fn tone_nine_only_digit_nine_converts() {
        // Scope = tone-9 only (USER 2026-06-14). Other digits pass through
        // unchanged even after a toneable body.
        for digit in ["1", "2", "3", "4", "5", "6", "7", "8", "0"] {
            assert_eq!(
                adjust_tone_nine_digit(digit, "ㄗㄤ"),
                digit,
                "digit {digit} must not be rewritten",
            );
        }
    }

    #[test]
    fn tone_nine_digit_through_adjust_entry() {
        // End-to-end through the collapsed entry point: produces the mark and
        // no retroactive last-char replacement for a plain nucleus body.
        let (adjusted, replace_last) = super::adjust("9", "ㄗㄤ");
        assert_eq!(adjusted, "\u{02c6}");
        assert_eq!(replace_last, None);
        // Standalone digit stays literal.
        assert_eq!(super::adjust("9", ""), ("9".to_string(), None));
    }

    #[test]
    fn tone_eight_dot_after_a_stop_coda_is_the_combining_dot() {
        // trace: ZHUYIN_TONES p8/t8/k8/h8 = coda + U+0307 (tps.rs); the
        // keyboards type U+02D9. ㄉㄧㄛㆷ˙ / ㄏㄚㆴ˙ / ㄅㄚㆵ˙ / ㄌㄚㆻ˙ (reporter's
        // examples, Discord 2026-10-26).
        for raw in ["ㄉㄧㄛㆷ", "ㄏㄚㆴ", "ㄅㄚㆵ", "ㄌㄚㆻ"] {
            assert_eq!(
                super::adjust("\u{02d9}", raw),
                ("\u{0307}".to_string(), None),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn tone_eight_dot_elsewhere_stays_the_spacing_dot() {
        // No coda under it: empty buffer, an open syllable, after a space,
        // an already combining dot typed directly passes through untouched.
        for raw in ["", "ㄍㄚ", "ㄍㄚㆵ ", "ㄒㄧㄣ"] {
            assert_eq!(
                super::adjust("\u{02d9}", raw),
                ("\u{02d9}".to_string(), None),
                "{raw:?}"
            );
        }
        assert_eq!(
            super::adjust("\u{0307}", "ㄍㄚ"),
            ("\u{0307}".to_string(), None)
        );
    }

    #[test]
    fn a_stored_tone_eight_dot_closes_its_syllable() {
        // trace: U+0307 is in SYLLABLE_BOUNDARY_CHARS, so a dual-form stop
        // after ㆵ̇ starts the next syllable (as after the spacing ˙) instead
        // of becoming a coda; tone 9 stays the literal digit
        // (`is_tps_char(U+0307)` is false).
        for dot in ["\u{0307}", "\u{02d9}"] {
            let raw = format!("ㄍㄚㆵ{dot}");
            assert_eq!(adjust_initial_key("ㄅ", &raw), "ㄅ", "{raw:?}");
            assert_eq!(adjust_tone_nine_digit("9", &raw), "9", "{raw:?}");
        }
    }

    #[test]
    fn tone_nine_digit_folds_kept_nasal_via_rule_2b() {
        // Rule 2b parity: a `9` that becomes `ˆ` after a gate-kept ㄇ folds it
        // to ㆬ exactly like a directly-typed tone mark (mirrors
        // `nasal_rule2b_interaction_is_benign`).
        assert_eq!(adjust_initial_key("ㄇ", "ㄍㄨ"), "ㄇ"); // kum invalid → kept
        let (adjusted, replace_last) = super::adjust("9", "ㄍㄨㄇ");
        assert_eq!(adjusted, "\u{02c6}");
        assert_eq!(replace_last.as_deref(), Some("ㆬ"));
    }

    #[test]
    fn innn_glyph_acts_as_inn() {
        // ㆳ is ㆪ encoded twice: it palatalizes a preceding ㄙ (typed as is)
        // and closes its syllable, so a following stop stays an initial.
        assert_eq!(
            super::adjust("ㆳ", "ㄙ"),
            ("ㆳ".to_string(), Some("ㄒ".to_string()))
        );
        assert_eq!(adjust_initial_key("ㄉ", "ㄊㆪ"), "ㄉ");
        assert_eq!(adjust_initial_key("ㄉ", "ㄊㆳ"), "ㄉ");
    }

    #[test]
    fn boundary_and_empty_buffer_keep_initial_as_before() {
        // Syllable-start positions (empty buffer, after a tone mark, after
        // an existing coda, after a space) keep the initial form unchanged —
        // the gate is downstream of these early returns.
        assert_eq!(adjust_initial_key("ㄉ", ""), "ㄉ");
        assert_eq!(adjust_initial_key("ㄉ", "ㄍㄚ\u{02cb}"), "ㄉ"); // after tone-2
        assert_eq!(adjust_initial_key("ㄉ", "ㄍㄚㆵ"), "ㄉ"); // after stop coda
        assert_eq!(adjust_initial_key("ㄉ", "ㄍㄠ "), "ㄉ"); // after space
    }

    #[test]
    fn ng_after_i_converts_to_ing_and_keeps_ng_elsewhere() {
        assert_eq!(super::adjust("ㆭ", "ㄧ"), ("ㄥ".to_string(), None));
        assert_eq!(super::adjust("ㆭ", "ㄍㄧ"), ("ㄥ".to_string(), None));
        for raw in ["", "ㄍ", "ㄨ", "ㄙㆨ", "ㄚ", "ㆦ", "ㄠ"] {
            assert_eq!(
                super::adjust("ㆭ", raw),
                ("ㆭ".to_string(), None),
                "{raw:?}+ㆭ must stay ㆭ",
            );
        }
    }

    #[test]
    fn auto_correct_off_skips_glyph_substitutions_and_keeps_tone_eight_dot() {
        // Rules 1, 2, 2b, 3 and 3b stay off when `auto_correct` is false.
        for (incoming, raw) in [
            ("ㄧ", "ㄗ"),   // Rule 1 palatalization
            ("ㆪ", "ㄙ"),   // Rule 1 palatalization before nasalized i
            ("ㄉ", "ㄍㄚ"), // Rule 2 stop coda
            ("ㄇ", "ㄚ"),   // Rule 2 nasal coda
            ("ㄫ", "ㄧ"),   // Rule 2 -ing coda
            ("˫", "ㄇ"),    // Rule 2b syllabic nasal + tone
            ("ˊ", "ㄫ"),    // Rule 2b syllabic ng + tone
            ("ㆮ", "ㄧ"),   // Rule 3 ㆮ → ㆯ
            ("ㆭ", "ㄧ"),   // Rule 3b ㆭ → ㄥ after ㄧ
            ("ㆭ", "ㄍㄧ"), // Rule 3b ㆭ → ㄥ after ㄍㄧ
        ] {
            assert_eq!(
                super::adjust_with_auto_correct(incoming, raw, false),
                (incoming.to_string(), None),
                "{raw:?}+{incoming:?} must stay untouched with auto-correct off",
            );
        }
        // Rule 4 (combining tone-8 dot over a stop coda) stays active.
        for raw in ["ㄉㄧㄛㆷ", "ㄏㄚㆴ", "ㄅㄚㆵ", "ㄌㄚㆻ"] {
            assert_eq!(
                super::adjust_with_auto_correct("\u{02d9}", raw, false),
                ("\u{0307}".to_string(), None),
                "{raw:?} tone-8 dot must still combine",
            );
        }
        assert_eq!(
            super::adjust_with_auto_correct("\u{02d9}", "ㄍㄚ", false),
            ("\u{02d9}".to_string(), None),
        );
    }
}
