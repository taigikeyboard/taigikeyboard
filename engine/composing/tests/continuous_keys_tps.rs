//! v3.5.9 D / C-3b — TPS continuous first-class behaviour pin.
//!
//! Mirror of `continuous_keys_tl_lattice.rs` for the TPS family. Confirms
//! `build_continuous_keys_with_inventory` (the test seam over the shared
//! `build_shadow_lattice_with_barriers` + `left_anchored_keys_and_restrictions`
//! path production runs) emits
//! `tps:<bopomofo_toneless>` keys against a `tps:`-tagged hermetic
//! inventory when called with `InputMode::Tps`.
//!
//! This file is the SHIPPED replacement for the retired
//! `composing/src/continuous.rs::build_keys_tps_*` in-crate tests; the
//! legacy TPS short-circuit (which folded TPS into `tl:` keys via
//! `phonetics::tps_to_tl` before C-3b) is gone. The new path:
//! 1. Bopomofo shadow walks `canonicalize_poj_shadow` (no-op for
//!    non-Latin), `build_hyphen_shadow` (no `-` typically), and the
//!    multi-start lattice via `crate::syllabifier::tps::valid_span_endings_lowered`.
//! 2. The mode-aware `strip_tones_for_mode(.., Tps)` drops the 8
//!    Bopomofo tone scalars per
//!    `phonetics::tps::is_tps_tone_mark`.
//! 3. `KeyFamily::for_input_mode(Tps)` emits the `tps:` family prefix matching
//!    the `tps_notone` axis of the build pipeline.

use composing::requests::build_continuous_keys_with_inventory;
use lexicon::SyllableInventory;

use crate::common::inventory_from_keys;

fn mapped(keys: &[((u32, u32), String)]) -> Vec<((u32, u32), String)> {
    keys.iter().map(|(s, k)| (*s, k.clone())).collect()
}

#[test]
fn tps_lattice_emits_tps_prefix_for_tone_marked_input() {
    // B2 (§17 TPS) — `ㄉㄞˋㆣㄧˊ`, 2 syllables both with explicit tone marks
    // (tone-2 ˋ U+02CB then tone-5 ˊ U+02CA). Both syllables are fully toned,
    // so the left-anchored keys KEEP their tone marks verbatim (the toned
    // `tps:<tps_num>` family) — the candidate set is then filtered to exactly
    // the typed tones. Pre-B2 the marks were unconditionally stripped to
    // `tps:ㄉㄞ` / `tps:ㄉㄞㆣㄧ` (the bug). Per-syllable byte counts: ㄉ ㄞ ㆣ ㄧ
    // each 3 bytes (Bopomofo block / extended); ˋ ˊ each 2 bytes (modifier
    // letters U+02CA / U+02CB).
    let inv = build_tps_inventory(&[
        "ㄉㄞ", "ㄉㄞˋ", // tone-2 / toneless ㄉㄞ
        "ㆣㄧ", "ㆣㄧˊ", // tone-5 / toneless ㆣㄧ
    ]);
    let keys = build_continuous_keys_with_inventory(
        "\u{3109}\u{311e}\u{02cb}\u{31a3}\u{3127}\u{02ca}",
        &inv,
        phonetics::InputMode::Tps,
    );
    let texts: Vec<&str> = keys.iter().map(|(_, k)| k.as_str()).collect();
    assert!(
        texts.contains(&"tps:\u{3109}\u{311e}\u{02cb}"),
        "expected toned tps:ㄉㄞˋ left-anchored key, got {texts:?}",
    );
    assert!(
        texts.contains(&"tps:\u{3109}\u{311e}\u{02cb}\u{31a3}\u{3127}\u{02ca}"),
        "expected toned tps:ㄉㄞˋㆣㄧˊ phrase key, got {texts:?}",
    );
    // No interior keys (start != 0) — left-anchored projection only.
    for ((start, _), key) in &keys {
        assert_eq!(*start, 0, "interior key {key:?} leaked");
    }
}

#[test]
fn tps_lattice_tone1_no_mark_emits_key() {
    // Tone-1 syllable carries no Bopomofo tone mark. The inv-driven
    // BFS probes every byte boundary against the `tps:` family and
    // accepts whatever the inventory recognises; here `ㄉㄞ` (3+3) and
    // `ㄉㄞㆣㄧ` (3+3+3+3) both hit, so the left-anchored projection
    // emits the atomic and phrase keys.
    let inv = build_tps_inventory(&["ㄉㄞ", "ㆣㄧ"]);
    let keys = build_continuous_keys_with_inventory(
        "\u{3109}\u{311e}\u{31a3}\u{3127}",
        &inv,
        phonetics::InputMode::Tps,
    );
    let texts: Vec<&str> = keys.iter().map(|(_, k)| k.as_str()).collect();
    assert!(
        texts.contains(&"tps:\u{3109}\u{311e}"),
        "tone-1 first syllable key missing: {texts:?}",
    );
    assert!(
        texts.contains(&"tps:\u{3109}\u{311e}\u{31a3}\u{3127}"),
        "tone-1 phrase key missing: {texts:?}",
    );
}

#[test]
fn tps_lattice_spans_tone1_separator_space_into_phrase_key() {
    // INVARIANT_TPS_SPACE_SOFT_SEPARATOR — `ㄍㄠ ㄉㄞ` (kau-tai, the
    // user's 交代 case). First tone has no Bopomofo tone mark, so the
    // keyboard appends an ASCII space as the syllable boundary. The TPS
    // shadow strips that space (`build_separator_shadow`) so the lattice
    // chains `ㄍㄠ` + `ㄉㄞ` into a cross-space phrase edge instead of
    // dead-ending at the space. Codepoints: ㄍ U+310D, ㄠ U+3120,
    // space U+0020, ㄉ U+3109, ㄞ U+311E (each Bopomofo char 3 bytes,
    // space 1 byte → raw len 13; shadow len 12).
    let inv = build_tps_inventory(&["\u{310d}\u{3120}", "\u{3109}\u{311e}"]);
    let raw = "\u{310d}\u{3120}\u{0020}\u{3109}\u{311e}";
    assert_eq!(raw.len(), 13, "raw byte length precondition");
    let keys = build_continuous_keys_with_inventory(raw, &inv, phonetics::InputMode::Tps);

    // First-syllable key — span ends at raw 6 (before the space), space
    // left pending for a mid-commit.
    assert!(
        keys.contains(&((0u32, 6u32), "tps:\u{310d}\u{3120}".to_string())),
        "first-syllable key tps:ㄍㄠ@(0,6) missing: {:?}",
        mapped(&keys),
    );
    // Cross-space phrase key — body is space-FREE (`tps:ㄍㄠㄉㄞ`) and the
    // consumed span ends at raw len 13, so a full commit replaces the
    // whole preedit INCLUDING the separator space.
    assert!(
        keys.contains(&(
            (0u32, 13u32),
            "tps:\u{310d}\u{3120}\u{3109}\u{311e}".to_string()
        )),
        "cross-space phrase key tps:ㄍㄠㄉㄞ@(0,13) missing: {:?}",
        mapped(&keys),
    );
    // No interior keys leaked.
    for ((start, _), key) in &keys {
        assert_eq!(*start, 0, "interior key {key:?} leaked");
    }
}

#[test]
fn tps_lattice_inventory_gate_rejects_unknown_syllable() {
    // Inventory only has `ㄉㄞ`; the second span `ㆣㄧ` is NOT in the
    // inventory so the lattice walker rejects it. Only the first
    // (`(0, 6) tps:ㄉㄞ`) edge survives; no phrase key emitted.
    let inv = build_tps_inventory(&["ㄉㄞ"]);
    let keys = build_continuous_keys_with_inventory(
        "\u{3109}\u{311e}\u{31a3}\u{3127}",
        &inv,
        phonetics::InputMode::Tps,
    );
    let texts: Vec<&str> = keys.iter().map(|(_, k)| k.as_str()).collect();
    assert_eq!(
        texts,
        vec!["tps:\u{3109}\u{311e}"],
        "inventory gate should reject ㆣㄧ; full output: {:?}",
        mapped(&keys),
    );
}

#[test]
fn tps_lattice_empty_input_yields_no_keys() {
    let inv = build_tps_inventory(&["ㄉㄞ"]);
    let keys = build_continuous_keys_with_inventory("", &inv, phonetics::InputMode::Tps);
    assert!(keys.is_empty(), "{keys:?}");
}

/// v3.5.9 D / C-3b — Codex post-impl R3 regression pin. Restores the
/// `build_keys_tps_caps_at_max_syllables` shape from the retired
/// `build_keys_tps` in-crate test. With the unified shadow-lattice path
/// the cap is enforced by `build_lattice_with_barriers`'s `max_syllables` arg
/// (=`shadow::lattice::MAX_SYLLABLES` = 8) flowing into
/// `syllabifier::tps::valid_span_endings_lowered`'s BFS depth.
/// A buffer with `MAX_SYLLABLES + 1` well-formed TPS syllables must
/// emit at most `MAX_SYLLABLES` left-anchored phrase endings (no
/// over-consumption past byte position N*MAX_SYLLABLES).
#[test]
fn tps_lattice_caps_at_max_syllables_via_lattice_bfs() {
    // Each `ㄉㄞ` syllable = 6 bytes (ㄉ 3 + ㄞ 3); 9 syllables = 54 bytes.
    // Tone-1 chain — the inv-driven BFS accepts each `ㄉㄞ` as a single
    // inventory hit, one hop per syllable.
    const SYLLABLE_BYTES: usize = 6;
    const MAX_SYLLABLES: usize = 8;
    let inv = build_tps_inventory(&["ㄉㄞ"]);
    let raw = "\u{3109}\u{311e}".repeat(MAX_SYLLABLES + 1);
    let keys = build_continuous_keys_with_inventory(&raw, &inv, phonetics::InputMode::Tps);
    // Left-anchored phrase endings emitted by the BFS up to depth N.
    // The largest end must NOT exceed MAX_SYLLABLES * syllable_bytes.
    let max_end = keys
        .iter()
        .map(|((_, e), _)| *e as usize)
        .max()
        .unwrap_or(0);
    assert!(
        max_end <= MAX_SYLLABLES * SYLLABLE_BYTES,
        "TPS cap violated: max end {max_end} exceeds {} ({MAX_SYLLABLES} × {SYLLABLE_BYTES}); keys = {keys:?}",
        MAX_SYLLABLES * SYLLABLE_BYTES,
    );
    // And at least one phrase-length key was emitted (so the cap is
    // a ceiling, not a noop that yielded nothing).
    assert!(
        keys.iter()
            .any(|((_, e), _)| *e as usize >= SYLLABLE_BYTES * 2),
        "expected at least one multi-syllable key, got {keys:?}",
    );
}

// INVARIANT_TPS_DEFOLD_ENUMERATE (§35): ambiguity-aware segmentation.
//
// Since the lattice-time ambiguity-resolution round, the KEY layer emits
// only the user's LITERAL span text — reading resolution happens inside
// `lexicon::PrefixIndex::lookup_exact_tps_readings` (tested hermetically in
// `lexicon/tests/tps_readings.rs`). What this layer must guarantee is that
// the SEGMENTER admits the spans those readings live on: an ending that
// only exists under an alternate reading (bare `ㄇ` → the syllabic `ㆬ`,
// `ㄎㄛㆻㄫ` → kho|kng) must produce its literal key.
//
// Fixture rule (`docs/contributing/known-pitfalls.md` § Tests and diagnosis):
// every inventory carries the BASE reading's syllables as well as the
// alternate's, so an expanded ending is proven an ADDITION, not a
// replacement.

fn key_texts(keys: &[((u32, u32), String)]) -> Vec<String> {
    keys.iter().map(|(_, k)| k.clone()).collect()
}

#[test]
fn expanded_probe_admits_the_khokng_full_span_and_keeps_the_base() {
    // 考卷 khó-kǹg typed toneless: ㄎ ㄛ ㄍ ㄫ → buffer ㄎㄛㆻㄫ. The literal
    // segmentation dead-ends (ㆻㄫ is no syllable), but under the ambiguity
    // families the tail reads ㄍㆭ (kng), so the full-span ending exists and
    // the LITERAL key is emitted for it; the lookup layer then resolves it
    // to the stored ㄎㄛㄍㆭ. The base single-syllable khok key survives.
    let inv = build_tps_inventory(&["ㄎㄛ", "ㄎㄛㆻ", "ㄍㆭ"]);
    let keys = build_continuous_keys_with_inventory("ㄎㄛㆻㄫ", &inv, phonetics::InputMode::Tps);
    let texts = key_texts(&keys);
    assert!(
        texts.contains(&"tps:ㄎㄛㆻㄫ".to_string()),
        "full-span literal key must exist via the expanded probe, got {texts:?}",
    );
    assert!(
        texts.contains(&"tps:ㄎㄛㆻ".to_string()),
        "base reading's khok key must survive, got {texts:?}",
    );
}

#[test]
fn expanded_probe_admits_the_msi_full_span() {
    // 毋是 m̄-sī typed toneless: ㄇ ㄒ ㄧ. `ㄇㄒ` is no syllable, but ㄇ reads
    // as the syllabic ㆬ, so both the bare-nasal span and the full span
    // segment — emitted as LITERAL keys.
    let inv = build_tps_inventory(&["ㆬ", "ㄒㄧ", "ㆬㄒㄧ"]);
    let keys = build_continuous_keys_with_inventory("ㄇㄒㄧ", &inv, phonetics::InputMode::Tps);
    let texts = key_texts(&keys);
    assert!(
        texts.contains(&"tps:ㄇㄒㄧ".to_string()),
        "full-span literal key must exist, got {texts:?}",
    );
}

#[test]
fn expanded_probe_leaves_unambiguous_segmentations_alone() {
    // 博雅 phok-ngá `ㄆㆦㆻㄫㄚ` — the literal segmentation is already the
    // right one; expansion must not remove it.
    let inv = build_tps_inventory(&["ㄆㆦㆻ", "ㄫㄚ"]);
    let keys = build_continuous_keys_with_inventory("ㄆㆦㆻㄫㄚ", &inv, phonetics::InputMode::Tps);
    assert!(
        key_texts(&keys).contains(&"tps:ㄆㆦㆻㄫㄚ".to_string()),
        "phok|nga must still segment, got {keys:?}",
    );

    // 門 mn̂g `ㄇㆭ` — a valid onset+syllabic-ng syllable; stays one span.
    let inv = build_tps_inventory(&["ㄇㆭ"]);
    let keys = build_continuous_keys_with_inventory("ㄇㆭ", &inv, phonetics::InputMode::Tps);
    assert!(
        key_texts(&keys).contains(&"tps:ㄇㆭ".to_string()),
        "mng must still segment, got {keys:?}",
    );
}

#[test]
fn expanded_probe_does_not_cross_a_user_separator() {
    // `ㄎㄛㆻ`␣`ㄫ` — the stripped space is a mandatory syllable cut (§35
    // barrier contract part (a)): no single syllable may cross it, so the
    // ㆻㄫ tail can NOT fuse into a kng reading across the boundary. The
    // full span is only reachable when the post-barrier remainder segments
    // on its own — bare ㄫ reads as syllabic ㆭ, so the chain ㄎㄛㆻ|ㆭ DOES
    // meet at the barrier; what must be absent is any single-syllable edge
    // crossing byte 9.
    let inv = build_tps_inventory(&["ㄎㄛ", "ㄎㄛㆻ", "ㄍㆭ", "ㆭ"]);
    let with_sep =
        build_continuous_keys_with_inventory("ㄎㄛㆻ ㄫ", &inv, phonetics::InputMode::Tps);
    let without_sep =
        build_continuous_keys_with_inventory("ㄎㄛㆻㄫ", &inv, phonetics::InputMode::Tps);
    // Same inventory: without the separator the ㆻㄫ tail may fuse (via ㄍㆭ);
    // with it, the only path to the full span is the barrier-respecting
    // chain. Both emit the full-span LITERAL key here — the DIRECTION
    // restriction (ㆻ must stay Final before the barrier) is a lookup-layer
    // contract, pinned in lexicon/tests/tps_readings.rs.
    assert!(
        key_texts(&without_sep).contains(&"tps:ㄎㄛㆻㄫ".to_string()),
        "no-separator fusion must exist, got {without_sep:?}",
    );
    assert!(
        key_texts(&with_sep).contains(&"tps:ㄎㄛㆻㄫ".to_string()),
        "barrier-meeting chain must exist, got {with_sep:?}",
    );
}

#[test]
fn longest_match_recompute_respects_the_barrier() {
    // `ㄍㄚ`␣`ㄉ` mid-typing (the user closed ka with the separator and has
    // typed the next syllable's onset): a barrier-BLIND §18 recompute reads
    // the expanded ㄍㄚㆵ (kat) as the longest single syllable and wrongly
    // suppresses the legitimate ㄍㄚ span. With the barrier threaded in, the
    // ka key survives (Codex post-impl 2026-08-19 BLOCK 2).
    let inv = build_tps_inventory(&["ㄍㄚ", "ㄍㄚㆵ"]);
    let keys = build_continuous_keys_with_inventory("ㄍㄚ ㄉ", &inv, phonetics::InputMode::Tps);
    assert!(
        key_texts(&keys).contains(&"tps:ㄍㄚ".to_string()),
        "separator-closed first syllable must survive suppression, got {keys:?}",
    );
}

#[test]
fn bare_nasal_glyph_emits_its_expanded_span_key() {
    // Bare `ㄇ` — the syllabic ㆬ reading makes a span; the key stays the
    // LITERAL `tps:ㄇ`. The partial-prefix merge for this shape (span keys
    // exist but the literal glyph is not itself in the inventory) is an
    // assemble_candidates behavior, exercised end-to-end via
    // candidate_dump against production artifacts.
    let inv = build_tps_inventory(&["ㆬ", "ㆭ", "ㄇㆭ"]);
    let keys = build_continuous_keys_with_inventory("ㄇ", &inv, phonetics::InputMode::Tps);
    assert_eq!(
        key_texts(&keys),
        vec!["tps:ㄇ".to_string()],
        "bare nasal must emit exactly its literal expanded span key",
    );
}

#[test]
fn closed_dead_end_prefix_is_suppressed_under_a_tone_mark() {
    // §18 guard (d), TPS mirror of the TL `iah8` case. `ㄧㄚㆷ˙` (ia̍h,
    // tone-8 dot U+02D9): `ㄧㄚ` (end 6) is a non-longest single that also
    // parses as `ㄧ`+`ㄚ`, but nothing leaves end 6 (`ㆷ˙` is no syllable)
    // and the remainder carries a tone mark — a closed dead end, so only
    // the longest single `ㄧㄚㆷ˙` survives. Mid-typing `ㄧㄚㆷ` (no mark
    // yet) keeps `ㄧㄚ`: the remainder is still an open pending tail.
    let inv = build_tps_inventory(&[
        "ㄧ",
        "ㄧㄚ",
        "ㄧㄚㆷ",
        "ㄧㄚㆷ\u{0307}",
        "ㄚ",
        "ㄚㆷ",
        "ㄚㆷ\u{0307}",
    ]);
    let closed =
        build_continuous_keys_with_inventory("ㄧㄚㆷ\u{02d9}", &inv, phonetics::InputMode::Tps);
    assert_eq!(
        key_texts(&closed),
        vec!["tps:ㄧㄚㆷ\u{0307}".to_string()],
        "closed dead-end ㄧㄚ must be suppressed under the tone-8 mark",
    );
    let open = build_continuous_keys_with_inventory("ㄧㄚㆷ", &inv, phonetics::InputMode::Tps);
    assert!(
        key_texts(&open).contains(&"tps:ㄧㄚ".to_string()),
        "mid-typing ㄧㄚㆷ must keep ㄧㄚ, got {open:?}",
    );
}

#[test]
fn straddled_shorter_single_survives_beside_the_longest() {
    // §18 guard (e), user report 2026-10-10. Toneless 你好 lí-hó typed
    // `ㄌㄧㄏㄛ`: the longest single is `ㄌㄧㄏ` (li̍h, end 9, ㄏ read as the
    // ㆷ coda through its family); the syllable `ㄏㄛ` leaving the shorter end
    // 6 runs to 12, past 9, so `ㄌㄧ` survives beside `ㄌㄧㄏ`. Strict-prefix
    // syllables present: ㄌㄧ ⊂ ㄌㄧㆷ; ㄛ (what li̍h leaves) is a syllable too.
    // The key-path fold types ㆷ instead of ㄏ; both buffers keep li.
    let inv = build_tps_inventory(&["ㄌㄧ", "ㄌㄧㆷ", "ㄏㄛ", "ㄛ"]);
    for typed in ["ㄌㄧㄏㄛ", "ㄌㄧㆷㄛ"] {
        let keys = build_continuous_keys_with_inventory(typed, &inv, phonetics::InputMode::Tps);
        let spans: Vec<(u32, u32)> = keys.iter().map(|(span, _)| *span).collect();
        assert!(
            spans.contains(&(0, 6)) && spans.contains(&(0, 9)),
            "{typed}: li (0,6) must survive beside li̍h (0,9), got {keys:?}",
        );
    }

    // `ㄍㄚㄉㄚ`: ta (ㄉㄚ, 6..12) runs past kat (ㄍㄚㆵ, end 9), so ka (end 6)
    // survives. Strict prefixes: ㄍㄚ ⊂ ㄍㄚㆵ; ㄚ is a syllable.
    let inv = build_tps_inventory(&["ㄍㄚ", "ㄍㄚㆵ", "ㄉㄚ", "ㄚ"]);
    let keys = build_continuous_keys_with_inventory("ㄍㄚㄉㄚ", &inv, phonetics::InputMode::Tps);
    assert!(
        key_texts(&keys).contains(&"tps:ㄍㄚ".to_string()),
        "ka must survive beside kat, got {keys:?}",
    );

    // Vowel-led: `ㄍㄧㄨㄧ` — ui (ㄨㄧ, 6..12) runs past kiu (ㄍㄧㄨ, end 9), so
    // ki (end 6) survives. Strict prefixes: ㄍㄧ ⊂ ㄍㄧㄨ, ㄨ ⊂ ㄨㄧ; ㄧ too.
    let inv = build_tps_inventory(&["ㄍㄧ", "ㄍㄧㄨ", "ㄨ", "ㄨㄧ", "ㄧ"]);
    let keys = build_continuous_keys_with_inventory("ㄍㄧㄨㄧ", &inv, phonetics::InputMode::Tps);
    assert!(
        key_texts(&keys).contains(&"tps:ㄍㄧ".to_string()),
        "ki must survive beside kiu, got {keys:?}",
    );
}

#[test]
fn longest_single_without_a_following_syllable_still_suppresses_the_prefix() {
    // §18 guard (e) negative controls: nothing runs past the longest single,
    // so the shorter prefix stays dropped. `ㄍㄚㆵ` is a complete kat;
    // `ㄍㄚㄉ` mid-typing has only the next onset (ㄉ alone is no syllable);
    // `ㄍㄧㄨ` is a complete kiu (the u after ki ends where kiu ends).
    let inv = build_tps_inventory(&["ㄍㄚ", "ㄍㄚㆵ", "ㄉㄚ", "ㄚ"]);
    for typed in ["ㄍㄚㆵ", "ㄍㄚㄉ"] {
        let keys = build_continuous_keys_with_inventory(typed, &inv, phonetics::InputMode::Tps);
        assert!(
            !key_texts(&keys).contains(&"tps:ㄍㄚ".to_string()),
            "{typed}: ka must stay suppressed, got {keys:?}",
        );
    }
    let inv = build_tps_inventory(&["ㄍㄧ", "ㄍㄧㄨ", "ㄨ", "ㄨㄧ", "ㄧ"]);
    let keys = build_continuous_keys_with_inventory("ㄍㄧㄨ", &inv, phonetics::InputMode::Tps);
    assert!(
        !key_texts(&keys).contains(&"tps:ㄍㄧ".to_string()),
        "ㄍㄧㄨ: ki must stay suppressed, got {keys:?}",
    );
}

// Key derivation is TPS-specific (no phonotactic gating); the FST tail is
// `common::inventory_from_keys`. Samples are pre-stripped Bopomofo syllables (with
// or without tone mark trailing); each sample is emitted as a single
// `tps:<sample>` FST key plus, when a tone mark is present, the
// toneless body (`tps:<body>`) — mirroring how the production C-0 build
// pipeline emits both `tps_num` (with tones) and `tps_notone` (without)
// per dictionary row. No phonotactic gating here; the caller picks the
// sample set that exercises the path under test.

fn build_tps_inventory(samples: &[&str]) -> SyllableInventory {
    let mut keys: Vec<String> = Vec::new();
    for s in samples {
        keys.push(format!("tps:{s}"));
        // If the sample ends in a TPS tone mark, also emit the
        // toneless body so the inventory contains the `tps_notone`
        // form — matches the build pipeline's per-row dual emit.
        if let Some(last) = s.chars().last() {
            if phonetics::is_tps_tone_mark(last) {
                let body_bytes = s.len() - last.len_utf8();
                let body = &s[..body_bytes];
                if !body.is_empty() {
                    keys.push(format!("tps:{body}"));
                }
            }
        }
    }
    inventory_from_keys(keys)
}

#[test]
fn a_dead_longest_single_gives_way_under_tps_too() {
    // Guards (b) + (d) under TPS. trace: `ㄍㄚㄉㄧㄣˊ` (ka tîn): singles from 0
    // are ka (ㄍㄚ, 6) and kat (ㄍㄚㄉ, 9). After kat, ㄧ (9..12) leaves but
    // ㄣˊ dies and carries a tone mark: kat is a closed dead end and goes, as
    // does the phrase kat+ㄧ at 12; ka reaches F = 17 through ㄉㄧㄣˊ.
    // Strict prefixes: ㄍㄚ ⊂ ㄍㄚㆵ; ㄧ is a syllable.
    // Hermetic on purpose: no ㄧㄣˊ, so nothing after kat reaches F.
    let inv = build_tps_inventory(&["ㄍㄚ", "ㄍㄚㆵ", "ㄉㄧ", "ㄉㄧㄣˊ", "ㄧ"]);
    let keys = build_continuous_keys_with_inventory("ㄍㄚㄉㄧㄣˊ", &inv, phonetics::InputMode::Tps);
    assert_eq!(
        mapped(&keys),
        vec![
            ((0, 6), "tps:ㄍㄚ".to_string()),
            ((0, 17), "tps:ㄍㄚㄉㄧㄣˊ".to_string())
        ],
    );
    // Control: toneless, nothing is closed — kat stays and ka survives beside
    // it as a straddled prefix (guard (e)).
    let keys = build_continuous_keys_with_inventory("ㄍㄚㄉㄧㄣ", &inv, phonetics::InputMode::Tps);
    let spans: Vec<(u32, u32)> = keys.iter().map(|(span, _)| *span).collect();
    assert!(
        spans.contains(&(0, 6)) && spans.contains(&(0, 9)),
        "got {keys:?}"
    );
}
