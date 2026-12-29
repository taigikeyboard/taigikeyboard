//! Custom-dictionary candidate `roman` display conversion across input modes.
//!
//! A custom entry saved in POJ, TL, or TPS renders its displayed `roman` in
//! the active input mode (`phonetics::api::custom_display_roman`; TL under TPS,
//! as a dictionary row's, whose cell shows `tps_text`), while its
//! identity and commit fields (`canonical_tl`, `display_text`) stay unchanged.

use crate::common::{
    build_dictionary_fst, build_dictionary_fst_tps, build_syllables_fst, build_syllables_fst_tps,
    build_tkdb_v4, cell_with_hanji, config, empty_association_bin, fetch_cells, install_lexicon,
    Fetch, Row,
};
use lexicon::CustomEntry;
use test_support::{engine_install_lock, write_fst_set, write_temp};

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

// Under TPS a dictionary row's `roman` is TL and the cell shows `tps_text`; a
// custom row is the same, whichever Latin spelling was saved.
#[test]
fn latin_custom_entries_carry_tl_roman_in_tps_mode() {
    let _lock = engine_install_lock();
    install_tps_fixture();

    for saved in ["chhái\u{207f}", "tsháinn"] {
        let cells = fetch_cells(&config("tps"), "ㄘㆮ", custom_fetch(saved, Some("彩")));
        let cell = cell_with_hanji(&cells, "彩");
        assert_eq!(cell.1, "tsháinn", "{saved}");
        assert_eq!(cell.2, "彩");
        assert_eq!(cell.3, "tsháinn", "{saved}");
    }
}

fn install_sentence_fixture(tps: bool) {
    let row = |toneless_key, hanji, tl| Row {
        toneless_key,
        hanji,
        tl,
        syll: 1,
        freq: 9000,
    };
    let rows = vec![
        row("gua", "我", "guá"),
        row("tek", "德", "tek"),
        row("tshainn", "青", "tshainn"),
        row("hui", "卉", "hùi"),
    ];
    let dict_path = write_temp("dictionary-custom-sentence.bin", &build_tkdb_v4(&rows));
    let association_path = write_temp("association-custom-sentence.bin", &empty_association_bin());
    let (fst_path, syllables_path) = if tps {
        (
            build_dictionary_fst_tps(&rows),
            build_syllables_fst_tps(&rows),
        )
    } else {
        (
            build_dictionary_fst(&rows),
            write_fst_set(
                "syllables-custom-sentence.fst",
                // Raw keys: the helpers fold `tek` to POJ's reading `tik`.
                ["gua", "gua2", "tek", "tek4", "oo", "oo7", "ann", "ann7"]
                    .iter()
                    .map(|syllable| format!("tl:{syllable}").into_bytes())
                    .collect(),
            ),
        )
    };
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

fn sentence_fetch(roman: &str, hanji: &str) -> Fetch {
    let mut fetch = custom_fetch(roman, Some(hanji));
    fetch.edge_custom = fetch.custom.clone();
    fetch
}

// One POJ letter can be two TL letters (`ō͘` → `ōo`), so the case has to come
// from what was typed, not from the saved letters.
#[test]
fn caps_lock_raises_every_letter_of_a_converted_one_letter_syllable() {
    let _lock = engine_install_lock();
    install_sentence_fixture(false);
    for (raw, saved, hanji, expected) in [
        ("OO", "ō\u{0358}", "芋", "ŌO"),
        ("Oo", "ō\u{0358}", "芋", "Ōo"),
        ("ANN", "ā\u{207f}", "餡", "ĀNN"),
    ] {
        let cells = fetch_cells(&config("tl"), raw, custom_fetch(saved, Some(hanji)));
        assert_eq!(cell_with_hanji(&cells, hanji).1, expected, "{raw}");
    }
}

// A POJ custom word in the sentence must not make its TL neighbours read as
// POJ: the dictionary's `tek` is not POJ `tek` (TL `tik`).
#[test]
fn a_poj_custom_word_leaves_the_rest_of_the_sentence_in_tl() {
    let _lock = engine_install_lock();
    install_sentence_fixture(false);
    for (raw, hanji, expected) in [("tekoo", "德芋", "tek ōo"), ("GUAOO", "我芋", "GUÁ ŌO")]
    {
        let cells = fetch_cells(&config("tl"), raw, sentence_fetch("ō\u{0358}", "芋"));
        assert_eq!(cell_with_hanji(&cells, hanji).1, expected, "{raw}");
    }
}

#[test]
fn a_tps_sentence_with_a_poj_custom_word_has_a_tl_identity() {
    let _lock = engine_install_lock();
    install_sentence_fixture(true);
    let cells = fetch_cells(
        &config("tps"),
        "ㆣㄨㄚㄘㆮ",
        sentence_fetch("chhái\u{207f}", "彩"),
    );
    assert_eq!(cell_with_hanji(&cells, "我彩").3, "guá tsháinn");
    // A dictionary word on the path keeps the TL its own row counts under.
    let cells = fetch_cells(&config("tps"), "ㆣㄨㄚㄏㄨㄧ", Fetch::default());
    assert_eq!(cell_with_hanji(&cells, "我卉").3, "guá hùi");
}

// The dictionary marks a few words its own way (`hùi`); the same word saved
// from it stays one row with that spelling.
#[test]
fn a_custom_word_already_in_tl_keeps_its_spelling() {
    let _lock = engine_install_lock();
    install_latin_fixture();
    let cells = fetch_cells(&config("tl"), "hui", custom_fetch("hùi", Some("卉")));
    assert_eq!(cell_with_hanji(&cells, "卉").1, "hùi");
}
