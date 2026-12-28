//! E1 fixed regression inputs over the production lexicon with a fresh
//! install's sources: slot 0 is the word the user means
//! (`docs/architecture/unified-word-frequency-roadmap.md` §5). `kau3siu7` is
//! the E1 bug (到受 composed over 教授 before P3), `kausiu` its toneless twin
//! (狗岫 picked for the edge before P5a); the rest pin what the walker already
//! got right.

use lexicon::LearnedEntry;
use protos::engine::AppConfig;

use crate::common::{
    config, config_with_sources, default_source_toggles, fetch_cells, production_lexicon_ready,
    Fetch,
};

/// `input_mode` with a fresh install's sources.
fn fresh_install_config(input_mode: &str) -> AppConfig {
    config_with_sources(input_mode, default_source_toggles())
}

/// A fetch with no literal roman row.
fn fresh_install_fetch() -> Fetch {
    Fetch {
        literal_roman_candidate_disabled: true,
        ..Default::default()
    }
}

#[test]
fn fixed_inputs_put_the_intended_word_at_slot_0() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    // trace (candidate_dump, default sources, E1 P3 walker_cost):
    // kau3siu7 教授 9,938 → 7.978 < 到 5,636 + 受 6,856 → 10.028;
    // kausiu (P5a edge pick by walker_cost, N + αV = 5,302,173): 教授 (count
    // 246) 9,938 < 狗岫 (count 1) 13,086 < 狗巢 / 交收 (unseen) 13,181 —
    // 狗岫 led on the old frequency (25 = 50 ÷ 2 syllables vs 教授 10);
    // hoogua: the walker's 予我 shows the dictionary's `hōo--guá` (§22);
    // ginalangtsiahpngbesai: 食飯 `tsia̍h-pn̄g` (count 581) is only in switched-off
    // dictionaries, which a sentence reads too (`lexicon` `SENTENCE_SOURCES`);
    // tangsia: so is 當時仔, and nothing switched on reads the whole input.
    let cases = [
        ("kau3siu7", "教授", "kàu-siū"),
        ("kausiu", "教授", "kàu-siū"),
        ("tai5gi2", "台語", "tâi-gí"),
        ("hoogua", "予我", "hōo--guá"),
        ("taiuan", "台灣", "tâi-uân"),
        ("tangsia", "當時仔", "tang-sî-á"),
        (
            "ginalangtsiahpngbesai",
            "囡仔人食飯袂使",
            "gín-á-lâng tsia̍h-pn̄g bē-sái",
        ),
    ];
    for (raw, hanji, roman) in cases {
        let cells = fetch_cells(&fresh_install_config("tl"), raw, fresh_install_fetch());
        let (slot0_hanji, slot0_roman, _, _) = cells.first().expect("slot 0");
        assert_eq!(
            (slot0_hanji.as_deref(), slot0_roman.as_str()),
            (Some(hanji), roman),
            "{raw}"
        );
    }
}

// Kautian #5655 「錢就予伊撏去矣。」: 去矣 is 去 + 矣, both switched on. 去啊
// `khì--ah` is a word of Taihoa alone, which a fresh install has off.
#[test]
fn a_word_with_a_typed_khinsiann_never_comes_from_a_switched_off_dictionary() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    for (mode, raw, hanji, roman) in [
        ("tl", "khi--ah", "去矣", "khì--ah"),
        ("poj", "khi--ah", "去矣", "khì--ah"),
        ("tl", "guabehkhi--ah", "我欲去矣", "guá beh khì--ah"),
        ("tps", "ㄎㄧ˪--ㄚㆷ", "去矣", "khì ah"),
        // 食飯 `tsia̍h-pn̄g`, switched off too, does not meet the `--`.
        (
            "tl",
            "ginalangtsiahpngbesai--ah",
            "囡仔人食飯袂使矣",
            "gín-á-lâng tsia̍h-pn̄g bē-sái--ah",
        ),
    ] {
        let cells = fetch_cells(&fresh_install_config(mode), raw, fresh_install_fetch());
        let (slot0_hanji, slot0_roman, _, _) = cells.first().expect("slot 0");
        assert_eq!(
            (slot0_hanji.as_deref(), slot0_roman.as_str()),
            (Some(hanji), roman),
            "{mode} {raw}"
        );
    }
}

// A sentence reads the switched-off Taijit / Taihoa / iTaigi words (§57);
// with every dictionary off it reads none.
#[test]
fn every_dictionary_off_keeps_the_sentence_empty_of_dictionary_words() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let config = crate::common::config_with_sources("tl", Default::default());
    let cells = fetch_cells(&config, "ginalangtsiahpngbesai", fresh_install_fetch());
    assert!(cells.iter().all(|(hanji, ..)| hanji.is_none()), "{cells:?}");
}

// One syllable is a list to choose from: 遮 `ann` is only in a switched-off
// dictionary, so it stays out even though nothing switched on spells `ann1`.
#[test]
fn one_syllable_never_lists_a_switched_off_word() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let config = fresh_install_config("tl");
    let cells = fetch_cells(&config, "ann1", fresh_install_fetch());
    assert!(cells.iter().all(|(hanji, ..)| hanji.is_none()), "{cells:?}");
}

// A learned phrase nobody picked competes on its own price (§50): it must not
// let a rarer homophone of the same key win on the next word's pair counts.
#[test]
fn a_learned_phrase_leaves_its_homophones_their_own_price() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let config = fresh_install_config("tl");
    let raw = "bunhuatsintsiann";
    let plain = fetch_cells(&config, raw, fresh_install_fetch());
    assert_eq!(plain[0].0.as_deref(), Some("文化真正"), "{plain:?}");
    let learned = Fetch {
        edge_learned: vec![LearnedEntry {
            hanji: "問話".to_owned(),
            canonical_tl: "būn-huā".to_owned(),
        }],
        ..fresh_install_fetch()
    };
    let with_learned = fetch_cells(&config, raw, learned);
    assert_eq!(
        with_learned[0].0.as_deref(),
        Some("文化真正"),
        "{with_learned:?}"
    );
}

#[test]
fn walker_bigram_keeps_the_reported_words_whole() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    // v3.9.0 fix list row 2 (`bigram-lm-roadmap.md` D6): the unigram walk
    // split both into two frequent single syllables.
    // ue5 is one syllable with its tone, which is never cut in two (D9; by the
    // counts alone 有 + 的 8.71 < 鞋 8.81), and so is giau7, else 夯有. A typed
    // boundary or no tone leaves the two words possible.
    // khikhi, trace (walker_cost, word_bigrams minus taigi_typing, D 0.75):
    // (去 5.254 + 去 after 去 6.086) / 3^0.2 = 9.103 > 起去 10.733 / 6^0.2 = 7.501.
    // POJ `oe5` (ôe, one syllable, no split edge) is the negative control.
    let cases = [
        ("tl", "ue5", "鞋"),
        ("tl", "giau7", "尿"),
        ("tl", "u7e5", "有的"),
        ("tl", "u-e5", "有的"),
        ("tl", "mau", "嘛有"),
        ("tl", "-mau", "-嘛有"),
        ("tl", "khikhi", "起去"),
        ("poj", "khikhi", "起去"),
        ("poj", "oe5", "鞋"),
    ];
    for (mode, raw, hanji) in cases {
        let cells = fetch_cells(&fresh_install_config(mode), raw, fresh_install_fetch());
        assert_eq!(
            cells.first().and_then(|(h, ..)| h.as_deref()),
            Some(hanji),
            "{mode} {raw}: {cells:?}"
        );
    }
}

#[test]
fn list_orders_the_words_after_slot_0_by_corpus_count() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    // E1 P5b — the list shares slot 0's corpus scale. trace (word_unigrams,
    // default sources): taiuanlang's partial spans 台灣/tâi-uân 7,884 > 台/tâi
    // 3,256 > 大/tāi 1,751; on the old frequency 台 (31,281) led 台灣 (1,379).
    let cells = fetch_cells(
        &fresh_install_config("tl"),
        "taiuanlang",
        fresh_install_fetch(),
    );
    let position = |hanji: &str| {
        cells
            .iter()
            .position(|(cell_hanji, ..)| cell_hanji.as_deref() == Some(hanji))
            .unwrap_or_else(|| panic!("{hanji} missing from {cells:?}"))
    };
    assert!(position("台灣") < position("台"));
    assert!(position("台") < position("大"));
}

#[test]
fn tps_typed_marks_and_spaces_pin_the_reading() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    // §17 case 4 (2026-10-10 TPS real-text sim). trace (candidate_dump,
    // every source, before the fix): `ㄉㄞ˫ㄨㄢ` → 台灣 tâi-uân (typed 7
    // lost); `ㄌㄧˋㄫㆤ˫` → 靈會 lîng ē (span `ㄌㄧˋㄫ` read §35 `ㄫ`→`ㄥ`
    // through the mark); `ㄍㄚ`␣`ㄍㄚ` → 角仔 kak-á (`ㄍ` after the space
    // read as the coda `ㆻ`). The typed reading is at slot 0 now, and no
    // reading contradicting a typed close is listed at all.
    let slot0 = [
        ("ㄉㄞ˫ㄨㄢ", "tāi-uân"),
        ("ㄌㄧˋㄫㆤ˫", "lí ngē"),
        ("ㄏㄛˋㄇㄚˋ", "hó má"),
    ];
    for (raw, roman) in slot0 {
        let cells = fetch_cells(&fresh_install_config("tps"), raw, fresh_install_fetch());
        assert_eq!(
            cells.first().map(|(_, roman, ..)| roman.as_str()),
            Some(roman),
            "{raw}: {cells:?}"
        );
    }
    let absent = [
        ("ㄉㄞ˫ㄨㄢ", "台灣"),
        ("ㄏㄛˋㄇㄚ", "號碼"),
        ("ㄍㄚˋㄍㄚ", "角仔"),
        ("ㄍㄚ ㄍㄚ", "角仔"),
        ("ㄌㄧˋㄫㆤ˫", "靈會"),
        ("ㄌㄧˋㄫ", "靈"),
        ("ㄌㄧ ㄫㆤ", "靈的"),
        ("ㄌㄧ ㄫ", "靈"),
    ];
    for (raw, hanji) in absent {
        let cells = fetch_cells(&fresh_install_config("tps"), raw, fresh_install_fetch());
        assert!(
            !cells.iter().any(|(h, ..)| h.as_deref() == Some(hanji)),
            "{raw} lists {hanji}: {cells:?}"
        );
    }
    // Controls: no mark and no space keep every reading (§17 case 2);
    // hyphen-only `-` separates syllables without pinning tone (`ㄇ-ㄒㄧ`,
    // `ㄉㄞ-ㆣㄧˋ`); space pins tone 1 / 4 (`ㄍㄠ ㄉㄞ˪`, `ㄍㆲ ㄍㄛ˪`,
    // `ㄍㄠ ㄏㄨㆤ˫`, `ㄅㄨㄣ ㄐㆪˊ`).
    for (raw, hanji) in [
        ("ㄉㄞㄨㄢ", "台灣"),
        ("ㄌㄧㄫㆤ", "冷的"),
        ("ㄍㄠ ㄉㄞ˪", "交代"),
        ("ㄇ-ㄒㄧ", "毋是"),
        ("ㄍㆲ ㄍㄛ˪", "公告"),
        ("ㄍㄠ ㄏㄨㆤ˫", "交會"),
        ("ㄅㄨㄣ ㄐㆪˊ", "分錢"),
        ("ㄉㄞ-ㆣㄧˋ", "台語"),
        // No space, no tone pin on the leading syllable.
        ("ㄍㄠㄏㄨㆤ˫", "教會"),
        ("ㄐㄧㆵㆤ˫", "一下"),
    ] {
        let cells = fetch_cells(&fresh_install_config("tps"), raw, fresh_install_fetch());
        assert_eq!(
            cells.first().and_then(|(h, ..)| h.as_deref()),
            Some(hanji),
            "{raw}: {cells:?}"
        );
    }
}

#[test]
fn hanji_first_merges_same_commit_hanji_candidates() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    let count_hanji = |is_hanji_first: bool, output_both_scripts: bool, raw: &str, target: &str| {
        let mut cfg = fresh_install_config("tl");
        cfg.is_hanji_first = is_hanji_first;
        cfg.output_both_scripts = output_both_scripts;
        let cells = fetch_cells(&cfg, raw, fresh_install_fetch());
        let matches: Vec<_> = cells
            .iter()
            .filter(|(h, ..)| h.as_deref() == Some(target))
            .collect();
        (matches.len(), cells)
    };

    // Output Script = Hanji, Brackets = off: multiple plain `轉去` readings
    // merge into 1 cell.
    let (merged_count, merged_cells) = count_hanji(true, false, "tngkhi", "轉去");
    assert_eq!(merged_count, 1, "tngkhi Hanji-first: {merged_cells:?}");

    // Annotate in Brackets = on: distinct readings stay separate.
    let (bracket_count, bracket_cells) = count_hanji(true, true, "tngkhi", "轉去");
    assert!(
        bracket_count > 1,
        "tngkhi brackets on should preserve readings: {bracket_cells:?}"
    );

    // Output Script = Romanization: distinct readings stay separate.
    let (roman_count, roman_cells) = count_hanji(false, false, "tngkhi", "轉去");
    assert!(
        roman_count > 1,
        "tngkhi roman-first should preserve readings: {roman_cells:?}"
    );

    // `ekilit` still surfaces `會記得`.
    let (ekilit_count, ekilit_cells) = count_hanji(true, false, "ekilit", "會記得");
    assert_eq!(ekilit_count, 1, "ekilit Hanji-first: {ekilit_cells:?}");
}

#[test]
fn tshutkhi_typed_separators_filter_readings_independently_of_hanji_markers() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    // Enable every source so both 出去/tshut-khì (Kautian/Taihoa) and
    // 出去/tshut--khì (Taijit) participate. A typed separator selects its own
    // reading; the Hanji marker setting controls rendering and subsequent
    // same-commit merging only.
    // Filter by exact rendered reading so prefix completions such as
    // tshut-khìr cannot add a spurious duplicate. A walker composition of
    // 出 + 去 may supply a cell with the same visible reading as a dict word.
    for khinsiann_in_hanji in [false, true] {
        for (is_hanji_first, output_both_scripts) in [(true, false), (true, true), (false, false)] {
            let cfg = AppConfig {
                is_hanji_first,
                output_both_scripts,
                khinsiann_in_hanji,
                ..config("tl")
            };
            for raw in ["tshutkhi", "tshut-khi", "tshut--khi"] {
                let cells = fetch_cells(&cfg, raw, fresh_install_fetch());
                let mut actual: Vec<_> = cells
                    .iter()
                    .filter(|(_, roman, _, _)| matches!(roman.as_str(), "tshut-khì" | "tshut--khì"))
                    .filter(|(hanji, ..)| matches!(hanji.as_deref(), Some("出去" | "出--去")))
                    .map(|(hanji, roman, identity, _)| {
                        assert_eq!(identity, "出去", "learning identity: {raw}, {cfg:?}");
                        (hanji.as_deref().expect("出去 Hanji"), roman.as_str())
                    })
                    .collect();
                let mut expected = Vec::new();
                if raw != "tshut--khi" {
                    expected.push(("出去", "tshut-khì"));
                }
                let merges_plain_hanji =
                    is_hanji_first && !output_both_scripts && !khinsiann_in_hanji;
                if raw == "tshut--khi" || (raw == "tshutkhi" && !merges_plain_hanji) {
                    expected.push((
                        if khinsiann_in_hanji {
                            "出--去"
                        } else {
                            "出去"
                        },
                        "tshut--khì",
                    ));
                }
                actual.sort_unstable();
                expected.sort_unstable();
                assert_eq!(actual, expected, "{raw}, {cfg:?}: {cells:?}");
            }
        }
    }
}

#[test]
fn prepended_khinsiann_hyphenates_across_dictionary_spaces() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    for khinsiann_in_hanji in [false, true] {
        let cfg = AppConfig {
            is_hanji_first: true,
            khinsiann_in_hanji,
            ..fresh_install_config("tl")
        };
        for (raw, plain_hanji, khinsiann_hanji, expected_roman) in [
            ("kong--kui2-kang", "講幾工", "講--幾-工", "kóng--kuí-kang"),
            (
                "kong--tsit4khuan2",
                "講這款",
                "講--這-款",
                "kóng--tsit-khuán",
            ),
            (
                "kong--kui2-kang-ah",
                "講幾工矣",
                "講--幾-工-矣",
                "kóng--kuí-kang-ah",
            ),
            (
                "kong--tsit4khuan2-ah",
                "講這款矣",
                "講--這-款-矣",
                "kóng--tsit-khuán-ah",
            ),
            ("--kui2-kang", "--幾工", "--幾-工", "--kuí-kang"),
            ("--kui2kang", "--幾工", "--幾-工", "--kuí-kang"),
        ] {
            let expected_hanji = Some(if khinsiann_in_hanji {
                khinsiann_hanji
            } else {
                plain_hanji
            });
            let cells = fetch_cells(&cfg, raw, fresh_install_fetch());
            let (slot0_hanji, slot0_roman, _, _) = cells.first().expect("slot 0");
            assert_eq!(
                (slot0_hanji.as_deref(), slot0_roman.as_str()),
                (expected_hanji, expected_roman),
                "khinsiann_in_hanji={khinsiann_in_hanji} {raw}: {cells:?}"
            );
        }
    }
}

#[test]
fn prepended_khinsiann_hyphenates_unaligned_contractions() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    for khinsiann_in_hanji in [false, true] {
        let cfg = AppConfig {
            is_hanji_first: true,
            khinsiann_in_hanji,
            ..fresh_install_config("tl")
        };
        for (raw, plain_hanji, khinsiann_hanji, expected_roman) in [
            ("--phangkinn", "--拍毋見", "--拍-毋-見", "--phàng-kìnn"),
            ("--tsaugina", "--查某囡仔", "--查-某-囡-仔", "--tsa̋u-gín-á"),
        ] {
            let expected_hanji = Some(if khinsiann_in_hanji {
                khinsiann_hanji
            } else {
                plain_hanji
            });
            let cells = fetch_cells(&cfg, raw, fresh_install_fetch());
            let (slot0_hanji, slot0_roman, _, _) = cells.first().expect("slot 0");
            assert_eq!(
                (slot0_hanji.as_deref(), slot0_roman.as_str()),
                (expected_hanji, expected_roman),
                "khinsiann_in_hanji={khinsiann_in_hanji} {raw}: {cells:?}"
            );
        }

        let lueh_cells = fetch_cells(&cfg, "--lueh", fresh_install_fetch());
        let expected_lueh = if khinsiann_in_hanji {
            "--落-去"
        } else {
            "--落去"
        };
        assert!(
            lueh_cells
                .iter()
                .any(|(hanji, roman, _, _)| hanji.as_deref() == Some(expected_lueh)
                    && roman == "--lueh"),
            "missing ({expected_lueh:?}, \"--lueh\") for khinsiann_in_hanji={khinsiann_in_hanji}: {lueh_cells:?}"
        );
    }
}
