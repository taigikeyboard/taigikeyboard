//! Syllable parsing — ported from `taigi-converter/src/phonetics.js`.

use crate::tables::{COMBINING_TO_TONE_NUM, TL_FINALS, TL_INITIALS};
use crate::InputMode;
use unicode_normalization::UnicodeNormalization;

/// Strip the tone mark from `text`, returning `(bare NFC text, tone digit)`.
/// Recognises both NFD combining marks and trailing ASCII digits 1..=9.
/// `tone` is the empty string when no mark is present.
/// The `tl_num` face of a record reading — what `dictionary/build` writes into
/// the `tl_num` column and `create_fst.py` emits as the `tl:<tl_num>` key
/// family — plus the byte offset each syllable ENDS at in it.
///
/// Per syllable: the spelling with its tone mark removed, then the tone digit,
/// defaulting to 4 on a stop coda and 1 otherwise for a syllable that carries
/// no mark. That default is the whole reason this is not
/// [`crate::normalize_input`]: that function only supplies default tones when
/// the reading carries a mark SOMEWHERE (`should_add_default_tones`), so an
/// all-tone-1 reading like `kau-kuan` derives `kaukuan` while the column holds
/// `kau1kuan1`. Verified against `dictionary/output/dictionary.csv`:
/// 0 divergences over 168,467 rows.
pub fn tl_num_syllable_ends_from_tl(record_tl: &str) -> (String, Vec<u32>) {
    num_face(record_tl, SpellingForm::AsWritten)
}

/// The `poj_num` face of a record reading, plus per-syllable end offsets —
/// same shape as [`tl_num_syllable_ends_from_tl`] over the POJ rendering.
///
/// The one difference is the spelling form: the build pipeline's `poj_num`
/// column is ASCII-folded (`ⁿ` → `nn`, `o͘` → `oo`, so `khòaⁿ` → `khoann3`)
/// while its `tl_num` sibling keeps the glyphs (`thò͘-sái` → `tho͘3sai2`).
/// Folding TL or keeping POJ each costs tens of thousands of divergences;
/// matching each column's own convention costs none. Verified against
/// `dictionary/output/dictionary.csv`: 0 divergences over 168,467 rows.
pub fn poj_num_syllable_ends_from_tl(record_tl: &str) -> (String, Vec<u32>) {
    num_face(
        &crate::api::tl_display_to_poj_display(record_tl),
        SpellingForm::AsciiFolded,
    )
}

/// For each syllable of a record reading (the tokens of
/// `crate::tps::tl_syllable_tokens`, in order), whether the separator
/// in front of it is the khinsiann `--` (`kì--khí-lâi` → `[false, true,
/// false]`). A single `-` or a space is a plain boundary; the first
/// syllable is preceded by nothing unless the reading itself opens with
/// `--` (`--ah`).
pub fn tl_syllable_khinsiann_flags(record_tl: &str) -> Vec<bool> {
    let mut flags = Vec::new();
    let mut in_token = false;
    let mut hyphen_run = 0usize;
    // One token per [`crate::tps::tl_syllable_tokens`] token, by the same
    // separator set, so the flags index the tokens one to one.
    for ch in record_tl.chars() {
        match ch {
            '-' => {
                hyphen_run += 1;
                in_token = false;
            }
            c if crate::tps::TL_SYLLABLE_SEPARATORS.contains(&c) => {
                hyphen_run = 0;
                in_token = false;
            }
            _ => {
                if !in_token {
                    flags.push(hyphen_run >= 2);
                    in_token = true;
                }
                hyphen_run = 0;
            }
        }
    }
    flags
}

/// Whether `record_tl` begins with `--` before its first syllable (`--tńg-khì`,
/// `--ah`). Zero-allocation O(1) fast path for post-lookup filters.
pub fn reading_opens_khinsiann(record_tl: &str) -> bool {
    let mut hyphen_run = 0usize;
    for ch in record_tl.chars() {
        match ch {
            '-' => hyphen_run += 1,
            c if crate::tps::TL_SYLLABLE_SEPARATORS.contains(&c) => hyphen_run = 0,
            _ => return hyphen_run >= 2,
        }
    }
    false
}

/// The alignment of a reading's syllables with a typed body
/// ([`typed_syllable_walk`]): `ends[k]` is the typed offset right after
/// syllable `k` (its typed digit included); `typed_consumed` is whether
/// the typed text was used up — exactly at a syllable end, or inside the
/// syllable after the last one in `ends` (the partial-prefix path).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypedSyllableWalk {
    /// Typed byte offset immediately after each matched syllable (including any typed tone digit).
    pub ends: Vec<usize>,
    /// Whether the entire typed input was consumed (either at a syllable boundary or mid-syllable).
    pub typed_consumed: bool,
}

/// Walk `reading`'s numeric-tone face on `mode` — the same
/// [`tl_num_syllable_ends_from_tl`] / [`poj_num_syllable_ends_from_tl`]
/// reconstruction, so the syllable boundaries are the build pipeline's —
/// syllable by syllable against `typed`, the lowercased typed body with
/// its ASCII tone digits (`teng5sek`): the syllable's letters must be the
/// next thing typed, then a typed digit right after them must equal the
/// face's tone; no digit there leaves that syllable unconstrained. The
/// typed text ending inside a syllable ends the walk with everything so
/// far honored.
///
/// Fail-closed everywhere else: a syllable whose letters are NOT the
/// next thing typed — after the one alias the build indexes beside the
/// canonical spelling (nasal `onn` ↔ `oonn`, [`nasal_oo_alias_spelling`],
/// tried per syllable on both the full and the mid-syllable match) — a
/// face the typed text runs past, a face that does not slice into
/// letter-bearing syllables, or a typed digit that disagrees with the
/// face, all return `None`; letting such a reading through would let a
/// wrong-tone word past the §17 pin on the strength of an alias spelling.
/// ASCII-case-blind: a custom or learned reading may keep its capital
/// (`Khì--ah`). TPS / English never walk (their digits are not tones).
pub fn typed_syllable_walk(
    mode: InputMode,
    typed: &str,
    reading: &str,
) -> Option<TypedSyllableWalk> {
    let (face, ends) = match mode {
        InputMode::Poj => poj_num_syllable_ends_from_tl(reading),
        InputMode::Tl => tl_num_syllable_ends_from_tl(reading),
        InputMode::Sh => crate::shorthand::sh_num_syllable_ends_from_tl(reading)?,
        InputMode::Tps | InputMode::English => return None,
    };
    let mut syllable_ends: Vec<usize> = Vec::with_capacity(ends.len());
    let typed_consumed = walk_typed_syllables(mode, typed, 0, &face, &ends, 0, &mut syllable_ends)?;
    Some(TypedSyllableWalk {
        ends: syllable_ends,
        typed_consumed,
    })
}

fn walk_typed_syllables(
    mode: InputMode,
    typed: &str,
    cursor: usize,
    face: &str,
    ends: &[u32],
    face_start: usize,
    out_ends: &mut Vec<usize>,
) -> Option<bool> {
    let Some((&end, rest_ends)) = ends.split_first() else {
        return Some(cursor == typed.len());
    };
    let end = end as usize;
    let syllable = face.get(face_start..end)?;
    let letters = syllable.trim_end_matches(|c: char| c.is_ascii_digit());
    if letters.is_empty() {
        return None;
    }
    let face_tone = syllable[letters.len()..].chars().next();
    // D6a: Sok-phah keeps `o`/`oo` strict (no `oonn` alias).
    // D1 Option A / D2: Sok-phah accepts the shorter `l` alias for `-nnh` (`lh`)
    // and medial+packed aliases (`id/is/ic/ud/us` for `qn/qx/vx/zn/zx`), backtracking
    // so `delhi` matches `khennh-hi` (`del` + `hi`) cleanly.
    let alias = if mode == InputMode::Sh {
        crate::shorthand::sh_syllable_alias(letters)
    } else {
        nasal_oo_alias_spelling(letters)
    };
    let rest = &typed[cursor..];
    let saved_len = out_ends.len();

    for candidate in std::iter::once(letters).chain(alias.as_deref()) {
        if !starts_with_ignore_ascii_case(rest, candidate) {
            continue;
        }
        let mut next_cursor = cursor + candidate.len();
        if let Some(typed_tone) = typed[next_cursor..]
            .chars()
            .next()
            .filter(char::is_ascii_digit)
        {
            if Some(typed_tone) != face_tone {
                continue;
            }
            next_cursor += 1;
        }
        out_ends.push(next_cursor);
        if let Some(consumed) =
            walk_typed_syllables(mode, typed, next_cursor, face, rest_ends, end, out_ends)
        {
            return Some(consumed);
        }
        out_ends.truncate(saved_len);
    }

    if starts_with_ignore_ascii_case(letters, rest)
        || alias
            .as_deref()
            .is_some_and(|a| starts_with_ignore_ascii_case(a, rest))
    {
        // Typed text ends inside this syllable (its boundary, or
        // mid-syllable on the partial-prefix path).
        return Some(true);
    }
    None
}

fn starts_with_ignore_ascii_case(haystack: &str, prefix: &str) -> bool {
    haystack
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

/// Which spelling a `*_num` column carries for a syllable.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SpellingForm {
    AsWritten,
    AsciiFolded,
}

fn num_face(reading: &str, form: SpellingForm) -> (String, Vec<u32>) {
    let mut out = String::with_capacity(reading.len() + 4);
    let mut ends = Vec::new();
    for token in crate::tps::tl_syllable_tokens(reading) {
        let folded;
        let token = match form {
            SpellingForm::AsWritten => token,
            SpellingForm::AsciiFolded => {
                folded = crate::taigi_unicode_base_form(token);
                folded.as_str()
            }
        };
        let (bare, tone) = strip_tone_mark(token);
        let before = out.len();
        out.push_str(&bare);
        if tone.is_empty() {
            // The coda decides the unmarked tone, and it is read off the
            // ASCII-folded form either way: `koaihⁿ` is tone 1, not tone 4 —
            // the `h` is part of a nasal `hⁿ`, which folds to `hnn` and ends
            // in `n`.
            let coda = crate::taigi_unicode_base_form(&bare);
            out.push(match coda.chars().last() {
                Some('p' | 't' | 'k' | 'h') => '4',
                _ => '1',
            });
        } else {
            out.push_str(&tone);
        }
        if out.len() != before {
            ends.push(out.len() as u32);
        }
    }
    (out, ends)
}

/// Whether `c` is a stop coda `p t k h` (either case) — the letter that
/// closes a checked syllable, the only kind that carries tone 4 or 8. One
/// owner for the rule `normalize_input` (default tone 4 vs 1) and the
/// desktop Telex pair keys (`composing::telex`) both apply.
pub fn is_stop_coda(c: char) -> bool {
    matches!(c.to_ascii_lowercase(), 'p' | 't' | 'k' | 'h')
}

/// Splits a single syllable into `(toneless_base, tone_digit)`, stripping a combining tone mark or trailing digit `1..=9` (empty tone if unmarked).
pub fn strip_tone_mark(text: &str) -> (String, String) {
    // Fast path: pure-ASCII input cannot carry combining marks. NFD/NFC are
    // no-ops on ASCII, so skip the allocation. This is the common case for
    // raw IME keystrokes (e.g. "ka2", "tshiu7", "hello").
    if text.is_ascii() {
        if let Some(last) = text.chars().last() {
            if let Some(d) = last.to_digit(10) {
                if (1..=9).contains(&d) {
                    return (text[..text.len() - 1].to_string(), d.to_string());
                }
            }
        }
        return (text.to_string(), String::new());
    }

    let decomposed: String = text.nfd().collect();
    if let Some((idx, ch)) = decomposed
        .char_indices()
        .find(|(_, c)| COMBINING_TO_TONE_NUM.contains_key(c))
    {
        let tone = COMBINING_TO_TONE_NUM[&ch];
        let mut bare = String::with_capacity(decomposed.len() - ch.len_utf8());
        bare.push_str(&decomposed[..idx]);
        bare.push_str(&decomposed[idx + ch.len_utf8()..]);
        return (bare.nfc().collect(), tone.to_string());
    }

    // No combining mark — check for trailing 1..=9 digit on the original input.
    if let Some(last) = text.chars().last() {
        if let Some(d) = last.to_digit(10) {
            if (1..=9).contains(&d) {
                let bare: String = text.chars().take(text.chars().count() - 1).collect();
                return (bare.nfc().collect(), d.to_string());
            }
        }
    }

    (text.nfc().collect(), String::new())
}

/// **Legacy POJ→TL canonicalization** — bundles the POJ→TL SPELLING fold
/// (`ch→ts`, `oa→ua`, `oe→ue`, `eng→ing`, `ek→ik`) with the encoding fold
/// (`o͘`/`ⁿ`/`ᴺ`→ASCII, `ou→oo` alias, `oonn→onn` cleanup). Use ONLY to
/// canonicalize POJ-shaped input into TL, for cross-system conversion
/// (`rewrite_token`), or for the FST inventory build. Do NOT use for
/// already-canonical TL **literal** user input: the spelling rules rewrite
/// valid TL — e.g. they collapse the TL special nasal final `eng` \[ɛŋ\]
/// (`docs/phonetics/taigi-phonetics-reference.md` §3.2.6) into `ing` \[iŋ\], so a
/// user typing `téng` would see `tíng`. The TL-literal search shadow uses
/// [`TL_ENCODING_RULES`] (encoding only); the literal composing **display**
/// places the tone mark directly on the typed letters via
/// `tl::apply_tl_tone_literal` / `poj::apply_poj_tone_literal` (no fold at all).
///
/// Ordered POJ→TL substitution rules consumed by [`normalize_to_tl`]. v3.5.9 A1
/// D2 export — the offset-aware mirror `composing::shadow::apply_normalize_with_offsets`
/// iterates this same list when invoked with `NORMALIZE_TO_TL_RULES`
/// (TL / English / TPS mode in the runtime shadow), so the two
/// implementations cannot drift on the TL fold. v3.5.9 B-2 PR #309
/// added `NORMALIZE_TO_POJ_GLYPH_RULES` as a sibling input to the same
/// mirror for POJ-mode runtime shadow; the two lists do not commute
/// (POJ-glyph subset deliberately omits the `ou→oo` alias and the
/// `ch→ts`/`oa→ua`/`eng→ing`/`ek→ik` chain), so this contract only
/// pins TL-side parity. Order is meaningful: `oonn` collapses into `onn`
/// only after `oo` substitutions have already happened, mirroring the
/// JS source. Scoped to `normalize_to_tl` only — `is_stop_tone`'s own
/// `.replace("nn", "")` is a separate helper and is intentionally NOT
/// folded in.
pub const NORMALIZE_TO_TL_RULES: &[(&str, &str)] = &[
    ("ch", "ts"),
    ("ou", "oo"),
    ("o\u{0358}", "oo"),
    // Char-class `['\u{207f}','\u{1d3a}']` split into two single-pattern
    // entries. Equivalent because the two source chars are disjoint
    // single scalars and the replacement `"nn"` contains neither, so
    // sequential replace-all calls cannot re-introduce a match.
    ("\u{207f}", "nn"),
    ("\u{1d3a}", "nn"),
    ("oa", "ua"),
    ("oe", "ue"),
    ("eng", "ing"),
    ("ek", "ik"),
    ("oonn", "onn"),
];

/// Apply the [`NORMALIZE_TO_TL_RULES`] chain in order, returning the POJ→TL
/// normalized string. The byte-identical proof for the split-nn form lives in
/// the const's doc-comment above.
pub fn normalize_to_tl(text: &str) -> String {
    NORMALIZE_TO_TL_RULES
        .iter()
        .fold(text.to_string(), |acc, (find, repl)| {
            acc.replace(find, repl)
        })
}

/// TL-literal **search-key** encoding normalization rules — POJ glyph → ASCII
/// (`o͘`→`oo`, `ⁿ`/`ᴺ`→`nn`) ONLY. This is the encoding subset of
/// [`NORMALIZE_TO_TL_RULES`] with the POJ→TL **spelling** fold
/// (`ch`/`oa`/`oe`/`eng`/`ek`) and the `ou→oo` alias deliberately removed, so
/// TL search input is taken **literally**: a real TL special final like `eng`
/// \[ɛŋ\] is preserved (not collapsed to `ing` \[iŋ\]), and `toui` is not garbled
/// to `tooi`. Consumed by `composing::shadow::canonicalize_poj_shadow` (the FST
/// search shadow for TL / English / TPS) via the offset-aware
/// `apply_normalize_with_offsets`. (The composing *display* path —
/// `convert_syllable` — does no normalization at all; it places the tone mark
/// directly on the typed letters via `tl::apply_tl_tone_literal` /
/// `poj::apply_poj_tone_literal`.)
///
/// The nasal-`oo` fold (`oonn`→`onn`) is deliberately **absent**. This list is
/// applied whole-buffer, and at that scope the fold fires across a syllable
/// seam where `oo` closes one syllable and `nn` opens the next: 滷卵 `lo͘nng`
/// folds to `lonng` and the indexed key `loonng` is lost; 可惡 `khooⁿ` folds to
/// `khonn`. The alternate `o͘ⁿ` / `oonn` spelling of the nasal final is instead
/// handled where the syllable boundaries are still known — the dictionary
/// build emits it as an extra key beside the canonical one, via
/// [`nasal_oo_alias_spelling`].
pub const TL_ENCODING_RULES: &[(&str, &str)] =
    &[("o\u{0358}", "oo"), ("\u{207f}", "nn"), ("\u{1d3a}", "nn")];

/// Apply [`NORMALIZE_TO_TL_RULES`] EXCEPT the two rules that fold a valid TL
/// final into a different valid TL final — `eng→ing` and `ek→ik`. Every other
/// rule (`ch→ts`, `oa→ua`, `oe→ue`, the glyph/encoding folds) maps a POJ-only
/// or non-TL spelling onto TL, so it is unambiguous and safe; only `eng`[ɛŋ] /
/// `ek` collide with a real TL special final (`docs/phonetics/taigi-phonetics-reference.md`
/// §3.2.6) and must be preserved when canonicalizing TL-mode input.
///
/// Used by `api::canonical_tl_form` for `InputMode::Tl`: it must still fold a
/// POJ-shaped custom roman (`góa`→`guá`) onto canonical TL for the cross-mode
/// `user_frequency.db` / NextWord identity (B-4 / R2 / R5), but must NOT collapse
/// a TL `eng`/`ek` reading — otherwise the committed `display_text` for a
/// hanji-absent `teng` candidate would surface as `tíng`. POJ-mode input still
/// uses the full [`normalize_to_tl`] (POJ `eng` genuinely IS TL `ing`).
/// Reuses [`NORMALIZE_TO_TL_RULES`] verbatim (filtered) so the two never drift;
/// filter preserves order, so `oonn→onn` still runs last.
pub(crate) fn normalize_to_tl_keep_tl_finals(text: &str) -> String {
    NORMALIZE_TO_TL_RULES
        .iter()
        .filter(|(find, _)| *find != "eng" && *find != "ek")
        .fold(text.to_string(), |acc, (find, repl)| {
            acc.replace(find, repl)
        })
}

/// POJ normalization rules — fold the non-ASCII POJ glyphs (`o͘`, `ⁿ`,
/// `ᴺ`) to their ASCII spellings (`oo`, `nn`), plus the legacy `ou` →
/// `oo` alias (Codex pre-impl B-1 SHOULD, 2026-05-20: an unaudited
/// dirty single-syllable source row like `sou2` must not leak as a
/// literal `poj:sou` key while validating phonotactically through TL's
/// `soo` fold). Crucially we **do not** run the POJ→TL spelling chain
/// (`ch→ts`, `oa→ua`, `oe→ue`, `eng→ing`, `ek→ik`).
///
/// **Per-syllable use only.** The `ou → oo` alias is safe under
/// per-syllable / single-token application (which is how
/// [`canonicalize_poj_syllable`] and `key_family::poj_notone_of_display`
/// consume this list — `ou` can only appear inside one POJ syllable,
/// and that one syllable is the dirty-row case we want to canonicalize).
/// For whole-buffer use (`composing::shadow::canonicalize_poj_shadow`,
/// in the downstream `composing` crate) the alias would mis-fire across
/// syllable boundaries — the runtime shadow uses
/// [`NORMALIZE_TO_POJ_GLYPH_RULES`] (the glyph-only subset) instead.
/// v3.5.9 B-2 PR #309 Codex P1 (`r3276402303`) caught that regression
/// on hyphenless user typing `toui` (intended POJ `tó-uī`).
pub const NORMALIZE_TO_POJ_RULES: &[(&str, &str)] = &[
    ("ou", "oo"),
    ("o\u{0358}", "oo"),
    ("\u{207f}", "nn"),
    ("\u{1d3a}", "nn"),
];

/// Glyph-only POJ normalization rules — the encoding subset of
/// [`NORMALIZE_TO_POJ_RULES`] without the legacy `ou → oo` alias.
/// Safe to apply whole-buffer because every rule is a non-ASCII →
/// ASCII codepoint substitution that cannot fire across token
/// boundaries by construction (the LHS is a single non-ASCII codepoint
/// or a base+combining pair, both of which sit inside one syllable).
///
/// Consumed by `composing::shadow::canonicalize_poj_shadow` (downstream
/// `composing` crate — plain reference, not an intra-doc link) so the
/// shadow stays boundary-preserving for hyphenless multi-syllable POJ
/// input (`toui` stays `toui`, the lattice then finds `poj:to` +
/// `poj:ui`). Per-syllable callers should keep using
/// [`NORMALIZE_TO_POJ_RULES`] — they get the dirty-row `ou` alias
/// protection where it is structurally safe.
pub const NORMALIZE_TO_POJ_GLYPH_RULES: &[(&str, &str)] =
    &[("o\u{0358}", "oo"), ("\u{207f}", "nn"), ("\u{1d3a}", "nn")];

/// Apply [`NORMALIZE_TO_POJ_RULES`] in order. The non-ASCII rules
/// (`o͘`/`ⁿ`/`ᴺ` → ASCII pairs) are no-ops on already-ASCII input. The
/// legacy `ou → oo` alias does fire on ASCII input — `kou` → `koo`,
/// `sou` → `soo` — so already-ASCII POJ is **not** strictly idempotent.
/// POJ-shaped spelling is otherwise preserved: `ch`, `oa`, `oe`,
/// `eng`, `ek` chain rules belong to `NORMALIZE_TO_TL_RULES`, not this
/// list.
pub fn normalize_to_poj(text: &str) -> String {
    NORMALIZE_TO_POJ_RULES
        .iter()
        .fold(text.to_string(), |acc, (find, repl)| {
            acc.replace(find, repl)
        })
}

/// True when the final ends with a stop consonant (p, t, k, h), ignoring trailing
/// nasal `nn`. `kah4` → true; `kann2` → false.
pub(crate) fn is_stop_tone(final_str: &str) -> bool {
    let cleaned = final_str.to_lowercase().replace("nn", "");
    cleaned.ends_with('p')
        || cleaned.ends_with('t')
        || cleaned.ends_with('k')
        || cleaned.ends_with('h')
}

/// Split `text` into `(initial, final)` by iterating prefixes against the TL
/// initial / final tables. `text` must already be lowercase + TL-normalised.
pub(crate) fn split_initial_final(text: &str) -> Option<(String, String)> {
    for i in 0..=text.len() {
        if !text.is_char_boundary(i) {
            continue;
        }
        let initial = &text[..i];
        if TL_INITIALS.contains(initial) {
            let final_str = &text[i..];
            if TL_FINALS.contains(final_str) {
                return Some((initial.to_string(), final_str.to_string()));
            }
        }
    }
    None
}

/// Canonicalize one TL- or POJ-shaped syllable token into its TL form,
/// returning `(canonical_toneless, tone_digit)` on phonotactic success.
///
/// Pipeline: `strip_tone_mark` (extract tone, fold NFD → NFC bare),
/// `to_lowercase`, `normalize_to_tl` (POJ→TL spelling + `ⁿ` → `nn` + `o͘`
/// → `oo`), then `split_initial_final` for membership in the
/// `TL_INITIALS` × `TL_FINALS` table at `tables.rs:11-36`. The tone
/// string is whatever `strip_tone_mark` returned ("1".."9" or empty
/// when the caller supplied a toneless token).
///
/// Used by `engine/build-helpers/fst-builder` `build-syllables` to emit
/// canonical numeric + toneless keys for the v3.5.8 Phase 2 syllable
/// inventory FST. Mainstream IMEs (khiin-rs `engine/src/data/`) use a
/// PHF table for the same job; we lean on the existing TL initial/final
/// tables to avoid table duplication.
pub fn canonicalize_syllable(token: &str) -> Option<(String, String)> {
    let (bare, tone) = strip_tone_mark(token);
    let canonical = normalize_to_tl(&bare.to_lowercase());
    split_initial_final(&canonical)?;
    Some((canonical, tone))
}

/// Canonicalize one TL syllable token into its TL form while preserving the
/// TL special final `eng` `[ɛŋ]` (without folding `eng` → `ing`), returning
/// `(canonical_toneless, tone_digit)` on phonotactic success.
///
/// Unambiguous POJ/encoding folds (`ch`→`ts`, `oa`→`ua`, `oe`→`ue`, `ek`→`ik`,
/// `o͘`→`oo`, `ⁿ`/`ᴺ`→`nn`, `oonn`→`onn`) still apply so dirty/mixed rows
/// validate, while TL `eng` stays `eng` in the `tl:` family of `syllables.fst`.
pub fn canonicalize_tl_syllable(token: &str) -> Option<(String, String)> {
    let (bare, tone) = strip_tone_mark(token);
    let canonical = NORMALIZE_TO_TL_RULES
        .iter()
        .filter(|(find, _)| *find != "eng")
        .fold(bare.to_lowercase(), |acc, (find, repl)| {
            acc.replace(find, repl)
        });
    split_initial_final(&canonical)?;
    Some((canonical, tone))
}

/// Phonotactic validity test for a single TL/POJ-shaped syllable token.
/// Equivalent to `canonicalize_syllable(token).is_some()`. Empty input,
/// initial-without-final (`tsh`), and unknown letters (`xyz`, `tj`) all
/// return false.
pub fn is_valid_syllable(token: &str) -> bool {
    canonicalize_syllable(token).is_some()
}

/// Canonical spelling of the nasal final /ɔ̃/ (TL `onn`, POJ `oⁿ`) and the
/// alternate rendering some writers use for it — POJ `o͘ⁿ`, which reaches the
/// engine as ASCII `oonn`. `docs/phonetics/taigi-phonetics-reference.md` §3.2.2 and
/// §4 (row 58), plus `taigi-converter/src/tables.js` `POJ_FINAL_SUBS`, fix
/// `onn`/`oⁿ` as canonical, so `oonn` is an INPUT spelling only and never
/// appears in a dictionary column.
const NASAL_OO_CANONICAL_SPELLING: &str = "onn";
/// Alternate ASCII spelling (`"oonn"`) for the nasal final /ɔ̃/ (POJ `o͘ⁿ`, canonical TL `"onn"`).
pub const NASAL_OO_ALIAS_SPELLING: &str = "oonn";

/// Rewrite ONE canonical syllable into the alternate nasal-`oo` spelling
/// (`honn` → `hoonn`, `honnh4` → `hoonnh4`, `sionn` → `sioonn`), or `None`
/// when the syllable has no nasal final to respell.
///
/// **Per-syllable input only.** Expanding is unambiguous exactly because the
/// caller still holds the syllable boundaries: inside one syllable the letters
/// `onn` can only be the nasal final (`onn`, `onnh`, `ionn`, `ionnh` are the
/// only finals containing them, and no initial does). Across a seam the same
/// letters are an `o`-final meeting the next syllable's `nn`, or an `oo`-final
/// meeting `nng` — 滷卵 `loo|nng`, 可惡 `kho|onn` — and respelling there would
/// invent a key no one types. Callers therefore pass a single syllable, never
/// a fused multi-syllable key.
///
/// This is the direction the dictionary build runs, and it is the reason the
/// alias is handled at build time rather than at lookup time: the inverse fold
/// (`oonn`→`onn`) has to re-derive boundaries that are already lost by then,
/// which is what made the whole-buffer rule in [`TL_ENCODING_RULES`] destroy
/// real keys.
///
/// **One looser caller class**: code building a LOOKUP key (never a stored
/// one) may pass a fused multi-syllable body. Respelling is safe there for a
/// different reason — `oonn` never occurs in a canonical key, so an alias key
/// is disjoint from every stored key by construction. A respelling that lands
/// across a seam therefore yields a key nothing is indexed under: a dead
/// lookup, never a wrong hit. Two such callers exist — `composing::continuous`'s
/// custom-dictionary map (user rows cannot be reached by the build) and
/// `lexicon::continuous`'s face guards (they reconstruct a fused face to check
/// a key against).
pub fn nasal_oo_alias_spelling(syllable: &str) -> Option<String> {
    syllable
        .contains(NASAL_OO_CANONICAL_SPELLING)
        .then(|| syllable.replace(NASAL_OO_CANONICAL_SPELLING, NASAL_OO_ALIAS_SPELLING))
}

/// Canonicalize one POJ-shaped syllable token into its **POJ ASCII** form
/// (no POJ→TL spelling fold), returning `(canonical_toneless, tone_digit)`
/// on phonotactic success.
///
/// Pipeline: `strip_tone_mark` (extract tone, fold NFD → NFC bare),
/// `to_lowercase`, [`normalize_to_poj`] (encoding-only `o͘`→`oo` /
/// `ⁿ`→`nn` / `ᴺ`→`nn`). Phonotactic validity is checked by routing
/// through [`normalize_to_tl`] + `split_initial_final` against the TL
/// initials × finals table — POJ source rows that pass TL validation
/// after fold are accepted, but the emitted key is the **POJ ASCII**
/// shape (e.g. `chit`, `goa`, `toa`, `che`), distinct from the TL forms
/// (`tsit`, `gua`, `tua`, `tse`).
///
/// Used by `engine/build-helpers/fst-builder` `build-syllables` to emit
/// the `poj:` family of the v3.5.9 B-1 tagged-single-FST syllable
/// inventory (`syllables.fst`). See
/// `docs/engine/syllabifier.md` § Family-split rationale.
pub fn canonicalize_poj_syllable(token: &str) -> Option<(String, String)> {
    let (bare, tone) = strip_tone_mark(token);
    let lowered = bare.to_lowercase();
    // Phonotactic gate via TL tables (shared with TL path) — POJ rows
    // that fail TL phonotactics after fold are dictionary anomalies.
    split_initial_final(&normalize_to_tl(&lowered))?;
    Some((normalize_to_poj(&lowered), tone))
}

/// Parse a syllable into `(initial, final, tone)`. Returns `None` when the
/// syllable cannot be split. Inferred tones: `4` for stop finals, `1` otherwise.
///
/// Currently only used by this module's unit tests — the runtime
/// `*_display_to_*_display` path uses `strip_tone_mark` + `split_initial_final`
/// directly. Kept as a primitive for future callers.
#[cfg(test)]
fn parse_syllable(text: &str) -> Option<(String, String, String)> {
    let (bare, tone) = strip_tone_mark(text);
    let normalized = normalize_to_tl(&bare.to_lowercase());
    let (initial, final_str) = split_initial_final(&normalized)?;
    let final_tone = if tone.is_empty() {
        if is_stop_tone(&final_str) { "4" } else { "1" }.to_string()
    } else {
        tone
    };
    Some((initial, final_str, final_tone))
}

#[cfg(test)]
mod tests {
    use super::*;

    // is_stop_tone. SOURCE: phonetics.test.js + iOS + Android.

    #[test]
    fn is_stop_tone_cases() {
        assert!(is_stop_tone("ap"));
        assert!(is_stop_tone("at"));
        assert!(is_stop_tone("ak"));
        assert!(is_stop_tone("ah"));
        assert!(!is_stop_tone("a"));
        assert!(!is_stop_tone("an"));
        assert!(!is_stop_tone("ang"));
        assert!(is_stop_tone("annh"));
    }

    // split_initial_final. SOURCE: the former iOS / Android phonetics
    // tests — both add cases beyond JS.

    #[test]
    fn split_initial_final_valid() {
        let cases = [
            ("ka", "k", "a"),
            ("tshiu", "tsh", "iu"),
            ("a", "", "a"),
            ("ng", "", "ng"),
            ("m", "", "m"),
            ("phang", "ph", "ang"),
            ("iang", "", "iang"),
            ("oo", "", "oo"),
        ];
        for (input, init, fin) in cases {
            let result = split_initial_final(input);
            assert_eq!(
                result.as_ref().map(|(i, _)| i.as_str()),
                Some(init),
                "initial of {input}"
            );
            assert_eq!(
                result.as_ref().map(|(_, f)| f.as_str()),
                Some(fin),
                "final of {input}"
            );
        }
    }

    #[test]
    fn split_initial_final_invalid_returns_none() {
        assert!(split_initial_final("xyz").is_none());
    }

    // parse_syllable. SOURCE: phonetics.test.js + iOS + Android.

    #[test]
    fn parse_syllable_simple() {
        let cases = [
            ("ka2", "k", "a", "2"),
            ("kang1", "k", "ang", "1"),
            ("a1", "", "a", "1"),
            ("k\u{00e1}", "k", "a", "2"),
            ("kah", "k", "ah", "4"),
            ("ka", "k", "a", "1"),
            ("pha3", "ph", "a", "3"),
            ("tshiu7", "tsh", "iu", "7"),
        ];
        for (input, init, fin, tone) in cases {
            let r = parse_syllable(input)
                .unwrap_or_else(|| panic!("parse_syllable({input}) returned None"));
            assert_eq!(r.0, init, "initial of {input}");
            assert_eq!(r.1, fin, "final of {input}");
            assert_eq!(r.2, tone, "tone of {input}");
        }
    }

    #[test]
    fn parse_syllable_poj_forms() {
        let cases = [
            ("chhi2", "tsh", "i", "2"),
            ("koa1", "k", "ua", "1"),
            ("koe1", "k", "ue", "1"),
            ("peng5", "p", "ing", "5"),
        ];
        for (input, init, fin, tone) in cases {
            let r = parse_syllable(input)
                .unwrap_or_else(|| panic!("parse_syllable({input}) returned None"));
            assert_eq!(r.0, init);
            assert_eq!(r.1, fin);
            assert_eq!(r.2, tone);
        }
    }

    #[test]
    fn parse_syllable_syllabic_consonants() {
        let r = parse_syllable("ng5").unwrap();
        assert_eq!(r, ("".into(), "ng".into(), "5".into()));
        let r = parse_syllable("m7").unwrap();
        assert_eq!(r, ("".into(), "m".into(), "7".into()));
    }

    #[test]
    fn parse_syllable_invalid_returns_none() {
        assert!(parse_syllable("xyz").is_none());
    }

    // SOURCE: dictionary.csv tl_num samples — exercises the POJ→TL
    // normalization path because real CSV rows still carry POJ-shaped
    // fragments like `chiau2`, `choa7`, `eng1`, plus non-ASCII forms
    // `peⁿ5`, `so͘3`. Pinned by v3.5.8 Phase 2 (syllables.fst builder).

    #[test]
    fn canonicalize_syllable_poj_shaped_inputs() {
        let cases = [
            ("chiau2", "tsiau", "2"),
            ("chha1", "tsha", "1"),
            ("choa7", "tsua", "7"),
            ("eng1", "ing", "1"),
            ("pek4", "pik", "4"),
            ("koe1", "kue", "1"),
            ("peng5", "ping", "5"),
        ];
        for (input, expected_canonical, expected_tone) in cases {
            let (canonical, tone) = canonicalize_syllable(input)
                .unwrap_or_else(|| panic!("canonicalize_syllable({input}) returned None"));
            assert_eq!(canonical, expected_canonical, "canonical of {input}");
            assert_eq!(tone, expected_tone, "tone of {input}");
        }
    }

    #[test]
    fn canonicalize_syllable_non_ascii_inputs() {
        // `ⁿ` (U+207F) → `nn`, `o͘` (o + U+0358) → `oo` per normalize_to_tl.
        let cases = [
            ("peⁿ5", "penn", "5"),
            ("so͘3", "soo", "3"),
            ("tsiuⁿ7", "tsiunn", "7"),
            ("pho͘5", "phoo", "5"),
        ];
        for (input, expected_canonical, expected_tone) in cases {
            let (canonical, tone) = canonicalize_syllable(input)
                .unwrap_or_else(|| panic!("canonicalize_syllable({input}) returned None"));
            assert_eq!(canonical, expected_canonical, "canonical of {input}");
            assert_eq!(tone, expected_tone, "tone of {input}");
        }
    }

    #[test]
    fn canonicalize_syllable_pure_tl_inputs() {
        let cases = [
            ("tai5", "tai", "5"),
            ("bak4", "bak", "4"),
            ("khih4", "khih", "4"),
            ("m7", "m", "7"),
            ("ng5", "ng", "5"),
            ("oo7", "oo", "7"),
            ("uainn3", "uainn", "3"),
        ];
        for (input, expected_canonical, expected_tone) in cases {
            let (canonical, tone) = canonicalize_syllable(input)
                .unwrap_or_else(|| panic!("canonicalize_syllable({input}) returned None"));
            assert_eq!(canonical, expected_canonical, "canonical of {input}");
            assert_eq!(tone, expected_tone, "tone of {input}");
        }
    }

    #[test]
    fn canonicalize_syllable_toneless_inputs() {
        // No tone supplied — bare canonical returned with empty tone string.
        let cases = [
            ("tai", "tai"),
            ("bak", "bak"),
            ("m", "m"),
            ("ng", "ng"),
            ("oo", "oo"),
            ("choa", "tsua"),
        ];
        for (input, expected_canonical) in cases {
            let (canonical, tone) = canonicalize_syllable(input)
                .unwrap_or_else(|| panic!("canonicalize_syllable({input}) returned None"));
            assert_eq!(canonical, expected_canonical, "canonical of {input}");
            assert_eq!(tone, "", "expected empty tone for toneless {input}");
        }
    }

    #[test]
    fn canonicalize_syllable_invalid_returns_none() {
        // Initial-without-final, unknown letters, malformed dual-marked
        // (combining mark + trailing digit) all reject.
        let cases = ["", "tsh", "kh", "xyz", "tj", "qq", "bx", "tn̄g6", "123"];
        for input in cases {
            assert!(
                canonicalize_syllable(input).is_none(),
                "canonicalize_syllable({input:?}) should be None"
            );
        }
    }

    #[test]
    fn is_valid_syllable_matches_canonicalize() {
        for input in ["tai5", "choa7", "peⁿ5", "ng", ""] {
            assert_eq!(
                is_valid_syllable(input),
                canonicalize_syllable(input).is_some(),
                "is_valid_syllable / canonicalize_syllable disagree on {input:?}",
            );
        }
    }

    #[test]
    fn nasal_oo_alias_spelling_respells_the_nasal_final() {
        // Every shape the dictionary build hands over: bare, stop coda,
        // medial, and carrying an explicit tone digit (the digit must survive
        // so the numeric-tone key family gets an alias too).
        // trace: "honn" contains "onn" → replace → "hoonn"
        for (canonical, alias) in [
            ("honn", "hoonn"),
            ("honnh", "hoonnh"),
            ("sionn", "sioonn"),
            ("onn", "oonn"),
            ("honn3", "hoonn3"),
            ("honnh4", "hoonnh4"),
        ] {
            assert_eq!(
                nasal_oo_alias_spelling(canonical).as_deref(),
                Some(alias),
                "{canonical:?} should respell to {alias:?}",
            );
        }
    }

    #[test]
    fn nasal_oo_alias_spelling_is_none_without_a_nasal_final() {
        for canonical in ["hoo", "tai", "nng", "loo", "tsiah", ""] {
            assert_eq!(nasal_oo_alias_spelling(canonical), None, "{canonical:?}");
        }
    }

    #[test]
    fn tl_encoding_rules_carry_no_whole_buffer_nasal_fold() {
        // Regression pin. `oonn→onn` is unsound at the whole-buffer scope this
        // list is applied at: it fires across a syllable seam and loses real
        // keys (滷卵 `lo͘nng` → `loonng` → `lonng`; 可惡 `khooⁿ` → `khonn`).
        // The per-syllable list keeps it — `canonical_tl_form` relies on it to
        // hold the cross-mode identity (Core Principle #6) together.
        assert!(
            !TL_ENCODING_RULES.iter().any(|(find, _)| *find == "oonn"),
            "TL_ENCODING_RULES is applied whole-buffer and must not fold across a syllable seam",
        );
        assert!(
            NORMALIZE_TO_TL_RULES
                .iter()
                .any(|(find, _)| *find == "oonn"),
            "the per-syllable list keeps the fold",
        );
    }

    #[test]
    fn normalize_to_poj_encoding_only() {
        // Encoding fixes apply, but POJ→TL spelling rules do NOT.
        assert_eq!(normalize_to_poj("so\u{0358}"), "soo");
        assert_eq!(normalize_to_poj("pe\u{207f}"), "penn");
        assert_eq!(normalize_to_poj("a\u{1d3a}"), "ann");
        // POJ-shaped spellings preserved (would fold to TL via NORMALIZE_TO_TL_RULES).
        assert_eq!(normalize_to_poj("chiah"), "chiah");
        assert_eq!(normalize_to_poj("goa"), "goa");
        assert_eq!(normalize_to_poj("koe"), "koe");
        assert_eq!(normalize_to_poj("peng"), "peng");
        assert_eq!(normalize_to_poj("pek"), "pek");
    }

    #[test]
    fn normalize_to_poj_legacy_ou_alias_fires_on_ascii() {
        // Codex pre-impl B-1 SHOULD (2026-05-20): `ou → oo` is the legacy
        // alias shared with NORMALIZE_TO_TL_RULES — a forward guard so a
        // future dirty `sou*` / `kou*` source row cannot leak as a
        // literal `poj:sou` while validating phonotactically via TL's
        // `soo` fold. Current `dictionary.csv` has zero `poj_num` rows
        // containing `ou`, so this is no-op against today's data; the
        // pin captures the contract so a later asset audit catches
        // accidental drift.
        assert_eq!(normalize_to_poj("sou"), "soo");
        assert_eq!(normalize_to_poj("kou"), "koo");
        // The phonotactic gate then accepts these as valid via TL's
        // `soo` / `koo` finals → emit POJ ASCII forms.
        let (poj, tone) = canonicalize_poj_syllable("sou2").expect("sou2 must canonicalize");
        assert_eq!(poj, "soo");
        assert_eq!(tone, "2");
    }

    #[test]
    fn canonicalize_poj_syllable_preserves_poj_shape() {
        let cases = [
            ("chit8", "chit", "8"),
            ("goa2", "goa", "2"),
            ("toa7", "toa", "7"),
            ("che1", "che", "1"),
            ("koe1", "koe", "1"),
            ("peng5", "peng", "5"),
            ("pek4", "pek", "4"),
            ("chiau2", "chiau", "2"),
        ];
        for (input, expected_canonical, expected_tone) in cases {
            let (canonical, tone) = canonicalize_poj_syllable(input)
                .unwrap_or_else(|| panic!("canonicalize_poj_syllable({input}) returned None"));
            assert_eq!(canonical, expected_canonical, "canonical of {input}");
            assert_eq!(tone, expected_tone, "tone of {input}");
        }
    }

    #[test]
    fn canonicalize_poj_syllable_non_ascii_inputs() {
        // Encoding-only rules collapse `o͘` / `ⁿ` to ASCII; POJ spelling
        // is preserved otherwise.
        let cases = [
            ("peⁿ5", "penn", "5"),
            ("so͘3", "soo", "3"),
            ("tsiuⁿ7", "tsiunn", "7"),
            ("pho͘5", "phoo", "5"),
        ];
        for (input, expected_canonical, expected_tone) in cases {
            let (canonical, tone) = canonicalize_poj_syllable(input)
                .unwrap_or_else(|| panic!("canonicalize_poj_syllable({input}) returned None"));
            assert_eq!(canonical, expected_canonical, "canonical of {input}");
            assert_eq!(tone, expected_tone, "tone of {input}");
        }
    }

    #[test]
    fn canonicalize_poj_syllable_pure_tl_inputs_passthrough() {
        // Pure-TL spellings (`tai`, `bak`, `tsh*`) round-trip unchanged
        // — POJ inventory accepts them when the source row's poj_num
        // mirrors tl_num (≈ half of dictionary.csv rows).
        let cases = [
            ("tai5", "tai", "5"),
            ("bak4", "bak", "4"),
            ("tshiu7", "tshiu", "7"),
        ];
        for (input, expected_canonical, expected_tone) in cases {
            let (canonical, tone) = canonicalize_poj_syllable(input)
                .unwrap_or_else(|| panic!("canonicalize_poj_syllable({input}) returned None"));
            assert_eq!(canonical, expected_canonical, "canonical of {input}");
            assert_eq!(tone, expected_tone, "tone of {input}");
        }
    }

    #[test]
    fn canonicalize_poj_syllable_invalid_returns_none() {
        // Same phonotactic gate as TL (shared TL initials × finals
        // table) — initial-without-final, unknown letters, malformed
        // dual-marked all reject.
        let cases = ["", "tsh", "kh", "xyz", "tj", "qq", "bx", "tn̄g6", "123"];
        for input in cases {
            assert!(
                canonicalize_poj_syllable(input).is_none(),
                "canonicalize_poj_syllable({input:?}) should be None"
            );
        }
    }

    #[test]
    fn canonicalize_poj_syllable_differs_from_tl_on_divergent_rows() {
        // Pin the contract: POJ-shaped inputs whose TL form differs MUST
        // keep their POJ shape under canonicalize_poj_syllable, while
        // canonicalize_syllable folds to TL.
        let divergent_pairs = [
            ("chit8", "chit", "tsit"),
            ("goa2", "goa", "gua"),
            ("toa7", "toa", "tua"),
            ("che1", "che", "tse"),
            ("koe1", "koe", "kue"),
            ("peng5", "peng", "ping"),
            ("pek4", "pek", "pik"),
        ];
        for (input, expected_poj, expected_tl) in divergent_pairs {
            let (poj_form, _) = canonicalize_poj_syllable(input).unwrap();
            let (tl_form, _) = canonicalize_syllable(input).unwrap();
            assert_eq!(poj_form, expected_poj, "POJ canonical of {input}");
            assert_eq!(tl_form, expected_tl, "TL canonical of {input}");
            assert_ne!(poj_form, tl_form, "POJ/TL must differ for {input}");
        }
    }

    #[test]
    fn canonicalize_tl_syllable_preserves_tl_eng_without_affecting_poj_fold() {
        assert_eq!(
            canonicalize_tl_syllable("teng2"),
            Some(("teng".to_string(), "2".to_string()))
        );
        assert_eq!(
            canonicalize_tl_syllable("eng1"),
            Some(("eng".to_string(), "1".to_string()))
        );
        assert_eq!(
            canonicalize_tl_syllable("tseng7"),
            Some(("tseng".to_string(), "7".to_string()))
        );
        assert_eq!(
            canonicalize_tl_syllable("phek4"),
            Some(("phik".to_string(), "4".to_string()))
        );
        assert_eq!(
            canonicalize_syllable("teng2"),
            Some(("ting".to_string(), "2".to_string()))
        );
        assert_eq!(
            canonicalize_poj_syllable("cheng5"),
            Some(("cheng".to_string(), "5".to_string()))
        );
    }
}

#[cfg(test)]
mod khinsiann_flag_tests {
    use super::tl_syllable_khinsiann_flags;

    #[test]
    fn flags_mark_the_syllable_after_a_double_hyphen() {
        assert_eq!(
            tl_syllable_khinsiann_flags("kì--khí-lâi"),
            vec![false, true, false]
        );
        assert_eq!(tl_syllable_khinsiann_flags("iā sī"), vec![false, false]);
        assert_eq!(tl_syllable_khinsiann_flags("--ah"), vec![true]);
        assert_eq!(tl_syllable_khinsiann_flags("khiah"), vec![false]);
        assert!(tl_syllable_khinsiann_flags("").is_empty());
    }

    #[test]
    fn typed_syllable_walk_sh_accepts_nnh_short_alias_with_backtracking() {
        use super::typed_syllable_walk;
        use crate::InputMode;

        assert_eq!(
            typed_syllable_walk(InputMode::Sh, "hol", "honnh").map(|w| (w.ends, w.typed_consumed)),
            Some((vec![3], true))
        );
        assert_eq!(
            typed_syllable_walk(InputMode::Sh, "hol4", "honnh").map(|w| (w.ends, w.typed_consumed)),
            Some((vec![4], true))
        );
        assert_eq!(typed_syllable_walk(InputMode::Sh, "hol5", "honnh"), None);
        assert_eq!(
            typed_syllable_walk(InputMode::Sh, "holh", "honnh").map(|w| (w.ends, w.typed_consumed)),
            Some((vec![4], true))
        );
        assert_eq!(
            typed_syllable_walk(InputMode::Sh, "holh4", "honnh")
                .map(|w| (w.ends, w.typed_consumed)),
            Some((vec![5], true))
        );
        assert_eq!(
            typed_syllable_walk(InputMode::Sh, "ho", "honnh").map(|w| (w.ends, w.typed_consumed)),
            Some((vec![], true))
        );
        assert_eq!(
            typed_syllable_walk(InputMode::Sh, "hzlhi", "huann-hí")
                .map(|w| (w.ends, w.typed_consumed)),
            Some((vec![3, 5], true))
        );
        assert_eq!(
            typed_syllable_walk(InputMode::Sh, "delhi", "khennh-hi")
                .map(|w| (w.ends, w.typed_consumed)),
            Some((vec![3, 5], true))
        );
        assert_eq!(
            typed_syllable_walk(InputMode::Sh, "delhhi", "khennh-hi")
                .map(|w| (w.ends, w.typed_consumed)),
            Some((vec![4, 6], true))
        );
        // D2: accepts both primary diphthong+coda (`tjwzn`) and medial+packed alias (`tjwud`).
        for (typed, expected) in [
            ("tjwzn", Some((vec![2, 5], true))),
            ("tj5wzn5", Some((vec![3, 7], true))),
            ("tjwz", Some((vec![2], true))),
            ("tjwud", Some((vec![2, 5], true))),
            ("tj5wud5", Some((vec![3, 7], true))),
            ("tjwu", Some((vec![2], true))),
        ] {
            assert_eq!(
                typed_syllable_walk(InputMode::Sh, typed, "tâi-uân")
                    .map(|w| (w.ends, w.typed_consumed)),
                expected,
                "typed={typed}"
            );
        }
    }
}
