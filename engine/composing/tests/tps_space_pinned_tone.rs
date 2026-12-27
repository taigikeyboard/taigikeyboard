//! A3 (§41) — TPS keyboard-space tone pinning integration test.
//!
//! Reported bug (Gmail `19eeca0bc4a8e6e1`, v3.6.3):
//! "On the TPS keyboard, tones 1 and 4 cannot be picked with the space key;
//! the other tones work." TPS writes
//! tones 2/3/5/6/7/8/9 with a standalone mark, so typing the mark already
//! filters candidates to that tone (§17). Tones 1 (open rime) and 4 (stop
//! coda ㆴㆵㆻㆷ) carry NO mark — the keyboard's space is their only
//! delimiter — and the space was stripped to zero width before key
//! selection (§31 cross-space phrase edges), so every tone of the toneless
//! key came back. `ㄒㄧ`␣ surfaced 是 (si7) / 時 (si5) / 死 (si2) instead of
//! 詩 (si1), and `ㄐㄧㆵ`␣ surfaced the higher-frequency 一 (tsit8) instead
//! of 這 (tsit4).
//!
//! After the fix a span that ENDS on the stripped space keeps only readings
//! whose syllable at that boundary carries an unmarked tone (1 or 4). A
//! barrier strictly INSIDE a span stays a plain syllable boundary, which is
//! what keeps §31's `ㄍㄠ`␣`ㄉㄞ˪` → 交代 alive (its first syllable is
//! kau1, but the phrase's own span runs THROUGH the space, not up to it).
//!
//! Fixture shape follows `continuous_explicit_tone.rs`: hermetic
//! `LexiconHandle` install, `dictionary.fst` emitting BOTH the toneless
//! `tps:<tps_notone>` and toned `tps:<tps_num>` families like production
//! `dictionary/build/create_fst.py:126-141`. Per the fixture-coverage rule
//! in `docs/contributing/known-pitfalls.md`, every strict prefix of a probed
//! key that is itself a production syllable is present as a control row
//! (之/tsi under ㄐㄧㆵ) and asserted on.

use crate::common::Fetch;
use crate::common::{
    build_dictionary_fst_tps, build_syllables_fst_tps, build_tkdb_v4, config,
    empty_association_bin, fetch_at_pos_response, install_lexicon, Row,
};
use lexicon::CustomEntry;
use test_support::{engine_install_lock, write_temp};

/// Four families, each minimal for one axis of the fix:
/// - `ㄒㄧ` open rime: 詩 (si1, unmarked) vs 死 (si2) / 是 (si7). The
///   higher-frequency wrong-tone rows are what the reporter saw.
/// - `ㄐㄧㆵ` stop coda: 這 (tsit4, unmarked) vs 一 (tsit8, dotted coda,
///   the higher frequency). 之 (tsi1) is the strict-prefix control.
/// - `ㄍㆲ` + `ㄍㄛ˪`: 公告 (kong1-kò) vs the far likelier 廣告 (kóng-kò).
/// - `ㄍㄠ` + `ㄉㄞ˪`: 交 (kau1) vs 到 (kau3) / 猴 (kau5) for the pinned
///   leading span, and 交代 (kau1-tài) for the §31 cross-space phrase.
fn fixture_rows() -> Vec<Row> {
    vec![
        Row {
            toneless_key: "",
            hanji: "詩",
            tl: "si",
            syll: 1,
            freq: 50,
        },
        Row {
            toneless_key: "",
            hanji: "死",
            tl: "sí",
            syll: 1,
            freq: 900,
        },
        Row {
            toneless_key: "",
            hanji: "是",
            tl: "sī",
            syll: 1,
            freq: 1000,
        },
        Row {
            toneless_key: "",
            hanji: "這",
            tl: "tsit",
            syll: 1,
            freq: 90,
        },
        Row {
            toneless_key: "",
            hanji: "一",
            tl: "tsi̍t",
            syll: 1,
            freq: 800,
        },
        Row {
            toneless_key: "",
            hanji: "之",
            tl: "tsi",
            syll: 1,
            freq: 40,
        },
        Row {
            toneless_key: "",
            hanji: "交",
            tl: "kau",
            syll: 1,
            freq: 60,
        },
        Row {
            toneless_key: "",
            hanji: "到",
            tl: "kàu",
            syll: 1,
            freq: 700,
        },
        Row {
            toneless_key: "",
            hanji: "猴",
            tl: "kâu",
            syll: 1,
            freq: 300,
        },
        Row {
            toneless_key: "",
            hanji: "交代",
            tl: "kau-tài",
            syll: 2,
            freq: 200,
        },
        Row {
            toneless_key: "",
            hanji: "公",
            tl: "kong",
            syll: 1,
            freq: 100,
        },
        Row {
            toneless_key: "",
            hanji: "告",
            tl: "kò",
            syll: 1,
            freq: 100,
        },
        Row {
            toneless_key: "",
            hanji: "公告",
            tl: "kong-kò",
            syll: 2,
            freq: 10,
        },
        Row {
            toneless_key: "",
            hanji: "廣告",
            tl: "kóng-kò",
            syll: 2,
            freq: 900,
        },
        Row {
            toneless_key: "",
            hanji: "件",
            tl: "kiānn",
            syll: 1,
            freq: 300,
        },
        Row {
            toneless_key: "",
            hanji: "一件",
            tl: "tsi̍t-kiānn",
            syll: 2,
            freq: 900,
        },
        Row {
            toneless_key: "",
            hanji: "正",
            tl: "tsiann",
            syll: 1,
            freq: 100,
        },
        Row {
            toneless_key: "",
            hanji: "誠",
            tl: "tsiânn",
            syll: 1,
            freq: 400,
        },
        Row {
            toneless_key: "",
            hanji: "實",
            tl: "si̍t",
            syll: 1,
            freq: 500,
        },
        Row {
            toneless_key: "",
            hanji: "正實",
            tl: "tsiann-si̍t",
            syll: 2,
            freq: 100,
        },
        Row {
            toneless_key: "",
            hanji: "誠實",
            tl: "tsiânn-si̍t",
            syll: 2,
            freq: 500,
        },
    ]
}

fn install_fixture_tps() {
    let rows = fixture_rows();
    let dict_path = write_temp("dictionary-tps.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst_tps(&rows);
    let association_path = write_temp("association-tps.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst_tps(&rows);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

/// Drive `raw` through `Start → FetchAtPos` in TPS mode
/// and return the candidate hanji list.
fn fetch_hanji(raw: &str) -> Vec<String> {
    fetch_hanji_with_custom(raw, Vec::new())
}

/// [`fetch_hanji`] with `custom_dictionary.db` entries attached — the
/// lexicon whole-buffer merge, which the empty-list helper never exercises,
/// and the walker's per-edge custom rows (a TL / POJ roman keys by its
/// Bopomofo face, `custom_toneless_key`), both answering the same pin.
fn fetch_hanji_with_custom(raw: &str, custom: Vec<CustomEntry>) -> Vec<String> {
    let cfg = config("tps");
    let resp = fetch_at_pos_response(
        &cfg,
        raw,
        Fetch {
            custom,
            ..Default::default()
        },
    );
    resp.continuous
        .map(|c| {
            c.candidates
                .into_iter()
                .filter_map(|cand| cand.hanji)
                .collect()
        })
        .unwrap_or_default()
}

/// Candidate `(hanji, consumed_span_end)` pairs for `raw`, for the tests
/// that care about how much of the buffer a commit would eat.
fn fetch_spans(raw: &str) -> Vec<(String, u32)> {
    let cfg = config("tps");
    let resp = fetch_at_pos_response(&cfg, raw, Fetch::default());
    resp.continuous
        .map(|c| {
            c.candidates
                .into_iter()
                .filter_map(|cand| cand.hanji.map(|h| (h, cand.consumed_span_end)))
                .collect()
        })
        .unwrap_or_default()
}

/// The TPS surface of one TL syllable, as the keyboard emits it.
fn tps(tl: &str) -> String {
    phonetics::tps_num_from_tl(tl)
}

// INVARIANT_TPS_SPACE_PINS_UNMARKED_TONE (behavioral-invariants.md §41)
#[test]
fn space_pins_tone_one_on_open_rime() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // The headline case: `ㄒㄧ` + space = "si, first tone". 詩 (si1) only —
    // 死 (si2) and 是 (si7) share the toneless key and outrank it by
    // frequency, which is exactly what the reporter saw.
    let raw = format!("{} ", tps("si"));
    let hanji = fetch_hanji(&raw);
    assert!(
        hanji.iter().any(|h| h == "詩"),
        "{raw:?} must surface 詩 (si1); got {hanji:?}"
    );
    assert!(
        !hanji.iter().any(|h| h == "死" || h == "是"),
        "{raw:?} must NOT surface 死 (si2) / 是 (si7); got {hanji:?}"
    );
}

#[test]
fn no_space_still_surfaces_every_tone_on_open_rime() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // No-tone affordance unchanged: without the space every tone stays.
    let raw = tps("si");
    let hanji = fetch_hanji(&raw);
    for expected in ["詩", "死", "是"] {
        assert!(
            hanji.iter().any(|h| h == expected),
            "toneless {raw:?} must surface {expected}; got {hanji:?}"
        );
    }
}

// INVARIANT_TPS_SPACE_PINS_UNMARKED_TONE (behavioral-invariants.md §41)
#[test]
fn space_pins_tone_four_on_stop_coda() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // Stop coda: `ㄐㄧㆵ` + space = "tsit, fourth tone". 這 (tsit4) only —
    // 一 (tsi̍t, tone 8) writes the same coda glyph plus a dot and carries
    // ~9x the frequency, so pre-fix it owned the strip.
    let raw = format!("{} ", tps("tsit"));
    let hanji = fetch_hanji(&raw);
    assert!(
        hanji.iter().any(|h| h == "這"),
        "{raw:?} must surface 這 (tsit4); got {hanji:?}"
    );
    assert!(
        !hanji.iter().any(|h| h == "一"),
        "{raw:?} must NOT surface 一 (tsit8, marked coda); got {hanji:?}"
    );
    // Strict-prefix control (fixture-coverage rule): 之 (tsi1) is a valid
    // production syllable and a strict prefix of the probed key, so it must
    // be named explicitly. §18 longest-match suppression drops the shorter
    // single syllable, and the tone pin does not resurrect it.
    assert!(
        !hanji.iter().any(|h| h == "之"),
        "{raw:?} must NOT surface the shorter single syllable 之 (§18); got {hanji:?}"
    );
}

#[test]
fn no_space_still_surfaces_tone_eight_on_stop_coda() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    let raw = tps("tsit");
    let hanji = fetch_hanji(&raw);
    for expected in ["這", "一"] {
        assert!(
            hanji.iter().any(|h| h == expected),
            "toneless {raw:?} must surface {expected}; got {hanji:?}"
        );
    }
}

#[test]
fn interior_space_keeps_cross_barrier_phrase() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // §31 regression pin: 交代 (kau1-tài) spans THROUGH the space, so the
    // space is an interior syllable boundary for it, not a tone
    // instruction. The phrase must survive even though its leading
    // syllable is unmarked.
    let raw = format!("{} {}", tps("kau"), tps("tài"));
    let hanji = fetch_hanji(&raw);
    assert!(
        hanji.iter().any(|h| h == "交代"),
        "{raw:?} must still surface 交代 (§31 cross-space phrase); got {hanji:?}"
    );
}

#[test]
fn trailing_space_pins_leading_span_only() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // The span that STOPS on the space is pinned: `ㄍㄠ` + space keeps 交
    // (kau1) and drops 到 (kau3) / 猴 (kau5), both higher-frequency.
    let raw = format!("{} ", tps("kau"));
    let hanji = fetch_hanji(&raw);
    assert!(
        hanji.iter().any(|h| h == "交"),
        "{raw:?} must surface 交 (kau1); got {hanji:?}"
    );
    assert!(
        !hanji.iter().any(|h| h == "到" || h == "猴"),
        "{raw:?} must NOT surface 到 (kau3) / 猴 (kau5); got {hanji:?}"
    );
}

#[test]
fn marked_tail_is_not_pinned_by_a_trailing_space() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // A tail that already carries a tone mark took the verbatim toned key,
    // so a trailing space must not re-interpret it as tone 1/4 and empty
    // the strip: `ㄍㄠ˪` + space still surfaces 到 (kau3).
    let raw = format!("{} ", tps("kàu"));
    let hanji = fetch_hanji(&raw);
    assert!(
        hanji.iter().any(|h| h == "到"),
        "{raw:?} must still surface 到 (kau3); got {hanji:?}"
    );
    assert!(
        !hanji.iter().any(|h| h == "交"),
        "{raw:?} must NOT surface 交 (kau1, wrong tone); got {hanji:?}"
    );
}

#[test]
fn space_pin_also_gates_custom_dictionary_entries() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // Codex post-impl 2026-08-20 asked for this coverage: a custom entry
    // is appended AFTER dictionary filtering, so without its own gate the
    // "only tone 1/4" promise leaks through the custom source — `ㄒㄧ`␣
    // would still show a tone-7 entry the user did not ask for.
    let marked = vec![CustomEntry {
        roman: "sī".into(),
        hanji: Some("侍".into()),
    }];
    let raw = format!("{} ", tps("si"));
    let hanji = fetch_hanji_with_custom(&raw, marked.clone());
    assert!(
        !hanji.iter().any(|h| h == "侍"),
        "{raw:?} must NOT surface a tone-7 custom entry; got {hanji:?}"
    );
    assert!(
        hanji.iter().any(|h| h == "詩"),
        "{raw:?} must still surface 詩 (si1) with a custom entry present; got {hanji:?}"
    );

    // Same entry with no space typed → the custom entry is visible again
    // (the toneless affordance is unchanged for custom too).
    let toneless = tps("si");
    let hanji_toneless = fetch_hanji_with_custom(&toneless, marked);
    assert!(
        hanji_toneless.iter().any(|h| h == "侍"),
        "toneless {toneless:?} must surface the custom entry; got {hanji_toneless:?}"
    );
}

#[test]
fn space_pin_keeps_an_unmarked_custom_entry() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // The other half of the gate: a custom entry whose pinned syllable IS
    // unmarked survives. `sai` (tone 1) under `ㄙㄞ`␣ — a key the fixture
    // dictionary has no row for, so the entry can only arrive through the
    // custom path.
    let unmarked = vec![CustomEntry {
        roman: "sai".into(),
        hanji: Some("私".into()),
    }];
    let raw = format!("{} ", tps("sai"));
    let hanji = fetch_hanji_with_custom(&raw, unmarked);
    assert!(
        hanji.iter().any(|h| h == "私"),
        "{raw:?} must surface the tone-1 custom entry; got {hanji:?}"
    );
}

#[test]
fn space_pin_gates_a_custom_stop_coda_entry() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // Stop-coda half: tone 8 (`tsi̍t`) is marked, so `ㄐㄧㆵ`␣ must drop the
    // custom entry while the tone-4 dictionary row 這 stays.
    let marked = vec![CustomEntry {
        roman: "tsi̍t".into(),
        hanji: Some("蜀".into()),
    }];
    let raw = format!("{} ", tps("tsit"));
    let hanji = fetch_hanji_with_custom(&raw, marked);
    assert!(
        !hanji.iter().any(|h| h == "蜀"),
        "{raw:?} must NOT surface a tone-8 custom entry; got {hanji:?}"
    );
    assert!(
        hanji.iter().any(|h| h == "這"),
        "{raw:?} must still surface 這 (tsit4); got {hanji:?}"
    );
}

#[test]
fn pinned_candidate_span_consumes_the_trailing_separator() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // §41 — the space the user pressed is a marker, so a candidate covering
    // the whole buffer must consume it too. A span stopping one byte short
    // leaves a lone `" "` pending: invisible (the display seam hides it) but
    // enough to keep the engine composing a phantom buffer.
    let raw = format!("{} ", tps("si"));
    let spans = fetch_spans(&raw);
    let (_, end) = spans
        .iter()
        .find(|(hanji, _)| hanji == "詩")
        .unwrap_or_else(|| panic!("詩 must be a candidate for {raw:?}; got {spans:?}"));
    assert_eq!(
        *end as usize,
        raw.len(),
        "{raw:?}: 詩's span must reach raw len so the commit eats the marker"
    );
}

// §17 case 4 + §41: an interior space strictly pins tones 1 / 4 (dropping
// wrong-tone phrases like 廣告 kóng-kò), while hyphen-only `-` or no space
// keeps every tone in corpus order.
#[test]
fn interior_space_pins_unmarked_tone_and_hyphen_keeps_all_tones() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    let two_syllable_words = |raw: &str| {
        let mut hanji = fetch_hanji(raw);
        hanji.retain(|h| h == "公告" || h == "廣告");
        hanji
    };
    let (kong, ko, ko_untoned) = (tps("kong"), tps("kò"), tps("ko"));
    // Interior space (with or without a tone mark on the next syllable) keeps
    // only tone-1 公告 and drops tone-2 廣告.
    assert_eq!(two_syllable_words(&format!("{kong} {ko}")), ["公告"]);
    assert_eq!(
        two_syllable_words(&format!("{kong} {ko_untoned}")),
        ["公告"]
    );
    // No space or hyphen-only `-` keeps both in corpus order.
    assert_eq!(two_syllable_words(&format!("{kong}{ko}")), ["廣告", "公告"]);
    assert_eq!(
        two_syllable_words(&format!("{kong}-{ko}")),
        ["廣告", "公告"]
    );
    // Custom tone-2 entry is also gated by the interior space pin.
    let custom = vec![CustomEntry {
        roman: "kóng-kò".to_owned(),
        hanji: Some("廣告".to_owned()),
    }];
    assert_eq!(
        fetch_hanji_with_custom(&format!("{kong} {ko}"), custom).first(),
        Some(&"公告".to_owned())
    );
}

#[test]
fn interior_space_pins_tone_four_phrase_and_drops_tone_eight() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // Space (alone or alongside `-`) pins tone 4: `一件` (tsit8) is dropped,
    // so the walker synthesizes `這件` (tsit4 + kiann7).
    for raw in ["ㄐㄧㆵ ㄍㄧㆩ", "ㄐㄧㆵ -ㄍㄧㆩ", "ㄐㄧㆵ- ㄍㄧㆩ"] {
        let hanji = fetch_hanji(raw);
        assert_eq!(
            hanji.first().map(String::as_str),
            Some("這件"),
            "{raw:?} must lead with 這件; got {hanji:?}"
        );
        assert!(
            !hanji.iter().any(|h| h == "一件"),
            "{raw:?} must NOT surface 一件 (tone 8); got {hanji:?}"
        );
    }
    // Hyphen-only (`-` without space) or no separator keeps all tones (`一件`).
    for raw in ["ㄐㄧㆵ-ㄍㄧㆩ", "ㄐㄧㆵㄍㄧㆩ"] {
        let hanji = fetch_hanji(raw);
        assert!(
            hanji.iter().any(|h| h == "一件"),
            "{raw:?} without space must still surface 一件; got {hanji:?}"
        );
    }
}

#[test]
fn interior_space_pins_tone_one_phrase_and_drops_tone_five() {
    let _lock = engine_install_lock();
    install_fixture_tps();
    // No separator or hyphen-only (`-` without space): both `誠實` (tone 5)
    // and `正實` (tone 1) surface.
    for raw in ["ㄐㄧㆩㄒㄧㆵ", "ㄐㄧㆩ-ㄒㄧㆵ"] {
        let hanji = fetch_hanji(raw);
        assert!(
            hanji.iter().any(|h| h == "誠實") && hanji.iter().any(|h| h == "正實"),
            "{raw:?} without space must surface both 誠實 and 正實; got {hanji:?}"
        );
    }
    // Space (alone or alongside `-`): strictly pins tone 1 → `正實` only,
    // dropping `誠實` (tone 5).
    for raw in ["ㄐㄧㆩ ㄒㄧㆵ", "ㄐㄧㆩ -ㄒㄧㆵ", "ㄐㄧㆩ- ㄒㄧㆵ"] {
        let hanji = fetch_hanji(raw);
        assert_eq!(
            hanji.first().map(String::as_str),
            Some("正實"),
            "{raw:?} must lead with 正實 (tone 1); got {hanji:?}"
        );
        assert!(
            !hanji.iter().any(|h| h == "誠實"),
            "{raw:?} must NOT surface 誠實 (tone 5); got {hanji:?}"
        );
    }
}
