//! R5 — a `CommitContinuous` has the engine resolve the document text
//! (`composing::commit_text`) from the script it names, report what the
//! commit did (`ComposingResponse.commit`) and hand back the pick's usage
//! (`Applied.learning.usage`); one naming no script is ignored.
//! Through `EngineHandle`, so a stale generation is exercised as the
//! platforms meet it.

use composing::Usage;
use protos::engine::composing_request::Method;
use protos::engine::{AppConfig, CommitContinuous, CommitOutcome, CommitScript};

use crate::common::{commit_text, config_tl, continuous, ignored, resolution, send};

/// A pick of `(roman, hanji)` whose identity is `hanji ?? roman` / `tl`.
fn pick(script: CommitScript, roman: &str, hanji: Option<&str>, tl: &str, bytes: u32) -> Method {
    Method::CommitContinuous(CommitContinuous {
        canonical_text: hanji.unwrap_or(roman).into(),
        association_tl: tl.into(),
        hanji: hanji.map(str::to_owned),
        consumed_bytes: bytes,
        syllable_count: 1,
        script: script as i32,
        roman: roman.into(),
        listing_token: None,
    })
}

fn usage(display_text: &str, canonical_tl: &str, hanji: Option<&str>) -> Option<Usage> {
    Some(Usage {
        display_text: display_text.into(),
        canonical_tl: canonical_tl.into(),
        hanji: hanji.map(str::to_owned),
        abbreviation: false,
    })
}

#[test]
fn a_nail_then_a_final_pick_report_their_outcomes() {
    // trace: roman-led TL; `taigi` = 台 `tâi` (3 bytes) + 語 `gí` (2 bytes).
    // The nail writes nothing to the document; the final commit writes the
    // composition `tâi gí` (roman-ish word space, no lexicon compound) and
    // earns the space, as iOS / Android `didFinalCommit` +
    // `shouldAppendAutoSpace` do.
    let config = config_tl();
    let handle = continuous("taigi", 1, &config);

    let nailed = send(
        &handle,
        1,
        pick(CommitScript::Lead, "tâi", Some("台"), "tâi", 3),
        &config,
    );
    let expected = resolution(CommitOutcome::Nailed, "tâi", true, false);
    assert_eq!(nailed.response.commit, Some(expected));
    assert_eq!(nailed.learning.usage, usage("台", "tâi", Some("台")));
    assert!(nailed.response.is_composing);
    assert_eq!(commit_text(&nailed.response), None);

    let finalized = send(
        &handle,
        1,
        pick(CommitScript::Lead, "gí", Some("語"), "gí", 2),
        &config,
    );
    let expected = resolution(CommitOutcome::Finalized, "gí", true, true);
    assert_eq!(finalized.response.commit, Some(expected));
    assert_eq!(finalized.learning.usage, usage("語", "gí", Some("語")));
    assert!(!finalized.response.is_composing);
    assert_eq!(commit_text(&finalized.response).as_deref(), Some("tâi gí"));
}

#[test]
fn a_hanji_led_final_pick_writes_the_hanji_and_earns_no_space() {
    // trace: §23 row "Hanji candidate, Hanji-led, brackets OFF".
    let config = AppConfig {
        is_hanji_first: true,
        ..config_tl()
    };
    let handle = continuous("tai", 1, &config);
    let applied = send(
        &handle,
        1,
        pick(CommitScript::Lead, "tâi", Some("台"), "tâi", 3),
        &config,
    );
    let expected = resolution(CommitOutcome::Finalized, "台", false, false);
    assert_eq!(applied.response.commit, Some(expected));
    assert_eq!(commit_text(&applied.response).as_deref(), Some("台"));
}

#[test]
fn a_mixed_han_lo_final_pick_earns_a_space_only_when_it_ends_in_romanization() {
    for (script, hanji_first) in [
        (CommitScript::Lead, true),
        (CommitScript::Other, false),
        (CommitScript::Hanji, true),
    ] {
        let config = AppConfig {
            is_hanji_first: hanji_first,
            ..config_tl()
        };
        for (spelling, wrote_romanization, earns_space) in [
            ("啥mih", true, true),
            ("啥ê", true, true),
            ("啥e\u{0302}", true, true),
            ("啥mih-", true, false),
            ("烏o\u{0358}", true, true),
            ("啥siⁿ", true, true),
            ("好m\u{0304}", true, true),
            ("m\u{0304}好", false, false),
            ("tsit塊", false, false),
            ("啥物", false, false),
            ("啥ㄇㄧ㆐", false, false),
        ] {
            let handle = continuous("siannmih", 1, &config);
            let applied = send(
                &handle,
                1,
                pick(script, "siánn-mih", Some(spelling), "siánn-mih", 8),
                &config,
            );
            assert_eq!(commit_text(&applied.response).as_deref(), Some(spelling));
            assert_eq!(
                applied.response.commit,
                Some(resolution(
                    CommitOutcome::Finalized,
                    spelling,
                    wrote_romanization,
                    earns_space,
                )),
                "{script:?} {spelling}",
            );
        }
    }
}

#[test]
fn a_hyphen_tail_earns_no_space() {
    // trace: the §34 literal `tâi-` (no Hanji) consumes `tai-` whole; the
    // document string ends in `-`, which a platform never spaces after.
    let config = config_tl();
    let handle = continuous("tai-", 1, &config);
    let applied = send(
        &handle,
        1,
        pick(CommitScript::Lead, "tâi-", None, "tâi-", 4),
        &config,
    );
    let expected = resolution(CommitOutcome::Finalized, "tâi-", true, false);
    assert_eq!(applied.response.commit, Some(expected));
    assert_eq!(applied.learning.usage, usage("tâi-", "tâi-", None));
}

#[test]
fn a_stale_generation_is_ignored_and_counts_nothing() {
    // trace: `EngineHandle::handle_learning` resets to Idle on a new
    // generation before the commit runs — the noop iOS reads as
    // `didCommit == false`, desktop as `CandidateCommitOutcome::Ignored`.
    let config = config_tl();
    let handle = continuous("tai", 1, &config);
    let applied = send(
        &handle,
        2,
        pick(CommitScript::Lead, "tâi", Some("台"), "tâi", 3),
        &config,
    );
    assert_eq!(applied.response.commit, Some(ignored()));
    assert_eq!(applied.learning.usage, None);
    assert!(applied.response.effect.is_empty());
}

#[test]
fn a_rejected_pick_is_ignored_and_changes_nothing() {
    // trace: a pick without the identity key (no fallback on the R5 path).
    let config = config_tl();
    let handle = continuous("tai", 1, &config);
    let mut no_identity = pick(CommitScript::Lead, "tâi", Some("台"), "tâi", 3);
    if let Method::CommitContinuous(commit) = &mut no_identity {
        commit.canonical_text.clear();
    }
    let applied = send(&handle, 1, no_identity, &config);
    assert_eq!(applied.response.commit, Some(ignored()));
    assert_eq!(applied.learning.usage, None);
    assert!(applied.response.effect.is_empty());
    assert!(
        applied.response.is_composing,
        "the composition is untouched"
    );
}

#[test]
fn the_other_script_of_a_one_script_pick_is_its_romanization() {
    // trace: a hanji-less pick (§34 literal, roman-only dictionary row) has
    // one script, so Output the Other Script writes it as Enter does — the
    // romanization, spaced — counted under `(roman, TL)`.
    let config = config_tl();
    let handle = continuous("tai", 1, &config);
    let applied = send(
        &handle,
        1,
        pick(CommitScript::Other, "tâi", None, "tâi", 3),
        &config,
    );
    let expected = resolution(CommitOutcome::Finalized, "tâi", true, true);
    assert_eq!(applied.response.commit, Some(expected));
    assert_eq!(applied.learning.usage, usage("tâi", "tâi", None));
    assert_eq!(commit_text(&applied.response).as_deref(), Some("tâi"));
}

#[test]
fn the_other_script_of_a_hanji_pick_is_counted_under_its_identity() {
    let config = config_tl();
    let handle = continuous("tai", 1, &config);
    let applied = send(
        &handle,
        1,
        pick(CommitScript::Other, "tâi", Some("台"), "tâi", 3),
        &config,
    );
    let expected = resolution(CommitOutcome::Finalized, "台", false, false);
    assert_eq!(applied.response.commit, Some(expected));
    // The other script counts under the same `(hanji ?? roman, TL)` pair as
    // the lead: identity never follows the rendering (Core Principle #6).
    assert_eq!(applied.learning.usage, usage("台", "tâi", Some("台")));
}

#[test]
fn a_tps_pick_without_hanji_writes_its_bopomofo_and_earns_no_space() {
    // trace: R5 P2 (USER 2026-09-30) — the TPS layout writes what the cell
    // shows, `tl_display_to_tps("tâi")` = ㄉ + ㄞ + ˊ, which takes no word
    // spacing; the pick still counts under its TL identity.
    let config = AppConfig {
        input_mode: "tps".into(),
        ..config_tl()
    };
    let handle = continuous("tai", 1, &config);
    let applied = send(
        &handle,
        1,
        pick(CommitScript::Lead, "tâi", None, "tâi", 3),
        &config,
    );
    let expected = resolution(CommitOutcome::Finalized, "ㄉㄞˊ", false, false);
    assert_eq!(applied.response.commit, Some(expected));
    assert_eq!(commit_text(&applied.response).as_deref(), Some("ㄉㄞˊ"));
    assert_eq!(applied.learning.usage, usage("tâi", "tâi", None));
}

#[test]
fn a_commit_naming_no_script_is_ignored() {
    // trace: `requests::commit_script` reads UNSPECIFIED (and an unknown,
    // newer script) as `None`; `transition::commit_continuous` then resolves
    // nothing — the legacy platform-written path is gone (R5 PR-b2).
    let config = config_tl();
    let handle = continuous("tai", 1, &config);
    let applied = send(
        &handle,
        1,
        pick(CommitScript::Unspecified, "tâi", Some("台"), "tâi", 3),
        &config,
    );
    assert_eq!(applied.response.commit, Some(ignored()));
    assert_eq!(applied.learning.usage, None);
    assert!(applied.response.effect.is_empty());
    assert!(
        applied.response.is_composing,
        "the composition is untouched"
    );
}

#[test]
fn hanji_led_mixed_han_lo_and_roman_picks_preserve_internal_and_trailing_spacing() {
    // #853: under Hanji-led (`is_hanji_first = true`), nailing `啥mih` over
    // `siannmihtaitsi` shows `"啥mih taitsi"` in preedit; finalizing with
    // romanization `tāi-tsì` commits `"啥mih tāi-tsì"` and earns trailing
    // auto-space, while finalizing with Hanji `代誌` drops the boundary space
    // to `"啥mih代誌"` and earns no trailing space.
    let config = AppConfig {
        is_hanji_first: true,
        ..config_tl()
    };

    let handle = continuous("siannmihtaitsi", 1, &config);
    let mut siannmih = CommitContinuous {
        canonical_text: "啥mih".into(),
        association_tl: "siánn-mih".into(),
        hanji: Some("啥mih".into()),
        consumed_bytes: 8,
        syllable_count: 2,
        script: CommitScript::Lead as i32,
        roman: "siánn-mih".into(),
        listing_token: None,
    };
    let nailed = send(
        &handle,
        1,
        Method::CommitContinuous(siannmih.clone()),
        &config,
    );
    assert_eq!(
        nailed.response.preedit.as_ref().map(|p| (
            p.raw_input.as_str(),
            p.display_text.as_str(),
            p.caret_utf16
        )),
        Some(("taitsi", "啥mih taitsi", 11))
    );

    let taitsi_roman = Method::CommitContinuous(CommitContinuous {
        canonical_text: "代誌".into(),
        association_tl: "tāi-tsì".into(),
        hanji: Some("代誌".into()),
        consumed_bytes: 6,
        syllable_count: 2,
        script: CommitScript::Other as i32,
        roman: "tāi-tsì".into(),
        listing_token: None,
    });
    let finalized_roman = send(&handle, 1, taitsi_roman, &config);
    assert_eq!(
        commit_text(&finalized_roman.response).as_deref(),
        Some("啥mih tāi-tsì")
    );
    assert_eq!(
        finalized_roman.response.commit,
        Some(resolution(CommitOutcome::Finalized, "tāi-tsì", true, true))
    );

    // Same prefix finalized with Hanji `代誌`: no internal space, no trailing space.
    let handle = continuous("siannmihtaitsi", 2, &config);
    siannmih.script = CommitScript::Lead as i32;
    send(&handle, 2, Method::CommitContinuous(siannmih), &config);
    let taitsi_hanji = Method::CommitContinuous(CommitContinuous {
        canonical_text: "代誌".into(),
        association_tl: "tāi-tsì".into(),
        hanji: Some("代誌".into()),
        consumed_bytes: 6,
        syllable_count: 2,
        script: CommitScript::Lead as i32,
        roman: "tāi-tsì".into(),
        listing_token: None,
    });
    let finalized_hanji = send(&handle, 2, taitsi_hanji, &config);
    assert_eq!(
        commit_text(&finalized_hanji.response).as_deref(),
        Some("啥mih代誌")
    );
    assert_eq!(
        finalized_hanji.response.commit,
        Some(resolution(CommitOutcome::Finalized, "代誌", false, false))
    );

    // Pure romanization picks under Hanji-first (`iáu` + `leh` → `"iáu leh"`,
    // vs `iáu` + `咧` → `"iáu咧"`).
    let handle = continuous("iauleh", 3, &config);
    let nailed_iau = send(
        &handle,
        3,
        pick(CommitScript::Other, "iáu", Some("猶"), "iáu", 3),
        &config,
    );
    assert_eq!(
        nailed_iau
            .response
            .preedit
            .as_ref()
            .map(|p| p.display_text.as_str()),
        Some("iáu leh")
    );
    let finalized_leh = send(
        &handle,
        3,
        pick(CommitScript::Other, "leh", Some("咧"), "leh", 3),
        &config,
    );
    assert_eq!(
        commit_text(&finalized_leh.response).as_deref(),
        Some("iáu leh")
    );
    assert_eq!(
        finalized_leh.response.commit,
        Some(resolution(CommitOutcome::Finalized, "leh", true, true))
    );

    let handle = continuous("iauleh", 4, &config);
    send(
        &handle,
        4,
        pick(CommitScript::Other, "iáu", Some("猶"), "iáu", 3),
        &config,
    );
    let finalized_leh_hanji = send(
        &handle,
        4,
        pick(CommitScript::Lead, "leh", Some("咧"), "leh", 3),
        &config,
    );
    assert_eq!(
        commit_text(&finalized_leh_hanji.response).as_deref(),
        Some("iáu咧")
    );
    assert_eq!(
        finalized_leh_hanji.response.commit,
        Some(resolution(CommitOutcome::Finalized, "咧", false, false))
    );
}

#[test]
fn roman_first_mixed_script_picks_preserve_script_transition_boundaries() {
    let config = AppConfig {
        is_hanji_first: false,
        ..config_tl()
    };
    let handle = continuous("guaaili", 1, &config);
    for (script, roman, hanji, bytes, display) in [
        (CommitScript::Roman, "guá", "我", 3, "guá aili"),
        (CommitScript::Hanji, "ài", "愛", 2, "guá愛li"),
    ] {
        let result = send(
            &handle,
            1,
            pick(script, roman, Some(hanji), roman, bytes),
            &config,
        );
        let preedit = result.response.effect.iter().find_map(|e| match &e.kind {
            Some(protos::engine::effect::Kind::UpdatePreedit(p)) => Some(p.display.as_str()),
            _ => None,
        });
        assert_eq!(preedit, Some(display));
    }
    let result = send(
        &handle,
        1,
        pick(CommitScript::Roman, "lí", Some("你"), "lí", 2),
        &config,
    );
    assert_eq!(commit_text(&result.response).as_deref(), Some("guá愛lí"));
    assert_eq!(
        result.response.commit,
        Some(resolution(CommitOutcome::Finalized, "lí", true, true))
    );
}

#[test]
fn three_picks_switch_script_twice_in_both_modes() {
    for is_hanji_first in [false, true] {
        let config = AppConfig {
            is_hanji_first,
            ..config_tl()
        };
        let handle = continuous("iaulehleh", 1, &config);
        send(
            &handle,
            1,
            pick(CommitScript::Roman, "iáu", Some("猶"), "iáu", 3),
            &config,
        );
        send(
            &handle,
            1,
            pick(CommitScript::Hanji, "leh", Some("咧"), "leh", 3),
            &config,
        );
        let result = send(
            &handle,
            1,
            pick(CommitScript::Roman, "leh", Some("咧"), "leh", 3),
            &config,
        );
        assert_eq!(commit_text(&result.response).as_deref(), Some("iáu咧leh"));
    }
}

#[test]
fn typed_neutral_run_after_hanji_survives_only_before_roman_pick() {
    for separator in [
        protos::engine::SyllableSeparator::Hyphen,
        protos::engine::SyllableSeparator::None,
        protos::engine::SyllableSeparator::Space,
    ] {
        for roman_tail in [false, true] {
            let config = AppConfig {
                is_hanji_first: true,
                syllable_separator: separator as i32,
                ..config_tl()
            };
            let handle = continuous("kong--leh", 1, &config);
            send(
                &handle,
                1,
                pick(CommitScript::Hanji, "kóng", Some("講"), "kóng", 4),
                &config,
            );
            let result = send(
                &handle,
                1,
                pick(
                    if roman_tail {
                        CommitScript::Roman
                    } else {
                        CommitScript::Hanji
                    },
                    "leh",
                    Some("咧"),
                    "leh",
                    5,
                ),
                &config,
            );
            let expected = if !roman_tail {
                "講咧"
            } else if separator == protos::engine::SyllableSeparator::Hyphen {
                "講--leh"
            } else {
                "講·leh"
            };
            assert_eq!(commit_text(&result.response).as_deref(), Some(expected));
        }
    }
}

#[test]
fn an_untyped_neutral_tone_pick_attaches_to_the_romanization_before_it() {
    // trace: `hoah` = hó (2 bytes) + the dictionary's hanji-less `--ah`
    // (2 bytes, no `-` typed). The piece carries its own `--`, so the
    // commit writes no word space in front of it.
    let config = config_tl();
    let handle = continuous("hoah", 1, &config);
    send(
        &handle,
        1,
        pick(CommitScript::Lead, "hó", Some("好"), "hó", 2),
        &config,
    );
    let result = send(
        &handle,
        1,
        pick(CommitScript::Lead, "--ah", None, "--ah", 2),
        &config,
    );
    assert_eq!(commit_text(&result.response).as_deref(), Some("hó--ah"));
}

#[test]
fn a_one_syllable_reading_of_the_same_buffer_is_no_abbreviation_pick() {
    // trace: `si` read as 是 `sī` — one syllable, never an abbreviation.
    let config = config_tl();
    let applied = send(
        &continuous("si", 1, &config),
        1,
        pick(CommitScript::Lead, "sī", Some("是"), "sī", 2),
        &config,
    );
    assert_eq!(
        applied.learning.usage.map(|usage| usage.abbreviation),
        Some(false)
    );
}

// INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
#[test]
fn leading_hyphen_final_commit_swallows_once_and_respects_separator() {
    use composing::Intent;
    use protos::engine::SyllableSeparator::{Hyphen, None, Space};

    let host_space = protos::engine::HostCursorContext {
        availability: protos::engine::HostContextAvailability::HostContextAvailable as i32,
        caret_matches_arm: true,
        char_before: " ".into(),
        char_after: String::new(),
        can_delete_surrounding: true,
    };
    let armed_continuous = |raw: &str, generation: u64, cfg: &AppConfig| {
        let handle = composing::EngineHandle::new();
        handle
            .handle(
                &protos::engine::ComposingRequest {
                    method: Some(Method::Start(protos::engine::Start { text: "gua".into() })),
                    ..Default::default()
                },
                cfg,
                generation,
            )
            .unwrap();
        handle
            .handle(
                &protos::engine::ComposingRequest {
                    method: Some(Method::CommitRaw(protos::engine::CommitRaw {})),
                    ..Default::default()
                },
                cfg,
                generation,
            )
            .unwrap();
        handle
            .handle(
                &protos::engine::ComposingRequest {
                    method: Some(Method::Start(protos::engine::Start { text: raw.into() })),
                    ..Default::default()
                },
                cfg,
                generation,
            )
            .unwrap();
        handle
    };
    let send_with_cursor =
        |handle: &composing::EngineHandle, generation: u64, method: Method, cfg: &AppConfig| {
            handle
                .handle_learning(
                    &protos::engine::ComposingRequest {
                        method: Some(method),
                        host_cursor: Some(host_space.clone()),
                        ..Default::default()
                    },
                    cfg,
                    generation,
                )
                .unwrap()
        };
    let armed_engine = |raw: &str, cfg: &AppConfig| {
        let mut engine = composing::Engine::new();
        engine.apply(Intent::Start { text: "gua".into() }, cfg);
        engine.apply(Intent::CommitRaw, cfg);
        engine.apply(Intent::Start { text: raw.into() }, cfg);
        engine
    };
    let commit_raw_with_cursor = |engine: &mut composing::Engine, cfg: &AppConfig| {
        engine
            .apply_ranked_with_cursor(Intent::CommitRaw, cfg, Option::None, Some(&host_space))
            .response
    };

    // Candidate pick of `--ah` under default Hyphen separator swallows preceding space
    // and still earns a trailing auto-space when armed + host_cursor verified.
    let config = AppConfig {
        auto_space_enabled: true,
        ..config_tl()
    };
    let unverified = send(
        &armed_continuous("--ah", 1, &config),
        1,
        pick(CommitScript::Lead, "--ah", Option::None, "--ah", 4),
        &config,
    );
    assert!(
        !unverified
            .response
            .commit
            .as_ref()
            .unwrap()
            .swallows_preceding_auto_space
    );

    let handle = armed_continuous("--ah", 1, &config);
    let applied = send_with_cursor(
        &handle,
        1,
        pick(CommitScript::Lead, "--ah", Option::None, "--ah", 4),
        &config,
    );
    let commit = applied.response.commit.as_ref().unwrap();
    assert!(commit.swallows_preceding_auto_space);
    assert!(commit.earns_auto_space);
    assert_eq!(commit_text(&applied.response).as_deref(), Some("--ah"));

    // Partial nail of `--tng` before `khi`: the intermediate nail does NOT swallow,
    // and finalizing the last segment DOES swallow once (whole committed text `--tńg-khì` starts with `-`).
    let handle = armed_continuous("--tngkhi", 2, &config);
    let nailed = send_with_cursor(
        &handle,
        2,
        pick(CommitScript::Lead, "--tńg", Some("--轉"), "tńg", 5),
        &config,
    );
    let nailed_commit = nailed.response.commit.unwrap();
    assert_eq!(nailed_commit.outcome(), CommitOutcome::Nailed);
    assert!(!nailed_commit.swallows_preceding_auto_space);

    let finalized = send_with_cursor(
        &handle,
        2,
        pick(CommitScript::Lead, "-khì", Some("-去"), "khì", 3),
        &config,
    );
    let finalized_commit = finalized.response.commit.unwrap();
    assert_eq!(finalized_commit.outcome(), CommitOutcome::Finalized);
    assert!(finalized_commit.swallows_preceding_auto_space);
    assert!(finalized_commit.earns_auto_space);

    // Untyped leading hyphens: candidate picks starting with `--` swallow even when
    // the raw buffer had no leading `-` (both roman and Hanji, and partial nails).
    let handle = armed_continuous("ah", 10, &config);
    let untyped_ah = send_with_cursor(
        &handle,
        10,
        pick(CommitScript::Lead, "--ah", Option::None, "--ah", 2),
        &config,
    )
    .response
    .commit
    .unwrap();
    assert!(untyped_ah.swallows_preceding_auto_space);
    assert!(untyped_ah.earns_auto_space);

    let hanji_cfg = AppConfig {
        is_hanji_first: true,
        auto_space_enabled: true,
        ..config_tl()
    };
    let handle = armed_continuous("tngkhi", 11, &hanji_cfg);
    let untyped_hanji = send_with_cursor(
        &handle,
        11,
        pick(
            CommitScript::Lead,
            "--tńg-khì",
            Some("--轉-去"),
            "tńg-khì",
            6,
        ),
        &hanji_cfg,
    )
    .response
    .commit
    .unwrap();
    assert!(untyped_hanji.swallows_preceding_auto_space);
    assert!(!untyped_hanji.earns_auto_space);

    let handle = armed_continuous("tngkhi", 12, &config);
    let untyped_nailed = send_with_cursor(
        &handle,
        12,
        pick(CommitScript::Lead, "--tńg", Some("--轉"), "tńg", 3),
        &config,
    )
    .response
    .commit
    .unwrap();
    assert_eq!(untyped_nailed.outcome(), CommitOutcome::Nailed);
    assert!(!untyped_nailed.swallows_preceding_auto_space);
    let untyped_final = send_with_cursor(
        &handle,
        12,
        pick(CommitScript::Lead, "khì", Some("去"), "khì", 3),
        &config,
    )
    .response
    .commit
    .unwrap();
    assert_eq!(untyped_final.outcome(), CommitOutcome::Finalized);
    assert!(untyped_final.swallows_preceding_auto_space);

    // Multi-segment composition whose first segment does NOT open with `-` must NOT
    // swallow when only the final segment opens with `--`.
    let handle = armed_continuous("tsiahah", 13, &config);
    let seg0 = send_with_cursor(
        &handle,
        13,
        pick(CommitScript::Lead, "tsia̍h", Some("食"), "tsia̍h", 5),
        &config,
    )
    .response
    .commit
    .unwrap();
    assert_eq!(seg0.outcome(), CommitOutcome::Nailed);
    let seg1 = send_with_cursor(
        &handle,
        13,
        pick(CommitScript::Lead, "--ah", Option::None, "--ah", 2),
        &config,
    )
    .response
    .commit
    .unwrap();
    assert_eq!(seg1.outcome(), CommitOutcome::Finalized);
    assert!(!seg1.swallows_preceding_auto_space);

    // Romanization-led pick vs Hanji pick (with or without `khinsiann_in_hanji`), and brackets.
    for hanji_first in [false, true] {
        let cfg = AppConfig {
            is_hanji_first: hanji_first,
            auto_space_enabled: true,
            ..config_tl()
        };
        let handle = armed_continuous("--tngkhi", 3, &cfg);
        let applied = send_with_cursor(
            &handle,
            3,
            pick(
                CommitScript::Lead,
                "--tńg-khì",
                Some("--轉-去"),
                "tńg-khì",
                8,
            ),
            &cfg,
        );
        let commit = applied.response.commit.unwrap();
        assert!(
            commit.swallows_preceding_auto_space,
            "hanji_first={hanji_first}"
        );
        assert_eq!(commit.earns_auto_space, !hanji_first);
    }

    // Deleting the leading hyphen before committing keeps the preceding space.
    let mut engine = armed_engine("-ah", &config);
    engine.apply(
        Intent::MoveCaret {
            direction: Some(composing::api::CaretDirection::Start),
        },
        &config,
    );
    // Advance past '-' and delete it.
    engine.apply(
        Intent::MoveCaret {
            direction: Some(composing::api::CaretDirection::Right),
        },
        &config,
    );
    engine.apply(Intent::DeleteBackward, &config);
    let raw_commit = commit_raw_with_cursor(&mut engine, &config);
    assert!(!raw_commit.commit.unwrap().swallows_preceding_auto_space);

    // Standalone hyphen-only buffer (`-`, `--`) via CommitRaw swallows without earning trailing space.
    for raw in ["-", "--"] {
        let mut engine = armed_engine(raw, &config);
        let commit = commit_raw_with_cursor(&mut engine, &config).commit.unwrap();
        assert!(commit.swallows_preceding_auto_space, "{raw}");
        assert!(!commit.earns_auto_space, "{raw}");
    }

    // SyllableSeparator interaction for rendered candidate picks vs CommitRaw.
    for (sep, picked_roman, expected_swallow) in [
        (Hyphen, "--ah", true),
        (None, "·ah", false),
        (Space, "·ah", false),
        (None, "siánn", false),
        (Space, "siánn", false),
    ] {
        let cfg = AppConfig {
            syllable_separator: sep as i32,
            auto_space_enabled: true,
            ..config_tl()
        };
        let raw = if picked_roman == "siánn" {
            "-siann"
        } else {
            "--ah"
        };
        let handle = armed_continuous(raw, 4, &cfg);
        let commit = send_with_cursor(
            &handle,
            4,
            pick(
                CommitScript::Lead,
                picked_roman,
                Option::None,
                raw,
                raw.len() as u32,
            ),
            &cfg,
        )
        .response
        .commit
        .unwrap();
        assert_eq!(
            commit.swallows_preceding_auto_space, expected_swallow,
            "{sep:?} {picked_roman}"
        );

        // Raw Enter keeps the typed `--ah` / `-siann`, so it always starts with `-` and swallows.
        let mut engine = armed_engine(raw, &cfg);
        assert!(
            commit_raw_with_cursor(&mut engine, &cfg)
                .commit
                .unwrap()
                .swallows_preceding_auto_space
        );
    }

    // TPS: D5 exempts TPS from auto-space, so neither Hanji `--轉-去` nor literal `--` swallows.
    let tps = AppConfig {
        input_mode: "tps".into(),
        auto_space_enabled: true,
        ..config_tl()
    };
    let handle = armed_continuous("--ㄚㆷ", 5, &tps);
    let bopomofo_commit = send_with_cursor(
        &handle,
        5,
        pick(CommitScript::Lead, "--ah", Option::None, "--ah", 8),
        &tps,
    )
    .response
    .commit
    .unwrap();
    assert_eq!(bopomofo_commit.document_text, "\u{02d9}ㄚㆷ");
    assert!(!bopomofo_commit.swallows_preceding_auto_space);

    let tps_raw = "--ㄉㆭˋㄎㄧ˪";
    let handle = armed_continuous(tps_raw, 6, &tps);
    let hanji_commit = send_with_cursor(
        &handle,
        6,
        pick(
            CommitScript::Lead,
            "--tńg-khì",
            Some("--轉-去"),
            "--tńg-khì",
            tps_raw.len() as u32,
        ),
        &tps,
    )
    .response
    .commit
    .unwrap();
    assert_eq!(hanji_commit.outcome(), CommitOutcome::Finalized);
    assert!(!hanji_commit.swallows_preceding_auto_space);

    let mut engine = armed_engine("--", &tps);
    assert!(
        !engine
            .apply_ranked_with_cursor(Intent::CommitAsShown, &tps, Option::None, Some(&host_space),)
            .response
            .commit
            .unwrap()
            .swallows_preceding_auto_space
    );
}
