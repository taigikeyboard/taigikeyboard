//! End-to-end abbreviation learning through `dispatch` with real SQLite
//! stores and the production lexicon (§28, §46) under uncapped Step 4c:
//! - picking 放風聲 through `p-h-s` lifts it to slot 0 on bare `phs` under
//!   both `FetchAtPos` and `dispatch::explain_composition`;
//! - picking a deep 3-syllable word past the old 30-row cap (`百分數`
//!   under all-sources `phs`) via `p-h-s` lifts it to slot 0 on bare `phs`;
//! - reading-only picks (`abbrev_count == 0`) of another deep entry
//!   (`保險絲`) keep it at its cold-start position on bare `phs`;
//! - with Hàn-Lô lām (`han_lo_mixed = true`) on `ksl`, roman twins push
//!   Step 4c past `PARTIAL_PREFIX_OUTPUT_CAP`, and picking `kim-sia̍h-liû`
//!   via abbreviation lifts it to slot 0 in both `FetchAtPos` and
//!   `dispatch::explain_composition`.
//!
//! Own process: the user-data handle is process-wide.
#![cfg(feature = "user-data")]

mod common;

use common::{open_user_data, production_lexicon_ready, roundtrip};
use protos::engine::{
    composing_request, next_word_request, request, response, AppConfig, CandidateDisplayMode,
    CandidateMessage, CommitContinuous, CommitOutcome, CommitScript, DecisionInput,
    DictionarySourceToggles, FetchAtPos, KautianSubcollectionToggles, NextWordRequest, Reset,
    ResetAll, Start,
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

fn fresh_tl_config(default_sources: bool) -> AppConfig {
    AppConfig {
        input_mode: "tl".to_owned(),
        is_hanji_first: true,
        candidate_display_mode: CandidateDisplayMode::SideBySide as i32,
        dictionary_sources: default_sources.then(default_source_toggles),
        ..AppConfig::default()
    }
}

fn composing(
    cfg: &AppConfig,
    generation: u64,
    method: composing_request::Method,
) -> protos::engine::ComposingResponse {
    common::composing(cfg.clone(), generation, method, None)
}

fn listed(cfg: &AppConfig, generation: u64, raw: &str, now_ms: i64) -> Vec<CandidateMessage> {
    composing(
        cfg,
        generation,
        composing_request::Method::Reset(Reset::default()),
    );
    composing(
        cfg,
        generation,
        composing_request::Method::Start(Start {
            text: raw.to_owned(),
        }),
    );
    composing(
        cfg,
        generation,
        composing_request::Method::FetchAtPos(FetchAtPos {
            now_ms,
            literal_roman_candidate_disabled: true,
        }),
    )
    .continuous
    .expect("continuous list")
    .candidates
}

fn explained_candidates(cfg: &AppConfig, generation: u64, now_ms: i64) -> Vec<serde_json::Value> {
    let json = dispatch::explain_composition(cfg, generation, now_ms, true)
        .expect("a composition is open");
    let view: serde_json::Value = serde_json::from_str(&json).unwrap();
    view["candidates"].as_array().unwrap().clone()
}

fn explained_hanji(cfg: &AppConfig, generation: u64, now_ms: i64) -> Vec<String> {
    explained_candidates(cfg, generation, now_ms)
        .into_iter()
        .filter_map(|row| row["hanji"].as_str().map(str::to_owned))
        .collect()
}

fn pick_whole_buffer(cfg: &AppConfig, generation: u64, row: &CandidateMessage) {
    let committed = composing(
        cfg,
        generation,
        composing_request::Method::CommitContinuous(CommitContinuous {
            canonical_text: row.display_text.clone(),
            association_tl: row.canonical_tl.clone(),
            hanji: row.hanji.clone(),
            consumed_bytes: row.consumed_span_end,
            syllable_count: row.syllable_count,
            script: CommitScript::Lead as i32,
            roman: row.roman.clone(),
            listing_token: None,
        }),
    );
    assert_eq!(
        committed.commit.map(|commit| commit.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
}

fn counts(stores: &UserDataStores, word: &str, tl: &str) -> Option<(i64, i64)> {
    stores
        .frequency
        .all_rows()?
        .into_iter()
        .find(|row| row.word == word && row.tl == tl)
        .map(|row| (row.count, row.abbrev_count))
}

fn reset_nextword(cfg: &AppConfig, now_ms: i64) {
    let resp = roundtrip(
        cfg.clone(),
        0,
        request::Payload::Nextword(NextWordRequest {
            method: Some(next_word_request::Method::ResetAll(ResetAll {
                input: Some(DecisionInput { now_ms }),
            })),
        }),
    );
    assert!(matches!(resp.payload, Some(response::Payload::Nextword(_))));
}

#[test]
fn abbreviation_picks_lift_deep_targets_in_fetch_and_explain() {
    if !production_lexicon_ready() {
        eprintln!("production artifacts absent — run `make dict`; skipping.");
        return;
    }
    let directory = tempfile::tempdir().unwrap();
    open_user_data(directory.path());
    let stores = common::user_data_stores();

    // Scenario 1: Default fresh-install sources — picking 放風聲 via `p-h-s`
    // promotes it to slot 0 on bare `phs`, and `explain_composition` agrees.
    let default_cfg = fresh_tl_config(true);
    let now_ms = userdata::unix_millis_now() + 1_000;
    let phs_cold = listed(&default_cfg, 1, "phs", now_ms);
    let pang_cold_pos = phs_cold
        .iter()
        .position(|c| c.hanji.as_deref() == Some("放風聲"))
        .unwrap_or_else(|| panic!("default bare `phs` missing 放風聲: {phs_cold:?}"));
    let phok_cold_pos = phs_cold
        .iter()
        .position(|c| c.hanji.as_deref() == Some("博士"))
        .unwrap_or_else(|| panic!("default bare `phs` missing 博士: {phs_cold:?}"));
    assert!(phok_cold_pos < pang_cold_pos, "{phs_cold:?}");

    let p_h_s = listed(&default_cfg, 2, "p-h-s", now_ms);
    let pang_row = p_h_s
        .iter()
        .find(|c| c.hanji.as_deref() == Some("放風聲") && c.canonical_tl == "pàng-hong-siann")
        .unwrap_or_else(|| panic!("`p-h-s` missing 放風聲: {p_h_s:?}"));
    pick_whole_buffer(&default_cfg, 2, pang_row);
    assert_eq!(counts(stores, "放風聲", "pàng-hong-siann"), Some((1, 1)));

    let now_ms = userdata::unix_millis_now() + 1_000;
    let phs_after = listed(&default_cfg, 3, "phs", now_ms);
    assert_eq!(
        phs_after
            .first()
            .map(|c| (c.hanji.as_deref(), c.canonical_tl.as_str())),
        Some((Some("放風聲"), "pàng-hong-siann")),
        "picking 放風聲 via `p-h-s` must lift it to slot 0 on bare `phs`: {phs_after:?}"
    );
    assert_eq!(
        explained_hanji(&default_cfg, 3, now_ms)
            .first()
            .map(String::as_str),
        Some("放風聲"),
        "explain_composition must agree with FetchAtPos"
    );

    stores.frequency.delete_all().unwrap();
    assert!(stores.frequency.all_rows().unwrap().is_empty());
    reset_nextword(&default_cfg, now_ms);

    // Scenario 2: All sources (uncapped) — `phs_all_cold` exceeds
    // `PARTIAL_PREFIX_OUTPUT_CAP`, and 百分數 and 保險絲 are both present
    // cold-start below slot 0; picking 百分數 via `p-h-s` lifts it to slot 0,
    // while a reading-only pick of 保險絲 leaves 保險絲 unlifted below 百分數.
    let all_cfg = fresh_tl_config(false);
    let now_ms = userdata::unix_millis_now() + 1_000;
    let phs_all_cold = listed(&all_cfg, 4, "phs", now_ms);
    assert!(
        phs_all_cold.len() > lexicon::PARTIAL_PREFIX_OUTPUT_CAP,
        "expected uncapped all-sources `phs` > {}, got {}: {phs_all_cold:?}",
        lexicon::PARTIAL_PREFIX_OUTPUT_CAP,
        phs_all_cold.len()
    );
    let pah_cold_pos = phs_all_cold
        .iter()
        .position(|c| c.hanji.as_deref() == Some("百分數"))
        .unwrap_or_else(|| panic!("all-sources bare `phs` missing 百分數: {phs_all_cold:?}"));
    assert!(
        pah_cold_pos > 0,
        "百分數 must not start at slot 0 cold-start: {phs_all_cold:?}"
    );
    let po_cold_pos = phs_all_cold
        .iter()
        .position(|c| c.hanji.as_deref() == Some("保險絲"))
        .unwrap_or_else(|| panic!("all-sources bare `phs` missing 保險絲: {phs_all_cold:?}"));
    assert!(
        po_cold_pos > 0,
        "保險絲 must not start at slot 0 cold-start: {phs_all_cold:?}"
    );

    let p_h_s_check = listed(&all_cfg, 5, "p-h-s", now_ms);
    assert!(
        p_h_s_check
            .iter()
            .any(|c| c.hanji.as_deref() == Some("保險絲") && c.canonical_tl == "pó-hiám-si"),
        "`p-h-s` must list 保險絲: {p_h_s_check:?}"
    );

    // Negative control: reading-only pick (`abbrev_count == 0`).
    stores.frequency.record("保險絲", "pó-hiám-si");
    assert_eq!(counts(stores, "保險絲", "pó-hiám-si"), Some((1, 0)));
    let phs_reading_only = listed(&all_cfg, 6, "phs", userdata::unix_millis_now() + 1_000);
    let po_after_reading_pos = phs_reading_only
        .iter()
        .position(|c| c.hanji.as_deref() == Some("保險絲"))
        .unwrap_or_else(|| panic!("bare `phs` missing 保險絲: {phs_reading_only:?}"));
    assert_eq!(
        po_after_reading_pos, po_cold_pos,
        "reading-only pick must not lift 保險絲 on bare `phs`: {phs_reading_only:?}"
    );

    // Abbreviation pick (`abbrev_count == 1`): fetch `p-h-s` and
    // immediately pick 百分數 on that active listing/generation.
    let p_h_s_all = listed(&all_cfg, 7, "p-h-s", userdata::unix_millis_now() + 1_000);
    let pah_row = p_h_s_all
        .iter()
        .find(|c| c.hanji.as_deref() == Some("百分數") && c.canonical_tl == "pah-hun-sòo")
        .unwrap_or_else(|| panic!("`p-h-s` missing 百分數: {p_h_s_all:?}"));
    pick_whole_buffer(&all_cfg, 7, pah_row);
    assert_eq!(counts(stores, "百分數", "pah-hun-sòo"), Some((1, 1)));

    let now_ms = userdata::unix_millis_now() + 1_000;
    let phs_all_after = listed(&all_cfg, 8, "phs", now_ms);
    assert_eq!(
        phs_all_after
            .first()
            .map(|c| (c.hanji.as_deref(), c.canonical_tl.as_str())),
        Some((Some("百分數"), "pah-hun-sòo")),
        "picking 百分數 via `p-h-s` must lift it to slot 0 on bare `phs`: {phs_all_after:?}"
    );
    let po_after_pos = phs_all_after
        .iter()
        .position(|c| c.hanji.as_deref() == Some("保險絲"))
        .unwrap_or_else(|| panic!("bare `phs` missing 保險絲: {phs_all_after:?}"));
    assert!(
        po_after_pos > 0,
        "reading-only 保險絲 must stay below lifted 百分數: {phs_all_after:?}"
    );
    assert_eq!(
        explained_hanji(&all_cfg, 8, now_ms)
            .first()
            .map(String::as_str),
        Some("百分數"),
        "explain_composition must agree with FetchAtPos"
    );

    stores.frequency.delete_all().unwrap();
    assert!(stores.frequency.all_rows().unwrap().is_empty());
    reset_nextword(&all_cfg, now_ms);

    // Scenario 3: Hàn-Lô lām roman twins on `ksl` (uncapped):
    // `ksl_hanlo_cold` exceeds `PARTIAL_PREFIX_OUTPUT_CAP`, `kim-sia̍h-liû` is present
    // cold-start below slot 0, and recording `abbrev_count > 0` lifts it to
    // slot 0 in both `FetchAtPos` and `explain_composition`.
    let han_lo_cfg = AppConfig {
        han_lo_mixed: true,
        ..fresh_tl_config(false)
    };
    let ksl_hanlo_cold = listed(&han_lo_cfg, 9, "ksl", userdata::unix_millis_now() + 1_000);
    assert!(ksl_hanlo_cold.len() > lexicon::PARTIAL_PREFIX_OUTPUT_CAP);
    let ksl_cold_pos = ksl_hanlo_cold
        .iter()
        .position(|c| c.hanji.is_none() && c.canonical_tl == "kim-sia̍h-liû")
        .unwrap_or_else(|| {
            panic!("`ksl` under Hàn-Lô lām missing roman twin `kim-sia̍h-liû`: {ksl_hanlo_cold:?}")
        });
    assert!(
        ksl_cold_pos > 0,
        "roman twin `kim-sia̍h-liû` must not start at slot 0 cold-start: {ksl_hanlo_cold:?}"
    );

    stores
        .frequency
        .record_abbreviation("kim-sia̍h-liû", "kim-sia̍h-liû");
    assert_eq!(counts(stores, "kim-sia̍h-liû", "kim-sia̍h-liû"), Some((1, 1)));

    let now_ms = userdata::unix_millis_now() + 1_000;
    let ksl_hanlo_after = listed(&han_lo_cfg, 10, "ksl", now_ms);
    assert_eq!(
        ksl_hanlo_after
            .first()
            .map(|c| (c.hanji.as_deref(), c.canonical_tl.as_str())),
        Some((None, "kim-sia̍h-liû")),
        "picked roman twin `kim-sia̍h-liû` must lift to slot 0 on `ksl` under Hàn-Lô lām: {ksl_hanlo_after:?}"
    );
    let explained = explained_candidates(&han_lo_cfg, 10, now_ms);
    assert_eq!(
        explained.first().and_then(|row| row["roman"].as_str()),
        Some("kim-sia̍h-liû"),
        "explain_composition must agree with FetchAtPos under Hàn-Lô lām twin overflow"
    );
    assert!(
        explained.first().is_some_and(|row| row["hanji"].is_null()),
        "slot 0 must remain the roman twin: {explained:?}"
    );
}
