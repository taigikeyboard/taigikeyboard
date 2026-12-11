//! Production-lexicon regression tests for hyphenated TL/POJ abbreviations
//! (`docs/architecture/behavioral-invariants.md` §46, issue #1352).

use crate::common::{config, fetch_cells, production_lexicon_ready, Cell, Fetch};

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
