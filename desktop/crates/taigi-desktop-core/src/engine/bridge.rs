//! The envelope round-trip and the per-request config snapshot.

use std::sync::atomic::{AtomicU32, Ordering};

use prost::Message;
use protos::engine::{
    request, response, AppConfig, ErrorCode, HanjiConversion, Request, Response,
    TpsAutoCorrectRules,
};

use super::lexicon::dictionary_toggles;
use crate::settings::{EngineSettings, InputMode, NasalMarkerCaseMode};

static LAST_REQUEST_ID: AtomicU32 = AtomicU32::new(0);

fn next_request_id() -> u32 {
    LAST_REQUEST_ID
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1)
}

/// Encodes one request, dispatches it, and returns the response payload when
/// the engine reported success. `None` means the round-trip FAILED rather than
/// "the engine had nothing to say" — callers must keep the two apart, because
/// a failed round-trip leaves the engine's state untouched and any snapshot
/// synthesized here would contradict it.
///
/// Shared by every slice: envelope, id sequence, error checks and failure log
/// are identical, only the payload case differs.
pub(super) fn roundtrip(
    payload: request::Payload,
    op: &str,
    generation: u64,
    config: Option<AppConfig>,
) -> Option<response::Payload> {
    let request = Request {
        id: next_request_id(),
        generation,
        payload: Some(payload),
        config_snapshot: config,
    };
    let request_id = request.id;
    log::debug!("[engine->] op={op} id={request_id} generation={generation}");

    let response_bytes = dispatch::process_request(&request.encode_to_vec());
    let response = match Response::decode(response_bytes.as_slice()) {
        Ok(response) => response,
        Err(error) => {
            record_failure(op, &format!("response decode failed: {error}"));
            return None;
        }
    };
    // The call is synchronous, so a mismatched id means the response belongs
    // to some other request — reading its payload would apply another
    // operation's state to this one.
    if response.id != request_id {
        record_failure(
            op,
            &format!(
                "response id {} does not match request {request_id}",
                response.id
            ),
        );
        return None;
    }
    let error = ErrorCode::try_from(response.error).unwrap_or(ErrorCode::FailInternal);
    if error != ErrorCode::Ok {
        record_failure(op, &format!("engine returned {error:?}"));
        return None;
    }
    match response.payload {
        Some(payload) => Some(payload),
        None => {
            record_failure(op, "response carried no payload");
            None
        }
    }
}

/// One place for every bridge failure, so a degraded engine is visible in the
/// log instead of surfacing only as candidates that never appear.
pub(super) fn record_failure(op: &str, message: &str) {
    log::error!("[{op}] {message}");
}

/// The one config builder. The engine holds no settings of its own; every
/// request carries the snapshot it should be rendered under.
///
/// Both double-tap folds are unconditional here, unlike iOS and Android where
/// they are user settings: their on-screen keyboards have dedicated `o͘` and
/// `ⁿ` keys, a hardware keyboard has not, so switching the fold off would
/// leave both graphemes untypable in POJ.
///
/// The engine collapses same-roman rows under roman-only
/// (`candidate_display_mode`), separates the romanization's syllables (§49) and
/// cases the nasal marker (§53) in the preedit, the candidate fetch and the
/// next-word filter; the nasal switch is inverted on the wire (proto default =
/// the marker follows the case). The swap flag renders a continuous
/// composition's nailed prefix (`docs/engine/continuous-commit-and-display.md`
/// §10.2) and feeds the next-word decide table, where it suppresses recording
/// for raw-romanization commits (`decide.rs` `decide_word_selected`). Sent by every composing op
/// that renders the composition and by every next-word request, matching iOS;
/// macOS sends this same builder's config.
///
/// Under TPS with Show Candidate Window on, every request asks for the Hanji
/// conversion of the preedit (`desktop-tps-hanji-conversion-roadmap.md` H2;
/// `EngineSettings::is_hanji_conversion_enabled`). The engine reads it only
/// for a TPS composition, so TL and POJ requests never carry it.
///
/// Every request carries the user's dictionary switches: the one source
/// filter the fetch, the conversion walk (a key carries no fetch) and the
/// nailed-join compound oracle read (#772) — and the custom-dictionary
/// setting, which both the fetch and the conversion walk read.
pub(super) fn app_config(settings: &EngineSettings) -> AppConfig {
    let input_mode = if settings.is_sokphah_enabled {
        "sh".to_owned()
    } else {
        settings.input_mode.wire().to_owned()
    };
    AppConfig {
        input_mode,
        oo_doubletap_enabled: true,
        nn_doubletap_enabled: true,
        is_hanji_first: settings.is_hanji_first,
        candidate_display_mode: settings.candidate_display_mode.wire() as i32,
        syllable_separator: settings.syllable_separator.wire() as i32,
        force_lowercase_nasal_marker: settings.nasal_marker_case_mode
            == NasalMarkerCaseMode::AlwaysLowercase,
        nasal_marker_case_mode: settings.nasal_marker_case_mode.wire() as i32,
        tps_or_maps_to_er: super::TPS_OR_MAPS_TO_ER,
        hanji_conversion: settings
            .is_hanji_conversion_enabled
            .then_some(HanjiConversion {}),
        dictionary_sources: Some(dictionary_toggles(&settings.dictionary_sources)),
        custom_dictionary_disabled: !settings.is_custom_dict_enabled,
        c_types_affricate: settings.is_c_affricate_enabled,
        f_types_hyphen: settings.is_f_hyphen_enabled,
        tps_auto_correct_disabled: !settings.is_tps_auto_correct_enabled,
        tps_auto_correct_rules: Some(TpsAutoCorrectRules {
            palatalization: settings.tps_auto_correct_rules.palatalization,
            stop_p: settings.tps_auto_correct_rules.stop_p,
            stop_t: settings.tps_auto_correct_rules.stop_t,
            stop_k: settings.tps_auto_correct_rules.stop_k,
            stop_h: settings.tps_auto_correct_rules.stop_h,
            nasal_m: settings.tps_auto_correct_rules.nasal_m,
            nasal_n: settings.tps_auto_correct_rules.nasal_n,
            nasal_ng: settings.tps_auto_correct_rules.nasal_ng,
            nasal_syllabic_ng: settings.tps_auto_correct_rules.nasal_syllabic_ng,
            syllabic_m_after_initial: settings.tps_auto_correct_rules.syllabic_m_after_initial,
            syllabic_n_after_initial: settings.tps_auto_correct_rules.syllabic_n_after_initial,
            syllabic_ng_after_initial: settings.tps_auto_correct_rules.syllabic_ng_after_initial,
            syllabic_m_before_tone: settings.tps_auto_correct_rules.syllabic_m_before_tone,
            syllabic_ng_before_tone: settings.tps_auto_correct_rules.syllabic_ng_before_tone,
            nasalized_diphthong: settings.tps_auto_correct_rules.nasalized_diphthong,
            tone_eight_dot: settings.tps_auto_correct_rules.tone_eight_dot,
        }),
        khinsiann_in_hanji: settings.is_khinsiann_in_hanji_enabled,
        han_lo_mixed: settings.is_han_lo_mixed_enabled,
        output_both_scripts: settings.is_output_both_scripts,
        auto_space_enabled: settings.is_auto_space_enabled,
        han_lo_auto_space_enabled: settings.is_han_lo_auto_space_enabled,
        han_lo_in_word_hyphen_enabled: settings.is_han_lo_in_word_hyphen_enabled,
        learning_paused: settings.is_learning_paused,
        prefer_poj_output: settings.is_sokphah_enabled && settings.input_mode == InputMode::Poj,
        sh_preedit_syllable_spaces: settings.is_sokphah_enabled
            && settings.sh_preedit_syllable_spaces,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{CandidateDisplayMode, InputMode, SyllableSeparator};
    use protos::engine::CandidateDisplayMode as WireDisplayMode;
    use protos::engine::SyllableSeparator as WireSyllableSeparator;

    #[test]
    fn app_config_carries_the_mode_and_unconditional_doubletaps() {
        let settings = EngineSettings {
            input_mode: InputMode::Poj,
            ..EngineSettings::default()
        };
        let config = app_config(&settings);
        assert_eq!(config.input_mode, "poj");
        assert!(config.oo_doubletap_enabled && config.nn_doubletap_enabled);
        assert_eq!(
            config.candidate_display_mode,
            WireDisplayMode::SideBySide as i32,
            "the default is spelled out, not left Unspecified"
        );
        assert!(!config.is_roman_only_display());
    }

    #[test]
    fn combined_reaches_the_wire_with_the_derived_swap() {
        // trace: the derivation is pinned in `document.rs`; here only the
        // forwarding — the bridge carries the mode and the swap it was handed,
        // and the engine's only normaliser still reads it as "not roman-only".
        let settings = EngineSettings {
            is_hanji_first: true,
            candidate_display_mode: CandidateDisplayMode::Combined,
            ..EngineSettings::default()
        };
        let continuous = app_config(&settings);
        assert_eq!(
            continuous.candidate_display_mode,
            WireDisplayMode::Combined as i32
        );
        assert!(continuous.is_hanji_first);
        assert!(!continuous.is_roman_only_display());
    }

    #[test]
    fn roman_only_reaches_the_config() {
        let settings = EngineSettings {
            candidate_display_mode: CandidateDisplayMode::RomanOnly,
            ..EngineSettings::default()
        };
        assert!(app_config(&settings).is_roman_only_display());
    }

    #[test]
    fn syllable_separator_reaches_the_config() {
        for (separator, wire) in [
            (SyllableSeparator::Hyphen, WireSyllableSeparator::Hyphen),
            (SyllableSeparator::Space, WireSyllableSeparator::Space),
            (SyllableSeparator::None, WireSyllableSeparator::None),
        ] {
            let settings = EngineSettings {
                syllable_separator: separator,
                ..EngineSettings::default()
            };
            assert_eq!(
                app_config(&settings).syllable_separator(),
                wire,
                "{separator:?}"
            );
        }
    }

    // INVARIANT_NASAL_MARKER_CASE_FOLLOWS_THE_SWITCH (behavioral-invariants.md §53)
    #[test]
    fn nasal_marker_case_mode_reaches_the_config_with_legacy_bool_in_sync() {
        use protos::engine::NasalMarkerCaseMode as WireNasalMarkerCaseMode;
        let default = app_config(&EngineSettings::default());
        assert!(
            !default.force_lowercase_nasal_marker,
            "ships FollowPreviousLetter"
        );
        assert_eq!(
            default.nasal_marker_case_mode(),
            WireNasalMarkerCaseMode::FollowPreviousLetter
        );

        let always_lower = app_config(&EngineSettings {
            nasal_marker_case_mode: NasalMarkerCaseMode::AlwaysLowercase,
            ..EngineSettings::default()
        });
        assert!(always_lower.force_lowercase_nasal_marker);
        assert_eq!(
            always_lower.nasal_marker_case_mode(),
            WireNasalMarkerCaseMode::AlwaysLowercase
        );

        let first_n = app_config(&EngineSettings {
            nasal_marker_case_mode: NasalMarkerCaseMode::FollowFirstN,
            ..EngineSettings::default()
        });
        assert!(!first_n.force_lowercase_nasal_marker);
        assert_eq!(
            first_n.nasal_marker_case_mode(),
            WireNasalMarkerCaseMode::FollowFirstN
        );
    }

    #[test]
    fn c_affricate_reaches_the_config() {
        assert!(
            !app_config(&EngineSettings::default()).c_types_affricate,
            "ships OFF"
        );
        let settings = EngineSettings {
            is_c_affricate_enabled: true,
            ..EngineSettings::default()
        };
        assert!(app_config(&settings).c_types_affricate);
    }

    #[test]
    fn f_hyphen_reaches_the_config() {
        assert!(
            !app_config(&EngineSettings::default()).f_types_hyphen,
            "ships OFF"
        );
        let settings = EngineSettings {
            is_f_hyphen_enabled: true,
            ..EngineSettings::default()
        };
        assert!(app_config(&settings).f_types_hyphen);
    }

    #[test]
    fn tps_auto_correct_reaches_the_config_inverted() {
        assert!(
            !app_config(&EngineSettings::default()).tps_auto_correct_disabled,
            "ships ON = wire default false"
        );
        let mut settings = EngineSettings {
            is_tps_auto_correct_enabled: false,
            ..EngineSettings::default()
        };
        settings.tps_auto_correct_rules.stop_h = false;
        let config = app_config(&settings);
        assert!(config.tps_auto_correct_disabled);
        assert!(!config.tps_auto_correct_rules.unwrap().stop_h);
    }

    #[test]
    fn app_config_carries_the_swap_flag() {
        let settings = EngineSettings {
            is_hanji_first: true,
            ..EngineSettings::default()
        };
        let swapped = app_config(&settings);
        assert!(swapped.is_hanji_first);
        assert!(!swapped.output_both_scripts, "brackets off by default");
        let roman_first = EngineSettings {
            is_hanji_first: false,
            ..EngineSettings::default()
        };
        assert!(!app_config(&roman_first).is_hanji_first);
    }

    #[test]
    fn auto_space_flags_reach_the_config() {
        let default = app_config(&EngineSettings::default());
        assert!(!default.auto_space_enabled);
        assert!(!default.han_lo_auto_space_enabled);
        assert!(!default.han_lo_in_word_hyphen_enabled);

        let settings = EngineSettings {
            is_auto_space_enabled: true,
            is_han_lo_auto_space_enabled: true,
            is_han_lo_in_word_hyphen_enabled: true,
            ..EngineSettings::default()
        };
        let cfg = app_config(&settings);
        assert!(cfg.auto_space_enabled);
        assert!(cfg.han_lo_auto_space_enabled);
        assert!(cfg.han_lo_in_word_hyphen_enabled);
    }

    #[test]
    fn app_config_carries_annotate_in_brackets() {
        let settings = EngineSettings {
            is_output_both_scripts: true,
            ..EngineSettings::default()
        };
        assert!(app_config(&settings).output_both_scripts);
    }

    #[test]
    fn the_conversion_switch_carries_the_hanji_conversion_request() {
        // trace: `app_config` maps `is_hanji_conversion_enabled` straight onto
        // `hanji_conversion`; which settings turn it on is
        // `SettingsDocument::engine_settings`'s rule.
        let settings = EngineSettings {
            input_mode: InputMode::Tps,
            ..EngineSettings::default()
        };
        assert_eq!(app_config(&settings).hanji_conversion, None);
        let converting = EngineSettings {
            is_hanji_conversion_enabled: true,
            ..settings
        };
        assert_eq!(
            app_config(&converting).hanji_conversion,
            Some(HanjiConversion {})
        );
    }

    #[test]
    fn the_custom_dictionary_setting_rides_the_config() {
        let on = EngineSettings::default();
        assert!(on.is_custom_dict_enabled);
        assert!(!app_config(&on).custom_dictionary_disabled);
        let off = EngineSettings {
            is_custom_dict_enabled: false,
            ..EngineSettings::default()
        };
        assert!(app_config(&off).custom_dictionary_disabled);
    }

    #[test]
    fn app_config_forwards_khinsiann_in_hanji() {
        let off = EngineSettings::default();
        assert!(!off.is_khinsiann_in_hanji_enabled);
        assert!(!app_config(&off).khinsiann_in_hanji);
        let on = EngineSettings {
            is_khinsiann_in_hanji_enabled: true,
            ..EngineSettings::default()
        };
        assert!(app_config(&on).khinsiann_in_hanji);
    }

    #[test]
    fn app_config_forwards_han_lo_mixed() {
        let off = EngineSettings::default();
        assert!(!off.is_han_lo_mixed_enabled);
        assert!(!app_config(&off).han_lo_mixed);
        let on = EngineSettings {
            is_han_lo_mixed_enabled: true,
            ..EngineSettings::default()
        };
        assert!(app_config(&on).han_lo_mixed);
    }

    #[test]
    fn every_mode_carries_the_dictionary_switches() {
        for mode in [InputMode::Tl, InputMode::Poj, InputMode::Tps] {
            let mut settings = EngineSettings {
                input_mode: mode,
                ..EngineSettings::default()
            };
            settings.dictionary_sources.taihoa = false;
            let sources = app_config(&settings)
                .dictionary_sources
                .expect("the compound oracle reads the switches");
            assert!(!sources.taihoa && sources.kautian, "{mode:?}");
        }
    }

    #[test]
    fn learning_paused_reaches_the_config() {
        assert!(!app_config(&EngineSettings::default()).learning_paused);
        let paused = EngineSettings {
            is_learning_paused: true,
            ..EngineSettings::default()
        };
        assert!(app_config(&paused).learning_paused);
    }

    #[test]
    fn sokphah_and_prefer_poj_output_reach_the_wire() {
        let tl_sh = EngineSettings {
            input_mode: InputMode::Tl,
            is_sokphah_enabled: true,
            ..EngineSettings::default()
        };
        let config = app_config(&tl_sh);
        assert_eq!(config.input_mode, "sh");
        assert!(!config.prefer_poj_output);

        let poj_sh = EngineSettings {
            input_mode: InputMode::Poj,
            is_sokphah_enabled: true,
            ..EngineSettings::default()
        };
        let config = app_config(&poj_sh);
        assert_eq!(config.input_mode, "sh");
        assert!(config.prefer_poj_output);

        let poj_plain = EngineSettings {
            input_mode: InputMode::Poj,
            is_sokphah_enabled: false,
            ..EngineSettings::default()
        };
        let config = app_config(&poj_plain);
        assert_eq!(config.input_mode, "poj");
        assert!(!config.prefer_poj_output);
        assert!(!config.sh_preedit_syllable_spaces);

        let spaced_sh = EngineSettings {
            input_mode: InputMode::Tl,
            is_sokphah_enabled: true,
            sh_preedit_syllable_spaces: true,
            ..EngineSettings::default()
        };
        assert!(app_config(&spaced_sh).sh_preedit_syllable_spaces);

        let spaced_plain = EngineSettings {
            input_mode: InputMode::Tl,
            is_sokphah_enabled: false,
            sh_preedit_syllable_spaces: true,
            ..EngineSettings::default()
        };
        assert!(!app_config(&spaced_plain).sh_preedit_syllable_spaces);
    }

    #[test]
    fn successive_request_ids_differ_and_start_non_zero() {
        let a = next_request_id();
        let b = next_request_id();
        assert_ne!(a, b);
        assert_ne!(a, 0);
    }
}
