//! TPS / Zhuyin conversion — ported from `taigi-converter/src/zhuyin.js`.
//! The Zhuyin lookup tables and TPS punctuation map live in this module
//! because TPS is the only domain that owns them: this file consumes
//! all six tables and `tps_adjust` consumes the two tone tables. Keeping
//! them next to their primary consumer keeps `tables.rs` focused on
//! cross-module shared data (TL / tone diacritics).

use crate::tables::{TL_FINALS, TL_INITIALS};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{HashMap, HashSet};

// Lookup tables — ported 1:1 from `taigi-converter/src/zhuyin.js`. Order is
// significant: longer keys appear first so `tsh` matches before `t`.

pub(crate) const ZHUYIN_INITIALS: &[(&str, &str)] = &[
    ("tshi", "\u{3111}\u{3127}"),
    ("tsi", "\u{3110}\u{3127}"),
    ("tsh", "\u{3118}"),
    ("ph", "\u{3106}"),
    ("th", "\u{310a}"),
    ("ts", "\u{3117}"),
    ("si", "\u{3112}\u{3127}"),
    ("ji", "\u{31a2}\u{3127}"),
    ("kh", "\u{310e}"),
    ("ng", "\u{312b}"),
    ("p", "\u{3105}"),
    ("m", "\u{3107}"),
    ("b", "\u{31a0}"),
    ("t", "\u{3109}"),
    ("n", "\u{310b}"),
    ("l", "\u{310c}"),
    ("s", "\u{3119}"),
    ("j", "\u{31a1}"),
    ("k", "\u{310d}"),
    ("g", "\u{31a3}"),
    ("h", "\u{310f}"),
];

pub(crate) const ZHUYIN_VOWELS: &[(&str, &str)] = &[
    ("ainn", "\u{31ae}"),
    ("aunn", "\u{31af}"),
    ("ann", "\u{31a9}"),
    ("enn", "\u{31a5}"),
    ("inn", "\u{31aa}"),
    ("onn", "\u{31a7}"),
    ("unn", "\u{31ab}"),
    ("ang", "\u{3124}"),
    ("ong", "\u{31b2}"),
    ("eng", "\u{311d}\u{3125}"),
    ("oo", "\u{31a6}"),
    ("ee", "\u{311d}"),
    ("er", "\u{311c}"),
    // `or` defaults to ㄛ at runtime; this ㄜ entry is the toggle-ON form
    // selected by `to_zhuyin(_, _, or_maps_to_er = true)`.
    ("or", "\u{311c}"),
    ("ir", "\u{31a8}"),
    ("ai", "\u{311e}"),
    ("au", "\u{3120}"),
    ("am", "\u{31b0}"),
    ("an", "\u{3122}"),
    ("om", "\u{31b1}"),
    ("ng", "\u{31ad}"),
    ("a", "\u{311a}"),
    ("e", "\u{31a4}"),
    ("i", "\u{3127}"),
    ("o", "\u{311b}"),
    ("u", "\u{3128}"),
    ("m", "\u{31ac}"),
    ("n", "\u{3123}"),
];

pub(crate) const ZHUYIN_TONES: &[(&str, &str)] = &[
    ("1", " "),
    ("2", "\u{02cb}"),
    ("3", "\u{02ea}"),
    ("p4", "\u{31b4}"),
    ("t4", "\u{31b5}"),
    ("k4", "\u{31bb}"),
    ("h4", "\u{31b7}"),
    ("5", "\u{02ca}"),
    ("6", "\u{02c7}"),
    ("7", "\u{02eb}"),
    ("p8", "\u{31b4}\u{0307}"),
    ("t8", "\u{31b5}\u{0307}"),
    ("k8", "\u{31bb}\u{0307}"),
    ("h8", "\u{31b7}\u{0307}"),
    ("8", "\u{0307}"),
    ("9", "\u{02c6}"),
];

pub(crate) const ZHUYIN_TONES_ENCODE_SAFE: &[(&str, &str)] = &[
    ("1", " "),
    ("2", "\u{02cb}"),
    ("3", "\u{02ea}"),
    ("p4", "\u{31b4}"),
    ("t4", "\u{31b5}"),
    ("k4", "\u{31bb}"),
    ("h4", "\u{31b7}"),
    ("5", "\u{02ca}"),
    ("6", "\u{02c7}"),
    ("7", "\u{02eb}"),
    ("p8", "\u{31b4}\u{02d9}"),
    ("t8", "\u{31b5}\u{02d9}"),
    ("k8", "\u{31bb}\u{02d9}"),
    ("h8", "\u{31b7}\u{02d9}"),
    ("8", "\u{02d9}"),
    ("9", "\u{02c6}"),
];

/// The TPS neutral-tone mark (`--` → `˙` U+02D9, written before the syllable): Unicode's
/// Bopomofo light tone, as taigi-converter `zhuyin.js` writes it (reference §5.5). Display
/// only: with `encode_safe = false` (every display caller) tone 8 renders as U+0307 over the
/// coda, so a `˙` in display text is neutral. A typed `˙` that did not follow a stop coda stays
/// in the raw preedit as typed and looks the same; display text is never re-parsed.
pub(crate) const TPS_NEUTRAL_MARK: &str = "\u{02d9}";

const PUNCTUATION_CHARS: &[&str] = &[
    "\u{ff0e}", "\u{300c}", "\u{300d}", "\u{ff0c}", "\u{3002}", "\u{ff1f}", "--", ",", ".", "?",
    "\"",
];

const PUNCTUATION_PAIRS: &[(&str, &str)] = &[
    ("\u{3002}", ". "),
    ("\u{3002}", "."),
    ("\u{300c}", "\""),
    ("\u{300d}", "\""),
    ("\u{ff0c}", ", "),
    ("\u{ff0c}", ","),
    ("\u{ff1f}", "? "),
    ("\u{ff1f}", "?"),
    ("\u{ff0e}", "\u{00b7} "),
    ("\u{ff0e}", "\u{00b7}"),
];

static ZHUYIN_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new("[\u{3100}-\u{312f}\u{31a0}-\u{31bf}]").unwrap());

// Reverse-direction tables (TPS → TL). Built once at first use; `from_zhuyin`
// previously rebuilt these on every call (~150 String allocations per syllable).
static REV_INITIALS: Lazy<Vec<(&'static str, &'static str)>> = Lazy::new(|| {
    let mut rev: Vec<(&'static str, &'static str)> = ZHUYIN_INITIALS
        .iter()
        .map(|(tl, tps)| (*tps, *tl))
        .collect();
    rev.extend([
        ("\u{3110}", "ts"),
        ("\u{3111}", "tsh"),
        ("\u{3112}", "s"),
        ("\u{31a2}", "j"),
    ]);
    rev.sort_by_key(|entry| std::cmp::Reverse(entry.0.len()));
    rev
});

static REV_VOWELS: Lazy<Vec<(&'static str, &'static str)>> = Lazy::new(|| {
    let mut rev: Vec<(&'static str, &'static str)> =
        ZHUYIN_VOWELS.iter().map(|(tl, tps)| (*tps, *tl)).collect();
    rev.push(("\u{311d}\u{31ad}", "eng"));
    rev.push(("\u{3125}", "ng"));
    rev.sort_by_key(|entry| std::cmp::Reverse(entry.0.len()));
    rev
});

static REV_TONES: Lazy<Vec<(&'static str, &'static str)>> = Lazy::new(|| {
    let mut map: HashMap<&'static str, &'static str> = HashMap::new();
    for table in [ZHUYIN_TONES, ZHUYIN_TONES_ENCODE_SAFE] {
        for (tl, tps) in table {
            map.entry(*tps).or_insert(*tl);
        }
    }
    let mut entries: Vec<(&'static str, &'static str)> = map.into_iter().collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.0.len()));
    entries
});

pub(crate) fn is_zhuyin(text: &str) -> bool {
    ZHUYIN_RE.is_match(text)
}

/// True when `ch` lies in the Bopomofo (U+3100–U+312F) or Bopomofo
/// Extended (U+31A0–U+31BF) block — the same range `ZHUYIN_RE` scans.
/// Single-`char` companion to `is_zhuyin` for callers that walk a
/// stream char-by-char (the composing TPS syllabifier) and must not
/// allocate a `&str` per code point.
pub fn is_tps_char(ch: char) -> bool {
    matches!(ch, '\u{3100}'..='\u{312f}' | '\u{31a0}'..='\u{31bf}')
}

/// Standalone TPS tone marks: `\u{02c6}` ˆ tone-9, `\u{02c7}` ˇ tone-6,
/// `\u{02ca}` ́ tone-5, `\u{02cb}` ̀ tone-2, `\u{02d9}` ˙ encode-safe
/// tone-8 dot, `\u{02ea}` ˪ tone-3, `\u{02eb}` ˫ tone-7, `\u{0307}`
/// combining dot for tone-8. Stop codas (`\u{31b4-7,b}`) are part of the
/// toneless syllable body, not tone marks proper — tone-4 stop syllables
/// carry no trailing mark, tone-8 stops carry a trailing dot.
///
/// v3.5.9 D / C-3b — public so `composing::shadow::strip_tones_for_mode`
/// and `lexicon::continuous::matches_continuous_tps_toneless_key` can
/// reuse the single canonical set. Pre-C-3b this was private with an
/// `is_tps_tone_mark_pub` thunk re-export; simplifier-flagged
/// triple-naming collapsed to one public symbol.
pub fn is_tps_tone_mark(ch: char) -> bool {
    matches!(
        ch,
        '\u{02c6}'
            | '\u{02c7}'
            | '\u{02ca}'
            | '\u{02cb}'
            | '\u{02d9}'
            | '\u{02ea}'
            | '\u{02eb}'
            | '\u{0307}'
    )
}

/// The numeric tone a standalone TPS tone mark writes (`ˋ` → `'2'`, `˙` /
/// `U+0307` → `'8'`), read back from `ZHUYIN_TONES`; `None` for any other
/// char. Only a row encoding the mark alone matches — the coda-carrying
/// `p4` / `p8` rows hold a final plus a mark, and tone 1's space is a
/// separator, not a mark.
pub fn tps_tone_mark_number(mark: char) -> Option<char> {
    let mark = normalize_tps_lookup_scalar(mark);
    if !is_tps_tone_mark(mark) {
        return None;
    }
    ZHUYIN_TONES
        .iter()
        .find(|(_, encoded)| encoded.chars().eq(std::iter::once(mark)))
        .and_then(|(tone, _)| tone.chars().next())
}

/// Fold a duplicate-encoded TPS glyph onto the one the tables use: `U+31B3`
/// ㆳ (BOPOMOFO LETTER INNN) is the same symbol as `U+31AA` ㆪ (`inn`) —
/// Unicode encodes nasalized `i` twice, once per writing direction
/// (L2/18-052; `docs/phonetics/tps-auto-correct-rules.md`). The tables and
/// the build pipeline emit only ㆪ, so any raw TPS text a lookup reads must
/// fold ㆳ first. Both are 3 bytes in UTF-8, so the fold is byte-length
/// preserving and offset maps over the raw buffer stay valid. Every other
/// char passes through.
pub fn fold_tps_glyph_alias(ch: char) -> char {
    if ch == '\u{31b3}' {
        '\u{31aa}'
    } else {
        ch
    }
}

/// Canonicalize a single raw-input TPS scalar for a `tps:` key:
/// [`fold_tps_glyph_alias`], plus the tone-8 dot — platform keyboards type
/// the standalone modifier-letter dot `U+02D9` (˙), but the build pipeline
/// stores tone-8 as the combining dot above `U+0307` in every `tps:<tps_num>`
/// FST key (see `ZHUYIN_TONES` vs `ZHUYIN_TONES_ENCODE_SAFE`), so map
/// `U+02D9 → U+0307`. Every other char (including the already-combining
/// `U+0307`) passes through.
///
/// Char-level shared source for the key-shaping sites that build a `tps:` key
/// from raw buffer input: `KeyFamily::search_key` (Tab3 search),
/// `custom_search` (custom-dictionary keys), and `composing::shadow`
/// (continuous explicit-tone key). The continuous syllabifier probe
/// (`composing::syllabifier::tps`) applies the same `U+02D9 → U+0307`
/// substitution inline at the string level (allocating only when the buffer
/// contains `U+02D9`) — same mapping, kept separate for that hot-path's
/// allocation tuning; the glyph alias reaches it already folded by the
/// composing shadow.
pub fn normalize_tps_lookup_scalar(ch: char) -> char {
    if ch == '\u{02d9}' {
        '\u{0307}'
    } else {
        fold_tps_glyph_alias(ch)
    }
}

static VALID_TPS_SYLLABLE_BODIES: Lazy<HashSet<String>> = Lazy::new(|| {
    let mut set = HashSet::new();
    for &initial in TL_INITIALS.iter() {
        for &final_str in TL_FINALS.iter() {
            let tone = if crate::syllable::is_stop_tone(final_str) {
                "4"
            } else {
                "1"
            };
            let numeric = format!("{initial}{final_str}{tone}");
            let primary = tps_notone_from_numeric_token(&numeric);
            if !primary.is_empty() {
                let variant = tps_notone_or_variant(&primary);
                if !variant.is_empty() {
                    set.insert(variant);
                }
                set.insert(primary);
            }
        }
    }
    set
});

/// True when `token` is a single phonotactically valid canonical TPS syllable
/// (toneless or carrying one trailing TPS tone mark).
///
/// Backed by `VALID_TPS_SYLLABLE_BODIES`, derived from the authoritative
/// `TL_INITIALS × TL_FINALS` tables via `tps_notone_from_numeric_token` plus
/// its `ㄜ → ㄛ` dialect variant ([`tps_notone_or_variant`]), with duplicate
/// `ㆳ` folded onto `ㆪ` ([`fold_tps_glyph_alias`]).
///
/// - Do **not** implement via `is_valid_syllable(&from_zhuyin(token))`:
///   `from_zhuyin` concatenates consecutive `REV_VOWELS` tokens into one
///   romanized string, which falsely accepts 2-syllable TPS bodies such as
///   `ㄉㄚㄧ` (`ta` + `i` → `"tai"`, whereas 1-syllable `tai` is `ㄉㄞ`),
///   `ㄉㄚㄨ` (`ta` + `u`), `ㄍㄚㆬ` (`ka` + `m` → `"kam"`, whereas 1-syllable
///   `kam` is `ㄍㆰ`), and `ㄍㄚㄥ` (`ka` + `ng` → `"kang"`, whereas 1-syllable
///   `kang` is `ㄍㄤ`).
/// - Do **not** fold §35 ambiguity (`fold_tps_ambiguity`) into the table:
///   keeping canonical TPS syllable bodies ensures explicit 2-syllable
///   sequences like Shift-converted `ㆬㄞ` (`毋愛` `m̄-ài`) or `ㄌㄧㆭ`
///   (`李黃` `lí-n̂g`) are recognized as multi-syllable, while non-canonical
///   §35 single-syllable bodies (e.g. interior edge `ㆵㄨㄢ˫` after Rule 2-2
///   `ㄉ → ㆵ`, or auto-correct-off `ㄇ˫` / `ㄍㄚㄉ˙`) safely take the
///   toneless key + `TonePin::TpsTyped`, which `TpsKeyPattern` expands and
///   `TonePin` filters to the exact typed tone.
pub fn is_valid_tps_syllable(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let body = match token.chars().next_back() {
        Some(last) if is_tps_tone_mark(last) => &token[..token.len() - last.len_utf8()],
        _ => token,
    };
    if body.is_empty() {
        return false;
    }
    if body.contains('\u{31b3}') {
        let folded: String = body.chars().map(fold_tps_glyph_alias).collect();
        VALID_TPS_SYLLABLE_BODIES.contains(folded.as_str())
    } else {
        VALID_TPS_SYLLABLE_BODIES.contains(body)
    }
}

/// Split a TPS syllable token into `(canonical_toneless, tone_mark)`.
///
/// Mirrors [`crate::canonicalize_syllable`] (TL) and
/// [`crate::canonicalize_poj_syllable`] (POJ) for the TPS family of
/// `syllables.fst`. The input is one TPS syllable already produced by
/// the dictionary build pipeline (`convert(_, "tl", "zhuyin")`), so
/// the phonotactic validity is guaranteed upstream by the TL CSV;
/// this function only:
///
/// 1. rejects empty or non-Bopomofo inputs,
/// 2. rejects any non-Bopomofo / non-tone-mark char in the body,
/// 3. rejects internal tone marks (only the trailing char may be a
///    tone — e.g. `ㄅˋˊ` is rejected),
/// 4. splits the trailing tone mark off if present,
/// 5. returns the toneless TPS body + the tone mark (empty for
///    tone-1).
///
/// Returns `None` on any of the above rejection conditions.
pub fn canonicalize_tps_syllable(token: &str) -> Option<(String, String)> {
    if token.is_empty() {
        return None;
    }
    let chars: Vec<char> = token.chars().collect();
    let first = *chars.first()?;
    if !is_tps_char(first) {
        return None;
    }
    let last = *chars.last()?;
    let body_end = if is_tps_tone_mark(last) {
        chars.len() - 1
    } else {
        chars.len()
    };
    if body_end == 0 {
        return None;
    }
    // Body chars must all be Bopomofo — no ASCII letter / digit / stray
    // tone marks inside. The trailing tone (if any) was already split
    // off above.
    for ch in &chars[..body_end] {
        if !is_tps_char(*ch) {
            return None;
        }
    }
    let tone_len = if body_end < chars.len() {
        last.len_utf8()
    } else {
        0
    };
    let toneless_len = token.len() - tone_len;
    let toneless = &token[..toneless_len];
    let tone = &token[toneless_len..];
    Some((toneless.to_string(), tone.to_string()))
}

/// v3.5.9 D / C-3b — runtime mirror of the build pipeline chain
/// `dictionary/build/merge_csv.py:251-265`:
///   `tps_num   = concat( convert_tl_to_tps_strict(tok) for tok in tl.split([-,ws]) )`
///   `tps_notone = remove_tps_tone(tps_num)  # strip the 8 tone marks + hyphens + whitespace`
///
/// Used by `lexicon::continuous::matches_continuous_tps_toneless_key` to
/// derive the expected `tps_notone` surface from a dictionary record's
/// `tl` field at runtime, so a continuous-input `tps:<body>` walker key
/// can be rejected when the FST hit is actually a `tps_abbrev` collision
/// (the same shape of guard B-2 added for `tl:` and `poj:`).
///
/// Per-syllable: TL tokens are split on `-` and whitespace (mirrors the
/// Python `re.split(r"[-\s]+", tl)`), each token is converted via
/// [`crate::to_tone_number`] to numeric-tone form (the Node bridge accepts
/// diacritic input but our Rust [`to_zhuyin`] expects numeric), passed to
/// [`to_zhuyin`] with `encode_safe = false` + `or_maps_to_er = true`
/// (the Node bridge default — `convert_tl_to_tps_strict` builds the
/// primary `tps_notone` column with this toggle), then tone marks +
/// hyphen + whitespace dropped via [`is_tps_tone_mark`] + the
/// `_TPS_TONE_AND_SEP_RE` regex equivalent. The resulting tokens
/// concatenate fused (no separator), exactly what `merge_csv.py`'s
/// `"".join(tps_per_syllable)` produces.
///
/// Encoding-only — no phonotactic gating — same posture as the POJ analog
/// (`KeyFamily::Poj.toneless_face`, `key_family.rs`): the
/// build pipeline does not gate, gating here would silently reject any
/// legitimate dictionary row whose TL shape the Rust port misses but the
/// Node bridge accepts. The non-golden parity test
/// `engine/lexicon/tests/tps_notone_parity.rs` pins runtime derivation
/// against `dictionary/output/dictionary.csv` row-for-row (C-5 scope) so
/// drift is caught loud.
pub fn tps_notone_from_tl(record_tl: &str) -> String {
    tps_notone_collecting(record_tl, None)
}

/// [`tps_notone_from_tl`] plus the byte offset each syllable ENDS at in the
/// returned string. Sibling of [`crate::tl_num_syllable_ends_from_tl`]; a
/// caller measuring how far a typed prefix reaches into a reading needs the
/// boundaries, not the syllables themselves.
pub fn tps_notone_syllable_ends_from_tl(record_tl: &str) -> (String, Vec<u32>) {
    let mut ends = Vec::new();
    let notone = tps_notone_collecting(record_tl, Some(&mut ends));
    (notone, ends)
}

fn tps_notone_collecting(record_tl: &str, mut ends: Option<&mut Vec<u32>>) -> String {
    let mut out = String::with_capacity(record_tl.len() * 3);
    for token in tl_syllable_tokens(record_tl) {
        let numeric = crate::api::to_tone_number(token);
        // `or_maps_to_er = true` matches the build pipeline default. The
        // build chain calls `convert_tl_to_tps_strict` (Node bridge with
        // its `or_maps_to_er` default ON), which emits ㄜ for both TL
        // `er` and `or` tokens — i.e. the `tps_notone` column in
        // `dictionary.csv` always carries the er-glyph form. The
        // separate `tps_notone_var` column (built by C-3a's
        // `apply_or_dialect_variant`) carries the ㄛ alternate; this
        // runtime helper produces only the primary `tps_notone` form
        // because the guard compares against that column.
        let before = out.len();
        out.push_str(&tps_notone_from_numeric_token(&numeric));
        if out.len() != before {
            if let Some(ends) = ends.as_deref_mut() {
                ends.push(out.len() as u32);
            }
        }
    }
    out
}

/// The TL syllable tokens of a record reading. Splits on the three
/// separators the build pipeline treats as syllable boundaries (ASCII
/// hyphen, space, tab) and drops the empty runs a neutral-tone `--` produces.
/// Single source for every per-token TPS derivation below.
pub(crate) fn tl_syllable_tokens(record_tl: &str) -> impl Iterator<Item = &str> {
    record_tl
        .split(TL_SYLLABLE_SEPARATORS)
        .filter(|t| !t.is_empty())
}

/// The three separators the build pipeline treats as syllable boundaries
/// in a record reading — one definition for the tokenizer above and the
/// khinsiann-flag walk (`crate::syllable::tl_syllable_khinsiann_flags`),
/// so the two can never disagree on what a boundary is.
pub(crate) const TL_SYLLABLE_SEPARATORS: [char; 3] = ['-', ' ', '\t'];

/// One numeric-tone TL token → its fused TPS notone surface.
///
/// `_TPS_TONE_AND_SEP_RE` in `dictionary/common/notone.py:43` strips not
/// only the 8 tone marks but ALSO ASCII hyphen + any whitespace.
/// [`to_zhuyin`] for tone-1 inputs emits a trailing space marker; without
/// the whitespace strip the runtime derivation gains a stray ` `
/// (U+0020) that the build pipeline's `tps_notone` column does not have.
/// Match the regex exactly to keep runtime ↔ build pipeline byte-identical.
fn tps_notone_from_numeric_token(numeric_token: &str) -> String {
    to_zhuyin(numeric_token, false, true)
        .chars()
        .filter(|&ch| !is_tps_tone_mark(ch) && ch != '-' && !ch.is_whitespace())
        .collect()
}

/// A3 (§41) / §17 case 4 — the numeric tone of the TL syllable ending
/// exactly at each of `ends` (ascending byte offsets into `notone_body`),
/// in ONE walk of `record_tl`, or `None` when any end is 0, lands
/// mid-syllable, runs past the reading, or the reading's surface up to it
/// is not `notone_body`'s. `notone_body` may run past the last end — a
/// partial-prefix extension's matched key does.
///
/// This is the alignment primitive the space-pinned tone filter needs: a
/// TPS keyboard space closes the syllable the user just typed, so the
/// candidate is only eligible when its reading has a boundary at that
/// same point AND the syllable ending there carries the tone the space
/// means (1 for an open rime, 4 for a stop coda — the two tones TPS
/// writes with no mark). Callers own the tone predicate; this fn only
/// answers "which syllable does each close end on, and what is its tone".
///
/// Accepts the C-3a or→er dialect variant of the accumulated prefix for
/// the same reason `matches_continuous_tps_toneless_key` does: a user
/// typing the ㄛ form reaches the row through `tps_notone_var`, so a
/// primary-only comparison would reject a legitimate hit.
pub fn tps_notone_boundary_tones(
    record_tl: &str,
    notone_body: &str,
    ends: impl IntoIterator<Item = usize>,
) -> Option<Vec<char>> {
    let mut ends = ends.into_iter().peekable();
    let mut tones = Vec::new();
    let mut accumulated = String::with_capacity(notone_body.len());
    let mut tokens = tl_syllable_tokens(record_tl);
    while let Some(&end) = ends.peek() {
        if end == 0 {
            return None;
        }
        let numeric = crate::api::to_tone_number(tokens.next()?);
        let tone = numeric.chars().next_back().filter(char::is_ascii_digit)?;
        accumulated.push_str(&tps_notone_from_numeric_token(&numeric));
        if accumulated.len() < end {
            continue;
        }
        let typed = notone_body.get(..end)?;
        let variant = tps_notone_or_variant(&accumulated);
        if accumulated != typed && (variant.is_empty() || variant != typed) {
            return None;
        }
        tones.push(tone);
        ends.next();
    }
    Some(tones)
}

fn is_tps_oral_vowel(ch: char) -> bool {
    matches!(
        ch,
        '\u{3127}' // ㄧ
            | '\u{3128}' // ㄨ
            | '\u{31a8}' // ㆨ
            | '\u{311a}' // ㄚ
            | '\u{311b}' // ㄛ
            | '\u{311c}' // ㄜ
            | '\u{311d}' // ㄝ
            | '\u{311e}' // ㄞ
            | '\u{31a4}' // ㆤ
            | '\u{3120}' // ㄠ
            | '\u{31a6}' // ㆦ
    )
}

/// v3.5.9 D / C-3b — runtime mirror of
/// `dictionary/common/notone.py::apply_or_dialect_variant`. Returns the
/// `or_maps_to_er = false` variant of a primary TPS notone surface by
/// substituting every ㄜ (U+311C) with ㄛ (U+311B). Returns an empty
/// string when the input has no ㄜ (callers skip a redundant variant
/// emit per build pipeline behavior).
///
/// Why this lives here at runtime: the C-3a build pipeline dual-emits
/// `tps:<tps_notone>` AND `tps:<tps_notone_var>` per row whose primary
/// form contains ㄜ. The continuous-input toneless guard
/// (`lexicon::matches_continuous_tps_toneless_key`) must therefore
/// accept BOTH forms — otherwise a user typing the ㄛ form (e.g.
/// `ㄉㄛ` for TL `tor`/`tór`) hits the FST via `tps_notone_var` but
/// the guard's primary-only derivation rejects it as an
/// abbrev-collision. Codex post-impl BLOCK 2026-05-25.
pub fn tps_notone_or_variant(notone: &str) -> String {
    if !notone.contains('\u{311c}') {
        return String::new();
    }
    notone.replace('\u{311c}', "\u{311b}")
}

/// v3.6.1 R3 — TPS num (tone-marked, fused) sibling of [`tps_notone_from_tl`].
/// Per-token TL → numeric → [`to_zhuyin`], KEEPING the tone marks and dropping
/// only hyphen + whitespace so the fused form matches a TPS continuous input
/// that carries tone marks. Used as the `tps:num` custom-dictionary search key.
pub fn tps_num_from_tl(record_tl: &str) -> String {
    tps_num_collecting(record_tl, None)
}

/// [`tps_num_from_tl`] plus per-syllable end offsets — the tone-marked sibling
/// of [`tps_notone_syllable_ends_from_tl`], same contract.
pub fn tps_num_syllable_ends_from_tl(record_tl: &str) -> (String, Vec<u32>) {
    let mut ends = Vec::new();
    let num = tps_num_collecting(record_tl, Some(&mut ends));
    (num, ends)
}

fn tps_num_collecting(record_tl: &str, mut ends: Option<&mut Vec<u32>>) -> String {
    let mut out = String::with_capacity(record_tl.len() * 3);
    for token in tl_syllable_tokens(record_tl) {
        let numeric = crate::api::to_tone_number(token);
        let tps = to_zhuyin(&numeric, false, true);
        let before = out.len();
        for ch in tps.chars() {
            if ch == '-' || ch.is_whitespace() {
                continue;
            }
            out.push(ch);
        }
        if out.len() != before {
            if let Some(ends) = ends.as_deref_mut() {
                ends.push(out.len() as u32);
            }
        }
    }
    out
}

static VALID_TPS_SYLLABLE_CHUNK_FOLDS: Lazy<HashSet<String>> = Lazy::new(|| {
    VALID_TPS_SYLLABLE_BODIES
        .iter()
        .map(|body| crate::tps_ambiguity::fold_tps_ambiguity(body))
        .collect()
});

/// True when any §35 dual-form reading of `token` (including `reads_as_tps_eng`
/// and `ㆳ` → `ㆪ`) is a single phonotactically valid TPS syllable.
///
/// Used by TPS boundary-abbreviation parsing so auto-correct-off phonetic
/// chunks (`ㄧㄋ`, `ㄧㄍ`, `ㄍㄧㄅ`, `ㄅㆤㄥ`, `ㆤㄥ`) are never treated as
/// multi-syllable abbreviation clusters.
pub fn is_valid_tps_syllable_chunk(token: &str) -> bool {
    if token.is_empty() {
        return false;
    }
    let body = match token.chars().next_back() {
        Some(last) if is_tps_tone_mark(last) => &token[..token.len() - last.len_utf8()],
        _ => token,
    };
    if body.is_empty() {
        return false;
    }
    let folded = if body.contains('\u{31b3}') {
        let aliased: String = body.chars().map(fold_tps_glyph_alias).collect();
        crate::tps_ambiguity::fold_tps_ambiguity(&aliased)
    } else {
        crate::tps_ambiguity::fold_tps_ambiguity(body)
    };
    VALID_TPS_SYLLABLE_CHUNK_FOLDS.contains(&folded)
}

/// Number of non-empty TL syllable tokens [`matches_tps_abbrev_chunks`] walks
/// in `tl_reading`, computed without allocating or converting to TPS.
pub fn tps_syllable_count(tl_reading: &str) -> usize {
    tl_syllable_tokens(tl_reading).count()
}

/// Match `tl_reading`'s per-syllable leading TPS glyphs sequentially against
/// `(expected, single_unit)` chunks without heap allocation for canonical TL
/// syllables:
/// - `single_unit == true`: `expected` must hold exactly 1 char and consumes 1
///   syllable.
/// - `single_unit == false`: `expected` must hold `>= 2` chars and consumes
///   that many contiguous syllables.
///
/// Matches each glyph under §35 dual-form ambiguity (without
/// [`crate::tps_ambiguity::reads_as_tps_eng`]), folds `ㆳ` → `ㆪ`, and accepts
/// either the reading's primary `tps_abbrev` (all `ㄜ`) or, when it holds any
/// `'ㄜ'` leading glyph, its `tps_notone_or_variant` (all `ㄛ`).
///
/// Before consuming chunk `i > 0`, calls `on_boundary(i - 1, next_syll_idx)`
/// and aborts with `None` if it returns `false`. Returns
/// `Some(total_syllables)` when every chunk matched and all syllables of
/// `tl_reading` were consumed.
pub fn matches_tps_abbrev_chunks<'a>(
    tl_reading: &str,
    chunks: impl IntoIterator<Item = (&'a str, bool)>,
    mut on_boundary: impl FnMut(usize, usize) -> bool,
) -> Option<usize> {
    let mut syllables = tl_syllable_tokens(tl_reading);
    let mut syll_idx = 0usize;
    let mut primary_ok = true;
    let mut variant_ok = true;
    let mut has_er = false;

    for (chunk_idx, (expected, single_unit)) in chunks.into_iter().enumerate() {
        if chunk_idx > 0 && !on_boundary(chunk_idx - 1, syll_idx) {
            return None;
        }
        let expected_len = expected.chars().count();
        if (single_unit && expected_len != 1) || (!single_unit && expected_len < 2) {
            return None;
        }
        for expected_ch in expected.chars() {
            let syllable = syllables.next()?;
            let glyph = tps_syllable_leading_glyph(syllable)?;
            if glyph == 'ㄜ' {
                has_er = true;
            }
            primary_ok &= crate::tps_ambiguity::tps_glyph_ambiguity_eq(glyph, expected_ch);
            let var_glyph = if glyph == 'ㄜ' { 'ㄛ' } else { glyph };
            variant_ok &= crate::tps_ambiguity::tps_glyph_ambiguity_eq(var_glyph, expected_ch);
            if !primary_ok && !variant_ok {
                return None;
            }
            syll_idx += 1;
        }
    }

    (syllables.next().is_none() && (primary_ok || (has_er && variant_ok))).then_some(syll_idx)
}

fn starts_with_zhuyin_vowel(s: &str) -> bool {
    ZHUYIN_VOWELS.iter().any(|(tl, _)| s.starts_with(tl))
}

fn tps_syllable_leading_glyph_slow(syllable: &str) -> Option<char> {
    let numeric = crate::api::to_tone_number(syllable);
    let tps = to_zhuyin(&numeric, false, true);
    tps.chars()
        .find(|&c| c != '-' && !c.is_whitespace() && !is_tps_tone_mark(c))
}

fn tps_syllable_leading_glyph(syllable: &str) -> Option<char> {
    let mut ascii = [0u8; 32];
    let mut len = 0usize;
    let mut saw_digit = false;
    let mut saw_mark = false;
    let mut tone_digit: Option<u8> = None;
    for raw_ch in syllable.chars() {
        for lower_ch in raw_ch.to_lowercase() {
            if lower_ch.is_ascii() {
                if lower_ch.is_ascii_alphabetic() {
                    if saw_digit || len == ascii.len() {
                        return tps_syllable_leading_glyph_slow(syllable);
                    }
                    ascii[len] = lower_ch as u8;
                    len += 1;
                } else if lower_ch.is_ascii_digit() {
                    if len == 0 || saw_mark || saw_digit {
                        return tps_syllable_leading_glyph_slow(syllable);
                    }
                    saw_digit = true;
                    tone_digit = Some(lower_ch as u8);
                } else {
                    return tps_syllable_leading_glyph_slow(syllable);
                }
            } else {
                let mut fallback = false;
                unicode_normalization::char::decompose_canonical(lower_ch, |ch| {
                    if fallback {
                        return;
                    }
                    if crate::is_combining_tone_mark(ch) {
                        if len == 0 || saw_mark || saw_digit {
                            fallback = true;
                        } else {
                            saw_mark = true;
                            tone_digit = Some(if ch == '\u{030d}' { b'8' } else { b'2' });
                        }
                        return;
                    }
                    if ch.is_ascii_alphabetic() && !saw_digit && len < ascii.len() {
                        ascii[len] = ch as u8;
                        len += 1;
                    } else {
                        fallback = true;
                    }
                });
                if fallback {
                    return tps_syllable_leading_glyph_slow(syllable);
                }
            }
        }
    }
    if len == 0 {
        return tps_syllable_leading_glyph_slow(syllable);
    }
    let letters = std::str::from_utf8(&ascii[..len]).ok()?;
    for &(tl, tps) in ZHUYIN_INITIALS {
        if let Some(rest) = letters.strip_prefix(tl) {
            if tl.ends_with('i') && rest.starts_with('r') {
                continue;
            }
            let first = tps.chars().next()?;
            if first == '\u{3107}' && !starts_with_zhuyin_vowel(rest) {
                return Some('\u{31ac}');
            }
            if first == '\u{312b}' && !starts_with_zhuyin_vowel(rest) {
                return Some('\u{31ad}');
            }
            return Some(first);
        }
    }
    for &(tl, tps) in ZHUYIN_VOWELS {
        if let Some(mut rem) = letters.strip_prefix(tl) {
            let first = tps.chars().next()?;
            if first == '\u{311b}' {
                if matches!(letters, "op" | "ot" | "ok") {
                    let o_dot = match letters {
                        "op" | "ok" => matches!(tone_digit, None | Some(b'4' | b'8')),
                        "ot" => matches!(tone_digit, Some(b'4' | b'8')),
                        _ => false,
                    };
                    return Some(if o_dot { '\u{31a6}' } else { '\u{311b}' });
                }
                while let Some((_, next_rem)) = ZHUYIN_VOWELS
                    .iter()
                    .find_map(|&(v, _)| rem.strip_prefix(v).map(|r| (v, r)))
                {
                    rem = next_rem;
                }
                if rem.starts_with(['p', 't', 'k']) {
                    return tps_syllable_leading_glyph_slow(syllable);
                }
            }
            return Some(first);
        }
    }
    tps_syllable_leading_glyph_slow(syllable)
}

/// v3.6.1 R3 — TPS abbrev mirror of build pipeline
/// `dictionary/common/abbrev.py::extract_tps_abbrev`. First Bopomofo glyph
/// (leading initial / vowel) per TL syllable; "" for fewer than 2 syllables.
/// Used as the `tps:abbrev` custom-dictionary search key.
pub fn tps_abbrev_from_tl(record_tl: &str) -> String {
    let syllables: Vec<&str> = tl_syllable_tokens(record_tl).collect();
    if syllables.len() < 2 {
        return String::new();
    }
    let mut out = String::new();
    for syllable in syllables {
        match tps_syllable_leading_glyph(syllable) {
            Some(glyph) => out.push(glyph),
            None => return String::new(),
        }
    }
    out
}

/// Convert a single TL token (with tone digit) to TPS.
///
/// - `encode_safe = true` substitutes `\u{02d9}` for `\u{0307}` so TPS
///   round-trips through systems that strip combining marks.
/// - `or_maps_to_er = false` (default) renders the vowel `or` as ㄛ
///   (`\u{311b}`); `true` renders it as ㄜ (`\u{311c}`), matching the iOS
///   `orMapsToER` toggle. Override is per-token (only applied when the
///   matched vowel slot is exactly `"or"`); other vowels are unaffected.
///
/// Single-token: caller pre-splits multi-token TL on `[-\s]+`. v3.5.9 D /
/// C-5 widened to `pub` so lexicon parity tests + composing golden
/// fixtures can emit per-syllable tone-marked TPS samples without going
/// through `api::tl_numeric_to_tps`'s multi-token join.
pub fn to_zhuyin(text: &str, encode_safe: bool, or_maps_to_er: bool) -> String {
    let mut remaining: String = text.to_lowercase();
    let mut pre_punct = String::new();
    let mut consonant = String::new();
    let mut vowel = String::new();
    let mut tone = String::new();

    loop {
        let mut matched = false;
        for punct in PUNCTUATION_CHARS {
            if remaining.starts_with(punct) {
                pre_punct.push_str(punct);
                remaining = remaining[punct.len()..].to_string();
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }

    for (tl, tps) in ZHUYIN_INITIALS {
        if remaining.starts_with(tl) {
            // The palatalized sibilant/affricate initials (`tsi`/`tshi`/`si`/
            // `ji`, all ending in the medial `i` → ㄧ) must NOT match when the
            // `i` is actually the head of the `ir` [ɨ] central vowel — i.e. the
            // next char is `r` (`tsir`/`sir`/`tshir`/`jir`). Taking the
            // palatalized form there strands `r` as residue and the `ir` final
            // never forms (the build pipeline then drops the row's `tps_num`).
            // Fall through to the bare initial (`ts`/`tsh`/`s`/`j`) so `ir`
            // matches. `r` is not a TL initial, so `<sibilant>i` + `r` is
            // unambiguously the `ir` vowel. Mirrors `taigi-converter/src/zhuyin.js`.
            if tl.ends_with('i') && remaining[tl.len()..].starts_with('r') {
                continue;
            }
            consonant.push_str(tps);
            remaining = remaining[tl.len()..].to_string();
            break;
        }
    }

    loop {
        let mut matched = false;
        for (tl, tps) in ZHUYIN_VOWELS {
            if remaining.starts_with(tl) {
                // Per-token override: when toggle is OFF, the vowel `or`
                // renders as ㄛ (matches iOS default). With toggle ON, fall
                // through to the table value (ㄜ).
                let effective_tps: &str = if *tl == "or" && !or_maps_to_er {
                    "\u{311b}"
                } else {
                    tps
                };
                vowel.push_str(effective_tps);
                remaining = remaining[tl.len()..].to_string();
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }

    let tone_table: &[(&str, &str)] = if encode_safe {
        ZHUYIN_TONES_ENCODE_SAFE
    } else {
        ZHUYIN_TONES
    };
    for (tl, tps) in tone_table {
        if remaining.starts_with(tl) {
            tone.push_str(tps);
            remaining = remaining[tl.len()..].to_string();
            break;
        }
    }

    // Idiosyncratic TPS adjustments — see zhuyin.js:173-185.
    if vowel.is_empty() && consonant == "\u{3107}" {
        vowel = "\u{31ac}".to_string();
        consonant.clear();
    }
    if vowel.is_empty() && consonant == "\u{312b}" {
        vowel = "\u{31ad}".to_string();
        consonant.clear();
    }
    if vowel == "\u{3125}" && consonant.is_empty() {
        vowel = "\u{31ad}".to_string();
    }
    let cv = format!("{consonant}{vowel}");
    if vowel.ends_with('\u{31ad}') && cv.chars().rev().nth(1).is_some_and(is_tps_oral_vowel) {
        vowel.pop();
        vowel.push('\u{3125}');
    }
    if consonant.ends_with('\u{3127}') && vowel == "\u{3123}\u{3123}" {
        consonant.pop();
        vowel = "\u{31aa}".to_string();
    }
    if vowel.contains('\u{311b}') && !tone.is_empty() {
        if let Some(first) = tone.chars().next() {
            if "\u{31b4}\u{31b5}\u{31bb}".contains(first) {
                vowel = vowel.replace('\u{311b}', "\u{31a6}");
            }
        }
    }

    let mut result = format!("{pre_punct}{consonant}{vowel}{tone}{remaining}");

    loop {
        let mut matched = false;
        for (tps_punct, tl_punct) in PUNCTUATION_PAIRS {
            if result.contains(tl_punct) {
                result = result.replace(tl_punct, tps_punct);
                matched = true;
                break;
            }
        }
        if !matched {
            break;
        }
    }

    result.replace("--", TPS_NEUTRAL_MARK)
}

/// Convert a TPS string to a TL tone-numbered string. Mirrors `fromZhuyin` in
/// `zhuyin.js`: a syllable-initial `˙` (U+02D9, when no initial or vowel
/// precedes it) emits the neutral-tone marker `--`, while a syllable-final `˙`
/// is consumed by `REV_TONES` as tone 8. Word segmentation is **not**
/// performed here — that is the segmenter's job, which belongs with the Lexicon
/// slice.
pub fn from_zhuyin(text: &str) -> String {
    let rev_punct = [
        ("\u{3002}", "."),
        ("\u{300c}", "\""),
        ("\u{300d}", "\""),
        ("\u{ff0c}", ","),
        ("\u{ff1f}", "?"),
        ("\u{ff0e}", "\u{00b7}"),
    ];
    let mut input: String = text.chars().map(fold_tps_glyph_alias).collect();
    for (tps, ascii) in rev_punct {
        input = input.replace(tps, ascii);
    }

    let mut parts: Vec<Part> = Vec::new();
    let mut remaining = input;
    let mut initial = String::new();
    let mut vowel = String::new();

    while !remaining.is_empty() {
        let mut matched = false;

        if initial.is_empty() && vowel.is_empty() && remaining.starts_with(TPS_NEUTRAL_MARK) {
            remaining = remaining[TPS_NEUTRAL_MARK.len()..].to_string();
            parts.push(Part::Neutral);
            continue;
        }

        for (tps, tl) in REV_TONES.iter() {
            if remaining.starts_with(*tps) {
                remaining = remaining[tps.len()..].to_string();
                if !initial.is_empty() || !vowel.is_empty() {
                    let mut syl = format!("{initial}{vowel}");
                    if initial == "m" && vowel == "m" {
                        syl = "m".to_string();
                    }
                    if syl.contains("oo") && is_pt_or_k_stop(tl) {
                        syl = syl.replacen("oo", "o", 1);
                    }
                    parts.push(Part::Syllable(format!("{syl}{tl}")));
                }
                initial.clear();
                vowel.clear();
                matched = true;
                break;
            }
        }
        if matched {
            continue;
        }

        if initial.is_empty() && vowel.is_empty() {
            for (tps, tl) in REV_INITIALS.iter() {
                if remaining.starts_with(*tps) {
                    initial = (*tl).to_string();
                    remaining = remaining[tps.len()..].to_string();
                    matched = true;
                    break;
                }
            }
            if matched {
                continue;
            }
        }

        for (tps, tl) in REV_VOWELS.iter() {
            if remaining.starts_with(*tps) {
                vowel.push_str(tl);
                remaining = remaining[tps.len()..].to_string();
                matched = true;
                break;
            }
        }
        if matched {
            continue;
        }

        if !initial.is_empty() || !vowel.is_empty() {
            let mut syl = format!("{initial}{vowel}");
            if initial == "m" && vowel == "m" {
                syl = "m".to_string();
            }
            parts.push(Part::Syllable(syl));
            initial.clear();
            vowel.clear();
        }
        if let Some(c) = remaining.chars().next() {
            parts.push(Part::Other(c));
            remaining = remaining[c.len_utf8()..].to_string();
        }
    }

    if !initial.is_empty() || !vowel.is_empty() {
        let mut syl = format!("{initial}{vowel}");
        if initial == "m" && vowel == "m" {
            syl = "m".to_string();
        }
        parts.push(Part::Syllable(syl));
    }

    let mut out = String::new();
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            if let (Part::Syllable(_), Part::Syllable(_)) = (&parts[i - 1], part) {
                out.push('-');
            }
        }
        match part {
            Part::Syllable(s) => out.push_str(s),
            Part::Neutral => out.push_str("--"),
            Part::Other(c) => out.push(*c),
        }
    }
    out
}

enum Part {
    Syllable(String),
    Neutral,
    Other(char),
}

fn is_pt_or_k_stop(tl: &str) -> bool {
    matches!(tl, "p4" | "t4" | "k4" | "p8" | "t8" | "k8")
}

#[cfg(test)]
mod tests {
    /// [`tps_notone_boundary_tones`] for the single close at the end of
    /// `notone_prefix`.
    fn tps_notone_prefix_boundary_tone(record_tl: &str, notone_prefix: &str) -> Option<char> {
        tps_notone_boundary_tones(record_tl, notone_prefix, [notone_prefix.len()])?
            .first()
            .copied()
    }

    // A3 (§41) — `tps_notone_prefix_boundary_tone` unit pins. Traces:
    //   "si"    → to_tone_number "si1"    → notone ㄒㄧ,   tone 1 (open rime, unmarked)
    //   "sī"    → to_tone_number "si7"    → notone ㄒㄧ,   tone 7 (marked)
    //   "tsit"  → to_tone_number "tsit4"  → notone ㄐㄧㆵ, tone 4 (stop coda, unmarked)
    //   "tsi̍t"  → to_tone_number "tsit8"  → notone ㄐㄧㆵ, tone 8 (same coda + dot)
    #[test]
    fn boundary_tone_reports_unmarked_open_rime_as_tone_one() {
        assert_eq!(tps_notone_prefix_boundary_tone("si", "ㄒㄧ"), Some('1'));
    }

    #[test]
    fn boundary_tone_reports_marked_syllable_tone() {
        assert_eq!(tps_notone_prefix_boundary_tone("sī", "ㄒㄧ"), Some('7'));
        assert_eq!(tps_notone_prefix_boundary_tone("sí", "ㄒㄧ"), Some('2'));
    }

    #[test]
    fn boundary_tone_separates_stop_coda_tone_four_from_tone_eight() {
        // The 這 (tsit4) vs 一 (tsit8) split the bug report hit: identical
        // notone surface, different tone.
        assert_eq!(tps_notone_prefix_boundary_tone("tsit", "ㄐㄧㆵ"), Some('4'));
        assert_eq!(tps_notone_prefix_boundary_tone("tsi̍t", "ㄐㄧㆵ"), Some('8'));
    }

    #[test]
    fn boundary_tone_walks_to_the_syllable_the_prefix_ends_on() {
        // 交代 kau1-tài: a prefix ending on the FIRST syllable reports that
        // syllable's tone (1), the full body reports the last one (3).
        let first = tps_notone_from_tl("kau");
        let full = tps_notone_from_tl("kau-tài");
        assert_eq!(
            tps_notone_prefix_boundary_tone("kau-tài", &first),
            Some('1')
        );
        assert_eq!(tps_notone_prefix_boundary_tone("kau-tài", &full), Some('3'));
    }

    #[test]
    fn boundary_tone_rejects_a_prefix_that_ends_mid_syllable() {
        // ㄍ alone is half of ㄍㄠ — no syllable boundary lands there, so the
        // reading is not eligible for a pin at that point.
        assert_eq!(tps_notone_prefix_boundary_tone("kau-tài", "ㄍ"), None);
    }

    #[test]
    fn boundary_tone_rejects_a_prefix_longer_than_the_reading() {
        let longer = format!("{}{}", tps_notone_from_tl("kau-tài"), "ㄒㄧ");
        assert_eq!(tps_notone_prefix_boundary_tone("kau-tài", &longer), None);
    }

    #[test]
    fn boundary_tone_rejects_an_empty_prefix() {
        assert_eq!(tps_notone_prefix_boundary_tone("si", ""), None);
    }

    #[test]
    fn boundary_tone_accepts_the_or_dialect_variant_surface() {
        // C-3a: a row whose primary notone carries ㄜ is reachable through
        // the ㄛ variant key, so the boundary walk must accept both.
        let primary = tps_notone_from_tl("ter");
        let variant = tps_notone_or_variant(&primary);
        if !variant.is_empty() {
            assert_eq!(
                tps_notone_prefix_boundary_tone("ter", &variant),
                tps_notone_prefix_boundary_tone("ter", &primary),
            );
        }
    }

    // trace: tāi-uân → `ㄉㄞ` (6, tone 7) + `ㄨㄢ` (12, tone 5); the body
    // may run past the last end; 0, mid-syllable, past-the-reading and a
    // body that is not the reading's surface are rejects.
    #[test]
    fn boundary_tones_reads_every_end_in_one_walk() {
        assert_eq!(
            tps_notone_boundary_tones("tāi-uân", "ㄉㄞㄨㄢ", [6, 12]),
            Some(vec!['7', '5'])
        );
        assert_eq!(
            tps_notone_boundary_tones("tāi-uân", "ㄉㄞㄨㄢㄒㄧ", [6]),
            Some(vec!['7'])
        );
        assert_eq!(
            tps_notone_boundary_tones("tāi-uân", "ㄉㄞ", []),
            Some(vec![])
        );
        for ends in [vec![0], vec![3], vec![6, 9], vec![6, 15]] {
            assert_eq!(
                tps_notone_boundary_tones("tāi-uân", "ㄉㄞㄨㄢ", ends.clone()),
                None,
                "{ends:?}"
            );
        }
        assert_eq!(tps_notone_boundary_tones("tāi-uân", "ㄉㄚㄨㄢ", [6]), None);
    }

    // trace: ZHUYIN_TONES single-digit rows — 2 ˋ, 3 ˪, 5 ˊ, 6 ˇ, 7 ˫,
    // 8 U+0307 (the keyboard's ˙ U+02D9 normalizes onto it), 9 ˆ.
    #[test]
    fn tone_mark_number_reads_every_standalone_mark() {
        for (mark, tone) in [
            ('\u{02cb}', '2'),
            ('\u{02ea}', '3'),
            ('\u{02ca}', '5'),
            ('\u{02c7}', '6'),
            ('\u{02eb}', '7'),
            ('\u{0307}', '8'),
            ('\u{02d9}', '8'),
            ('\u{02c6}', '9'),
        ] {
            assert_eq!(tps_tone_mark_number(mark), Some(tone), "{mark:?}");
        }
    }

    #[test]
    fn tone_mark_number_rejects_glyphs_codas_and_the_space() {
        for c in ['ㄒ', 'ㄧ', 'ㆷ', 'ㆴ', ' ', '5'] {
            assert_eq!(tps_tone_mark_number(c), None, "{c:?}");
        }
    }

    use super::*;

    #[test]
    fn innn_glyph_folds_onto_inn_for_every_lookup() {
        assert_eq!(fold_tps_glyph_alias('ㆳ'), 'ㆪ');
        assert_eq!('ㆳ'.len_utf8(), 'ㆪ'.len_utf8());
        assert_eq!(normalize_tps_lookup_scalar('ㆳ'), 'ㆪ');
        for inn in ["ㄒㆪ", "ㄒㆪˋ", "ㄏㆪㄍㄚ"] {
            let innn = inn.replace('ㆪ', "ㆳ");
            assert_eq!(from_zhuyin(&innn), from_zhuyin(inn), "{innn}");
        }
    }

    /// Exact-output pin for the `phonetics::tps_to_tl` re-export — guards
    /// the literal romanization.
    #[test]
    fn from_zhuyin_basic_round_trip() {
        assert_eq!(from_zhuyin("ㄉㄧㄠˊ"), "tiau5");
    }

    #[test]
    fn from_zhuyin_leading_neutral_dot_maps_to_double_hyphen() {
        assert_eq!(from_zhuyin("˙ㄐㄧㄚˋ"), "--tsia2");
        assert_eq!(from_zhuyin("ㆭˊ ˙ㄘㄨ˪"), "ng5--tshu3");
        // Trailing ˙ (U+02D9) after a syllable remains tone 8.
        assert_eq!(from_zhuyin("ㄘㄚㆷ˙"), "tshah8");
    }

    /// `ir` [ɨ] central vowel after a sibilant/affricate initial must NOT
    /// palatalize — the greedy `tsi`/`tshi`/`si`/`ji` initial used to eat the
    /// `i` and strand `r`, emptying `tps_num` for ~426 dict rows (自 tsir7,
    /// 事 sir7, …). Parity with `taigi-converter/src/zhuyin.js`.
    #[test]
    fn to_zhuyin_ir_after_sibilant_no_palatalization() {
        // ts/tsh/s/j + ir → bare initial + ㆨ (no medial ㄧ, no stray `r`).
        assert_eq!(to_zhuyin("tsir7", false, true), "ㄗㆨ˫");
        assert_eq!(to_zhuyin("sir7", false, true), "ㄙㆨ˫");
        assert_eq!(to_zhuyin("tshir1", false, true), "ㄘㆨ ");
        assert_eq!(to_zhuyin("jir5", false, true), "ㆡㆨˊ");
        // ir-family codas (irinn / irng) ride the same fix.
        assert_eq!(to_zhuyin("tsirinn5", false, true), "ㄗㆨㆪˊ");
        assert_eq!(to_zhuyin("sirng1", false, true), "ㄙㆨㄥ ");
        // Non-sibilant `ir` was always fine; genuine palatalization (non-`r`
        // medial) is unchanged — the guard fires only before `r`.
        assert_eq!(to_zhuyin("kir1", false, true), "ㄍㆨ ");
        assert_eq!(to_zhuyin("tsinn5", false, true), "ㄐㆪˊ");
        assert_eq!(to_zhuyin("tsia2", false, true), "ㄐㄧㄚˋ");
    }

    #[test]
    fn to_zhuyin_oral_vowel_ng_coda_maps_to_eng() {
        assert_eq!(to_zhuyin("ing1", false, true), "ㄧㄥ ");
        assert_eq!(to_zhuyin("ung1", false, true), "ㄨㄥ ");
        assert_eq!(to_zhuyin("tsung7", false, true), "ㄗㄨㄥ˫");
        assert_eq!(to_zhuyin("irng1", false, true), "ㆨㄥ ");
        assert_eq!(to_zhuyin("erng1", false, true), "ㄜㄥ ");
        assert_eq!(to_zhuyin("terng2", false, true), "ㄉㄜㄥˋ");
        assert_eq!(to_zhuyin("orng1", false, true), "ㄜㄥ ");
        assert_eq!(to_zhuyin("orng1", false, false), "ㄛㄥ ");
        assert_eq!(to_zhuyin("aing1", false, true), "ㄞㄥ ");
        assert_eq!(to_zhuyin("eng1", false, true), "ㄝㄥ ");
        assert_eq!(to_zhuyin("teng2", false, true), "ㄉㄝㄥˋ");
        assert_eq!(to_zhuyin("aung1", false, true), "ㄠㄥ ");
        // ang/ong and syllabic ng keep existing TPS finals.
        assert_eq!(to_zhuyin("ang1", false, true), "ㄤ ");
        assert_eq!(to_zhuyin("ong1", false, true), "ㆲ ");
        assert_eq!(to_zhuyin("ng5", false, true), "ㆭˊ");
        assert_eq!(to_zhuyin("kng1", false, true), "ㄍㆭ ");
        // Reverse conversion accepts ㄥ and legacy oral-vowel + ㆭ back to TL ng.
        assert_eq!(from_zhuyin("ㄨㄥ "), "ung1");
        assert_eq!(from_zhuyin("ㄨㆭ "), "ung1");
        assert_eq!(from_zhuyin("ㄧㆭ "), "ing1");
        assert_eq!(from_zhuyin("ㆨㆭ "), "irng1");
        assert_eq!(from_zhuyin("ㄜㆭ "), "erng1");
        assert_eq!(from_zhuyin("ㄞㆭ "), "aing1");
        assert_eq!(from_zhuyin("ㄠㆭ "), "aung1");
        assert_eq!(from_zhuyin("ㄝㄥ "), "eng1");
        assert_eq!(from_zhuyin("ㄝㆭ "), "eng1");
        assert_eq!(from_zhuyin("ㄉㄝㄥˋ"), "teng2");
        assert_eq!(from_zhuyin("ㄉㄝㆭˋ"), "teng2");
    }

    /// `canonicalize_tps_syllable` splits a trailing tone mark off a
    /// well-formed TPS syllable. Pins the `(toneless, tone)` contract
    /// consumed by `fst-builder build-syllables` Family::Tps.
    #[test]
    fn canonicalize_tps_splits_tone_mark() {
        let cases: &[(&str, &str, &str)] = &[
            (
                "\u{3110}\u{3127}\u{311b}\u{02cb}",
                "\u{3110}\u{3127}\u{311b}",
                "\u{02cb}",
            ),
            ("\u{310d}\u{3127}\u{02ca}", "\u{310d}\u{3127}", "\u{02ca}"),
            ("\u{3105}\u{31a4}\u{02ea}", "\u{3105}\u{31a4}", "\u{02ea}"),
        ];
        for (input, want_toneless, want_tone) in cases {
            let got = canonicalize_tps_syllable(input).expect("split");
            assert_eq!(got.0, *want_toneless, "toneless mismatch for {input:?}");
            assert_eq!(got.1, *want_tone, "tone mismatch for {input:?}");
        }
    }

    /// Tone-1 syllables have no trailing mark (`to_zhuyin` emits the
    /// table value `" "` then trimming downstream strips it). Canonical
    /// shape: full input as toneless, empty tone.
    #[test]
    fn canonicalize_tps_tone_one_has_empty_tone() {
        let got = canonicalize_tps_syllable("\u{3105}\u{31a4}").expect("split");
        assert_eq!(got.0, "\u{3105}\u{31a4}");
        assert_eq!(got.1, "");
    }

    /// Tone-8 entering tones use the combining dot `\u{0307}` after a
    /// stop coda (`\u{31b4-7,b}`). The dot is the tone mark; the stop
    /// stays with the toneless body.
    #[test]
    fn canonicalize_tps_tone_eight_keeps_stop_coda_with_toneless() {
        let got = canonicalize_tps_syllable("\u{3105}\u{31a4}\u{31b5}\u{0307}").expect("split");
        assert_eq!(got.0, "\u{3105}\u{31a4}\u{31b5}");
        assert_eq!(got.1, "\u{0307}");
    }

    /// Encode-safe tone-8 variant uses `\u{02d9}` instead of `\u{0307}`.
    /// Both must canonicalize through the same `(toneless, tone)` shape;
    /// engine-side normalization to the canonical form is C-3b's job.
    #[test]
    fn canonicalize_tps_tone_eight_encode_safe_dot() {
        let got = canonicalize_tps_syllable("\u{3105}\u{31a4}\u{31b5}\u{02d9}").expect("split");
        assert_eq!(got.0, "\u{3105}\u{31a4}\u{31b5}");
        assert_eq!(got.1, "\u{02d9}");
    }

    /// Non-Bopomofo input (e.g. accidental ASCII leak from upstream)
    /// must reject — the FST builder's `valid_syllables > 0` gate
    /// counts on this to fail loud if Python ever passes raw `tl_num`.
    #[test]
    fn canonicalize_tps_rejects_non_bopomofo_first_char() {
        assert!(canonicalize_tps_syllable("tai5").is_none());
        assert!(canonicalize_tps_syllable("").is_none());
        assert!(canonicalize_tps_syllable("\u{02cb}").is_none());
    }

    /// ASCII chars mid-syllable (e.g. mixed-shape `ㄅa\u{02cb}`) must
    /// reject — Codex post-impl Q4 hardening. The Python build pipeline
    /// already filters this via `convert_tl_to_tps_strict`'s residue
    /// check, but a permissive public helper would let downstream
    /// callers ship malformed syllables silently.
    #[test]
    fn canonicalize_tps_rejects_ascii_in_body() {
        // `ㄅa˫` — ASCII 'a' between Bopomofo first and tone-7 mark.
        assert!(canonicalize_tps_syllable("\u{3105}a\u{02eb}").is_none());
        // `ㄅa` without trailing tone — body has ASCII.
        assert!(canonicalize_tps_syllable("\u{3105}a").is_none());
    }

    /// Internal tone marks (only the trailing char may be a tone)
    /// must reject — Codex post-impl Q4 hardening. `ㄅ˫ˊ` (two
    /// tone-7 marks back-to-back, or any double-tone) is malformed.
    #[test]
    fn canonicalize_tps_rejects_internal_tone_marks() {
        // `ㄅ˫ˊ` — tone-7 mid-syllable then tone-5 at end.
        assert!(canonicalize_tps_syllable("\u{3105}\u{02eb}\u{02ca}").is_none());
        // `ㄅˋㄉˊ` — internal tone-2 followed by Bopomofo then tone-5.
        assert!(canonicalize_tps_syllable("\u{3105}\u{02cb}\u{3109}\u{02ca}").is_none());
    }

    #[test]
    fn is_valid_tps_syllable_accepts_canonical_single_syllables() {
        let valid = [
            // Open rime / diphthongs, toneless and tone-marked.
            "ㄉㄞ",
            "ㄉㄞˊ",
            "ㄉㄞ˫",
            // Stop coda (tone 4 and both tone-8 dot forms).
            "ㄍㄚㆵ",
            "ㄍㄚㆵ\u{0307}",
            "ㄍㄚㆵ\u{02d9}",
            "ㄐㄧㆵ",
            // Syllabic nasals.
            "ㆬ",
            "ㆭ",
            "ㄏㆬ",
            "ㄇㆭ",
            "ㄇㆭㆷ",
            // Dialectal vowels (ir, er, or-variant, ee).
            "ㄉㆨ",
            "ㄉㄜ",
            "ㄉㄛ",
            "ㄉㄝ",
            // Duplicate `ㆳ` glyph alias folded onto `ㆪ`.
            "ㄊ\u{31b3}",
            "ㄊ\u{31b3}ˊ",
        ];
        for tok in valid {
            assert!(
                is_valid_tps_syllable(tok),
                "{tok:?} should be a valid single TPS syllable"
            );
        }
    }

    #[test]
    fn is_valid_tps_syllable_rejects_multi_syllable_and_malformed() {
        let invalid = [
            // Fused multi-syllable TPS bodies (including leading tone-1/4).
            "ㄐㄧㆵㆤ",
            "ㄊㆦㄎㄨㄧ",
            "ㄍㄠㄉㄞ",
            // Vowel / nasal concatenations that `from_zhuyin` falsely merges.
            "ㄉㄚㄧ",
            "ㄉㄚㄨ",
            "ㄍㄚㆬ",
            "ㄍㄚㄥ",
            // Explicit syllabic-nasal + next-syllable sequences (no §35 fold).
            "ㆬㄞ",
            "ㄌㄧㆭ",
            // Empty, orphan mark, double mark, bare initial, non-TPS.
            "",
            "ˊ",
            "ㄉㄞˊˊ",
            "ㄅ",
            "ㄎ",
            "tai",
        ];
        for tok in invalid {
            assert!(
                !is_valid_tps_syllable(tok),
                "{tok:?} must NOT be accepted as a single TPS syllable"
            );
        }
    }

    #[test]
    fn is_valid_tps_syllable_chunk_accepts_eng_aliases_and_rejects_clusters() {
        for valid in [
            "ㄍㄧ",
            "ㄒㄧ",
            "ㄧㆴ",
            "ㄍㄧㄅ",
            "ㄧㄋ",
            "ㄧㄍ",
            "ㄧㄅ",
            "ㄧㄉ",
            "ㄧㄇ",
            "ㄍㄫ",
            "ㆬㄚ",
            "ㄇㆭ",
            "ㄅㆤㄥ",
            "ㄅㆤㆭ",
            "ㄅㆤㄫ",
            "ㆤㄥ",
            "ㆳ",
        ] {
            assert!(is_valid_tps_syllable_chunk(valid), "{valid:?}");
        }
        for invalid in ["ㄎㄌ", "ㄏㄍ", "ㄉㄣ", "ㆠㄐㄅ", "ㄍㄎㄌ"] {
            assert!(!is_valid_tps_syllable_chunk(invalid), "{invalid:?}");
        }
    }

    #[test]
    fn tps_syllable_leading_glyph_matches_slow_path_exhaustively() {
        for &initial in TL_INITIALS.iter() {
            for &final_str in TL_FINALS.iter() {
                let plain = format!("{initial}{final_str}");
                assert_eq!(
                    tps_syllable_leading_glyph(&plain),
                    tps_syllable_leading_glyph_slow(&plain),
                    "{plain:?}"
                );
                let tone = if crate::syllable::is_stop_tone(final_str) {
                    "8"
                } else {
                    "5"
                };
                let toned = format!("{initial}{final_str}{tone}");
                assert_eq!(
                    tps_syllable_leading_glyph(&toned),
                    tps_syllable_leading_glyph_slow(&toned),
                    "{toned:?}"
                );
            }
        }
        for sample in [
            "kì",
            "io̍k",
            "m̄",
            "m̀h",
            "mn̂g",
            "n̂g",
            "ngóo",
            "erē",
            "o̍rh",
            "o̍h",
            "o̍k",
            "o̍p",
            "o̍t",
            "ok",
            "ok4",
            "ok8",
            "ok2",
            "op",
            "ot",
            "ot4",
            "ot8",
            "ot2",
            "ók",
            "oap",
            "\u{0301}a",
            "ó\u{0300}",
            "ó2",
            "tsîr",
            "tsia̍h",
            "sînn",
            "īnn",
            "Tân",
            "101",
            "so͘",
            "",
            " ",
        ] {
            assert_eq!(
                tps_syllable_leading_glyph(sample),
                tps_syllable_leading_glyph_slow(sample),
                "{sample:?}"
            );
        }
    }

    #[test]
    fn matches_tps_abbrev_chunks_checks_units_clusters_boundaries_and_aliases() {
        let matches = |tl: &str, chunks: &[(&str, bool)]| {
            matches_tps_abbrev_chunks(tl, chunks.iter().copied(), |_, _| true)
        };

        // Exact units and syllable-count mismatch.
        assert_eq!(
            matches("kàu-io̍k-pōo", &[("ㄍ", true), ("ㄧ", true), ("ㄅ", true)]),
            Some(3)
        );
        assert_eq!(matches("kàu-io̍k-pōo", &[("ㄍ", true), ("ㄧ", true)]), None);

        // Cluster + on_boundary callback sees cumulative syllable index.
        let mut seen_boundaries = Vec::new();
        assert_eq!(
            matches_tps_abbrev_chunks(
                "kì--khí-lâi",
                [("ㄍ", true), ("ㄎㄌ", false)],
                |chunk_idx, next_syll_idx| {
                    seen_boundaries.push((chunk_idx, next_syll_idx));
                    next_syll_idx == 1
                },
            ),
            Some(3)
        );
        assert_eq!(seen_boundaries, vec![(0, 1)]);
        assert_eq!(
            matches_tps_abbrev_chunks("kì--khí-lâi", [("ㄍ", true), ("ㄎㄌ", false)], |_, _| false,),
            None
        );

        // §35 dual-form ambiguity.
        assert_eq!(matches("m̄-sī", &[("ㄇ", true), ("ㄒ", true)]), Some(2));
        assert_eq!(matches("n̂g-sng", &[("ㄫ", true), ("ㄙ", true)]), Some(2));
        assert_eq!(matches("tiān-náu", &[("ㄉ", true), ("ㄣ", true)]), Some(2));

        // Dialect variant `ㄜ` ↔ `ㄛ`: all-primary or all-variant, never mixed.
        assert_eq!(
            matches("erē-īng-tit", &[("ㄜ", true), ("ㄧ", true), ("ㄉ", true)]),
            Some(3)
        );
        assert_eq!(
            matches("erē-īng-tit", &[("ㄛ", true), ("ㄧ", true), ("ㄉ", true)]),
            Some(3)
        );
        assert_eq!(matches("li̍p-o̍h", &[("ㄌ", true), ("ㄛ", true)]), Some(2));
        assert_eq!(matches("li̍p-o̍h", &[("ㄌ", true), ("ㄜ", true)]), None);
        assert_eq!(matches("li̍p-o̍rh", &[("ㄌ", true), ("ㄜ", true)]), Some(2));
        assert_eq!(matches("li̍p-o̍rh", &[("ㄌ", true), ("ㄛ", true)]), Some(2));
        assert_eq!(matches("erē-o̍rh", &[("ㄜ", true), ("ㄛ", true)]), None);

        // `ㆳ` → `ㆪ` alias.
        assert_eq!(
            matches("io̍k-iù-īnn", &[("ㄧ", true), ("ㄧ", true), ("ㆳ", true)]),
            Some(3)
        );

        // No `reads_as_tps_eng` across syllable boundaries.
        assert_eq!(matches("ee-ngóo", &[("ㆤ", true), ("ㄫ", true)]), None);
        assert_eq!(matches("ê-ngóo", &[("ㆤ", true), ("ㄫ", true)]), Some(2));

        // Invalid chunk widths rejected.
        assert_eq!(matches("kàu-io̍k-pōo", &[("ㄍㄧ", true)]), None);
        assert_eq!(matches("kàu-io̍k-pōo", &[("ㄍ", false)]), None);
    }
}
