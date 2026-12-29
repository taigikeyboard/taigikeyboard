//! Engine-owned 2-slot auto-space provenance FSM and commit/idle verdicts
//! (`docs/architecture/auto-space-revamp-roadmap.md` D1, D5, D6, D9–D11, D13).

use phonetics::api::{
    ends_with_ascii_digit, is_attaching_punctuation, is_han_lo_alphanumeric_boundary,
    is_spaced_punctuation, leading_script, starts_with_han_lo_alphanumeric, trailing_script,
    BoundaryScript,
};
use protos::engine::{
    AppConfig, AutoSpaceArmKind, HostContextAvailability, HostCursorContext, IdleAutoSpaceAction,
    IdleAutoSpaceResolution, ResolveIdleKey, SyllableSeparator,
};

use crate::commit_text::should_append_space;

/// Two-slot auto-space provenance kept inside `EngineState` so a generation
/// mismatch reset (`Engine::reset`) clears both slots silently.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct AutoSpaceState {
    pub idle_arm: AutoSpaceArmKind,
    pub composing_arm: AutoSpaceArmKind,
}

impl Default for AutoSpaceState {
    fn default() -> Self {
        Self {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        }
    }
}

/// Verdict computed for a finalizing commit transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CommitAutoSpaceVerdict {
    pub swallows: bool,
    pub prepends: bool,
    pub appends: bool,
    pub next_arm: AutoSpaceArmKind,
}

fn host_verified_space(host_cursor: Option<&HostCursorContext>) -> bool {
    host_cursor.is_some_and(|h| {
        h.availability() == HostContextAvailability::HostContextAvailable
            && h.caret_matches_arm
            && h.can_delete_surrounding
            // Strict ASCII space check for destructive swallows (D10).
            && h.char_before == " "
    })
}

fn is_horizontal_whitespace(c: char) -> bool {
    c.is_whitespace()
        && !matches!(
            c,
            '\n' | '\r' | '\u{000B}' | '\u{000C}' | '\u{0085}' | '\u{2028}' | '\u{2029}'
        )
}

/// True when `char_after` is horizontal whitespace (including `\u{00A0}` NBSP
/// and `\u{3000}` ideographic space) or attaching punctuation (D10 best-effort
/// 1-char look-ahead). Line and paragraph breaks (`\n`, `\r`, `\u{2028}`,
/// `\u{2029}`, etc.) do not suppress because multi-line fields and Chromium
/// `contenteditable` editors place them immediately after the caret.
pub(crate) fn char_after_suppresses_trailing(host_cursor: Option<&HostCursorContext>) -> bool {
    let Some(h) =
        host_cursor.filter(|h| h.availability() == HostContextAvailability::HostContextAvailable)
    else {
        return false;
    };
    !h.char_after.is_empty()
        && (h
            .char_after
            .chars()
            .next()
            .is_some_and(is_horizontal_whitespace)
            || is_attaching_punctuation(&h.char_after)
            // A closer already to the right of the caret needs no extra gap.
            // Keep this look-ahead separate from typed punctuation: inserting
            // a straight opening quote must not swallow a preceding space.
            || matches!(h.char_after.as_str(), "〉" | "》" | "’" | "”" | "\""))
}

fn has_armed_space(arm: AutoSpaceArmKind) -> bool {
    matches!(
        arm,
        AutoSpaceArmKind::AutoSpaceArmRomanSpace | AutoSpaceArmKind::AutoSpaceArmBracketSpace
    )
}

fn should_prepend_han_lo_space(
    text: &str,
    prev_arm: AutoSpaceArmKind,
    host_cursor: Option<&HostCursorContext>,
) -> bool {
    if text.is_empty() {
        return false;
    }
    let text_is_hanji = leading_script(text) == BoundaryScript::Hanji;
    let text_is_alnum = starts_with_han_lo_alphanumeric(text);
    if !text_is_hanji && !text_is_alnum {
        return false;
    }
    match host_cursor.map(|h| (h, h.availability())) {
        Some((h, HostContextAvailability::HostContextAvailable)) => {
            is_han_lo_alphanumeric_boundary(&h.char_before, text)
        }
        Some((_, HostContextAvailability::HostContextSelection)) => false,
        _ => prev_arm == AutoSpaceArmKind::AutoSpaceArmBareHanji && text_is_alnum,
    }
}

fn should_prepend_digit_to_roman_space(
    text: &str,
    host_cursor: Option<&HostCursorContext>,
) -> bool {
    if leading_script(text) != BoundaryScript::Latin {
        return false;
    }
    matches!(
        host_cursor.map(|h| (h, h.availability())),
        Some((h, HostContextAvailability::HostContextAvailable))
            if ends_with_ascii_digit(&h.char_before)
    )
}

/// Compute swallow / prepend / trailing-append / `next_arm` for a finalizing
/// commit of `committed_text` relative to `prev_arm` (`composing_arm` for
/// compositions, `idle_arm` for `CommitPrediction`).
///
/// Destructive swallows strictly require provenance arm + host verification
/// (`host_cursor` present and reporting a collapsed caret after ASCII space).
pub(crate) fn resolve_commit_auto_space(
    prev_arm: AutoSpaceArmKind,
    committed_text: &str,
    is_bracketed: bool,
    is_candidate_or_prediction: bool,
    config: &AppConfig,
    host_cursor: Option<&HostCursorContext>,
) -> CommitAutoSpaceVerdict {
    if config.is_tps_layout() {
        return CommitAutoSpaceVerdict {
            swallows: false,
            prepends: false,
            appends: false,
            next_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
    }

    let auto_on = config.effective_auto_space();
    let han_lo_on = config.effective_han_lo_auto_space();
    let bracket_on = config.effective_bracket_spacing();
    let spacing_live = auto_on || bracket_on;

    let swallows = {
        let is_leading_hyphen = committed_text.starts_with('-');
        let is_roman_space_then_hanji = prev_arm == AutoSpaceArmKind::AutoSpaceArmRomanSpace
            && auto_on
            && !han_lo_on
            && leading_script(committed_text) == BoundaryScript::Hanji;
        has_armed_space(prev_arm)
            && spacing_live
            && (is_leading_hyphen || is_roman_space_then_hanji)
            && host_verified_space(host_cursor)
    };

    let prepends = !swallows
        && ((han_lo_on && should_prepend_han_lo_space(committed_text, prev_arm, host_cursor))
            || (auto_on && should_prepend_digit_to_roman_space(committed_text, host_cursor)));

    let suppress_trailing = char_after_suppresses_trailing(host_cursor);
    let (appends, next_arm) = if is_candidate_or_prediction
        && bracket_on
        && (is_bracketed || trailing_script(committed_text) == BoundaryScript::Latin)
        && should_append_space(committed_text)
    {
        let appends = !suppress_trailing;
        let next_arm = if appends {
            if is_bracketed || !auto_on {
                AutoSpaceArmKind::AutoSpaceArmBracketSpace
            } else {
                AutoSpaceArmKind::AutoSpaceArmRomanSpace
            }
        } else {
            AutoSpaceArmKind::AutoSpaceArmNone
        };
        (appends, next_arm)
    } else if auto_on
        && trailing_script(committed_text) == BoundaryScript::Latin
        && should_append_space(committed_text)
    {
        let appends = !suppress_trailing;
        let next_arm = if appends {
            AutoSpaceArmKind::AutoSpaceArmRomanSpace
        } else {
            AutoSpaceArmKind::AutoSpaceArmNone
        };
        (appends, next_arm)
    } else if han_lo_on && trailing_script(committed_text) == BoundaryScript::Hanji {
        (false, AutoSpaceArmKind::AutoSpaceArmBareHanji)
    } else {
        (false, AutoSpaceArmKind::AutoSpaceArmNone)
    };

    CommitAutoSpaceVerdict {
        swallows,
        prepends,
        appends,
        next_arm,
    }
}

/// Resolve an idle key (`ResolveIdleKey`) against `state.idle_arm` and `host_cursor`.
pub(crate) fn resolve_idle_key(
    req: &ResolveIdleKey,
    state: &mut AutoSpaceState,
    config: &AppConfig,
    host_cursor: Option<&HostCursorContext>,
) -> IdleAutoSpaceResolution {
    if config.is_tps_layout() {
        disarm(state);
        return IdleAutoSpaceResolution {
            action: IdleAutoSpaceAction::IdleAutoSpaceNone as i32,
            replacement_text: String::new(),
            next_arm: AutoSpaceArmKind::AutoSpaceArmNone as i32,
        };
    }

    let auto_on = config.effective_auto_space();
    let han_lo_on = config.effective_han_lo_auto_space();
    let bracket_on = config.effective_bracket_spacing();
    let spacing_live = auto_on || bracket_on;
    let idle_arm = state.idle_arm;

    let resolution = if req.is_bare_space {
        let host_allows_bare_space_swallow = host_cursor.is_some_and(|h| {
            h.caret_matches_arm
                && match h.availability() {
                    HostContextAvailability::HostContextAvailable => h.char_before == " ",
                    // Terminals lacking surrounding-text capability allow non-destructive
                    // bare-space swallow (`SwallowOnly`); capable clients with an outdated
                    // or missing report must refuse.
                    HostContextAvailability::HostContextUnavailable => !h.can_delete_surrounding,
                    HostContextAvailability::HostContextSelection => false,
                    HostContextAvailability::HostContextUnspecified => false,
                }
        });
        if has_armed_space(idle_arm) && spacing_live && host_allows_bare_space_swallow {
            IdleAutoSpaceResolution {
                action: IdleAutoSpaceAction::IdleAutoSpaceSwallowPrecedingSpaceOnly as i32,
                replacement_text: String::new(),
                next_arm: AutoSpaceArmKind::AutoSpaceArmNone as i32,
            }
        } else {
            IdleAutoSpaceResolution {
                action: IdleAutoSpaceAction::IdleAutoSpaceNone as i32,
                replacement_text: String::new(),
                next_arm: AutoSpaceArmKind::AutoSpaceArmNone as i32,
            }
        }
    } else if !req.is_external_text && phonetics::api::is_joiner_punctuation(&req.text) {
        if idle_arm == AutoSpaceArmKind::AutoSpaceArmRomanSpace
            && spacing_live
            && config.syllable_separator() != SyllableSeparator::Space
            && host_verified_space(host_cursor)
        {
            IdleAutoSpaceResolution {
                action: IdleAutoSpaceAction::IdleAutoSpaceSwapPrecedingSpaceWithText as i32,
                replacement_text: req.text.clone(),
                next_arm: AutoSpaceArmKind::AutoSpaceArmNone as i32,
            }
        } else {
            IdleAutoSpaceResolution {
                action: IdleAutoSpaceAction::IdleAutoSpaceNone as i32,
                replacement_text: String::new(),
                next_arm: AutoSpaceArmKind::AutoSpaceArmNone as i32,
            }
        }
    } else if !req.is_external_text && is_attaching_punctuation(&req.text) {
        if has_armed_space(idle_arm) && spacing_live && host_verified_space(host_cursor) {
            let spaced =
                is_spaced_punctuation(&req.text) && !char_after_suppresses_trailing(host_cursor);
            let replacement_text = if spaced {
                format!("{} ", req.text)
            } else {
                req.text.clone()
            };
            let next_arm = if spaced {
                AutoSpaceArmKind::AutoSpaceArmBracketSpace
            } else {
                AutoSpaceArmKind::AutoSpaceArmNone
            };
            IdleAutoSpaceResolution {
                action: IdleAutoSpaceAction::IdleAutoSpaceSwapPrecedingSpaceWithText as i32,
                replacement_text,
                next_arm: next_arm as i32,
            }
        } else {
            IdleAutoSpaceResolution {
                action: IdleAutoSpaceAction::IdleAutoSpaceNone as i32,
                replacement_text: String::new(),
                next_arm: AutoSpaceArmKind::AutoSpaceArmNone as i32,
            }
        }
    } else {
        let should_prepend =
            han_lo_on && should_prepend_han_lo_space(&req.text, idle_arm, host_cursor);
        let next_arm = arm_after_plain_text(&req.text, han_lo_on);
        if should_prepend {
            IdleAutoSpaceResolution {
                action: IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText as i32,
                replacement_text: format!(" {}", req.text),
                next_arm: next_arm as i32,
            }
        } else {
            IdleAutoSpaceResolution {
                action: IdleAutoSpaceAction::IdleAutoSpaceNone as i32,
                replacement_text: String::new(),
                next_arm: next_arm as i32,
            }
        }
    };

    state.idle_arm = resolution.next_arm();
    state.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
    resolution
}

/// Clear both `idle_arm` and `composing_arm` (focus loss, caret jump, reset, TPS).
pub(crate) fn disarm(state: &mut AutoSpaceState) {
    state.idle_arm = AutoSpaceArmKind::AutoSpaceArmNone;
    state.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
}

/// Record an external commit so `idle_arm` reflects its trailing script.
pub(crate) fn record_external_commit(text: &str, state: &mut AutoSpaceState, config: &AppConfig) {
    state.idle_arm = if config.is_tps_layout() {
        AutoSpaceArmKind::AutoSpaceArmNone
    } else {
        arm_after_plain_text(text, config.effective_han_lo_auto_space())
    };
    state.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
}

pub(crate) fn arm_after_plain_text(text: &str, han_lo_enabled: bool) -> AutoSpaceArmKind {
    if han_lo_enabled && trailing_script(text) == BoundaryScript::Hanji {
        AutoSpaceArmKind::AutoSpaceArmBareHanji
    } else {
        AutoSpaceArmKind::AutoSpaceArmNone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(mode: &str, s1: bool, s2: bool, s3: bool, brackets: bool) -> AppConfig {
        AppConfig {
            input_mode: mode.to_owned(),
            auto_space_enabled: s1,
            han_lo_auto_space_enabled: s2,
            han_lo_in_word_hyphen_enabled: s3,
            output_both_scripts: brackets,
            ..AppConfig::default()
        }
    }

    fn host(before: &str, after: &str, caret_matches: bool, can_delete: bool) -> HostCursorContext {
        HostCursorContext {
            availability: HostContextAvailability::HostContextAvailable as i32,
            caret_matches_arm: caret_matches,
            char_before: before.to_owned(),
            char_after: after.to_owned(),
            can_delete_surrounding: can_delete,
        }
    }

    fn unavailable() -> HostCursorContext {
        HostCursorContext {
            availability: HostContextAvailability::HostContextUnavailable as i32,
            ..HostCursorContext::default()
        }
    }

    #[test]
    fn tps_is_fully_exempt_and_disarms() {
        let tps = cfg("tps", true, true, true, true);
        let h = host(" ", "", true, true);
        let v = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            "guá",
            true,
            true,
            &tps,
            Some(&h),
        );
        assert_eq!(
            v,
            CommitAutoSpaceVerdict {
                swallows: false,
                prepends: false,
                appends: false,
                next_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            }
        );

        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmBracketSpace,
        };
        let r = resolve_idle_key(
            &ResolveIdleKey {
                text: ",".to_owned(),
                is_bare_space: false,
                is_external_text: false,
            },
            &mut st,
            &tps,
            Some(&h),
        );
        assert_eq!(r.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);
        assert_eq!(st, AutoSpaceState::default());
    }

    #[test]
    fn destructive_swallow_requires_arm_and_host_verification() {
        let on_no_hanlo = cfg("tl", true, false, false, false);

        // RomanSpace + Hanji with HanLo OFF swallows only when host verifies space + caret + delete.
        let ok = host(" ", "", true, true);
        assert!(
            resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmRomanSpace,
                "人",
                false,
                true,
                &on_no_hanlo,
                Some(&ok),
            )
            .swallows
        );
        // No arm → never eat user space.
        assert!(
            !resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmNone,
                "人",
                false,
                true,
                &on_no_hanlo,
                Some(&ok),
            )
            .swallows
        );
        // Unavailable / mismatched caret / cannot delete / NBSP → decline swallow.
        for bad in [
            unavailable(),
            host(" ", "", false, true),
            host(" ", "", true, false),
            host("\u{00A0}", "", true, true),
            host("a", "", true, true),
        ] {
            assert!(
                !resolve_commit_auto_space(
                    AutoSpaceArmKind::AutoSpaceArmRomanSpace,
                    "--ah",
                    false,
                    true,
                    &on_no_hanlo,
                    Some(&bad),
                )
                .swallows,
                "must decline swallow for {bad:?}"
            );
        }
        // BracketSpace never swallows before Hanji (D11), even when HanLo OFF.
        assert!(
            !resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmBracketSpace,
                "我 (guá)",
                true,
                true,
                &on_no_hanlo,
                Some(&ok),
            )
            .swallows
        );
        // BracketSpace still swallows before leading '-'.
        assert!(
            resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmBracketSpace,
                "--ah",
                false,
                true,
                &on_no_hanlo,
                Some(&ok),
            )
            .swallows
        );
        // With HanLo ON, RomanSpace before Hanji keeps the space.
        let hanlo_on = cfg("tl", true, true, false, false);
        assert!(
            !resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmRomanSpace,
                "人",
                false,
                true,
                &hanlo_on,
                Some(&ok),
            )
            .swallows
        );
    }

    #[test]
    fn non_destructive_prepend_uses_host_then_bare_hanji_fallback() {
        let hanlo_on = cfg("tl", true, true, false, false);
        // Hanji| -> Roman
        let v1 = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmNone,
            "guá",
            false,
            true,
            &hanlo_on,
            Some(&host("我", "", false, false)),
        );
        assert!(v1.prepends);
        assert!(v1.appends);
        assert_eq!(v1.next_arm, AutoSpaceArmKind::AutoSpaceArmRomanSpace);

        // Roman| -> Hanji
        let v2 = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmNone,
            "人",
            false,
            true,
            &hanlo_on,
            Some(&host("á", "", false, false)),
        );
        assert!(v2.prepends);
        assert!(!v2.appends);
        assert_eq!(v2.next_arm, AutoSpaceArmKind::AutoSpaceArmBareHanji);

        // Never Roman| -> Roman without arm (D10)
        assert!(
            !resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmNone,
                "lâi",
                false,
                true,
                &hanlo_on,
                Some(&host("á", "", false, false)),
            )
            .prepends
        );

        // Unavailable falls back to BareHanji -> Latin
        assert!(
            resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmBareHanji,
                "guá",
                false,
                true,
                &hanlo_on,
                Some(&unavailable()),
            )
            .prepends
        );
        assert!(
            !resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmBareHanji,
                "人",
                false,
                true,
                &hanlo_on,
                Some(&unavailable()),
            )
            .prepends
        );
    }

    #[test]
    fn period_moves_before_auto_space_without_leaving_a_gap_inside_paired_marks() {
        let config = cfg("tl", true, false, false, false);
        let period = ResolveIdleKey {
            text: ".".to_owned(),
            is_bare_space: false,
            is_external_text: false,
        };
        for (after, expected) in [
            ("", ". "),
            ("《", ". "),
            ("》", "."),
            ("〉", "."),
            ("’", "."),
            ("”", "."),
            ("\"", "."),
        ] {
            let mut state = AutoSpaceState {
                idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
                composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            };
            let cursor = host(" ", after, true, true);
            let result = resolve_idle_key(&period, &mut state, &config, Some(&cursor));
            assert_eq!(
                result.action(),
                IdleAutoSpaceAction::IdleAutoSpaceSwapPrecedingSpaceWithText
            );
            assert_eq!(result.replacement_text, expected, "following {after:?}");
        }
    }

    #[test]
    fn paired_marks_keep_word_spacing_but_not_a_gap_at_the_close() {
        for auto in [true, false] {
            let config = cfg("tl", auto, false, false, false);
            for (left, right) in [
                ("（", "）"),
                ("「", "」"),
                ("〈", "〉"),
                ("《", "》"),
                ("(", ")"),
                ("’", "’"),
                ("”", "”"),
                ("\"", "\""),
            ] {
                for before in [left, " "] {
                    let v = resolve_commit_auto_space(
                        AutoSpaceArmKind::AutoSpaceArmNone,
                        "guá",
                        false,
                        true,
                        &config,
                        Some(&host(before, right, false, true)),
                    );
                    assert!(!v.appends, "extra space before {right}");
                    assert_eq!(v.next_arm, AutoSpaceArmKind::AutoSpaceArmNone);
                }
            }
            for after in ["", "l", "「", "《", "（"] {
                let v = resolve_commit_auto_space(
                    AutoSpaceArmKind::AutoSpaceArmNone,
                    "guá",
                    false,
                    true,
                    &config,
                    Some(&host("", after, false, true)),
                );
                assert_eq!(v.appends, auto);
            }
        }
    }

    #[test]
    fn char_after_suppresses_trailing_space_before_whitespace_nbsp_or_attaching_punct() {
        let on = cfg("tl", true, false, false, false);
        for after in [" ", "\u{00A0}", "\t", "\u{3000}", ",", "，", "。", "？"] {
            let v = resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmNone,
                "guá",
                false,
                true,
                &on,
                Some(&host("", after, false, true)),
            );
            assert!(!v.appends, "should suppress after={after:?}");
            assert_eq!(v.next_arm, AutoSpaceArmKind::AutoSpaceArmNone);
        }
        // Line and paragraph breaks do not suppress trailing auto-space.
        for after in [
            "(", "\n", "\r", "\u{000B}", "\u{000C}", "\u{0085}", "\u{2028}", "\u{2029}",
        ] {
            let v = resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmNone,
                "guá",
                false,
                true,
                &on,
                Some(&host("", after, false, true)),
            );
            assert!(v.appends, "must not suppress after={after:?}");
            assert_eq!(v.next_arm, AutoSpaceArmKind::AutoSpaceArmRomanSpace);
        }
    }

    #[test]
    fn idle_key_handles_space_swallow_punct_swap_and_mobile_english_prepend() {
        let on = cfg("tl", true, true, false, false);
        let ok = host(" ", "", true, true);

        // Bare space swallow
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let r = resolve_idle_key(
            &ResolveIdleKey {
                text: " ".to_owned(),
                is_bare_space: true,
                is_external_text: false,
            },
            &mut st,
            &on,
            Some(&ok),
        );
        assert_eq!(
            r.action(),
            IdleAutoSpaceAction::IdleAutoSpaceSwallowPrecedingSpaceOnly
        );
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // Half-width punct swap re-arms; full-width clears arm; char_after whitespace suppresses trailing space.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let r_half = resolve_idle_key(
            &ResolveIdleKey {
                text: ",".to_owned(),
                is_bare_space: false,
                is_external_text: false,
            },
            &mut st,
            &on,
            Some(&ok),
        );
        assert_eq!(
            r_half.action(),
            IdleAutoSpaceAction::IdleAutoSpaceSwapPrecedingSpaceWithText
        );
        assert_eq!(r_half.replacement_text, ", ");
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmBracketSpace);

        // Following Hanji commit under (S1=ON, S2=OFF) keeps the space after ','.
        let on_no_hanlo = cfg("tl", true, false, false, false);
        assert!(
            !resolve_commit_auto_space(st.idle_arm, "好", false, true, &on_no_hanlo, Some(&ok),)
                .swallows
        );

        let r_suppressed = resolve_idle_key(
            &ResolveIdleKey {
                text: "?".to_owned(),
                is_bare_space: false,
                is_external_text: false,
            },
            &mut st,
            &on,
            Some(&host(" ", "\u{00A0}", true, true)),
        );
        assert_eq!(r_suppressed.replacement_text, "?");
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // Line breaks after a spaced-punctuation swap must not suppress trailing space.
        for after in ["\n", "\r", "\u{2028}", "\u{2029}"] {
            let mut st_nl = AutoSpaceState {
                idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
                composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            };
            let r_nl = resolve_idle_key(
                &ResolveIdleKey {
                    text: "?".to_owned(),
                    is_bare_space: false,
                    is_external_text: false,
                },
                &mut st_nl,
                &on,
                Some(&host(" ", after, true, true)),
            );
            assert_eq!(
                r_nl.action(),
                IdleAutoSpaceAction::IdleAutoSpaceSwapPrecedingSpaceWithText,
                "after={after:?}"
            );
            assert_eq!(r_nl.replacement_text, "? ", "after={after:?}");
            assert_eq!(
                st_nl.idle_arm,
                AutoSpaceArmKind::AutoSpaceArmBracketSpace,
                "after={after:?}"
            );
        }

        // Mobile English prepend after Hanji (D13)
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let r_en = resolve_idle_key(
            &ResolveIdleKey {
                text: "hello".to_owned(),
                is_bare_space: false,
                is_external_text: true,
            },
            &mut st,
            &on,
            Some(&host("我", "", false, false)),
        );
        assert_eq!(
            r_en.action(),
            IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText
        );
        assert_eq!(r_en.replacement_text, " hello");
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // Fallback when host context unavailable
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let r_en_fb = resolve_idle_key(
            &ResolveIdleKey {
                text: "hello".to_owned(),
                is_bare_space: false,
                is_external_text: true,
            },
            &mut st,
            &on,
            Some(&unavailable()),
        );
        assert_eq!(
            r_en_fb.action(),
            IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText
        );
        assert_eq!(r_en_fb.replacement_text, " hello");
    }

    #[test]
    fn mixed_han_lo_cross_commit_follows_actual_script_edges_under_hanlo_off() {
        let on_no_hanlo = cfg("tl", true, false, false, false);
        let ok = host(" ", "", true, true);

        // guá␣ + 啥mih -> swallows preceding space, appends trailing space
        let v1 = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            "啥mih",
            false,
            true,
            &on_no_hanlo,
            Some(&ok),
        );
        assert!(v1.swallows);
        assert!(!v1.prepends);
        assert!(v1.appends);
        assert_eq!(v1.next_arm, AutoSpaceArmKind::AutoSpaceArmRomanSpace);

        // guá␣ + m̄好 -> keeps preceding space; HanLo OFF does not arm BareHanji.
        let v2 = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            "m̄好",
            false,
            true,
            &on_no_hanlo,
            Some(&ok),
        );
        assert!(!v2.swallows);
        assert!(!v2.prepends);
        assert!(!v2.appends);
        assert_eq!(v2.next_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // With HanLo ON, trailing Hanji arms BareHanji.
        let on_hanlo = cfg("tl", true, true, false, false);
        let v3 = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            "m̄好",
            false,
            true,
            &on_hanlo,
            Some(&ok),
        );
        assert_eq!(v3.next_arm, AutoSpaceArmKind::AutoSpaceArmBareHanji);
    }

    #[test]
    fn idle_bare_space_swallow_handles_terminal_swallow_only_and_refuses_outdated_capable_client() {
        let on = cfg("tl", true, false, false, false);
        let req = ResolveIdleKey {
            text: " ".to_owned(),
            is_bare_space: true,
            is_external_text: false,
        };

        // Available + matching caret + space before, even without delete capability → swallow.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let r = resolve_idle_key(&req, &mut st, &on, Some(&host(" ", "", true, false)));
        assert_eq!(
            r.action(),
            IdleAutoSpaceAction::IdleAutoSpaceSwallowPrecedingSpaceOnly
        );
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // Unavailable + matching caret + cannot delete (Linux terminal) → SwallowOnly.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let terminal = HostCursorContext {
            availability: HostContextAvailability::HostContextUnavailable as i32,
            caret_matches_arm: true,
            char_before: String::new(),
            char_after: String::new(),
            can_delete_surrounding: false,
        };
        let r = resolve_idle_key(&req, &mut st, &on, Some(&terminal));
        assert_eq!(
            r.action(),
            IdleAutoSpaceAction::IdleAutoSpaceSwallowPrecedingSpaceOnly
        );
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // Unavailable + can_delete_surrounding (capable client, outdated/missing report) → refuse.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let outdated_capable = HostCursorContext {
            availability: HostContextAvailability::HostContextUnavailable as i32,
            caret_matches_arm: true,
            char_before: String::new(),
            char_after: String::new(),
            can_delete_surrounding: true,
        };
        let r = resolve_idle_key(&req, &mut st, &on, Some(&outdated_capable));
        assert_eq!(r.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // Unavailable + mismatched caret → refuse even on terminal.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let moved_terminal = HostCursorContext {
            caret_matches_arm: false,
            ..terminal
        };
        let r = resolve_idle_key(&req, &mut st, &on, Some(&moved_terminal));
        assert_eq!(r.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);
    }

    fn selection() -> HostCursorContext {
        HostCursorContext {
            availability: HostContextAvailability::HostContextSelection as i32,
            ..HostCursorContext::default()
        }
    }

    #[test]
    fn active_selection_suppresses_swallows_and_bare_hanji_prepend() {
        let hanlo_on = cfg("tl", true, true, false, false);
        let sel = selection();

        // Commit finalizing while replacing a selection must not prepend via BareHanji
        // and must not swallow a preceding space.
        let v = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmBareHanji,
            "guá",
            false,
            true,
            &hanlo_on,
            Some(&sel),
        );
        assert!(!v.prepends);
        assert!(!v.swallows);

        let v_swallow = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            "--ah",
            false,
            true,
            &hanlo_on,
            Some(&sel),
        );
        assert!(!v_swallow.swallows);
        assert!(!v_swallow.prepends);

        // Idle bare Space over a selection must not swallow.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let r_space = resolve_idle_key(
            &ResolveIdleKey {
                text: " ".to_owned(),
                is_bare_space: true,
                is_external_text: false,
            },
            &mut st,
            &hanlo_on,
            Some(&HostCursorContext {
                caret_matches_arm: true,
                can_delete_surrounding: false,
                ..sel.clone()
            }),
        );
        assert_eq!(r_space.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);

        // Idle external/English text replacing a selection must not prepend via BareHanji.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let r_ext = resolve_idle_key(
            &ResolveIdleKey {
                text: "hello".to_owned(),
                is_bare_space: false,
                is_external_text: true,
            },
            &mut st,
            &hanlo_on,
            Some(&sel),
        );
        assert_eq!(r_ext.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);
    }

    #[test]
    fn idle_khinsiann_dot_joiner_swaps_only_roman_space_outside_space_separator() {
        let ok = host(" ", "", true, true);
        let req = ResolveIdleKey {
            text: "\u{00b7}".to_owned(),
            is_bare_space: false,
            is_external_text: false,
        };

        // Hyphen and None separators replace RomanSpace with bare `·` and clear the arm.
        for sep in [SyllableSeparator::Hyphen, SyllableSeparator::None] {
            let config = AppConfig {
                syllable_separator: sep as i32,
                ..cfg("tl", true, false, false, false)
            };
            let mut st = AutoSpaceState {
                idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
                composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            };
            let r = resolve_idle_key(&req, &mut st, &config, Some(&ok));
            assert_eq!(
                r.action(),
                IdleAutoSpaceAction::IdleAutoSpaceSwapPrecedingSpaceWithText,
                "sep={sep:?}"
            );
            assert_eq!(r.replacement_text, "\u{00b7}", "sep={sep:?}");
            assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);
        }

        // Space separator keeps the space (`hōo ·guá`).
        let space_cfg = AppConfig {
            syllable_separator: SyllableSeparator::Space as i32,
            ..cfg("tl", true, false, false, false)
        };
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let r = resolve_idle_key(&req, &mut st, &space_cfg, Some(&ok));
        assert_eq!(r.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // BracketSpace, TPS, and unverified host never replace the space.
        let hyphen_cfg = AppConfig {
            syllable_separator: SyllableSeparator::Hyphen as i32,
            ..cfg("tl", true, false, false, false)
        };
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmBracketSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        assert_eq!(
            resolve_idle_key(&req, &mut st, &hyphen_cfg, Some(&ok)).action(),
            IdleAutoSpaceAction::IdleAutoSpaceNone
        );
        let tps_cfg = AppConfig {
            syllable_separator: SyllableSeparator::Hyphen as i32,
            ..cfg("tps", true, true, true, true)
        };
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        assert_eq!(
            resolve_idle_key(&req, &mut st, &tps_cfg, Some(&ok)).action(),
            IdleAutoSpaceAction::IdleAutoSpaceNone
        );
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        assert_eq!(
            resolve_idle_key(&req, &mut st, &hyphen_cfg, Some(&unavailable())).action(),
            IdleAutoSpaceAction::IdleAutoSpaceNone
        );
    }

    #[test]
    fn abort_to_idle_clears_destructive_arms_and_keeps_bare_hanji() {
        for destructive in [
            AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            AutoSpaceArmKind::AutoSpaceArmBracketSpace,
            AutoSpaceArmKind::AutoSpaceArmNone,
        ] {
            let mut state = crate::EngineState::default();
            state.auto_space.composing_arm = destructive;
            state.auto_space.idle_arm = AutoSpaceArmKind::AutoSpaceArmRomanSpace;
            crate::transition::abort_to_idle(&mut state, Vec::new());
            assert_eq!(
                state.auto_space.idle_arm,
                AutoSpaceArmKind::AutoSpaceArmNone
            );
            assert_eq!(
                state.auto_space.composing_arm,
                AutoSpaceArmKind::AutoSpaceArmNone
            );
        }

        let mut state = crate::EngineState::default();
        state.auto_space.composing_arm = AutoSpaceArmKind::AutoSpaceArmBareHanji;
        crate::transition::abort_to_idle(&mut state, Vec::new());
        assert_eq!(
            state.auto_space.idle_arm,
            AutoSpaceArmKind::AutoSpaceArmBareHanji
        );
        assert_eq!(
            state.auto_space.composing_arm,
            AutoSpaceArmKind::AutoSpaceArmNone
        );
    }

    #[test]
    fn idle_alphanumeric_prepends_han_lo_space_without_trailing_arm() {
        let hanlo_on = cfg("tl", true, true, false, false);
        let hanlo_off = cfg("tl", true, false, false, false);
        let tps = cfg("tps", true, true, true, true);

        // Idle pass-through (is_external_text: false) Latin and ASCII digits prepend after Hanji.
        for text in ["q", "W", "1"] {
            let mut st = AutoSpaceState::default();
            let res = resolve_idle_key(
                &ResolveIdleKey {
                    text: text.to_owned(),
                    is_bare_space: false,
                    is_external_text: false,
                },
                &mut st,
                &hanlo_on,
                Some(&host("我", "", false, false)),
            );
            assert_eq!(
                res.action(),
                IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText,
                "{text}"
            );
            assert_eq!(res.replacement_text, format!(" {text}"));
            assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);
        }

        // Unavailable falls back to BareHanji once, then clears so chained keys stay adjacent.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        let q = resolve_idle_key(
            &ResolveIdleKey {
                text: "q".to_owned(),
                is_bare_space: false,
                is_external_text: false,
            },
            &mut st,
            &hanlo_on,
            Some(&unavailable()),
        );
        assert_eq!(
            q.action(),
            IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText
        );
        assert_eq!(q.replacement_text, " q");
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);
        let w = resolve_idle_key(
            &ResolveIdleKey {
                text: "w".to_owned(),
                is_bare_space: false,
                is_external_text: false,
            },
            &mut st,
            &hanlo_on,
            Some(&unavailable()),
        );
        assert_eq!(w.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);

        // Selection suppresses prepend even with BareHanji armed.
        let mut st = AutoSpaceState {
            idle_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
            composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
        };
        assert_eq!(
            resolve_idle_key(
                &ResolveIdleKey {
                    text: "q".to_owned(),
                    is_bare_space: false,
                    is_external_text: false,
                },
                &mut st,
                &hanlo_on,
                Some(&selection()),
            )
            .action(),
            IdleAutoSpaceAction::IdleAutoSpaceNone
        );

        // Latin, digit, or space before the caret never prepends.
        for before in ["q", "1", " "] {
            let mut st = AutoSpaceState::default();
            assert_eq!(
                resolve_idle_key(
                    &ResolveIdleKey {
                        text: "w".to_owned(),
                        is_bare_space: false,
                        is_external_text: false,
                    },
                    &mut st,
                    &hanlo_on,
                    Some(&host(before, "", false, false)),
                )
                .action(),
                IdleAutoSpaceAction::IdleAutoSpaceNone,
                "before={before:?}"
            );
        }

        // RomanSpace (guá␣) + q or 1 neither swallows nor prepends, and disarms.
        for text in ["q", "1"] {
            let mut st = AutoSpaceState {
                idle_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
                composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            };
            let res = resolve_idle_key(
                &ResolveIdleKey {
                    text: text.to_owned(),
                    is_bare_space: false,
                    is_external_text: false,
                },
                &mut st,
                &hanlo_on,
                Some(&host(" ", "", true, true)),
            );
            assert_eq!(res.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);
            assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);
        }

        // Han-Lo OFF, TPS, full-width digits, and opening punctuation never prepend.
        for (cfg, text) in [
            (&hanlo_off, "q"),
            (&hanlo_off, "1"),
            (&tps, "q"),
            (&tps, "1"),
            (&hanlo_on, "５"),
            (&hanlo_on, "("),
        ] {
            let mut st = AutoSpaceState {
                idle_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
                composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            };
            assert_eq!(
                resolve_idle_key(
                    &ResolveIdleKey {
                        text: text.to_owned(),
                        is_bare_space: false,
                        is_external_text: false,
                    },
                    &mut st,
                    cfg,
                    Some(&host("我", "", false, false)),
                )
                .action(),
                IdleAutoSpaceAction::IdleAutoSpaceNone,
                "text={text:?}"
            );
            assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);
        }

        // Mobile English (is_external_text: true) digit after Hanji also prepends.
        let mut st = AutoSpaceState::default();
        let res_ext_digit = resolve_idle_key(
            &ResolveIdleKey {
                text: "1".to_owned(),
                is_bare_space: false,
                is_external_text: true,
            },
            &mut st,
            &hanlo_on,
            Some(&host("我", "", false, false)),
        );
        assert_eq!(
            res_ext_digit.action(),
            IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText
        );
        assert_eq!(res_ext_digit.replacement_text, " 1");
        assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmNone);

        // Idle/external Hanji after ASCII digit or Latin letter prepends and arms BareHanji.
        for before in ["0", "a", "é"] {
            let mut st = AutoSpaceState::default();
            let res = resolve_idle_key(
                &ResolveIdleKey {
                    text: "箍".to_owned(),
                    is_bare_space: false,
                    is_external_text: false,
                },
                &mut st,
                &hanlo_on,
                Some(&host(before, "", false, false)),
            );
            assert_eq!(
                res.action(),
                IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText,
                "before={before:?}"
            );
            assert_eq!(res.replacement_text, " 箍");
            assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmBareHanji);
        }

        // Full-width digit before Hanji or active selection suppresses idle Hanji prepend.
        for h in [host("５", "", false, false), selection()] {
            let mut st = AutoSpaceState {
                idle_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
                composing_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            };
            let res = resolve_idle_key(
                &ResolveIdleKey {
                    text: "箍".to_owned(),
                    is_bare_space: false,
                    is_external_text: false,
                },
                &mut st,
                &hanlo_on,
                Some(&h),
            );
            assert_eq!(res.action(), IdleAutoSpaceAction::IdleAutoSpaceNone);
            assert_eq!(st.idle_arm, AutoSpaceArmKind::AutoSpaceArmBareHanji);
        }
    }

    #[test]
    fn commit_han_lo_prepend_includes_ascii_digits_without_trailing_arm() {
        let hanlo_on = cfg("tl", true, true, false, false);
        let hanlo_off = cfg("tl", true, false, false, false);
        let tps = cfg("tps", true, true, true, true);

        // 100| + 箍 -> "100 箍" (prepends, no trailing space, arms BareHanji).
        let v = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmNone,
            "箍",
            false,
            true,
            &hanlo_on,
            Some(&host("0", "", false, true)),
        );
        assert_eq!(
            v,
            CommitAutoSpaceVerdict {
                swallows: false,
                prepends: true,
                appends: false,
                next_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
            }
        );

        // 100| + 啥mih -> prepends AND appends trailing RomanSpace.
        let v = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmNone,
            "啥mih",
            false,
            true,
            &hanlo_on,
            Some(&host("0", "", false, true)),
        );
        assert_eq!(
            v,
            CommitAutoSpaceVerdict {
                swallows: false,
                prepends: true,
                appends: true,
                next_arm: AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            }
        );

        // Bare Latin| -> Alnum and Digit| -> Digit never prepend.
        for (before, commit, expected_appends, expected_arm) in [
            ("a", "guá", true, AutoSpaceArmKind::AutoSpaceArmRomanSpace),
            ("0", "110", false, AutoSpaceArmKind::AutoSpaceArmNone),
            ("a", "110", false, AutoSpaceArmKind::AutoSpaceArmNone),
        ] {
            let v = resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmNone,
                commit,
                false,
                true,
                &hanlo_on,
                Some(&host(before, "", false, true)),
            );
            assert_eq!(
                v,
                CommitAutoSpaceVerdict {
                    swallows: false,
                    prepends: false,
                    appends: expected_appends,
                    next_arm: expected_arm,
                },
                "before={before:?} commit={commit:?}"
            );
        }

        // 我| + 110 / 3C 產品 -> prepends, never appends trailing auto-space for digits.
        let v_110 = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmNone,
            "110",
            false,
            true,
            &hanlo_on,
            Some(&host("我", "", false, true)),
        );
        assert_eq!(
            v_110,
            CommitAutoSpaceVerdict {
                swallows: false,
                prepends: true,
                appends: false,
                next_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            }
        );
        let v_3c = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmNone,
            "3C 產品",
            false,
            true,
            &hanlo_on,
            Some(&host("我", "", false, true)),
        );
        assert_eq!(
            v_3c,
            CommitAutoSpaceVerdict {
                swallows: false,
                prepends: true,
                appends: false,
                next_arm: AutoSpaceArmKind::AutoSpaceArmBareHanji,
            }
        );

        // Unavailable host + BareHanji fallback prepends for digit-opening commits.
        for commit in ["110", "3C 產品"] {
            let v = resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmBareHanji,
                commit,
                false,
                true,
                &hanlo_on,
                Some(&unavailable()),
            );
            assert!(v.prepends, "commit={commit:?}");
            assert!(!v.appends, "commit={commit:?}");
        }

        // Full-width digit, selection, Han-Lo OFF, and TPS never prepend.
        for (cfg, commit, h) in [
            (&hanlo_on, "箍", host("５", "", false, true)),
            (&hanlo_on, "箍", selection()),
            (&hanlo_on, "110", selection()),
            (&hanlo_off, "箍", host("0", "", false, true)),
            (&hanlo_off, "110", host("我", "", false, true)),
            (&tps, "箍", host("0", "", false, true)),
            (&tps, "110", host("我", "", false, true)),
        ] {
            let v = resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmBareHanji,
                commit,
                false,
                true,
                cfg,
                Some(&h),
            );
            assert!(!v.prepends, "commit={commit:?} h={h:?}");
        }

        // RomanSpace + "110" under (ON, OFF) with verified space never swallows.
        let v_no_swallow = resolve_commit_auto_space(
            AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            "110",
            false,
            true,
            &hanlo_off,
            Some(&host(" ", "", true, true)),
        );
        assert!(!v_no_swallow.swallows);
        assert!(!v_no_swallow.prepends);
        assert!(!v_no_swallow.appends);
    }

    #[test]
    fn digit_before_roman_commit_prepends_under_switch_one_only_and_never_on_idle_keys() {
        let off = cfg("tl", false, false, false, false);
        let off_brackets = cfg("tl", false, false, false, true);
        let on_off = cfg("tl", true, false, false, false);
        let on_on_off = cfg("tl", true, true, false, false);
        let on_on_on = cfg("tl", true, true, true, false);
        let tps = cfg("tps", true, true, true, true);

        // (ON, OFF, *): Digit| -> Roman-opening commits prepend; Hanji-opening commits do not.
        for (commit, is_bracketed, expected_appends, expected_arm) in [
            (
                "khoo",
                false,
                true,
                AutoSpaceArmKind::AutoSpaceArmRomanSpace,
            ),
            ("guá", false, true, AutoSpaceArmKind::AutoSpaceArmRomanSpace),
            ("m̄好", false, false, AutoSpaceArmKind::AutoSpaceArmNone),
            (
                "tâi-gí (台語)",
                true,
                false,
                AutoSpaceArmKind::AutoSpaceArmNone,
            ),
        ] {
            let v = resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmNone,
                commit,
                is_bracketed,
                true,
                &on_off,
                Some(&host("0", "", false, true)),
            );
            assert_eq!(
                v,
                CommitAutoSpaceVerdict {
                    swallows: false,
                    prepends: true,
                    appends: expected_appends,
                    next_arm: expected_arm,
                },
                "(ON, OFF) commit={commit:?}"
            );
        }
        for (commit, is_bracketed) in [("箍", false), ("啥mih", false), ("台語 (tâi-gí)", true)]
        {
            assert!(
                !resolve_commit_auto_space(
                    AutoSpaceArmKind::AutoSpaceArmNone,
                    commit,
                    is_bracketed,
                    true,
                    &on_off,
                    Some(&host("0", "", false, true)),
                )
                .prepends,
                "(ON, OFF) must not prepend Hanji commit={commit:?}"
            );
        }

        // (ON, ON, OFF) and (ON, ON, ON): both Roman-opening and Hanji-opening commits prepend.
        for c in [&on_on_off, &on_on_on] {
            for (commit, expected_appends, expected_arm) in [
                ("khoo", true, AutoSpaceArmKind::AutoSpaceArmRomanSpace),
                ("m̄好", false, AutoSpaceArmKind::AutoSpaceArmBareHanji),
                ("箍", false, AutoSpaceArmKind::AutoSpaceArmBareHanji),
                ("啥mih", true, AutoSpaceArmKind::AutoSpaceArmRomanSpace),
            ] {
                let v = resolve_commit_auto_space(
                    AutoSpaceArmKind::AutoSpaceArmNone,
                    commit,
                    false,
                    true,
                    c,
                    Some(&host("0", "", false, true)),
                );
                assert_eq!(
                    v,
                    CommitAutoSpaceVerdict {
                        swallows: false,
                        prepends: true,
                        appends: expected_appends,
                        next_arm: expected_arm,
                    },
                    "cfg={c:?} commit={commit:?}"
                );
            }
        }

        // (OFF, *, *) (with or without Brackets) and TPS never prepend.
        for c in [&off, &off_brackets, &tps] {
            for (commit, is_bracketed) in [("guá", false), ("tâi-gí (台語)", true)] {
                assert!(
                    !resolve_commit_auto_space(
                        AutoSpaceArmKind::AutoSpaceArmNone,
                        commit,
                        is_bracketed,
                        true,
                        c,
                        Some(&host("0", "", false, true)),
                    )
                    .prepends,
                    "cfg={c:?} commit={commit:?}"
                );
            }
        }

        // Neutral/hyphen/digit openings, full-width digits, selection, and unavailable never prepend.
        for (commit, h) in [
            ("--ah", host("0", "", false, true)),
            ("-siann", host("0", "", false, true)),
            ("·ah", host("0", "", false, true)),
            ("110", host("0", "", false, true)),
            ("guá", host("５", "", false, true)),
            ("guá", selection()),
            ("guá", unavailable()),
        ] {
            assert!(
                !resolve_commit_auto_space(
                    AutoSpaceArmKind::AutoSpaceArmNone,
                    commit,
                    false,
                    true,
                    &on_on_off,
                    Some(&h),
                )
                .prepends,
                "commit={commit:?} h={h:?}"
            );
        }

        // Look-ahead still suppresses trailing space independently of Digit| -> Roman prepend.
        assert_eq!(
            resolve_commit_auto_space(
                AutoSpaceArmKind::AutoSpaceArmNone,
                "guá",
                false,
                true,
                &on_off,
                Some(&host("0", ",", false, true)),
            ),
            CommitAutoSpaceVerdict {
                swallows: false,
                prepends: true,
                appends: false,
                next_arm: AutoSpaceArmKind::AutoSpaceArmNone,
            }
        );

        // Idle keys (Telex / mobile English) after ASCII digit stay unspaced (3C, 3d, 5G).
        for c in [&on_off, &on_on_off] {
            for text in ["c", "d"] {
                for is_external_text in [false, true] {
                    let mut st = AutoSpaceState::default();
                    let res = resolve_idle_key(
                        &ResolveIdleKey {
                            text: text.to_owned(),
                            is_bare_space: false,
                            is_external_text,
                        },
                        &mut st,
                        c,
                        Some(&host("0", "", false, false)),
                    );
                    assert_eq!(
                        res.action(),
                        IdleAutoSpaceAction::IdleAutoSpaceNone,
                        "cfg={c:?} text={text:?} ext={is_external_text}"
                    );
                }
            }
        }
    }
}
