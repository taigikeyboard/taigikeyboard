//! Script classification and word-aware Han-Lo boundary formatting
//! (`docs/architecture/auto-space-revamp-roadmap.md` D2, D6, D7, D11).
//!
//! Display-only: callers keep canonical identity fields (`display_text`,
//! `canonical_tl`, and SQLite user stores) untouched.

use std::borrow::Cow;

use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

use crate::hanji::{is_cjk_char, is_kana};
use crate::khinsiann::{align_hanji_syllables, HanjiTokenKind};

/// Script class of a boundary scalar for auto-space and Han-Lo spacing (D6).
///
/// Digits, Bopomofo, kana, punctuation, symbols, and whitespace are [`Self::Other`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryScript {
    /// CJK Unified / Extension / Compatibility ideograph.
    Hanji,
    /// Latin letter (ASCII, precomposed/decomposed with diacritics, or POJ `ⁿ` / `ᴺ`).
    Latin,
    /// Everything excluded from Han-Lo boundary spacing (digits, Bopomofo, punctuation, etc.).
    Other,
}

/// True when `c` belongs to the engine's Hanji Unicode ranges (D6).
///
/// Delegates to `hanji::is_cjk_char` to stay in lockstep with
/// `dictionary/common/cjk.py` (`engine/lexicon/tests/cjk_ranges_parity.rs`).
pub fn is_hanji_char(c: char) -> bool {
    is_cjk_char(c)
}

/// True when `c` is a Latin letter or POJ nasal marker (`ⁿ` U+207F / `ᴺ` U+1D3A) (D6).
///
/// Standalone combining marks, digits, Bopomofo, Greek, Cyrillic, kana, Hanji,
/// punctuation, and symbols return `false`.
pub fn is_latin_letter(c: char) -> bool {
    if is_combining_mark(c) || is_cjk_char(c) || is_kana(c) {
        return false;
    }
    if c.is_ascii_alphabetic() || crate::api::is_nasal_marker(c) {
        return true;
    }
    if ('\u{00C0}'..='\u{024F}').contains(&c) && c != '\u{00D7}' && c != '\u{00F7}' {
        return true;
    }
    if ('\u{1E00}'..='\u{1EFF}').contains(&c) {
        return true;
    }
    c.nfd()
        .next()
        .is_some_and(|base| base.is_ascii_alphabetic())
}

fn classify_base_char(c: char) -> BoundaryScript {
    if is_hanji_char(c) {
        BoundaryScript::Hanji
    } else if is_latin_letter(c) {
        BoundaryScript::Latin
    } else {
        BoundaryScript::Other
    }
}

/// Script class of the first non-combining scalar in `text` (D6).
///
/// Empty strings and strings opening with `-`, `·`, digits, punctuation, or
/// Bopomofo return [`BoundaryScript::Other`].
pub fn leading_script(text: &str) -> BoundaryScript {
    text.chars()
        .find(|&c| !is_combining_mark(c))
        .map_or(BoundaryScript::Other, classify_base_char)
}

/// Script class of the last non-combining scalar in `text` (D6).
///
/// Combining diacritics (such as `o͘` U+0358 or decomposed tone marks) stay
/// attached to their preceding base letter, so `"烏o͘"` and `"tsia̍h"` return
/// [`BoundaryScript::Latin`], `"𣍐"` returns [`BoundaryScript::Hanji`], and
/// `"台語 (tâi-gí)"`, `"guá-"`, and `"角1"` return [`BoundaryScript::Other`].
pub fn trailing_script(text: &str) -> BoundaryScript {
    text.chars()
        .rev()
        .find(|&c| !is_combining_mark(c))
        .map_or(BoundaryScript::Other, classify_base_char)
}

/// True when `c` is a Latin letter (D6) or an ASCII digit `0`–`9`.
fn is_han_lo_alphanumeric(c: char) -> bool {
    is_latin_letter(c) || c.is_ascii_digit()
}

/// True when `text` opens (ignoring leading combining marks) with a Latin
/// letter (D6) or an ASCII digit `0`–`9`. Used by cursor look-around Han-Lo
/// leading-space prepend across commits and idle keys (`我` + `q` → `我 q`,
/// `我` + `1` → `我 1`, `我` + `110` → `我 110`); [`BoundaryScript`] and
/// single-entry dictionary formatting keep digits as [`BoundaryScript::Other`]
/// (D6, e.g. `角1` stays `角1`).
pub fn starts_with_han_lo_alphanumeric(text: &str) -> bool {
    text.chars()
        .find(|&c| !is_combining_mark(c))
        .is_some_and(is_han_lo_alphanumeric)
}

/// True when `text` ends (ignoring trailing combining marks) with a Latin
/// letter (D6) or an ASCII digit `0`–`9`. Symmetric counterpart to
/// [`starts_with_han_lo_alphanumeric`] for cursor look-around Han-Lo
/// leading-space prepend (`100|` + `箍` → `100 箍`).
pub fn ends_with_han_lo_alphanumeric(text: &str) -> bool {
    text.chars()
        .rev()
        .find(|&c| !is_combining_mark(c))
        .is_some_and(is_han_lo_alphanumeric)
}

/// True when `text` opens (ignoring leading combining marks) with an ASCII
/// digit `0`–`9`.
pub fn starts_with_ascii_digit(text: &str) -> bool {
    text.chars()
        .find(|&c| !is_combining_mark(c))
        .is_some_and(|c| c.is_ascii_digit())
}

/// True when `text` ends (ignoring trailing combining marks) with an ASCII
/// digit `0`–`9`.
pub fn ends_with_ascii_digit(text: &str) -> bool {
    text.chars()
        .rev()
        .find(|&c| !is_combining_mark(c))
        .is_some_and(|c| c.is_ascii_digit())
}

/// True when `text` opens (ignoring leading combining marks) with a Hanji
/// scalar (D6).
pub fn starts_with_hanji(text: &str) -> bool {
    leading_script(text) == BoundaryScript::Hanji
}

/// True when `left` and `right` meet across a Hanji↔Latin transition (D6).
pub fn is_han_lo_boundary(left: &str, right: &str) -> bool {
    matches!(
        (trailing_script(left), leading_script(right)),
        (BoundaryScript::Hanji, BoundaryScript::Latin)
            | (BoundaryScript::Latin, BoundaryScript::Hanji)
    )
}

/// True when `left` and `right` meet across a Hanji↔alphanumeric boundary
/// (D6 Latin letters plus ASCII digits `0`–`9` opposite Hanji). Used by
/// cursor look-around prepend, mid-composition confirmation inserts, and
/// multi-segment continuous joins; [`is_han_lo_boundary`] and single-entry
/// dictionary formatting remain Latin↔Hanji only (D6).
pub fn is_han_lo_alphanumeric_boundary(left: &str, right: &str) -> bool {
    (trailing_script(left) == BoundaryScript::Hanji && starts_with_han_lo_alphanumeric(right))
        || (ends_with_han_lo_alphanumeric(left) && leading_script(right) == BoundaryScript::Hanji)
}

/// Inserts word-aware Han-Lo separators at adjacent Hanji↔Latin boundaries (D2, D6, D7).
///
/// - **Rule 1 (explicit separator preservation):** Existing `' '`, `'\u{3000}'`,
///   `'-'`, `'--'`, or `'·'` between characters are never doubled or rewritten.
/// - **Rule 3 (`canonical_tl` alignment):** When `canonical_tl` aligns 1:1 with
///   `text`'s D6 tokens, a word-space boundary in `canonical_tl` inserts `' '`
///   while an in-word hyphen boundary inserts `in_word_joiner`.
/// - **Fallback (unaligned / custom / digit- or dot-containing entries):**
///   Scans base-scalar + combining-mark clusters and inserts `in_word_joiner`
///   at adjacent Hanji↔Latin transitions.
///
/// Borrows `text` when no separator is inserted (including on already-formatted
/// strings).
pub fn format_han_lo_boundaries<'a>(
    text: &'a str,
    canonical_tl: Option<&str>,
    in_word_joiner: &str,
) -> Cow<'a, str> {
    if text.is_empty() || !text.chars().any(is_hanji_char) || !text.chars().any(is_latin_letter) {
        return Cow::Borrowed(text);
    }

    if let Some(tl) = canonical_tl.filter(|s| !s.is_empty()) {
        if let Some(formatted) = format_aligned(text, tl, in_word_joiner) {
            return formatted;
        }
    }

    format_fallback(text, in_word_joiner)
}

fn format_aligned<'a>(
    text: &'a str,
    canonical_tl: &str,
    in_word_joiner: &str,
) -> Option<Cow<'a, str>> {
    let (htoks, htrail, ttoks) = align_hanji_syllables(text, canonical_tl)?;
    if htoks.is_empty() {
        return None;
    }
    // `align_hanji_syllables` also accepts kana and non-Latin alphabetic scripts
    // (such as Bopomofo); fall back to grapheme scanning if any token leaves D6.
    let all_d6 = htoks.iter().all(|tok| match tok.kind {
        HanjiTokenKind::IdeographOrKana => tok.token.chars().all(is_hanji_char),
        HanjiTokenKind::Roman => tok
            .token
            .chars()
            .filter(|&c| !is_combining_mark(c))
            .all(is_latin_letter),
    });
    if !all_d6 {
        return None;
    }

    let mut out = String::with_capacity(text.len() + 4);
    out.push_str(htoks[0].leading_sep);
    out.push_str(htoks[0].token);
    let mut changed = false;
    for i in 1..htoks.len() {
        if !htoks[i].leading_sep.is_empty() {
            out.push_str(htoks[i].leading_sep);
        } else if is_han_lo_boundary(htoks[i - 1].token, htoks[i].token) {
            let sep = if ttoks[i].leading_sep.contains(' ') {
                " "
            } else {
                in_word_joiner
            };
            if !sep.is_empty() {
                out.push_str(sep);
                changed = true;
            }
        }
        out.push_str(htoks[i].token);
    }
    out.push_str(htrail);
    if changed {
        Some(Cow::Owned(out))
    } else {
        Some(Cow::Borrowed(text))
    }
}

fn format_fallback<'a>(text: &'a str, in_word_joiner: &str) -> Cow<'a, str> {
    if in_word_joiner.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len() + 4);
    let mut prev_script: Option<BoundaryScript> = None;
    let mut changed = false;
    for c in text.chars() {
        if is_combining_mark(c) {
            out.push(c);
            continue;
        }
        let script = classify_base_char(c);
        if matches!(
            (prev_script, script),
            (Some(BoundaryScript::Hanji), BoundaryScript::Latin)
                | (Some(BoundaryScript::Latin), BoundaryScript::Hanji)
        ) {
            out.push_str(in_word_joiner);
            changed = true;
        }
        out.push(c);
        prev_script = Some(script);
    }
    if changed {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_classes_match_d6_including_nasal_combining_and_exclusions() {
        for c in ['a', 'Z', 'á', 'ō', 'ⁿ', 'ᴺ', 'm', 'é'] {
            assert!(is_latin_letter(c), "expected Latin: {c:?}");
            assert!(!is_hanji_char(c), "unexpected Hanji: {c:?}");
        }
        for c in ['我', '啥', '𣍐', '臺', '台'] {
            assert!(is_hanji_char(c), "expected Hanji: {c:?}");
            assert!(!is_latin_letter(c), "unexpected Latin: {c:?}");
        }
        for c in [
            '0', '1', '9', 'ㄅ', 'ㄉ', '㆐', '-', '·', ' ', '\u{00A0}', '(', ')', '。', 'あ',
            '\u{0301}', '\u{0358}', '×', '÷',
        ] {
            assert!(!is_latin_letter(c), "excluded from Latin: {c:?}");
            assert!(!is_hanji_char(c), "excluded from Hanji: {c:?}");
        }
        assert_eq!(leading_script("啥mih"), BoundaryScript::Hanji);
        assert_eq!(leading_script("𣍐bái"), BoundaryScript::Hanji);
        assert_eq!(leading_script("a\u{0301}我"), BoundaryScript::Latin);
        assert_eq!(leading_script("--ah"), BoundaryScript::Other);
        assert_eq!(leading_script("·ah"), BoundaryScript::Other);
        assert_eq!(leading_script("100箍"), BoundaryScript::Other);
        assert_eq!(leading_script("啥ㄇㄧ㆐"), BoundaryScript::Hanji);
        assert_eq!(trailing_script("烏o͘"), BoundaryScript::Latin);
        assert_eq!(trailing_script("tsia̍h"), BoundaryScript::Latin);
        assert_eq!(trailing_script("啥siⁿ"), BoundaryScript::Latin);
        assert_eq!(trailing_script("𣍐"), BoundaryScript::Hanji);
        assert_eq!(trailing_script("台語 (tâi-gí)"), BoundaryScript::Other);
        assert_eq!(trailing_script("guá-"), BoundaryScript::Other);
        assert_eq!(trailing_script("角1"), BoundaryScript::Other);
        assert_eq!(trailing_script("啥ㄇㄧ㆐"), BoundaryScript::Other);
    }

    #[test]
    fn han_lo_alphanumeric_accepts_latin_and_ascii_digits_without_changing_d6() {
        for text in [
            "q",
            "W",
            "é",
            "ⁿ",
            "ᴺ",
            "\u{0301}a",
            "a\u{0301}",
            "3C",
            "角1",
        ] {
            assert!(ends_with_han_lo_alphanumeric(text), "ends: {text:?}");
        }
        for text in [
            "q",
            "W",
            "é",
            "ⁿ",
            "ᴺ",
            "\u{0301}a",
            "a\u{0301}",
            "100",
            "3C",
        ] {
            assert!(starts_with_han_lo_alphanumeric(text), "starts: {text:?}");
        }
        assert!(ends_with_han_lo_alphanumeric("0\u{0301}"));
        assert!(starts_with_han_lo_alphanumeric("\u{0301}0"));
        for d in '0'..='9' {
            let s = d.to_string();
            assert!(starts_with_han_lo_alphanumeric(&s), "starts: {s:?}");
            assert!(ends_with_han_lo_alphanumeric(&s), "ends: {s:?}");
            assert_eq!(leading_script(&s), BoundaryScript::Other, "{s:?}");
            assert_eq!(trailing_script(&s), BoundaryScript::Other, "{s:?}");
        }
        for excluded in [
            "０", "５", "²", "①", "٣", "-", "·", "(", "我", "ㄅ", " ", "", "\u{0301}",
        ] {
            assert!(
                !starts_with_han_lo_alphanumeric(excluded),
                "starts: {excluded:?}"
            );
            assert!(
                !ends_with_han_lo_alphanumeric(excluded),
                "ends: {excluded:?}"
            );
        }
        assert!(starts_with_hanji("箍"));
        assert!(starts_with_hanji("啥mih"));
        assert!(starts_with_hanji("\u{0301}𣍐"));
        assert!(!starts_with_hanji("100箍"));
        assert!(!starts_with_hanji("guá"));
        assert!(!starts_with_hanji(""));
    }

    #[test]
    fn ascii_digit_and_han_lo_alphanumeric_boundary_helpers() {
        for d in '0'..='9' {
            let s = d.to_string();
            assert!(starts_with_ascii_digit(&s), "starts: {s:?}");
            assert!(ends_with_ascii_digit(&s), "ends: {s:?}");
        }
        assert!(starts_with_ascii_digit("\u{0301}0"));
        assert!(ends_with_ascii_digit("0\u{0301}"));
        assert!(starts_with_ascii_digit("100箍"));
        assert!(ends_with_ascii_digit("角1"));
        for excluded in [
            "０", "５", "²", "①", "٣", "a", "é", "我", "-", "·", " ", "", "\u{0301}",
        ] {
            assert!(!starts_with_ascii_digit(excluded), "starts: {excluded:?}");
            assert!(!ends_with_ascii_digit(excluded), "ends: {excluded:?}");
        }

        // Hanji <-> Digit / Latin are true.
        for (left, right) in [
            ("我", "1"),
            ("打", "110"),
            ("我", "guá"),
            ("100", "箍"),
            ("角1", "錢"),
            ("guá", "箍"),
            ("0\u{0301}", "箍"),
            ("我", "\u{0301}0"),
        ] {
            assert!(
                is_han_lo_alphanumeric_boundary(left, right),
                "expected true: ({left:?}, {right:?})"
            );
        }
        // Digit <-> Latin, Digit <-> Digit, Latin <-> Latin, full-width, and hyphens/dots are false.
        for (left, right) in [
            ("100", "khoo"),
            ("phah", "110"),
            ("110", "119"),
            ("guá", "lâi"),
            ("我", "５"),
            ("５", "箍"),
            ("110", "--ah"),
            ("110", "·ah"),
            ("我-", "0"),
            ("", "0"),
            ("0", ""),
        ] {
            assert!(
                !is_han_lo_alphanumeric_boundary(left, right),
                "expected false: ({left:?}, {right:?})"
            );
        }
    }

    #[test]
    fn formats_in_word_and_cross_word_han_lo_entries_per_d7() {
        let fmt = |text, tl, joiner| format_han_lo_boundaries(text, tl, joiner).into_owned();

        // Cross-word boundaries always use ' ' regardless of in-word joiner.
        for joiner in [" ", "-", ""] {
            assert_eq!(fmt("我tsia̍h", Some("guá tsia̍h"), joiner), "我 tsia̍h");
            assert_eq!(fmt("記khí-lâi", Some("kì khí-lâi"), joiner), "記 khí-lâi");
        }

        // In-word boundaries follow the in-word joiner.
        for (text, tl, space_expected, hyphen_expected, none_expected) in [
            ("啥mih", Some("siánn-mih"), "啥 mih", "啥-mih", "啥mih"),
            ("m̄知影", Some("m̄-tsai-iánn"), "m̄ 知影", "m̄-知影", "m̄知影"),
            ("OK球", Some("ok-kiû"), "OK 球", "OK-球", "OK球"),
            ("hip相", Some("hip-siòng"), "hip 相", "hip-相", "hip相"),
            ("iah是", Some("iah-sī"), "iah 是", "iah-是", "iah是"),
            ("又koh", Some("iū-koh"), "又 koh", "又-koh", "又koh"),
            ("昨hng", Some("tsa-hng"), "昨 hng", "昨-hng", "昨hng"),
            ("iPhone殼", None, "iPhone 殼", "iPhone-殼", "iPhone殼"),
            (
                "iPhone殼",
                Some("ai-fóng-khak"),
                "iPhone 殼",
                "iPhone-殼",
                "iPhone殼",
            ),
            (
                "3C產品",
                Some("sam-si-sán-phín"),
                "3C 產品",
                "3C-產品",
                "3C產品",
            ),
            ("𣍐bái", Some("buē-bái"), "𣍐 bái", "𣍐-bái", "𣍐bái"),
            ("啥siⁿ", Some("siánn-sinn"), "啥 siⁿ", "啥-siⁿ", "啥siⁿ"),
            ("烏o͘", Some("oo-oo"), "烏 o͘", "烏-o͘", "烏o͘"),
            (
                "a\u{0301}我",
                None,
                "a\u{0301} 我",
                "a\u{0301}-我",
                "a\u{0301}我",
            ),
        ] {
            assert_eq!(fmt(text, tl, " "), space_expected, "{text} / Space");
            assert_eq!(fmt(text, tl, "-"), hyphen_expected, "{text} / Hyphen");
            assert_eq!(fmt(text, tl, ""), none_expected, "{text} / None");
            // Idempotence.
            assert!(matches!(
                format_han_lo_boundaries(hyphen_expected, tl, "-"),
                Cow::Borrowed(_)
            ));
            assert!(matches!(
                format_han_lo_boundaries(space_expected, tl, " "),
                Cow::Borrowed(_)
            ));
        }
    }

    #[test]
    fn preserves_explicit_separators_neutral_marks_and_excluded_scripts() {
        for (text, tl) in [
            ("gá-suh 爐", Some("gá-suh-lôo")),
            ("tso̍h--日", Some("tso̍h--ji̍t")),
            ("厚 tshì-sìr", Some("kāu tshì-sìr")),
            ("--tńg-來", Some("--tńg-lâi")),
            ("邊--a", Some("pinn--a")),
            ("邊·a", Some("pinn--a")),
            ("我 ·ah", Some("guá--ah")),
            ("oo-mú 卵", Some("oo-mú-nn̄g")),
            // Single-entry D6 formatting keeps digit boundaries untouched
            // (cross-commit / idle look-around handles `100|` + `箍` → `100 箍`).
            ("角1", Some("kak-it")),
            ("第1名", Some("tē-it-miâ")),
            ("100箍", Some("tsit-pah-khoo")),
            ("啥ㄇㄧ㆐", None),
        ] {
            for joiner in [" ", "-", ""] {
                let res = format_han_lo_boundaries(text, tl, joiner);
                assert_eq!(res.as_ref(), text, "{text} / {joiner:?}");
                assert!(matches!(res, Cow::Borrowed(_)), "{text} should borrow");
            }
        }
    }
}
