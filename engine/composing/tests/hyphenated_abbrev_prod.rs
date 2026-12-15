//! Production-lexicon regression tests for hyphenated TL/POJ abbreviations
//! (`docs/architecture/behavioral-invariants.md` §46, issue #1352).

use std::collections::HashSet;

use crate::common::{
    config, default_source_toggles, fetch_cells, production_lexicon_ready, Cell, Fetch,
};

fn fetch_tl(raw: &str) -> Vec<Cell> {
    fetch_cells(&config("tl"), raw, Fetch::default())
}

fn fetch_poj(raw: &str) -> Vec<Cell> {
    fetch_cells(&config("poj"), raw, Fetch::default())
}

fn has_hanji(cells: &[Cell], hanji: &str) -> bool {
    cells.iter().any(|c| c.0.as_deref() == Some(hanji))
}

#[test]
fn hyphenated_tl_abbreviations_disambiguate_production_collisions() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    // `k-i-p` isolates 教育部 and excludes single-syllable `kip` readings; `k-i-` suppresses it.
    let kip = fetch_tl("k-i-p");
    assert!(
        kip.iter()
            .any(|c| c.0.as_deref() == Some("教育部") && c.1 == "kàu-io̍k-pōo"),
        "{kip:?}"
    );
    assert!(!has_hanji(&kip, "級") && !has_hanji(&kip, "急"), "{kip:?}");
    assert!(!has_hanji(&fetch_tl("k-i-"), "教育部"));

    // `ts-h` vs `t-s-h`: 2-syllable 做伙/政府 vs 3-syllable 董事會.
    let ts_h = fetch_tl("ts-h");
    assert!(
        has_hanji(&ts_h, "政府") && has_hanji(&ts_h, "做伙"),
        "{ts_h:?}"
    );
    assert!(!has_hanji(&ts_h, "董事會"), "{ts_h:?}");

    let t_s_h = fetch_tl("t-s-h");
    assert!(has_hanji(&t_s_h, "董事會"), "{t_s_h:?}");
    assert!(
        !has_hanji(&t_s_h, "政府") && !has_hanji(&t_s_h, "做伙"),
        "{t_s_h:?}"
    );

    // `p-h`, `k-h`, `n-g`.
    assert!(has_hanji(&fetch_tl("p-h"), "保護"));
    let kh = fetch_tl("k-h");
    assert!(has_hanji(&kh, "教會") && has_hanji(&kh, "高雄"), "{kh:?}");
    assert!(has_hanji(&fetch_tl("n-g"), "年月"));
}

#[test]
fn standalone_syllable_segments_and_khinsiann_boundaries_work_on_production_lexicon() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    assert!(has_hanji(&fetch_tl("a-e-a"), "紅嬰仔"));
    assert!(has_hanji(&fetch_tl("i-i-i"), "育幼院"));
    let ai = fetch_tl("a-i");
    assert!(
        has_hanji(&ai, "阿姨") && has_hanji(&ai, "尪姨") && has_hanji(&ai, "愛用"),
        "{ai:?}"
    );
    assert!(has_hanji(&fetch_tl("m-k"), "物件"));
    let ms = fetch_tl("m-s");
    assert!(has_hanji(&ms, "馬上") && has_hanji(&ms, "毋是"), "{ms:?}");

    // `k-kh-l` keeps both 記起來 (`kì--khí-lâi`) and 光起來 (`kng-khí-lâi`);
    // `k--kh-l` keeps 記起來 and drops 光起來.
    let k_kh_l = fetch_tl("k-kh-l");
    assert!(
        k_kh_l
            .iter()
            .any(|c| c.0.as_deref() == Some("記起來") && c.1 == "kì--khí-lâi"),
        "{k_kh_l:?}"
    );
    assert!(has_hanji(&k_kh_l, "光起來"), "{k_kh_l:?}");

    let k_dd_kh_l = fetch_tl("k--kh-l");
    assert!(has_hanji(&k_dd_kh_l, "記起來"), "{k_dd_kh_l:?}");
    assert!(!has_hanji(&k_dd_kh_l, "光起來"), "{k_dd_kh_l:?}");

    // `h-g` vs `h--g`: 予我 (`hōo--guá`) vs 好額 (`hó-gia̍h`).
    let h_g = fetch_tl("h-g");
    assert!(
        has_hanji(&h_g, "予我") && has_hanji(&h_g, "好額"),
        "{h_g:?}"
    );
    let h_dd_g = fetch_tl("h--g");
    assert!(has_hanji(&h_dd_g, "予我"), "{h_dd_g:?}");
    assert!(!has_hanji(&h_dd_g, "好額"), "{h_dd_g:?}");

    // Leading `--` vs `-`: `--kh-l` renders `--起來` (`khí-lâi`); lifting
    // production `--tńg-去` (`--tńg-khì`) via `FrequencyMap` verifies directly
    // that `--t-kh` and `--tkh` admit it while `-t-kh` and `-tkh` reject it.
    let dd_khl = fetch_tl("--kh-l");
    assert!(
        dd_khl
            .iter()
            .any(|c| c.0.as_deref() == Some("--起來") && c.3 == "khí-lâi"),
        "{dd_khl:?}"
    );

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
    let fetch_tl_with_freq = |raw: &str| -> Vec<(Option<String>, String)> {
        let cfg = config("tl");
        let mut engine = crate::common::continuous_engine(&cfg, raw);
        composing::requests::apply(
            composing::Intent::FetchAtPos {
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

    for raw in ["--t-kh", "--tkh"] {
        let rows = fetch_tl_with_freq(raw);
        assert!(
            rows.iter()
                .any(|(h, tl)| h.as_deref() == Some("--tńg-去") && tl == "--tńg-khì"),
            "{raw:?} must admit `--`-opening production row: {rows:?}"
        );
    }
    for raw in ["-t-kh", "-tkh"] {
        let rows = fetch_tl_with_freq(raw);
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

    // POJ mode: `ch-h` and `t-s-h`.
    let poj_ch_h = fetch_poj("ch-h");
    assert!(
        poj_ch_h
            .iter()
            .any(|c| c.0.as_deref() == Some("做伙") && c.1 == "chò-hóe")
            && poj_ch_h
                .iter()
                .any(|c| c.0.as_deref() == Some("政府") && c.1 == "chèng-hú"),
        "{poj_ch_h:?}"
    );
    let poj_t_s_h = fetch_poj("t-s-h");
    assert!(
        poj_t_s_h
            .iter()
            .any(|c| c.0.as_deref() == Some("董事會") && c.1 == "táng-sū-hōe"),
        "{poj_t_s_h:?}"
    );
}

#[test]
fn mixed_style_partial_hyphenation_on_production_lexicon() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    // `nghk` includes both 五福宮 (`ngóo-hok-kiong`) and 藍牙耳機 (`nâ-gê hī-ki`);
    // `ng-hk` keeps 五福宮, 五方旗, and 黃魚規 while excluding 4-syllable 藍牙耳機.
    let nghk = fetch_tl("nghk");
    assert!(
        has_hanji(&nghk, "五福宮") && has_hanji(&nghk, "藍牙耳機"),
        "{nghk:?}"
    );
    let ng_hk = fetch_tl("ng-hk");
    assert!(
        has_hanji(&ng_hk, "五福宮") && has_hanji(&ng_hk, "五方旗") && has_hanji(&ng_hk, "黃魚規"),
        "{ng_hk:?}"
    );
    assert!(!has_hanji(&ng_hk, "藍牙耳機"), "{ng_hk:?}");

    // `t-sh` keeps 3-syllable 董事會 and excludes 2-syllable 政府/做伙; POJ `t-sh` matches 董事會.
    let t_sh = fetch_tl("t-sh");
    assert!(has_hanji(&t_sh, "董事會"), "{t_sh:?}");
    assert!(
        !has_hanji(&t_sh, "政府") && !has_hanji(&t_sh, "做伙"),
        "{t_sh:?}"
    );
    assert!(fetch_poj("t-sh")
        .iter()
        .any(|c| c.0.as_deref() == Some("董事會") && c.1 == "táng-sū-hōe"));

    // `k-khl` keeps both 記起來 and 光起來; `k--khl` keeps 記起來 and drops 光起來.
    let k_khl = fetch_tl("k-khl");
    assert!(
        k_khl
            .iter()
            .any(|c| c.0.as_deref() == Some("記起來") && c.1 == "kì--khí-lâi")
            && has_hanji(&k_khl, "光起來"),
        "{k_khl:?}"
    );
    let k_dd_khl = fetch_tl("k--khl");
    assert!(has_hanji(&k_dd_khl, "記起來"), "{k_dd_khl:?}");
    assert!(!has_hanji(&k_dd_khl, "光起來"), "{k_dd_khl:?}");

    // Phonetic-prefix regression guards: valid-syllable chunks stay on phonetic paths.
    let si_k = fetch_tl("si-k");
    assert!(has_hanji(&si_k, "時間"), "{si_k:?}");
    assert!(!has_hanji(&si_k, "使用權"), "{si_k:?}");

    let li_k = fetch_tl("li-k");
    assert!(has_hanji(&li_k, "離開"), "{li_k:?}");
    assert!(!has_hanji(&li_k, "南瑤宮"), "{li_k:?}");

    assert!(!has_hanji(&fetch_tl("ka-k"), "公安局"));

    let ki_p = fetch_tl("ki-p");
    assert!(has_hanji(&ki_p, "基本"), "{ki_p:?}");
    assert!(!has_hanji(&ki_p, "教育部"), "{ki_p:?}");
    assert!(!has_hanji(&fetch_tl("k-ip"), "教育部"));
}

fn fresh_hanji_first_cfg(mode: &str, default_sources: bool) -> protos::engine::AppConfig {
    protos::engine::AppConfig {
        is_hanji_first: true,
        candidate_display_mode: protos::engine::CandidateDisplayMode::SideBySide as i32,
        dictionary_sources: default_sources.then(default_source_toggles),
        ..config(mode)
    }
}

fn no_literal_fetch() -> Fetch {
    Fetch {
        literal_roman_candidate_disabled: true,
        ..Fetch::default()
    }
}

fn assert_no_duplicate_hanji(cells: &[Cell], label: &str) {
    let mut seen = HashSet::new();
    for cell in cells {
        if let Some(hanji) = cell.0.as_deref().filter(|h| !h.is_empty()) {
            assert!(
                seen.insert(hanji),
                "{label}: duplicate visible Hanji {hanji:?} in {cells:?}"
            );
        }
    }
}

#[test]
fn bare_tsm_and_phs_surface_three_syllable_targets_cold_start() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }

    // 1. Default fresh-install sources (Hanji-first Side-by-Side, no brackets, no literal):
    //    `tsm` surfaces 帶身命 behind 這馬, POJ `tsm` surfaces 帶身命 at slot 0,
    //    uncapped `phs` grows past PARTIAL_PREFIX_OUTPUT_CAP to surface 放風聲 behind 博士/拍算/歹勢,
    //    POJ `phs` renders `pàng-hong-siaⁿ`, and `tsh` includes 中選會/大細漢 alongside 政府/做伙.
    let tl_default = fresh_hanji_first_cfg("tl", true);
    let poj_default = fresh_hanji_first_cfg("poj", true);

    let tsm_tl = fetch_cells(&tl_default, "tsm", no_literal_fetch());
    assert_no_duplicate_hanji(&tsm_tl, "tl default tsm");
    let this_now = tsm_tl
        .iter()
        .position(|c| c.0.as_deref() == Some("這馬"))
        .unwrap_or_else(|| panic!("tl default `tsm` missing 這馬: {tsm_tl:?}"));
    let tai_sin_mia = tsm_tl
        .iter()
        .position(|c| c.0.as_deref() == Some("帶身命") && c.3 == "tài-sin-miā")
        .unwrap_or_else(|| panic!("tl default `tsm` missing 帶身命: {tsm_tl:?}"));
    assert!(this_now < tai_sin_mia, "{tsm_tl:?}");

    let tsm_poj = fetch_cells(&poj_default, "tsm", no_literal_fetch());
    assert_no_duplicate_hanji(&tsm_poj, "poj default tsm");
    assert_eq!(
        tsm_poj.first().map(|c| (c.0.as_deref(), c.3.as_str())),
        Some((Some("帶身命"), "tài-sin-miā")),
        "{tsm_poj:?}"
    );

    let phs_tl = fetch_cells(&tl_default, "phs", no_literal_fetch());
    assert_no_duplicate_hanji(&phs_tl, "tl default phs");
    assert!(
        phs_tl.len() > lexicon::PARTIAL_PREFIX_OUTPUT_CAP,
        "expected uncapped len > {}, got {}: {phs_tl:?}",
        lexicon::PARTIAL_PREFIX_OUTPUT_CAP,
        phs_tl.len()
    );
    let pang_hong_siann = phs_tl
        .iter()
        .position(|c| c.0.as_deref() == Some("放風聲") && c.3 == "pàng-hong-siann")
        .unwrap_or_else(|| panic!("tl default `phs` missing 放風聲: {phs_tl:?}"));
    for top2 in ["博士", "拍算", "歹勢"] {
        let pos = phs_tl
            .iter()
            .position(|c| c.0.as_deref() == Some(top2))
            .unwrap_or_else(|| panic!("tl default `phs` missing {top2}: {phs_tl:?}"));
        assert!(
            pos < pang_hong_siann,
            "{top2} ({pos}) vs 放風聲 ({pang_hong_siann})"
        );
    }

    let phs_poj = fetch_cells(&poj_default, "phs", no_literal_fetch());
    assert_no_duplicate_hanji(&phs_poj, "poj default phs");
    assert!(
        phs_poj.iter().any(|c| c.0.as_deref() == Some("放風聲")
            && c.1 == "pàng-hong-sia\u{207f}"
            && c.3 == "pàng-hong-siann"),
        "poj default `phs` missing 放風聲: {phs_poj:?}"
    );

    let tsh_tl = fetch_cells(&tl_default, "tsh", no_literal_fetch());
    assert_no_duplicate_hanji(&tsh_tl, "tl default tsh");
    assert!(
        has_hanji(&tsh_tl, "中選會")
            && has_hanji(&tsh_tl, "大細漢")
            && has_hanji(&tsh_tl, "政府")
            && has_hanji(&tsh_tl, "做伙"),
        "tl default `tsh` must surface 3-syllable 中選會/大細漢 alongside 政府 and 做伙: {tsh_tl:?}"
    );

    // 2. All sources enabled (`dictionary_sources: None`): uncapped Step 4c + visible-Hanji
    //    dedupe surface 帶身命 (`tsm`), 放風聲 / 百分數 / 保險絲 (`phs`, TL & POJ),
    //    and 董事會 (`tsh`) alongside high-frequency 2-syllable words.
    let tl_all = fresh_hanji_first_cfg("tl", false);
    let poj_all = fresh_hanji_first_cfg("poj", false);

    let tsm_tl_all = fetch_cells(&tl_all, "tsm", no_literal_fetch());
    assert_no_duplicate_hanji(&tsm_tl_all, "tl all tsm");
    assert!(tsm_tl_all.len() > lexicon::PARTIAL_PREFIX_OUTPUT_CAP);
    assert!(
        tsm_tl_all
            .iter()
            .any(|c| c.0.as_deref() == Some("帶身命") && c.3 == "tài-sin-miā"),
        "tl all `tsm` missing 帶身命: {tsm_tl_all:?}"
    );

    let phs_tl_all = fetch_cells(&tl_all, "phs", no_literal_fetch());
    assert_no_duplicate_hanji(&phs_tl_all, "tl all phs");
    assert!(phs_tl_all.len() > lexicon::PARTIAL_PREFIX_OUTPUT_CAP);
    for (hanji, canonical_tl) in [
        ("放風聲", "pàng-hong-siann"),
        ("百分數", "pah-hun-sòo"),
        ("保險絲", "pó-hiám-si"),
    ] {
        assert!(
            phs_tl_all
                .iter()
                .any(|c| c.0.as_deref() == Some(hanji) && c.3 == canonical_tl),
            "tl all `phs` missing {hanji} ({canonical_tl}): {phs_tl_all:?}"
        );
    }

    let phs_poj_all = fetch_cells(&poj_all, "phs", no_literal_fetch());
    assert_no_duplicate_hanji(&phs_poj_all, "poj all phs");
    assert!(phs_poj_all.len() > lexicon::PARTIAL_PREFIX_OUTPUT_CAP);
    assert!(
        phs_poj_all.iter().any(|c| c.0.as_deref() == Some("放風聲")
            && c.1 == "pàng-hong-sia\u{207f}"
            && c.3 == "pàng-hong-siann"),
        "poj all `phs` missing 放風聲: {phs_poj_all:?}"
    );

    let tsh_tl_all = fetch_cells(&tl_all, "tsh", no_literal_fetch());
    assert_no_duplicate_hanji(&tsh_tl_all, "tl all tsh");
    assert!(
        has_hanji(&tsh_tl_all, "董事會")
            && has_hanji(&tsh_tl_all, "政府")
            && has_hanji(&tsh_tl_all, "做伙"),
        "tl all `tsh` must surface 董事會 alongside 政府 and 做伙: {tsh_tl_all:?}"
    );
}
