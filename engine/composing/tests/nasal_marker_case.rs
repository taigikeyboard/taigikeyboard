//! ⁿ becomes ᴺ in capitals (`AppConfig.force_lowercase_nasal_marker`, USER 2026-09-22)
//! integration test (`behavioral-invariants.md` §53). One nasal-marker case
//! rule for the §34 literal (preedit) and every candidate's `roman`: by
//! default (proto `false`, the switch ON) the marker follows the typed
//! capital — `ᴺ` U+1D3A, as the preedit has since PR #102; with the flag
//! (the switch OFF) it is always `ⁿ` U+207F. The identity sidechannels
//! (`display_text`, `canonical_tl`) are the same either way.
//!
//! Hermetic `LexiconHandle` install comes from `tests/common/mod.rs`.

use protos::engine::{AppConfig, NasalMarkerCaseMode};

use crate::common;
use crate::common::Fetch;
use crate::common::{
    build_dictionary_fst, build_syllables_fst, build_tkdb_v4, cell_with_hanji, config,
    empty_association_bin, fetch_cells, install_lexicon, Cell, Row,
};
use lexicon::CustomEntry;
use test_support::{engine_install_lock, write_temp};

fn fixture_rows() -> Vec<Row> {
    vec![
        Row {
            toneless_key: "siann",
            hanji: "聲",
            tl: "siann",
            syll: 1,
            freq: 9000,
        },
        Row {
            toneless_key: "siannim",
            hanji: "聲音",
            tl: "siann-im",
            syll: 2,
            freq: 9000,
        },
        Row {
            toneless_key: "im",
            hanji: "音",
            tl: "im",
            syll: 1,
            freq: 100,
        },
        Row {
            toneless_key: "annesiann",
            hanji: "按呢聲",
            tl: "an-ne-siann",
            syll: 3,
            freq: 9000,
        },
    ]
}

fn install_fixture() {
    let rows = fixture_rows();
    let dict_path = write_temp("dictionary.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst(&["siann1", "im1", "an1", "ne1"]);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

/// POJ with the `nn` double tap on, so `SIANN` reaches the tone chain as
/// `SIAⁿ` — the shape the mobile `nn` key and every desktop produce.
fn fetch(raw: &str, force_lowercase_nasal_marker: bool) -> Vec<Cell> {
    fetch_with_custom(raw, "poj", force_lowercase_nasal_marker, vec![])
}

fn fetch_with_custom(
    raw: &str,
    input_mode: &str,
    force_lowercase_nasal_marker: bool,
    custom: Vec<CustomEntry>,
) -> Vec<Cell> {
    let cfg = AppConfig {
        nn_doubletap_enabled: true,
        force_lowercase_nasal_marker,
        ..config(input_mode)
    };
    let fetch = Fetch {
        custom,
        ..Default::default()
    };
    fetch_cells(&cfg, raw, fetch)
}

/// A custom row carrying the capital nasal marker in its Han-Lo hanji.
fn custom_capital_siann_hanji() -> Vec<CustomEntry> {
    vec![CustomEntry {
        roman: "siann".into(),
        hanji: Some("我SIA\u{1d3a}".into()),
    }]
}

#[test]
fn the_rule_is_triggered_by_the_marker_not_the_mode() {
    let _lock = engine_install_lock();
    install_fixture();
    // TL has no nasal marker of its own, so a POJ-saved custom roman converts
    // to TL (`SIANN`); a custom row that still carries a nasal marker (e.g.
    // inside its Han-Lo hanji) follows the same rule the TL preedit already
    // applies to a typed marker: `SIAᴺ` under the default, `SIAⁿ` when forced.
    for (force_lowercase, expected) in [(false, "我SIA\u{1d3a}"), (true, "我SIA\u{207f}")] {
        let cells = fetch_with_custom("SIANN", "tl", force_lowercase, custom_capital_siann_hanji());
        assert!(
            cells.iter().any(|c| c.0.as_deref() == Some(expected)),
            "force_lowercase={force_lowercase}: {cells:?}"
        );
    }
    let poj_roman_custom = vec![CustomEntry {
        roman: "SIA\u{1d3a}".into(),
        hanji: Some("聲".into()),
    }];
    let cells = fetch_with_custom("SIANN", "tl", false, poj_roman_custom);
    assert_eq!(cell_with_hanji(&cells, "聲").1, "SIANN");
}

#[test]
fn caps_lock_default_writes_the_capital_nasal_marker() {
    let _lock = engine_install_lock();
    install_fixture();
    // trace: literal "SIANN" → nn double tap "SIAⁿ" → no tone digit →
    // `adjust_nasal_marker_case` after the capital A → "SIAᴺ". Candidate
    // 聲: `recase_all` raises "siann" → "SIANN", the POJ render title-cases
    // to "Siaⁿ" and `raise_case` (CapsLocked) leaves the marker → "SIAⁿ";
    // Step 5 then applies the same rule as the literal → "SIAᴺ".
    let cells = fetch("SIANN", false);
    assert_eq!(cells[0].1, "SIA\u{1d3a}", "the §34 literal");
    assert_eq!(cell_with_hanji(&cells, "聲").1, "SIA\u{1d3a}");
    assert_eq!(
        cell_with_hanji(&fetch("SIANNIM", false), "聲音").1,
        "SIA\u{1d3a}-IM"
    );
}

#[test]
fn caps_lock_keeps_a_custom_entry_with_a_nasal_marker_all_caps_in_poj_mode() {
    let _lock = engine_install_lock();
    install_fixture();
    // Retro Codex review of #89 (2026-09-22): the stored `ⁿ` is an
    // alphabetic lowercase char, so the whole-string case read behind the
    // POJ render called the raised row "title case" and lowered it to
    // `Sia-Sia` … per token now. trace: custom "sia-siaⁿ" → `recase_all`
    // raises to "SIA-SIAⁿ" → POJ render title-cases "Sia-Siaⁿ" → per-token
    // `match_case` re-raises "SIA-SIAⁿ" → §53 pass → "SIA-SIAᴺ".
    let custom = vec![CustomEntry {
        roman: "sia-sia\u{207f}".into(),
        hanji: Some("聲聲".into()),
    }];
    let cells = fetch_with_custom("SIASIANN", "poj", false, custom.clone());
    assert_eq!(cell_with_hanji(&cells, "聲聲").1, "SIA-SIA\u{1d3a}");
    // Forced lowercase marker: the letters still keep Caps Lock.
    let cells = fetch_with_custom("SIASIANN", "poj", true, custom.clone());
    assert_eq!(cell_with_hanji(&cells, "聲聲").1, "SIA-SIA\u{207f}");
    // Negative control: lowercase typing leaves the row as stored.
    let cells = fetch_with_custom("siasiann", "poj", false, custom);
    assert_eq!(cell_with_hanji(&cells, "聲聲").1, "sia-sia\u{207f}");
}

// INVARIANT_NASAL_MARKER_CASE_FOLLOWS_THE_SWITCH (behavioral-invariants.md §53)
#[test]
fn force_lowercase_nasal_marker_renders_the_literal_and_every_candidate_with_a_lowercase_marker() {
    let _lock = engine_install_lock();
    install_fixture();
    let on = fetch("SIANN", true);
    assert_eq!(on[0].1, "SIA\u{207f}", "the §34 literal");
    assert_eq!(on[0].2, on[0].1, "the literal stays WYSIWYG (§34)");
    let siann = cell_with_hanji(&on, "聲");
    assert_eq!(siann.1, "SIA\u{207f}", "rendered roman");
    // Same rows, same order, same identity — only `roman` differs.
    let off = fetch("SIANN", false);
    assert_eq!(on.len(), off.len());
    for (a, b) in on.iter().zip(&off).skip(1) {
        assert_eq!((&a.0, &a.2, &a.3), (&b.0, &b.2, &b.3), "{a:?} vs {b:?}");
    }
}

#[test]
fn force_lowercase_nasal_marker_keeps_the_letters_capital_across_a_compound() {
    let _lock = engine_install_lock();
    install_fixture();
    let cells = fetch("SIANNIM", true);
    let siann_im = cell_with_hanji(&cells, "聲音");
    assert_eq!(siann_im.1, "SIA\u{207f}-IM", "only the marker is lowered");
}

#[test]
fn force_lowercase_nasal_marker_changes_nothing_for_lowercase_typing() {
    let _lock = engine_install_lock();
    install_fixture();
    let on = fetch("siann", true);
    let off = fetch("siann", false);
    assert_eq!(cell_with_hanji(&on, "聲").1, "sia\u{207f}");
    // Same rows, same order, same identity, same roman.
    assert_eq!(on, off);
}

#[test]
fn under_a_roman_only_display_the_literal_and_the_dictionary_row_now_read_the_same_and_collapse() {
    let _lock = engine_install_lock();
    install_fixture();
    // Romanization Only (`candidate_display_mode` = ROMAN_ONLY): before this rule the
    // Caps Lock literal `SIAᴺ` and the 聲 row `SIAⁿ` differed only in the
    // marker's case and showed as two cells; now they read the same, so
    // `dedupe_display_roman` keeps one and the literal adopts 聲's identity
    // (`adopt_collapsed_dict_identity`) — whichever way the switch is set.
    for (force_lowercase, expected) in [(false, "SIA\u{1d3a}"), (true, "SIA\u{207f}")] {
        let cfg = AppConfig {
            nn_doubletap_enabled: true,
            force_lowercase_nasal_marker: force_lowercase,
            ..common::config_with_display_mode("poj", 2)
        };
        let cells = fetch_cells(&cfg, "SIANN", Fetch::default());
        assert_eq!(cells[0].1, expected, "force_lowercase={force_lowercase}");
        assert_eq!(cells[0].2, "聲", "the literal carries 聲's 詞頻 key");
        assert_eq!(
            cells.iter().filter(|c| c.1 == expected).count(),
            1,
            "one cell reads {expected}: {cells:?}"
        );
    }
}

fn fetch_with_mode(raw: &str, mode: NasalMarkerCaseMode) -> Vec<Cell> {
    let cfg = AppConfig {
        nn_doubletap_enabled: true,
        nasal_marker_case_mode: mode as i32,
        ..config("poj")
    };
    fetch_cells(&cfg, raw, Fetch::default())
}

#[test]
fn follow_first_n_distinguishes_all_four_nn_case_combinations() {
    let _lock = engine_install_lock();
    install_fixture();
    // Four-way contrast for both lowercase-stem and uppercase-stem inputs:
    // nn / nN → ⁿ (U+207F), Nn / NN → ᴺ (U+1D3A).
    let cases = [
        ("siann", "sia\u{207f}", "sia\u{207f}"),
        ("sianN", "sia\u{207f}", "sia\u{207f}"),
        ("siaNn", "sia\u{1d3a}", "sia\u{1d3a}"),
        ("siaNN", "sia\u{1d3a}", "sia\u{1d3a}"),
        ("SIAnn", "SIA\u{207f}", "Sia\u{207f}"),
        ("SIAnN", "SIA\u{207f}", "Sia\u{207f}"),
        ("SIANn", "SIA\u{1d3a}", "Sia\u{1d3a}"),
        ("SIANN", "SIA\u{1d3a}", "SIA\u{1d3a}"),
    ];
    for (raw, expected_literal, expected_candidate) in cases {
        let cells = fetch_with_mode(raw, NasalMarkerCaseMode::FollowFirstN);
        assert_eq!(cells[0].1, expected_literal, "literal for {raw}");
        assert_eq!(
            cell_with_hanji(&cells, "聲").1,
            expected_candidate,
            "candidate for {raw}"
        );
    }
}

#[test]
fn follow_first_n_handles_compounds_and_roman_only_collapse() {
    let _lock = engine_install_lock();
    install_fixture();
    assert_eq!(
        cell_with_hanji(
            &fetch_with_mode("SIAnnIM", NasalMarkerCaseMode::FollowFirstN),
            "聲音"
        )
        .1,
        "Sia\u{207f}-im"
    );
    assert_eq!(
        cell_with_hanji(
            &fetch_with_mode("SIANnIM", NasalMarkerCaseMode::FollowFirstN),
            "聲音"
        )
        .1,
        "Sia\u{1d3a}-im"
    );
    assert_eq!(
        cell_with_hanji(
            &fetch_with_mode("SIANNIM", NasalMarkerCaseMode::FollowFirstN),
            "聲音"
        )
        .1,
        "SIA\u{1d3a}-IM"
    );
    // Romanization Only: literal `siaᴺ` and candidate `siaᴺ` collapse cleanly.
    let cfg = AppConfig {
        nn_doubletap_enabled: true,
        nasal_marker_case_mode: NasalMarkerCaseMode::FollowFirstN as i32,
        ..common::config_with_display_mode("poj", 2)
    };
    let cells = fetch_cells(&cfg, "siaNn", Fetch::default());
    assert_eq!(cells[0].1, "sia\u{1d3a}");
    assert_eq!(cells[0].2, "聲");
    assert_eq!(
        cells.iter().filter(|c| c.1 == "sia\u{1d3a}").count(),
        1,
        "collapsed to one cell: {cells:?}"
    );
}

/// An `nn` across a syllable break (`an-ne`) is no nasal marker, so it must not
/// hand its case to the marker after it.
#[test]
fn follow_first_n_skips_an_nn_across_a_syllable_break() {
    let _lock = engine_install_lock();
    install_fixture();
    for (raw, expected) in [
        ("annesiaNn", "an-ne-sia\u{1d3a}"),
        ("aNnesiann", "an-ne-sia\u{207f}"),
        ("an-nesiaNn", "an-ne-sia\u{1d3a}"),
    ] {
        let cells = fetch_with_mode(raw, NasalMarkerCaseMode::FollowFirstN);
        assert_eq!(
            cell_with_hanji(&cells, "按呢聲").1,
            expected,
            "candidate for {raw}: {cells:?}"
        );
    }
}
