//! A Han-Lo dictionary word (`親tsiânn`: the Hanji column spells part of the
//! word in TL) shows its romanization in POJ in POJ mode (`親chiâⁿ`), as the
//! candidate's `roman` does; `display_text`, the identity key, keeps the stored
//! spelling. A custom word's Hanji stays as the user saved it.
//! Hermetic `LexiconHandle` install comes from `tests/common/mod.rs`.

use crate::common::{
    build_dictionary_fst, build_syllables_fst, build_tkdb_v4, config, empty_association_bin,
    fetch_at_pos_response, install_lexicon, selected, Fetch, Row, NOW_MS,
};
use lexicon::{CustomEntry, LearnedEntry};
use protos::engine::{AppConfig, CandidateMessage};
use test_support::{engine_install_lock, write_temp};

const STORED: &str = "親tsiânn";
// trace: `tsiânn` → strip tone `tsiann` (tone 5), normalize→`tsiann`,
// split→("ts","iann"), to_poj → `chi` + `â` + `ⁿ` = `chiâⁿ` — the production
// `dictionary.csv` `poj` column of this row reads `chhin-chiâⁿ`.
const SHOWN_POJ: &str = "親chi\u{e2}\u{207f}";

fn install_fixture() {
    let rows = vec![
        Row {
            toneless_key: "gua",
            hanji: "我",
            tl: "guá",
            syll: 1,
            freq: 9000,
        },
        Row {
            toneless_key: "tshintsiann",
            hanji: STORED,
            tl: "tshin-tsiânn",
            syll: 2,
            freq: 50,
        },
        Row {
            toneless_key: "tshintsiann",
            hanji: "清正",
            tl: "tshìn-tsiànn",
            syll: 2,
            freq: 10,
        },
    ];
    let dict_path = write_temp("dictionary.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association.bin", &empty_association_bin());
    // Every production syllable that is a strict prefix of a fixture syllable
    // (`gu`, `tshi`, `tsi`, `tsia`, `tsian`) is in the inventory too, so the
    // walker could cut there; the assertions name the word it must pick.
    let syllables_path = build_syllables_fst(&[
        "gua2", "gua1", "gu5", "gu1", "tshin1", "tshi1", "tsiann5", "tsiann1", "tsi1", "tsia1",
        "tsian1",
    ]);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);
}

fn whole_buffer(raw: &str, input_mode: &str, fetch: Fetch) -> Vec<CandidateMessage> {
    fetch_at_pos_response(&config(input_mode), raw, fetch)
        .continuous
        .map(|continuous| continuous.candidates)
        .unwrap_or_default()
        .into_iter()
        .filter(|candidate| candidate.consumed_span_end as usize == raw.len())
        .filter(|candidate| candidate.hanji.is_some())
        .collect()
}

fn hanji_and_key(candidates: &[CandidateMessage]) -> Vec<(String, String)> {
    candidates
        .iter()
        .map(|c| (c.hanji.clone().unwrap_or_default(), c.display_text.clone()))
        .collect()
}

#[test]
fn poj_mode_shows_the_han_lo_romanization_in_poj_keyed_by_the_stored_spelling() {
    let _lock = engine_install_lock();
    install_fixture();
    let listed = hanji_and_key(&whole_buffer("chhinchiann", "poj", Fetch::default()));
    assert!(
        listed.contains(&(SHOWN_POJ.to_owned(), STORED.to_owned())),
        "got {listed:?}"
    );
}

#[test]
fn tl_mode_shows_the_stored_spelling() {
    let _lock = engine_install_lock();
    install_fixture();
    let listed = hanji_and_key(&whole_buffer("tshintsiann", "tl", Fetch::default()));
    assert!(
        listed.contains(&(STORED.to_owned(), STORED.to_owned())),
        "got {listed:?}"
    );
}

#[test]
fn poj_sentence_renders_its_han_lo_word_in_poj() {
    let _lock = engine_install_lock();
    install_fixture();
    let listed = hanji_and_key(&whole_buffer("goachhinchiann", "poj", Fetch::default()));
    let sentence = (format!("我{SHOWN_POJ}"), format!("我{STORED}"));
    assert!(listed.contains(&sentence), "got {listed:?}");
}

#[test]
fn a_learned_han_lo_phrase_shows_in_poj_too() {
    // `阮` is no dictionary word here, so only the learned row can list it.
    let _lock = engine_install_lock();
    install_fixture();
    let fetch = Fetch {
        learned: vec![LearnedEntry {
            hanji: format!("阮{STORED}"),
            canonical_tl: "guá tshin-tsiânn".into(),
        }],
        ..Fetch::default()
    };
    let listed = hanji_and_key(&whole_buffer("goachhinchiann", "poj", fetch));
    let phrase = (format!("阮{SHOWN_POJ}"), format!("阮{STORED}"));
    assert!(listed.contains(&phrase), "got {listed:?}");
}

#[test]
fn a_custom_han_lo_word_keeps_its_saved_spelling_in_poj_mode() {
    let _lock = engine_install_lock();
    install_fixture();
    let fetch = Fetch {
        custom: vec![CustomEntry {
            roman: "tshin-tsiânn".into(),
            hanji: Some("親tsiânn仔".into()),
        }],
        ..Fetch::default()
    };
    let listed = hanji_and_key(&whole_buffer("chhinchiann", "poj", fetch));
    assert!(
        listed.contains(&("親tsiânn仔".to_owned(), "親tsiânn仔".to_owned())),
        "got {listed:?}"
    );
}

// A Han-Lo dictionary word's Taigi romanization follows the typed case in
// every block — the span-local row, a partial-prefix extension (`TSHINTSIA`)
// and an abbreviation (`TSHTS`) — after its POJ rewrite in POJ mode; its
// identity keeps the stored spelling.
#[test]
fn a_han_lo_word_follows_the_typed_case_in_every_block() {
    let _lock = engine_install_lock();
    install_fixture();
    let cases = [
        ("TSHINTSIANN", "tl", "親TSIÂNN"),
        ("Tshintsiann", "tl", STORED),
        ("TSHINTSIA", "tl", "親TSIÂNN"),
        ("TSHTS", "tl", "親TSIÂNN"),
        ("CHHINCHIANN", "poj", "親CHI\u{c2}\u{1d3a}"),
    ];
    for (raw, mode, shown) in cases {
        let listed = hanji_and_key(&whole_buffer(raw, mode, Fetch::default()));
        assert!(
            listed.contains(&(shown.to_owned(), STORED.to_owned())),
            "{raw}: got {listed:?}"
        );
    }
}

// A custom word's Hanji stays as the user saved it under any typed case, a
// Taigi run (`親tsiânn仔`) and a non-Taigi word (`iPhone`) alike.
#[test]
fn a_custom_han_lo_word_keeps_its_saved_case() {
    let _lock = engine_install_lock();
    install_fixture();
    for saved in ["親tsiânn仔", "iPhone"] {
        let fetch = || Fetch {
            custom: vec![CustomEntry {
                roman: "tshin-tsiânn".into(),
                hanji: Some(saved.into()),
            }],
            ..Fetch::default()
        };
        for (raw, mode) in [
            ("TSHINTSIANN", "tl"),
            ("Tshintsiann", "tl"),
            ("CHHINCHIANN", "poj"),
            ("Chhinchiann", "poj"),
        ] {
            let listed = hanji_and_key(&whole_buffer(raw, mode, fetch()));
            assert!(
                listed.contains(&(saved.to_owned(), saved.to_owned())),
                "{saved} under {raw}: got {listed:?}"
            );
        }
    }
}

#[test]
fn custom_han_lo_in_word_beats_picked_builtin_when_joiner_matches() {
    let _lock = engine_install_lock();
    install_fixture();

    let whole_buffer_with = |cfg: &AppConfig, raw: &str, custom_hanji: &str| {
        let fetch = Fetch {
            now_ms: NOW_MS,
            frequency: vec![
                selected(STORED, "tshin-tsiânn", 50, 0),
                selected("清正", "tshìn-tsiànn", 1, 0),
            ],
            custom: vec![CustomEntry {
                roman: "tshin-tsiânn".into(),
                hanji: Some(custom_hanji.into()),
            }],
            ..Fetch::default()
        };
        let rows: Vec<CandidateMessage> = fetch_at_pos_response(cfg, raw, fetch)
            .continuous
            .map(|c| c.candidates)
            .unwrap_or_default()
            .into_iter()
            .filter(|c| c.consumed_span_end as usize == raw.len())
            .filter(|c| c.hanji.is_some())
            .collect();
        hanji_and_key(&rows)
    };

    let hyphen_cfg = AppConfig {
        auto_space_enabled: true,
        han_lo_auto_space_enabled: true,
        han_lo_in_word_hyphen_enabled: true,
        ..config("tl")
    };
    let single = whole_buffer_with(&hyphen_cfg, "tshintsiann", "親-tsiânn");
    assert_eq!(
        single,
        vec![
            ("親-tsiânn".to_owned(), "親-tsiânn".to_owned()),
            ("清正".to_owned(), "清正".to_owned()),
        ]
    );
    let sentence = whole_buffer_with(&hyphen_cfg, "guatshintsiann", "親-tsiânn");
    assert_eq!(
        sentence.first(),
        Some(&("我親-tsiânn".to_owned(), "我親-tsiânn".to_owned())),
        "got {sentence:?}"
    );

    let space_cfg = AppConfig {
        auto_space_enabled: true,
        han_lo_auto_space_enabled: true,
        han_lo_in_word_hyphen_enabled: false,
        ..config("tl")
    };
    let space_vs_hyphen = whole_buffer_with(&space_cfg, "tshintsiann", "親-tsiânn");
    assert!(
        space_vs_hyphen.contains(&("親 tsiânn".to_owned(), STORED.to_owned()))
            && space_vs_hyphen.contains(&("親-tsiânn".to_owned(), "親-tsiânn".to_owned())),
        "got {space_vs_hyphen:?}"
    );
    let space_matches = whole_buffer_with(&space_cfg, "tshintsiann", "親 tsiânn");
    assert_eq!(
        space_matches,
        vec![
            ("親 tsiânn".to_owned(), "親 tsiânn".to_owned()),
            ("清正".to_owned(), "清正".to_owned()),
        ]
    );

    let off_cfg = config("tl");
    let off = whole_buffer_with(&off_cfg, "tshintsiann", "親-tsiânn");
    assert!(
        off.contains(&(STORED.to_owned(), STORED.to_owned()))
            && off.contains(&("親-tsiânn".to_owned(), "親-tsiânn".to_owned())),
        "got {off:?}"
    );
}

#[test]
fn poj_spelled_custom_han_lo_twin_stays_first_in_tl_mode() {
    let _lock = engine_install_lock();
    install_fixture();

    for (in_word_hyphen, custom_hanji) in [(true, "親-tsiânn"), (false, "親 tsiânn")] {
        let cfg = AppConfig {
            auto_space_enabled: true,
            han_lo_auto_space_enabled: true,
            han_lo_in_word_hyphen_enabled: in_word_hyphen,
            ..config("tl")
        };
        let mut context = ranking::ContextRanks::new();
        context.insert(
            STORED.to_owned(),
            "tshin-tsiânn".to_owned(),
            ranking::CONTEXT_RANK_USER,
        );
        let states = [
            ("no history", vec![], ranking::ContextRanks::new()),
            (
                "learned weight",
                vec![
                    selected(STORED, "tshin-tsiânn", 50, 0),
                    selected("清正", "tshìn-tsiànn", 1, 0),
                ],
                ranking::ContextRanks::new(),
            ),
            ("context hit", vec![], context),
        ];
        for (label, frequency, context) in states {
            let fetch = Fetch {
                now_ms: NOW_MS,
                frequency,
                custom: vec![CustomEntry {
                    roman: "chhin-chi\u{e2}\u{207f}".into(),
                    hanji: Some(custom_hanji.into()),
                }],
                context,
                ..Fetch::default()
            };
            let rows: Vec<CandidateMessage> = fetch_at_pos_response(&cfg, "tshintsiann", fetch)
                .continuous
                .map(|c| c.candidates)
                .unwrap_or_default()
                .into_iter()
                .filter(|c| c.consumed_span_end as usize == "tshintsiann".len())
                .filter(|c| c.hanji.is_some())
                .collect();
            assert_eq!(
                hanji_and_key(&rows),
                vec![
                    (custom_hanji.to_owned(), custom_hanji.to_owned()),
                    ("清正".to_owned(), "清正".to_owned()),
                ],
                "hyphen={in_word_hyphen} state={label}"
            );
        }
    }
}

#[test]
fn cross_script_custom_han_lo_twin_replaces_builtin_in_poj_and_caps_tl() {
    let _lock = engine_install_lock();
    install_fixture();

    let cases = [
        (
            "all-caps TL",
            "tl",
            "TSHINTSIANN",
            "chhin-chi\u{e2}\u{207f}",
        ),
        ("POJ mode", "poj", "chhinchiann", "tshin-tsi\u{e2}nn"),
    ];
    for (case_label, mode, raw, custom_roman) in cases {
        let cfg = AppConfig {
            auto_space_enabled: true,
            han_lo_auto_space_enabled: true,
            han_lo_in_word_hyphen_enabled: true,
            ..config(mode)
        };
        let states = [
            ("no history", vec![]),
            (
                "builtin picked",
                vec![
                    selected(STORED, "tshin-tsiânn", 50, 0),
                    selected("清正", "tshìn-tsiànn", 1, 0),
                ],
            ),
        ];
        for (state_label, frequency) in states {
            let fetch = Fetch {
                now_ms: NOW_MS,
                frequency,
                custom: vec![CustomEntry {
                    roman: custom_roman.into(),
                    hanji: Some("親-tsiânn".into()),
                }],
                ..Fetch::default()
            };
            let rows: Vec<CandidateMessage> = fetch_at_pos_response(&cfg, raw, fetch)
                .continuous
                .map(|c| c.candidates)
                .unwrap_or_default()
                .into_iter()
                .filter(|c| c.consumed_span_end as usize == raw.len())
                .filter(|c| c.hanji.is_some())
                .collect();
            assert_eq!(
                hanji_and_key(&rows),
                vec![
                    ("親-tsiânn".to_owned(), "親-tsiânn".to_owned()),
                    ("清正".to_owned(), "清正".to_owned()),
                ],
                "{case_label} / {state_label}"
            );
        }
    }
}

#[test]
fn walker_sentence_spaces_digit_word_boundaries_without_changing_identity() {
    let _lock = engine_install_lock();
    let rows = vec![
        Row {
            toneless_key: "phah",
            hanji: "打",
            tl: "phah",
            syll: 1,
            freq: 9000,
        },
        Row {
            toneless_key: "ititkhong",
            hanji: "110",
            tl: "it-it-khòng",
            syll: 3,
            freq: 9000,
        },
        Row {
            toneless_key: "tianue",
            hanji: "電話",
            tl: "tiān-uē",
            syll: 2,
            freq: 9000,
        },
        Row {
            toneless_key: "tsitpahkhoo",
            hanji: "100箍",
            tl: "tsi̍t-pah-khoo",
            syll: 3,
            freq: 9000,
        },
    ];
    let dict_path = write_temp("dictionary.bin", &build_tkdb_v4(&rows));
    let fst_path = build_dictionary_fst(&rows);
    let association_path = write_temp("association.bin", &empty_association_bin());
    let syllables_path = build_syllables_fst(&[
        "phah4", "pha4", "it4", "i4", "khong3", "khong1", "kho3", "tian7", "tia1", "ue7", "u1",
        "tsit8", "tsi1", "pah4", "pa1", "khoo1",
    ]);
    install_lexicon(&fst_path, &dict_path, &association_path, &syllables_path);

    let on_on = AppConfig {
        auto_space_enabled: true,
        han_lo_auto_space_enabled: true,
        ..config("tl")
    };
    let on_off = AppConfig {
        auto_space_enabled: true,
        han_lo_auto_space_enabled: false,
        ..config("tl")
    };
    let off = config("tl");
    let tps = AppConfig {
        auto_space_enabled: true,
        han_lo_auto_space_enabled: true,
        ..config("tps")
    };

    let first_pair = |cfg: &AppConfig, raw: &str, fetch: Fetch| {
        fetch_at_pos_response(cfg, raw, fetch)
            .continuous
            .map(|c| c.candidates)
            .unwrap_or_default()
            .into_iter()
            .find(|c| c.consumed_span_end as usize == raw.len() && c.hanji.is_some())
            .map(|c| (c.hanji.unwrap_or_default(), c.display_text))
    };

    // Hanji <-> Digit walker sentence: spaces when Han-Lo ON; display_text stays canonical.
    assert_eq!(
        first_pair(&on_on, "phahititkhongtianue", Fetch::default()),
        Some(("打 110 電話".to_owned(), "打110電話".to_owned()))
    );
    assert_eq!(
        first_pair(&on_off, "phahititkhongtianue", Fetch::default()),
        Some(("打110電話".to_owned(), "打110電話".to_owned()))
    );
    assert_eq!(
        first_pair(&off, "phahititkhongtianue", Fetch::default()),
        Some(("打110電話".to_owned(), "打110電話".to_owned()))
    );
    assert_eq!(
        first_pair(&tps, "phahititkhongtianue", Fetch::default()),
        Some(("打110電話".to_owned(), "打110電話".to_owned()))
    );

    // Single-entry 100箍 remains untouched even with Han-Lo ON.
    assert_eq!(
        first_pair(&on_on, "tsitpahkhoo", Fetch::default()),
        Some(("100箍".to_owned(), "100箍".to_owned()))
    );

    // Non-TPS Roman <-> Digit walker sentence via custom roman-only entries.
    let roman_custom = Fetch {
        custom: vec![
            CustomEntry {
                roman: "phah".into(),
                hanji: None,
            },
            CustomEntry {
                roman: "tiān-uē".into(),
                hanji: None,
            },
        ],
        ..Fetch::default()
    };
    let res = fetch_at_pos_response(&off, "phahititkhongtianue", roman_custom.clone())
        .continuous
        .map(|c| c.candidates)
        .unwrap_or_default()
        .into_iter()
        .find(|c| {
            c.consumed_span_end as usize == "phahititkhongtianue".len()
                && c.hanji
                    .as_deref()
                    .is_some_and(|h| h.contains("110") && h.contains("phah"))
        });
    assert_eq!(
        res.map(|c| (c.hanji.unwrap_or_default(), c.display_text)),
        Some(("phah 110 tiān-uē".to_owned(), "phah110tiān-uē".to_owned()))
    );

    // Layout-level TPS exemption holds even when the buffer is ASCII romanization.
    let tps_roman_pair = fetch_at_pos_response(&tps, "phahititkhongtianue", roman_custom.clone())
        .continuous
        .map(|c| c.candidates)
        .unwrap_or_default()
        .into_iter()
        .find(|c| {
            c.consumed_span_end as usize == "phahititkhongtianue".len()
                && c.hanji
                    .as_deref()
                    .is_some_and(|h| h.contains("110") && h.contains("phah"))
        })
        .map(|c| (c.hanji.unwrap_or_default(), c.display_text));
    assert_eq!(
        tps_roman_pair,
        Some(("phah110tiān-uē".to_owned(), "phah110tiān-uē".to_owned()))
    );

    // Typed hyphens before a digit word stay in lockstep between the walker
    // sentence candidate and picked segments (nailed commit).
    let picked_commit = |cfg: &AppConfig, raw: &str, fetch: Fetch, first_is_hanji: bool| {
        use composing::api::Engine;
        use composing::requests;
        use composing::CommitScript;

        let (mut engine, first_resp) = crate::common::fetched_engine(cfg, raw, fetch.clone());
        let pick_from = |engine: &mut Engine,
                         resp: protos::engine::ComposingResponse,
                         match_text: &str,
                         script: CommitScript| {
            let cands = resp.continuous.expect("continuous").candidates;
            let c = cands
                .iter()
                .find(|c| {
                    if script == CommitScript::Hanji {
                        c.hanji.as_deref() == Some(match_text)
                    } else {
                        c.roman == match_text && c.consumed_span_end < raw.len() as u32
                    }
                })
                .cloned()
                .unwrap_or_else(|| panic!("missing {match_text:?} in {raw:?}; got {cands:?}"));
            requests::apply(crate::common::pick_of(&c, script), engine, cfg)
        };

        let _ = pick_from(
            &mut engine,
            first_resp,
            if first_is_hanji { "打" } else { "phah" },
            if first_is_hanji {
                CommitScript::Hanji
            } else {
                CommitScript::Roman
            },
        );
        let second_resp = requests::apply(fetch.intent(), &mut engine, cfg);
        let resp = pick_from(&mut engine, second_resp, "110", CommitScript::Hanji);
        crate::common::commit_text(&resp)
    };

    for (cfg, raw, custom, first_is_hanji, expected) in [
        (&on_on, "phah-ititkhong", Fetch::default(), true, "打-110"),
        (&on_off, "phah-ititkhong", Fetch::default(), true, "打110"),
        (&off, "phah-ititkhong", Fetch::default(), true, "打110"),
        (&on_on, "phah--ititkhong", Fetch::default(), true, "打--110"),
        (
            &off,
            "phah-ititkhong",
            roman_custom.clone(),
            false,
            "phah-110",
        ),
        (
            &tps,
            "phah-ititkhong",
            roman_custom.clone(),
            false,
            "phah110",
        ),
    ] {
        let walker = fetch_at_pos_response(cfg, raw, custom.clone())
            .continuous
            .map(|c| c.candidates)
            .unwrap_or_default()
            .into_iter()
            .find(|c| {
                c.consumed_span_end as usize == raw.len()
                    && c.hanji.as_deref().is_some_and(|h| {
                        h.contains("110") && (h.contains('打') || h.contains("phah"))
                    })
            })
            .and_then(|c| c.hanji);
        assert_eq!(walker.as_deref(), Some(expected), "walker {raw} {cfg:?}");
        assert_eq!(
            picked_commit(cfg, raw, custom.clone(), first_is_hanji).as_deref(),
            Some(expected),
            "picked {raw} {cfg:?}"
        );
    }
}
