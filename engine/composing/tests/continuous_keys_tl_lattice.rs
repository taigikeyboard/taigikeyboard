//! v3.5.8 S1 — behavior-neutrality contract for the lattice rewire.
//!
//! S1 makes `build_continuous_keys_with_inventory` build the segmentation
//! lattice (the multi-start DAG S2's whole-sentence walker will
//! traverse) but emit ONLY its left-anchored (`start == 0`)
//! projection as keys. That projection is byte-identical to the
//! pre-S1 single-start output, so S1 changes NOTHING the user can
//! see, tap, or commit.
//!
//! Interior (`start > 0`) spans are intentionally withheld until S2:
//! `CommitContinuous` carries only `consumed_bytes` and the
//! `(roman, hanji)` dedupe is not span-aware, so a tappable interior
//! candidate would mis-commit (Codex post-impl 2026-05-16 P1 #1/#2).
//!
//! The exhaustive pre-S1 key/offset matrix is pinned by
//! `continuous_keys_tl_hyphen.rs` / `continuous_keys_tl_poj_diacritic.rs`
//! (those pass UNCHANGED, which is itself the byte-identical proof).
//! This file adds the explicit *negative* guard: no emitted span may
//! start above byte 0. The full DAG (interior + phrase edges +
//! topological order) is unit-tested in-crate in
//! `composing/src/lattice/builder.rs`.

use composing::requests::build_continuous_keys_with_inventory;

use crate::common::{build_inventory, build_poj_inventory};

fn mapped(keys: &[((u32, u32), String)]) -> Vec<((u32, u32), &str)> {
    keys.iter().map(|(s, k)| (*s, k.as_str())).collect()
}

#[test]
fn output_is_left_anchored_only_no_interior_spans() {
    // Even for a multi-syllable buffer whose lattice has interior
    // edges (e.g. `(3,6) tl:bak`, `(6,11) tl:taigi`), NONE may appear
    // in the user-facing key list — S1 is behavior-neutral.
    for (input, inv_samples) in [
        ("taibak", &["tai5", "bak4"][..]),
        ("tai-bak", &["tai5", "bak4"][..]),
        ("taiuantaigi", &["tai1", "uan1", "gi1"][..]),
    ] {
        let inv = build_inventory(inv_samples);
        let keys = build_continuous_keys_with_inventory(input, &inv, phonetics::InputMode::Tl);
        for (span, key) in &keys {
            assert_eq!(
                span.0, 0,
                "S1 must emit only left-anchored keys; got interior span {span:?} ({key}) for input {input:?}",
            );
        }
    }
}

#[test]
fn longest_match_suppresses_shorter_single_syllable_prefix() {
    // §18 INVARIANT_CONTINUOUS_LONGEST_MATCH_PREFIX (USER 2026-05-31
    // "suppress even without a tone"). Input `tai` with BOTH `ta` and `tai` valid single
    // syllables. The shorter `ta` (end 2) is a strict prefix of the longest
    // single `tai` (end 3) and has no multi-syllable phrase reading, so it is
    // suppressed — only `tl:tai` survives. This is the reported bug (`tai` /
    // `tai5` must not surface the 2-letter `ta` family).
    let inv = build_inventory(&["ta1", "tai5"]);
    let keys = build_continuous_keys_with_inventory("tai", &inv, phonetics::InputMode::Tl);
    assert_eq!(
        mapped(&keys),
        vec![((0, 3), "tl:tai")],
        "shorter single-syllable `ta` must be suppressed under longest-match",
    );
}

#[test]
fn straddled_prefix_guard_stays_tps_only() {
    // §18 guard (e) is TPS only (maintainer 2026-10-10: TL / POJ unchanged).
    // `kata` against {ka, kat, ta, a}: ta runs past kat, which would rescue
    // `ka` under TPS; TL and POJ keep dropping it.
    let samples = ["ka1", "kat4", "ta1", "a1"];
    for (inv, mode, family) in [
        (build_inventory(&samples), phonetics::InputMode::Tl, "tl"),
        (
            build_poj_inventory(&samples),
            phonetics::InputMode::Poj,
            "poj",
        ),
    ] {
        let keys = build_continuous_keys_with_inventory("kata", &inv, mode);
        let texts: Vec<&str> = mapped(&keys).into_iter().map(|(_, k)| k).collect();
        assert!(
            texts.contains(&format!("{family}:kat").as_str()),
            "{family}: `kat` must be keyed (the control reaches the rule), got {texts:?}",
        );
        assert!(
            !texts.contains(&format!("{family}:ka").as_str()),
            "{family}: `ka` must stay suppressed, got {texts:?}",
        );
    }
}

#[test]
fn phrase_reachable_shorter_span_survives_suppression() {
    // §18 phrase guard. Input `ainn` against inv {a, i, ai, ainn}. The span
    // `ai` (end 2) is a NON-longest single syllable BUT also parses as the
    // phrase `a`+`i` (interior edge `(1, 2)`), so it is a legitimate
    // different-word candidate and MUST survive suppression. The bare `a`
    // (end 1) is a non-longest single with NO phrase reading → it is the only
    // shorter prefix dropped. Proves the suppression keys on
    // single-syllable-ONLY, never silently dropping a phrase.
    let inv = build_inventory(&["a1", "i1", "ai1", "ainn1"]);
    let keys = build_continuous_keys_with_inventory("ainn", &inv, phonetics::InputMode::Tl);
    let m = mapped(&keys);
    assert!(
        m.iter().any(|(_, k)| *k == "tl:ai"),
        "phrase-reachable shorter span `ai` must survive, got {m:?}",
    );
    assert!(
        m.iter().any(|(_, k)| *k == "tl:ainn"),
        "longest single `ainn` must survive, got {m:?}",
    );
    assert!(
        m.iter().all(|(_, k)| *k != "tl:a"),
        "bare `a` (non-longest single, no phrase reading) must be suppressed, got {m:?}",
    );
}

#[test]
fn tl_space_stays_hard_boundary_not_collapsed() {
    // Scope guard for INVARIANT_TPS_SPACE_SOFT_SEPARATOR — the TPS
    // space-strip is TPS-ONLY. In TL (and POJ/English) an ASCII space is
    // a real word boundary / literal space, NOT a syllable separator, so
    // it must stay a HARD boundary: the lattice must NOT span it. `tai uan`
    // emits only the first-syllable `tl:tai@(0,3)`; no cross-space
    // `(0, 7)` phrase key (which would be the TPS behavior leaking into
    // TL). Pins that `build_separator_shadow` is identity for non-TPS.
    let inv = build_inventory(&["tai5", "uan5"]);
    let keys = build_continuous_keys_with_inventory("tai uan", &inv, phonetics::InputMode::Tl);
    assert_eq!(
        mapped(&keys),
        vec![((0, 3), "tl:tai")],
        "TL space must stay a hard boundary; no cross-space phrase key allowed",
    );
}

#[test]
fn closed_dead_end_prefix_is_not_rescued_by_its_phrase_reading() {
    // §18 guard (d) (USER report 2026-09-19: `iah8` trailed the whole `ia`
    // family). `ia` (end 2) is a non-longest single AND parses as `i`+`a`,
    // so guard (c) alone keeps it — but nothing leaves end 2 (`h8` is no
    // syllable) and the remainder carries a typed tone digit, so `ia` is a
    // closed dead end: committing it would strand `h8`. Only the longest
    // single `iah8` survives. Fixture rule: every production syllable that
    // is a strict prefix of `iah8` (`i`, `ia`, `iah`) plus the interior
    // chain `a` / `ah` / `ah8` is present, so the `i`+`a` phrase reading
    // and the `iah`-before-digit false boundary both actually fire.
    let inv = build_inventory(&["i1", "ia1", "iah4", "iah8", "a1", "ah4", "ah8"]);
    let keys = build_continuous_keys_with_inventory("iah8", &inv, phonetics::InputMode::Tl);
    assert_eq!(
        mapped(&keys),
        vec![((0, 4), "tl:iah8")],
        "closed dead-end `ia` must be suppressed despite its `i`+`a` reading",
    );
}

#[test]
fn typed_hyphen_after_the_remainder_closes_the_dead_end_too() {
    // §52 — `iah-`: the same shape as `iah8`, closed by the typed `-`
    // instead of a tone digit. `ia` (end 2) still parses as `i`+`a`, but
    // nothing leaves end 2 and the `-` after `h` says the syllable is
    // finished, so `ia` is a closed dead end again.
    let inv = build_inventory(&["i1", "ia1", "iah4", "iah8", "a1", "ah4", "ah8"]);
    let keys = build_continuous_keys_with_inventory("iah-", &inv, phonetics::InputMode::Tl);
    assert_eq!(
        mapped(&keys),
        vec![((0, 3), "tl:iah")],
        "closed dead-end `ia` must be suppressed when a typed `-` closes the remainder",
    );
    // Control: without the `-` the remainder `h` is still an open tail.
    let keys = build_continuous_keys_with_inventory("iah", &inv, phonetics::InputMode::Tl);
    assert!(
        mapped(&keys).iter().any(|(_, k)| *k == "tl:ia"),
        "got {keys:?}"
    );
}

#[test]
fn phrase_reachable_prefix_survives_while_the_remainder_is_open() {
    // Guard (d) negative controls — both halves of "closed dead end" are
    // required, so the mid-typing affordance is untouched:
    // - `iah` (no digit yet): `h` is an open pending tail that may still
    //   become `hoo`, so `ia` keeps surfacing exactly as before.
    // - `iakau3`: an edge leaves end 2 (`kau3`), so `ia` is no dead end
    //   even though the remainder carries a digit.
    let inv = build_inventory(&["i1", "ia1", "iah4", "iah8", "a1", "ah4", "ah8", "kau3"]);
    for input in ["iah", "iakau3"] {
        let keys = build_continuous_keys_with_inventory(input, &inv, phonetics::InputMode::Tl);
        let m = mapped(&keys);
        assert!(
            m.iter().any(|(_, k)| *k == "tl:ia"),
            "{input}: phrase-reachable `ia` with an open remainder must survive, got {m:?}",
        );
    }
}

/// `tsiok` + `siunn7` with every production syllable that is a strict
/// prefix of either (`tsi`, `tsio`, `si`, `siu`) and the interior chain past
/// `tsioksi` (`u`, `u7`, `un`, `ok`), so the dead-end chains actually fire.
fn tsiok_siunn_inventory() -> lexicon::SyllableInventory {
    build_inventory(&[
        "tsi1", "tsio1", "tsiok4", "ok4", "si1", "siu7", "siunn7", "u1", "u7", "un1",
    ])
}

#[test]
fn closed_dead_end_phrase_span_is_dropped() {
    // Guard (f): 祝壽 `tsiok-siū` at end 8 would strand `nn7`.
    // trace: F = 11 (`tsiok`|`siunn7`). End 8 `tsioksiu`: nothing leaves 8
    // (`nn7`). End 7 `tsioksi`: `u` / `un` leave 7 but die at 8 / 9 — a chain
    // that never reaches F. End 9 `tsioksiun`: nothing leaves 9 (`n7`). Each
    // remainder carries the typed `7`, so all three are closed dead ends.
    // `tsioksiunn-`: a typed `-` closes the remainder the way a digit does
    // (§52). `tsioksiunn7ts`: an open pending tail past F rescues nothing.
    let inv = tsiok_siunn_inventory();
    for (input, last) in [
        ("tsioksiunn7", (0, 11)),
        ("tsioksiunn-", (0, 10)),
        ("tsioksiunn7ts", (0, 11)),
    ] {
        let keys = build_continuous_keys_with_inventory(input, &inv, phonetics::InputMode::Tl);
        assert_eq!(
            mapped(&keys),
            vec![((0, 5), "tl:tsiok"), (last, "tl:tsioksiunn")],
            "{input}",
        );
    }
}

#[test]
fn phrase_span_survives_while_open_or_on_the_path_to_the_farthest_offset() {
    // Guard (f) negative controls.
    let inv = tsiok_siunn_inventory();
    // Toneless `tsioksiunn`: nothing closes the remainder, and the guard needs
    // a typed close, so every phrase end stays (unchanged from before (f)).
    let open = build_continuous_keys_with_inventory("tsioksiunn", &inv, phonetics::InputMode::Tl);
    assert!(
        mapped(&open).contains(&((0, 8), "tl:tsioksiu")),
        "got {open:?}"
    );
    // `tsioksiu7`: end 7 reaches F = 9 through `u7`, end 9 is F.
    // `tsioksiu7xoh7`: the mistyped tail `xoh7` has no edge, so F stays 9 and
    // the phrase before it is kept (behavioral-invariants §18: a phrase before
    // a dead remainder is not touched).
    for input in ["tsioksiu7", "tsioksiu7xoh7"] {
        let keys = build_continuous_keys_with_inventory(input, &inv, phonetics::InputMode::Tl);
        assert_eq!(
            mapped(&keys),
            vec![
                ((0, 5), "tl:tsiok"),
                ((0, 7), "tl:tsioksi"),
                ((0, 9), "tl:tsioksiu")
            ],
            "{input}",
        );
    }
}

#[test]
fn a_chain_that_dies_does_not_rescue_a_single_prefix() {
    // Guard (d), chain form. trace: singles from 0 are `ku` (2), `kua` (3)
    // and the longest `kuainn7` (7) = F. `kua` reads as `ku`+`a`, and `i` /
    // `in` leave end 3 — but they die at 4 / 5 (`nn7` / `n7`), so end 3 never
    // reaches F and its remainder carries `7`: a closed dead end, dropped.
    // Ends 4 / 5 (`kua`+`i`, `kua`+`in`) go by guard (f). Hermetic on
    // purpose: production has `inn7`, which reaches F from `kua`.
    let inv = build_inventory(&["ku1", "kua1", "kuainn7", "u1", "a1", "i1", "in1"]);
    let keys = build_continuous_keys_with_inventory("kuainn7", &inv, phonetics::InputMode::Tl);
    assert_eq!(mapped(&keys), vec![((0, 7), "tl:kuainn7")]);
    // Control: toneless, the remainder stays open and `kua` keeps surfacing.
    let keys = build_continuous_keys_with_inventory("kuainn", &inv, phonetics::InputMode::Tl);
    assert!(mapped(&keys).contains(&((0, 3), "tl:kua")), "got {keys:?}");
}

#[test]
fn a_dead_longest_single_gives_way_to_the_longest_live_one() {
    // Guard (b) + (d): `khitshiu2` (起手). trace: singles from 0 are `khi` (3)
    // and `khit` (4). After `khit` the remainder `shiu2` has no syllable and
    // carries the typed `2`: a closed dead end, dropped although it is the
    // longest single. `khi` reaches F = 9 through `tshiu2`, so it is the
    // longest live single and stays. Strict prefixes: `khi` ⊂ `khit`,
    // `tshi` ⊂ `tshiu`; `u2` is the interior chain past `khitshi`.
    let inv = build_inventory(&["khi2", "khit4", "tshi1", "tshiu2", "u2", "si1", "siu2"]);
    for (input, expected) in [
        (
            "khitshiu2",
            vec![
                ((0, 3), "tl:khi"),
                ((0, 7), "tl:khitshi"),
                ((0, 9), "tl:khitshiu"),
            ],
        ),
        // A typed `-` closes the remainder the way a digit does (§52).
        (
            "khitshiu-",
            vec![
                ((0, 3), "tl:khi"),
                ((0, 7), "tl:khitshi"),
                ((0, 8), "tl:khitshiu"),
            ],
        ),
        // Controls. Toneless: no typed close, `khit` stays the longest single.
        (
            "khitshiu",
            vec![
                ((0, 4), "tl:khit"),
                ((0, 7), "tl:khitshi"),
                ((0, 8), "tl:khitshiu"),
            ],
        ),
        // `khit` continues into `siu2`, so it is live and `khi` stays dropped.
        (
            "khitsiu2",
            vec![
                ((0, 4), "tl:khit"),
                ((0, 6), "tl:khitsi"),
                ((0, 8), "tl:khitsiu"),
            ],
        ),
        // A typed tone on `khit4` is a boundary every path shares.
        (
            "khit4tshiu2",
            vec![
                ((0, 5), "tl:khit4"),
                ((0, 9), "tl:khittshi"),
                ((0, 11), "tl:khit4tshiu2"),
            ],
        ),
    ] {
        let keys = build_continuous_keys_with_inventory(input, &inv, phonetics::InputMode::Tl);
        assert_eq!(mapped(&keys), expected, "{input}");
    }
    // `kuain5` / POJ `koain5`: `kuai` would strand `n5`; `kua` reaches F
    // through `in5`. Strict prefixes `ku` ⊂ `kua` ⊂ `kuai`, `i` ⊂ `in`.
    let inv = build_inventory(&["ku1", "kua1", "kuai1", "a1", "i1", "in5"]);
    let keys = build_continuous_keys_with_inventory("kuain5", &inv, phonetics::InputMode::Tl);
    assert_eq!(
        mapped(&keys),
        vec![((0, 3), "tl:kua"), ((0, 6), "tl:kuain")]
    );
    let inv = build_poj_inventory(&["ko1", "koa1", "koai1", "a1", "i1", "in5"]);
    let keys = build_continuous_keys_with_inventory("koain5", &inv, phonetics::InputMode::Poj);
    assert_eq!(
        mapped(&keys),
        vec![((0, 3), "poj:koa"), ((0, 6), "poj:koain")]
    );
}

#[test]
fn a_tone_digit_past_the_farthest_offset_keeps_the_anchor() {
    // `laikhi4` (來去 with a slipped tone key: `khi4` is no syllable).
    // trace: `la`+`ik` reaches F = 4; nothing leaves 3 (`khi4` invalid, and
    // `khi` before a digit is a false boundary), so `lai` cannot reach F —
    // the only close, the `4`, lies past F where no path goes, so `lai` does
    // not give way and stays the longest-match anchor.
    // Strict prefixes: `la` ⊂ `lai`, `i` ⊂ `ik`.
    let inv = build_inventory(&["la1", "lai5", "i1", "ik4", "khi1"]);
    let keys = build_continuous_keys_with_inventory("laikhi4", &inv, phonetics::InputMode::Tl);
    assert_eq!(mapped(&keys), vec![((0, 3), "tl:lai"), ((0, 4), "tl:laik")]);
}
