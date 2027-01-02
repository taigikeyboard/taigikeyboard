//! Sok-phah (速拍) shorthand encoder and decoder — single source of truth for
//! the locked 100% `a–z` 14v + 6 packed finals (D2: `w = ∅/oo`, `v = ng/io`,
//! `x = tsh/-ng`, `c = ts`, `r` pure dialectal, physical `-`, packed `-n`/`-ng`
//! finals: `s=-ang n=-ing c=-ong d=-an p=-in t=-un`, primary diphthong+coda
//! `qn/qx/vx/zn/zx` with dual-accepted medial+packed `id/is/ic/ud/us`, 1+2
//! composed vowels `iau=ig uai=uj ioo=iw`, 0-occurrence `iut=iut`, `-nnh=lh/l`) layout
//! (`docs/architecture/shorthand-input-roadmap.md`, decisions D1–D5, D6a, D7b, D10).

use std::collections::HashMap;

use once_cell::sync::Lazy;

use crate::case_transform::{apply_nasal_marker_case, raise_case, LetterCase, NasalMarkerCaseMode};
use crate::poj::to_poj;
use crate::syllable::{canonicalize_syllable, is_stop_tone, split_initial_final};
use crate::tables::{TL_FINALS, TL_INITIALS};
use crate::tl::to_tl;

/// Canonical TL initial → Sok-phah key (`D5`).
const INITIAL_ENCODE: &[(&str, &str)] = &[
    ("", "w"),
    ("p", "p"),
    ("ph", "f"),
    ("m", "m"),
    ("b", "b"),
    ("t", "t"),
    ("th", "y"),
    ("n", "n"),
    ("l", "l"),
    ("k", "k"),
    ("kh", "d"),
    ("ng", "v"),
    ("g", "g"),
    ("ts", "c"),
    ("tsh", "x"),
    ("s", "s"),
    ("j", "j"),
    ("h", "h"),
];

/// Non-syllabic vowel cluster → Sok-phah encoding (`D3`, `D5`).
const VOWEL_ENCODE: &[(&str, &str)] = &[
    // Pure-V 1-key (7)
    ("a", "a"),
    ("e", "e"),
    ("i", "i"),
    ("o", "o"),
    ("u", "u"),
    ("ia", "q"),
    ("ua", "z"),
    // Dual I+V 1-key (7)
    ("oo", "w"),
    ("ue", "b"),
    ("au", "g"),
    ("ai", "j"),
    ("iu", "f"),
    ("ui", "y"),
    ("io", "v"),
    // 1+2 Composed vowels (3)
    ("iau", "ig"),
    ("uai", "uj"),
    ("ioo", "iw"),
    // Dialectal 2-key literal-r `<v>+r` (5)
    ("ir", "ir"),
    ("er", "er"),
    ("or", "or"),
    ("ior", "vr"),
    ("ere", "br"),
];

/// Coda → Sok-phah key (`D1`: primary `-nnh` = `lh`, with per-syllable short alias `l`). Ordered longest-first for suffix splitting.
const CODA_ENCODE: &[(&str, &str)] = &[
    ("nnh", "lh"),
    ("nn", "l"),
    ("ng", "x"),
    ("p", "p"),
    ("t", "t"),
    ("k", "k"),
    ("h", "h"),
    ("m", "m"),
    ("n", "n"),
    ("", ""),
];

fn encode_initial(initial: &str) -> Option<&'static str> {
    INITIAL_ENCODE
        .iter()
        .find_map(|&(tl, sh)| (tl == initial).then_some(sh))
}

fn encode_vowel(vowel: &str) -> Option<&'static str> {
    VOWEL_ENCODE
        .iter()
        .find_map(|&(tl, sh)| (tl == vowel).then_some(sh))
}

/// 6 packed `-n`/`-ng` closed finals and the 0-occurrence `iut` literal
/// override (`D5`). The 5 medial finals (`ian, iang, iong, uan, uang`) encode
/// primarily as diphthong+coda (`qn, qx, vx, zn, zx`) and dual-accept
/// `i/u + d/s/c` via [`sh_medial_packed_alias`]. All collide with no single
/// vowel + coda sequence because `V ∩ C = ∅`, none of `s/n/c/d/p/t` is a vowel,
/// `io` shares `v` with initial `ng` (never syllabic `ng`), and `iut="iut"`
/// keeps Dual `I+V` `f=iu` from blocking `t=-un` so Sardinas–Patterson unique
/// decodability holds over all 2,732 decode entries.
const CLOSED_FINAL_ENCODE: &[(&str, &str)] = &[
    // 6 monophthong -n/-ng packed finals
    ("ang", "s"),
    ("ing", "n"),
    ("ong", "c"),
    ("an", "d"),
    ("in", "p"),
    ("un", "t"),
    // 0-occurrence literal override (0 hits in dictionary.csv and corpus)
    ("iut", "iut"),
];

fn encode_closed_final(final_str: &str) -> Option<&'static str> {
    CLOSED_FINAL_ENCODE
        .iter()
        .find_map(|&(tl, sh)| (tl == final_str).then_some(sh))
}

fn split_final_coda(final_str: &str) -> Option<(&'static str, &'static str)> {
    for &(coda, sh_coda) in CODA_ENCODE {
        if let Some(vowel) = final_str.strip_suffix(coda) {
            if let Some(sh_vowel) = encode_vowel(vowel) {
                return Some((sh_vowel, sh_coda));
            }
        }
    }
    None
}

fn is_syllabic_nasal(final_str: &str) -> bool {
    matches!(final_str, "m" | "mh" | "ng" | "ngh")
}

/// Impossible self-doubled `(initial, syllabic_nasal)` pairs excluded to keep
/// the 1-to-1 bijection across `TL_INITIALS × TL_FINALS` minus the 9 dropped
/// Tier-3 dialectal finals (2,066 pairs; `(g, ng/ngh)` is no longer excluded
/// since `iong` uses `vx`/`ic`).
fn is_excluded_nasal_pair(initial: &str, final_str: &str) -> bool {
    (initial == "m" && matches!(final_str, "m" | "mh"))
        || (initial == "ng" && matches!(final_str, "ng" | "ngh"))
}

fn encode_pair(initial: &str, final_str: &str) -> Option<String> {
    if is_syllabic_nasal(final_str) {
        if is_excluded_nasal_pair(initial, final_str) {
            return None;
        }
        let h_suffix = if final_str.ends_with('h') { "h" } else { "" };
        let nasal = if final_str.starts_with('m') { "m" } else { "x" };
        let sh_init = encode_initial(initial)?;
        return Some(format!("{sh_init}{nasal}{h_suffix}"));
    }
    let sh_init = encode_initial(initial)?;
    if let Some(sh_final) = encode_closed_final(final_str) {
        return Some(format!("{sh_init}{sh_final}"));
    }
    let (sh_vowel, sh_coda) = split_final_coda(final_str)?;
    Some(format!("{sh_init}{sh_vowel}{sh_coda}"))
}

/// Reverse lookup built deterministically from `TL_INITIALS × TL_FINALS`
/// minus the 9 dropped Tier-3 dialectal finals (2,066 canonical pairs), plus
/// 90 dual-accepted medial+packed aliases (`id/is/ic/ud/us` for
/// `qn/qx/vx/zn/zx`), followed by the 5 literal-`r` dialectal `<v>+r` vowels ×
/// all 10 codas × all 18 initials (576 extra pairs → 2,732 total, still 100%
/// Sardinas–Patterson uniquely decodable).
/// Canonical non-syllabic finals (and their medial+packed aliases) are
/// inserted first, then syllabic nasals, then extended `<v>+r` pairs so
/// canonical entries always win if any future table edit creates an overlap.
static SH_DECODE_TABLE: Lazy<HashMap<String, (&'static str, String)>> = Lazy::new(|| {
    let mut table = HashMap::new();
    for &init in TL_INITIALS.iter() {
        for &fin in TL_FINALS.iter() {
            if is_syllabic_nasal(fin) {
                continue;
            }
            if let Some(sh) = encode_pair(init, fin) {
                let alias = sh_medial_packed_alias(&sh);
                table.entry(sh).or_insert_with(|| (init, fin.to_owned()));
                if let Some(alias) = alias {
                    table.entry(alias).or_insert_with(|| (init, fin.to_owned()));
                }
            }
        }
    }
    for &init in TL_INITIALS.iter() {
        for &fin in TL_FINALS.iter() {
            if !is_syllabic_nasal(fin) {
                continue;
            }
            if let Some(sh) = encode_pair(init, fin) {
                table.entry(sh).or_insert_with(|| (init, fin.to_owned()));
            }
        }
    }
    for &(tl_init, sh_init) in INITIAL_ENCODE {
        for &(tl_vowel, sh_vowel) in VOWEL_ENCODE {
            if !sh_vowel.ends_with('r') {
                continue;
            }
            for &(tl_coda, sh_coda) in CODA_ENCODE {
                let sh = format!("{sh_init}{sh_vowel}{sh_coda}");
                table
                    .entry(sh)
                    .or_insert_with(|| (tl_init, format!("{tl_vowel}{tl_coda}")));
            }
        }
    }
    table
});

/// Whether ASCII byte `b` (case-insensitive) is one of the 8 Sok-phah
/// non-initial letters (`a, e, i, o, u, q, z, r` — the 7 Pure-V keys plus the
/// dialectal modifier `r`). No Sok-phah syllable ever begins with one of these
/// bytes, so seeing one immediately after a lattice parse's `farthest` offset
/// means no new syllable can start there (that parse survives only if its last
/// syllable grows, e.g. `bidvr` → `bi|dvrh`), so §18 guard (g) backs off.
pub fn is_sh_non_initial_letter(b: u8) -> bool {
    matches!(
        b.to_ascii_lowercase(),
        b'a' | b'e' | b'i' | b'o' | b'u' | b'q' | b'z' | b'r'
    )
}

/// Encode one canonical toneless TL syllable plus optional tone digit (`"1"..="9"` or `""`)
/// into Sok-phah shorthand (`"tsiah", "8"` → `"cqh8"`).
pub fn encode_tl_syllable(canonical_tl_toneless: &str, tone: &str) -> Option<String> {
    let lowered = canonical_tl_toneless.to_lowercase();
    let (init, fin) = split_initial_final(&lowered)?;
    let mut sh = encode_pair(&init, &fin)?;
    sh.push_str(tone);
    Some(sh)
}

/// Decode one Sok-phah syllable (with optional trailing tone digit `'1'..='9'`)
/// into `(canonical_tl_initial, canonical_tl_final, tone_slice)`.
///
/// Covers all canonical `TL_INITIALS × TL_FINALS` pairs minus the 9 dropped
/// Tier-3 dialectal finals (2,066), their 90 dual-accepted medial+packed
/// aliases (`id/is/ic/ud/us`), plus all remaining `(initial, <v>+r literal-r
/// dialectal vowel, coda)` combinations (576 extra pairs → 2,732 total, still
/// 100% uniquely decodable; max length stays 6 bytes, e.g. `werlh8`).
///
/// Checked tone `'4'` or `'8'` on a `-nn` syllable promotes to `-nnh` when
/// that final exists in `SH_DECODE_TABLE` (`D1` Option A: `"hol4"` →
/// `("h", "onnh", "4")`).
pub fn decode_sh_syllable(sh_syllable: &str) -> Option<(&'static str, &'static str, &str)> {
    if sh_syllable.is_empty() || !sh_syllable.is_ascii() {
        return None;
    }
    let (body, tone) = match sh_syllable.as_bytes().last() {
        Some(b @ b'1'..=b'9') => {
            let split = sh_syllable.len() - 1;
            let _ = b;
            (&sh_syllable[..split], &sh_syllable[split..])
        }
        _ => (sh_syllable, ""),
    };
    if body.is_empty() {
        return None;
    }
    let lowered = body.to_ascii_lowercase();
    let (init, fin) = SH_DECODE_TABLE.get(&lowered)?;
    if fin.ends_with("nn") && matches!(tone, "4" | "8") {
        let nnh_key = format!("{lowered}h");
        if let Some((nnh_init, nnh_fin)) = SH_DECODE_TABLE.get(&nnh_key) {
            if nnh_init == init && nnh_fin.ends_with("nnh") {
                return Some((*nnh_init, nnh_fin.as_str(), tone));
            }
        }
    }
    Some((*init, fin.as_str(), tone))
}

/// Per-syllable short alias for a Sok-phah `-nnh` syllable (`D1` Option A):
/// strips the trailing `'h'` after `'l'` (`"holh"` → `Some("hol")`). Safe
/// because `V ∩ C = ∅` and initial `'l'` never precedes `'h'`, so `"lh"` at the
/// end of a valid syllable occurs only on `-nnh` syllables.
pub fn sh_nnh_short_alias(sh_toneless_syllable: &str) -> Option<String> {
    sh_toneless_syllable
        .ends_with("lh")
        .then(|| sh_toneless_syllable[..sh_toneless_syllable.len() - 1].to_owned())
}

/// Dual-accepted medial + packed `-n`/`-ng` alias for a primary
/// diphthong+coda Sok-phah syllable (`D2`/`D5`): maps `"qn" => "id"`,
/// `"qx" => "is"`, `"vx" => "ic"`, `"zn" => "ud"`, `"zx" => "us"` on 3-byte
/// ASCII syllables (e.g. `"wzn"` → `Some("wud")`, `"tvx"` → `Some("tic")`).
pub fn sh_medial_packed_alias(sh_toneless_syllable: &str) -> Option<String> {
    if sh_toneless_syllable.len() != 3 || !sh_toneless_syllable.is_ascii() {
        return None;
    }
    let suffix = match &sh_toneless_syllable[1..] {
        "qn" => "id",
        "qx" => "is",
        "vx" => "ic",
        "zn" => "ud",
        "zx" => "us",
        _ => return None,
    };
    Some(format!("{}{suffix}", &sh_toneless_syllable[..1]))
}

/// Per-syllable alternate Sok-phah spelling: `-nnh` short alias (`l` for `lh`,
/// `D1` Option A) or medial+packed alias (`id/is/ic/ud/us` for `qn/qx/vx/zn/zx`,
/// `D2`/`D5`). Mutually exclusive because `-nnh` ends in `"lh"`.
pub fn sh_syllable_alias(sh_toneless_syllable: &str) -> Option<String> {
    sh_nnh_short_alias(sh_toneless_syllable)
        .or_else(|| sh_medial_packed_alias(sh_toneless_syllable))
}

/// Encode one TL syllable token into `(primary_sh_notone, resolved_tone)`.
///
/// Unmarked syllables default to tone `'4'` on stop codas and `'1'` otherwise.
/// Returns `None` when the token cannot be canonicalized or encoded in Sok-phah.
pub fn encode_tl_token_sh_parts(token: &str) -> Option<(String, String)> {
    let (canonical, tone) = canonicalize_syllable(token)?;
    let (_, fin) = split_initial_final(&canonical)?;
    let resolved_tone = if tone.is_empty() {
        if is_stop_tone(&fin) {
            "4"
        } else {
            "1"
        }
    } else {
        tone.as_str()
    };
    let sh = encode_tl_syllable(&canonical, "")?;
    Some((sh, resolved_tone.to_owned()))
}

/// Emit primary (`lh`, diphthong+coda) and alias (`l`, medial+packed)
/// combinations for a sequence of `(primary_toneless_sh, tone)` syllables.
/// Primary (mask `0`) always comes first; emits all `2^k` combinations when
/// `k <= 3`, or `[primary, all-alias]` when `k > 3` to bound fan-out.
pub fn expand_sh_variants(syllables: &[(&str, &str)]) -> Vec<(String, String, Vec<u32>)> {
    let alias_indices: Vec<(usize, String)> = syllables
        .iter()
        .enumerate()
        .filter_map(|(idx, (sh, _))| sh_syllable_alias(sh).map(|alias| (idx, alias)))
        .collect();
    let masks: Vec<usize> = if alias_indices.is_empty() {
        vec![0]
    } else if alias_indices.len() <= 3 {
        (0..(1usize << alias_indices.len())).collect()
    } else {
        vec![0, (1usize << alias_indices.len()) - 1]
    };

    let mut out = Vec::with_capacity(masks.len());
    for mask in masks {
        let mut sh_num = String::new();
        let mut sh_notone = String::new();
        let mut ends = Vec::with_capacity(syllables.len());
        let mut alias_pos = 0usize;
        for (idx, (sh, tone)) in syllables.iter().enumerate() {
            let body = if alias_indices
                .get(alias_pos)
                .is_some_and(|(a_idx, _)| *a_idx == idx)
            {
                let use_alias = (mask & (1usize << alias_pos)) != 0;
                let chosen = if use_alias {
                    alias_indices[alias_pos].1.as_str()
                } else {
                    *sh
                };
                alias_pos += 1;
                chosen
            } else {
                *sh
            };
            sh_notone.push_str(body);
            sh_num.push_str(body);
            sh_num.push_str(tone);
            ends.push(sh_num.len() as u32);
        }
        out.push((sh_num, sh_notone, ends));
    }
    out
}

/// Encode a canonical TL reading into primary (`lh`, diphthong+coda) and alias
/// (`l`, medial+packed) fused numeric Sok-phah `(sh_num, ends)` variants (`D1` Option A,
/// `D2`/`D5`). Primary comes first; byte offsets are recomputed per variant. Unmarked
/// syllables default to tone `'4'` on stop codas and `'1'` otherwise.
pub fn sh_num_syllable_ends_variants_from_tl(record_tl: &str) -> Option<Vec<(String, Vec<u32>)>> {
    let mut syllables = Vec::new();
    for token in crate::tps::tl_syllable_tokens(record_tl) {
        syllables.push(encode_tl_token_sh_parts(token)?);
    }
    if syllables.is_empty() {
        return None;
    }
    let refs: Vec<(&str, &str)> = syllables
        .iter()
        .map(|(sh, tone)| (sh.as_str(), tone.as_str()))
        .collect();
    Some(
        expand_sh_variants(&refs)
            .into_iter()
            .map(|(sh_num, _, ends)| (sh_num, ends))
            .collect(),
    )
}

/// Encode a canonical TL reading into fused numeric Sok-phah (`sh_num`) plus
/// per-syllable end byte offsets (primary `lh` / diphthong+coda form; see
/// [`sh_num_syllable_ends_variants_from_tl`] for alias variants).
pub fn sh_num_syllable_ends_from_tl(record_tl: &str) -> Option<(String, Vec<u32>)> {
    sh_num_syllable_ends_variants_from_tl(record_tl)?
        .into_iter()
        .next()
}

/// Encode a canonical TL reading into primary (`lh`, diphthong+coda) and alias
/// (`l`, medial+packed) fused toneless Sok-phah variants (`D1` Option A, `D2`/`D5`).
/// Primary comes first.
pub fn sh_notone_variants_from_tl(record_tl: &str) -> Option<Vec<String>> {
    let mut syllables = Vec::new();
    for token in crate::tps::tl_syllable_tokens(record_tl) {
        syllables.push(encode_tl_token_sh_parts(token)?.0);
    }
    if syllables.is_empty() {
        return None;
    }
    let refs: Vec<(&str, &str)> = syllables.iter().map(|sh| (sh.as_str(), "")).collect();
    Some(
        expand_sh_variants(&refs)
            .into_iter()
            .map(|(_, sh_notone, _)| sh_notone)
            .collect(),
    )
}

/// Encode a canonical TL reading into fused toneless Sok-phah (`sh_notone`,
/// primary `lh` / diphthong+coda form; see [`sh_notone_variants_from_tl`] for aliases).
pub fn sh_notone_from_tl(record_tl: &str) -> Option<String> {
    sh_notone_variants_from_tl(record_tl)?.into_iter().next()
}

/// Encode a canonical TL reading into a space-separated, toneless Sok-phah key
/// hint for typing practice. Syllables separated by `-`, `--`, or whitespace
/// become plain space-separated tokens, 1+2 composed vowels use the split
/// (`iau=ig`, `uai=uj`, `ioo=iw`), and dual-accepted syllables (`qn/id`, `qx/is`,
/// `vx/ic`, `zn/ud`, `zx/us`, and `-nnh` `lh/l`) show `primary/alias` via
/// [`sh_syllable_alias`].
pub fn sh_key_hint_from_tl(record_tl: &str) -> Option<String> {
    let mut parts = Vec::new();
    for token in crate::tps::tl_syllable_tokens(record_tl) {
        let (canonical, _) = canonicalize_syllable(token)?;
        let primary = encode_tl_syllable(&canonical, "")?;
        if let Some(alias) = sh_syllable_alias(&primary) {
            parts.push(format!("{primary}/{alias}"));
        } else {
            parts.push(primary);
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// Split a digit-delimited `tl_num` line (same rule as `fst-builder/src/syllables.rs`:
/// ASCII `'1'..='9'` closes each token) and return primary (`lh`, diphthong+coda)
/// plus alias (`l`, medial+packed) `(sh_num, sh_notone)` variants (`D1` Option A, `D2`/`D5`).
pub fn encode_tl_num_line_variants(tl_num: &str) -> Option<Vec<(String, String)>> {
    let mut syllables = Vec::new();
    let mut current = String::new();
    let mut current_has_letter = false;

    for ch in tl_num.chars() {
        if ('1'..='9').contains(&ch) {
            if !current_has_letter {
                return None;
            }
            current.push(ch);
            let (canonical, tone) = canonicalize_syllable(&current)?;
            let encoded_notone = encode_tl_syllable(&canonical, "")?;
            syllables.push((encoded_notone, tone));
            current.clear();
            current_has_letter = false;
        } else {
            if ch.is_alphabetic() {
                current_has_letter = true;
            }
            current.push(ch);
        }
    }
    if !current.is_empty() || syllables.is_empty() {
        return None;
    }
    let refs: Vec<(&str, &str)> = syllables
        .iter()
        .map(|(sh, tone)| (sh.as_str(), tone.as_str()))
        .collect();
    Some(
        expand_sh_variants(&refs)
            .into_iter()
            .map(|(sh_num, sh_notone, _)| (sh_num, sh_notone))
            .collect(),
    )
}

/// Split a digit-delimited `tl_num` line and return the primary `(sh_num, sh_notone)`.
pub fn encode_tl_num_line(tl_num: &str) -> Option<(String, String)> {
    encode_tl_num_line_variants(tl_num)?.into_iter().next()
}

/// Decode a raw Sok-phah buffer (Design X, D7b / D10) into tone-marked TL or POJ.
///
/// Non-alphanumeric separators (`-`, `--`, `' '`, punctuation) pass through
/// verbatim; no hyphens are inserted. Each `[A-Za-z0-9]+` run is parsed by DP
/// over `decode_sh_syllable` spans (respecting the false-toneless-boundary
/// rule before `'1'..='9'`), minimizing `(unparseable_chars, syllable_count, nnh_count)`
/// and breaking ties toward longer earlier syllables (keeping `hzlhi` as `huann-hi`
/// rather than `huannh-i` under `D1` Option A).
pub fn decode_sh_buffer(
    raw: &str,
    output_poj: bool,
    nasal_marker_case_mode: NasalMarkerCaseMode,
) -> String {
    decode_sh_buffer_inner(raw, output_poj, nasal_marker_case_mode, true)
}

fn is_sh_run_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}

fn decode_sh_buffer_inner(
    raw: &str,
    output_poj: bool,
    nasal_marker_case_mode: NasalMarkerCaseMode,
    keep_case: bool,
) -> String {
    let mut out = String::with_capacity(raw.len() + 8);
    let mut idx = 0usize;
    let bytes = raw.as_bytes();
    while idx < bytes.len() {
        let is_alnum = is_sh_run_byte(bytes[idx]);
        let start = idx;
        while idx < bytes.len() && is_sh_run_byte(bytes[idx]) == is_alnum {
            if bytes[idx].is_ascii() {
                idx += 1;
            } else {
                // Non-ASCII runs are never alphanumeric under our ASCII check.
                let ch = raw[idx..].chars().next().unwrap();
                idx += ch.len_utf8();
            }
        }
        let chunk = &raw[start..idx];
        if is_alnum {
            decode_alnum_run(
                chunk,
                output_poj,
                nasal_marker_case_mode,
                keep_case,
                &mut out,
            );
        } else {
            out.push_str(chunk);
        }
    }
    out
}

/// Canonical TL form of a raw Sok-phah buffer for NextWord learning on Design X commits.
/// Parsed syllables are lowercased; unparseable stretches stay verbatim (`"Cqh8"` → `"tsia̍h"`,
/// `"iPhone"` → `"iPhone"`).
pub fn sh_canonical_tl_from_raw(raw: &str) -> String {
    decode_sh_buffer_inner(raw, false, NasalMarkerCaseMode::FollowPreviousLetter, false)
}

/// Recase a canonical TL `roman` string per syllable from a raw Sok-phah segment (D10),
/// using `typed_syllable_walk(InputMode::Sh, ..)` on the alphanumeric-fused raw slice.
/// Returns `None` when the raw slice cannot align to at least one syllable of `canonical_tl`
/// (e.g. a 1-key prefix such as `"C"` for `"tsia̍h"`), letting the caller fall back.
pub fn recase_sh_roman(roman: &str, canonical_tl: &str, raw_seg: &str) -> Option<String> {
    let fused_raw: String = raw_seg
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .collect();
    if fused_raw.is_empty() {
        return None;
    }
    let walk =
        crate::syllable::typed_syllable_walk(crate::InputMode::Sh, &fused_raw, canonical_tl)?;
    if walk.ends.is_empty() {
        return None;
    }
    let run_all_caps = is_run_all_caps(&fused_raw);
    let mut out = String::with_capacity(roman.len());
    let mut syll_idx = 0usize;
    let mut raw_start = 0usize;
    for piece in roman.split_inclusive(['-', ' ']) {
        let has_alpha = piece.chars().any(char::is_alphabetic);
        if !has_alpha {
            out.push_str(piece);
            continue;
        }
        if let Some(&raw_end) = walk.ends.get(syll_idx) {
            if let Some(raw_slice) = fused_raw.get(raw_start..raw_end) {
                let case = sh_syllable_letter_case(raw_slice, run_all_caps);
                out.push_str(&raise_case(piece, case));
            } else {
                out.push_str(piece);
            }
            raw_start = raw_end;
        } else {
            out.push_str(piece);
        }
        syll_idx += 1;
    }
    Some(out)
}

/// Compute D10 `LetterCase` for one raw syllable slice inside a run whose
/// `run_all_caps` says whether the whole run has ≥2 alphabetic chars all uppercase.
pub(crate) fn sh_syllable_letter_case(raw_slice: &str, run_all_caps: bool) -> LetterCase {
    let mut alphas = raw_slice.chars().filter(|c| c.is_alphabetic());
    let Some(first) = alphas.next() else {
        return LetterCase::Lowercased;
    };
    let rest: Vec<char> = alphas.collect();
    if !first.is_uppercase() {
        return LetterCase::Lowercased;
    }
    if rest.is_empty() {
        if run_all_caps {
            LetterCase::CapsLocked
        } else {
            LetterCase::Uppercased
        }
    } else if rest.iter().all(|c| c.is_uppercase()) {
        LetterCase::CapsLocked
    } else {
        LetterCase::Uppercased
    }
}

/// Whether `raw` has at least two alphabetic chars and every one of them is uppercase.
pub(crate) fn is_run_all_caps(raw: &str) -> bool {
    let mut count = 0usize;
    for ch in raw.chars().filter(|c| c.is_alphabetic()) {
        if !ch.is_uppercase() {
            return false;
        }
        count += 1;
    }
    count >= 2
}

/// Max byte length of one encoded Sok-phah syllable: init(1) + vowel(2) + coda(2) + tone(1) = 6.
const MAX_SH_SYLLABLE_BYTES: usize = 6;

fn is_sh_tone_digit(b: u8) -> bool {
    matches!(b, b'1'..=b'9')
}

/// Compute the DP step table for an ASCII alphanumeric Sok-phah run.
///
/// Each entry `next_step[i]` is `Some(end)` when the optimal parse selects
/// syllable `run[i..end]`, or `None` when byte `i` is left unparseable.
/// Minimizes `(unparseable_chars, syllable_count, nnh_count)` while breaking
/// ties toward longer earlier syllables (keeping `hzlhi` as `huann-hi`).
fn dp_sh_alnum_run(run: &str) -> Vec<Option<usize>> {
    let n = run.len();
    let bytes = run.as_bytes();
    // DP cost from offset i to end: (unparseable_chars, syllable_count, nnh_count).
    let mut best_cost = vec![(usize::MAX, usize::MAX, usize::MAX); n + 1];
    // Next step from i: None = raw char at i; Some(end) = decoded syllable run[i..end].
    let mut next_step: Vec<Option<usize>> = vec![None; n];
    best_cost[n] = (0, 0, 0);

    for i in (0..n).rev() {
        let mut best = (
            best_cost[i + 1].0 + 1,
            best_cost[i + 1].1,
            best_cost[i + 1].2,
        );
        let mut choice: Option<usize> = None;

        // Try longest syllable spans first; strict `<` keeps longer earlier syllables on ties.
        let max_end = (i + MAX_SH_SYLLABLE_BYTES).min(n);
        for end in (i + 1..=max_end).rev() {
            let last_is_tone = is_sh_tone_digit(bytes[end - 1]);
            // False-toneless-boundary rule: never cut a toneless syllable right before `1..=9`.
            if !last_is_tone && bytes.get(end).is_some_and(|&b| is_sh_tone_digit(b)) {
                continue;
            }
            if let Some((_, fin, _)) = decode_sh_syllable(&run[i..end]) {
                let nnh = usize::from(fin.ends_with("nnh"));
                let candidate = (
                    best_cost[end].0,
                    best_cost[end].1 + 1,
                    best_cost[end].2 + nnh,
                );
                if candidate < best {
                    best = candidate;
                    choice = Some(end);
                }
            }
        }
        best_cost[i] = best;
        next_step[i] = choice;
    }

    next_step
}

/// Return strictly ascending UTF-8 byte offsets of syllable boundaries inside
/// `raw` for virtual spacing in Sok-phah composing preedit display.
///
/// Shares `dp_sh_alnum_run` with [`decode_sh_buffer`] so visual splits match
/// Design X decoding. Non-alphanumeric separators (`-`, `--`, `' '`, punctuation,
/// non-ASCII) emit no boundaries so explicit separators are never doubled;
/// unparseable stretches stay intact; completed syllables separate cleanly from
/// trailing partials (e.g. `"tj5w"` → `[3]`). All returned offsets lie strictly
/// inside `1..raw.len()`.
pub fn sh_syllable_boundaries(raw: &str) -> Vec<usize> {
    let mut boundaries = Vec::new();
    let mut idx = 0usize;
    let bytes = raw.as_bytes();
    while idx < bytes.len() {
        let is_alnum = is_sh_run_byte(bytes[idx]);
        let start = idx;
        while idx < bytes.len() && is_sh_run_byte(bytes[idx]) == is_alnum {
            if bytes[idx].is_ascii() {
                idx += 1;
            } else {
                let ch = raw[idx..].chars().next().unwrap();
                idx += ch.len_utf8();
            }
        }
        if !is_alnum {
            continue;
        }
        let chunk = &raw[start..idx];
        let next_step = dp_sh_alnum_run(chunk);
        let mut i = 0;
        while i < chunk.len() {
            if let Some(end) = next_step[i] {
                if i > 0 && boundaries.last() != Some(&(start + i)) {
                    boundaries.push(start + i);
                }
                if end < chunk.len() {
                    boundaries.push(start + end);
                }
                i = end;
            } else {
                i += 1;
            }
        }
    }
    boundaries
}

fn decode_alnum_run(
    run: &str,
    output_poj: bool,
    nasal_marker_case_mode: NasalMarkerCaseMode,
    keep_case: bool,
    out: &mut String,
) {
    let n = run.len();
    let bytes = run.as_bytes();
    let next_step = dp_sh_alnum_run(run);

    let run_all_caps = is_run_all_caps(run);
    let mut i = 0;
    while i < n {
        if let Some(end) = next_step[i] {
            let slice = &run[i..end];
            if let Some((init, fin, tone)) = decode_sh_syllable(slice) {
                let rendered = if output_poj {
                    to_poj(init, fin, tone)
                } else {
                    to_tl(init, fin, tone)
                };
                if keep_case {
                    let case = sh_syllable_letter_case(slice, run_all_caps);
                    let recased = raise_case(&rendered, case);
                    let cased = apply_nasal_marker_case(&recased, nasal_marker_case_mode);
                    out.push_str(&cased);
                } else {
                    out.push_str(&rendered);
                }
            }
            i = end;
        } else {
            out.push(bytes[i] as char);
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_table_bijection_zero_collisions() {
        const DROPPED_TIER3_FINALS: &[&str] = &[
            "ee", "eeh", "iri", "irinn", "ie", "iai", "iaih", "oi", "oih",
        ];
        let mut seen: HashMap<String, (&str, &str)> = HashMap::new();
        let mut encoded_count = 0usize;
        for &init in TL_INITIALS.iter() {
            for &fin in TL_FINALS.iter() {
                if is_excluded_nasal_pair(init, fin) || DROPPED_TIER3_FINALS.contains(&fin) {
                    assert!(encode_pair(init, fin).is_none());
                    continue;
                }
                let sh = encode_pair(init, fin)
                    .unwrap_or_else(|| panic!("missing sh encoding for ({init:?}, {fin:?})"));
                if let Some(prev) = seen.insert(sh.clone(), (init, fin)) {
                    panic!("collision on {sh:?}: {prev:?} vs ({init:?}, {fin:?})");
                }
                let decoded = decode_sh_syllable(&sh)
                    .unwrap_or_else(|| panic!("failed to decode {sh:?} for ({init:?}, {fin:?})"));
                assert_eq!(decoded, (init, fin, ""));
                encoded_count += 1;
            }
        }
        // 18 * (124 - 9) = 2070 minus 4 excluded self-doubled nasal pairs: (m,m/mh), (ng,ng/ngh).
        assert_eq!(encoded_count, 2066);
        assert_eq!(decode_sh_syllable("wvx"), Some(("", "iong", "")));
        assert_eq!(decode_sh_syllable("wic"), Some(("", "iong", "")));
        assert_eq!(decode_sh_syllable("gx"), Some(("g", "ng", "")));
        assert_eq!(decode_sh_syllable("wiut"), Some(("", "iut", "")));
        assert_eq!(decode_sh_syllable("wiw"), Some(("", "ioo", "")));
        assert_eq!(decode_sh_syllable("wiwh"), Some(("", "iooh", "")));

        let mut alias_count = 0usize;
        for &(init, sh_init) in INITIAL_ENCODE {
            for (fin, primary_r, alias_r) in [
                ("ian", "qn", "id"),
                ("iang", "qx", "is"),
                ("iong", "vx", "ic"),
                ("uan", "zn", "ud"),
                ("uang", "zx", "us"),
            ] {
                let primary = format!("{sh_init}{primary_r}");
                let alias = format!("{sh_init}{alias_r}");
                assert_eq!(
                    sh_medial_packed_alias(&primary).as_deref(),
                    Some(alias.as_str())
                );
                assert!(
                    !seen.contains_key(&alias),
                    "alias {alias:?} collides with primary {:?}",
                    seen.get(&alias)
                );
                assert_eq!(decode_sh_syllable(&alias), Some((init, fin, "")));
                alias_count += 1;
            }
        }
        assert_eq!(alias_count, 90);
    }

    #[test]
    fn full_decode_table_is_sardinas_patterson_uniquely_decodable() {
        use std::collections::HashSet;

        let codewords: HashSet<&str> = SH_DECODE_TABLE.keys().map(String::as_str).collect();
        let max_len = codewords.iter().map(|c| c.len()).max().unwrap_or(0);
        let mut cur: HashSet<String> = HashSet::new();
        for &c in &codewords {
            for split in 1..c.len() {
                if codewords.contains(&c[..split]) {
                    cur.insert(c[split..].to_owned());
                }
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        while !cur.is_empty() {
            for s in &cur {
                assert!(
                    !codewords.contains(s.as_str()),
                    "Sardinas-Patterson failure: dangling suffix {s:?} is a codeword"
                );
            }
            cur.retain(|s| !seen.contains(s));
            if cur.is_empty() {
                break;
            }
            seen.extend(cur.iter().cloned());
            let mut nxt: HashSet<String> = HashSet::new();
            for s in &cur {
                let upper = s.len().min(max_len);
                for split in 1..upper {
                    if codewords.contains(&s[..split]) {
                        nxt.insert(s[split..].to_owned());
                    }
                }
                for &c in &codewords {
                    if c.len() > s.len() && c.starts_with(s.as_str()) {
                        nxt.insert(c[s.len()..].to_owned());
                    }
                }
            }
            cur = nxt;
        }
    }

    #[test]
    fn packed_closed_finals_round_trip_and_reject_old_spellings() {
        for (tl, tone, expected_sh) in [
            ("lang", "5", "ls5"),
            ("ang", "5", "ws5"),
            ("king", "1", "kn1"),
            ("ing", "1", "wn1"),
            ("kong", "2", "kc2"),
            ("ong", "5", "wc5"),
            ("kan", "1", "kd1"),
            ("an", "1", "wd1"),
            ("kin", "1", "kp1"),
            ("in", "1", "wp1"),
            ("kun", "1", "kt1"),
            ("un", "1", "wt1"),
            // Primary diphthong+coda finals (dual-accepting i/u + d/s/c below).
            ("uan", "5", "wzn5"),
            ("ian", "1", "wqn1"),
            ("iang", "1", "wqx1"),
            ("iong", "7", "wvx7"),
            ("uang", "1", "wzx1"),
            // 0-occurrence literal override keeps t=-un uniquely decodable.
            ("iut", "4", "wiut4"),
        ] {
            assert_eq!(
                encode_tl_syllable(tl, tone).as_deref(),
                Some(expected_sh),
                "encode ({tl}, {tone})"
            );
            let (init, fin, dec_tone) =
                decode_sh_syllable(expected_sh).unwrap_or_else(|| panic!("decode {expected_sh}"));
            assert_eq!(format!("{init}{fin}"), tl, "decode {expected_sh}");
            assert_eq!(dec_tone, tone, "tone {expected_sh}");
        }
        // Dual-accepted medial + packed aliases decode identically.
        for (tl, tone, alias_sh) in [
            ("uan", "5", "wud5"),
            ("ian", "1", "wid1"),
            ("iang", "1", "wis1"),
            ("iong", "7", "wic7"),
            ("uang", "1", "wus1"),
        ] {
            let (init, fin, dec_tone) =
                decode_sh_syllable(alias_sh).unwrap_or_else(|| panic!("decode {alias_sh}"));
            assert_eq!(format!("{init}{fin}"), tl, "decode alias {alias_sh}");
            assert_eq!(dec_tone, tone, "tone alias {alias_sh}");
        }
        assert_eq!(
            encode_tl_num_line_variants("tai5uan5"),
            Some(vec![
                ("tj5wzn5".into(), "tjwzn".into()),
                ("tj5wud5".into(), "tjwud".into()),
            ])
        );
        assert_eq!(
            sh_num_syllable_ends_variants_from_tl("tâi-uân"),
            Some(vec![
                ("tj5wzn5".into(), vec![3, 7]),
                ("tj5wud5".into(), vec![3, 7]),
            ])
        );
        assert_eq!(
            sh_notone_variants_from_tl("tâi-uân"),
            Some(vec!["tjwzn".into(), "tjwud".into()])
        );
        for old in [
            "lav", "kov", "kan", "kin", "kun", "kiv", "kqv", "kxv", "kzv", "wqu", "wzi", "wft",
        ] {
            assert_eq!(decode_sh_syllable(old), None, "old spelling {old}");
        }
    }

    #[test]
    fn bare_zero_initial_and_doubled_nasals_are_rejected() {
        assert_eq!(decode_sh_syllable("a"), None);
        assert_eq!(decode_sh_syllable(";a"), None);
        assert_eq!(decode_sh_syllable("mm"), None);
        assert_eq!(decode_sh_syllable("vx"), None);
        assert_eq!(decode_sh_syllable("vv"), Some(("ng", "io", "")));
        assert_eq!(decode_sh_syllable("xx"), Some(("tsh", "ng", "")));
        assert_eq!(decode_sh_syllable("wa"), Some(("", "a", "")));
    }

    #[test]
    fn locked_encoding_examples_round_trip() {
        let cases = [
            // D1 Option A: -nnh = lh (primary) + l short alias
            ("honnh", "4", "holh4"),
            // D2/D4: 3A syllabic nasals (mandatory `w` zero-initial; `x` = -ng)
            ("m", "7", "wm7"),
            ("mh", "4", "wmh4"),
            ("ng", "5", "wx5"),
            ("ngh", "8", "wxh8"),
            ("hm", "1", "hm1"),
            ("tng", "7", "tx7"),
            ("mng", "5", "mx5"),
            ("tshng", "1", "xx1"),
            // D2 primary diphthong+coda + `v` = io
            ("io", "1", "wv1"),
            ("ian", "1", "wqn1"),
            ("iang", "1", "wqx1"),
            ("iong", "7", "wvx7"),
            ("uan", "5", "wzn5"),
            ("uang", "1", "wzx1"),
            // D3: 1+2 composed vowels + 5 literal-r <v>+r dialectals
            ("iau", "2", "wig2"),
            ("uai", "3", "wuj3"),
            ("ioo", "1", "wiw1"),
            ("iooh", "4", "wiwh4"),
            ("nioo", "5", "niw5"),
            ("ir", "1", "wir1"),
            ("er", "5", "wer5"),
            ("or", "2", "wor2"),
            ("ior", "7", "wvr7"),
            ("ere", "3", "wbr3"),
            // D5: core examples
            ("tai", "5", "tj5"),
            ("gi", "2", "gi2"),
            ("tsiah", "8", "cqh8"),
            ("gua", "2", "gz2"),
            ("tshiu", "2", "xf2"),
            ("phoo", "2", "fw2"),
            ("khui", "1", "dy1"),
            ("thau", "5", "yg5"),
            ("bue", "2", "bb2"),
        ];
        for (tl, tone, expected_sh) in cases {
            assert_eq!(
                encode_tl_syllable(tl, tone).as_deref(),
                Some(expected_sh),
                "encode ({tl}, {tone})"
            );
            let (init, fin, dec_tone) =
                decode_sh_syllable(expected_sh).unwrap_or_else(|| panic!("decode {expected_sh}"));
            assert_eq!(format!("{init}{fin}"), tl, "decode {expected_sh}");
            assert_eq!(dec_tone, tone, "tone {expected_sh}");
        }
        for dropped in ["wwr", "wwr1", "war", "wur", "wqr", "wjr", "wyr", "siwm"] {
            assert_eq!(decode_sh_syllable(dropped), None, "dropped {dropped}");
        }
    }

    #[test]
    fn encode_tl_num_line_handles_non_ascii_and_rejects_bad_lines() {
        assert_eq!(
            encode_tl_num_line("tai5gi2"),
            Some(("tj5gi2".into(), "tjgi".into()))
        );
        assert_eq!(
            encode_tl_num_line("so\u{0358}3choa7"),
            Some(("sw3cz7".into(), "swcz".into()))
        );
        assert_eq!(
            encode_tl_num_line("pe\u{207f}5"),
            Some(("pel5".into(), "pel".into()))
        );
        assert_eq!(encode_tl_num_line("tai"), None);
        assert_eq!(encode_tl_num_line("5tai"), None);
    }

    #[test]
    fn sh_num_syllable_ends_and_notone() {
        assert_eq!(
            sh_num_syllable_ends_from_tl("tâi-gí"),
            Some(("tj5gi2".into(), vec![3, 6]))
        );
        assert_eq!(
            sh_num_syllable_ends_from_tl("tsia̍h-pn̄g"),
            Some(("cqh8px7".into(), vec![4, 7]))
        );
        // Unmarked stop coda defaults to tone 4; open defaults to tone 1.
        assert_eq!(
            sh_num_syllable_ends_from_tl("ah-kau"),
            Some(("wah4kg1".into(), vec![4, 7]))
        );
        assert_eq!(sh_notone_from_tl("tâi-gí"), Some("tjgi".into()));
        assert_eq!(sh_notone_from_tl(""), None);
    }

    #[test]
    fn decode_sh_buffer_design_x_and_recasing() {
        let follow = NasalMarkerCaseMode::FollowPreviousLetter;
        let lower = NasalMarkerCaseMode::AlwaysLowercase;
        assert_eq!(decode_sh_buffer("fik5", false, follow), "phîk");
        assert_eq!(decode_sh_buffer("fik5", true, follow), "phêk");
        assert_eq!(decode_sh_buffer("tj5-fik5", false, follow), "tâi-phîk");
        assert_eq!(decode_sh_buffer("tj5-fik5", true, follow), "tâi-phêk");
        assert_eq!(decode_sh_buffer("code", false, follow), "tsokhe");
        assert_eq!(decode_sh_buffer("face", false, follow), "phatse");
        assert_eq!(decode_sh_buffer("java", false, follow), "janga");
        assert_eq!(decode_sh_buffer("hkr", false, follow), "hkr");
        assert_eq!(decode_sh_buffer("st", false, follow), "sun");
        // D10 recasing
        assert_eq!(decode_sh_buffer("Cqh8", false, follow), "Tsia̍h");
        assert_eq!(decode_sh_buffer("Cqh8", true, follow), "Chia̍h");
        assert_eq!(decode_sh_buffer("CQH8", false, follow), "TSIA̍H");
        assert_eq!(decode_sh_buffer("CQH8", true, follow), "CHIA̍H");
        assert_eq!(decode_sh_buffer("Tj5-Wzn5", false, follow), "Tâi-Uân");
        assert_eq!(decode_sh_buffer("Tj5-Wud5", false, follow), "Tâi-Uân");
        assert_eq!(decode_sh_buffer("Wq", false, follow), "Ia");
        assert_eq!(decode_sh_buffer("WQH4", false, follow), "IAH");
        assert_eq!(decode_sh_buffer("wa", false, follow), "a");
        assert_eq!(decode_sh_buffer("wm7", false, follow), "m\u{0304}");
        assert_eq!(decode_sh_buffer("tj5wzn5", false, follow), "tâiuân");
        assert_eq!(decode_sh_buffer("tj5wud5", false, follow), "tâiuân");
        assert_eq!(decode_sh_buffer("WA", false, follow), "A");
        // Nasal marker case in POJ Caps Lock follows nasal_marker_case_mode
        assert_eq!(decode_sh_buffer("SAL", true, follow), "SA\u{1d3a}");
        assert_eq!(decode_sh_buffer("SAL", true, lower), "SA\u{207f}");
        // sh_canonical_tl_from_raw lowercases parsed syllables, leaves unparseable verbatim
        assert_eq!(sh_canonical_tl_from_raw("Cqh8"), "tsia̍h");
        assert_eq!(sh_canonical_tl_from_raw("CQH8"), "tsia̍h");
        assert_eq!(sh_canonical_tl_from_raw("Tj5-Wzn5"), "tâi-uân");
        assert_eq!(sh_canonical_tl_from_raw("Tj5-Wud5"), "tâi-uân");
        assert_eq!(sh_canonical_tl_from_raw("hkr"), "hkr");
        // recase_sh_roman handles D10 per-syllable recasing (primary and medial+packed alias)
        assert_eq!(
            recase_sh_roman("tâi-uân", "tâi-uân", "Tjwzn").as_deref(),
            Some("Tâi-uân")
        );
        assert_eq!(
            recase_sh_roman("tâi-uân", "tâi-uân", "TjWzn").as_deref(),
            Some("Tâi-Uân")
        );
        assert_eq!(
            recase_sh_roman("tâi-uân", "tâi-uân", "TJWZN").as_deref(),
            Some("TÂI-UÂN")
        );
        assert_eq!(
            recase_sh_roman("tâi-uân", "tâi-uân", "Tjwud").as_deref(),
            Some("Tâi-uân")
        );
        assert_eq!(
            recase_sh_roman("tâi-uân", "tâi-uân", "TjWud").as_deref(),
            Some("Tâi-Uân")
        );
        assert_eq!(
            recase_sh_roman("tâi-uân", "tâi-uân", "TJWUD").as_deref(),
            Some("TÂI-UÂN")
        );
        assert_eq!(recase_sh_roman("tsia̍h", "tsia̍h", "C"), None);
    }

    #[test]
    fn nnh_option_a_lh_primary_l_alias_and_dp_tie_break() {
        assert_eq!(decode_sh_syllable("hol"), Some(("h", "onn", "")));
        assert_eq!(decode_sh_syllable("hol4"), Some(("h", "onnh", "4")));
        assert_eq!(decode_sh_syllable("hol8"), Some(("h", "onnh", "8")));
        assert_eq!(decode_sh_syllable("holh"), Some(("h", "onnh", "")));
        assert_eq!(decode_sh_syllable("holh4"), Some(("h", "onnh", "4")));
        assert_eq!(decode_sh_syllable("holh8"), Some(("h", "onnh", "8")));
        assert_eq!(decode_sh_syllable("hol5"), Some(("h", "onn", "5")));

        let follow = NasalMarkerCaseMode::FollowPreviousLetter;
        assert_eq!(decode_sh_buffer("hol", false, follow), "honn");
        assert_eq!(decode_sh_buffer("hol4", false, follow), "honnh");
        assert_eq!(decode_sh_buffer("hol8", false, follow), "ho\u{030d}nnh");
        assert_eq!(decode_sh_buffer("holh", false, follow), "honnh");
        assert_eq!(decode_sh_buffer("holh4", false, follow), "honnh");
        assert_eq!(decode_sh_buffer("holh8", false, follow), "ho\u{030d}nnh");
        assert_eq!(decode_sh_buffer("hzlhi", true, follow), "hoa\u{207f}hi");
        assert_eq!(decode_sh_buffer("sqlhb", true, follow), "sia\u{207f}hoe");
        assert_eq!(decode_sh_buffer("HzlHi", false, follow), "HuannHi");
        assert_eq!(decode_sh_buffer("delhyam", false, follow), "khennhtham");

        assert_eq!(sh_nnh_short_alias("holh"), Some("hol".into()));
        assert_eq!(sh_nnh_short_alias("hol"), None);

        assert_eq!(
            encode_tl_num_line_variants("honnh4"),
            Some(vec![
                ("holh4".into(), "holh".into()),
                ("hol4".into(), "hol".into()),
            ])
        );
        assert_eq!(
            encode_tl_num_line_variants("khennh8khennh8"),
            Some(vec![
                ("delh8delh8".into(), "delhdelh".into()),
                ("del8delh8".into(), "deldelh".into()),
                ("delh8del8".into(), "delhdel".into()),
                ("del8del8".into(), "deldel".into()),
            ])
        );
        assert_eq!(
            encode_tl_num_line_variants("tai5gi2"),
            Some(vec![("tj5gi2".into(), "tjgi".into())])
        );

        assert_eq!(
            sh_num_syllable_ends_variants_from_tl("honnh"),
            Some(vec![("holh4".into(), vec![5]), ("hol4".into(), vec![4]),])
        );
        assert_eq!(
            sh_num_syllable_ends_variants_from_tl("khe\u{030d}nnh-khe\u{030d}nnh"),
            Some(vec![
                ("delh8delh8".into(), vec![5, 10]),
                ("del8delh8".into(), vec![4, 9]),
                ("delh8del8".into(), vec![5, 9]),
                ("del8del8".into(), vec![4, 8]),
            ])
        );
        assert_eq!(
            sh_notone_variants_from_tl("huann-hí"),
            Some(vec!["hzlhi".into()])
        );
        assert_eq!(
            sh_notone_variants_from_tl("honnh"),
            Some(vec!["holh".into(), "hol".into()])
        );
    }

    #[test]
    fn dialectal_r_vowels_decode_all_codas_without_collisions() {
        assert_eq!(SH_DECODE_TABLE.len(), 2732);
        for &(tl_init, sh_init) in INITIAL_ENCODE {
            for &(tl_vowel, sh_vowel) in VOWEL_ENCODE {
                if !sh_vowel.ends_with('r') {
                    continue;
                }
                for &(tl_coda, sh_coda) in CODA_ENCODE {
                    let sh = format!("{sh_init}{sh_vowel}{sh_coda}");
                    let expected_fin = format!("{tl_vowel}{tl_coda}");
                    assert_eq!(
                        decode_sh_syllable(&sh),
                        Some((tl_init, expected_fin.as_str(), "")),
                        "decode {sh}"
                    );
                }
            }
        }

        for (raw, expected_tl, expected_poj) in [
            ("kern5", "k\u{00ea}rn", "k\u{00ea}rn"),
            ("kerx5", "k\u{00ea}rng", "k\u{00ea}rng"),
            ("kerl5", "k\u{00ea}rnn", "k\u{00ea}r\u{207f}"),
            ("kerl4", "kernnh", "ker\u{207f}h"),
            ("kerl8", "ke\u{030d}rnnh", "ke\u{030d}r\u{207f}h"),
            ("kerlhi", "kernnhi", "ker\u{207f}hi"),
            ("korp4", "korp", "korp"),
            ("korp8", "ko\u{030d}rp", "ko\u{030d}rp"),
            ("korx2", "k\u{00f3}rng", "k\u{00f3}rng"),
            ("hvrn7", "hi\u{014d}rn", "hi\u{014d}rn"),
            ("niw5", "ni\u{00f4}o", "ni\u{00f4}\u{0358}"),
            ("hiwh8", "hio\u{030d}oh", "hio\u{030d}\u{0358}h"),
            ("siwmsi", "simsi", "simsi"),
            ("siwm7si7", "sim\u{0304}s\u{012b}", "sim\u{0304}s\u{012b}"),
            ("kbrl2", "ker\u{00e9}nn", "ker\u{00e9}\u{207f}"),
            ("kbrn5", "ker\u{00ea}n", "ker\u{00ea}n"),
        ] {
            let follow = NasalMarkerCaseMode::FollowPreviousLetter;
            assert_eq!(
                decode_sh_buffer(raw, false, follow),
                expected_tl,
                "TL {raw}"
            );
            assert_eq!(
                decode_sh_buffer(raw, true, follow),
                expected_poj,
                "POJ {raw}"
            );
        }
        assert_eq!(sh_syllable_boundaries("siwm"), vec![2]);
        assert_eq!(sh_syllable_boundaries("siwmsi"), vec![2, 4]);
    }

    #[test]
    fn sh_syllable_boundaries_split_runs_and_respect_separators() {
        let cases: &[(&str, &[usize])] = &[
            ("", &[]),
            ("t", &[]),
            ("tj", &[]),
            ("tj5", &[]),
            ("tj5w", &[3]),
            ("tj5wz", &[3]),
            ("tj5wzn5", &[3]),
            ("tj5wzn5gi2", &[3, 7]),
            ("tj5wud5", &[3]),
            ("hzlhi", &[3]),
            ("tj5-wzn5", &[]),
            ("tj5-wzn5gi2", &[8]),
            ("tj5 wzn5", &[]),
            ("hkr", &[]),
            ("5tj5", &[1]),
            ("tj5rrwzn5", &[3, 5]),
            ("tj55", &[3]),
            ("tj5kbr", &[3]),
            ("Tj5Wzn5", &[3]),
            ("siwm", &[2]),
            ("siwmsi", &[2, 4]),
        ];
        for &(raw, expected) in cases {
            assert_eq!(sh_syllable_boundaries(raw), expected, "raw={raw:?}");
        }
    }

    #[test]
    fn sh_key_hint_from_tl_formats_toneless_space_separated_hints_with_aliases() {
        for (tl, expected) in [
            ("tâi-uân", "tj wzn/wud"),
            ("liáu-āu", "lig wg"),
            ("kuāi-á", "kuj wa"),
            ("siàu-liân", "sig lqn/lid"),
            ("sian-senn", "sqn/sid sel"),
            ("siang-hong", "sqx/sis hc"),
            ("kòo-hiong", "kw hvx/hic"),
            ("kuang", "kzx/kus"),
            ("siong-kuan", "svx/sic kzn/kud"),
            ("tńg--lâi", "tx lj"),
            ("hōo--guá", "hw gz"),
            ("bô--khì", "bo di"),
            ("tò--khì", "to di"),
            ("tshut-lâi", "xut lj"),
            ("sim-kuann", "sim kzl"),
            ("tshin-tshiūnn", "xp xfl"),
            ("án-ne", "wd ne"),
            ("honnh", "holh/hol"),
            ("sin-niôo", "sp niw"),
        ] {
            assert_eq!(
                sh_key_hint_from_tl(tl).as_deref(),
                Some(expected),
                "tl={tl}"
            );
        }
        assert_eq!(sh_key_hint_from_tl("kêe"), None);
        assert_eq!(sh_key_hint_from_tl(""), None);
    }

    #[test]
    fn non_initial_letters_are_exact_complement_of_initial_encode() {
        let initial_bytes: std::collections::HashSet<u8> = INITIAL_ENCODE
            .iter()
            .map(|&(_, sh)| {
                assert_eq!(sh.len(), 1);
                sh.as_bytes()[0]
            })
            .collect();
        for b in b'a'..=b'z' {
            let expected = !initial_bytes.contains(&b);
            assert_eq!(
                is_sh_non_initial_letter(b),
                expected,
                "lowercase {:?}",
                b as char
            );
            assert_eq!(
                is_sh_non_initial_letter(b.to_ascii_uppercase()),
                expected,
                "uppercase {:?}",
                b.to_ascii_uppercase() as char
            );
        }
        for b in *b"05- " {
            assert!(!is_sh_non_initial_letter(b), "non-letter {:?}", b as char);
        }
    }
}
