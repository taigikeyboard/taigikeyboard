//! Custom-dictionary candidate `roman` display conversion across input modes.
//!
//! A custom entry saved in POJ, TL, or TPS renders its displayed `roman` in
//! the active input mode (`phonetics::api::custom_display_roman`), while its
//! identity and commit fields (`canonical_tl`, `display_text`) stay unchanged.

use crate::common::{
    build_dictionary_fst, build_dictionary_fst_tps, build_syllables_fst, build_syllables_fst_tps,
    build_tkdb_v4, cell_with_hanji, config, empty_association_bin, fetch_cells, install_lexicon,
    Fetch, Row,
};
use lexicon::CustomEntry;
use test_support::{engine_install_lock, write_temp};

fn fixture_rows() -> Vec<Row> {
    vec![Row {
        toneless_key: "tshainn",
        hanji: "青",
        tl: "tshainn",
        syll: 1,
        freq: 5000,
    }]
}

fn install_latin_fixture() {
    let rows = fixture_rows();
    let dict_path = write_temp("dictionary-custom-display.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association-custom-display.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst(&["tshainn1", "tshainn2"]);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

fn install_tps_fixture() {
    let rows = fixture_rows();
    let dict_path = write_temp("dictionary-custom-display-tps.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst_tps(&rows);
    let association_path = write_temp(
        "association-custom-display-tps.bin",
        &empty_association_bin(),
    );
    let syllables_path = build_syllables_fst_tps(&rows);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

fn custom_fetch(roman: &str, hanji: Option<&str>) -> Fetch {
    Fetch {
        custom: vec![CustomEntry {
            roman: roman.to_owned(),
            hanji: hanji.map(str::to_owned),
        }],
        ..Default::default()
    }
}

#[test]
fn poj_custom_entry_displays_tl_roman_in_tl_mode_and_keeps_identity() {
    let _lock = engine_install_lock();
    install_latin_fixture();

    for raw in ["tshainn", "tshainn2"] {
        let cells = fetch_cells(
            &config("tl"),
            raw,
            custom_fetch("chhái\u{207f}", Some("彩")),
        );
        let cell = cell_with_hanji(&cells, "彩");
        assert_eq!(cell.1, "tsháinn", "{raw}: display roman converts POJ -> TL");
        assert_eq!(cell.2, "彩", "{raw}: display_text stays unchanged");
        assert_eq!(cell.3, "tsháinn", "{raw}: canonical_tl stays canonical TL");
    }

    // Capitalized and Caps Lock input preserve typed casing without mutating identity.
    for (raw, expected_roman) in [("Tshainn", "Tsháinn"), ("TSHAINN", "TSHÁINN")] {
        let cells = fetch_cells(
            &config("tl"),
            raw,
            custom_fetch("chhái\u{207f}", Some("彩")),
        );
        let cell = cell_with_hanji(&cells, "彩");
        assert_eq!(cell.1, expected_roman, "{raw}");
        assert_eq!(cell.2, "彩", "{raw}: display_text stays unchanged");
        assert_eq!(cell.3, "tsháinn", "{raw}: canonical_tl stays canonical TL");
    }

    // Roman-only custom entry (hanji = None): roman converts, identity stays canonical TL.
    let cells = fetch_cells(
        &config("tl"),
        "tshainn",
        custom_fetch("chhái\u{207f}", None),
    );
    assert!(
        cells
            .iter()
            .any(|c| c.0.is_none() && c.1 == "tsháinn" && c.2 == "tsháinn" && c.3 == "tsháinn"),
        "expected converted roman-only custom candidate: {cells:?}"
    );
}

#[test]
fn tl_and_tps_custom_entries_display_mode_native_roman() {
    let _lock = engine_install_lock();
    install_latin_fixture();

    // TL-stored entry typed in POJ mode -> displays POJ, keeps canonical TL.
    let cells = fetch_cells(
        &config("poj"),
        "chhainn",
        custom_fetch("tsháinn", Some("彩")),
    );
    let cell = cell_with_hanji(&cells, "彩");
    assert_eq!(cell.1, "chhái\u{207f}");
    assert_eq!(cell.2, "彩");
    assert_eq!(cell.3, "tsháinn");

    // TPS-stored entry typed in TL mode -> displays TL, keeps canonical TL.
    let cells = fetch_cells(&config("tl"), "tshainn", custom_fetch("ㄘㆮˋ", Some("彩")));
    let cell = cell_with_hanji(&cells, "彩");
    assert_eq!(cell.1, "tsháinn");
    assert_eq!(cell.2, "彩");
    assert_eq!(cell.3, "tsháinn");

    // TPS-stored entry typed in POJ mode -> displays POJ, keeps canonical TL.
    let cells = fetch_cells(&config("poj"), "chhainn", custom_fetch("ㄘㆮˋ", Some("彩")));
    let cell = cell_with_hanji(&cells, "彩");
    assert_eq!(cell.1, "chhái\u{207f}");
    assert_eq!(cell.2, "彩");
    assert_eq!(cell.3, "tsháinn");
}

#[test]
fn poj_and_tl_custom_entries_display_tps_roman_in_tps_mode_and_keep_identity() {
    let _lock = engine_install_lock();
    install_tps_fixture();

    let cells = fetch_cells(
        &config("tps"),
        "ㄘㆮ",
        custom_fetch("chhái\u{207f}", Some("彩")),
    );
    let cell = cell_with_hanji(&cells, "彩");
    assert_eq!(cell.1, "ㄘㆮˋ");
    assert_eq!(cell.2, "彩");
    assert_ne!(cell.3, "ㄘㆮˋ", "canonical_tl must not be rewritten to TPS");

    let cells = fetch_cells(&config("tps"), "ㄘㆮ", custom_fetch("tsháinn", Some("彩")));
    let cell = cell_with_hanji(&cells, "彩");
    assert_eq!(cell.1, "ㄘㆮˋ");
    assert_eq!(cell.2, "彩");
    assert_eq!(cell.3, "tsháinn");
}
