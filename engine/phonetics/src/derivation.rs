//! CustomDictionaryDerivation port.
//!
//! Owns the custom-dictionary toneless key (`derive_notone`, formerly iOS
//! `generateNotone`) and the index abbreviation face
//! ([`derive_abbrev`], one leading spelling unit per syllable) the dictionary
//! build and the custom-dict search keys share.
//!
//! Whitespace canonical for `derive_abbrev` = `[ \t\n\x0B\f\r-]+` literal
//! (ASCII whitespace + hyphen), the JVM `Regex("[\\s-]+")` set;
//! preserves NBSP (U+00A0) as non-delimiter per Codex v3 §1.
//!
//! Combining-mark / NFD logic for InputNormalizer + ToneRestoration lives
//! in `normalization.rs` — different concerns, different module.

use unicode_normalization::UnicodeNormalization;

/// The custom-dictionary `notone` key — strips tone diacritics + digits + hyphens + spaces
/// from the base form of `roman`.
///
/// The base form ([`taigi_unicode_base_form`]) is what makes a POJ display
/// roman and the ASCII a keyboard types agree: it rewrites the nasal marker
/// ⁿ / ᴺ to `nn` and the `o͘` dot U+0358 to `o`, then NFD-decomposes. Both
/// rewrites MUST happen before the strip below — U+0358 is spelling, not tone
/// (POJ `o͘` is TL `oo`), yet it sits inside the `0x0300..=0x036F` block
/// [`is_nonspacing_mark`] treats as tone material, so an unfolded `o͘` would
/// silently collapse onto a bare `o` and put a stored POJ entry under a key no
/// keystroke produces (user report 2026-08-20: `băng-só͘-khó͘`).
pub(crate) fn derive_notone(roman: &str) -> String {
    let decomposed = crate::taigi_unicode_base_form(&roman.to_lowercase());
    let mut result = String::new();
    for ch in decomposed.chars() {
        if is_nonspacing_mark(ch) {
            continue;
        }
        // ASCII digit, hyphen, space — drop.
        let cp = ch as u32;
        if (0x30..=0x39).contains(&cp) {
            continue;
        }
        if ch == '-' || ch == ' ' {
            continue;
        }
        result.push(ch);
    }
    result.nfc().collect::<String>()
}

/// Per-syllable leading spelling units of a romanized reading — the
/// underlying segments of [`derive_abbrev`], in order.
///
/// Splits `roman` on [`SYLLABLE_DELIMITERS`], lowercases, strips combining
/// diacritics, and maps each non-empty syllable to its [`leading_unit`].
/// Unlike [`derive_abbrev`], single-syllable inputs return a 1-element vector
/// rather than empty so callers can verify exact syllable counts.
pub fn derive_abbrev_units(roman: &str) -> Vec<String> {
    roman
        .to_lowercase()
        .split(SYLLABLE_DELIMITERS)
        .filter(|s| !s.is_empty())
        .map(|s| leading_unit(&strip_diacritics(s)))
        .collect()
}

/// Number of non-empty syllables [`derive_abbrev_units`] sees in `roman`,
/// computed without allocating.
pub fn abbrev_syllable_count(roman: &str) -> usize {
    roman
        .split(SYLLABLE_DELIMITERS)
        .filter(|s| !s.is_empty())
        .count()
}

/// Whether `roman`'s per-syllable leading units match `expected_units` in order
/// and count — zero-allocation equivalent of
/// `derive_abbrev_units(roman) == expected_units`.
pub fn matches_abbrev_units<S: AsRef<str>>(roman: &str, expected_units: &[S]) -> bool {
    matches_abbrev_chunks(
        roman,
        expected_units.iter().map(|u| (u.as_ref(), true)),
        |_, _| true,
    )
    .is_some()
}

/// Match `roman`'s syllables sequentially against `(expected, single_unit)`
/// chunks without heap allocation:
/// - `single_unit == true`: consumes 1 syllable whose leading unit equals
///   `expected`.
/// - `single_unit == false`: consumes `>= 2` contiguous syllables whose
///   concatenated leading units equal `expected`.
///
/// Before consuming chunk `i > 0`, calls `on_boundary(i - 1, next_syll_idx)`
/// and aborts with `None` if it returns `false`. Returns
/// `Some(total_syllables)` when every chunk matched and all syllables of
/// `roman` were consumed.
pub fn matches_abbrev_chunks<'a>(
    roman: &str,
    chunks: impl IntoIterator<Item = (&'a str, bool)>,
    mut on_boundary: impl FnMut(usize, usize) -> bool,
) -> Option<usize> {
    let mut syllables = roman.split(SYLLABLE_DELIMITERS).filter(|s| !s.is_empty());
    let mut syll_idx = 0usize;
    let mut buf = [0u8; 4];

    for (chunk_idx, (expected, single_unit)) in chunks.into_iter().enumerate() {
        if chunk_idx > 0 && !on_boundary(chunk_idx - 1, syll_idx) {
            return None;
        }
        if single_unit {
            let syllable = syllables.next()?;
            if syllable_leading_unit(syllable, &mut buf) != expected {
                return None;
            }
            syll_idx += 1;
        } else {
            let mut rem = expected;
            let mut consumed = 0usize;
            while !rem.is_empty() {
                let syllable = syllables.next()?;
                let unit = syllable_leading_unit(syllable, &mut buf);
                if unit.is_empty() {
                    return None;
                }
                rem = rem.strip_prefix(unit)?;
                consumed += 1;
                syll_idx += 1;
            }
            if consumed < 2 {
                return None;
            }
        }
    }

    syllables.next().is_none().then_some(syll_idx)
}

/// Zero-allocation equivalent of `leading_unit(&strip_diacritics(&syllable.to_lowercase()))`.
fn syllable_leading_unit<'a>(syllable: &str, buf: &'a mut [u8; 4]) -> &'a str {
    struct PrefixAcc {
        ascii: [u8; 3],
        ascii_len: usize,
        ascii_stopped: bool,
        first_char: Option<char>,
    }
    impl PrefixAcc {
        fn push(&mut self, ch: char) {
            if is_nonspacing_mark(ch) {
                return;
            }
            if self.first_char.is_none() {
                self.first_char = Some(ch);
            }
            if !self.ascii_stopped && self.ascii_len < self.ascii.len() {
                if ch.is_ascii() {
                    self.ascii[self.ascii_len] = ch as u8;
                    self.ascii_len += 1;
                } else {
                    self.ascii_stopped = true;
                }
            }
        }
        fn done(&self) -> bool {
            self.ascii_stopped || self.ascii_len == self.ascii.len()
        }
    }

    let mut acc = PrefixAcc {
        ascii: [0u8; 3],
        ascii_len: 0,
        ascii_stopped: false,
        first_char: None,
    };
    for raw_ch in syllable.chars() {
        for lower_ch in raw_ch.to_lowercase() {
            if lower_ch.is_ascii() {
                acc.push(lower_ch);
            } else {
                unicode_normalization::char::decompose_canonical(lower_ch, |ch| acc.push(ch));
            }
        }
        if acc.done() {
            break;
        }
    }
    let Some(first) = acc.first_char else {
        return "";
    };
    if acc.ascii_len > 0 {
        let prefix = std::str::from_utf8(&acc.ascii[..acc.ascii_len]).unwrap_or("");
        if let Some(initial) = ABBREV_INITIALS
            .iter()
            .find(|initial| prefix.starts_with(*initial))
        {
            return initial;
        }
    }
    first.encode_utf8(buf)
}

/// The abbreviation face of a romanized reading — the runtime mirror of
/// `dictionary/common/abbrev.py::extract_abbrev`, which fills the
/// `tl_abbrev` / `poj_abbrev` CSV columns `create_fst.py` indexes under
/// `tl-abbrev:` / `poj-abbrev:`, and the face `custom_search` stores for a
/// user's own words. Parity with the shipped CSV is pinned by
/// `lexicon/tests/roman_num_face_parity.rs`.
///
/// One **leading spelling unit** per syllable: the longest prefix of the
/// lowercased, diacritic-stripped syllable that is a TL or POJ initial
/// ([`ABBREV_INITIALS`] — `docs/phonetics/taigi-phonetics-reference.md` §2, so
/// `ph` / `th` / `kh` / `tsh` / `chh` / `ng` stay whole), or the first
/// letter when no initial matches (a zero-initial syllable, `âng` → `a`).
/// This is what TPS has always done with its one-glyph initials (披頭巾
/// `ㄆㄊㄍ`), and what a typist means by `phthk` for `phi-thâu-kin`
/// (USER 2026-09-18: "aspirates (p/ph, t/th, k/kh, ts/tsh) must be handled on their own"). Longest
/// match, not the syllable parser's shortest-first split, so syllabic 黃
/// `ng` keeps `ng` and `nng` gives `n`. "" when fewer than 2 syllables.
///
/// Whitespace split = ASCII `[ \t\n\x0B\f\r-]+` literal (matches Android JVM
/// behavior; NBSP U+00A0 stays a non-delimiter).
pub fn derive_abbrev(roman: &str) -> String {
    let units = derive_abbrev_units(roman);
    if units.len() < 2 {
        return String::new();
    }
    units.concat()
}

/// Whether `segment` is a valid §46 leading spelling unit: one of the
/// multi-letter initials in [`ABBREV_INITIALS`] (`tsh` / `chh` / `ts` / `ch` /
/// `ph` / `th` / `kh` / `ng`, ASCII case-insensitive) or a single ASCII letter
/// (single-letter initials and the zero-initial first-letter rule).
pub fn is_abbrev_leading_unit(segment: &str) -> bool {
    (segment.len() == 1 && segment.as_bytes()[0].is_ascii_alphabetic())
        || ABBREV_INITIALS
            .iter()
            .any(|initial| initial.len() > 1 && segment.eq_ignore_ascii_case(initial))
}

/// ASCII whitespace + hyphen, the syllable delimiters of the abbreviation face
/// (ASCII only, matching the Android JVM `Regex("[\\s-]+")` this replaced).
const SYLLABLE_DELIMITERS: [char; 7] = [' ', '\t', '\n', '\u{0B}', '\u{0C}', '\r', '-'];

/// TL and POJ initials, longest first so a prefix scan takes `tsh` before
/// `ts` before `t`, `chh` before `ch`, `ng` before `n`
/// (`docs/phonetics/taigi-phonetics-reference.md` §2: TL `ts` / `tsh` ↔ POJ
/// `ch` / `chh`, the rest shared). One table for both scripts: `ch` never
/// starts a TL syllable, and a traditional-POJ `ts…` spelling reads as the
/// same `ts` unit it would in TL, so the union changes no verdict.
const ABBREV_INITIALS: [&str; 19] = [
    "tsh", "chh", "ts", "ch", "ph", "th", "kh", "ng", "p", "m", "b", "t", "n", "l", "k", "g", "s",
    "j", "h",
];

/// The leading spelling unit of one bare (lowercased, diacritic-stripped)
/// syllable: its initial, or its first char when it has none.
fn leading_unit(syllable: &str) -> String {
    ABBREV_INITIALS
        .iter()
        .find(|initial| syllable.starts_with(*initial))
        .map(|initial| initial.to_string())
        .unwrap_or_else(|| syllable.chars().take(1).collect())
}

/// The `poj_abbrev` face of a canonical TL reading — the abbreviation of its
/// POJ display (`tsia̍h-pn̄g` → `chia̍h-pn̄g` → `chp`), as
/// `dictionary/common/stages/abbrev.py` derives it from the `poj` column.
/// Sibling of [`crate::tps_abbrev_from_tl`] for the third family.
///
/// Public only for the lexicon / composing integration-test fixtures.
#[doc(hidden)]
pub fn poj_abbrev_from_tl(tl: &str) -> String {
    derive_abbrev(&crate::api::tl_display_to_poj_display(tl))
}

/// Internal helper of the abbreviation face. NOT exposed as an op (Codex v1
/// Decision 4 — only dedicated derivation ops are exposed; primitives stay
/// internal so platform cannot rebuild custom-dict semantics).
fn strip_diacritics(s: &str) -> String {
    let decomposed: String = s.nfd().collect();
    let stripped: String = decomposed
        .chars()
        .filter(|c| !is_nonspacing_mark(*c))
        .collect();
    stripped.nfc().collect()
}

fn is_nonspacing_mark(c: char) -> bool {
    // Unicode Mn category. Stable subset covering combining marks used by
    // POJ / TL tone diacritics.
    matches!(
        c as u32,
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // trace: one leading spelling unit per syllable — aspirates and
    // affricates stay whole (§2 initials), a zero-initial syllable gives
    // its first letter, longest match keeps syllabic `ng` whole and reads
    // `nng` as `n` + `ng`.
    #[test]
    fn derive_abbrev_takes_the_leading_unit_of_each_syllable() {
        assert_eq!(derive_abbrev("phi-thâu-kin"), "phthk", "披頭巾");
        assert_eq!(derive_abbrev("tshut-khì"), "tshkh", "出去");
        assert_eq!(derive_abbrev("tsia̍h-pn̄g"), "tsp", "食飯 (TL)");
        assert_eq!(derive_abbrev("chia̍h-pn̄g"), "chp", "食飯 (POJ)");
        assert_eq!(derive_abbrev("chhut-khì"), "chhkh", "出去 (POJ)");
        assert_eq!(derive_abbrev("só-sî"), "ss", "鎖匙");
        assert_eq!(derive_abbrev("âng-enn-á"), "aea", "紅嬰仔");
        assert_eq!(derive_abbrev("io̍k-iù-īnn"), "iii", "育幼院");
        assert_eq!(derive_abbrev("m̄-sī"), "ms", "毋是");
        assert_eq!(derive_abbrev("n̂g-sng"), "ngs", "黃酸");
        assert_eq!(derive_abbrev("nn̄g-á"), "na", "卵仔");
        assert_eq!(derive_abbrev("ngiau-ti"), "ngt");
        assert_eq!(derive_abbrev("ji̍t-thâu"), "jth", "日頭");
        assert_eq!(derive_abbrev("Guá SĪ"), "gs", "case + space delimiter");
        assert_eq!(derive_abbrev("tâi"), "", "single syllable");
        assert_eq!(derive_abbrev(""), "");
    }

    // INVARIANT_NORMALIZER_STRIPS_HYPHENS_IN_NOTONE (behavioral-invariants.md §4)
    // trace: lowercase → ⁿ→nn → NFD → drop combining marks, digits, '-', ' ' → NFC.
    #[test]
    fn derive_notone_strips_diacritics_digits_hyphens_spaces() {
        assert_eq!(derive_notone("Gâu-tsá 2"), "gautsa");
    }

    #[test]
    fn derive_notone_converts_nasal_marker_to_nn() {
        assert_eq!(derive_notone("siu\u{207f}"), "siunn");
    }

    #[test]
    fn poj_abbrev_from_tl_uses_the_poj_spelling() {
        assert_eq!(poj_abbrev_from_tl("tsia̍h-pn̄g"), "chp");
        assert_eq!(poj_abbrev_from_tl("tshut-khì"), "chhkh");
        assert_eq!(poj_abbrev_from_tl("só-sî"), "ss");
    }

    #[test]
    fn is_abbrev_leading_unit_accepts_initials_and_single_ascii_letters() {
        for valid in [
            "tsh", "chh", "ts", "ch", "ph", "th", "kh", "ng", "TSH", "Chh", "Ts", "CH", "Ph", "TH",
            "Kh", "NG", "a", "e", "i", "o", "u", "m", "n", "k", "p", "t", "s", "A", "K",
        ] {
            assert!(is_abbrev_leading_unit(valid), "{valid:?} should be valid");
        }
        for invalid in [
            "",
            "kau",
            "iok",
            "poo",
            "ka",
            "hh",
            "tshh",
            "k2",
            "2",
            "-",
            " ",
            "á",
            "a\u{0301}",
            "o\u{0358}",
        ] {
            assert!(
                !is_abbrev_leading_unit(invalid),
                "{invalid:?} should be rejected"
            );
        }
    }

    #[test]
    fn derive_abbrev_units_splits_per_syllable_and_agrees_with_derive_abbrev() {
        for (roman, expected) in [
            ("kàu-io̍k-pōo", vec!["k", "i", "p"]),
            ("táng-sū-huē", vec!["t", "s", "h"]),
            ("tsìng-hú", vec!["ts", "h"]),
            ("kì--khí-lâi", vec!["k", "kh", "l"]),
            ("--tńg-khì", vec!["t", "kh"]),
            ("guá beh tsia̍h-pn̄g", vec!["g", "b", "ts", "p"]),
            ("nn̄g-á", vec!["n", "a"]),
            ("n̂g-sng", vec!["ng", "s"]),
            ("chia̍h-pn̄g", vec!["ch", "p"]),
            ("chèng-hú", vec!["ch", "h"]),
            ("chhut-khì", vec!["chh", "kh"]),
        ] {
            let units = derive_abbrev_units(roman);
            assert_eq!(units, expected, "{roman}");
            assert_eq!(units.concat(), derive_abbrev(roman), "{roman}");
        }
        assert_eq!(derive_abbrev_units("tâi"), vec!["t"]);
        assert!(derive_abbrev_units("").is_empty());
    }

    #[test]
    fn matches_abbrev_units_agrees_with_derive_abbrev_units() {
        for (roman, expected) in [
            ("kàu-io̍k-pōo", &["k", "i", "p"][..]),
            ("táng-sū-huē", &["t", "s", "h"]),
            ("tsìng-hú", &["ts", "h"]),
            ("kì--khí-lâi", &["k", "kh", "l"]),
            ("--tńg-khì", &["t", "kh"]),
            ("guá beh tsia̍h-pn̄g", &["g", "b", "ts", "p"]),
            ("nn̄g-á", &["n", "a"]),
            ("NN̄G-Á", &["n", "a"]),
            ("n̂g-sng", &["ng", "s"]),
            ("âng-enn-á", &["a", "e", "a"]),
            ("Áng-Enn-Á", &["a", "e", "a"]),
            ("o͘-á", &["o", "a"]),
            ("Guá SĪ", &["g", "s"]),
            ("chia̍h-pn̄g", &["ch", "p"]),
            ("chèng-hú", &["ch", "h"]),
            ("chhut-khì", &["chh", "kh"]),
            ("tâi", &["t"]),
            ("", &[]),
        ] {
            assert_eq!(abbrev_syllable_count(roman), expected.len(), "{roman}");
            assert!(matches_abbrev_units(roman, expected), "{roman}");
        }
        assert!(!matches_abbrev_units("tsìng-hú", &["t", "s", "h"]));
        assert!(!matches_abbrev_units("táng-sū-huē", &["ts", "h"]));
        assert!(!matches_abbrev_units("n̂g-sng", &["n", "s"]));
        assert!(!matches_abbrev_units("khí-lâi", &["k", "l"]));
        assert!(!matches_abbrev_units("kàu-io̍k-pōo", &["k", "i"]));
        assert!(!matches_abbrev_units("kàu-io̍k", &["k", "i", "p"]));
    }

    #[test]
    fn matches_abbrev_chunks_handles_units_clusters_and_boundaries() {
        // `ng-hk` -> [("ng", true), ("hk", false)]:
        // matches 3-syllable 五福宮 `ngóo-hok-kiong`, excludes 4-syllable 藍牙耳機 `nâ-gê hī-ki`.
        let mut boundaries = Vec::new();
        assert_eq!(
            matches_abbrev_chunks(
                "ngóo-hok-kiong",
                [("ng", true), ("hk", false)],
                |chunk_idx, next_syll| {
                    boundaries.push((chunk_idx, next_syll));
                    true
                }
            ),
            Some(3)
        );
        assert_eq!(boundaries, vec![(0, 1)]);
        assert_eq!(
            matches_abbrev_chunks("nâ-gê hī-ki", [("ng", true), ("hk", false)], |_, _| true),
            None
        );

        // `t-sh` vs `ts-h`: unit `ts` stays 1 syllable, cluster `sh` spans 2 syllables.
        assert_eq!(
            matches_abbrev_chunks("táng-sū-huē", [("t", true), ("sh", false)], |_, _| true),
            Some(3)
        );
        assert_eq!(
            matches_abbrev_chunks("tsìng-hú", [("t", true), ("sh", false)], |_, _| true),
            None
        );
        assert_eq!(
            matches_abbrev_chunks("tsìng-hú", [("ts", true), ("h", true)], |_, _| true),
            Some(2)
        );
        assert_eq!(
            matches_abbrev_chunks("táng-sū-huē", [("ts", true), ("h", true)], |_, _| true),
            None
        );

        // Boundary syllable indices for `k--khl` and `gb-k--khl`.
        boundaries.clear();
        assert_eq!(
            matches_abbrev_chunks(
                "kì--khí-lâi",
                [("k", true), ("khl", false)],
                |chunk_idx, next_syll| {
                    boundaries.push((chunk_idx, next_syll));
                    true
                }
            ),
            Some(3)
        );
        assert_eq!(boundaries, vec![(0, 1)]);

        boundaries.clear();
        assert_eq!(
            matches_abbrev_chunks(
                "guá beh kì--khí-lâi",
                [("gb", false), ("k", true), ("khl", false)],
                |chunk_idx, next_syll| {
                    boundaries.push((chunk_idx, next_syll));
                    true
                }
            ),
            Some(5)
        );
        assert_eq!(boundaries, vec![(0, 2), (1, 3)]);
        // Reject via `on_boundary`.
        assert_eq!(
            matches_abbrev_chunks(
                "guá beh kng-khí-lâi",
                [("gb", false), ("k", true), ("khl", false)],
                |chunk_idx, _| chunk_idx != 1
            ),
            None
        );

        // `gbt-sp` cannot split `ts` across a chunk boundary.
        assert_eq!(
            matches_abbrev_chunks(
                "guá beh tsia̍h-pn̄g",
                [("gbt", false), ("sp", false)],
                |_, _| true
            ),
            None
        );

        // Cluster matching < 2 syllables, empty cluster, and mark-only syllable reject cleanly.
        assert_eq!(
            matches_abbrev_chunks("tshut", [("tsh", false)], |_, _| true),
            None
        );
        assert_eq!(
            matches_abbrev_chunks("kì-lâi", [("", false), ("kl", false)], |_, _| true),
            None
        );
        assert_eq!(
            matches_abbrev_chunks("k\u{0301}-\u{0301}", [("k", false)], |_, _| true),
            None
        );
    }
}
