//! Production-lexicon regression tests for TPS manual syllable-boundary
//! abbreviations (`docs/architecture/behavioral-invariants.md` §46, issue #1353).

use crate::common::{
    config, config_converting, fetch_cells, production_lexicon_ready, Cell, Fetch,
};
use composing::{requests, Engine, Intent, WordListStart};

fn fetch_tps(raw: &str) -> Vec<Cell> {
    fetch_cells(&config("tps"), raw, Fetch::default())
}

fn fetch_tps_keys(keys: &str) -> Vec<Cell> {
    let cfg = config("tps");
    let mut engine = Engine::new();
    for ch in keys.chars() {
        engine.apply(Intent::TpsKey { key: ch.into() }, &cfg);
    }
    requests::apply(Fetch::default().intent(), &mut engine, &cfg)
        .continuous
        .map(|c| c.candidates)
        .unwrap_or_default()
        .into_iter()
        .map(|c| (c.hanji, c.roman, c.display_text, c.canonical_tl))
        .collect()
}

fn has_hanji(cells: &[Cell], hanji: &str) -> bool {
    cells.iter().any(|c| c.0.as_deref() == Some(hanji))
}

#[test]
fn tps_boundary_abbreviations_disambiguate_production_collisions() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    // `ㄍ ㄧ ㄅ` and `ㄍ-ㄧ-ㄅ` isolate 教育部 and exclude 級 / 急 / 舉辦 / 基本.
    for raw in ["ㄍ ㄧ ㄅ", "ㄍ-ㄧ-ㄅ"] {
        let cells = fetch_tps(raw);
        assert!(
            cells
                .iter()
                .any(|c| c.0.as_deref() == Some("教育部") && c.3 == "kàu-io̍k-pōo"),
            "{raw:?}: {cells:?}"
        );
        for excluded in ["級", "急", "舉辦", "基本"] {
            assert!(
                !has_hanji(&cells, excluded),
                "{raw:?} leaked {excluded}: {cells:?}"
            );
        }
    }

    // `ㄍㄧ ㄅ` / `ㄍㄧ-ㄅ` stay phonetic and reject 教育部:
    // space pins `ㄍㄧ` to tone 1 (基本 only, dropping tone-2 舉辦);
    // hyphen-only `-` keeps both 舉辦 and 基本.
    let gi_space_p = fetch_tps("ㄍㄧ ㄅ");
    assert!(!has_hanji(&gi_space_p, "教育部"), "{gi_space_p:?}");
    assert!(
        has_hanji(&gi_space_p, "基本") && !has_hanji(&gi_space_p, "舉辦"),
        "{gi_space_p:?}"
    );
    let gi_hyphen_p = fetch_tps("ㄍㄧ-ㄅ");
    assert!(!has_hanji(&gi_hyphen_p, "教育部"), "{gi_hyphen_p:?}");
    assert!(
        has_hanji(&gi_hyphen_p, "舉辦") && has_hanji(&gi_hyphen_p, "基本"),
        "{gi_hyphen_p:?}"
    );
    assert!(
        !has_hanji(&gi_hyphen_p, "級") && !has_hanji(&gi_hyphen_p, "急"),
        "{gi_hyphen_p:?}"
    );

    // Auto-correct-off §35 syllable chunks (`ㄧㄋ` = `in`, `ㄧㄍ` = `ik`) stay phonetic.
    let in_k = fetch_tps("ㄧㄋ ㄍ");
    assert!(has_hanji(&in_k, "因果"), "{in_k:?}");
    assert!(!has_hanji(&in_k, "一年級"), "{in_k:?}");
    let ik_p_hyphen = fetch_tps("ㄧㄍ-ㄅ");
    assert!(has_hanji(&ik_p_hyphen, "譯本"), "{ik_p_hyphen:?}");
    let ik_p = fetch_tps("ㄧㄍ ㄅ");
    assert!(!has_hanji(&ik_p, "譯本"), "{ik_p:?}");
    for excluded in ["有機肥", "夜間部"] {
        assert!(!has_hanji(&ik_p, excluded), "{ik_p:?}");
        assert!(!has_hanji(&ik_p_hyphen, excluded), "{ik_p_hyphen:?}");
    }

    // Trailing Space / Hyphen suppress 教育部.
    for raw in ["ㄍ ㄧ ", "ㄍ ㄧ ㄅ ", "ㄍ-ㄧ-", "ㄍ-ㄧ-ㄅ-"] {
        assert!(!has_hanji(&fetch_tps(raw), "教育部"), "{raw:?}");
    }

    // Keystroke flows through `Intent::TpsKey` bypass coda folding and Rule 1 palatalization.
    let g_i_p_typed = fetch_tps_keys("ㄍ ㄧ ㄅ");
    assert!(has_hanji(&g_i_p_typed, "教育部"), "{g_i_p_typed:?}");
    let s_i_typed = fetch_tps_keys("ㄙ ㄧ");
    assert!(
        has_hanji(&s_i_typed, "所以") && has_hanji(&s_i_typed, "需要"),
        "{s_i_typed:?}"
    );
    let ts_i_typed = fetch_tps_keys("ㄗ ㄧ");
    assert!(
        has_hanji(&ts_i_typed, "知影")
            && has_hanji(&ts_i_typed, "注意")
            && has_hanji(&ts_i_typed, "自由"),
        "{ts_i_typed:?}"
    );
}

#[test]
fn tps_standalone_aliases_khinsiann_and_leading_boundary_on_production() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    for raw in ["ㄧ ㄧ ㆪ", "ㄧ-ㄧ-ㆪ", "ㄧ ㄧ ㆳ"] {
        assert!(has_hanji(&fetch_tps(raw), "育幼院"), "{raw:?}");
    }
    for raw in ["ㄤ ㆥ ㄚ", "ㄤ-ㆥ-ㄚ"] {
        assert!(has_hanji(&fetch_tps(raw), "紅嬰仔"), "{raw:?}");
    }
    for raw in ["ㄚ ㄧ", "ㄚ-ㄧ"] {
        let cells = fetch_tps(raw);
        assert!(
            has_hanji(&cells, "阿姨") && has_hanji(&cells, "壓抑") && has_hanji(&cells, "阿勇"),
            "{raw:?}: {cells:?}"
        );
    }
    for raw in ["ㄇ ㄒ", "ㄇ-ㄒ"] {
        let cells = fetch_tps(raw);
        assert!(
            has_hanji(&cells, "毋是") && has_hanji(&cells, "名聲"),
            "{raw:?}: {cells:?}"
        );
    }
    for raw in ["ㄇ ㄍ", "ㄇ-ㄍ"] {
        assert!(has_hanji(&fetch_tps(raw), "物件"), "{raw:?}");
    }
    for raw in ["ㄅ ㆳ", "ㄅ-ㆳ"] {
        assert!(has_hanji(&fetch_tps(raw), "病院"), "{raw:?}");
    }
    for raw in ["ㄜ ㄧ ㄉ", "ㄛ ㄧ ㄉ"] {
        assert!(has_hanji(&fetch_tps(raw), "會用得"), "{raw:?}");
    }
    let l_er = fetch_tps("ㄌ ㄜ");
    assert!(l_er.iter().any(|c| c.3 == "liâng-erê"), "{l_er:?}");
    assert!(!l_er.iter().any(|c| c.3 == "lú-o"), "{l_er:?}");
    let l_or = fetch_tps("ㄌ ㄛ");
    assert!(
        l_or.iter().any(|c| c.3 == "liâng-erê") && l_or.iter().any(|c| c.3 == "lú-o"),
        "{l_or:?}"
    );

    // Khinsiann `--` and mixed clusters.
    for raw in ["ㄍ ㄎ ㄌ", "ㄍ ㄎㄌ"] {
        let cells = fetch_tps(raw);
        assert!(
            has_hanji(&cells, "記起來") && has_hanji(&cells, "光起來"),
            "{raw:?}: {cells:?}"
        );
    }
    for raw in ["ㄍ--ㄎ-ㄌ", "ㄍ--ㄎㄌ"] {
        let cells = fetch_tps(raw);
        assert!(has_hanji(&cells, "記起來"), "{raw:?}: {cells:?}");
        assert!(!has_hanji(&cells, "光起來"), "{raw:?}: {cells:?}");
    }
    let h_g = fetch_tps("ㄏ ㆣ");
    assert!(
        has_hanji(&h_g, "予我") && has_hanji(&h_g, "好額"),
        "{h_g:?}"
    );
    let h_dd_g = fetch_tps("ㄏ--ㆣ");
    assert!(has_hanji(&h_dd_g, "予我"), "{h_dd_g:?}");
    assert!(!has_hanji(&h_dd_g, "好額"), "{h_dd_g:?}");
    for raw in ["ㄫ ㄏ ㄍ", "ㄫ ㄏㄍ", "ㄫ-ㄏㄍ"] {
        let cells = fetch_tps(raw);
        assert!(
            has_hanji(&cells, "五福宮") && has_hanji(&cells, "五方旗"),
            "{raw:?}: {cells:?}"
        );
    }

    // Leading `--` vs `-`: `--ㄎ ㄌ` / `--ㄎ-ㄌ` render `--起來`; `--tńg-去` lifted via FrequencyMap.
    for raw in ["--ㄎ ㄌ", "--ㄎ-ㄌ"] {
        let cells = fetch_tps(raw);
        assert!(
            cells
                .iter()
                .any(|c| c.0.as_deref() == Some("--起來") && c.3 == "khí-lâi"),
            "{raw:?}: {cells:?}"
        );
    }
    let mut freq = ranking::FrequencyMap::new();
    freq.insert(
        "--tńg-去".to_string(),
        "--tńg-khì".to_string(),
        ranking::FrequencyData {
            abbrev_count: 1,
            abbrev_last_used_ms: crate::common::NOW_MS,
            ..Default::default()
        },
    );
    let fetch_tps_with_freq = |raw: &str| -> Vec<(Option<String>, String)> {
        let cfg = config("tps");
        let mut engine = crate::common::continuous_engine(&cfg, raw);
        composing::requests::apply(
            Intent::FetchAtPos {
                now_ms: crate::common::NOW_MS,
                literal_roman_candidate_disabled: false,
                user_rows: composing::UserRows {
                    frequency: freq.clone(),
                    ..Default::default()
                },
                context: ranking::ContextRanks::empty().clone(),
            },
            &mut engine,
            &cfg,
        )
        .continuous
        .expect("list")
        .candidates
        .into_iter()
        .map(|c| (c.hanji, c.canonical_tl))
        .collect()
    };
    for raw in ["--ㄉ ㄎ", "--ㄉㄎ"] {
        let rows = fetch_tps_with_freq(raw);
        assert!(
            rows.iter()
                .any(|(h, tl)| h.as_deref() == Some("--tńg-去") && tl == "--tńg-khì"),
            "{raw:?} must admit `--`-opening production row: {rows:?}"
        );
    }
    for raw in ["-ㄉ ㄎ", "-ㄉㄎ"] {
        let rows = fetch_tps_with_freq(raw);
        assert!(
            !rows.iter().any(|(_, tl)| tl == "--tńg-khì"),
            "{raw:?} must reject `--`-opening production row: {rows:?}"
        );
        assert!(
            rows.iter()
                .any(|(h, tl)| h.as_deref() == Some("-返去") && tl == "tńg-khì"),
            "{raw:?} must keep plain row: {rows:?}"
        );
    }
}

#[test]
fn tps_space_pin_and_desktop_hanji_conversion_regressions_on_production() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    // §41 Space-closed tone pinning stays abbreviation-free.
    let si_space = fetch_tps("ㄒㄧ ");
    assert!(has_hanji(&si_space, "詩"), "{si_space:?}");
    for excluded in ["心意", "聲音", "小姨"] {
        assert!(!has_hanji(&si_space, excluded), "{si_space:?}");
    }
    let kip_space = fetch_tps("ㄍㄧㆴ ");
    assert!(
        has_hanji(&kip_space, "級") && has_hanji(&kip_space, "急"),
        "{kip_space:?}"
    );
    assert!(!has_hanji(&kip_space, "教育部"), "{kip_space:?}");

    // §59 desktop TPS conversion: non-standalone openings (`ㄍ ㄧ ㄅ`) and
    // hyphenated standalone-syllable openings (`ㄧ-ㄧ-ㆪ`, `ㄇ-ㄒ`, `ㄫ-ㄏㄍ`) stay
    // unconverted in the pending tail; `ㄉㄞˊㄨㄢˊㄍ ㄧ ㄅ` converts only `台灣`.
    let conv_cfg = config_converting("tps");
    for (raw, expected) in [
        ("ㄍ ㄧ ㄅ", "教育部"),
        ("ㄧ-ㄧ-ㆪ", "育幼院"),
        ("ㄇ-ㄒ", "毋是"),
        ("ㄫ-ㄏㄍ", "五福宮"),
    ] {
        let mut engine = Engine::new();
        for ch in raw.chars() {
            engine.apply(Intent::TpsKey { key: ch.into() }, &conv_cfg);
        }
        assert!(
            crate::common::converted_words(&engine).is_empty(),
            "{raw:?}"
        );
        assert_eq!(
            engine.word_list_start(&conv_cfg),
            Some(WordListStart::InTail(0)),
            "{raw:?}"
        );
        let cands = requests::apply(Fetch::default().intent(), &mut engine, &conv_cfg)
            .continuous
            .expect("list")
            .candidates;
        assert!(
            cands.iter().any(|c| c.hanji.as_deref() == Some(expected)),
            "{raw:?}: {cands:?}"
        );
    }

    let mut engine = Engine::new();
    for ch in "ㄉㄞˊㄨㄢˊㄍ ㄧ ㄅ".chars() {
        engine.apply(Intent::TpsKey { key: ch.into() }, &conv_cfg);
    }
    assert_eq!(
        crate::common::converted_words(&engine),
        vec![((0, "ㄉㄞˊㄨㄢˊ".len()), "台灣".into())]
    );
    assert_eq!(
        engine.word_list_start(&conv_cfg),
        Some(WordListStart::InTail("ㄉㄞˊㄨㄢˊ".len()))
    );
    let cands = requests::apply(Fetch::default().intent(), &mut engine, &conv_cfg)
        .continuous
        .expect("list")
        .candidates;
    assert!(
        cands.iter().any(|c| c.hanji.as_deref() == Some("教育部")),
        "{cands:?}"
    );
}
