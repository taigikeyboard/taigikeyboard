//! The commit-and-insert wire operation owns the final document write and
//! preserves candidate learning independently of the appended literal.

use composing::{requests, Engine, Intent, Phase};
use protos::engine::{
    composing_request::Method, effect, AppConfig, CommitContinuous, CommitOutcome, CommitScript,
    ComposingResponse, ConfirmCompositionThenInsert,
};

use crate::common::{commit_text, config_tl, req};

fn pick(consumed_bytes: u32) -> CommitContinuous {
    CommitContinuous {
        consumed_bytes,
        syllable_count: 1,
        canonical_text: "台".into(),
        association_tl: "tâi".into(),
        hanji: Some("台".into()),
        script: CommitScript::Lead as i32,
        roman: "tâi".into(),
        listing_token: None,
    }
}

fn insert(
    engine: &mut Engine,
    candidate: Option<CommitContinuous>,
    text: &str,
    config: &AppConfig,
) -> composing::Applied {
    let intent = requests::decode_intent(&req(Method::ConfirmCompositionThenInsert(
        ConfirmCompositionThenInsert {
            candidate,
            text: text.into(),
        },
    )))
    .unwrap();
    engine.apply_learning(intent, config)
}

fn insert_with_cursor(
    engine: &mut Engine,
    candidate: Option<CommitContinuous>,
    text: &str,
    config: &AppConfig,
    host_cursor: protos::engine::HostCursorContext,
) -> ComposingResponse {
    requests::handle(
        &protos::engine::ComposingRequest {
            method: Some(Method::ConfirmCompositionThenInsert(
                ConfirmCompositionThenInsert {
                    candidate,
                    text: text.into(),
                },
            )),
            host_cursor: Some(host_cursor),
            ..Default::default()
        },
        engine,
        config,
    )
    .unwrap()
}

fn host_space() -> protos::engine::HostCursorContext {
    protos::engine::HostCursorContext {
        availability: protos::engine::HostContextAvailability::HostContextAvailable as i32,
        caret_matches_arm: true,
        char_before: " ".into(),
        char_after: String::new(),
        can_delete_surrounding: true,
    }
}

fn arm_roman_space(engine: &mut Engine, config: &AppConfig) {
    start(engine, "gua", config);
    let _ = engine.apply(Intent::CommitRaw, config);
}

fn start(engine: &mut Engine, raw: &str, config: &AppConfig) {
    engine.apply(Intent::Start { text: raw.into() }, config);
}

fn assert_one_write(response: &ComposingResponse, expected: &str) {
    assert_eq!(commit_text(response).as_deref(), Some(expected));
    assert_eq!(
        response
            .effect
            .iter()
            .filter(|effect| matches!(
                effect.kind,
                Some(effect::Kind::CommitTextReplacingPreedit(_))
            ))
            .count(),
        1
    );
    assert!(
        !response.effect.iter().any(|effect| matches!(
            effect.kind,
            Some(effect::Kind::UpdatePreedit(_) | effect::Kind::RefreshCandidates(_))
        )),
        "no intermediate preedit or list refetch escapes the transition"
    );
    assert!(!response.is_composing);
    assert_eq!(
        response.commit.as_ref().unwrap().outcome(),
        CommitOutcome::Finalized
    );
}

#[test]
fn full_pick_keeps_its_identity_and_learning_separate_from_the_literal() {
    for (hanji_first, auto_space, text, expected, leaves_space) in [
        (true, true, "？", "台？", false),
        (false, false, "?", "tâi?", false),
        (false, true, "?", "tâi? ", true),
        (false, true, "(", "tâi (", false),
        (false, true, " ", "tâi ", false),
    ] {
        let config = AppConfig {
            is_hanji_first: hanji_first,
            auto_space_enabled: auto_space,
            ..config_tl()
        };
        let mut engine = Engine::new();
        start(&mut engine, "tai", &config);
        let applied = insert(&mut engine, Some(pick(3)), text, &config);
        assert_one_write(&applied.response, expected);
        assert_eq!(engine.snapshot_state().phase, Phase::Idle);
        let usage = applied.learning.usage.unwrap();
        assert_eq!(
            (usage.display_text.as_str(), usage.canonical_tl.as_str()),
            ("台", "tâi")
        );
        assert_eq!(usage.hanji.as_deref(), Some("台"));
        assert!(
            applied.learning.composition.is_none(),
            "one picked syllable teaches no phrase"
        );
        let resolution = applied.response.commit.unwrap();
        assert_eq!(resolution.leaves_trailing_auto_space, leaves_space);
        let learned_word = applied
            .response
            .effect
            .iter()
            .find_map(|effect| match &effect.kind {
                Some(effect::Kind::NextWordWordSelected(word)) => Some(word),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            (learned_word.text.as_str(), learned_word.roman.as_str()),
            ("台", "tâi")
        );
    }
}

#[test]
fn partial_pick_finishes_the_tail_without_teaching_an_unpicked_final_word() {
    let config = AppConfig {
        is_hanji_first: true,
        auto_space_enabled: true,
        ..config_tl()
    };
    let mut engine = Engine::new();
    start(&mut engine, "taigi", &config);
    let applied = insert(&mut engine, Some(pick(3)), "？", &config);
    // trace: the tail `gi` is romanization, so the gate is on, but `？` is
    // full width — it takes the auto space's place (`is_spaced_punctuation`).
    assert_one_write(&applied.response, "台gi？");
    assert_eq!(applied.learning.usage.unwrap().display_text, "台");
    assert!(applied.learning.composition.is_none());
    assert!(!applied
        .response
        .effect
        .iter()
        .any(|effect| matches!(effect.kind, Some(effect::Kind::NextWordWordSelected(_)))));
    assert!(applied.response.effect.iter().any(|effect| matches!(
        effect.kind,
        Some(effect::Kind::NextWordClearForNewComposing(_))
    )));
}

#[test]
fn absent_candidate_commits_the_preedit_without_candidate_usage() {
    let config = AppConfig {
        auto_space_enabled: true,
        ..config_tl()
    };
    let mut engine = Engine::new();
    start(&mut engine, "tai-", &config);
    let applied = insert(&mut engine, None, "?", &config);
    assert_one_write(&applied.response, "tai-?");
    assert!(!applied.response.commit.unwrap().leaves_trailing_auto_space);
    assert!(applied.learning.usage.is_none() && applied.learning.composition.is_none());
}

#[test]
fn invalid_pick_and_empty_literal_leave_the_composition_and_learning_untouched() {
    let config = config_tl();
    let mut engine = Engine::new();
    start(&mut engine, "tai", &config);
    let mut missing_script = pick(3);
    missing_script.script = CommitScript::Unspecified as i32;
    for (candidate, text) in [(pick(1000), "?"), (missing_script, "?"), (pick(3), "")] {
        let before = engine.snapshot_state();
        let applied = insert(&mut engine, Some(candidate), text, &config);
        assert!(applied.response.effect.is_empty());
        assert_eq!(
            applied.response.commit.unwrap().outcome(),
            CommitOutcome::Ignored
        );
        assert_eq!(engine.snapshot_state(), before);
        assert!(applied.learning.usage.is_none() && applied.learning.composition.is_none());
    }
}

#[test]
fn idle_rejects_a_stale_candidate_without_inserting_the_literal() {
    let mut engine = Engine::new();
    let applied = insert(&mut engine, Some(pick(3)), "?", &config_tl());
    assert!(applied.response.effect.is_empty());
    assert_eq!(
        applied.response.commit.unwrap().outcome(),
        CommitOutcome::Ignored
    );
    assert!(applied.learning.usage.is_none() && applied.learning.composition.is_none());
}

#[test]
fn tps_pick_finishes_the_converted_preedit_without_an_intermediate_update() {
    let _lock = test_support::engine_install_lock();
    crate::tps_hanji_conversion::install_fixture_with(&[("絲", "si", 10)]);
    let config = crate::common::config_converting("tps");
    let (mut engine, _) = crate::tps_hanji_conversion::composing_engine("ㄒㄧˋㄒㄧ ", &config);
    let candidate = CommitContinuous {
        consumed_bytes: 15,
        syllable_count: 1,
        canonical_text: "絲".into(),
        association_tl: "si".into(),
        hanji: Some("絲".into()),
        script: CommitScript::Lead as i32,
        roman: "si".into(),
        listing_token: None,
    };
    let applied = insert(&mut engine, Some(candidate), "？", &config);
    assert_one_write(&applied.response, "死絲？");
    assert!(
        !applied
            .response
            .commit
            .as_ref()
            .unwrap()
            .leaves_trailing_auto_space
    );
    assert_eq!(applied.learning.usage.unwrap().display_text, "絲");
    assert!(
        applied.learning.composition.is_none(),
        "the preceding converted word was not picked"
    );
    assert!(selected_words(&applied.response).is_empty());
}

#[test]
fn generation_mismatch_rejects_the_pick_and_literal_together() {
    let engine = composing::EngineHandle::new();
    let config = config_tl();
    engine
        .handle(
            &req(Method::Start(protos::engine::Start { text: "tai".into() })),
            &config,
            1,
        )
        .unwrap();
    let applied = engine
        .handle_learning(
            &req(Method::ConfirmCompositionThenInsert(
                ConfirmCompositionThenInsert {
                    candidate: Some(pick(3)),
                    text: "?".into(),
                },
            )),
            &config,
            2,
        )
        .unwrap();
    assert!(applied.response.effect.is_empty());
    assert_eq!(
        applied.response.commit.unwrap().outcome(),
        CommitOutcome::Ignored
    );
    assert!(applied.learning.usage.is_none() && applied.learning.composition.is_none());
}

fn tps_pick() -> CommitContinuous {
    CommitContinuous {
        consumed_bytes: 7,
        syllable_count: 1,
        canonical_text: "詩".into(),
        association_tl: "si".into(),
        hanji: Some("詩".into()),
        script: CommitScript::Lead as i32,
        roman: "si".into(),
        listing_token: None,
    }
}

fn accept_tps_pick(engine: &mut Engine, config: &AppConfig) {
    requests::handle(&req(Method::CommitContinuous(tps_pick())), engine, config).unwrap();
}

fn selected_words(response: &ComposingResponse) -> Vec<&protos::engine::NextWordWordSelected> {
    response
        .effect
        .iter()
        .filter_map(|effect| match &effect.kind {
            Some(effect::Kind::NextWordWordSelected(word)) => Some(word),
            _ => None,
        })
        .collect()
}

#[test]
fn tps_confirmation_preserves_the_final_picks_word_learning() {
    let _lock = test_support::engine_install_lock();
    crate::tps_hanji_conversion::install_fixture_with(&[]);
    let config = crate::common::config_converting("tps");
    for accept_before_confirmation in [false, true] {
        let (mut engine, _) = crate::tps_hanji_conversion::composing_engine("ㄒㄧ ", &config);
        let candidate = if accept_before_confirmation {
            accept_tps_pick(&mut engine, &config);
            None
        } else {
            Some(tps_pick())
        };
        let applied = insert(&mut engine, candidate, "？", &config);
        assert_one_write(&applied.response, "詩？");
        assert!(
            !applied
                .response
                .commit
                .as_ref()
                .unwrap()
                .leaves_trailing_auto_space
        );
        assert_eq!(
            applied.learning.usage.is_some(),
            !accept_before_confirmation
        );
        assert!(
            applied.learning.composition.is_none(),
            "one word teaches no phrase"
        );
        let words = selected_words(&applied.response);
        assert_eq!(
            words.len(),
            1,
            "the final picked word must be reported once"
        );
        assert_eq!(
            (words[0].text.as_str(), words[0].roman.as_str()),
            ("詩", "si")
        );
        assert!(words[0].preceding.is_empty());
    }
}

#[test]
fn tps_confirmation_preserves_the_fully_picked_phrases_learning() {
    let _lock = test_support::engine_install_lock();
    crate::tps_hanji_conversion::install_fixture_with(&[]);
    let config = crate::common::config_converting("tps");
    let (mut engine, _) = crate::tps_hanji_conversion::composing_engine("ㄒㄧ ㄒㄧ ", &config);
    // Pick the first word explicitly: selecting only the final converted
    // word would nail the first as shown and correctly suppress learning.
    engine.apply(
        Intent::MoveCaret {
            direction: Some(composing::api::CaretDirection::Left),
        },
        &config,
    );
    accept_tps_pick(&mut engine, &config);
    let mut ordinary = engine.clone();
    accept_tps_pick(&mut ordinary, &config);
    let expected = ordinary.apply_learning(Intent::CommitAsShown, &config);
    assert_eq!(
        expected
            .learning
            .composition
            .as_ref()
            .map(|comp| &comp.entry),
        Some(&lexicon::LearnedEntry {
            hanji: "詩詩".into(),
            canonical_tl: "si si".into()
        })
    );

    let applied = insert(&mut engine, Some(tps_pick()), "？", &config);
    assert_one_write(&applied.response, "詩詩？");
    assert_eq!(applied.learning.composition, expected.learning.composition);
    assert_eq!(
        selected_words(&applied.response),
        selected_words(&expected.response)
    );
    let words = selected_words(&applied.response);
    assert_eq!(words[0].preceding.len(), 1);
    assert_eq!(
        (
            words[0].preceding[0].text.as_str(),
            words[0].preceding[0].roman.as_str()
        ),
        ("詩", "si")
    );
    assert_eq!(applied.learning.usage.unwrap().canonical_tl, "si");
}

#[test]
fn tps_confirmation_does_not_learn_an_unpicked_pending_tail() {
    let _lock = test_support::engine_install_lock();
    crate::tps_hanji_conversion::install_fixture_with(&[]);
    let config = crate::common::config_converting("tps");
    let (mut engine, _) = crate::tps_hanji_conversion::composing_engine("ㄒㄧ ㄒㄧ ", &config);
    engine.apply(
        Intent::MoveCaret {
            direction: Some(composing::api::CaretDirection::Left),
        },
        &config,
    );
    let applied = insert(&mut engine, Some(tps_pick()), "？", &config);
    assert_one_write(&applied.response, "詩詩？");
    assert!(applied.learning.composition.is_none());
    assert!(selected_words(&applied.response).is_empty());
    assert_eq!(applied.learning.usage.unwrap().canonical_tl, "si");
}

/// Spacing on finalizing picks vs unpicked tails reads `AppConfig`
/// (`effective_auto_space` and `effective_bracket_spacing`), never retired
/// wire flags (`INVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS`).
#[test]
fn each_write_reads_app_config_spacing_switches() {
    for (raw, auto_space, brackets, expected, leaves_space) in [
        ("tai", false, true, "tâi (台)? ", true),
        ("tai", false, false, "tâi?", false),
        ("taigi", false, true, "tâi (台) gi?", false),
        ("taigi", true, false, "tâi gi? ", true),
    ] {
        let config = AppConfig {
            is_hanji_first: false,
            auto_space_enabled: auto_space,
            output_both_scripts: brackets,
            ..config_tl()
        };
        let mut engine = Engine::new();
        start(&mut engine, raw, &config);
        let applied = insert(&mut engine, Some(pick(3)), "?", &config);
        assert_one_write(&applied.response, expected);
        assert_eq!(
            applied.response.commit.unwrap().leaves_trailing_auto_space,
            leaves_space
        );
    }
}

// INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
#[test]
fn leading_hyphen_confirm_then_insert_swallows_and_preserves_trailing_rules() {
    let config = AppConfig {
        auto_space_enabled: true,
        ..config_tl()
    };
    let ah_pick = CommitContinuous {
        consumed_bytes: 4,
        syllable_count: 1,
        canonical_text: "--ah".into(),
        association_tl: "--ah".into(),
        hanji: None,
        script: CommitScript::Lead as i32,
        roman: "--ah".into(),
        listing_token: None,
    };

    // Final candidate pick + attaching half-width punctuation: swallows preceding space and leaves trailing space.
    let mut engine = Engine::new();
    arm_roman_space(&mut engine, &config);
    start(&mut engine, "--ah", &config);
    let response = insert_with_cursor(&mut engine, Some(ah_pick), ".", &config, host_space());
    assert_one_write(&response, "--ah. ");
    let commit = response.commit.unwrap();
    assert!(commit.swallows_preceding_auto_space);
    assert!(commit.leaves_trailing_auto_space);
    assert_eq!(commit.document_text, "--ah");

    // Without host_cursor verification, leading-hyphen commit must never swallow (Phase 5 removes legacy fallback).
    let mut unverified = Engine::new();
    arm_roman_space(&mut unverified, &config);
    start(&mut unverified, "--ah", &config);
    let unverified_applied = insert(&mut unverified, None, ".", &config);
    assert!(
        !unverified_applied
            .response
            .commit
            .unwrap()
            .swallows_preceding_auto_space
    );

    // Raw `--ah` + `.` (no candidate picked on `.`): with armed RomanSpace + verified space, swallows once.
    let mut engine = Engine::new();
    arm_roman_space(&mut engine, &config);
    start(&mut engine, "--ah", &config);
    let response = insert_with_cursor(&mut engine, None, ".", &config, host_space());
    assert_one_write(&response, "--ah. ");
    let commit = response.commit.unwrap();
    assert!(commit.swallows_preceding_auto_space);
    assert!(commit.leaves_trailing_auto_space);

    // Partial pick (`--` nailed or picked front) + unpicked tail: whole finalized composition swallows once.
    let mut engine = Engine::new();
    arm_roman_space(&mut engine, &config);
    start(&mut engine, "--tngkhi", &config);
    let front_pick = CommitContinuous {
        consumed_bytes: 5,
        syllable_count: 1,
        canonical_text: "--tńg".into(),
        association_tl: "tńg".into(),
        hanji: None,
        script: CommitScript::Lead as i32,
        roman: "--tńg".into(),
        listing_token: None,
    };
    let response = insert_with_cursor(&mut engine, Some(front_pick), "?", &config, host_space());
    assert_one_write(&response, "--tńg khi? ");
    let commit = response.commit.unwrap();
    assert!(commit.swallows_preceding_auto_space);
    assert!(commit.leaves_trailing_auto_space);

    // Standalone `-` + Space under TPS: D5 exempts TPS even with RomanSpace armed
    // and auto_space_enabled on, so it never swallows or leaves trailing swap.
    let tps = AppConfig {
        auto_space_enabled: true,
        ..crate::common::config("tps")
    };
    let mut engine = Engine::new();
    arm_roman_space(&mut engine, &config);
    start(&mut engine, "-", &tps);
    let response = insert_with_cursor(&mut engine, None, " ", &tps, host_space());
    assert_one_write(&response, "- ");
    let commit = response.commit.unwrap();
    assert!(!commit.swallows_preceding_auto_space);
    assert!(!commit.leaves_trailing_auto_space);

    // Untyped-hyphen candidate pick (`ah` -> `--ah`) + `.` swallows preceding space.
    let untyped_ah_pick = CommitContinuous {
        consumed_bytes: 2,
        syllable_count: 1,
        canonical_text: "--ah".into(),
        association_tl: "--ah".into(),
        hanji: None,
        script: CommitScript::Lead as i32,
        roman: "--ah".into(),
        listing_token: None,
    };
    let mut engine = Engine::new();
    arm_roman_space(&mut engine, &config);
    start(&mut engine, "ah", &config);
    let response = insert_with_cursor(
        &mut engine,
        Some(untyped_ah_pick),
        ".",
        &config,
        host_space(),
    );
    assert_one_write(&response, "--ah. ");
    let commit = response.commit.unwrap();
    assert!(commit.swallows_preceding_auto_space);
    assert!(commit.leaves_trailing_auto_space);
    assert_eq!(commit.document_text, "--ah");

    // Untyped-hyphen partial front pick (`tngkhi` -> `--tńg` + unpicked tail) + `?` swallows.
    let untyped_front_pick = CommitContinuous {
        consumed_bytes: 3,
        syllable_count: 1,
        canonical_text: "--tńg".into(),
        association_tl: "tńg".into(),
        hanji: None,
        script: CommitScript::Lead as i32,
        roman: "--tńg".into(),
        listing_token: None,
    };
    let mut engine = Engine::new();
    arm_roman_space(&mut engine, &config);
    start(&mut engine, "tngkhi", &config);
    let response = insert_with_cursor(
        &mut engine,
        Some(untyped_front_pick),
        "?",
        &config,
        host_space(),
    );
    assert_one_write(&response, "--tńg khi? ");
    let commit = response.commit.unwrap();
    assert!(commit.swallows_preceding_auto_space);
    assert!(commit.leaves_trailing_auto_space);
}

#[test]
fn confirm_composition_then_insert_preserves_counts_as_picked_and_explicit_separator() {
    let _lock = test_support::engine_install_lock();
    crate::tps_hanji_conversion::install_fixture_with(&[("絲", "si", 10)]);
    let config = AppConfig {
        han_lo_mixed: true,
        is_hanji_first: true,
        ..config_tl()
    };
    let mut engine = Engine::new();
    start(&mut engine, "si-si", &config);
    // Pick first segment as Hanji 絲 (`si`).
    engine.apply(
        Intent::CommitContinuous {
            canonical_text: "絲".into(),
            association_tl: "si".into(),
            hanji: Some("絲".into()),
            consumed_bytes: 2,
            syllable_count: 1,
            script: Some(composing::CommitScript::Lead),
            roman: "si".into(),
            listing_token: None,
        },
        &config,
    );
    // When `candidate` leaves nothing pending in TPS conversion, `commit_as_shown`
    // builds `learning.composition` and transfers it wholesale.
    let tps_han_lo = AppConfig {
        han_lo_mixed: true,
        is_hanji_first: true,
        ..crate::common::config_converting("tps")
    };
    let (mut tps_engine, _) =
        crate::tps_hanji_conversion::composing_engine("ㄒㄧˋ-ㄒㄧ ", &tps_han_lo);
    tps_engine.apply(
        Intent::MoveCaret {
            direction: Some(composing::api::CaretDirection::Left),
        },
        &tps_han_lo,
    );
    let first_list = requests::handle(
        &req(Method::FetchAtPos(protos::engine::FetchAtPos::default())),
        &mut tps_engine,
        &tps_han_lo,
    )
    .unwrap()
    .continuous
    .unwrap()
    .candidates;
    let first_row = first_list
        .iter()
        .find(|c| c.hanji.as_deref() == Some("死"))
        .expect("死 candidate");
    tps_engine.apply(
        Intent::CommitContinuous {
            canonical_text: first_row.display_text.clone(),
            association_tl: first_row.canonical_tl.clone(),
            hanji: first_row.hanji.clone(),
            consumed_bytes: first_row.consumed_span_end as usize,
            syllable_count: first_row.syllable_count as u8,
            script: Some(composing::CommitScript::Lead),
            roman: first_row.roman.clone(),
            listing_token: None,
        },
        &tps_han_lo,
    );
    let second_list = requests::handle(
        &req(Method::FetchAtPos(protos::engine::FetchAtPos::default())),
        &mut tps_engine,
        &tps_han_lo,
    )
    .unwrap()
    .continuous
    .unwrap()
    .candidates;
    let second_row = second_list
        .iter()
        .find(|c| c.hanji.as_deref() == Some("詩"))
        .expect("詩 candidate");
    let tps_applied = insert(
        &mut tps_engine,
        Some(CommitContinuous {
            consumed_bytes: second_row.consumed_span_end,
            syllable_count: second_row.syllable_count,
            canonical_text: second_row.display_text.clone(),
            association_tl: second_row.canonical_tl.clone(),
            hanji: second_row.hanji.clone(),
            script: CommitScript::Lead as i32,
            roman: second_row.roman.clone(),
            listing_token: None,
        }),
        "？",
        &tps_han_lo,
    );
    let comp = tps_applied
        .learning
        .composition
        .expect("tps commit_as_shown branch keeps composition");
    assert_eq!(comp.entry.hanji, "死詩");
    assert_eq!(comp.entry.canonical_tl, "sí-si");
    assert!(comp.has_explicit_separator);
    assert!(!comp.counts_as_picked);

    let tl_rows = [crate::common::Row {
        toneless_key: "si",
        hanji: "絲",
        tl: "si",
        syll: 1,
        freq: 10,
    }];
    let dict_path = test_support::write_temp(
        "confirm-tl-dict.bin",
        &crate::common::build_tkdb_v4(&tl_rows),
    );
    let fst_path = crate::common::build_dictionary_fst(&tl_rows);
    let assoc_path = test_support::write_temp(
        "confirm-tl-assoc.bin",
        &crate::common::empty_association_bin(),
    );
    let syl_path = crate::common::build_syllables_fst(&["si1"]);
    crate::common::install_lexicon(&fst_path, &dict_path, &assoc_path, &syl_path);

    let applied = insert(
        &mut engine,
        Some(CommitContinuous {
            consumed_bytes: 3,
            syllable_count: 1,
            canonical_text: "si".into(),
            association_tl: "si".into(),
            hanji: None,
            script: CommitScript::Lead as i32,
            roman: "si".into(),
            listing_token: None,
        }),
        "?",
        &config,
    );
    let comp = applied
        .learning
        .composition
        .expect("han-lo confirmation keeps composition");
    assert_eq!(comp.entry.hanji, "絲-si");
    assert_eq!(comp.entry.canonical_tl, "si-si");
    assert!(comp.counts_as_picked);
    assert!(comp.has_explicit_separator);
}

#[test]
fn composing_space_leaves_no_arm_so_user_space_is_never_swallowed() {
    let config = AppConfig {
        auto_space_enabled: true,
        han_lo_auto_space_enabled: false,
        is_hanji_first: false,
        ..config_tl()
    };
    let mut engine = Engine::new();
    start(&mut engine, "gua", &config);
    let space_applied = insert(&mut engine, None, " ", &config);
    assert_one_write(&space_applied.response, "gua ");
    let commit = space_applied.response.commit.unwrap();
    assert!(!commit.leaves_trailing_auto_space);
    assert_eq!(
        commit.next_arm(),
        protos::engine::AutoSpaceArmKind::AutoSpaceArmNone
    );

    // Following Hanji commit under (S1=ON, S2=OFF) must keep the user's space.
    let host_space = protos::engine::HostCursorContext {
        availability: protos::engine::HostContextAvailability::HostContextAvailable as i32,
        caret_matches_arm: true,
        char_before: " ".into(),
        char_after: String::new(),
        can_delete_surrounding: true,
    };
    start(&mut engine, "lang", &config);
    let hanji_pick = CommitContinuous {
        consumed_bytes: 4,
        syllable_count: 1,
        canonical_text: "人".into(),
        association_tl: "lâng".into(),
        hanji: Some("人".into()),
        script: CommitScript::Hanji as i32,
        roman: "lâng".into(),
        listing_token: None,
    };
    let hanji_res = requests::handle(
        &protos::engine::ComposingRequest {
            method: Some(Method::CommitContinuous(hanji_pick)),
            host_cursor: Some(host_space.clone()),
            ..Default::default()
        },
        &mut engine,
        &config,
    )
    .unwrap();
    assert!(!hanji_res.commit.unwrap().swallows_preceding_auto_space);

    // Following bare idle Space after composing Space must not swallow.
    start(&mut engine, "gua", &config);
    let _ = insert(&mut engine, None, " ", &config);
    let idle_space = requests::handle(
        &protos::engine::ComposingRequest {
            method: Some(Method::ResolveIdleKey(protos::engine::ResolveIdleKey {
                text: " ".into(),
                is_bare_space: true,
                is_external_text: false,
            })),
            host_cursor: Some(host_space),
            ..Default::default()
        },
        &mut engine,
        &config,
    )
    .unwrap();
    assert_eq!(
        idle_space.idle_auto_space.unwrap().action(),
        protos::engine::IdleAutoSpaceAction::IdleAutoSpaceNone
    );
}

#[test]
fn non_latin_tail_and_bracket_only_roman_pick_follow_commit_rules() {
    let config = AppConfig {
        auto_space_enabled: true,
        is_hanji_first: false,
        ..config_tl()
    };
    // Branch A: non-Latin raw tail ("q2") must not append trailing space on "," or arm on " ".
    let mut engine = Engine::new();
    start(&mut engine, "q2", &config);
    let comma = insert(&mut engine, None, ",", &config);
    assert_one_write(&comma.response, "q2,");
    assert!(
        !comma
            .response
            .commit
            .as_ref()
            .unwrap()
            .leaves_trailing_auto_space
    );
    assert_eq!(
        comma.response.commit.unwrap().next_arm(),
        protos::engine::AutoSpaceArmKind::AutoSpaceArmNone
    );

    let mut engine = Engine::new();
    start(&mut engine, "q2", &config);
    let space = insert(&mut engine, None, " ", &config);
    assert_one_write(&space.response, "q2 ");
    assert!(
        !space
            .response
            .commit
            .as_ref()
            .unwrap()
            .leaves_trailing_auto_space
    );
    assert_eq!(
        space.response.commit.unwrap().next_arm(),
        protos::engine::AutoSpaceArmKind::AutoSpaceArmNone
    );

    // Branch B: finalized non-bracketed Roman pick under (S1=OFF, Annotate=ON)
    // must space and arm BracketSpace purely from AppConfig.
    let brackets_only = AppConfig {
        auto_space_enabled: false,
        output_both_scripts: true,
        is_hanji_first: false,
        ..config_tl()
    };
    let roman_pick = CommitContinuous {
        consumed_bytes: 3,
        syllable_count: 1,
        canonical_text: "tâi".into(),
        association_tl: "tâi".into(),
        hanji: None,
        script: CommitScript::Lead as i32,
        roman: "tâi".into(),
        listing_token: None,
    };
    let mut engine = Engine::new();
    start(&mut engine, "tai", &brackets_only);
    let applied = insert(&mut engine, Some(roman_pick), "?", &brackets_only);
    assert_one_write(&applied.response, "tâi? ");
    let commit = applied.response.commit.unwrap();
    assert!(commit.leaves_trailing_auto_space);
    assert_eq!(
        commit.next_arm(),
        protos::engine::AutoSpaceArmKind::AutoSpaceArmBracketSpace
    );
}

#[test]
fn han_lo_confirm_then_insert_spaces_hanji_and_digit_boundaries() {
    use protos::engine::{AutoSpaceArmKind, HostContextAvailability, HostCursorContext};

    let off = AppConfig {
        is_hanji_first: true,
        ..config_tl()
    };
    let on_off = AppConfig {
        auto_space_enabled: true,
        han_lo_auto_space_enabled: false,
        is_hanji_first: true,
        ..config_tl()
    };
    let on_on = AppConfig {
        auto_space_enabled: true,
        han_lo_auto_space_enabled: true,
        is_hanji_first: true,
        ..config_tl()
    };
    let tps = AppConfig {
        input_mode: "tps".into(),
        auto_space_enabled: true,
        han_lo_auto_space_enabled: true,
        is_hanji_first: true,
        ..config_tl()
    };
    let gua_pick = CommitContinuous {
        consumed_bytes: 3,
        syllable_count: 1,
        canonical_text: "我".into(),
        association_tl: "guá".into(),
        hanji: Some("我".into()),
        script: CommitScript::Lead as i32,
        roman: "guá".into(),
        listing_token: None,
    };
    let digit_pick = CommitContinuous {
        consumed_bytes: 9,
        syllable_count: 3,
        canonical_text: "110".into(),
        association_tl: "it-it-khòng".into(),
        hanji: Some("110".into()),
        script: CommitScript::Lead as i32,
        roman: "it-it-khòng".into(),
        listing_token: None,
    };
    let tai_roman_pick = CommitContinuous {
        consumed_bytes: 3,
        syllable_count: 1,
        canonical_text: "tâi".into(),
        association_tl: "tâi".into(),
        hanji: Some("台".into()),
        script: CommitScript::Other as i32,
        roman: "tâi".into(),
        listing_token: None,
    };

    // Finalized Hanji pick + "0": spaces under (ON, ON, *) only.
    for (cfg, expected) in [
        (&on_on, "我 0"),
        (&on_off, "我0"),
        (&off, "我0"),
        (&tps, "我0"),
    ] {
        let mut engine = Engine::new();
        start(&mut engine, "gua", cfg);
        let applied = insert(&mut engine, Some(gua_pick.clone()), "0", cfg);
        assert_one_write(&applied.response, expected);
        let commit = applied.response.commit.unwrap();
        assert!(!commit.leaves_trailing_auto_space);
        assert_eq!(commit.next_arm(), AutoSpaceArmKind::AutoSpaceArmNone);
    }

    // Excluded characters after Hanji stay attached under (ON, ON, *).
    for (text, expected) in [("５", "我５"), (",", "我,"), ("(", "我("), (" ", "我 ")] {
        let mut engine = Engine::new();
        start(&mut engine, "gua", &on_on);
        let applied = insert(&mut engine, Some(gua_pick.clone()), text, &on_on);
        assert_one_write(&applied.response, expected);
        assert!(!applied.response.commit.unwrap().leaves_trailing_auto_space);
    }

    // Finalized digit pick + "0", "箍", and "é" under (ON, ON, *).
    for (text, expected, expected_arm) in [
        ("0", "1100", AutoSpaceArmKind::AutoSpaceArmNone),
        ("箍", "110 箍", AutoSpaceArmKind::AutoSpaceArmBareHanji),
        ("é", "110é", AutoSpaceArmKind::AutoSpaceArmNone),
    ] {
        let mut engine = Engine::new();
        start(&mut engine, "ititkhong", &on_on);
        let applied = insert(&mut engine, Some(digit_pick.clone()), text, &on_on);
        assert_one_write(&applied.response, expected);
        assert_eq!(
            applied.response.commit.unwrap().next_arm(),
            expected_arm,
            "text={text:?}"
        );
    }

    // Partial/unpicked preedit ending in Latin ("我 ta") spaces Han-Lo and gets a space from gate_active.
    let mut engine = Engine::new();
    start(&mut engine, "guata", &on_on);
    let partial_pick = CommitContinuous {
        consumed_bytes: 3,
        syllable_count: 1,
        canonical_text: "我".into(),
        association_tl: "guá".into(),
        hanji: Some("我".into()),
        script: CommitScript::Lead as i32,
        roman: "guá".into(),
        listing_token: None,
    };
    let applied = insert(&mut engine, Some(partial_pick), "0", &on_on);
    assert_one_write(&applied.response, "我 ta 0");
    // Unpicked Hanji-ending preedit + "0" spaces via han_lo_auto_space.
    let mut engine = Engine::new();
    start(&mut engine, "我", &on_on);
    let applied = insert(&mut engine, None, "0", &on_on);
    assert_one_write(&applied.response, "我 0");

    // Combined look-behind + look-ahead.
    let host_digit = HostCursorContext {
        availability: HostContextAvailability::HostContextAvailable as i32,
        caret_matches_arm: false,
        char_before: "0".into(),
        char_after: String::new(),
        can_delete_surrounding: true,
    };
    let mut engine = Engine::new();
    start(&mut engine, "gua", &on_on);
    let resp = insert_with_cursor(&mut engine, Some(gua_pick), "0", &on_on, host_digit.clone());
    assert_one_write(&resp, "我 0");
    assert!(resp.commit.unwrap().prepends_leading_space);

    let mut engine = Engine::new();
    start(&mut engine, "tai", &on_off);
    let resp = insert_with_cursor(&mut engine, Some(tai_roman_pick), ",", &on_off, host_digit);
    assert_one_write(&resp, "tâi, ");
    let commit = resp.commit.unwrap();
    assert!(commit.prepends_leading_space);
    assert!(commit.leaves_trailing_auto_space);
}
