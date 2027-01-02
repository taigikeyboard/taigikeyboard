//! TPS keystroke auto-correct — the rules the composing `TpsKey` op runs on
//! every TPS key (every platform sends `TpsKey`; no platform runs these
//! itself). The caller gates by TPS input mode; `adjust` does not.
//!
//! Character classes (`A`, `A2`, `A3`, `B`, `B1`, `C`) and the 16 rules follow
//! `docs/phonetics/tps-auto-correct-rules.md`. All 16 rule predicates are
//! mutually disjoint on `(last_char, incoming)` and each rule can be toggled
//! independently via [`TpsAutoCorrectConfig`].

use crate::tps::fold_tps_glyph_alias;

/// Entering-tone stop codas (`ㆴ ㆵ ㆻ ㆷ`), used by Rule 6 (`ㆴㆵㆻㆷ + ˙ → ◌̇`)
/// and to keep tone-9 digit normalization off stop codas.
const STOP_CODAS: [char; 4] = ['ㆴ', 'ㆵ', 'ㆻ', 'ㆷ'];

/// Per-rule enable flags for the 16 TPS keystroke auto-correct rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TpsAutoCorrectConfig {
    /// Rule 1: palatalize `A2` (`ㄗ ㄘ ㄙ ㆡ`) to `A3` (`ㄐ ㄑ ㄒ ㆢ`) before `ㄧ`/`ㆪ`/`ㆳ`.
    pub palatalization: bool,
    /// Rule 2-1: `B1 + ㄅ → B1 + ㆴ`.
    pub stop_p: bool,
    /// Rule 2-2: `B1 + ㄉ → B1 + ㆵ`.
    pub stop_t: bool,
    /// Rule 2-3: `B1 + ㄍ → B1 + ㆻ`.
    pub stop_k: bool,
    /// Rule 2-4: `B + ㄏ → B + ㆷ`.
    pub stop_h: bool,
    /// Rule 3-1: `B1 + ㄇ → B1 + ㆬ`.
    pub nasal_m: bool,
    /// Rule 3-2: `B1 + ㄋ → B1 + ㄣ`.
    pub nasal_n: bool,
    /// Rule 3-3: `B1 + ㄫ → B1 + ㄥ`.
    pub nasal_ng: bool,
    /// Rule 3-4: `B1 + ㆭ → B1 + ㄥ`.
    pub nasal_syllabic_ng: bool,
    /// Rule 4-1: `A + ㄇ → A + ㆬ`.
    pub syllabic_m_after_initial: bool,
    /// Rule 4-2: `A + ㄋ → A + ㄣ`.
    pub syllabic_n_after_initial: bool,
    /// Rule 4-3: `A + ㄫ → A + ㆭ`.
    pub syllabic_ng_after_initial: bool,
    /// Rule 4-4: `ㄇ + C → ㆬ + C`.
    pub syllabic_m_before_tone: bool,
    /// Rule 4-5: `ㄫ + C → ㆭ + C`.
    pub syllabic_ng_before_tone: bool,
    /// Rule 5: `ㄧ + ㆮ → ㄧ + ㆯ`.
    pub nasalized_diphthong: bool,
    /// Rule 6: `ㆴㆵㆻㆷ + ˙ → ㆴ̇ㆵ̇ㆻ̇ㆷ̇` (`U+02D9 → U+0307`).
    pub tone_eight_dot: bool,
}

impl TpsAutoCorrectConfig {
    /// All 16 rules enabled (shipped default).
    pub const ALL_ENABLED: Self = Self {
        palatalization: true,
        stop_p: true,
        stop_t: true,
        stop_k: true,
        stop_h: true,
        nasal_m: true,
        nasal_n: true,
        nasal_ng: true,
        nasal_syllabic_ng: true,
        syllabic_m_after_initial: true,
        syllabic_n_after_initial: true,
        syllabic_ng_after_initial: true,
        syllabic_m_before_tone: true,
        syllabic_ng_before_tone: true,
        nasalized_diphthong: true,
        tone_eight_dot: true,
    };

    /// All 16 rules disabled (master switch OFF).
    pub const ALL_DISABLED: Self = Self {
        palatalization: false,
        stop_p: false,
        stop_t: false,
        stop_k: false,
        stop_h: false,
        nasal_m: false,
        nasal_n: false,
        nasal_ng: false,
        nasal_syllabic_ng: false,
        syllabic_m_after_initial: false,
        syllabic_n_after_initial: false,
        syllabic_ng_after_initial: false,
        syllabic_m_before_tone: false,
        syllabic_ng_before_tone: false,
        nasalized_diphthong: false,
        tone_eight_dot: false,
    };
}

impl Default for TpsAutoCorrectConfig {
    fn default() -> Self {
        Self::ALL_ENABLED
    }
}

/// Class `A`: all 21 TPS initials (`ㄅㄆㄇㆠㄉㄊㄋㄌㄍㄎㄫㆣㄐㄑㄒㆢㄗㄘㄙㆡㄏ`).
const fn is_initial(ch: char) -> bool {
    matches!(
        ch,
        'ㄅ' | 'ㄆ'
            | 'ㄇ'
            | 'ㆠ'
            | 'ㄉ'
            | 'ㄊ'
            | 'ㄋ'
            | 'ㄌ'
            | 'ㄍ'
            | 'ㄎ'
            | 'ㄫ'
            | 'ㆣ'
            | 'ㄐ'
            | 'ㄑ'
            | 'ㄒ'
            | 'ㆢ'
            | 'ㄗ'
            | 'ㄘ'
            | 'ㄙ'
            | 'ㆡ'
            | 'ㄏ'
    )
}

/// Class `B1`: oral vowels (`ㄧㄨㆨㄚㄛㄜㄝㄞㆤㄠㆦ`).
const fn is_oral_vowel(ch: char) -> bool {
    matches!(
        ch,
        'ㄧ' | 'ㄨ' | 'ㆨ' | 'ㄚ' | 'ㄛ' | 'ㄜ' | 'ㄝ' | 'ㄞ' | 'ㆤ' | 'ㄠ' | 'ㆦ'
    )
}

/// Class `B`: non-entering-tone finals (`B1 ∪ B2 ∪ B3 ∪ B4 ∪ B5`), with the
/// duplicate `ㆳ` glyph alias folded onto `ㆪ`.
fn is_non_entering_final(ch: char) -> bool {
    let ch = fold_tps_glyph_alias(ch);
    is_oral_vowel(ch)
        || matches!(
            ch,
            // B2: nasalized vowels
            'ㆪ' | 'ㆫ' | 'ㆩ' | 'ㆥ' | 'ㆧ' | 'ㆮ' | 'ㆯ'
            // B3: nasal codas (ㆬ ㄣ ㄥ)
            | 'ㆬ' | 'ㄣ' | 'ㄥ'
            // B4: precomposed nasal finals (ㆰ ㄢ ㄤ ㆱ ㆲ)
            | 'ㆰ' | 'ㄢ' | 'ㄤ' | 'ㆱ' | 'ㆲ'
            // B5: syllabic nasals (ㆬ already above; ㆭ)
            | 'ㆭ'
        )
}

/// Class `C`: tone marks for non-entering syllables (`ˋ ˪ ˊ ˇ ˫` plus tone 9 `ˆ`).
const fn is_syllabic_tone_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{02cb}' | '\u{02ea}' | '\u{02ca}' | '\u{02c7}' | '\u{02eb}' | '\u{02c6}'
    )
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
/// Runs first in [`adjust_with_rules`] so the produced `ˆ` feeds Rules 4-4 and
/// 4-5 identically to a directly-typed mark.
fn adjust_tone_nine_digit(char_str: &str, raw_input: &str) -> String {
    if char_str != "9" {
        return char_str.to_string();
    }
    let Some(last) = raw_input.chars().last() else {
        return char_str.to_string();
    };
    if crate::tps::is_tps_char(last) && !STOP_CODAS.contains(&last) {
        return "\u{02c6}".to_string();
    }
    char_str.to_string()
}

/// Rewrite incoming glyph according to Rules 2, 3, 4-1..4-3, 5, and 6.
fn adjust_incoming_glyph(incoming: &str, last: char, rules: &TpsAutoCorrectConfig) -> String {
    // Rule 6: `ㆴㆵㆻㆷ + ˙ → ㆴ̇ㆵ̇ㆻ̇ㆷ̇` (U+02D9 → U+0307).
    if rules.tone_eight_dot && STOP_CODAS.contains(&last) && incoming == "\u{02d9}" {
        return "\u{0307}".to_string();
    }

    // Rule 2: entering-tone stop codas.
    if is_oral_vowel(last) {
        match incoming {
            "ㄅ" if rules.stop_p => return "ㆴ".to_string(),
            "ㄉ" if rules.stop_t => return "ㆵ".to_string(),
            "ㄍ" if rules.stop_k => return "ㆻ".to_string(),
            "ㄇ" if rules.nasal_m => return "ㆬ".to_string(),
            "ㄋ" if rules.nasal_n => return "ㄣ".to_string(),
            "ㄫ" if rules.nasal_ng => return "ㄥ".to_string(),
            "ㆭ" if rules.nasal_syllabic_ng => return "ㄥ".to_string(),
            _ => {}
        }
    }

    // Rule 2-4: `B + ㄏ → B + ㆷ`.
    if rules.stop_h && is_non_entering_final(last) && incoming == "ㄏ" {
        return "ㆷ".to_string();
    }

    // Rules 4-1, 4-2, 4-3: `A + ㄇ/ㄋ/ㄫ → A + ㆬ/ㄣ/ㆭ`.
    if is_initial(last) {
        match incoming {
            "ㄇ" if rules.syllabic_m_after_initial => return "ㆬ".to_string(),
            "ㄋ" if rules.syllabic_n_after_initial => return "ㄣ".to_string(),
            "ㄫ" if rules.syllabic_ng_after_initial => return "ㆭ".to_string(),
            _ => {}
        }
    }

    // Rule 5: `ㄧ + ㆮ → ㄧ + ㆯ`.
    if rules.nasalized_diphthong && last == 'ㄧ' && incoming == "ㆮ" {
        return "ㆯ".to_string();
    }

    incoming.to_string()
}

/// Rule 1 (`A2 + ㄧ/ㆪ/ㆳ → A3 + ㄧ/ㆪ/ㆳ`) and Rules 4-4 / 4-5 (`ㄇ/ㄫ + C → ㆬ/ㆭ + C`).
fn replacement_for_last(
    incoming: &str,
    last: char,
    rules: &TpsAutoCorrectConfig,
) -> Option<String> {
    let first = incoming.chars().next()?;
    if rules.palatalization && matches!(fold_tps_glyph_alias(first), 'ㄧ' | 'ㆪ') {
        return match last {
            'ㄗ' => Some("ㄐ".to_string()),
            'ㄘ' => Some("ㄑ".to_string()),
            'ㄙ' => Some("ㄒ".to_string()),
            'ㆡ' => Some("ㆢ".to_string()),
            _ => None,
        };
    }
    if is_syllabic_tone_mark(first) {
        return match last {
            'ㄇ' if rules.syllabic_m_before_tone => Some("ㆬ".to_string()),
            'ㄫ' if rules.syllabic_ng_before_tone => Some("ㆭ".to_string()),
            _ => None,
        };
    }
    None
}

/// The adjusted `incoming` glyph against `raw_input` (the composition before
/// the caret) with all 16 rules enabled, plus the glyph to put in place of its
/// last character when a rule asks for one: `(adjusted, replace_last?)`.
pub fn adjust(incoming: &str, raw_input: &str) -> (String, Option<String>) {
    adjust_with_rules(incoming, raw_input, TpsAutoCorrectConfig::ALL_ENABLED)
}

/// [`adjust`] gated by a single boolean `auto_correct`: when `false`, all 16
/// rules are skipped while tone-9 digit normalization stays active.
pub fn adjust_with_auto_correct(
    incoming: &str,
    raw_input: &str,
    auto_correct: bool,
) -> (String, Option<String>) {
    let rules = if auto_correct {
        TpsAutoCorrectConfig::ALL_ENABLED
    } else {
        TpsAutoCorrectConfig::ALL_DISABLED
    };
    adjust_with_rules(incoming, raw_input, rules)
}

/// [`adjust`] with independent per-rule control via `rules`. Tone-9 digit
/// normalization (`9 → ˆ` after a non-stop Bopomofo char) always runs first.
pub fn adjust_with_rules(
    incoming: &str,
    raw_input: &str,
    rules: TpsAutoCorrectConfig,
) -> (String, Option<String>) {
    let adjusted = adjust_tone_nine_digit(incoming, raw_input);
    let Some(last) = raw_input.chars().last() else {
        return (adjusted, None);
    };
    let final_incoming = adjust_incoming_glyph(&adjusted, last, &rules);
    let replace_last = replacement_for_last(&final_incoming, last, &rules);
    (final_incoming, replace_last)
}

/// Converts a single TPS glyph or tone mark using the desktop manual
/// conversion table (`None` for unmapped characters), with the default
/// `ㄧ ↔ ㆪ` cycle (`include_inn_variant = false`).
pub fn manual_convert(ch: char) -> Option<char> {
    manual_convert_with_inn_variant(ch, false)
}

/// Converts a single TPS glyph or tone mark using the desktop manual
/// conversion table (`None` for unmapped characters).
///
/// The replacement is literal (caller does not re-run keystroke auto-correct),
/// keeping cycles such as `ㄣ ↔ ㆬ` and stop-coda reversions (`ㆴ → ㄅ`)
/// intact. When `include_inn_variant` is `false` (default), `ㄧ ↔ ㆪ` and
/// `ㆳ` (the duplicate encoding of `ㆪ`, [`crate::fold_tps_glyph_alias`])
/// converts to `ㄧ` without being written; when `true`, `ㄧ → ㆪ → ㆳ → ㄧ`.
/// Per-rule bitmask for swapped-bopomofo-keys manual conversion.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TpsManualConvertSwapRules {
    /// `z` (`ㆷ` → `ㆠ`): `ㄅ→ㆠ→ㆴ→ㄅ` becomes `ㄅ↔ㆴ` (`ㆠ` unmapped).
    pub swap_b: bool,
    /// `g` (`ㆵ` → `ㆣ`): `ㄍ→ㆣ→ㆻ→ㄍ` becomes `ㄍ↔ㆻ` (`ㆣ` unmapped).
    pub swap_g: bool,
    /// `b` (`ㆻ` → `ㆡ`): removes `ㄗ↔ㆡ`.
    pub swap_dz: bool,
    /// `t` (`ㆴ` → `ㆢ`): removes `ㄐ↔ㆢ`.
    pub swap_j: bool,
    /// `p` (`ㄣㆬ` → `ㆰ`): adds `ㄇ↔ㆬ`, `ㄋ↔ㄣ`; removes `ㄢ↔ㆰ`, `ㄣ↔ㆬ`.
    pub swap_am: bool,
    /// `'` (`、` → `ㆱ`): removes `ㆲ↔ㆱ`.
    pub swap_om: bool,
    /// `ㄎㄫ→ㄎ` / `ㆭㄥ→ㄫㆭㄥ`: removes `ㄎ↔ㄫ`, `ㆭ↔ㄥ`; adds `ㄫ→ㆭ→ㄥ→ㄫ`.
    pub swap_ng: bool,
}

impl TpsManualConvertSwapRules {
    /// All standalone-key swap rules disabled (default TPS manual conversion table).
    pub const NONE: Self = Self {
        swap_b: false,
        swap_g: false,
        swap_dz: false,
        swap_j: false,
        swap_am: false,
        swap_om: false,
        swap_ng: false,
    };

    /// All seven standalone-key swap rules enabled.
    pub const ALL: Self = Self {
        swap_b: true,
        swap_g: true,
        swap_dz: true,
        swap_j: true,
        swap_am: true,
        swap_om: true,
        swap_ng: true,
    };

    /// Decodes a `TpsManualConvert.swap_rules_mask` bitmask into rule flags.
    pub const fn from_mask(mask: u32) -> Self {
        Self {
            swap_b: (mask & (1 << 0)) != 0,
            swap_g: (mask & (1 << 1)) != 0,
            swap_dz: (mask & (1 << 2)) != 0,
            swap_j: (mask & (1 << 3)) != 0,
            swap_am: (mask & (1 << 4)) != 0,
            swap_om: (mask & (1 << 5)) != 0,
            swap_ng: (mask & (1 << 6)) != 0,
        }
    }

    /// Encodes the rule flags into a `TpsManualConvert.swap_rules_mask` bitmask.
    pub const fn to_mask(self) -> u32 {
        (if self.swap_b { 1 << 0 } else { 0 })
            | (if self.swap_g { 1 << 1 } else { 0 })
            | (if self.swap_dz { 1 << 2 } else { 0 })
            | (if self.swap_j { 1 << 3 } else { 0 })
            | (if self.swap_am { 1 << 4 } else { 0 })
            | (if self.swap_om { 1 << 5 } else { 0 })
            | (if self.swap_ng { 1 << 6 } else { 0 })
    }
}

/// Converts a single TPS glyph or tone mark using the default desktop manual
/// conversion table (`None` for unmapped characters), with optional `ㄧ → ㆪ →
/// ㆳ → ㄧ` cycling (`include_inn_variant`).
pub fn manual_convert_with_inn_variant(ch: char, include_inn_variant: bool) -> Option<char> {
    manual_convert_with_rules(ch, include_inn_variant, TpsManualConvertSwapRules::NONE)
}

/// Converts a single TPS glyph or tone mark using the desktop manual
/// conversion table (`None` for unmapped characters), with optional `ㄧ → ㆪ →
/// ㆳ → ㄧ` cycling (`include_inn_variant`) and per-rule swapped-bopomofo-keys
/// adjustments (`rules`).
pub fn manual_convert_with_rules(
    ch: char,
    include_inn_variant: bool,
    rules: TpsManualConvertSwapRules,
) -> Option<char> {
    Some(match ch {
        'ㄅ' if rules.swap_b => 'ㆴ',
        'ㄅ' => 'ㆠ',
        'ㆠ' if rules.swap_b => return None,
        'ㆠ' => 'ㆴ',
        'ㄉ' => 'ㆵ',
        'ㄍ' if rules.swap_g => 'ㆻ',
        'ㄍ' => 'ㆣ',
        'ㆣ' if rules.swap_g => return None,
        'ㆣ' => 'ㆻ',
        'ㄏ' => 'ㆷ',
        'ㄎ' if rules.swap_ng => return None,
        'ㄎ' => 'ㄫ',
        'ㄫ' if rules.swap_ng => 'ㆭ',
        'ㄫ' => 'ㄎ',
        'ㄇ' if rules.swap_am => 'ㆬ',
        'ㄋ' if rules.swap_am => 'ㄣ',
        'ㄐ' | 'ㆢ' if rules.swap_j => return None,
        'ㄐ' => 'ㆢ',
        'ㆢ' => 'ㄐ',
        'ㄗ' | 'ㆡ' if rules.swap_dz => return None,
        'ㄗ' => 'ㆡ',
        'ㆡ' => 'ㄗ',
        '\u{3127}' => '\u{31aa}',                        // ㄧ → ㆪ
        '\u{31aa}' if include_inn_variant => '\u{31b3}', // ㆪ → ㆳ
        '\u{31aa}' => '\u{3127}',                        // ㆪ → ㄧ
        '\u{31b3}' => '\u{3127}',                        // ㆳ → ㄧ
        'ㄨ' => 'ㆫ',
        'ㆫ' => 'ㄨ',
        'ㄚ' => 'ㆩ',
        'ㆩ' => 'ㄚ',
        'ㄞ' => 'ㆮ',
        'ㆮ' => 'ㄞ',
        'ㆤ' => 'ㆥ',
        'ㆥ' => 'ㆤ',
        'ㄠ' => 'ㆯ',
        'ㆯ' => 'ㄠ',
        'ㆦ' => 'ㆧ',
        'ㆧ' => 'ㆦ',
        'ㄢ' | 'ㆰ' if rules.swap_am => return None,
        'ㄢ' => 'ㆰ',
        'ㆰ' => 'ㄢ',
        'ㄣ' if rules.swap_am => 'ㄋ',
        'ㄣ' => 'ㆬ',
        'ㆬ' if rules.swap_am => 'ㄇ',
        'ㆬ' => 'ㄣ',
        'ㆭ' => 'ㄥ',
        'ㄥ' if rules.swap_ng => 'ㄫ',
        'ㄥ' => 'ㆭ',
        'ㆲ' | 'ㆱ' if rules.swap_om => return None,
        'ㆲ' => 'ㆱ',
        'ㆱ' => 'ㆲ',
        '\u{02ea}' => '\u{02c7}', // ˪ → ˇ
        '\u{02c7}' => '\u{02ea}', // ˇ → ˪
        '\u{02ca}' => '\u{02c6}', // ˊ → ˆ
        '\u{02c6}' => '\u{02ca}', // ˆ → ˊ
        'ㆴ' => 'ㄅ',
        'ㆵ' => 'ㄉ',
        'ㆻ' => 'ㄍ',
        'ㆷ' => 'ㄏ',
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        adjust, adjust_tone_nine_digit, adjust_with_auto_correct, adjust_with_rules,
        TpsAutoCorrectConfig,
    };

    const ORAL_VOWELS: [char; 11] = [
        'ㄧ', 'ㄨ', 'ㆨ', 'ㄚ', 'ㄛ', 'ㄜ', 'ㄝ', 'ㄞ', 'ㆤ', 'ㄠ', 'ㆦ',
    ];
    const ALL_INITIALS: [char; 21] = [
        'ㄅ', 'ㄆ', 'ㄇ', 'ㆠ', 'ㄉ', 'ㄊ', 'ㄋ', 'ㄌ', 'ㄍ', 'ㄎ', 'ㄫ', 'ㆣ', 'ㄐ', 'ㄑ', 'ㄒ',
        'ㆢ', 'ㄗ', 'ㄘ', 'ㄙ', 'ㆡ', 'ㄏ',
    ];
    const NON_ENTERING_FINALS: [char; 28] = [
        'ㄧ', 'ㄨ', 'ㆨ', 'ㄚ', 'ㄛ', 'ㄜ', 'ㄝ', 'ㄞ', 'ㆤ', 'ㄠ', 'ㆦ', 'ㆪ', 'ㆳ', 'ㆫ', 'ㆩ',
        'ㆥ', 'ㆧ', 'ㆮ', 'ㆯ', 'ㆬ', 'ㄣ', 'ㄥ', 'ㆰ', 'ㄢ', 'ㄤ', 'ㆱ', 'ㆲ', 'ㆭ',
    ];
    const SYLLABIC_TONE_MARKS: [char; 6] = ['ˋ', '˪', 'ˊ', 'ˇ', '˫', 'ˆ'];

    #[test]
    fn rule_1_palatalization_every_a2_before_i_inn_innn() {
        for (a2, a3) in [('ㄗ', 'ㄐ'), ('ㄘ', 'ㄑ'), ('ㄙ', 'ㄒ'), ('ㆡ', 'ㆢ')] {
            for vowel in ["ㄧ", "ㆪ", "ㆳ"] {
                let raw = a2.to_string();
                assert_eq!(
                    adjust(vowel, &raw),
                    (vowel.to_string(), Some(a3.to_string())),
                    "{a2}+{vowel}"
                );
                let mut disabled = TpsAutoCorrectConfig::ALL_ENABLED;
                disabled.palatalization = false;
                assert_eq!(
                    adjust_with_rules(vowel, &raw, disabled),
                    (vowel.to_string(), None),
                    "disabled {a2}+{vowel}"
                );
            }
        }
        assert_eq!(adjust("ㄚ", "ㄙ"), ("ㄚ".to_string(), None));
        assert_eq!(adjust("ㄧ", "ㄒ"), ("ㄧ".to_string(), None));
        assert_eq!(adjust("ㄧ", "ㄍ"), ("ㄧ".to_string(), None));
    }

    #[test]
    fn rule_2_entering_stops_fire_for_every_b1_and_2_4_for_every_b() {
        for b1 in ORAL_VOWELS {
            let raw = b1.to_string();
            for (incoming, coda, toggle) in [
                ("ㄅ", "ㆴ", "stop_p"),
                ("ㄉ", "ㆵ", "stop_t"),
                ("ㄍ", "ㆻ", "stop_k"),
            ] {
                assert_eq!(
                    adjust(incoming, &raw),
                    (coda.to_string(), None),
                    "{b1}+{incoming}"
                );
                let mut disabled = TpsAutoCorrectConfig::ALL_ENABLED;
                match toggle {
                    "stop_p" => disabled.stop_p = false,
                    "stop_t" => disabled.stop_t = false,
                    "stop_k" => disabled.stop_k = false,
                    _ => unreachable!(),
                }
                assert_eq!(
                    adjust_with_rules(incoming, &raw, disabled),
                    (incoming.to_string(), None),
                    "disabled {b1}+{incoming}"
                );
            }
        }

        // B1 stops do NOT fire after B2/B3/B4/B5 or initials A.
        for non_b1 in ['ㆪ', 'ㆩ', 'ㆬ', 'ㄣ', 'ㄥ', 'ㄢ', 'ㆭ', 'ㄍ'] {
            let raw = non_b1.to_string();
            for incoming in ["ㄅ", "ㄉ", "ㄍ"] {
                assert_eq!(
                    adjust(incoming, &raw),
                    (incoming.to_string(), None),
                    "{non_b1}+{incoming} must stay initial"
                );
            }
        }

        // Rule 2-4: B + ㄏ -> B + ㆷ for every B (including B2/B3/B4/B5 and ㆳ).
        for b in NON_ENTERING_FINALS {
            let raw = b.to_string();
            assert_eq!(adjust("ㄏ", &raw), ("ㆷ".to_string(), None), "{b}+ㄏ");
            let mut disabled = TpsAutoCorrectConfig::ALL_ENABLED;
            disabled.stop_h = false;
            assert_eq!(
                adjust_with_rules("ㄏ", &raw, disabled),
                ("ㄏ".to_string(), None),
                "disabled {b}+ㄏ"
            );
        }
        assert_eq!(adjust("ㄏ", "ㄍ"), ("ㄏ".to_string(), None));
    }

    #[test]
    fn rule_3_nasal_codas_fire_for_every_b1() {
        for b1 in ORAL_VOWELS {
            let raw = b1.to_string();
            for (incoming, coda, kind) in [
                ("ㄇ", "ㆬ", "m"),
                ("ㄋ", "ㄣ", "n"),
                ("ㄫ", "ㄥ", "ng"),
                ("ㆭ", "ㄥ", "sng"),
            ] {
                assert_eq!(
                    adjust(incoming, &raw),
                    (coda.to_string(), None),
                    "{b1}+{incoming}"
                );
                let mut disabled = TpsAutoCorrectConfig::ALL_ENABLED;
                match kind {
                    "m" => disabled.nasal_m = false,
                    "n" => disabled.nasal_n = false,
                    "ng" => disabled.nasal_ng = false,
                    "sng" => disabled.nasal_syllabic_ng = false,
                    _ => unreachable!(),
                }
                assert_eq!(
                    adjust_with_rules(incoming, &raw, disabled),
                    (incoming.to_string(), None),
                    "disabled {b1}+{incoming}"
                );
            }
        }
        // `ㆭ` after non-B1 (empty, initial, nasalized vowel, etc.) stays `ㆭ`.
        for raw in ["", "ㄍ", "ㆩ", "ㄢ", "ㄍㄚㆵ", "ㄍㄚ "] {
            assert_eq!(adjust("ㆭ", raw), ("ㆭ".to_string(), None), "{raw:?}+ㆭ");
        }
    }

    #[test]
    fn rule_4_syllabic_nasals_after_initial_and_before_tone() {
        for a in ALL_INITIALS {
            let raw = a.to_string();
            for (incoming, syllabic, kind) in
                [("ㄇ", "ㆬ", "m"), ("ㄋ", "ㄣ", "n"), ("ㄫ", "ㆭ", "ng")]
            {
                assert_eq!(
                    adjust(incoming, &raw),
                    (syllabic.to_string(), None),
                    "{a}+{incoming}"
                );
                let mut disabled = TpsAutoCorrectConfig::ALL_ENABLED;
                match kind {
                    "m" => disabled.syllabic_m_after_initial = false,
                    "n" => disabled.syllabic_n_after_initial = false,
                    "ng" => disabled.syllabic_ng_after_initial = false,
                    _ => unreachable!(),
                }
                assert_eq!(
                    adjust_with_rules(incoming, &raw, disabled),
                    (incoming.to_string(), None),
                    "disabled {a}+{incoming}"
                );
            }
        }

        // 4-4 and 4-5: ㄇ/ㄫ + C -> ㆬ/ㆭ + C.
        for tone in SYLLABIC_TONE_MARKS {
            let incoming = tone.to_string();
            assert_eq!(
                adjust(&incoming, "ㄇ"),
                (incoming.clone(), Some("ㆬ".to_string()))
            );
            assert_eq!(
                adjust(&incoming, "ㄫ"),
                (incoming.clone(), Some("ㆭ".to_string()))
            );

            let mut no_m = TpsAutoCorrectConfig::ALL_ENABLED;
            no_m.syllabic_m_before_tone = false;
            assert_eq!(
                adjust_with_rules(&incoming, "ㄇ", no_m),
                (incoming.clone(), None)
            );

            let mut no_ng = TpsAutoCorrectConfig::ALL_ENABLED;
            no_ng.syllabic_ng_before_tone = false;
            assert_eq!(
                adjust_with_rules(&incoming, "ㄫ", no_ng),
                (incoming.clone(), None)
            );
        }

        // Tone-9 digit `9` triggers 4-4 / 4-5 after becoming `ˆ`.
        assert_eq!(adjust("9", "ㄇ"), ("ˆ".to_string(), Some("ㆬ".to_string())));
        assert_eq!(adjust("9", "ㄫ"), ("ˆ".to_string(), Some("ㆭ".to_string())));
    }

    #[test]
    fn rule_5_nasalized_diphthong_after_i() {
        assert_eq!(adjust("ㆮ", "ㄧ"), ("ㆯ".to_string(), None));
        assert_eq!(adjust("ㆮ", "ㄍㄧ"), ("ㆯ".to_string(), None));
        assert_eq!(adjust("ㆮ", "ㄚ"), ("ㆮ".to_string(), None));

        let mut disabled = TpsAutoCorrectConfig::ALL_ENABLED;
        disabled.nasalized_diphthong = false;
        assert_eq!(
            adjust_with_rules("ㆮ", "ㄧ", disabled),
            ("ㆮ".to_string(), None)
        );
    }

    #[test]
    fn rule_6_tone_eight_dot_over_stop_coda_is_toggleable() {
        for raw in ["ㄉㄧㄛㆷ", "ㄏㄚㆴ", "ㄅㄚㆵ", "ㄌㄚㆻ"] {
            assert_eq!(adjust("\u{02d9}", raw), ("\u{0307}".to_string(), None));
            let mut disabled = TpsAutoCorrectConfig::ALL_ENABLED;
            disabled.tone_eight_dot = false;
            assert_eq!(
                adjust_with_rules("\u{02d9}", raw, disabled),
                ("\u{02d9}".to_string(), None)
            );
            assert_eq!(
                adjust_with_auto_correct("\u{02d9}", raw, false),
                ("\u{02d9}".to_string(), None)
            );
        }
        for raw in ["", "ㄍㄚ", "ㄍㄚㆵ ", "ㄒㄧㄣ"] {
            assert_eq!(adjust("\u{02d9}", raw), ("\u{02d9}".to_string(), None));
        }
    }

    #[test]
    fn boundaries_keep_initial_and_do_not_trigger_rules() {
        for raw in [
            "",
            "ㄍㄚ\u{02cb}",
            "ㄍㄚㆵ",
            "ㄍㄠ ",
            "ㄍㄚ-",
            "--",
            "ㄒㄧㄚˋ--",
        ] {
            for incoming in ["ㄅ", "ㄉ", "ㄍ", "ㄏ", "ㄇ", "ㄋ", "ㄫ", "ㆭ", "ㆮ"] {
                assert_eq!(
                    adjust(incoming, raw),
                    (incoming.to_string(), None),
                    "{raw:?}+{incoming}"
                );
            }
        }
    }

    #[test]
    fn tone_nine_digit_behavior() {
        for raw in ["ㄗㄤ", "ㄘㄞ", "ㄗㄨ", "ㄒㄧㄢ", "ㄍㄚ", "ㆦ"] {
            assert_eq!(adjust_tone_nine_digit("9", raw), "\u{02c6}");
        }
        for raw in ["", "ㄗㄤ\u{02c6}", "ㄍㄚ\u{02cb}", "ㄍㄚㆵ", "ㄗㄤ ", "abc"] {
            assert_eq!(adjust_tone_nine_digit("9", raw), "9");
        }
        for digit in ["1", "2", "3", "4", "5", "6", "7", "8", "0"] {
            assert_eq!(adjust_tone_nine_digit(digit, "ㄗㄤ"), digit);
        }
        // Tone-9 digit stays active when master auto-correct is OFF.
        assert_eq!(
            adjust_with_auto_correct("9", "ㄗㄤ", false),
            ("\u{02c6}".to_string(), None)
        );
    }

    #[test]
    fn auto_correct_off_skips_all_sixteen_rules() {
        for (incoming, raw) in [
            ("ㄧ", "ㄗ"),
            ("ㆪ", "ㄙ"),
            ("ㆳ", "ㄘ"),
            ("ㄅ", "ㄚ"),
            ("ㄉ", "ㄍㄚ"),
            ("ㄍ", "ㄚ"),
            ("ㄏ", "ㄚ"),
            ("ㄏ", "ㆩ"),
            ("ㄇ", "ㄚ"),
            ("ㄋ", "ㄚ"),
            ("ㄫ", "ㄧ"),
            ("ㆭ", "ㄧ"),
            ("ㆭ", "ㄨ"),
            ("ㄇ", "ㄍ"),
            ("ㄋ", "ㄍ"),
            ("ㄫ", "ㄍ"),
            ("˫", "ㄇ"),
            ("ˊ", "ㄫ"),
            ("ㆮ", "ㄧ"),
            ("\u{02d9}", "ㄍㄚㆵ"),
        ] {
            assert_eq!(
                adjust_with_auto_correct(incoming, raw, false),
                (incoming.to_string(), None),
                "{raw:?}+{incoming:?} must stay untouched with auto-correct off"
            );
        }
    }

    #[test]
    fn manual_convert_covers_all_43_entries_and_ignores_unmapped_chars() {
        let pairs = [
            ('ㄅ', 'ㆠ'),
            ('ㆠ', 'ㆴ'),
            ('ㄉ', 'ㆵ'),
            ('ㄍ', 'ㆣ'),
            ('ㆣ', 'ㆻ'),
            ('ㄏ', 'ㆷ'),
            ('ㄎ', 'ㄫ'),
            ('ㄫ', 'ㄎ'),
            ('ㄐ', 'ㆢ'),
            ('ㆢ', 'ㄐ'),
            ('ㄗ', 'ㆡ'),
            ('ㆡ', 'ㄗ'),
            ('\u{3127}', '\u{31aa}'),
            ('\u{31aa}', '\u{3127}'),
            ('\u{31b3}', '\u{3127}'),
            ('ㄨ', 'ㆫ'),
            ('ㆫ', 'ㄨ'),
            ('ㄚ', 'ㆩ'),
            ('ㆩ', 'ㄚ'),
            ('ㄞ', 'ㆮ'),
            ('ㆮ', 'ㄞ'),
            ('ㆤ', 'ㆥ'),
            ('ㆥ', 'ㆤ'),
            ('ㄠ', 'ㆯ'),
            ('ㆯ', 'ㄠ'),
            ('ㆦ', 'ㆧ'),
            ('ㆧ', 'ㆦ'),
            ('ㄢ', 'ㆰ'),
            ('ㆰ', 'ㄢ'),
            ('ㄣ', 'ㆬ'),
            ('ㆬ', 'ㄣ'),
            ('ㆭ', 'ㄥ'),
            ('ㄥ', 'ㆭ'),
            ('ㆲ', 'ㆱ'),
            ('ㆱ', 'ㆲ'),
            ('\u{02ea}', '\u{02c7}'),
            ('\u{02c7}', '\u{02ea}'),
            ('\u{02ca}', '\u{02c6}'),
            ('\u{02c6}', '\u{02ca}'),
            ('ㆴ', 'ㄅ'),
            ('ㆵ', 'ㄉ'),
            ('ㆻ', 'ㄍ'),
            ('ㆷ', 'ㄏ'),
        ];
        assert_eq!(pairs.len(), 43);
        for (input, expected) in pairs {
            assert_eq!(super::manual_convert(input), Some(expected), "{input:?}");
            // Tapping on comes back to the glyph typed; `ㆳ` joins `ㆪ`'s cycle.
            let typed = crate::fold_tps_glyph_alias(input);
            assert!(
                std::iter::successors(Some(expected), |&c| super::manual_convert(c))
                    .take(3)
                    .any(|c| c == typed),
                "{input:?}"
            );
            let with_variant = super::manual_convert_with_inn_variant(input, true);
            let expected_with_variant = if input == '\u{31aa}' {
                '\u{31b3}'
            } else {
                expected
            };
            assert_eq!(with_variant, Some(expected_with_variant), "{input:?}");
            assert!(
                std::iter::successors(Some(expected_with_variant), |&c| {
                    super::manual_convert_with_inn_variant(c, true)
                })
                .take(3)
                .any(|c| c == input),
                "inn-variant cycle must return to {input:?}"
            );
        }
        for unmapped in [
            ' ', '-', 'ㄇ', 'ㄤ', 'ㄛ', 'ㄜ', 'ㄊ', 'ㄆ', 'ㄝ', 'ㆨ', '\u{02cb}', '\u{02eb}',
            '\u{02d9}', '\u{0307}', 'a',
        ] {
            assert_eq!(super::manual_convert(unmapped), None, "{unmapped:?}");
            assert_eq!(
                super::manual_convert_with_inn_variant(unmapped, true),
                None,
                "{unmapped:?}"
            );
        }
    }

    #[test]
    fn manual_convert_swapped_layout_updates_cycles_and_removes_standalone_pairs() {
        let all = super::TpsManualConvertSwapRules::ALL;
        let pairs = [
            ('ㄅ', 'ㆴ'),
            ('ㆴ', 'ㄅ'),
            ('ㄉ', 'ㆵ'),
            ('ㆵ', 'ㄉ'),
            ('ㄍ', 'ㆻ'),
            ('ㆻ', 'ㄍ'),
            ('ㄏ', 'ㆷ'),
            ('ㆷ', 'ㄏ'),
            ('ㄫ', 'ㆭ'),
            ('ㆭ', 'ㄥ'),
            ('ㄥ', 'ㄫ'),
            ('ㄇ', 'ㆬ'),
            ('ㆬ', 'ㄇ'),
            ('ㄋ', 'ㄣ'),
            ('ㄣ', 'ㄋ'),
            ('\u{3127}', '\u{31aa}'),
            ('\u{31aa}', '\u{3127}'),
            ('\u{31b3}', '\u{3127}'),
            ('ㄨ', 'ㆫ'),
            ('ㆫ', 'ㄨ'),
            ('ㄚ', 'ㆩ'),
            ('ㆩ', 'ㄚ'),
            ('ㄞ', 'ㆮ'),
            ('ㆮ', 'ㄞ'),
            ('ㆤ', 'ㆥ'),
            ('ㆥ', 'ㆤ'),
            ('ㄠ', 'ㆯ'),
            ('ㆯ', 'ㄠ'),
            ('ㆦ', 'ㆧ'),
            ('ㆧ', 'ㆦ'),
            ('\u{02ea}', '\u{02c7}'),
            ('\u{02c7}', '\u{02ea}'),
            ('\u{02ca}', '\u{02c6}'),
            ('\u{02c6}', '\u{02ca}'),
        ];
        assert_eq!(pairs.len(), 34);
        for (input, expected) in pairs {
            assert_eq!(
                super::manual_convert_with_rules(input, false, all),
                Some(expected),
                "{input:?}"
            );
            let expected_inn = if input == '\u{31aa}' {
                '\u{31b3}'
            } else {
                expected
            };
            assert_eq!(
                super::manual_convert_with_rules(input, true, all),
                Some(expected_inn),
                "{input:?}"
            );
        }
        for removed in [
            'ㆠ', 'ㆣ', 'ㄎ', 'ㄐ', 'ㆢ', 'ㄗ', 'ㆡ', 'ㄢ', 'ㆰ', 'ㆲ', 'ㆱ', ' ', '-', 'ㄤ', 'a',
        ] {
            assert_eq!(
                super::manual_convert_with_rules(removed, false, all),
                None,
                "{removed:?}"
            );
            assert_eq!(
                super::manual_convert_with_rules(removed, true, all),
                None,
                "{removed:?}"
            );
        }

        // Individual rule: only `swap_ng` replaces `ㄎ↔ㄫ` and `ㆭ↔ㄥ` with `ㄫ→ㆭ→ㄥ→ㄫ`
        // while keeping `ㄅ→ㆠ→ㆴ→ㄅ` and `ㄐ↔ㆢ` intact.
        let ng_only = super::TpsManualConvertSwapRules {
            swap_ng: true,
            ..super::TpsManualConvertSwapRules::NONE
        };
        assert_eq!(super::manual_convert_with_rules('ㄎ', false, ng_only), None);
        assert_eq!(
            super::manual_convert_with_rules('ㄫ', false, ng_only),
            Some('ㆭ')
        );
        assert_eq!(
            super::manual_convert_with_rules('ㆭ', false, ng_only),
            Some('ㄥ')
        );
        assert_eq!(
            super::manual_convert_with_rules('ㄥ', false, ng_only),
            Some('ㄫ')
        );
        assert_eq!(
            super::manual_convert_with_rules('ㄅ', false, ng_only),
            Some('ㆠ')
        );
        assert_eq!(
            super::manual_convert_with_rules('ㄐ', false, ng_only),
            Some('ㆢ')
        );
    }
}
