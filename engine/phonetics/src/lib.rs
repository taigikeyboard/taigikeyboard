#![forbid(unsafe_code)]
#![warn(missing_docs)]
#![doc = include_str!("../../README.md")]

// Phonetics crate entry point — TL/POJ/TPS conversion, tone normalization, case, and syllable parsing.

// Public façade modules — the only externally-supported entry points.
// Tests and other engine crates depend on these paths; everything else
// stays mod-private per the domain↔proto boundary rule in
// docs/contributing/rust-ffi-safety.md §2.
pub mod api;
pub mod requests;

mod case_requests;
pub mod case_transform;
mod custom_search;
mod derivation;
mod display_rewrite;
mod double_space;
mod external_lookup;
mod good_taigi;
mod han_lo_spacing;
mod hanji;
mod key_family;
mod khinsiann;
mod normalization;
mod permissive_tone;
mod poj;
mod punctuation;
mod reading_key;
mod separators;
mod shorthand;
mod syllable;
mod tables;
mod tl;
mod tone_render;
mod tone_variations;
mod tps;
mod tps_adjust;
mod tps_ambiguity;

// Top-level re-exports — stable native-helper surface used by the dev
// `cli` crate and integration tests. The cross-platform FFI envelope
// is `engine/dispatch::process_request`; this crate exposes only the
// in-process Rust API.
pub use api::{
    contains_tps, is_nasal_marker, is_word_material, to_tone_marks, to_tone_number,
    toneless_reading_key, InputMode, PhoneticsError, System,
};
pub use derivation::{
    abbrev_syllable_count, derive_abbrev, derive_abbrev_units, is_abbrev_leading_unit,
    matches_abbrev_chunks, matches_abbrev_units, poj_abbrev_from_tl,
};
pub use key_family::{abbrev_family_key, split_abbrev_family_key, KeyFamily, HANJI_KEY_PREFIX};
pub use normalization::{
    has_tone_marks, is_combining_tone_mark, normalize_input, taigi_unicode_base_form,
};
pub use poj::to_poj;
pub use shorthand::{
    decode_sh_buffer, decode_sh_syllable, encode_tl_num_line, encode_tl_num_line_variants,
    encode_tl_syllable, encode_tl_token_sh_parts, expand_sh_variants, is_sh_non_initial_letter,
    recase_sh_roman, sh_canonical_tl_from_raw, sh_key_hint_from_tl, sh_medial_packed_alias,
    sh_nnh_short_alias, sh_notone_from_tl, sh_notone_variants_from_tl,
    sh_num_syllable_ends_from_tl, sh_num_syllable_ends_variants_from_tl, sh_syllable_alias,
    sh_syllable_boundaries,
};
pub use syllable::{
    canonicalize_poj_syllable, canonicalize_syllable, canonicalize_tl_syllable, is_stop_coda,
    is_valid_syllable, nasal_oo_alias_spelling, normalize_to_poj, normalize_to_tl,
    poj_num_syllable_ends_from_tl, reading_opens_khinsiann, strip_tone_mark,
    tl_num_syllable_ends_from_tl, tl_syllable_khinsiann_flags, typed_syllable_walk,
    TypedSyllableWalk, NASAL_OO_ALIAS_SPELLING, NORMALIZE_TO_POJ_GLYPH_RULES,
    NORMALIZE_TO_POJ_RULES, NORMALIZE_TO_TL_RULES, TL_ENCODING_RULES,
};
pub use tl::to_tl;
pub use tps::{
    canonicalize_tps_syllable, fold_tps_glyph_alias, from_zhuyin as tps_to_tl, is_tps_char,
    is_tps_tone_mark, is_valid_tps_syllable, is_valid_tps_syllable_chunk,
    matches_tps_abbrev_chunks, normalize_tps_lookup_scalar, tl_syllable_tokens,
    to_zhuyin as tl_numeric_token_to_tps, tps_abbrev_from_tl, tps_notone_boundary_tones,
    tps_notone_from_tl, tps_notone_or_variant, tps_notone_syllable_ends_from_tl, tps_num_from_tl,
    tps_num_syllable_ends_from_tl, tps_syllable_count, tps_tone_mark_number,
};
pub use tps_adjust::{
    adjust as tps_input_adjust, adjust_with_auto_correct as tps_input_adjust_with_auto_correct,
    adjust_with_rules as tps_input_adjust_with_rules, manual_convert as tps_manual_convert,
    manual_convert_with_inn_variant as tps_manual_convert_with_inn_variant, TpsAutoCorrectConfig,
};
pub use tps_ambiguity::{
    contains_tps_eng_alias, fold_tps_ambiguity, glyphs_with_next, reads_as_tps_eng,
    respell_tps_eng, tps_ambiguity_family, tps_glyph_ambiguity_eq, TpsFamilyMember, TpsGlyphRole,
    TPS_ENG,
};
