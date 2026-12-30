//! End-to-end verification of the unified composing learning write gate
//! (`dispatch::user_data::learning::record_composing_learning`, §50):
//! deduplication against enabled bundled dictionaries and the custom
//! dictionary, frequency attribution under existing `(hanji, canonical_tl)`
//! identities alongside component pick counts, preservation of explicit
//! separators, and uniform behaviour across `CommitContinuous`,
//! `CommitAsShown`, and `ConfirmCompositionThenInsert`.
//! Its own process: the user-data and lexicon handles are process-wide.
#![cfg(feature = "user-data")]

mod common;

use common::{open_user_data, production_lexicon_ready, tl_config, user_data};
use protos::engine::{
    composing_request, response, user_data_request, AppConfig, CandidateMessage, CommitContinuous,
    CommitOutcome, CommitScript, ComposingResponse, ConfirmCompositionThenInsert,
    DictionarySourceToggles, FetchAtPos, HanjiConversion, KautianSubcollectionToggles, MoveCaret,
    ResetUserData, SaveCustomEntry, Start,
};
use userdata::UserDataStores;

fn all_kautian_subcollections() -> KautianSubcollectionToggles {
    KautianSubcollectionToggles {
        accent_lukang: true,
        accent_sansia: true,
        accent_taipak: true,
        accent_gilan: true,
        accent_tainan: true,
        accent_kaohsiung: true,
        accent_kinmen: true,
        accent_makung: true,
        accent_sintik: true,
        accent_taichung: true,
        name_appendix: true,
        alt_reading: true,
    }
}

/// Default dictionary toggles shared by the production apps: kautian (all
/// subcollections) + auxiliary sources on, `taijit` / `itaigi` / `taihoa` off.
fn default_source_toggles() -> DictionarySourceToggles {
    DictionarySourceToggles {
        kautian: true,
        kautian_subcollections: Some(all_kautian_subcollections()),
        taigitv: true,
        kungge: true,
        stti: true,
        khpoo: true,
        lkk: true,
        dev: true,
        ..DictionarySourceToggles::default()
    }
}

fn default_tl_config() -> AppConfig {
    AppConfig {
        dictionary_sources: Some(default_source_toggles()),
        ..tl_config(false)
    }
}

fn tps_converting_config() -> AppConfig {
    AppConfig {
        input_mode: "tps".to_owned(),
        hanji_conversion: Some(HanjiConversion {}),
        dictionary_sources: Some(default_source_toggles()),
        ..AppConfig::default()
    }
}

fn composing_with(config: AppConfig, method: composing_request::Method) -> ComposingResponse {
    common::composing(config, 7, method, None)
}

fn fetch_candidates(config: AppConfig) -> Vec<CandidateMessage> {
    composing_with(
        config,
        composing_request::Method::FetchAtPos(FetchAtPos::default()),
    )
    .continuous
    .expect("FetchAtPos answers candidates")
    .candidates
}

fn find_candidate(candidates: &[CandidateMessage], hanji: &str, tl: &str) -> CandidateMessage {
    candidates
        .iter()
        .find(|row| row.hanji.as_deref() == Some(hanji) && row.canonical_tl == tl)
        .cloned()
        .unwrap_or_else(|| panic!("expected candidate ({hanji}, {tl}), got {candidates:?}"))
}

fn commit_continuous_from(row: &CandidateMessage, is_hanji_first: bool) -> CommitContinuous {
    let roman = if is_hanji_first {
        row.display_text.clone()
    } else {
        row.roman.clone()
    };
    CommitContinuous {
        script: if is_hanji_first {
            CommitScript::Lead as i32
        } else {
            CommitScript::Roman as i32
        },
        roman,
        canonical_text: row.display_text.clone(),
        association_tl: row.canonical_tl.clone(),
        hanji: row.hanji.clone(),
        consumed_bytes: row.consumed_span_end,
        syllable_count: row.syllable_count,
    }
}

fn fetch_and_pick_segment(
    config: &AppConfig,
    hanji: &str,
    tl: &str,
) -> (CandidateMessage, ComposingResponse) {
    let candidates = fetch_candidates(config.clone());
    let row = find_candidate(&candidates, hanji, tl);
    let pick = commit_continuous_from(&row, config.is_hanji_first);
    let resp = composing_with(
        config.clone(),
        composing_request::Method::CommitContinuous(pick),
    );
    (row, resp)
}

fn reset_all_stores(stores: &UserDataStores) {
    let resp = user_data(user_data_request::Method::Reset(ResetUserData {
        frequency: true,
        association: true,
        custom_dictionary: true,
        learned_phrases: true,
    }));
    match resp.payload {
        Some(response::Payload::UserData(_)) => {}
        other => panic!("ResetUserData answered {other:?}"),
    }
    // Flush queued workers so reads observe a clean slate.
    let _ = stores.frequency.all_rows();
    let _ = stores.learned_phrases.all_rows();
    let _ = stores.custom_dictionary.all_rows();
}

fn save_custom_entry(roman: &str, hanji: &str) {
    let resp = user_data(user_data_request::Method::SaveCustomEntry(
        SaveCustomEntry {
            id: None,
            roman: roman.to_owned(),
            hanji: hanji.to_owned(),
        },
    ));
    match resp.payload {
        Some(response::Payload::UserData(_)) => {}
        other => panic!("SaveCustomEntry answered {other:?}"),
    }
}

fn freq_count(stores: &UserDataStores, word: &str, tl: &str) -> i64 {
    stores
        .frequency
        .all_rows()
        .expect("frequency rows")
        .into_iter()
        .find(|row| row.word == word && row.tl == tl)
        .map_or(0, |row| row.count)
}

fn learned_count(stores: &UserDataStores, hanji: &str, tl: &str) -> Option<i64> {
    stores
        .learned_phrases
        .all_rows()
        .expect("learned phrase rows")
        .into_iter()
        .find(|row| row.hanji == hanji && row.canonical_tl == tl)
        .map(|row| row.learn_count)
}

fn has_any_learned(stores: &UserDataStores, hanji: &str) -> bool {
    stores
        .learned_phrases
        .all_rows()
        .expect("learned phrase rows")
        .into_iter()
        .any(|row| row.hanji == hanji)
}

fn nail_tps_an_ne_conversion(cfg: &AppConfig) {
    composing_with(
        cfg.clone(),
        composing_request::Method::Start(Start {
            text: "ㄢˋㄋㆤ ".to_owned(),
        }),
    );
    // Walk may convert `按` + `呢` (caret at end lists `呢`) or `按呢` as one
    // word (caret at end lists `按` as prefix). Step left only if needed so
    // `FetchAtPos` offers the first-syllable `按`.
    let candidates = fetch_candidates(cfg.clone());
    if !candidates
        .iter()
        .any(|c| c.hanji.as_deref() == Some("按") && c.canonical_tl == "án")
    {
        composing_with(
            cfg.clone(),
            composing_request::Method::MoveCaret(MoveCaret { direction: 1 }),
        );
    }
    let (_, first) = fetch_and_pick_segment(cfg, "按", "án");
    assert!(
        first.is_composing,
        "TPS Hanji conversion pick keeps composition open"
    );
    let (_, second) = fetch_and_pick_segment(cfg, "呢", "ne");
    assert!(
        second.is_composing,
        "TPS Hanji conversion second pick keeps composition open until commit"
    );
}

// INVARIANT_LEARNED_PHRASE_COMPETES_NEVER_OVERRIDES (§50)
#[test]
fn composing_learning_deduplicates_against_dictionaries_and_shares_one_gate() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    open_user_data(dir.path());
    let stores = common::user_data_stores();
    let default_cfg = default_tl_config();

    // 1. Reported bug (`an2ne1` -> pick `按`, `呢` separately):
    //    `按呢 / án-ne` already exists in the dictionary (`kautian`), so
    //    nothing goes into `learned_phrases.db`, while `按`, `呢`, and
    //    `按呢 / án-ne` each increment `user_frequency.db`.
    reset_all_stores(stores);
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "an2ne1".to_owned(),
        }),
    );
    let (_, nail_an) = fetch_and_pick_segment(&default_cfg, "按", "án");
    assert_eq!(
        nail_an.commit.map(|c| c.outcome),
        Some(CommitOutcome::Nailed as i32)
    );
    let (_, fin_ne) = fetch_and_pick_segment(&default_cfg, "呢", "ne");
    assert_eq!(
        fin_ne.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert!(!has_any_learned(stores, "按呢"));
    assert_eq!(freq_count(stores, "按", "án"), 1);
    assert_eq!(freq_count(stores, "呢", "ne"), 1);
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 1);

    // Whole-word pick adds to the exact same `("按呢", "án-ne")` counter.
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "an2ne1".to_owned(),
        }),
    );
    let (_, fin_whole) = fetch_and_pick_segment(&default_cfg, "按呢", "án-ne");
    assert_eq!(
        fin_whole.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert!(!has_any_learned(stores, "按呢"));
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 2);

    // Repeat `按`, `呢` separately -> `按呢 / án-ne` reaches 3, components 2.
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "an2ne1".to_owned(),
        }),
    );
    fetch_and_pick_segment(&default_cfg, "按", "án");
    fetch_and_pick_segment(&default_cfg, "呢", "ne");
    assert!(!has_any_learned(stores, "按呢"));
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 3);
    assert_eq!(freq_count(stores, "按", "án"), 2);
    assert_eq!(freq_count(stores, "呢", "ne"), 2);

    // 2. Multi-syllable segment dedup (`tsiu7an2ne1` -> pick `就` then `按呢`):
    //    `nailed::learned_reading` produces space-joined `"tsiū án-ne"` because
    //    `按呢` is multi-syllabic; relaxed match resolves to dictionary
    //    `("就按呢", "tsiū-án-ne")`.
    reset_all_stores(stores);
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "tsiu7an2ne1".to_owned(),
        }),
    );
    fetch_and_pick_segment(&default_cfg, "就", "tsiū");
    let (_, fin_anne) = fetch_and_pick_segment(&default_cfg, "按呢", "án-ne");
    assert_eq!(
        fin_anne.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert!(!has_any_learned(stores, "就按呢"));
    assert_eq!(freq_count(stores, "就按呢", "tsiū-án-ne"), 1);
    assert_eq!(freq_count(stores, "就", "tsiū"), 1);
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 1);

    // 3. Khinsiann dictionary word without typed `--` (`hoo7gua2` -> `予`, `我`):
    //    dictionary holds `("予我", "hōo--guá")` (in `dev`); relaxed match counts
    //    against `hōo--guá` without polluting `learned_phrases.db`.
    reset_all_stores(stores);
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "hoo7gua2".to_owned(),
        }),
    );
    fetch_and_pick_segment(&default_cfg, "予", "hōo");
    let (_, fin_gua) = fetch_and_pick_segment(&default_cfg, "我", "guá");
    assert_eq!(
        fin_gua.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert!(!has_any_learned(stores, "予我"));
    assert_eq!(freq_count(stores, "予我", "hōo--guá"), 1);
    assert_eq!(freq_count(stores, "予", "hōo"), 1);
    assert_eq!(freq_count(stores, "我", "guá"), 1);

    // 4. Explicit typed separator differing from dictionary (`an2--ne1` ->
    //    pick `按` then `--ne1` `呢`): intentional `án--ne` must be learned
    //    and must NOT increment dictionary `án-ne`.
    reset_all_stores(stores);
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "an2--ne1".to_owned(),
        }),
    );
    fetch_and_pick_segment(&default_cfg, "按", "án");
    let (_, fin_explicit) = fetch_and_pick_segment(&default_cfg, "呢", "ne");
    assert_eq!(
        fin_explicit.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert_eq!(learned_count(stores, "按呢", "án--ne"), Some(1));
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 0);
    assert_eq!(freq_count(stores, "按呢", "án--ne"), 0);

    // 5. Disabled dictionary sources (`kautian`, `itaigi`, `taihoa` off):
    //    `按呢 / án-ne` is absent from every enabled source, so composing `按`
    //    + `呢` learns into `learned_phrases.db` instead of deduplicating
    //    against disabled dictionaries.
    reset_all_stores(stores);
    let mut no_anne_toggles = default_source_toggles();
    no_anne_toggles.kautian = false;
    no_anne_toggles.itaigi = false;
    no_anne_toggles.taihoa = false;
    let no_anne_cfg = AppConfig {
        dictionary_sources: Some(no_anne_toggles),
        ..tl_config(false)
    };
    composing_with(
        no_anne_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "an2ne1".to_owned(),
        }),
    );
    assert!(
        !fetch_candidates(no_anne_cfg.clone())
            .iter()
            .any(|row| row.hanji.as_deref() == Some("按呢")),
        "按呢 is absent when kautian/itaigi/taihoa are off"
    );
    composing_with(
        no_anne_cfg.clone(),
        composing_request::Method::CommitContinuous(CommitContinuous {
            script: CommitScript::Roman as i32,
            roman: "án".to_owned(),
            canonical_text: "按".to_owned(),
            association_tl: "án".to_owned(),
            hanji: Some("按".to_owned()),
            consumed_bytes: 3,
            syllable_count: 1,
        }),
    );
    let fin_disabled = composing_with(
        no_anne_cfg,
        composing_request::Method::CommitContinuous(CommitContinuous {
            script: CommitScript::Roman as i32,
            roman: "ne".to_owned(),
            canonical_text: "呢".to_owned(),
            association_tl: "ne".to_owned(),
            hanji: Some("呢".to_owned()),
            consumed_bytes: 3,
            syllable_count: 1,
        }),
    );
    assert_eq!(
        fin_disabled.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert_eq!(learned_count(stores, "按呢", "án ne"), Some(1));
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 0);
    assert_eq!(freq_count(stores, "按呢", "án ne"), 0);

    // 6. Custom dictionary deduplication (`("陳三", "Tân-Sann")`):
    //    enabled custom entry absorbs `陳` + `三` as frequency under its
    //    canonical TL `tân-sann`; disabling custom dictionary learns `陳三`.
    reset_all_stores(stores);
    save_custom_entry("Tân-Sann", "陳三");
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "tan5sann1".to_owned(),
        }),
    );
    fetch_and_pick_segment(&default_cfg, "陳", "tân");
    let (_, fin_custom_on) = fetch_and_pick_segment(&default_cfg, "三", "sann");
    assert_eq!(
        fin_custom_on.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert!(!has_any_learned(stores, "陳三"));
    assert_eq!(freq_count(stores, "陳三", "tân-sann"), 1);
    assert_eq!(freq_count(stores, "陳", "tân"), 1);
    assert_eq!(freq_count(stores, "三", "sann"), 1);

    let custom_off_cfg = AppConfig {
        custom_dictionary_disabled: true,
        ..default_cfg.clone()
    };
    composing_with(
        custom_off_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "tan5sann1".to_owned(),
        }),
    );
    fetch_and_pick_segment(&custom_off_cfg, "陳", "tân");
    let (_, fin_custom_off) = fetch_and_pick_segment(&custom_off_cfg, "三", "sann");
    assert_eq!(
        fin_custom_off.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert_eq!(learned_count(stores, "陳三", "tân sann"), Some(1));
    assert_eq!(freq_count(stores, "陳三", "tân-sann"), 1);

    // 6b. #1461: the same spelling reaches the saved TL reading and the
    // bundled POJ reading. A pick must count under the corresponding TL.
    reset_all_stores(stores);
    save_custom_entry("peng", "冰");
    for (mode, typed, tl) in [
        ("tl", "peng", "peng"),
        ("tl", "peng1", "peng"),
        ("poj", "peng", "ping"),
    ] {
        let cfg = AppConfig {
            input_mode: mode.to_owned(),
            is_hanji_first: true,
            ..default_cfg.clone()
        };
        for ch in typed.chars() {
            composing_with(
                cfg.clone(),
                composing_request::Method::Append(protos::engine::Append {
                    char: ch.to_string(),
                }),
            );
        }
        let (row, picked) = fetch_and_pick_segment(&cfg, "冰", tl);
        assert_eq!(row.consumed_span_end as usize, typed.len());
        let commit = picked.commit.expect("a pick");
        assert_eq!(commit.outcome, CommitOutcome::Finalized as i32);
        assert_eq!(commit.document_text, "冰");
    }
    assert_eq!(freq_count(stores, "冰", "peng"), 2);
    assert_eq!(freq_count(stores, "冰", "ping"), 1);
    assert!(!has_any_learned(stores, "冰"));

    // 7a. `CommitAsShown` (TPS Hanji conversion) shares the write gate.
    reset_all_stores(stores);
    let tps_cfg = tps_converting_config();
    nail_tps_an_ne_conversion(&tps_cfg);
    let shown_fin = composing_with(
        tps_cfg.clone(),
        composing_request::Method::CommitAsShown(Default::default()),
    );
    assert_eq!(
        shown_fin.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert!(!has_any_learned(stores, "按呢"));
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 1);
    assert_eq!(freq_count(stores, "按", "án"), 1);
    assert_eq!(freq_count(stores, "呢", "ne"), 1);

    // 7b. `ConfirmCompositionThenInsert` (candidate-finalizing sub-branch).
    reset_all_stores(stores);
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "an2ne1".to_owned(),
        }),
    );
    fetch_and_pick_segment(&default_cfg, "按", "án");
    let ne_row = find_candidate(&fetch_candidates(default_cfg.clone()), "呢", "ne");
    let confirm_fin = composing_with(
        default_cfg.clone(),
        composing_request::Method::ConfirmCompositionThenInsert(ConfirmCompositionThenInsert {
            candidate: Some(commit_continuous_from(&ne_row, default_cfg.is_hanji_first)),
            text: "?".to_owned(),
        }),
    );
    assert_eq!(
        confirm_fin.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert!(!has_any_learned(stores, "按呢"));
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 1);
    assert_eq!(freq_count(stores, "按", "án"), 1);
    assert_eq!(freq_count(stores, "呢", "ne"), 1);

    // 7c. `ConfirmCompositionThenInsert` (TPS all-nailed sub-branch).
    reset_all_stores(stores);
    nail_tps_an_ne_conversion(&tps_cfg);
    let tps_confirm_fin = composing_with(
        tps_cfg,
        composing_request::Method::ConfirmCompositionThenInsert(ConfirmCompositionThenInsert {
            candidate: None,
            text: "？".to_owned(),
        }),
    );
    assert_eq!(
        tps_confirm_fin.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert!(!has_any_learned(stores, "按呢"));
    assert_eq!(freq_count(stores, "按呢", "án-ne"), 1);
    assert_eq!(freq_count(stores, "按", "án"), 1);
    assert_eq!(freq_count(stores, "呢", "ne"), 1);

    // 8. Genuinely new phrase (`ki3khi2lai5` -> pick `記` + `起來` with default
    //    sources where `taijit` is off): learns `記起來 / kì khí-lâi` without
    //    recording a whole-phrase pick count (§50 never-overrides rule), while
    //    counting individual segment picks.
    reset_all_stores(stores);
    composing_with(
        default_cfg.clone(),
        composing_request::Method::Start(Start {
            text: "ki3khi2lai5".to_owned(),
        }),
    );
    fetch_and_pick_segment(&default_cfg, "記", "kì");
    let (_, fin_new) = fetch_and_pick_segment(&default_cfg, "起來", "khí-lâi");
    assert_eq!(
        fin_new.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert_eq!(learned_count(stores, "記起來", "kì khí-lâi"), Some(1));
    assert_eq!(freq_count(stores, "記起來", "kì khí-lâi"), 0);
    assert_eq!(freq_count(stores, "記", "kì"), 1);
    assert_eq!(freq_count(stores, "起來", "khí-lâi"), 1);
}
