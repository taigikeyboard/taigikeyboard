//! Custom-dictionary cross-mode search-key derivation (v3.6.1 R3).
//!
//! WRITE ([`derive_custom_search_keys`]): from a stored raw custom-dictionary
//! roman, materialize the full {tl, poj, tps} × {num, notone, abbrev} (+ TPS
//! er/or dialect variant) search-key bundle. A query typed in ANY input mode
//! (TL / POJ / TPS-Bopomofo) can then find the entry, mirroring the system
//! dictionary's three-family FST (`dictionary/build/create_fst.py:128-144`).
//!
//! QUERY ([`derive_custom_query_key`]): from the user's current raw input +
//! settings input mode, produce the single family-native key tagged with its
//! primary form. The platform matches it against the entry's {primary-form,
//! abbrev} rows in the same family.
//!
//! Byte-identity contract: the custom search keys are matched ONLY within
//! `custom_dictionary.db`'s own SQLite query — never against the system FST —
//! so they need NOT byte-match the build pipeline. The invariant that matters
//! is WRITE-key == QUERY-key for the same word in the same family, which holds
//! because both sides flow through THIS module's ops. The raw `roman` column
//! and the engine's `composing::shadow::custom_toneless_key` lattice path are
//! untouched (they read `roman`, not these keys).

use crate::api::{
    contains_tps, parse_input_mode, poj_display_to_tl_display, tl_display_to_poj_display,
    tl_display_to_tps, to_tone_number, tone_digits_to_marks, InputMode,
};
use crate::case_transform::{full_uppercase_tone_string, match_case};
use crate::derivation::{derive_abbrev, derive_notone};
use crate::display_rewrite::tl_display_keeping_tl_finals;
use crate::key_family::KeyFamily;
use crate::syllable::strip_tone_mark;
use crate::tps::{
    from_zhuyin, is_tps_tone_mark, normalize_tps_lookup_scalar, tl_syllable_tokens,
    tps_abbrev_from_tl, tps_notone_from_tl, tps_notone_or_variant, tps_num_from_tl,
};
use std::collections::HashSet;

/// Forms — mirror the existing `notone` / `abbrev` / `roman_num` columns.
const FORM_NUM: &str = "num";
const FORM_NOTONE: &str = "notone";
const FORM_ABBREV: &str = "abbrev";

/// One materialized search key. `family` / `form` are stable string tags
/// shared with the SQLite side table; `key` is the fused family-native search
/// string. `engine/userdata` writes and queries its side tables with it.
#[derive(Clone)]
pub struct CustomSearchKey {
    /// Key family tag (`"tl"`, `"poj"`, or `"tps"`).
    pub family: &'static str,
    /// Key normalization form (`"num"`, `"notone"`, or `"abbrev"`).
    pub form: &'static str,
    /// Fused family-native search key body.
    pub key: String,
}

/// WRITE side — full search-key bundle for a stored custom-dict roman.
pub fn derive_custom_search_keys(roman: &str) -> Vec<CustomSearchKey> {
    if roman.trim().is_empty() {
        return Vec::new();
    }
    let tl = custom_search_reading(roman);
    let poj = tl_display_to_poj_display(&tl);

    let mut keys = Vec::new();
    push_latin_family(&mut keys, KeyFamily::Tl, &tl);
    push_latin_family(&mut keys, KeyFamily::Poj, &poj);
    let no_numbers = without_number_tokens(&tl);
    push_tps_family(&mut keys, &no_numbers);
    push_sh_family(&mut keys, &no_numbers);
    // Ambiguous Latin spellings (no POJ-only markers) carrying TL `eng` [ɛŋ]
    // also index their TL `eng` / TPS `ㄝㄥ` / Sok-phah keys alongside the
    // POJ `ing` / `ㄧㄥ` fold above.
    if let Some(tl_literal) = tl_literal_custom_reading(roman) {
        if tl_literal != tl {
            let tl_literal_no_numbers = without_number_tokens(&tl_literal);
            push_latin_family(&mut keys, KeyFamily::Tl, &tl_literal);
            push_tps_family(&mut keys, &tl_literal_no_numbers);
            push_sh_family(&mut keys, &tl_literal_no_numbers);
        }
    }
    dedup_nonempty(keys)
}

/// Returns the TL reading preserving `eng` / `ek` when `roman` is Latin and
/// carries no POJ-only spelling (`ch`, `oa`, `oe`, `o͘`, `ⁿ`, `ᴺ`). `eng` and
/// `ek` themselves are no sign of POJ: TL spells its special finals with them.
pub fn tl_literal_custom_reading(roman: &str) -> Option<String> {
    if contains_tps(roman) || has_poj_only_spelling(roman) {
        None
    } else {
        Some(tl_display_keeping_tl_finals(roman))
    }
}

/// [`tl_literal_custom_reading`] with number tokens removed (TPS variant).
pub fn custom_tl_literal_tps_reading(roman: &str) -> Option<String> {
    tl_literal_custom_reading(roman).map(|reading| without_number_tokens(&reading))
}

fn has_poj_only_spelling(roman: &str) -> bool {
    tl_syllable_tokens(roman).any(|token| {
        // The tone mark sits on the vowels being looked for (`oân`).
        let lowered = strip_tone_mark(token).0.to_lowercase();
        lowered.starts_with("ch")
            || lowered.contains("oa")
            || lowered.contains("oe")
            || lowered.contains('\u{0358}')
            || lowered.contains('\u{207f}')
            || lowered.contains('\u{1d3a}')
    })
}

/// The TL reading the TL / POJ search keys of a stored custom-dictionary
/// roman are derived from, and the surface the engine measures a TL / POJ
/// custom entry's syllables on, so a row the store matched is judged on the
/// same reading (TPS reads [`custom_tps_reading`]). A Bopomofo dirty-row (the
/// DB schema does not forbid one) folds via `from_zhuyin`; a POJ / TL latin
/// display folds via
/// `poj_display_to_tl_display` (identity for TL input — it only rewrites
/// ch→ts / oa→ua etc.).
pub fn custom_search_reading(roman: &str) -> String {
    if contains_tps(roman) {
        from_zhuyin(roman)
    } else {
        poj_display_to_tl_display(roman)
    }
}

/// [`custom_search_reading`] as TPS measures it: without its number tokens,
/// which Bopomofo cannot spell (`Tâi-gí 2` → `Tâi-gí`). The TPS search keys,
/// and the engine's TPS reach, tone pin and walker edge key of a custom entry,
/// all read this one surface, so a row the store matched is judged on it.
pub fn custom_tps_reading(roman: &str) -> String {
    without_number_tokens(&custom_search_reading(roman))
}

/// `reading` minus its number tokens, preserving original separator runs
/// (`--`, `-`, spaces, and leading `--`) so downstream boundary checks
/// (`AbbrevQuery::admits_tl_reading`) see the entry's real khinsiann and
/// boundary-0 polarity; a reading with no number token comes back unchanged.
fn without_number_tokens(reading: &str) -> String {
    if !tl_syllable_tokens(reading).any(is_number_token) {
        return reading.to_owned();
    }
    let mut out = String::with_capacity(reading.len());
    let mut kept_any = false;
    let mut pending_khinsiann = false;
    let mut pos = 0usize;
    let bytes = reading.as_bytes();
    while pos < bytes.len() {
        let sep_start = pos;
        while pos < bytes.len() {
            let ch = reading[pos..].chars().next().unwrap();
            if !crate::tps::TL_SYLLABLE_SEPARATORS.contains(&ch) {
                break;
            }
            pos += ch.len_utf8();
        }
        let sep = &reading[sep_start..pos];
        let tok_start = pos;
        while pos < bytes.len() {
            let ch = reading[pos..].chars().next().unwrap();
            if crate::tps::TL_SYLLABLE_SEPARATORS.contains(&ch) {
                break;
            }
            pos += ch.len_utf8();
        }
        let token = &reading[tok_start..pos];
        if token.is_empty() {
            break;
        }
        if is_number_token(token) {
            pending_khinsiann |= sep.contains("--");
            continue;
        }
        let has_khinsiann = pending_khinsiann || sep.contains("--");
        pending_khinsiann = false;
        if kept_any {
            if has_khinsiann && !sep.contains("--") {
                out.push_str("--");
            } else {
                out.push_str(if sep.is_empty() { "-" } else { sep });
            }
        } else if sep_start == 0 {
            out.push_str(sep);
        } else if has_khinsiann {
            out.push_str("--");
        }
        out.push_str(token);
        kept_any = true;
    }
    out
}

/// A stored custom-dictionary roman as the Custom Dictionary list and the
/// candidates show it in `mode`, whichever spelling was saved. English shows
/// the saved spelling. TL and TPS read a Latin roman as TL (as
/// `stored_roman_mode` does), so a TL special final stays (`téng`, as
/// [`canonical_tl_form`] keeps it), unless it carries a POJ-only spelling
/// (`chêng` → `tsîng`); POJ reads it as POJ. The saved capitals stay
/// (`KENG-lâm`). A token that is not a syllable stays as written in TL / POJ;
/// TPS, which cannot spell it (`iPhone`, a stop syllable in a non-stop tone),
/// shows the whole saved spelling.
///
/// [`canonical_tl_form`]: crate::api::canonical_tl_form
pub fn custom_display_roman(roman: &str, mode: InputMode, or_maps_to_er: bool) -> String {
    let is_bopomofo = contains_tps(roman);
    let reading = || {
        let reading = if is_bopomofo {
            from_zhuyin(roman)
        } else if mode == InputMode::Poj || has_poj_only_spelling(roman) {
            poj_display_to_tl_display(roman)
        } else {
            tl_display_keeping_tl_finals(roman)
        };
        // A Bopomofo row folds to numeric TL (`thai5`); the list shows marks.
        tone_digits_to_marks(&reading)
    };
    match mode {
        InputMode::English => roman.to_owned(),
        InputMode::Tps if is_bopomofo => roman.to_owned(),
        InputMode::Tl | InputMode::Sh if is_bopomofo => reading(),
        InputMode::Poj if is_bopomofo => tl_display_to_poj_display(&reading()),
        InputMode::Tl | InputMode::Sh => with_saved_capitals(roman, &reading()),
        InputMode::Poj => with_saved_capitals(roman, &tl_display_to_poj_display(&reading())),
        InputMode::Tps => {
            if tl_syllable_tokens(roman).any(is_number_token) {
                return roman.to_owned();
            }
            let tps = tl_display_to_tps(&reading(), or_maps_to_er);
            // Latin left over is a token Bopomofo could not spell.
            if tps.chars().any(|c| c.is_ascii_alphanumeric()) {
                roman.to_owned()
            } else {
                tps
            }
        }
    }
}

/// `rendered` with the capitals of `saved`, token by token: the display
/// rewrites keep a syllable's first capital only. An all-capitals syllable
/// stays so whatever its new letter count (`CHHÁIⁿ` → `TSHÁINN`).
fn with_saved_capitals(saved: &str, rendered: &str) -> String {
    let is_all_capitals = |token: &str| {
        let mut letters = token
            .chars()
            .filter(|c| c.is_alphabetic() && !matches!(c, '\u{207f}' | '\u{1d3a}'))
            .peekable();
        letters.next_if(|c| c.is_uppercase()).is_some()
            && letters.peek().is_some()
            && letters.all(char::is_uppercase)
    };
    // The rewrites keep every `-` / space, so the tokens line up.
    saved
        .split_inclusive(['-', ' '])
        .zip(rendered.split_inclusive(['-', ' ']))
        .map(|(source, target)| {
            if is_all_capitals(source) {
                full_uppercase_tone_string(target)
            } else {
                match_case(target, source)
            }
        })
        .collect()
}

/// A token with a digit and no letter (`2`, `2.`, `101`) is no syllable. TPS
/// conversion would read its lone digit as a tone and leave a bare mark
/// (`2` → `ˋ`), so the TPS search keys skip it and the TPS list shows the
/// whole saved spelling.
fn is_number_token(token: &str) -> bool {
    token.chars().any(|c| c.is_ascii_digit()) && !token.chars().any(char::is_alphabetic)
}

/// READ side — single family-native key for the current input + mode. `None`
/// for empty / residue-only input.
pub fn derive_custom_query_key(input: &str, input_mode: &str) -> Option<CustomSearchKey> {
    if input.trim().is_empty() {
        return None;
    }
    // Effective family mirrors the composing dispatch TPS upgrade
    // (`composing::requests::handle_fetch_at_pos`): raw input carrying TPS
    // Bopomofo is TPS regardless of the settings mode. The keyboard's TPS
    // layout arrives as `input_mode = "tps"` (the only TPS wire — the engine
    // ships inside each app); a Bopomofo-free query takes the TL family.
    let family = if contains_tps(input) {
        KeyFamily::Tps
    } else {
        match parse_input_mode(input_mode) {
            InputMode::Poj => KeyFamily::Poj,
            InputMode::Sh => KeyFamily::Sh,
            InputMode::Tl | InputMode::Tps | InputMode::English => KeyFamily::Tl,
        }
    };

    let (form, key) = if family == KeyFamily::Tps {
        // TPS tone marks are spacing modifier letters, NOT ASCII digits, so the
        // tone-aware test is glyph presence; the toneless form additionally
        // strips them to match the stored `tps:notone` key.
        let tone_aware = input.chars().any(is_tps_tone_mark);
        let form = if tone_aware { FORM_NUM } else { FORM_NOTONE };
        (form, strip_tps_input(input, tone_aware))
    } else if family == KeyFamily::Sh {
        let tone_aware = input.chars().any(|c| c.is_ascii_digit());
        let form = if tone_aware { FORM_NUM } else { FORM_NOTONE };
        let key: String = input
            .chars()
            .filter(|c| *c != '-' && !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        (form, key)
    } else {
        let tone_aware = input.chars().any(|c| c.is_ascii_digit());
        if tone_aware {
            (FORM_NUM, fuse_latin_numeric(input))
        } else {
            (FORM_NOTONE, derive_notone(input))
        }
    };

    if key.is_empty() {
        return None;
    }
    Some(CustomSearchKey {
        family: family.tag(),
        form,
        key,
    })
}

/// READ side — the stored `notone` key a toneless walker edge body of
/// `mode`'s family equals, matched whole, never as a prefix. A TPS body
/// (`ㄉㄢㄙㆩ`) is already the fused toneless face the write side stores
/// (`tps_notone_from_tl`, plus its ㄜ→ㄛ variant row); a TL / POJ body
/// (`mtsaiiann`, `chiah`) folds through the same `derive_notone` the write
/// side's `tl:` / `poj:` `notone` keys do. English reads as TL, as
/// [`derive_custom_query_key`] does.
pub fn toneless_edge_key(body: &str, mode: InputMode) -> CustomSearchKey {
    let (family, key) = match mode {
        InputMode::Tps => (KeyFamily::Tps, body.to_owned()),
        InputMode::Poj => (KeyFamily::Poj, derive_notone(body)),
        InputMode::Sh => (
            KeyFamily::Sh,
            body.chars()
                .filter(|c| !c.is_ascii_digit())
                .map(|c| c.to_ascii_lowercase())
                .collect(),
        ),
        InputMode::Tl | InputMode::English => (KeyFamily::Tl, derive_notone(body)),
    };
    CustomSearchKey {
        family: family.tag(),
        form: FORM_NOTONE,
        key,
    }
}

fn push_latin_family(keys: &mut Vec<CustomSearchKey>, family: KeyFamily, display: &str) {
    push_key(
        keys,
        family,
        FORM_NUM,
        fuse_latin_numeric(&to_tone_number(display)),
    );
    push_key(keys, family, FORM_NOTONE, derive_notone(display));
    push_key(keys, family, FORM_ABBREV, derive_abbrev(display));
}

fn push_tps_family(keys: &mut Vec<CustomSearchKey>, tl: &str) {
    let num = tps_num_from_tl(tl);
    let notone = tps_notone_from_tl(tl);
    let abbrev = tps_abbrev_from_tl(tl);
    // Primary forms.
    push_key(keys, KeyFamily::Tps, FORM_NUM, num.clone());
    push_key(keys, KeyFamily::Tps, FORM_NOTONE, notone.clone());
    push_key(keys, KeyFamily::Tps, FORM_ABBREV, abbrev.clone());
    // er/or dialect variants — additional same-(family, form) rows (ㄜ→ㄛ) so a
    // query producing whichever glyph the user typed still matches. Empty when
    // the form carries no ㄜ.
    push_key(keys, KeyFamily::Tps, FORM_NUM, tps_notone_or_variant(&num));
    push_key(
        keys,
        KeyFamily::Tps,
        FORM_NOTONE,
        tps_notone_or_variant(&notone),
    );
    push_key(
        keys,
        KeyFamily::Tps,
        FORM_ABBREV,
        tps_notone_or_variant(&abbrev),
    );
}

fn push_sh_family(keys: &mut Vec<CustomSearchKey>, tl: &str) {
    // Sok-phah has no abbreviation keys (spec § Scope).
    // D1 Option A: emit primary `lh` plus per-syllable short alias `l` for `-nnh`.
    if let Some(variants) = crate::shorthand::sh_num_syllable_ends_variants_from_tl(tl) {
        for (sh_num, _) in variants {
            push_key(keys, KeyFamily::Sh, FORM_NUM, sh_num);
        }
    }
    if let Some(variants) = crate::shorthand::sh_notone_variants_from_tl(tl) {
        for sh_notone in variants {
            push_key(keys, KeyFamily::Sh, FORM_NOTONE, sh_notone);
        }
    }
}

fn push_key(keys: &mut Vec<CustomSearchKey>, family: KeyFamily, form: &'static str, key: String) {
    if !key.is_empty() {
        keys.push(CustomSearchKey {
            family: family.tag(),
            form,
            key,
        });
    }
}

fn dedup_nonempty(keys: Vec<CustomSearchKey>) -> Vec<CustomSearchKey> {
    let mut seen = HashSet::new();
    keys.into_iter()
        .filter(|k| seen.insert((k.family, k.form, k.key.clone())))
        .collect()
}

/// Lowercase a latin numeric form, take its base form, and drop hyphen +
/// space so it fuses to the stored `*:num` key shape (e.g. `guá-sī` →
/// `gua2-si7` → `gua2si7`).
///
/// [`taigi_unicode_base_form`] is what keeps the WRITE key (built from the
/// stored display roman, so `so͘2` / `kiaⁿ1`) and the QUERY key (built from the
/// raw keyboard buffer, so `soo2` / `kiann1`) on the same bytes — see
/// [`derive_notone`] for why the display glyphs cannot reach a key as-is. Both
/// sides run through this one function, so they cannot drift.
fn fuse_latin_numeric(numeric: &str) -> String {
    crate::taigi_unicode_base_form(&numeric.to_lowercase())
        .chars()
        .filter(|c| *c != '-' && *c != ' ')
        .collect()
}

/// Strip a raw TPS Bopomofo input to its fused search key: always drop hyphen +
/// whitespace; drop TPS tone marks too when `keep_tone_marks` is false (the
/// toneless `notone` form).
///
/// Tone-8 normalization: platform keyboards type the standalone modifier-letter
/// dot `U+02D9`, but the stored `tps:num` key uses the combining form `U+0307`
/// (`tps_num_from_tl` → `to_zhuyin(encode_safe=false)`). Canonicalize `U+02D9 →
/// U+0307` BEFORE classification so the kept (`num`) form matches the stored key
/// and the dropped (`notone`) form still strips it; the same scalar folds the
/// ㆳ glyph alias onto ㆪ ([`crate::fold_tps_glyph_alias`]) — mirrors
/// [`crate::key_family::tps_key_body`].
fn strip_tps_input(input: &str, keep_tone_marks: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch == '-' || ch.is_whitespace() {
            continue;
        }
        let normalized = normalize_tps_lookup_scalar(ch);
        if !keep_tone_marks && is_tps_tone_mark(normalized) {
            continue;
        }
        out.push(normalized);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Convenience: does the bundle contain a (family, form, key) row?
    fn has(keys: &[CustomSearchKey], family: &str, form: &str, key: &str) -> bool {
        keys.iter()
            .any(|k| k.family == family && k.form == form && k.key == key)
    }

    /// A query key counts as "findable" against a stored bundle when some
    /// stored row in the same family has the query's primary form OR `abbrev`
    /// and an equal key (the platform SQL matches `form IN (primary, abbrev)`).
    fn query_hits_stored(stored: &[CustomSearchKey], q: &CustomSearchKey) -> bool {
        stored.iter().any(|k| {
            k.family == q.family && (k.form == q.form || k.form == FORM_ABBREV) && k.key == q.key
        })
    }

    // trace: roman="chiah" (POJ spelling of 食/tsia̍h, toneless). canonical TL =
    // poj_display_to_tl_display("chiah") = "tsiah"; poj = "chiah".
    #[test]
    fn poj_stored_is_findable_via_tl_and_poj() {
        let stored = derive_custom_search_keys("chiah");
        assert!(has(&stored, "tl", FORM_NOTONE, "tsiah"));
        assert!(has(&stored, "poj", FORM_NOTONE, "chiah"));

        let q_tl = derive_custom_query_key("tsiah", "tl").unwrap();
        assert!(
            query_hits_stored(&stored, &q_tl),
            "TL query must find POJ-stored entry"
        );
        let q_poj = derive_custom_query_key("chiah", "poj").unwrap();
        assert!(
            query_hits_stored(&stored, &q_poj),
            "POJ query must find POJ-stored entry"
        );
    }

    // trace: a number token is no syllable, so the TPS keys skip it rather than
    // read the digit as a tone. "Tâi-gí 2": tâi = t ㄉ ai ㄞ 5 ˊ, gí = g ㆣ i ㄧ 2 ˋ
    // → num "ㄉㄞˊㆣㄧˋ" (not "ㄉㄞˊㆣㄧˋˋ"), notone "ㄉㄞㆣㄧ", abbrev "ㄉㆣ".
    // "Tâi-uân 101": uân = u ㄨ an ㄢ 5 ˊ → notone "ㄉㄞㄨㄢ" (not "ㄉㄞㄨㄢ01").
    // "2" and "7-11" leave no TPS key, so a lone `ˋ` query does not find "2".
    #[test]
    fn tps_keys_skip_a_number_token() {
        let stored = derive_custom_search_keys("Tâi-gí 2");
        assert!(has(&stored, "tps", FORM_NUM, "ㄉㄞˊㆣㄧˋ"));
        assert!(has(&stored, "tps", FORM_NOTONE, "ㄉㄞㆣㄧ"));
        assert!(has(&stored, "tps", FORM_ABBREV, "ㄉㆣ"));
        assert!(!has(&stored, "tps", FORM_NUM, "ㄉㄞˊㆣㄧˋˋ"));

        let stored = derive_custom_search_keys("Tâi-uân 101");
        assert!(has(&stored, "tps", FORM_NOTONE, "ㄉㄞㄨㄢ"));
        assert!(!has(&stored, "tps", FORM_NOTONE, "ㄉㄞㄨㄢ01"));

        for saved in ["2", "7-11"] {
            let stored = derive_custom_search_keys(saved);
            assert!(stored.iter().all(|k| k.family != "tps"), "{saved}");
        }
    }

    #[test]
    fn custom_tps_reading_preserves_separators_when_dropping_number_tokens() {
        assert_eq!(custom_tps_reading("kì--khí-lâi 2"), "kì--khí-lâi");
        assert_eq!(custom_tps_reading("kì--2-khí"), "kì--khí");
        assert_eq!(custom_tps_reading("tán--1-ē"), "tán--ē");
        assert_eq!(custom_tps_reading("--kài-hó 2"), "--kài-hó");
        assert_eq!(custom_tps_reading("--2-khí-lâi"), "--khí-lâi");
        assert_eq!(custom_tps_reading("--2 3-khí-lâi"), "--khí-lâi");
        assert_eq!(custom_tps_reading("tâi 101 pak"), "tâi pak");
        assert_eq!(custom_tps_reading("tâi--101--pak"), "tâi--pak");
        assert_eq!(custom_tps_reading("2 tâi-gí"), "tâi-gí");
        assert_eq!(custom_tps_reading("2 --tńg-khì"), "--tńg-khì");
        assert_eq!(custom_tps_reading("101"), "");
        assert_eq!(
            custom_tl_literal_tps_reading("têng--khí 2").as_deref(),
            Some("têng--khí")
        );
    }

    // trace: roman="tsiah" (TL). canonical TL = "tsiah"; poj = "chiah".
    #[test]
    fn tl_stored_is_findable_via_poj() {
        let stored = derive_custom_search_keys("tsiah");
        let q_poj = derive_custom_query_key("chiah", "poj").unwrap();
        assert!(
            query_hits_stored(&stored, &q_poj),
            "POJ query must find TL-stored entry"
        );
    }

    // The Bopomofo a TPS user types for 食 IS tps_notone_from_tl("tsiah").
    // Storing the latin form must make that Bopomofo query hit, and the query
    // must classify as the tps family from the raw input (not the settings).
    #[test]
    fn tps_bopomofo_query_finds_latin_stored() {
        let stored = derive_custom_search_keys("tsiah");
        let bopomofo = tps_notone_from_tl("tsiah");
        assert!(!bopomofo.is_empty());
        // input_mode "tl" on purpose — effective family must upgrade to tps
        // because the raw input contains Bopomofo.
        let q = derive_custom_query_key(&bopomofo, "tl").unwrap();
        assert_eq!(q.family, "tps");
        assert_eq!(q.form, FORM_NOTONE);
        assert!(
            query_hits_stored(&stored, &q),
            "TPS query must find latin-stored entry"
        );
    }

    // INVARIANT_CUSTOM_DERIVATION_MATCHES_INPUT_NORMALIZER (behavioral-invariants.md §10)
    // trace: roman="chia̍h" (POJ display, tone 8). tl num = to_tone_number(
    // "tsia̍h") fused = "tsiah8"; user typing TL numeric "tsiah8" hits it.
    #[test]
    fn tone_aware_cross_mode_num() {
        let stored = derive_custom_search_keys("chia̍h");
        assert!(has(&stored, "tl", FORM_NUM, "tsiah8"));
        let q = derive_custom_query_key("tsiah8", "tl").unwrap();
        assert_eq!(q.form, FORM_NUM);
        assert!(query_hits_stored(&stored, &q));
    }

    // trace: roman="guá-sī" (我是). tl abbrev = "gs"; user typing "gs" toneless
    // produces (tl, notone, "gs") which the platform matches against the
    // stored abbrev row.
    #[test]
    fn abbrev_cross_form_match() {
        let stored = derive_custom_search_keys("guá-sī");
        assert!(has(&stored, "tl", FORM_ABBREV, "gs"));
        let q = derive_custom_query_key("gs", "tl").unwrap();
        assert!(
            query_hits_stored(&stored, &q),
            "abbrev row must satisfy a notone-form query"
        );
    }

    // 食 (chia̍h / tsia̍h, tone 8): the stored tps:num key uses the combining
    // dot U+0307; a TPS keyboard types the standalone modifier dot U+02D9. The
    // query must normalize U+02D9 → U+0307 so the tone-aware TPS lookup hits.
    #[test]
    fn tps_tone8_query_normalizes_modifier_dot_to_combining() {
        let stored = derive_custom_search_keys("chia̍h");
        let stored_num = stored
            .iter()
            .find(|k| k.family == "tps" && k.form == FORM_NUM)
            .expect("tps num key present");
        assert!(
            stored_num.key.contains('\u{0307}'),
            "stored tps:num uses combining U+0307"
        );
        // Simulate the keyboard tone-8 form (standalone dot U+02D9).
        let keyboard_input = stored_num.key.replace('\u{0307}', "\u{02d9}");
        assert!(keyboard_input.contains('\u{02d9}'));
        let q = derive_custom_query_key(&keyboard_input, "tl").unwrap();
        assert_eq!(q.family, "tps");
        assert_eq!(q.form, FORM_NUM, "tone mark present → num form");
        assert_eq!(q.key, stored_num.key, "U+02D9 normalized back to U+0307");
        assert!(query_hits_stored(&stored, &q));
    }

    // ㆳ is ㆪ encoded twice: a query typed with either glyph is one key.
    #[test]
    fn tps_query_folds_the_innn_glyph_onto_inn() {
        for (innn, inn) in [("ㄒㆳ", "ㄒㆪ"), ("ㄒㆳˋ", "ㄒㆪˋ")] {
            let q = derive_custom_query_key(innn, "tl").unwrap();
            let expected = derive_custom_query_key(inn, "tl").unwrap();
            assert_eq!(
                (q.family, q.form, q.key),
                (expected.family, expected.form, expected.key),
                "{innn}"
            );
        }
    }

    // 2026-08-28 user report (backlog B1): custom entry `băng-só͘-khó͘` (絆創膏).
    // POJ writes the vowel /ɔ/ as `o` + U+0358; the raw keyboard buffer holds
    // the ASCII `oo` the user typed (the oo double-tap rewrite is display-only).
    // trace: stored poj display = "băng-só͘-khó͘"; derive_notone lowercases,
    // folds U+0358 → "o", NFD-strips the breve + acutes → "bangsookhoo" — the
    // same bytes the POJ query "bangsookhoo" produces. Pre-fix the stored key
    // was "bangsokho", so the entry died at the SECOND `o` under the platform
    // prefix match.
    #[test]
    fn poj_oo_dot_entry_is_findable_by_ascii_oo_query() {
        let stored = derive_custom_search_keys("băng-só͘-khó͘");
        assert!(has(&stored, "poj", FORM_NOTONE, "bangsookhoo"));
        assert!(has(&stored, "tl", FORM_NOTONE, "bangsookhoo"));

        let q_poj = derive_custom_query_key("bangsookhoo", "poj").unwrap();
        assert!(
            query_hits_stored(&stored, &q_poj),
            "POJ ASCII `oo` query must find an `o͘`-stored entry"
        );
        // TL control — this path was never broken.
        let q_tl = derive_custom_query_key("bangsookhoo", "tl").unwrap();
        assert!(query_hits_stored(&stored, &q_tl));
    }

    // Same fold in the tone-aware branch: the stored `poj:num` key is built
    // from the display form (`bang9so͘2kho͘2`), the query from the raw buffer
    // (`bang9soo2khoo2`).
    #[test]
    fn poj_oo_dot_entry_is_findable_by_numeric_ascii_query() {
        let stored = derive_custom_search_keys("băng-só͘-khó͘");
        assert!(has(&stored, "poj", FORM_NUM, "bang9soo2khoo2"));
        let q = derive_custom_query_key("bang9soo2khoo2", "poj").unwrap();
        assert_eq!(q.form, FORM_NUM);
        assert!(query_hits_stored(&stored, &q));
    }

    // Nasal sibling of the same defect: POJ display `kiaⁿ` → `to_tone_number`
    // keeps ⁿ (`kiaⁿ1`), the keyboard buffer holds `kiann1`. `derive_notone`
    // already folded ⁿ→nn, so only the numeric form was broken.
    #[test]
    fn poj_nasal_entry_is_findable_by_numeric_ascii_query() {
        let stored = derive_custom_search_keys("kiaⁿ");
        assert!(has(&stored, "poj", FORM_NUM, "kiann1"));
        let q = derive_custom_query_key("kiann1", "poj").unwrap();
        assert!(query_hits_stored(&stored, &q));
    }

    // `o͘` must NOT collapse onto a bare `o`: 芋 `ō͘` and 蚵 `ô` are different
    // words, and the pre-fix key builder made both `o`.
    #[test]
    fn oo_dot_does_not_collapse_onto_bare_o() {
        let dotted = derive_custom_search_keys("ō͘");
        let bare = derive_custom_search_keys("ô");
        assert!(has(&dotted, "poj", FORM_NOTONE, "oo"));
        assert!(has(&bare, "poj", FORM_NOTONE, "o"));
        let q_bare = derive_custom_query_key("o", "poj").unwrap();
        assert!(
            !query_hits_stored(&dotted, &q_bare),
            "a bare `o` query must not exact-match the `o͘` entry's key"
        );
    }

    // The dot is a scalar of its own in both NFC and NFD, and a tone mark may
    // sit either side of it depending on how the text was produced. All four
    // shapes are the same word and must key the same.
    #[test]
    fn oo_dot_folds_under_every_composition_and_mark_order() {
        let expected = derive_custom_query_key("soo", "poj").unwrap().key;
        for spelling in [
            "so\u{0358}",         // toneless
            "s\u{00f3}\u{0358}",  // NFC `ó` + dot
            "so\u{0301}\u{0358}", // NFD, tone before dot
            "so\u{0358}\u{0301}", // NFD, dot before tone
            "SO\u{0358}",         // uppercase base
        ] {
            let q = derive_custom_query_key(spelling, "poj").unwrap();
            assert_eq!(q.key, expected, "spelling {spelling:?} must key as `soo`");
        }
    }

    // The nasal marker has an uppercase-modifier twin (ᴺ U+1D3A) a stored
    // roman can carry; both fold to `nn` in either form.
    #[test]
    fn nasal_marker_folds_in_both_glyphs_and_cases() {
        let expected = derive_custom_query_key("kiann1", "poj").unwrap().key;
        for spelling in ["kia\u{207f}1", "kia\u{1d3a}1", "KIA\u{207f}1"] {
            let q = derive_custom_query_key(spelling, "poj").unwrap();
            assert_eq!(
                q.key, expected,
                "spelling {spelling:?} must key as `kiann1`"
            );
        }
    }

    #[test]
    fn empty_and_residue_yield_nothing() {
        assert!(derive_custom_search_keys("").is_empty());
        assert!(derive_custom_search_keys("   ").is_empty());
        assert!(derive_custom_query_key("", "tl").is_none());
        assert!(derive_custom_query_key("   ", "tl").is_none());
    }

    #[test]
    fn bundle_has_no_duplicate_rows() {
        let stored = derive_custom_search_keys("tsiah");
        let mut seen = HashSet::new();
        for k in &stored {
            assert!(
                seen.insert((k.family, k.form, k.key.as_str())),
                "duplicate row {}:{}:{}",
                k.family,
                k.form,
                k.key
            );
        }
    }

    // trace: TL-saved "tsuí-ông-tshut", POJ-saved "chúi-ông-chhut" and numeric
    // "tsui2-ong5-tshut" share the reading "tsuí-ông-tshut" (custom_search_reading,
    // then tone_digits_to_marks). POJ: ts→ch, tsh→chh, uí→úi. TPS (tps.rs tables):
    // ts=ㄗ ui=ㄨㄧ 2=ˋ · ong=ㆲ 5=ˊ · tsh=ㄘ ut=ㄨㆵ (t4), syllables space-joined.
    #[test]
    fn display_roman_renders_any_saved_spelling_in_the_mode() {
        for saved in ["tsuí-ông-tshut", "chúi-ông-chhut", "tsui2-ong5-tshut"] {
            assert_eq!(
                custom_display_roman(saved, InputMode::Tl, true),
                "tsuí-ông-tshut"
            );
            assert_eq!(
                custom_display_roman(saved, InputMode::Poj, true),
                "chúi-ông-chhut"
            );
            assert_eq!(
                custom_display_roman(saved, InputMode::Tps, true),
                "ㄗㄨㄧˋ ㆲˊ ㄘㄨㆵ"
            );
            assert_eq!(custom_display_roman(saved, InputMode::English, true), saved);
        }
    }

    #[test]
    fn display_roman_keeps_the_saved_capitals() {
        for (saved, tl, poj) in [
            ("CHHÁI\u{207f}", "TSHÁINN", "CHHÁI\u{207f}"),
            ("Chhái\u{207f}", "Tsháinn", "Chhái\u{207f}"),
            ("SÒ\u{0358}", "SÒO", "SÒ\u{0358}"),
            ("KENG-lâm", "KENG-lâm", "KENG-lâm"),
        ] {
            assert_eq!(custom_display_roman(saved, InputMode::Tl, true), tl);
            assert_eq!(custom_display_roman(saved, InputMode::Poj, true), poj);
        }
    }

    // trace: multi-word "tâi-uân lâng" → POJ uân→oân; khinsiann "lâi--khì" → TPS
    // marks the syllable after `--` with ˙ (tl_numeric_to_tps), khì = kh ㄎ + i ㄧ + 3 ˪.
    #[test]
    fn display_roman_keeps_word_and_khinsiann_boundaries() {
        assert_eq!(
            custom_display_roman("tâi-uân lâng", InputMode::Poj, true),
            "tâi-oân lâng"
        );
        assert_eq!(
            custom_display_roman("lâi--khì", InputMode::Poj, true),
            "lâi--khì"
        );
        assert_eq!(
            custom_display_roman("lâi--khì", InputMode::Tps, true),
            "ㄌㄞˊ ˙ㄎㄧ˪"
        );
    }

    // trace: "khór" = kh ㄎ + or + 2 ˋ; `or` is ㄜ with or→er on, ㄛ off (tps.rs:622).
    #[test]
    fn display_roman_tps_follows_the_or_dialect_flag() {
        assert_eq!(custom_display_roman("khór", InputMode::Tps, true), "ㄎㄜˋ");
        assert_eq!(custom_display_roman("khór", InputMode::Tps, false), "ㄎㄛˋ");
    }

    // A token that is not a syllable stays as saved: TL / POJ keep it in place,
    // TPS (which cannot spell it) shows the whole saved spelling.
    #[test]
    fn display_roman_keeps_a_non_syllable_as_saved() {
        for saved in ["iPhone", "tsuiongtshut"] {
            for mode in [InputMode::Tl, InputMode::Poj, InputMode::Tps] {
                assert_eq!(custom_display_roman(saved, mode, true), saved, "{mode:?}");
            }
        }
    }

    // trace: Bopomofo dirty row "ㄊㄞˊ" folds via from_zhuyin to "thai5"; the TL
    // list shows marks ("thâi"), TPS shows the saved Bopomofo.
    #[test]
    fn display_roman_of_a_bopomofo_row() {
        assert_eq!(custom_display_roman("ㄊㄞˊ", InputMode::Tl, true), "thâi");
        assert_eq!(custom_display_roman("ㄊㄞˊ", InputMode::Poj, true), "thâi");
        assert_eq!(custom_display_roman("ㄊㄞˊ", InputMode::Tps, true), "ㄊㄞˊ");
        assert_eq!(
            custom_display_roman("˙ㄐㄧㄚˋ", InputMode::Tl, true),
            "--tsiá"
        );
        assert_eq!(
            custom_display_roman("ㆭˊ ˙ㄘㄨ˪", InputMode::Tl, true),
            "n̂g--tshù"
        );
    }

    // A stop syllable in a non-stop tone (`páh`, tone 2) has no TPS tone
    // (`tps.rs` ZHUYIN_TONES: p/t/k/h only with 4 / 8), so TPS shows the saved
    // spelling rather than `ㄅㄚh2`; a mixed row likewise.
    #[test]
    fn display_roman_tps_keeps_what_bopomofo_cannot_spell() {
        for saved in ["páh", "iPhone tsin hó"] {
            assert_eq!(custom_display_roman(saved, InputMode::Tps, true), saved);
        }
    }

    // A standalone number is not a syllable: `tl_display_to_tps` would read a
    // lone digit as a tone and leave a bare mark (`"2"` → `ˋ`), so TPS shows the
    // saved spelling, as it does for `7-11` and `101`.
    #[test]
    fn display_roman_tps_keeps_a_standalone_number() {
        for saved in [
            "2",
            "tsit 2",
            "Tâi-gí 2",
            "tsi̍t-pah 5",
            "tsit-2",
            "tsit 2.",
            "7-11",
            "Tâi-uân 101",
        ] {
            assert_eq!(custom_display_roman(saved, InputMode::Tps, true), saved);
        }
    }

    // trace: a digit-free symbol token stays in place and the syllables still
    // convert: tâi = t ㄉ ai ㄞ 5 ˊ, gí = g ㆣ i ㄧ 2 ˋ, `!` passes through.
    #[test]
    fn display_roman_tps_converts_around_a_symbol_token() {
        assert_eq!(
            custom_display_roman("tâi-gí !", InputMode::Tps, true),
            "ㄉㄞˊ ㆣㄧˋ !"
        );
    }

    // trace: TL special final `eng` [ɛŋ] (reference §3.2.6) stays in TL, as
    // canonical_tl_form keeps it; TPS: t=ㄉ eng=ㄝㄥ 2=ˋ. POJ reads the same
    // letters as POJ `eng` (TL `ing`), which POJ spells `téng` too.
    // An explicitly POJ-spelled `chêng` converts to TL `tsîng` and TPS `ㄐㄧㄥˊ`.
    #[test]
    fn display_roman_keeps_a_tl_special_final_in_tl() {
        assert_eq!(custom_display_roman("téng", InputMode::Tl, true), "téng");
        assert_eq!(
            custom_display_roman("téng", InputMode::Tps, true),
            "ㄉㄝㄥˋ"
        );
        assert_eq!(custom_display_roman("téng", InputMode::Poj, true), "téng");
        assert_eq!(custom_display_roman("chêng", InputMode::Tl, true), "tsîng");
        assert_eq!(
            custom_display_roman("chêng", InputMode::Tps, true),
            "ㄐㄧㄥˊ"
        );
    }

    #[test]
    fn a_tl_special_final_is_filed_under_both_its_tl_and_poj_readings() {
        let tl_stored = derive_custom_search_keys("téng");
        assert!(has(&tl_stored, "tl", FORM_NOTONE, "teng"));
        assert!(has(&tl_stored, "tl", FORM_NOTONE, "ting"));
        assert!(has(&tl_stored, "poj", FORM_NOTONE, "teng"));
        assert!(has(&tl_stored, "tps", FORM_NUM, "ㄉㄝㄥˋ"));
        // The other glyphs of the `ㄫ` key are expanded by the reads (§35).
        assert!(!has(&tl_stored, "tps", FORM_NUM, "ㄉㄝㆭˋ"));
        for query in ["ㄉㄝㄥˋ", "ㄉㄧㄥˋ"] {
            let q = derive_custom_query_key(query, "tps").unwrap();
            assert!(
                query_hits_stored(&tl_stored, &q),
                "TPS query {query:?} must find `téng`"
            );
        }
    }

    // `ek` is a TL special final as `eng` is; only a spelling TL does not have
    // makes a word POJ, wherever its tone mark sits.
    #[test]
    fn display_roman_folds_only_words_with_a_poj_only_spelling() {
        for (saved, tl) in [
            ("pek", "pek"),
            ("pe̍k", "pe̍k"),
            ("kuán-phek-lêng", "kuán-phek-lêng"),
            ("chêng-pek", "tsîng-pik"),
            ("goân-têng", "guân-tîng"),
            ("goan-teng", "guan-ting"),
            ("hoē-têng", "huē-tîng"),
        ] {
            assert_eq!(custom_display_roman(saved, InputMode::Tl, true), tl);
        }
    }

    #[test]
    fn tps_stored_tshainn2_derives_tl_and_poj_notone_and_matches_queries() {
        assert_eq!(custom_search_reading("ㄘㆮˋ"), "tshainn2");

        let stored = derive_custom_search_keys("ㄘㆮˋ");
        assert!(has(&stored, "tl", FORM_NOTONE, "tshainn"));
        assert!(has(&stored, "poj", FORM_NOTONE, "chhainn"));

        let q_tl = derive_custom_query_key("tsháinn", "tl").unwrap();
        assert!(
            query_hits_stored(&stored, &q_tl),
            "TL query `tsháinn` must find TPS-stored `ㄘㆮˋ`"
        );
        let q_poj = derive_custom_query_key("chháiⁿ", "poj").unwrap();
        assert!(
            query_hits_stored(&stored, &q_poj),
            "POJ query `chháiⁿ` must find TPS-stored `ㄘㆮˋ`"
        );
    }
    #[test]
    fn display_roman_converts_chhainn_across_poj_tl_and_tps() {
        for saved in ["chhái\u{207f}", "tsháinn", "ㄘㆮˋ"] {
            assert_eq!(
                custom_display_roman(saved, InputMode::Tl, true),
                "tsháinn",
                "saved={saved}"
            );
            assert_eq!(
                custom_display_roman(saved, InputMode::Poj, true),
                "chhái\u{207f}",
                "saved={saved}"
            );
            assert_eq!(
                custom_display_roman(saved, InputMode::Tps, true),
                "ㄘㆮˋ",
                "saved={saved}"
            );
            assert_eq!(
                custom_display_roman(saved, InputMode::English, true),
                saved,
                "saved={saved}"
            );
        }
        assert_eq!(
            custom_display_roman("băng-só\u{0358}-khó\u{0358}", InputMode::Tl, true),
            "ba\u{30b}ng-sóo-khóo"
        );
        assert_eq!(
            custom_display_roman("ba\u{30b}ng-sóo-khóo", InputMode::Poj, true),
            "băng-só\u{0358}-khó\u{0358}"
        );
    }

    #[test]
    fn custom_search_keys_emit_sh_nnh_lh_and_l_variants() {
        let keys = derive_custom_search_keys("honnh");
        let sh_keys: Vec<(&str, &str)> = keys
            .iter()
            .filter(|k| k.family == "sh")
            .map(|k| (k.form, k.key.as_str()))
            .collect();
        assert!(sh_keys.contains(&("num", "holh4")), "{sh_keys:?}");
        assert!(sh_keys.contains(&("num", "hol4")), "{sh_keys:?}");
        assert!(sh_keys.contains(&("notone", "holh")), "{sh_keys:?}");
        assert!(sh_keys.contains(&("notone", "hol")), "{sh_keys:?}");
    }

    #[test]
    fn custom_search_keys_emit_sh_medial_packed_aliases() {
        let keys = derive_custom_search_keys("tâi-uân");
        let sh_keys: Vec<(&str, &str)> = keys
            .iter()
            .filter(|k| k.family == "sh")
            .map(|k| (k.form, k.key.as_str()))
            .collect();
        assert!(sh_keys.contains(&("num", "tj5wzn5")), "{sh_keys:?}");
        assert!(sh_keys.contains(&("num", "tj5wud5")), "{sh_keys:?}");
        assert!(sh_keys.contains(&("notone", "tjwzn")), "{sh_keys:?}");
        assert!(sh_keys.contains(&("notone", "tjwud")), "{sh_keys:?}");
    }
}
