//! `AppConfig.learning_paused` write gate across composing learning
//! (`frequency`, `learned_phrases`, `record_usage`) and next-word
//! associations while preserving reads and preventing cross-boundary bigrams
//! when learning resumes (#1357).
//! Its own process: the user-data handle is process-wide.
#![cfg(feature = "user-data")]

mod common;

use common::{open_user_data, tl_config};

use protos::engine::{
    composing_request, next_word_request, next_word_response, request, response, AppConfig,
    CommitAsShown, CommitContinuous, CommitOutcome, CommitPrediction, CommitScript,
    ComposingRequest, ComposingResponse, ConfirmCompositionThenInsert, DecisionInput,
    DictionarySourceToggles, FetchAtPos, HanjiConversion, MoveCaret, NextWordContext,
    NextWordRequest, PredictNext, Response, Start, WordSelected,
};
use userdata::{AssociationPair, JournalMode, UserDataPaths, UserDataStores};

fn paused_config(swapped: bool) -> AppConfig {
    AppConfig {
        learning_paused: true,
        ..tl_config(swapped)
    }
}

fn roundtrip(config: AppConfig, generation: u64, payload: request::Payload) -> Response {
    common::roundtrip(config, generation, payload)
}

fn composing(
    config: AppConfig,
    generation: u64,
    method: composing_request::Method,
    next_word_context: Option<NextWordContext>,
) -> ComposingResponse {
    let response = roundtrip(
        config,
        generation,
        request::Payload::Composing(ComposingRequest {
            next_word_context,
            host_cursor: None,
            method: Some(method),
        }),
    );
    match response.payload {
        Some(response::Payload::Composing(composing)) => composing,
        other => panic!("composing answered {other:?}"),
    }
}

fn commit_continuous_payload(
    hanji: &str,
    tl: &str,
    consumed_bytes: u32,
    syllable_count: u32,
) -> CommitContinuous {
    CommitContinuous {
        script: CommitScript::Lead as i32,
        roman: tl.to_owned(),
        canonical_text: hanji.to_owned(),
        association_tl: tl.to_owned(),
        hanji: Some(hanji.to_owned()),
        consumed_bytes,
        syllable_count,
        listing_token: None,
    }
}

fn commit_continuous(
    hanji: &str,
    tl: &str,
    consumed_bytes: u32,
    syllable_count: u32,
) -> composing_request::Method {
    composing_request::Method::CommitContinuous(commit_continuous_payload(
        hanji,
        tl,
        consumed_bytes,
        syllable_count,
    ))
}

fn tps_converting_config(learning_paused: bool) -> AppConfig {
    AppConfig {
        input_mode: "tps".to_owned(),
        hanji_conversion: Some(HanjiConversion {}),
        learning_paused,
        ..AppConfig::default()
    }
}

fn word_selected(
    config: AppConfig,
    text: &str,
    roman: &str,
    now_ms: i64,
    trigger_prediction: bool,
) -> Option<u64> {
    let response = roundtrip(
        config,
        0,
        request::Payload::Nextword(NextWordRequest {
            method: Some(next_word_request::Method::WordSelected(WordSelected {
                text: text.to_owned(),
                roman: roman.to_owned(),
                require_roman_mode: false,
                trigger_prediction,
                input: Some(DecisionInput { now_ms }),
                preceding: Vec::new(),
                learning_paused: false,
            })),
        }),
    );
    match response.payload {
        Some(response::Payload::Nextword(nextword)) => match nextword.result {
            Some(next_word_response::Result::Decide(decided)) => decided
                .effects
                .into_iter()
                .find_map(|effect| match effect.kind {
                    Some(protos::engine::next_word_effect::Kind::QueryPredictions(q)) => {
                        Some(q.generation)
                    }
                    _ => None,
                }),
            other => panic!("expected a decision, got {other:?}"),
        },
        other => panic!("expected a nextword payload, got {other:?}"),
    }
}

fn frequency_count(stores: &UserDataStores, word: &str) -> Option<i64> {
    stores
        .frequency
        .all_rows()?
        .into_iter()
        .find(|row| row.word == word)
        .map(|row| row.count)
}

fn learn_count(stores: &UserDataStores, hanji: &str) -> Option<i64> {
    stores
        .learned_phrases
        .all_rows()?
        .into_iter()
        .find(|row| row.hanji == hanji)
        .map(|row| row.learn_count)
}

fn has_pair(stores: &UserDataStores, previous: &str, next: &str) -> bool {
    stores
        .association
        .all_rows()
        .expect("association rows")
        .iter()
        .any(|row| row.pair.previous == previous && row.pair.next == next)
}

// INVARIANT_learning_pause_write_gate (behavioral-invariants.md §66)
#[test]
fn learning_pause_suppresses_all_writes_while_preserving_reads_and_resume_boundary() {
    let directory = tempfile::tempdir().unwrap();
    let paths = UserDataPaths::in_directory(directory.path());

    // Seed one frequency row, one learned phrase, and one association pair.
    {
        let stores = UserDataStores::at(paths.clone(), JournalMode::Delete);
        stores.open_blocking();
        stores
            .learned_phrases
            .learn_phrase("做進出口", "tsò tsìn-tshut-kháu");
        stores.frequency.record("做進出口", "tsò tsìn-tshut-kháu");
        stores.association.record(&[AssociationPair {
            previous: "食".to_owned(),
            previous_tl: "tsia̍h".to_owned(),
            next: "飯".to_owned(),
            next_tl: "pn̄g".to_owned(),
        }]);
        stores.learned_phrases.all_rows();
        stores.frequency.all_rows();
        stores.association.all_rows();
    }

    open_user_data(directory.path());
    let stores = common::user_data_stores();
    let seeded_learn_count = learn_count(stores, "做進出口").expect("seeded phrase");
    let seeded_freq_count = frequency_count(stores, "做進出口").expect("seeded frequency");

    // --- Paused: all adaptive learning writes are suppressed ---
    let paused = paused_config(true);

    // 1. Multi-segment CommitContinuous (new phrase not in dictionary + frequency + NextWordContext handshake).
    composing(
        paused.clone(),
        1,
        composing_request::Method::Start(Start {
            text: "tshikbosu".to_owned(),
        }),
        None,
    );
    composing(
        paused.clone(),
        1,
        commit_continuous("測", "tshik", 5, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 10_000,
        }),
    );
    let finalized = composing(
        paused.clone(),
        1,
        commit_continuous("無詞", "bô-sû", 4, 2),
        Some(NextWordContext {
            generation: 0,
            now_ms: 11_000,
        }),
    );
    assert_eq!(
        finalized.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );

    // 2. Picking the seeded phrase does not increment its count or learn_count.
    composing(
        paused.clone(),
        2,
        composing_request::Method::Start(Start {
            text: "tsotsintshutkhau".to_owned(),
        }),
        None,
    );
    composing(
        paused.clone(),
        2,
        commit_continuous("做進出口", "tsò tsìn-tshut-kháu", 16, 4),
        Some(NextWordContext {
            generation: 0,
            now_ms: 12_000,
        }),
    );

    // 3. CommitPrediction does not record frequency or touch learned phrase.
    composing(
        paused.clone(),
        3,
        composing_request::Method::CommitPrediction(CommitPrediction {
            script: CommitScript::Lead as i32,
            roman: "tsò tsìn-tshut-kháu".to_owned(),
            hanji: "做進出口".to_owned(),
            canonical_tl: "tsò tsìn-tshut-kháu".to_owned(),
            canonical_text: "做進出口".to_owned(),
        }),
        None,
    );

    // 4. Direct WordSelected does not record associations.
    word_selected(paused.clone(), "買", "bé", 13_000, false);
    let live_gen = word_selected(paused.clone(), "菜", "tshài", 14_000, true)
        .expect("trigger_prediction returns current nextword generation");

    assert_eq!(learn_count(stores, "測無詞"), None);
    assert_eq!(frequency_count(stores, "測"), None);
    assert_eq!(frequency_count(stores, "無詞"), None);
    assert_eq!(learn_count(stores, "做進出口"), Some(seeded_learn_count));
    assert_eq!(frequency_count(stores, "做進出口"), Some(seeded_freq_count));
    assert!(!has_pair(stores, "測", "無詞"));
    assert!(!has_pair(stores, "買", "菜"));
    assert!(!has_pair(stores, "做進出口", "買"));

    // --- Reads still work while paused ---
    let now_ms = i64::try_from(userdata::unix_seconds_now() * 1000).expect("epoch-ms fits i64");
    let predict_resp = roundtrip(
        paused.clone(),
        0,
        request::Payload::Nextword(NextWordRequest {
            method: Some(next_word_request::Method::PredictNext(PredictNext {
                word: "食".to_owned(),
                roman: "tsia̍h".to_owned(),
                toggles: Some(DictionarySourceToggles::default()),
                query_generation: live_gen,
                now_ms,
                limit: 10,
            })),
        }),
    );
    let Some(response::Payload::Nextword(nw)) = predict_resp.payload else {
        panic!("expected Nextword payload");
    };
    let Some(next_word_response::Result::Filter(filter)) = nw.result else {
        panic!("expected Filter result");
    };
    assert!(
        filter.predictions.iter().any(|p| p.hanji == "飯"),
        "seeded association must remain readable while paused: {:?}",
        filter.predictions
    );

    if common::production_lexicon_ready() {
        composing(
            paused.clone(),
            4,
            composing_request::Method::Start(Start {
                text: "tsotsintshutkhau".to_owned(),
            }),
            None,
        );
        let fetched = composing(
            paused,
            4,
            composing_request::Method::FetchAtPos(FetchAtPos {
                now_ms,
                literal_roman_candidate_disabled: true,
            }),
            None,
        );
        assert!(
            fetched
                .continuous
                .expect("FetchAtPos returns continuous response")
                .candidates
                .iter()
                .any(|c| c.hanji.as_deref() == Some("做進出口")),
            "seeded learned phrase must remain readable in FetchAtPos while paused"
        );
    }

    // --- Resumed: no leaked paused->resumed bigram, new learning resumes ---
    let active = tl_config(true);

    // Within 10s of paused word `菜` (t=14_000): `茶` records frequency, NOT (`菜` -> `茶`).
    composing(
        active.clone(),
        5,
        composing_request::Method::Start(Start {
            text: "te".to_owned(),
        }),
        None,
    );
    composing(
        active.clone(),
        5,
        commit_continuous("茶", "tê", 2, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 15_000,
        }),
    );
    assert_eq!(frequency_count(stores, "茶"), Some(1));
    assert!(!has_pair(stores, "菜", "茶"));

    // Subsequent active word `葉` links (`茶` -> `葉`).
    composing(
        active.clone(),
        6,
        composing_request::Method::Start(Start {
            text: "hioh".to_owned(),
        }),
        None,
    );
    composing(
        active.clone(),
        6,
        commit_continuous("葉", "hio̍h", 4, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 16_000,
        }),
    );
    assert_eq!(frequency_count(stores, "葉"), Some(1));
    assert!(has_pair(stores, "茶", "葉"));

    // Mid-composition pause -> resume (CommitContinuous): a segment picked
    // while paused must not teach a phrase or link into any association pair.
    let paused = paused_config(true);
    composing(
        active.clone(),
        8,
        composing_request::Method::Start(Start {
            text: "kah".to_owned(),
        }),
        None,
    );
    composing(
        active.clone(),
        8,
        commit_continuous("甲", "kah", 3, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 20_000,
        }),
    );
    composing(
        paused.clone(),
        9,
        composing_request::Method::Start(Start {
            text: "tshikbosu".to_owned(),
        }),
        None,
    );
    composing(
        paused.clone(),
        9,
        commit_continuous("測", "tshik", 5, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 21_000,
        }),
    );
    composing(
        active.clone(),
        9,
        commit_continuous("無詞", "bô-sû", 4, 2),
        Some(NextWordContext {
            generation: 0,
            now_ms: 22_000,
        }),
    );
    assert_eq!(learn_count(stores, "測無詞"), None);
    assert_eq!(frequency_count(stores, "測"), None);
    assert_eq!(frequency_count(stores, "無詞"), Some(1));
    assert!(!has_pair(stores, "甲", "測"));
    assert!(!has_pair(stores, "測", "無詞"));

    // Paused ConfirmCompositionThenInsert writes no phrase, frequency, or pair.
    composing(
        paused.clone(),
        10,
        composing_request::Method::Start(Start {
            text: "tshikbosu".to_owned(),
        }),
        None,
    );
    composing(
        paused.clone(),
        10,
        commit_continuous("測", "tshik", 5, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 23_000,
        }),
    );
    composing(
        paused.clone(),
        10,
        composing_request::Method::ConfirmCompositionThenInsert(ConfirmCompositionThenInsert {
            candidate: Some(commit_continuous_payload("無詞", "bô-sû", 4, 2)),
            text: "，".to_owned(),
        }),
        Some(NextWordContext {
            generation: 0,
            now_ms: 23_500,
        }),
    );
    assert_eq!(learn_count(stores, "測無詞"), None);
    assert_eq!(frequency_count(stores, "測"), None);
    assert_eq!(frequency_count(stores, "無詞"), Some(1));
    assert!(!has_pair(stores, "測", "無詞"));

    // Mid-composition pause -> resume (ConfirmCompositionThenInsert).
    composing(
        paused.clone(),
        11,
        composing_request::Method::Start(Start {
            text: "pahsu".to_owned(),
        }),
        None,
    );
    composing(
        paused.clone(),
        11,
        commit_continuous("拍", "pah", 3, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 24_000,
        }),
    );
    composing(
        active.clone(),
        11,
        composing_request::Method::ConfirmCompositionThenInsert(ConfirmCompositionThenInsert {
            candidate: Some(commit_continuous_payload("詞", "sû", 2, 1)),
            text: "。".to_owned(),
        }),
        Some(NextWordContext {
            generation: 0,
            now_ms: 24_500,
        }),
    );
    assert_eq!(learn_count(stores, "拍詞"), None);
    assert_eq!(frequency_count(stores, "拍"), None);
    assert!(!has_pair(stores, "拍", "詞"));

    // Paused CommitAsShown (TPS Hanji conversion).
    let tps_paused = tps_converting_config(true);
    let tps_active = tps_converting_config(false);
    composing(
        tps_paused.clone(),
        12,
        composing_request::Method::Start(Start {
            text: "ㄘㄧㆵ".to_owned(),
        }),
        None,
    );
    composing(
        tps_paused.clone(),
        12,
        composing_request::Method::MoveCaret(MoveCaret { direction: 3 }),
        None,
    );
    let tps_first = composing(
        tps_paused.clone(),
        12,
        commit_continuous("測", "tshik", "ㄘㄧㆵ".len() as u32, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 25_100,
        }),
    );
    assert!(
        tps_first.is_composing,
        "TPS Hanji conversion pick keeps composition open"
    );
    composing(
        tps_paused.clone(),
        12,
        composing_request::Method::Append(protos::engine::Append {
            r#char: "ㄅㄛ".to_owned(),
        }),
        None,
    );
    let tps_second = composing(
        tps_paused.clone(),
        12,
        commit_continuous("無", "bô", "ㄅㄛ".len() as u32, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 25_200,
        }),
    );
    assert!(
        tps_second.is_composing,
        "TPS Hanji conversion pick keeps composition open"
    );
    let shown_paused = composing(
        tps_paused.clone(),
        12,
        composing_request::Method::CommitAsShown(CommitAsShown {}),
        Some(NextWordContext {
            generation: 0,
            now_ms: 25_300,
        }),
    );
    assert_eq!(
        shown_paused.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    assert_eq!(learn_count(stores, "測無"), None);
    assert_eq!(frequency_count(stores, "測"), None);
    assert_eq!(frequency_count(stores, "無"), None);
    assert!(!has_pair(stores, "測", "無"));

    // All-nailed paused -> resumed CommitAsShown keeps both phrase and
    // cross-boundary association suppressed.
    composing(
        tps_paused.clone(),
        13,
        composing_request::Method::Start(Start {
            text: "ㄘㄧㆵ".to_owned(),
        }),
        None,
    );
    composing(
        tps_paused.clone(),
        13,
        composing_request::Method::MoveCaret(MoveCaret { direction: 3 }),
        None,
    );
    composing(
        tps_paused.clone(),
        13,
        commit_continuous("測", "tshik", "ㄘㄧㆵ".len() as u32, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 26_000,
        }),
    );
    composing(
        tps_paused.clone(),
        13,
        composing_request::Method::Append(protos::engine::Append {
            r#char: "ㄅㄛ".to_owned(),
        }),
        None,
    );
    composing(
        tps_paused,
        13,
        commit_continuous("無", "bô", "ㄅㄛ".len() as u32, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 26_100,
        }),
    );
    let shown_resumed = composing(
        tps_active,
        13,
        composing_request::Method::CommitAsShown(CommitAsShown {}),
        Some(NextWordContext {
            generation: 0,
            now_ms: 26_200,
        }),
    );
    assert_eq!(
        shown_resumed.commit.map(|c| c.outcome),
        Some(CommitOutcome::Finalized as i32)
    );
    composing(
        active.clone(),
        14,
        composing_request::Method::Start(Start {
            text: "hue".to_owned(),
        }),
        None,
    );
    composing(
        active.clone(),
        14,
        commit_continuous("花", "hue", 3, 1),
        Some(NextWordContext {
            generation: 0,
            now_ms: 27_000,
        }),
    );
    assert_eq!(learn_count(stores, "測無"), None);
    assert!(!has_pair(stores, "測", "無"));
    assert!(!has_pair(stores, "無", "花"));

    // Multi-segment phrase learning resumes normally.
    composing(
        active.clone(),
        15,
        composing_request::Method::Start(Start {
            text: "tshikbosu".to_owned(),
        }),
        None,
    );
    composing(
        active.clone(),
        15,
        commit_continuous("測", "tshik", 5, 1),
        None,
    );
    composing(active, 15, commit_continuous("無詞", "bô-sû", 4, 2), None);
    assert_eq!(learn_count(stores, "測無詞"), Some(1));
    assert_eq!(frequency_count(stores, "測"), Some(1));
    assert_eq!(frequency_count(stores, "無詞"), Some(2));
}
