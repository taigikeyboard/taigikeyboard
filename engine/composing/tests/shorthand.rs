//! Production-lexicon integration tests for Sok-phah (速拍, `input_mode = "sh"`).

use composing::api::{Engine, Intent};
use lexicon::{CustomEntry, EngineHandle as LexiconHandle, LearnedEntry};
use phonetics::InputMode;
use protos::engine::AppConfig;

use crate::common::{
    commit_text, config, default_source_toggles, fetch_cells, production_lexicon_ready, Cell, Fetch,
};

fn sh_config(prefer_poj_output: bool) -> AppConfig {
    AppConfig {
        dictionary_sources: Some(default_source_toggles()),
        prefer_poj_output,
        ..config("sh")
    }
}

fn fetch_sh(raw: &str, prefer_poj_output: bool) -> Vec<Cell> {
    fetch_cells(&sh_config(prefer_poj_output), raw, Fetch::default())
}

fn has_hanji(cells: &[Cell], hanji: &str) -> bool {
    cells.iter().any(|c| c.0.as_deref() == Some(hanji))
}

#[test]
fn syllable_inventory_contains_sh_key() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let present = LexiconHandle::with_state(|state| {
        Ok(state
            .syllable_inventory
            .as_ref()
            .is_some_and(|inv| inv.contains_in(InputMode::Sh, "tj5")))
    })
    .unwrap();
    assert!(present, "syllables.fst must contain sh:tj5");
}

#[test]
fn continuous_sokphah_core_nasals_dialectals_and_boundaries() {
    if !production_lexicon_ready() {
        return;
    }
    for (raw, expected) in [
        ("tjgi", "台語"),
        ("tj5gi2", "台語"),
        ("cqh", "食"),
        ("wm", "毋"),
        ("wx", "黃"),
        ("wvx", "用"),
        ("wic", "用"),
        ("wig", "妖"),
        ("wuj", "歪"),
        ("spniw", "新娘"),
        ("sp1niw5", "新娘"),
        ("niw2", "兩"),
    ] {
        let cells = fetch_sh(raw, false);
        assert!(
            has_hanji(&cells, expected),
            "{raw}: expected {expected}; got {cells:?}"
        );
    }

    // D1 Option A: `-nnh` primary `lh` plus short alias `l`.
    for raw in ["hol", "hol4", "holh", "holh4"] {
        let cells = fetch_sh(raw, false);
        assert!(
            has_hanji(&cells, "乎"),
            "{raw}: expected 乎 (honnh); got {cells:?}"
        );
    }
    let hol5_cells = fetch_sh("hol5", false);
    assert!(
        !has_hanji(&hol5_cells, "乎"),
        "hol5 must not surface honnh (乎); got {hol5_cells:?}"
    );
    let hol_cells = fetch_sh("hol", false);
    assert!(
        hol_cells
            .iter()
            .any(|c| c.1.contains("nn") && !c.1.contains("nnh")),
        "hol should also surface -nn candidates alongside honnh; got {hol_cells:?}"
    );
    let hzlhi_cells = fetch_sh("hzlhi", false);
    assert!(
        has_hanji(&hzlhi_cells, "歡喜"),
        "hzlhi should surface 歡喜; got {hzlhi_cells:?}"
    );

    // Explicit dialectal `<v>+r` resolves without panicking or dropping lookup.
    let er_cells = fetch_sh("wer", false);
    assert!(!er_cells.is_empty(), "wer should return candidates");

    // Explicit `-` and `--` boundaries are honored.
    let plain_split = fetch_sh("tj5-gi2", false);
    assert!(
        has_hanji(&plain_split, "台語"),
        "tj5-gi2 should keep 台語; got {plain_split:?}"
    );
    let khinsiann_split = fetch_sh("di--wah", false);
    assert!(
        khinsiann_split
            .iter()
            .any(|c| c.1.contains("--") && c.0.as_deref() == Some("去矣")),
        "di--wah should keep 去矣 with --; got {khinsiann_split:?}"
    );
}

#[test]
fn abbreviations_are_disabled_in_sokphah() {
    if !production_lexicon_ready() {
        return;
    }
    // `ss` is a valid TL abbreviation for 鎖匙 (`só-sî`), but Sok-phah disables abbrev lookup.
    let cells = fetch_sh("ss", false);
    assert!(
        !has_hanji(&cells, "鎖匙"),
        "ss must not match TL abbreviation 鎖匙 in Sok-phah; got {cells:?}"
    );
    let tl_cells = fetch_cells(&config("tl"), "ss", Fetch::default());
    assert!(
        has_hanji(&tl_cells, "鎖匙"),
        "control: tl ss still matches 鎖匙"
    );
}

#[test]
fn d7c_tl_vs_poj_output_and_d10_recasing() {
    if !production_lexicon_ready() {
        return;
    }
    let tl_cqh = fetch_sh("cqh", false);
    let poj_cqh = fetch_sh("cqh", true);
    assert!(
        tl_cqh
            .iter()
            .any(|c| c.0.as_deref() == Some("食") && c.1 == "tsia̍h"),
        "TL output should render tsia̍h; got {tl_cqh:?}"
    );
    assert!(
        poj_cqh
            .iter()
            .any(|c| c.0.as_deref() == Some("食") && c.1 == "chia̍h"),
        "POJ output should render chia̍h; got {poj_cqh:?}"
    );

    // D10 recasing: per-syllable and all-caps (primary diphthong+coda and medial+packed alias).
    assert!(fetch_sh("Cqh", false).iter().any(|c| c.1 == "Tsia̍h"));
    assert!(fetch_sh("CQH", false).iter().any(|c| c.1 == "TSIA̍H"));
    assert!(fetch_sh("Tjwzn", false).iter().any(|c| c.1 == "Tâi-uân"));
    assert!(fetch_sh("TjWzn", false).iter().any(|c| c.1 == "Tâi-Uân"));
    assert!(fetch_sh("TjWzn", true).iter().any(|c| c.1 == "Tâi-Oân"));
    assert!(fetch_sh("Tjwud", false).iter().any(|c| c.1 == "Tâi-uân"));
    assert!(fetch_sh("TjWud", false).iter().any(|c| c.1 == "Tâi-Uân"));
    assert!(fetch_sh("TjWud", true).iter().any(|c| c.1 == "Tâi-Oân"));
}

#[test]
fn zero_initial_disambiguation_and_custom_learned_rows() {
    if !production_lexicon_ready() {
        return;
    }
    for query in ["tjwzn", "tjwud"] {
        let tj_u = fetch_sh(query, false);
        assert!(
            has_hanji(&tj_u, "台灣"),
            "{query} should surface 台灣; got {tj_u:?}"
        );
    }
    let beh_u = fetch_sh("behwu", false);
    assert!(
        beh_u
            .iter()
            .any(|c| c.1.contains("beh") && c.1.contains("ū")),
        "behwu should parse as beh + u (zero-initial); got {beh_u:?}"
    );
    let behu = fetch_sh("behu", false);
    assert!(
        !behu.iter().any(|c| c.1 == "beh-ū"),
        "behu must not split into zero-initial beh-ū without `w`; got {behu:?}"
    );

    for query in ["tjwzn", "tjwud"] {
        let custom_cells = fetch_cells(
            &sh_config(false),
            query,
            Fetch {
                custom: vec![CustomEntry {
                    roman: "tâi-uân".into(),
                    hanji: Some("自訂台灣".into()),
                }],
                ..Default::default()
            },
        );
        assert!(
            has_hanji(&custom_cells, "自訂台灣"),
            "custom tâi-uân should surface under sh {query}; got {custom_cells:?}"
        );

        let learned_cells = fetch_cells(
            &sh_config(false),
            query,
            Fetch {
                learned: vec![LearnedEntry {
                    canonical_tl: "tâi-uân".into(),
                    hanji: "學過台灣".into(),
                }],
                ..Default::default()
            },
        );
        assert!(
            has_hanji(&learned_cells, "學過台灣"),
            "learned tâi-uân should surface under sh {query}; got {learned_cells:?}"
        );
    }
}

#[test]
fn packed_closed_finals_surface_expected_hanji() {
    if !production_lexicon_ready() {
        return;
    }
    for (raw, expected) in [
        ("ls5", "人"),
        ("kc2", "講"),
        ("ws5", "紅"),
        ("wp1", "𪜶"),
        ("kn1", "經"),
        ("kd1", "間"),
        ("kt1", "君"),
        ("tjwzn", "台灣"),
        ("tjwud", "台灣"),
        // Primary diphthong+coda and dual-accepted medial+packed -n/-ng, plus 1+2 triphthongs
        ("tvx7wig3", "重要"),
        ("tic7wig3", "重要"),
        ("su2wvx7", "使用"),
        ("su2wic7", "使用"),
        ("kuj1", "乖"),
    ] {
        let cells = fetch_sh(raw, false);
        assert!(
            has_hanji(&cells, expected),
            "{raw}: expected {expected}; got {cells:?}"
        );
    }
}

#[test]
fn d7a_raw_preedit_vs_d7b_design_x_commit_raw_and_punctuation() {
    if !production_lexicon_ready() {
        return;
    }
    let tl_cfg = sh_config(false);
    let poj_cfg = sh_config(true);

    for (raw, cfg, expected_commit) in [
        ("fik5", &tl_cfg, "phîk"),
        ("fik5", &poj_cfg, "phêk"),
        ("tj5-fik5", &tl_cfg, "tâi-phîk"),
        ("hkr", &tl_cfg, "hkr"),
        ("hol", &tl_cfg, "honn"),
        ("hol4", &tl_cfg, "honnh"),
        ("hol8", &tl_cfg, "ho\u{030d}nnh"),
        ("holh", &tl_cfg, "honnh"),
        ("holh4", &tl_cfg, "honnh"),
        ("holh8", &tl_cfg, "ho\u{030d}nnh"),
        ("hzlhi", &poj_cfg, "hoa\u{207f}hi"),
        ("sqlhb", &poj_cfg, "sia\u{207f}hoe"),
        ("HzlHi", &tl_cfg, "HuannHi"),
        // Extended `<v>+r` dialectal codas (outside TL_FINALS) still decode on Shift+Enter.
        ("kern5", &tl_cfg, "k\u{00ea}rn"),
        ("kern5", &poj_cfg, "k\u{00ea}rn"),
        ("korp8", &tl_cfg, "ko\u{030d}rp"),
        ("niw5", &tl_cfg, "ni\u{00f4}o"),
        ("niw5", &poj_cfg, "ni\u{00f4}\u{0358}"),
        ("hiwh8", &tl_cfg, "hio\u{030d}oh"),
        ("hiwh8", &poj_cfg, "hio\u{030d}\u{0358}h"),
        ("siwm7si7", &tl_cfg, "sim\u{0304}s\u{012b}"),
        ("kbrl2", &tl_cfg, "ker\u{00e9}nn"),
        ("kbrl2", &poj_cfg, "ker\u{00e9}\u{207f}"),
    ] {
        let mut engine = Engine::new();
        let start = engine.apply(Intent::Start { text: raw.into() }, cfg);
        assert_eq!(start.preedit.unwrap().display_text, raw, "D7a raw preedit");
        let commit = engine.apply(Intent::CommitRaw, cfg);
        assert_eq!(
            commit_text(&commit).as_deref(),
            Some(expected_commit),
            "D7b CommitRaw for {raw}"
        );
    }

    // OOV + punctuation commits decoded text followed by punctuation.
    let mut engine = Engine::new();
    let start = engine.apply(
        Intent::Start {
            text: "fik5".into(),
        },
        &tl_cfg,
    );
    assert_eq!(start.preedit.unwrap().display_text, "fik5");
    let finished = engine.apply(
        Intent::ConfirmCompositionThenInsert {
            candidate: None,
            text: ".".into(),
        },
        &tl_cfg,
    );
    assert_eq!(commit_text(&finished).as_deref(), Some("phîk."));
}

#[test]
fn custom_and_learned_rows_surface_under_sokphah() {
    if !production_lexicon_ready() {
        return;
    }
    let custom_cells = fetch_cells(
        &sh_config(false),
        "tjgi",
        Fetch {
            custom: vec![CustomEntry {
                roman: "tâi-gí".into(),
                hanji: Some("自訂台語".into()),
            }],
            ..Default::default()
        },
    );
    assert!(
        has_hanji(&custom_cells, "自訂台語"),
        "custom entry should surface under sh tjgi; got {custom_cells:?}"
    );

    let learned_cells = fetch_cells(
        &sh_config(false),
        "tjgi",
        Fetch {
            learned: vec![LearnedEntry {
                canonical_tl: "tâi-gí".into(),
                hanji: "學過台語".into(),
            }],
            ..Default::default()
        },
    );
    assert!(
        has_hanji(&learned_cells, "學過台語"),
        "learned entry should surface under sh tjgi; got {learned_cells:?}"
    );

    // D1 Option A: custom -nnh entries surface under both `l` and `lh` (toneless and toned).
    for query in ["hol", "holh", "hol4", "holh4"] {
        let nnh_custom = fetch_cells(
            &sh_config(false),
            query,
            Fetch {
                custom: vec![CustomEntry {
                    roman: "honnh".into(),
                    hanji: Some("呼呼自訂".into()),
                }],
                ..Default::default()
            },
        );
        assert!(
            has_hanji(&nnh_custom, "呼呼自訂"),
            "custom honnh should surface under sh {query}; got {nnh_custom:?}"
        );
    }
}

// INVARIANT_sh_preedit_syllable_spaces (§67)
#[test]
fn sh_preedit_syllable_spaces_displays_spaces_without_leaking_on_commit() {
    use composing::api::{CaretDirection, CommitScript};
    if !production_lexicon_ready() {
        return;
    }
    let off = sh_config(false);
    let spaced = AppConfig {
        sh_preedit_syllable_spaces: true,
        ..off.clone()
    };

    // Control: disabled keeps raw preedit unchanged.
    let mut engine = Engine::new();
    let start = engine.apply(
        Intent::Start {
            text: "tj5gi2".into(),
        },
        &off,
    );
    let preedit = start.preedit.unwrap();
    assert_eq!(preedit.display_text, "tj5gi2");
    assert_eq!(preedit.caret_utf16, 6);

    // Enabled: spaced preedit, caret steps cleanly over virtual boundary space.
    let mut engine = Engine::new();
    let start = engine.apply(
        Intent::Start {
            text: "tj5gi2".into(),
        },
        &spaced,
    );
    let preedit = start.preedit.unwrap();
    assert_eq!(preedit.display_text, "tj5 gi2");
    assert_eq!(preedit.caret_utf16, 7);

    let mut carets = vec![preedit.caret_utf16];
    for _ in 0..6 {
        let moved = engine.apply(
            Intent::MoveCaret {
                direction: Some(CaretDirection::Left),
            },
            &spaced,
        );
        let p = moved.preedit.unwrap();
        assert_eq!(p.display_text, "tj5 gi2");
        carets.push(p.caret_utf16);
    }
    assert_eq!(carets, vec![7, 6, 5, 3, 2, 1, 0]);

    // DeleteBackward from caret=4 (displayed "tj5 g|i2") deletes 'g', leaving "tj5i2".
    let mut engine = Engine::new();
    engine.apply(
        Intent::Start {
            text: "tj5gi2".into(),
        },
        &spaced,
    );
    for _ in 0..2 {
        engine.apply(
            Intent::MoveCaret {
                direction: Some(CaretDirection::Left),
            },
            &spaced,
        );
    }
    let deleted = engine.apply(Intent::DeleteBackward, &spaced);
    assert_eq!(deleted.preedit.unwrap().raw_input, "tj5i2");

    // All commit paths stay space-free (and Design X decodes where applicable).
    let mut e = Engine::new();
    e.apply(
        Intent::Start {
            text: "tj5gi2".into(),
        },
        &spaced,
    );
    let raw_reply = e.apply(Intent::CommitRaw, &spaced);
    assert_eq!(commit_text(&raw_reply).as_deref(), Some("tâigí"));
    let selected = raw_reply
        .effect
        .iter()
        .find_map(|eff| match eff.kind.as_ref() {
            Some(protos::engine::effect::Kind::NextWordWordSelected(w)) => Some(w),
            _ => None,
        })
        .expect("CommitRaw emits NextWordWordSelected");
    assert_eq!(selected.text, "tâigí");
    assert_eq!(selected.roman, "tâigí");

    // POJ spaced CommitRaw writes POJ text, while NextWord learning stays canonical TL and space-free.
    let poj_spaced = AppConfig {
        prefer_poj_output: true,
        ..spaced.clone()
    };
    let mut e = Engine::new();
    e.apply(
        Intent::Start {
            text: "tj5wzn".into(),
        },
        &poj_spaced,
    );
    let poj_raw_reply = e.apply(Intent::CommitRaw, &poj_spaced);
    assert_eq!(commit_text(&poj_raw_reply).as_deref(), Some("tâioan"));
    let poj_selected = poj_raw_reply
        .effect
        .iter()
        .find_map(|eff| match eff.kind.as_ref() {
            Some(protos::engine::effect::Kind::NextWordWordSelected(w)) => Some(w),
            _ => None,
        })
        .expect("POJ CommitRaw emits NextWordWordSelected");
    assert_eq!(poj_selected.text, "tâiuan");
    assert_eq!(poj_selected.roman, "tâiuan");

    let mut e = Engine::new();
    e.apply(
        Intent::Start {
            text: "tj5gi2".into(),
        },
        &spaced,
    );
    assert_eq!(
        commit_text(&e.apply(Intent::CommitAsShown, &spaced)).as_deref(),
        Some("tâigí")
    );

    let mut e = Engine::new();
    e.apply(
        Intent::Start {
            text: "tj5gi2".into(),
        },
        &spaced,
    );
    assert_eq!(
        commit_text(&e.apply(Intent::CommitAsTyped, &spaced)).as_deref(),
        Some("tj5gi2")
    );

    let mut e = Engine::new();
    e.apply(
        Intent::Start {
            text: "tj5gi2".into(),
        },
        &spaced,
    );
    assert_eq!(
        commit_text(&e.apply(
            Intent::ConfirmCompositionThenInsert {
                candidate: None,
                text: ".".into(),
            },
            &spaced,
        ))
        .as_deref(),
        Some("tâigí.")
    );

    let mut e = Engine::new();
    e.apply(
        Intent::Start {
            text: "tj5gi2".into(),
        },
        &spaced,
    );
    assert_eq!(
        commit_text(&e.apply(
            Intent::CommitPreeditThenInsertExternal {
                text: "😀".into()
            },
            &spaced,
        ))
        .as_deref(),
        Some("tâigí😀")
    );

    // FetchAtPos returns the same candidates and space-free literal row.
    let cells = fetch_cells(&spaced, "tj5gi2", Fetch::default());
    assert!(has_hanji(&cells, "台語"), "expected 台語; got {cells:?}");
    assert!(
        cells.iter().any(|c| c.0.is_none() && c.1 == "tâigí"),
        "expected space-free literal tâigí; got {cells:?}"
    );

    // Nailed prefix + multi-syllable pending tail renders spaced tail, commits space-free.
    let hanji_spaced = AppConfig {
        is_hanji_first: true,
        ..spaced.clone()
    };
    let mut e = Engine::new();
    e.apply(
        Intent::Start {
            text: "tj5tjwzn".into(),
        },
        &hanji_spaced,
    );
    let nailed = e.apply(
        Intent::CommitContinuous {
            canonical_text: "台".into(),
            association_tl: "tâi".into(),
            hanji: Some("台".into()),
            consumed_bytes: 3,
            syllable_count: 1,
            script: Some(CommitScript::Lead),
            roman: "tâi".into(),
        },
        &hanji_spaced,
    );
    assert_eq!(nailed.preedit.unwrap().display_text, "台tj wzn");
    let committed = e.apply(Intent::CommitRaw, &hanji_spaced);
    assert_eq!(commit_text(&committed).as_deref(), Some("台taiuan"));
    let nailed_selected = committed
        .effect
        .iter()
        .find_map(|eff| match eff.kind.as_ref() {
            Some(protos::engine::effect::Kind::NextWordWordSelected(w)) => Some(w),
            _ => None,
        })
        .expect("nailed + tail CommitRaw emits NextWordWordSelected");
    assert_eq!(nailed_selected.text, "taiuan");
    assert_eq!(nailed_selected.roman, "taiuan");
    assert_eq!(nailed_selected.preceding.len(), 1);
    assert_eq!(nailed_selected.preceding[0].text, "台");
    assert_eq!(nailed_selected.preceding[0].roman, "tâi");
}

#[test]
fn off_path_ghost_spans_are_dropped_and_true_first_syllables_survive() {
    if !production_lexicon_ready() {
        return;
    }

    let wisn = fetch_sh("wisn", false);
    assert!(
        has_hanji(&wisn, "醫生") && has_hanji(&wisn, "異性"),
        "wisn should surface 醫生 and 異性; got {wisn:?}"
    );
    assert!(
        wisn.iter()
            .any(|c| c.0.as_deref() == Some("伊") && c.1 == "i")
            || wisn
                .iter()
                .any(|c| c.0.as_deref() == Some("醫") && c.1 == "i"),
        "wisn should restore wi candidates (伊/醫); got {wisn:?}"
    );
    assert!(
        !wisn
            .iter()
            .any(|c| c.1 == "iang" || c.0.as_deref() == Some("央")),
        "wisn must drop off-path wis (iang/央); got {wisn:?}"
    );

    // Control: standalone `wis` keeps `iang` and Step 4b `醫生`, suppressing `wi`.
    let wis = fetch_sh("wis", false);
    assert!(has_hanji(&wis, "央"), "wis should keep 央; got {wis:?}");
    assert!(
        has_hanji(&wis, "醫生"),
        "wis should keep Step 4b prefix 醫生; got {wis:?}"
    );
    assert!(
        !wis.iter()
            .any(|c| c.0.as_deref() == Some("伊") && c.1 == "i"),
        "wis must suppress shorter single-syllable wi (伊); got {wis:?}"
    );

    // Dead-end phrase `wisn` (醫生) must be dropped on `wisni`, while `wis` (央) stays.
    let wisni = fetch_sh("wisni", false);
    assert!(
        has_hanji(&wisni, "央"),
        "wisni should keep 央; got {wisni:?}"
    );
    assert!(
        !has_hanji(&wisni, "醫生"),
        "wisni must drop off-path phrase 醫生; got {wisni:?}"
    );

    // `gztj`: drop off-path `gzt` (月/gua̍t), restore `gz` (我/guá).
    let gztj = fetch_sh("gztj", false);
    assert!(
        gztj.iter()
            .any(|c| c.0.as_deref() == Some("我") && c.1 == "guá"),
        "gztj should restore gz (我/guá); got {gztj:?}"
    );
    assert!(
        !gztj
            .iter()
            .any(|c| c.0.as_deref() == Some("月") || c.1 == "gua̍t"),
        "gztj must drop off-path gzt (月/gua̍t); got {gztj:?}"
    );

    // `siwmsi`: restore `si` (是/sī) alongside `是毋是`.
    let siwmsi = fetch_sh("siwmsi", false);
    assert!(
        has_hanji(&siwmsi, "是毋是"),
        "siwmsi should keep 是毋是; got {siwmsi:?}"
    );
    assert!(
        siwmsi
            .iter()
            .any(|c| c.0.as_deref() == Some("是") && c.1 == "sī"),
        "siwmsi should restore si (是/sī); got {siwmsi:?}"
    );

    // `ticwig`: keep `重要`, drop off-path phrase `ticwi` (中醫).
    let ticwig = fetch_sh("ticwig", false);
    assert!(
        has_hanji(&ticwig, "重要"),
        "ticwig should keep 重要; got {ticwig:?}"
    );
    assert!(
        !has_hanji(&ticwig, "中醫"),
        "ticwig must drop off-path phrase 中醫; got {ticwig:?}"
    );

    // `holhi` restores `hol` (好/齁), while standalone `holh` still narrows to `honnh`.
    let holhi = fetch_sh("holhi", false);
    assert!(
        holhi
            .iter()
            .any(|c| c.0.as_deref() == Some("好") && c.1 == "hònn")
            || holhi
                .iter()
                .any(|c| c.0.as_deref() == Some("齁") && c.1 == "honn"),
        "holhi should restore hol (好/齁); got {holhi:?}"
    );
    let holh = fetch_sh("holh", false);
    assert!(has_hanji(&holh, "乎"), "holh should keep 乎; got {holh:?}");
    assert!(
        !holh
            .iter()
            .any(|c| c.0.as_deref() == Some("齁") && c.1 == "honn"),
        "holh must narrow to honnh without 齁; got {holh:?}"
    );

    // Non-initial tail byte at `farthest` backs off guard (g) so typos and
    // stalled parses keep the earlier live word.
    let kokyq = fetch_sh("kokyq", false);
    assert!(
        has_hanji(&kokyq, "國"),
        "kokyq should keep 國 (kok); got {kokyq:?}"
    );
    let bolipq = fetch_cells(&config("sh"), "bolipq", Fetch::default());
    assert!(
        has_hanji(&bolipq, "母女") || has_hanji(&bolipq, "無理"),
        "bolipq should keep 母女/無理 (boli) with all sources enabled; got {bolipq:?}"
    );
    let tjgikr = fetch_sh("tjgikr", false);
    assert!(
        has_hanji(&tjgikr, "台語"),
        "tjgikr should keep 台語 (tjgi); got {tjgikr:?}"
    );
}
