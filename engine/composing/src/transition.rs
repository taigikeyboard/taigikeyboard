//! Transition function: `(state, intent, config) → ComposingResponse`.
//! No logging, no FFI, no platform types. The dispatcher in `requests.rs`
//! runs this and returns the response to callers. It reads the installed
//! lexicon in two places — the compound oracle of the nailed join
//! (`nailed::nailed_prefix`) and, when the request asks for it, the Hanji
//! conversion of a TPS tail (`crate::conversion`) — so the preedit depends on
//! the lexicon as well as on `(state, intent, config)`, and, through a
//! conversion walk, on the user's learned counts the request supplies
//! ([`Frequency`]).
//!
//! Effect ordering matters; iOS/Android downstream wrappers consume effects
//! in proto-list order. `prost` preserves order on `repeated Effect` fields.
//!
//! `Phase::Continuous` (v3.5.8) follows **Model B** (mainstream-aligned —
//! librime / khiin-rs / azooKey; see
//! `docs/engine/continuous-commit-and-display.md` §10): nailed segments are **NOT**
//! in the host document. The whole composition — `Σ nailed[i].display_text`
//! followed by the derived display of the pending `raw` tail — occupies a
//! single marked / preedit region until a hard finalize (Enter / final-commit
//! / external-suggestion commit), which writes the whole composition to the
//! document in one `CommitTextReplacingPreedit`. A candidate tap *nails* a
//! segment inside the composition (no document write). `ComposingResponse.
//! preedit` therefore carries the **whole composition** during Continuous;
//! tests inspect `nailed` via `Engine::snapshot_state`. Under a Hanji
//! conversion the preedit shows the tail converted ([`phase_preedit`]): a
//! pick keeps composing ([`nail_pick_keeping_composition`]), and the desktop
//! commits with `CommitAsShown` / `CommitAsTyped`; `CommitRaw` and the legacy
//! pick write what they always wrote.

use crate::api::{
    Applied, CaretDirection, CommitScript, ComposingLearning, ContinuousPick, ConversionFrequency,
    EngineState, Intent, ListedAbbreviations, ListingBasis, ListingScope, NailedSegment, Phase,
    Usage,
};
use crate::commit_text::{
    commit_resolution, finalized_composition_resolution, resolve_commit_text,
};
use crate::conversion::{next_raw_span, PreviousTail, WordListStart};
use crate::derived::{
    buffer_input_mode, derived_display, display_caret_utf16, learning_text,
    strip_tps_separator_markers,
};
use crate::nailed::{combined_display, join_nailed_prefix_and_tail, nailed_prefix};
use protos::engine::composing_response::Preedit;
use protos::engine::effect;
use protos::engine::AppConfig;
use protos::engine::{
    AutoSpaceArmKind, ClearCandidates, ClearPreeditWithoutCommit, CommitOutcome,
    CommitTextReplacingPreedit, ComposingResponse, Effect, HostCursorContext, RefreshCandidates,
    ResetCandidateContext, UpdatePreedit,
};

mod payloads;

pub(crate) use payloads::{association_roman, mark_taught_next_word};
use payloads::{
    learned_composition, next_word_clear_for_new_composing, next_word_nailed_terminal,
    next_word_terminal,
};

/// The user's learned counts a Hanji conversion walk ranks with; `None` walks
/// neutral (`crate::conversion::convert`).
type Frequency<'a> = Option<&'a dyn ConversionFrequency>;

/// Apply `intent` against `state`, mutate, return the proto response and
/// the phrase a final commit taught (§50). `listed` is read by a pick
/// ([`ListedAbbreviations`]), never written here.
pub(crate) fn apply(
    state: &mut EngineState,
    intent: Intent,
    config: &AppConfig,
    frequency: Frequency<'_>,
    listed: Option<&ListedAbbreviations>,
    host_cursor: Option<&HostCursorContext>,
) -> Applied {
    let response = match intent {
        Intent::Start { text } => match &state.phase {
            Phase::Continuous { .. } => start_under_continuous(state, text, config, frequency),
            Phase::Idle => begin_composition(state, text, config, frequency),
        },
        Intent::Append { ch } => {
            let ch = crate::affricate::expand(ch, config);
            let ch = crate::f_hyphen::expand(ch, config);
            match &state.phase {
                Phase::Idle => begin_composition(state, ch, config, frequency),
                Phase::Continuous {
                    raw, caret, nailed, ..
                } => append_continuous(
                    state,
                    raw.clone(),
                    *caret,
                    nailed.clone(),
                    &ch,
                    config,
                    frequency,
                ),
            }
        }
        Intent::AppendHyphen => {
            return apply(
                state,
                Intent::Append {
                    ch: "-".to_string(),
                },
                config,
                frequency,
                listed,
                host_cursor,
            )
        }
        Intent::DeleteBackward => delete_backward(state, config, frequency),
        Intent::CommitRaw => commit_raw(state, config, host_cursor),
        Intent::CommitPreeditThenInsertExternal { text } => match &state.phase {
            Phase::Continuous { .. } => commit_preedit_then_insert_external_under_continuous(
                state,
                text,
                config,
                host_cursor,
            ),
            Phase::Idle => insert_external_when_idle(state, text, config),
        },
        Intent::ConfirmCompositionThenInsert { candidate, text } => {
            return confirm_composition_then_insert(
                state,
                candidate,
                &text,
                config,
                frequency,
                listed,
                host_cursor,
            );
        }
        Intent::Reset => reset(state, config),
        // FetchAtPos is a read-only query that needs lexicon state; the
        // dispatcher short-circuits before reaching `apply`. Reaching
        // here means a caller bypassed dispatch (test path or future
        // refactor) — return a snapshot rather than panic so the
        // invariant "transition is total" holds (Codex post-impl
        // continuous_phase findings #2/#3 pattern).
        Intent::FetchAtPos { .. } => snapshot(state, config),
        Intent::CommitContinuous {
            canonical_text,
            association_tl,
            hanji,
            consumed_bytes,
            syllable_count,
            script,
            roman,
            listing_token,
        } => {
            let pick = SegmentPick {
                canonical_text,
                association_tl,
                hanji,
                consumed_bytes,
                syllable_count,
            };
            return commit_continuous(
                state,
                pick,
                script,
                &roman,
                listing_token,
                config,
                frequency,
                listed,
                host_cursor,
            )
            .0;
        }
        Intent::CommitPrediction {
            script,
            roman,
            hanji,
            canonical_tl,
            canonical_text,
        } => {
            return commit_prediction(
                state,
                script,
                &roman,
                hanji,
                canonical_tl,
                canonical_text,
                config,
                host_cursor,
            )
        }
        Intent::TelexKey { key } => telex_key(state, &key, config, frequency),
        Intent::TpsKey { key } => tps_key(state, &key, config, frequency),
        Intent::TpsCycle { rings } => tps_cycle(state, &rings, config, frequency),
        Intent::TpsManualConvert {
            include_inn_variant,
        } => tps_manual_convert(state, include_inn_variant, config, frequency),
        Intent::EditBoundaryBeforeSuffix { suffix, remove } => {
            edit_boundary_before_suffix(state, &suffix, remove, config, frequency)
        }
        Intent::MoveCaret { direction } => move_caret(state, direction, config, frequency),
        Intent::CommitAsShown => return commit_as_shown(state, config, host_cursor),
        Intent::CommitAsTyped => commit_as_typed(state, config),
        Intent::ResolveIdleKey(req) => {
            let resolution = crate::auto_space::resolve_idle_key(
                &req,
                &mut state.auto_space,
                config,
                host_cursor,
            );
            let mut resp = snapshot(state, config);
            resp.idle_auto_space = Some(resolution);
            resp
        }
        Intent::DisarmAutoSpace => {
            crate::auto_space::disarm(&mut state.auto_space);
            snapshot(state, config)
        }
        Intent::RecordExternalCommit { text } => {
            crate::auto_space::record_external_commit(&text, &mut state.auto_space, config);
            snapshot(state, config)
        }
    };
    response.into()
}

/// `Intent::TelexKey` — edit the chunk before the caret through
/// `telex::apply_telex_key` (the key acts on the syllable being typed, which
/// is whatever ends that chunk) and keep the rest of the pending tail; a
/// `None` edit is a no-op. Under Continuous the nailed segments stay
/// untouched and the preedit re-renders the whole composition; selection
/// resets as a fresh typing step does. No Telex key acts while idle: a tone
/// has nothing to mark.
fn telex_key(
    state: &mut EngineState,
    key: &str,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    match &state.phase {
        Phase::Idle => noop(state, config),
        Phase::Continuous {
            raw, caret, nailed, ..
        } => match telex_before_caret(raw, *caret, key) {
            Some((next, caret)) => {
                step_continuous(state, next, caret, nailed.clone(), config, frequency)
            }
            None => noop(state, config),
        },
    }
}

/// `Intent::MoveCaret` — step the caret one char inside the pending tail
/// (under a shown Hanji conversion, one word over a converted word), or jump
/// it to the tail's start / end. Outside a TPS Hanji conversion, moving the
/// caret changes the caret-scoped candidate list, so the answer carries
/// `UpdatePreedit` followed by `RefreshCandidates`; stepping left from `0`
/// with a segment nailed un-nails it with [`UnnailedCaret::AfterIt`]. Under a
/// TPS Hanji conversion, the answer carries `UpdatePreedit` and NO
/// `RefreshCandidates`, and stepping left from `0` re-opens with
/// [`UnnailedCaret::BeforeIt`]. `Start` never un-nails. A tail the request
/// converts and the phase holds no conversion for is walked first; a new
/// conversion is answered with `UpdatePreedit` even when the step meets an edge.
fn move_caret(
    state: &mut EngineState,
    direction: Option<CaretDirection>,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    let is_converting = matches!(
        &state.phase,
        Phase::Continuous { raw, nailed, .. }
            if crate::conversion::is_requested_for_composition(nailed, raw, config)
    );
    if let Phase::Continuous {
        raw, caret, nailed, ..
    } = &state.phase
    {
        let reopens = direction == Some(CaretDirection::Left) && *caret == 0 && !nailed.is_empty();
        if reopens {
            let unnailed_caret = if is_converting {
                UnnailedCaret::BeforeIt
            } else {
                UnnailedCaret::AfterIt
            };
            let (nailed, tail) = (nailed.clone(), raw.clone());
            return unnail_last(state, nailed, tail, unnailed_caret, config, frequency);
        }
    }
    // A tail the request converts that holds no conversion for it (another
    // source filter, or the switch was off) is walked first, so the step
    // goes over its words and never the other way.
    let mut is_newly_converted = false;
    if let Phase::Continuous {
        raw,
        caret,
        nailed,
        conversion,
    } = &state.phase
    {
        let is_shown = conversion
            .as_ref()
            .is_some_and(|conversion| conversion.is_for(config));
        if !is_shown && crate::conversion::is_requested(raw, config) {
            let (raw, caret, nailed) = (raw.clone(), *caret, nailed.clone());
            set_continuous_walked_afresh(state, raw, caret, nailed, config, frequency);
            is_newly_converted = matches!(
                state.phase,
                Phase::Continuous {
                    conversion: Some(_),
                    ..
                }
            );
        }
    }
    let moved = match &state.phase {
        Phase::Idle => None,
        Phase::Continuous {
            raw,
            caret,
            nailed,
            conversion,
        } => direction
            .and_then(|direction| match direction {
                CaretDirection::Start | CaretDirection::End => step_caret(raw, *caret, direction),
                CaretDirection::Left | CaretDirection::Right => conversion
                    .as_ref()
                    .filter(|conversion| conversion.is_for(config))
                    .and_then(|conversion| conversion.step_over_word(*caret, direction))
                    .or_else(|| step_caret(raw, *caret, direction)),
            })
            .map(|next| (raw.clone(), next, nailed.clone())),
    };
    let has_moved = moved.is_some();
    if let Some((raw, caret, nailed)) = moved {
        set_continuous(state, raw, caret, nailed, config, frequency);
    }
    let mut resp = snapshot(state, config);
    if has_moved || is_newly_converted {
        if let Some(preedit) = &resp.preedit {
            resp.effect.push(update_preedit(preedit));
        }
        if has_moved && !is_converting {
            resp.effect.push(refresh_candidates());
        }
    }
    resp
}

/// `Intent::EditBoundaryBeforeSuffix` — atomically insert (`remove = false`)
/// or remove (`remove = true`) a single ASCII `-` immediately before `suffix`
/// at the end of the pending tail, moving the caret to the end and emitting
/// one `UpdatePreedit` + `RefreshCandidates`.
fn edit_boundary_before_suffix(
    state: &mut EngineState,
    suffix: &str,
    remove: bool,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    let Phase::Continuous { raw, nailed, .. } = &state.phase else {
        return noop(state, config);
    };
    if suffix.is_empty() || !raw.ends_with(suffix) {
        return noop(state, config);
    }
    let boundary = raw.len() - suffix.len();
    let new_raw = if remove {
        if !raw[..boundary].ends_with('-') {
            return noop(state, config);
        }
        let mut next = String::with_capacity(raw.len() - 1);
        next.push_str(&raw[..boundary - 1]);
        next.push_str(suffix);
        next
    } else {
        let mut next = String::with_capacity(raw.len() + 1);
        next.push_str(&raw[..boundary]);
        next.push('-');
        next.push_str(suffix);
        next
    };
    let new_caret = new_raw.len();
    step_continuous(state, new_raw, new_caret, nailed.clone(), config, frequency)
}

// Pending-tail edits around the caret. `caret` is a char boundary in
// `0..=raw.len()`; each returns the new buffer and the new caret.

fn insert_at_caret(raw: &str, caret: usize, text: &str) -> (String, usize) {
    let mut next = String::with_capacity(raw.len() + text.len());
    next.push_str(&raw[..caret]);
    next.push_str(text);
    next.push_str(&raw[caret..]);
    (next, caret + text.len())
}

/// `None` when nothing precedes the caret.
fn delete_before_caret(raw: &str, caret: usize) -> Option<(String, usize)> {
    let removed = raw[..caret].chars().next_back()?;
    let start = caret - removed.len_utf8();
    let mut next = String::with_capacity(raw.len());
    next.push_str(&raw[..start]);
    next.push_str(&raw[caret..]);
    Some((next, start))
}

fn replace_before_caret(raw: &str, caret: usize, replacement: &str) -> Option<(String, usize)> {
    let (next, caret) = delete_before_caret(raw, caret)?;
    Some(insert_at_caret(&next, caret, replacement))
}

/// Telex key on the chunk before the caret; the tail after it rides along.
fn telex_before_caret(raw: &str, caret: usize, key: &str) -> Option<(String, usize)> {
    let prefix = crate::telex::apply_telex_key(&raw[..caret], key)?;
    let next_caret = prefix.len();
    let mut next = prefix;
    next.push_str(&raw[caret..]);
    Some((next, next_caret))
}

/// The TPS Space key's marker in the raw buffer (§31).
const TPS_SEPARATOR: &str = " ";

/// TPS key on the chunk before the caret; the tail after it rides along.
/// `None` when the key changes nothing: an empty key, or a separator where
/// nothing precedes the caret or where a tone mark or a separator sits on
/// either side of it (the syllable is already closed, or the separator would
/// part a syllable from its own tone mark).
fn tps_key_before_caret(
    raw: &str,
    caret: usize,
    key: &str,
    rules: phonetics::TpsAutoCorrectConfig,
) -> Option<(String, usize)> {
    let prefix = &raw[..caret];
    if key == TPS_SEPARATOR {
        let closes_syllable = |c: char| c == ' ' || phonetics::is_tps_tone_mark(c);
        if closes_syllable(prefix.chars().next_back()?) || prefix.bytes().all(|b| b == b'-') {
            return None;
        }
        if raw[caret..].chars().next().is_some_and(closes_syllable) {
            return None;
        }
        return Some(insert_at_caret(raw, caret, key));
    }
    if key.is_empty() {
        return None;
    }
    let (adjusted, replace_last) = phonetics::tps_input_adjust_with_rules(key, prefix, rules);
    match replace_last {
        Some(replacement) => {
            // The adjuster replaces the character it read, so one precedes the caret.
            let (raw, caret) = replace_before_caret(raw, caret, &replacement)?;
            Some(insert_at_caret(&raw, caret, &adjusted))
        }
        None => Some(insert_at_caret(raw, caret, &adjusted)),
    }
}

/// Where the caret goes in `raw`: one char for a step, the tail's edge for a
/// jump. `None` when it would not move — at the edge a step would cross, or
/// already at the edge a jump goes to.
fn step_caret(raw: &str, caret: usize, direction: CaretDirection) -> Option<usize> {
    match direction {
        CaretDirection::Left => raw[..caret]
            .chars()
            .next_back()
            .map(|c| caret - c.len_utf8()),
        CaretDirection::Right => raw[caret..].chars().next().map(|c| caret + c.len_utf8()),
        CaretDirection::Start => (caret > 0).then_some(0),
        CaretDirection::End => (caret < raw.len()).then_some(raw.len()),
    }
}

/// Build a mid-composition step response (typing / replace-last /
/// delete-backward non-empty branches): update the preedit + request a fresh
/// autocomplete query against the new buffer. `preedit` is the **whole
/// composition** ([`phase_preedit`], Model B); its `raw_input` stays the
/// still-editable pending tail.
fn step_response(preedit: Preedit) -> ComposingResponse {
    let effects = vec![update_preedit(&preedit), refresh_candidates()];
    ComposingResponse {
        preedit: Some(preedit),
        effect: effects,
        is_composing: true,
        continuous: None,
        commit: None,
        idle_auto_space: None,
    }
}

/// The wire form of `phase`'s composition: the pending `raw`, the whole
/// display — the nailed prefix, then the pending tail: its Hanji conversion
/// when the phase holds one this request asks for, else its derived form —
/// and the caret projected into it: the prefix's UTF-16 length plus the
/// caret's offset inside the tail (word by word under a conversion, else
/// [`display_caret_utf16`]).
fn phase_preedit(phase: &Phase, config: &AppConfig) -> Preedit {
    let Phase::Continuous {
        raw,
        caret,
        nailed,
        conversion,
    } = phase
    else {
        return Preedit::default();
    };
    let converted_tail = conversion
        .as_ref()
        .and_then(|conversion| conversion.tail_display(raw, *caret, config));
    let (tail, converted_caret) = match converted_tail {
        Some((tail, caret_utf16)) => (tail, Some(caret_utf16)),
        None => (derived_display(raw, config), None),
    };
    let (display, tail_start) = join_nailed_prefix_and_tail(nailed, &tail, config);
    let (prefix, tail) = display.split_at(tail_start);
    let caret_in_tail =
        converted_caret.unwrap_or_else(|| display_caret_utf16(raw, tail, *caret, config));
    let caret_utf16 = prefix.encode_utf16().count() + caret_in_tail;
    Preedit {
        raw_input: raw.clone(),
        display_text: display,
        caret_utf16: caret_utf16 as u32,
        raw_caret: *caret as u32,
    }
}

/// Replace the phase with a Continuous one over `raw`, converting its tail
/// when `config` asks for it. The tail being replaced lends its conversion
/// (`crate::conversion::convert`), which may move the caret out of a word a
/// new walk made. With [`set_continuous_walked_afresh`], the one place a
/// Continuous phase is built, so no path leaves a conversion of another
/// buffer behind.
fn set_continuous(
    state: &mut EngineState,
    raw: String,
    caret: usize,
    nailed: Vec<NailedSegment>,
    config: &AppConfig,
    frequency: Frequency<'_>,
) {
    let previous = match &state.phase {
        Phase::Continuous {
            raw,
            caret,
            conversion: Some(conversion),
            ..
        } => Some(PreviousTail {
            raw,
            caret: *caret,
            conversion,
        }),
        _ => None,
    };
    let at_buffer_start = nailed.is_empty();
    let prev_in_neutral =
        config.khinsiann_in_hanji && crate::nailed::nailed_ends_in_khinsiann(&nailed);
    let (conversion, caret) = crate::conversion::convert(
        previous,
        &raw,
        caret,
        at_buffer_start,
        prev_in_neutral,
        config,
        frequency,
    );
    state.phase = Phase::Continuous {
        raw,
        caret,
        nailed,
        conversion,
    };
}

/// [`set_continuous`] for a tail no word of the replaced one carries over
/// to: a nailed segment's raw text put back in front of it.
fn set_continuous_walked_afresh(
    state: &mut EngineState,
    raw: String,
    caret: usize,
    nailed: Vec<NailedSegment>,
    config: &AppConfig,
    frequency: Frequency<'_>,
) {
    // With the phase dropped first, nothing lends a conversion.
    state.phase = Phase::Idle;
    set_continuous(state, raw, caret, nailed, config, frequency);
}

/// Begin a composition from Idle: the buffer becomes `raw` with nothing
/// nailed and the caret at its end. Empty `raw` stays Idle (a Continuous
/// phase is never empty in both `raw` and `nailed`).
fn begin_composition(
    state: &mut EngineState,
    raw: String,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    if raw.is_empty() {
        return noop(state, config);
    }
    state.auto_space.composing_arm = state.auto_space.idle_arm;
    let caret = raw.len();
    step_continuous(state, raw, caret, Vec::new(), config, frequency)
}

/// One `Phase::Continuous` step on the pending tail: `nailed` is untouched,
/// the whole composition re-renders (Model B) and a fresh fetch is requested.
fn step_continuous(
    state: &mut EngineState,
    pending: String,
    caret: usize,
    nailed: Vec<NailedSegment>,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    set_continuous(state, pending, caret, nailed, config, frequency);
    step_response(phase_preedit(&state.phase, config))
}

fn tps_auto_correct_config(config: &AppConfig) -> phonetics::TpsAutoCorrectConfig {
    if config.tps_auto_correct_disabled {
        return phonetics::TpsAutoCorrectConfig::ALL_DISABLED;
    }
    match config.tps_auto_correct_rules.as_ref() {
        Some(rules) => phonetics::TpsAutoCorrectConfig {
            palatalization: rules.palatalization,
            stop_p: rules.stop_p,
            stop_t: rules.stop_t,
            stop_k: rules.stop_k,
            stop_h: rules.stop_h,
            nasal_m: rules.nasal_m,
            nasal_n: rules.nasal_n,
            nasal_ng: rules.nasal_ng,
            nasal_syllabic_ng: rules.nasal_syllabic_ng,
            syllabic_m_after_initial: rules.syllabic_m_after_initial,
            syllabic_n_after_initial: rules.syllabic_n_after_initial,
            syllabic_ng_after_initial: rules.syllabic_ng_after_initial,
            syllabic_m_before_tone: rules.syllabic_m_before_tone,
            syllabic_ng_before_tone: rules.syllabic_ng_before_tone,
            nasalized_diphthong: rules.nasalized_diphthong,
            tone_eight_dot: rules.tone_eight_dot,
        },
        None => phonetics::TpsAutoCorrectConfig::ALL_ENABLED,
    }
}

/// `Intent::TpsKey` — see the `TpsKey` proto comment. From Idle any accepted key
/// (including a leading hyphen) enters composing; under Continuous the nailed
/// segments stay untouched.
fn tps_key(
    state: &mut EngineState,
    key: &str,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    let rules = tps_auto_correct_config(config);
    match &state.phase {
        Phase::Idle => match tps_key_before_caret("", 0, key, rules) {
            Some((text, _)) => begin_composition(state, text, config, frequency),
            None => noop(state, config),
        },
        Phase::Continuous {
            raw, caret, nailed, ..
        } => match tps_key_before_caret(raw, *caret, key, rules) {
            Some((next, caret)) => {
                step_continuous(state, next, caret, nailed.clone(), config, frequency)
            }
            None => noop(state, config),
        },
    }
}

/// `Intent::TpsManualConvert` — see the `TpsManualConvert` proto comment.
/// Replaces the character immediately before the caret literally (without
/// re-running `tps_input_adjust`); nailed segments stay untouched.
fn tps_manual_convert(
    state: &mut EngineState,
    include_inn_variant: bool,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    match &state.phase {
        Phase::Idle => noop(state, config),
        Phase::Continuous {
            raw, caret, nailed, ..
        } => {
            let replaced = raw[..*caret]
                .chars()
                .next_back()
                .and_then(|ch| {
                    phonetics::tps_manual_convert_with_inn_variant(ch, include_inn_variant)
                })
                .and_then(|next| replace_before_caret(raw, *caret, next.encode_utf8(&mut [0; 4])));
            match replaced {
                Some((next, caret)) => {
                    step_continuous(state, next, caret, nailed.clone(), config, frequency)
                }
                None => noop(state, config),
            }
        }
    }
}

/// `Intent::TpsCycle` — see the `TpsCycle` proto comment. The replacement is
/// literal (`tps_input_adjust` never runs); nailed segments stay untouched.
fn tps_cycle(
    state: &mut EngineState,
    rings: &[Vec<String>],
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    match &state.phase {
        Phase::Idle => noop(state, config),
        Phase::Continuous {
            raw, caret, nailed, ..
        } => {
            let replaced = raw[..*caret]
                .chars()
                .next_back()
                .and_then(|glyph| tps_cycle_next(glyph, rings))
                .and_then(|next| replace_before_caret(raw, *caret, next.encode_utf8(&mut [0; 4])));
            match replaced {
                Some((next, caret)) => {
                    step_continuous(state, next, caret, nailed.clone(), config, frequency)
                }
                None => noop(state, config),
            }
        }
    }
}

/// The glyph `glyph` turns into under `TpsCycle` (ring rules: the proto
/// comment); `None` when no ring holds it.
fn tps_cycle_next(glyph: char, rings: &[Vec<String>]) -> Option<char> {
    let key = phonetics::normalize_tps_lookup_scalar(glyph);
    let is_glyph = |member: char| phonetics::normalize_tps_lookup_scalar(member) == key;
    let rings: Vec<CycleRing> = rings
        .iter()
        .map(|ring| CycleRing::new(ring))
        .filter(|ring| ring.members.len() >= 2)
        .collect();
    let ring = rings
        .iter()
        .find(|ring| ring.label_kept && is_glyph(ring.members[0]))
        .or_else(|| {
            rings
                .iter()
                .find(|ring| ring.members.iter().any(|&m| is_glyph(m)))
        })?;
    let at = ring.members.iter().position(|&member| is_glyph(member))?;
    Some(ring.members[(at + 1) % ring.members.len()])
}

/// One `TpsCycle` ring's entries that can cycle, in order, each once.
struct CycleRing {
    /// The label (the ring's first entry) is kept, so it leads `members`.
    label_kept: bool,
    members: Vec<char>,
}

impl CycleRing {
    /// Keeps one-scalar TPS glyphs and tone marks other than tone 8 (`˙` and
    /// U+0307 share one lookup key); `ㆳ` / `ㆪ` count once.
    fn new(ring: &[String]) -> Self {
        let mut kept = CycleRing {
            label_kept: false,
            members: Vec::new(),
        };
        for (index, entry) in ring.iter().enumerate() {
            let mut chars = entry.chars();
            let (Some(member), None) = (chars.next(), chars.next()) else {
                continue;
            };
            let key = phonetics::normalize_tps_lookup_scalar(member);
            let cycles = phonetics::is_tps_char(member)
                || (phonetics::is_tps_tone_mark(member) && key != '\u{0307}');
            let is_repeat = kept
                .members
                .iter()
                .any(|&m| phonetics::normalize_tps_lookup_scalar(m) == key);
            if cycles && !is_repeat {
                kept.label_kept |= index == 0;
                kept.members.push(member);
            }
        }
        kept
    }
}

fn delete_backward(
    state: &mut EngineState,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    match &state.phase {
        Phase::Continuous {
            raw, caret, nailed, ..
        } => delete_backward_continuous(
            state,
            raw.clone(),
            *caret,
            nailed.clone(),
            config,
            frequency,
        ),
        Phase::Idle => noop(state, config),
    }
}

/// `DeleteBackward` under `Phase::Continuous` — **Model B** (Codex risk (v)).
/// Nailed segments are **not** in the document, so backspace never emits
/// `DeleteBackwardFromDocument`: it only re-shapes the single marked region.
/// Three branches:
///   1. pending non-empty → drop the char before the caret (at `caret == 0`,
///      outside a TPS Hanji conversion with segments nailed, un-nail the last
///      segment keeping `pending` after it with [`UnnailedCaret::AfterIt`];
///      otherwise no-op); if pending now empty AND nailed is also empty, exit
///      to Idle and clear the marked region (no document char is touched — the
///      char only ever lived in the marked region); else stay Continuous and
///      re-render the combined composition.
///   2. pending empty AND nailed non-empty → **unnail** the last segment:
///      pop it, restore its `raw_text` as the new pending tail, roll back
///      NextWord's last-selected, and re-render the combined composition.
///      Authority is `raw_text` (never display-character count — swap / TPS
///      / both-scripts display can desync from raw).
///   3. pending empty AND nailed empty → exit to Idle (degenerate case;
///      shouldn't occur in steady state but guarded).
fn delete_backward_continuous(
    state: &mut EngineState,
    pending: String,
    caret: usize,
    nailed: Vec<NailedSegment>,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    if !pending.is_empty() {
        let Some((new_pending, caret)) = delete_before_caret(&pending, caret) else {
            if !nailed.is_empty()
                && !crate::conversion::is_requested_for_composition(&nailed, &pending, config)
            {
                return unnail_last(
                    state,
                    nailed,
                    pending,
                    UnnailedCaret::AfterIt,
                    config,
                    frequency,
                );
            }
            return noop(state, config);
        };
        if new_pending.is_empty() && nailed.is_empty() {
            return abort_to_idle(state, abort_continuous_effects());
        }
        return step_continuous(state, new_pending, caret, nailed, config, frequency);
    }

    // pending empty branches
    if nailed.is_empty() {
        return abort_to_idle(state, abort_continuous_effects());
    }
    unnail_last(
        state,
        nailed,
        String::new(),
        UnnailedCaret::AfterIt,
        config,
        frequency,
    )
}

/// Where an un-nailed segment's raw text leaves the caret.
enum UnnailedCaret {
    /// Backspace: the next one takes the segment's last glyph.
    AfterIt,
    /// A step left from the start of a converted tail re-opens the segment
    /// (H3): the caret lands before its glyphs.
    BeforeIt,
}

/// Pop the last of the non-empty `nailed` and make its raw text, followed
/// by `tail`, the pending tail, walked afresh — a pick re-opened from in
/// front of the tail is dropped, as librime re-opens a selected segment. The
/// usage the pick recorded stays recorded.
fn unnail_last(
    state: &mut EngineState,
    mut nailed: Vec<NailedSegment>,
    tail: String,
    caret: UnnailedCaret,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    // JUSTIFICATION: both callers checked `nailed` is non-empty; popping a
    // non-empty Vec is a programmer-invariant guarantee, not a data path.
    let popped = nailed
        .pop()
        .expect("nailed non-empty checked by the caller");
    // Model B: the popped segment was never in the document — unnailing it
    // just restores its raw text as the editable pending tail. No
    // `DeleteBackwardFromDocument`; the combined preedit re-render replaces
    // the marked region. Authority is `raw_text`, never a display-char
    // count (swap / TPS / both-scripts display can desync from raw).
    let caret = match caret {
        UnnailedCaret::AfterIt => popped.raw_text.len(),
        UnnailedCaret::BeforeIt => 0,
    };
    let new_pending = popped.raw_text + &tail;
    // Unnailing back to a picked segment tells NextWord nothing: it learns
    // nothing from nailed segments and keeps its committed context
    // (behavioral-invariants §40) — only the final commit's `preceding`
    // carries them. Back to a segment nailed as shown, or to none, NextWord
    // clears for a new composition (B4: such a segment is no word the user
    // selected). Applied by `dispatch` in this same call (roadmap E2).
    let mut effects = Vec::with_capacity(3);
    if !matches!(nailed.last(), Some(prev) if prev.is_picked) {
        effects.push(next_word_clear_for_new_composing());
    }
    set_continuous_walked_afresh(state, new_pending, caret, nailed, config, frequency);

    let preedit = phase_preedit(&state.phase, config);
    effects.extend([update_preedit(&preedit), refresh_candidates()]);
    ComposingResponse {
        preedit: Some(preedit),
        effect: effects,
        is_composing: true,
        continuous: None,
        commit: None,
        idle_auto_space: None,
    }
}

fn commit_raw(
    state: &mut EngineState,
    config: &AppConfig,
    host_cursor: Option<&HostCursorContext>,
) -> ComposingResponse {
    match &state.phase {
        Phase::Continuous { raw, nailed, .. } => {
            commit_raw_continuous(state, raw.clone(), nailed.clone(), config, host_cursor)
        }
        Phase::Idle => noop(state, config),
    }
}

/// `Intent::CommitRaw` under `Phase::Continuous` (Enter) — v3.5.8 Phase 9
/// Item 3, **Model B (§10)**. Enter commits the **whole composition** —
/// `Σ nailed[i].display_text` + the derived display of the pending `raw`
/// tail — in one `CommitTextReplacingPreedit`, because under Model B the
/// nailed segments were never written to the document (they lived in the
/// marked region). This replaces the single marked region with the literal
/// finalized string. Nailing told NextWord nothing; this emits the
/// **single terminal** `NextWordWordSelected` for the last "word": the
/// pending tail when one exists, else the last nailed segment.
///
/// See `docs/engine/continuous-commit-and-display.md` §10.3 commit contract
/// (Enter commits the whole composition) and §10.7 "Enter after segments
/// already nailed" row. Answers the commit's `CommitResolution`, whose
/// `earns_auto_space` the platform's literal commit reads.
fn commit_raw_continuous(
    state: &mut EngineState,
    raw: String,
    nailed: Vec<NailedSegment>,
    config: &AppConfig,
    host_cursor: Option<&HostCursorContext>,
) -> ComposingResponse {
    let combined = combined_display(&nailed, &raw, config);
    // Defensive guard: empty composition (no nailed, empty raw) violates the
    // "Continuous is non-empty in at least one of pending / nailed"
    // invariant and is unreachable under normal flow. noop, don't panic.
    if combined.is_empty() {
        return noop(state, config);
    }
    // Single terminal NextWord word-selection for the last "word": the
    // pending tail when it exists (roman word, key = its derived form), else
    // the last nailed segment (canonical key — keeps association learning
    // mode-independent, v3.5.8 Phase 9 Bug 1 Option A / decision b). Every
    // nailed segment before it rides along as `preceding` — the only place
    // NextWord learns a nailed segment (behavioral-invariants §40).
    let terminal_nextword = if !raw.is_empty() {
        // §41 — both fields drop the separator marker. `text` is the tail's
        // learning text (§34: the literal candidate's key, not its permissive
        // rendering); `roman` is the raw tail, which for TPS still
        // carries the marker, and that string becomes the association's
        // romanization key on both platforms. Learning `ㄍㄠ␣ㄉㄞ` where the
        // committed word is `ㄍㄠㄉㄞ` would key the row on a form no later
        // lookup reconstructs (Codex post-impl BLOCK 2026-08-21).
        // NextWord learns `roman` as sent, so the tail is put in canonical
        // TL form here: POJ folds to TL, TL keeps its `eng` / `ek` finals,
        // TPS and English pass through.
        let tail_text = learning_text(&raw, config);
        let tail_roman = phonetics::api::canonical_tl_form(
            &strip_tps_separator_markers(&raw),
            buffer_input_mode(&raw, config),
        );
        next_word_terminal(tail_text, tail_roman, &nailed, config.learning_paused)
    } else {
        // raw empty → all input is nailed; the last nailed segment is the
        // final word. `nailed` is non-empty here (combined non-empty with
        // empty raw implies a nailed segment exists).
        next_word_nailed_terminal(&nailed)
    };
    finalize_composition(state, combined, terminal_nextword, config, host_cursor)
}

/// `Intent::CommitPreeditThenInsertExternal` from Idle — a plain insert
/// (emoji / paste with nothing composed). `CommitTextReplacingPreedit` is
/// no-op-on-empty-preedit safe on every platform.
fn insert_external_when_idle(
    state: &mut EngineState,
    external: String,
    config: &AppConfig,
) -> ComposingResponse {
    if external.is_empty() {
        return noop(state, config);
    }
    crate::auto_space::record_external_commit(&external, &mut state.auto_space, config);
    exit_to_idle(state, vec![commit_text_replacing_preedit(external)])
}

/// User-initiated reset — **Model B
/// (Codex risk (ii))**. Nailed segments were never written to the document;
/// the whole composition lived in one marked region, so the abort trio
/// clears that **entire** region and dropping the state discards every
/// nailed segment. Nothing reaches the document. Idle → no-op.
fn reset(state: &mut EngineState, config: &AppConfig) -> ComposingResponse {
    match state.phase {
        Phase::Idle => noop(state, config),
        Phase::Continuous { .. } => abort_to_idle(state, abort_continuous_effects()),
    }
}

pub(crate) fn snapshot(state: &EngineState, config: &AppConfig) -> ComposingResponse {
    // Model B: the composing-buffer surface is the whole composition
    // (Σ nailed.display_text + the pending tail as displayed), not the
    // pending tail alone. `raw_input` stays the still-editable tail.
    ComposingResponse {
        preedit: Some(phase_preedit(&state.phase, config)),
        effect: Vec::new(),
        is_composing: matches!(state.phase, Phase::Continuous { .. }),
        continuous: None,
        commit: None,
        idle_auto_space: None,
    }
}

fn exit_to_idle(state: &mut EngineState, effects: Vec<Effect>) -> ComposingResponse {
    state.phase = Phase::Idle;
    ComposingResponse {
        preedit: Some(Preedit::default()),
        effect: effects,
        is_composing: false,
        continuous: None,
        commit: None,
        idle_auto_space: None,
    }
}

pub(crate) fn abort_to_idle(state: &mut EngineState, effects: Vec<Effect>) -> ComposingResponse {
    state.auto_space.idle_arm = match state.auto_space.composing_arm {
        AutoSpaceArmKind::AutoSpaceArmBareHanji => AutoSpaceArmKind::AutoSpaceArmBareHanji,
        _ => AutoSpaceArmKind::AutoSpaceArmNone,
    };
    state.auto_space.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
    exit_to_idle(state, effects)
}

fn noop(state: &EngineState, config: &AppConfig) -> ComposingResponse {
    snapshot(state, config)
}

/// `Intent::Start { text }` arriving while in `Phase::Continuous`. Codex
/// post-impl finding #3: silently dropping `text` would lose user input.
/// Treats the intent as "drop continuous state, then begin a fresh
/// composition with `text`". Emits the
/// abort trio followed by the regular step effects; final state is
/// `Phase::Continuous { raw: text, nailed: [] }` (or Idle if `text` is empty).
fn start_under_continuous(
    state: &mut EngineState,
    text: String,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    let saved_composing_arm = state.auto_space.composing_arm;
    // Drop continuous state to Idle first.
    state.phase = Phase::Idle;
    let mut effects = abort_continuous_effects();
    let resp = begin_composition(state, text, config, frequency);
    if matches!(state.phase, Phase::Continuous { .. }) {
        state.auto_space.composing_arm = saved_composing_arm;
    } else {
        state.auto_space.idle_arm = saved_composing_arm;
        state.auto_space.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
    }
    effects.extend(resp.effect);
    ComposingResponse {
        effect: effects,
        ..resp
    }
}

/// `Intent::CommitPreeditThenInsertExternal { text }` under Continuous.
/// Codex post-impl finding #3. **Model B**: the whole composition as the
/// preedit shows it ([`phase_preedit`]: `Σ nailed[i].display_text` + the
/// pending tail — its Hanji conversion when the request asks for one, else
/// its derived display) plus the external text are committed in one
/// `CommitTextReplacingPreedit` — nailed segments were never in the
/// document, so they must ride the commit here too. Then exits Continuous.
/// Empty `text` collapses to `noop`.
fn commit_preedit_then_insert_external_under_continuous(
    state: &mut EngineState,
    external: String,
    config: &AppConfig,
    host_cursor: Option<&HostCursorContext>,
) -> ComposingResponse {
    if external.is_empty() {
        return noop(state, config);
    }
    let preedit = phase_preedit(&state.phase, config).display_text;
    let prev_arm = state.auto_space.composing_arm;
    let verdict = crate::auto_space::resolve_commit_auto_space(
        prev_arm,
        &preedit,
        false,
        false,
        config,
        host_cursor,
    );
    let mut resolution = finalized_composition_resolution(preedit.clone(), config);
    resolution.swallows_preceding_auto_space = verdict.swallows;
    resolution.prepends_leading_space = verdict.prepends;
    resolution.appends_trailing_space = false;
    let mut combined = preedit;
    combined.push_str(&external);
    crate::auto_space::record_external_commit(&combined, &mut state.auto_space, config);
    resolution.next_arm = state.auto_space.idle_arm as i32;
    let mut effects = finalize_effects(combined);
    effects.push(next_word_clear_for_new_composing());
    let mut response = exit_to_idle(state, effects);
    response.commit = Some(resolution);
    response
}

/// Finalize an all-nailed composition (Model B): write every nailed segment's
/// display text in one document commit, emit the terminal NextWord handshake,
/// and return any eligible §50 learned phrase.
fn finalize_nailed_composition(
    state: &mut EngineState,
    new_nailed: Vec<NailedSegment>,
    config: &AppConfig,
) -> (Applied, CommitOutcome) {
    let combined = nailed_prefix(&new_nailed, config);
    // The segment just pushed is the picked terminal word; R2: its
    // canonical TL (raw-slice fallback) is the NextWord `roman`.
    let terminal = next_word_nailed_terminal(&new_nailed);
    // Learned phrases (§50): the whole composition, if it was a
    // sequence of hanji picks, becomes one learned pair (or increments
    // an existing dictionary/custom entry in dispatch).
    let composition = learned_composition(&new_nailed, config);
    let applied = Applied {
        response: finalize(state, combined, terminal),
        learning: ComposingLearning {
            composition,
            usage: None,
        },
    };
    (applied, CommitOutcome::Finalized)
}

/// Standard continuous pick within the caret-scoped prefix
/// `raw[..scope_len]` (`ListingScope::CaretPrefix`). `consumed_bytes` must lie
/// in `1..=scope_len` on a UTF-8 char boundary.
///
/// When `new_pending` is empty, finalizes (Model B). Otherwise:
/// - partial pick (`consumed_bytes < scope_len`): keeps the caret at the end of
///   the remaining scoped prefix (`scope_len - consumed_bytes`);
/// - completed prefix (`consumed_bytes == scope_len`): advances the caret to
///   `new_pending.len()` so the user continues converting the right suffix
///   without immediately re-entering `LastNailedSegment`.
fn nail_caret_scoped_segment(
    state: &mut EngineState,
    display_text: String,
    pick: SegmentPick,
    scope_len: usize,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> (Applied, CommitOutcome) {
    let SegmentPick {
        canonical_text: canonical,
        association_tl,
        hanji,
        consumed_bytes,
        syllable_count,
    } = pick;
    let Phase::Continuous { raw, nailed, .. } = &state.phase else {
        return (noop(state, config).into(), CommitOutcome::Ignored);
    };
    if consumed_bytes > scope_len || !is_pick_of(raw, 0, consumed_bytes, &display_text) {
        return (noop(state, config).into(), CommitOutcome::Ignored);
    }
    let mut new_nailed = nailed.clone();
    let new_pending = raw[consumed_bytes..].to_string();
    let segment = picked_segment(
        &new_nailed,
        raw[..consumed_bytes].to_string(),
        display_text,
        canonical,
        association_tl,
        hanji,
        syllable_count,
        config.learning_paused,
    );
    new_nailed.push(segment);

    if new_pending.is_empty() {
        return finalize_nailed_composition(state, new_nailed, config);
    }

    let remaining_scope = scope_len - consumed_bytes;
    let new_caret = if remaining_scope > 0 {
        remaining_scope
    } else {
        new_pending.len()
    };
    set_continuous(state, new_pending, new_caret, new_nailed, config, frequency);
    let response = nailed_response(state, config, refresh_candidates());
    (response.into(), CommitOutcome::Nailed)
}

/// Reselect the last nailed segment (`ListingScope::LastNailedSegment`):
/// replaces `last.raw_text[..consumed_bytes]` with the pick, keeps any
/// unconsumed slice in front of the existing pending `raw`, and advances the
/// caret to `scope_len - consumed_bytes` on a partial repick or
/// `new_pending.len()` once the segment is finished (finalizing when nothing
/// remains).
fn reselect_last_nailed_segment(
    state: &mut EngineState,
    display_text: String,
    pick: SegmentPick,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> (Applied, CommitOutcome) {
    let SegmentPick {
        canonical_text: canonical,
        association_tl,
        hanji,
        consumed_bytes,
        syllable_count,
    } = pick;
    let Phase::Continuous { raw, nailed, .. } = &state.phase else {
        return (noop(state, config).into(), CommitOutcome::Ignored);
    };
    let mut new_nailed = nailed.clone();
    let Some(last) = new_nailed.pop() else {
        return (noop(state, config).into(), CommitOutcome::Ignored);
    };
    let scope_len = last.raw_text.len();
    if !is_pick_of(&last.raw_text, 0, consumed_bytes, &display_text) {
        return (noop(state, config).into(), CommitOutcome::Ignored);
    }
    let replacement_raw = last.raw_text[..consumed_bytes].to_string();
    let new_pending = format!("{}{raw}", &last.raw_text[consumed_bytes..]);
    let segment = picked_segment(
        &new_nailed,
        replacement_raw,
        display_text,
        canonical,
        association_tl,
        hanji,
        syllable_count,
        config.learning_paused,
    );
    new_nailed.push(segment);

    if new_pending.is_empty() {
        return finalize_nailed_composition(state, new_nailed, config);
    }

    let remaining_scope = scope_len - consumed_bytes;
    let new_caret = if remaining_scope > 0 {
        remaining_scope
    } else {
        new_pending.len()
    };
    set_continuous_walked_afresh(state, new_pending, new_caret, new_nailed, config, frequency);
    let response = nailed_response(state, config, refresh_candidates());
    (response.into(), CommitOutcome::Nailed)
}

/// Whether a pick ending at `consumed_bytes` of the pending `raw`, of a list
/// starting at `start`, can be nailed: something to write, a non-empty span
/// after the start, on a char boundary.
fn is_pick_of(raw: &str, start: usize, consumed_bytes: usize, display_text: &str) -> bool {
    !display_text.is_empty()
        && consumed_bytes > start
        && consumed_bytes <= raw.len()
        && raw.is_char_boundary(consumed_bytes)
}

/// The segment a pick of `raw_text` nails after `nailed`.
#[allow(clippy::too_many_arguments)]
fn picked_segment(
    nailed: &[NailedSegment],
    raw_text: String,
    display_text: String,
    canonical_text: String,
    association_tl: String,
    hanji: Option<String>,
    syllable_count: u8,
    picked_while_paused: bool,
) -> NailedSegment {
    NailedSegment {
        display_text,
        canonical_text,
        raw_span: next_raw_span(nailed, raw_text.len()),
        raw_text,
        association_tl,
        hanji: hanji.filter(|hanji| !hanji.is_empty()),
        syllable_count,
        is_picked: true,
        picked_while_paused,
    }
}

/// The answer of a pick that keeps composing: the preedit, then
/// `list_effect` — what becomes of the candidate list. No next-word
/// handshake: a nailed segment teaches nothing until the final commit's
/// `preceding` carries it (behavioral-invariants §40).
fn nailed_response(
    state: &EngineState,
    config: &AppConfig,
    list_effect: Effect,
) -> ComposingResponse {
    let preedit = phase_preedit(&state.phase, config);
    let effects = vec![update_preedit(&preedit), list_effect];
    ComposingResponse {
        preedit: Some(preedit),
        effect: effects,
        is_composing: true,
        continuous: None,
        commit: None,
        idle_auto_space: None,
    }
}

/// Write `text` out of the composition — the finalize trio, then the
/// NextWord handshake `terminal` — and go idle.
fn finalize(state: &mut EngineState, text: String, terminal: Effect) -> ComposingResponse {
    let mut effects = finalize_effects(text);
    effects.push(terminal);
    exit_to_idle(state, effects)
}

/// [`finalize`] for a commit that writes the whole composition as rendered,
/// answering its `CommitResolution` (the auto-space verdict).
fn finalize_composition(
    state: &mut EngineState,
    text: String,
    terminal: Effect,
    config: &AppConfig,
    host_cursor: Option<&HostCursorContext>,
) -> ComposingResponse {
    let verdict = crate::auto_space::resolve_commit_auto_space(
        state.auto_space.composing_arm,
        &text,
        false,
        false,
        config,
        host_cursor,
    );
    let mut resolution = finalized_composition_resolution(text.clone(), config);
    resolution.swallows_preceding_auto_space = verdict.swallows;
    resolution.prepends_leading_space = verdict.prepends;
    resolution.appends_trailing_space = verdict.appends;
    resolution.next_arm = verdict.next_arm as i32;
    state.auto_space.idle_arm = verdict.next_arm;
    state.auto_space.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
    let mut response = finalize(state, text, terminal);
    response.commit = Some(resolution);
    response
}

/// Put the last nailed segment's raw text back in front of the pending tail
/// for a pick from that segment's list ([`WordListStart::LastNailed`]): the
/// pick nails again from the start at once, so the re-opened text is never
/// walked or shown. `false`, the state untouched, when there is no segment
/// or the pick does not fit the re-opened text. The usage the earlier pick
/// recorded stays recorded, as an un-nail leaves it.
fn reopen_last_nailed_for_pick(
    state: &mut EngineState,
    consumed_bytes: usize,
    display_text: &str,
) -> bool {
    let Phase::Continuous {
        raw,
        caret,
        nailed,
        conversion,
    } = &mut state.phase
    else {
        return false;
    };
    let Some(last) = nailed.last() else {
        return false;
    };
    let reopened = format!("{}{raw}", last.raw_text);
    if !is_pick_of(&reopened, 0, consumed_bytes, display_text) {
        return false;
    }
    nailed.pop();
    // At the start of the re-opened text, where the list began; the pick
    // that follows sets its own.
    *caret = 0;
    *raw = reopened;
    // The held words describe the old tail; the pick walks what follows it.
    *conversion = None;
    true
}

/// A pick under a Hanji conversion the request asks for (H4): the list it
/// came from started at the word before the caret
/// (`crate::conversion::word_list_start`, `start` — `0` after
/// [`reopen_last_nailed_for_pick`] put the last nailed segment back), so what the preedit shows before that start
/// is nailed as shown and not picked — each word and the glyphs between them,
/// byte for byte, so un-nailing restores what was typed — then the pick is
/// nailed, and the rest of the tail is walked again with the caret at its
/// end. Never finalizes: with nothing left the composition stays, all of it
/// nailed, until a commit. The window closes (`ClearCandidates`, not
/// `RefreshCandidates`). A pick not ending after the start is ignored.
fn nail_pick_keeping_composition(
    state: &mut EngineState,
    display_text: String,
    pick: SegmentPick,
    start: usize,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> (Applied, CommitOutcome) {
    let SegmentPick {
        canonical_text,
        association_tl,
        hanji,
        consumed_bytes,
        syllable_count,
    } = pick;
    let Phase::Continuous {
        raw,
        nailed,
        conversion,
        ..
    } = &state.phase
    else {
        return (noop(state, config).into(), CommitOutcome::Ignored);
    };
    if !is_pick_of(raw, start, consumed_bytes, &display_text) {
        return (noop(state, config).into(), CommitOutcome::Ignored);
    }
    let mut new_nailed = nailed.clone();
    let shown = conversion
        .iter()
        .flat_map(|conversion| conversion.pieces_before(raw, start));
    for piece in shown {
        let segment = piece.nailed_as_shown(raw, &new_nailed);
        new_nailed.push(segment);
    }
    let raw_text = raw[start..consumed_bytes].to_string();
    let segment = picked_segment(
        &new_nailed,
        raw_text,
        display_text,
        canonical_text,
        association_tl,
        hanji,
        syllable_count,
        config.learning_paused,
    );
    new_nailed.push(segment);
    let rest = raw[consumed_bytes..].to_string();
    let caret = rest.len();
    set_continuous_walked_afresh(state, rest, caret, new_nailed, config, frequency);
    let response = nailed_response(state, config, clear_candidates());
    (response.into(), CommitOutcome::Nailed)
}

/// `Intent::CommitAsShown` — write the composition as the preedit shows it
/// ([`phase_preedit`]: nailed segments, converted words, unconverted glyphs)
/// and go idle. It teaches what a final pick teaches — the §50 phrase and the
/// next-word sequence — only when nothing is pending and the user picked
/// every segment (B4, H7); otherwise it teaches nothing and answers
/// `NextWordClearForNewComposing`, after which the platform forgets its
/// next-word context. Records no usage; answers the commit's
/// `CommitResolution` (the auto-space verdict).
fn commit_as_shown(
    state: &mut EngineState,
    config: &AppConfig,
    host_cursor: Option<&HostCursorContext>,
) -> Applied {
    let Phase::Continuous { raw, nailed, .. } = &state.phase else {
        return noop(state, config).into();
    };
    let text = phase_preedit(&state.phase, config).display_text;
    if text.is_empty() {
        return noop(state, config).into();
    }
    let (terminal, composition) = if raw.is_empty() {
        (
            next_word_nailed_terminal(nailed),
            learned_composition(nailed, config),
        )
    } else {
        (next_word_clear_for_new_composing(), None)
    };
    Applied {
        response: finalize_composition(state, text, terminal, config, host_cursor),
        learning: ComposingLearning {
            composition,
            usage: None,
        },
    }
}

/// `Intent::CommitAsTyped` — write the glyphs of the whole composition as
/// typed (every nailed segment's raw text, then the pending tail, through
/// the derived display: TPS drops the separators) and go idle. Teaches
/// nothing.
fn commit_as_typed(state: &mut EngineState, config: &AppConfig) -> ComposingResponse {
    let Phase::Continuous { raw, nailed, .. } = &state.phase else {
        return noop(state, config);
    };
    let typed: String = nailed
        .iter()
        .map(|segment| segment.raw_text.as_str())
        .chain([raw.as_str()])
        .collect();
    let text = derived_display(&typed, config);
    if text.is_empty() {
        return noop(state, config);
    }
    crate::auto_space::record_external_commit(&text, &mut state.auto_space, config);
    finalize(state, text, next_word_clear_for_new_composing())
}

/// The pick a `CommitContinuous` names, apart from what it writes.
struct SegmentPick {
    canonical_text: String,
    association_tl: String,
    hanji: Option<String>,
    consumed_bytes: usize,
    syllable_count: u8,
}

/// `Intent::CommitContinuous` (R5): resolves the document text
/// ([`resolve_commit_text`]) and routes through [`ListingScope::of`] —
/// desktop TPS Hanji conversion ([`nail_pick_keeping_composition`] /
/// [`reopen_last_nailed_for_pick`]), caret-scoped prefix
/// ([`nail_caret_scoped_segment`]), or last-nailed reselection
/// ([`reselect_last_nailed_segment`]) — answering `ComposingResponse.commit`
/// and, for a pick that nailed or finalized, its usage
/// (`Applied.learning.usage`). A pick whose `listing_token` does not match the
/// live `ListingBasis`, or with no script, no canonical text, or a script it
/// does not have, is ignored: no state change, no usage.
///
/// The usage is an abbreviation pick (§46) when `listed` lists it
/// ([`ListedAbbreviations`]).
#[allow(clippy::too_many_arguments)]
fn commit_continuous(
    state: &mut EngineState,
    pick: SegmentPick,
    script: Option<CommitScript>,
    roman: &str,
    listing_token: Option<u64>,
    config: &AppConfig,
    frequency: Frequency<'_>,
    listed: Option<&ListedAbbreviations>,
    host_cursor: Option<&HostCursorContext>,
) -> (Applied, bool) {
    if let Some(expected) = listing_token {
        let current = ListingBasis::of(&state.phase, config).map(|b| b.token());
        if current != Some(expected) {
            let mut response = noop(state, config);
            response.commit = Some(commit_resolution(CommitOutcome::Ignored, None));
            return (response.into(), false);
        }
    }
    let prev_arm = state.auto_space.composing_arm;
    let hanji = pick.hanji.as_deref().filter(|hanji| !hanji.is_empty());
    let resolved = script
        .filter(|_| !pick.canonical_text.is_empty())
        .and_then(|script| {
            resolve_commit_text(script, roman, hanji, Some(&pick.association_tl), config)
        });
    let Some(resolved) = resolved else {
        let mut response = noop(state, config);
        response.commit = Some(commit_resolution(CommitOutcome::Ignored, None));
        return (response.into(), false);
    };
    let is_bracketed = resolved.is_bracketed;
    let abbreviation = listed.is_some_and(|listed| {
        listed.lists(
            &state.phase,
            config,
            pick.consumed_bytes,
            &pick.canonical_text,
            &pick.association_tl,
        )
    });
    // A Hanji pick touches its learned phrase under the stored spelling the
    // pick echoes as `canonical_text`, not the shown `hanji` (POJ mode shows
    // a Han-Lo word's romanization in POJ).
    let usage = Usage {
        display_text: pick.canonical_text.clone(),
        canonical_tl: pick.association_tl.clone(),
        hanji: hanji.map(|_| pick.canonical_text.clone()),
        abbreviation,
    };
    let scope = ListingScope::of(&state.phase, config);
    let (mut applied, outcome) = match scope {
        Some(ListingScope::Conversion(WordListStart::InTail(start))) => {
            nail_pick_keeping_composition(
                state,
                resolved.text.clone(),
                pick,
                start,
                config,
                frequency,
            )
        }
        Some(ListingScope::Conversion(WordListStart::LastNailed)) => {
            if reopen_last_nailed_for_pick(state, pick.consumed_bytes, &resolved.text) {
                nail_pick_keeping_composition(
                    state,
                    resolved.text.clone(),
                    pick,
                    0,
                    config,
                    frequency,
                )
            } else {
                (noop(state, config).into(), CommitOutcome::Ignored)
            }
        }
        Some(ListingScope::CaretPrefix(scope_len)) => nail_caret_scoped_segment(
            state,
            resolved.text.clone(),
            pick,
            scope_len,
            config,
            frequency,
        ),
        Some(ListingScope::LastNailedSegment) => {
            reselect_last_nailed_segment(state, resolved.text.clone(), pick, config, frequency)
        }
        None => (noop(state, config).into(), CommitOutcome::Ignored),
    };
    if outcome != CommitOutcome::Ignored {
        applied.learning.usage = Some(usage);
    }
    let mut resolution = commit_resolution(outcome, Some(resolved));
    if outcome == CommitOutcome::Finalized {
        let finalized_text = applied
            .response
            .effect
            .iter()
            .find_map(|effect| match &effect.kind {
                Some(effect::Kind::CommitTextReplacingPreedit(committed)) => {
                    Some(committed.text.as_str())
                }
                _ => None,
            })
            .unwrap_or(&resolution.document_text);
        let verdict = crate::auto_space::resolve_commit_auto_space(
            prev_arm,
            finalized_text,
            is_bracketed,
            true,
            config,
            host_cursor,
        );
        resolution.swallows_preceding_auto_space = verdict.swallows;
        resolution.prepends_leading_space = verdict.prepends;
        resolution.appends_trailing_space = verdict.appends;
        resolution.next_arm = verdict.next_arm as i32;
        state.auto_space.idle_arm = verdict.next_arm;
        state.auto_space.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
    }
    applied.response.commit = Some(resolution);
    (applied, is_bracketed)
}

/// Accept a pick and finish with a literal in the same transition. Learning
/// remains the pick's: a full pick teaches its words, a partial pick followed
/// by an unpicked tail teaches no final word or phrase.
#[allow(clippy::too_many_arguments)]
fn confirm_composition_then_insert(
    state: &mut EngineState,
    candidate: Option<ContinuousPick>,
    text: &str,
    config: &AppConfig,
    frequency: Frequency<'_>,
    listed: Option<&ListedAbbreviations>,
    host_cursor: Option<&HostCursorContext>,
) -> Applied {
    if !matches!(state.phase, Phase::Continuous { .. }) {
        let mut response = noop(state, config);
        response.commit = Some(commit_resolution(CommitOutcome::Ignored, None));
        return response.into();
    }
    if text.is_empty() {
        let mut response = noop(state, config);
        response.commit = Some(commit_resolution(CommitOutcome::Ignored, None));
        return response.into();
    }
    let prev_arm = state.auto_space.composing_arm;
    let (mut applied, was_bracketed) = if let Some(candidate) = candidate {
        let pick = SegmentPick {
            canonical_text: candidate.canonical_text,
            association_tl: candidate.association_tl,
            hanji: candidate.hanji,
            consumed_bytes: candidate.consumed_bytes,
            syllable_count: candidate.syllable_count,
        };
        let (applied, is_bracketed) = commit_continuous(
            state,
            pick,
            candidate.script,
            &candidate.roman,
            candidate.listing_token,
            config,
            frequency,
            listed,
            host_cursor,
        );
        if applied
            .response
            .commit
            .as_ref()
            .is_some_and(|commit| commit.outcome() == CommitOutcome::Ignored)
        {
            return applied;
        }
        (applied, is_bracketed)
    } else {
        (noop(state, config).into(), false)
    };
    let suppress_trailing = crate::auto_space::char_after_suppresses_trailing(host_cursor);
    if matches!(state.phase, Phase::Continuous { .. }) {
        let committed = phase_preedit(&state.phase, config).display_text;
        let effective_auto = config.effective_auto_space();
        let gate_active = effective_auto
            && phonetics::api::trailing_script(&committed) == phonetics::api::BoundaryScript::Latin;
        let insert = crate::external_insert::augment_insert_with_after(
            text,
            &committed,
            gate_active,
            config.effective_han_lo_auto_space(),
            suppress_trailing,
        );
        let verdict = crate::auto_space::resolve_commit_auto_space(
            prev_arm,
            &committed,
            false,
            false,
            config,
            host_cursor,
        );
        let mut resolution = finalized_composition_resolution(committed, config);
        resolution.swallows_preceding_auto_space = verdict.swallows;
        resolution.prepends_leading_space = verdict.prepends;
        resolution.appends_trailing_space = false;
        resolution.leaves_trailing_auto_space = insert.leaves_trailing_auto_space;
        // A TPS pick can leave the composition all nailed with no raw tail.
        // Use normal confirmation learning: only fully picked compositions
        // teach words/phrases; unpicked segments or a pending tail teach none.
        let mut finished = commit_as_shown(state, config, host_cursor);
        let mut next_arm = AutoSpaceArmKind::AutoSpaceArmNone;
        for effect in &mut finished.response.effect {
            if let Some(effect::Kind::CommitTextReplacingPreedit(committed)) = effect.kind.as_mut()
            {
                committed.text.push_str(&insert.text);
                next_arm = if insert.leaves_trailing_auto_space {
                    AutoSpaceArmKind::AutoSpaceArmBracketSpace
                } else if config.is_tps_layout() {
                    AutoSpaceArmKind::AutoSpaceArmNone
                } else {
                    crate::auto_space::arm_after_plain_text(
                        &committed.text,
                        config.effective_han_lo_auto_space(),
                    )
                };
            }
        }
        resolution.next_arm = next_arm as i32;
        state.auto_space.idle_arm = next_arm;
        state.auto_space.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
        applied.learning.composition = finished.learning.composition;
        // The host sees only the finished composition's effects, never the
        // partial pick's transient preedit or refetch request.
        applied.response = ComposingResponse {
            commit: Some(resolution),
            ..finished.response
        };
    } else {
        // The pick finalized already. Its one document write receives the
        // literal; its learning effects and phrase identity stay untouched.
        if let Some(resolution) = applied.response.commit.as_mut() {
            let gate_active = if was_bracketed {
                config.effective_bracket_spacing()
            } else {
                (config.effective_auto_space() || config.effective_bracket_spacing())
                    && resolution.earns_auto_space
            };
            for effect in &mut applied.response.effect {
                if let Some(effect::Kind::CommitTextReplacingPreedit(committed)) =
                    effect.kind.as_mut()
                {
                    let insert = crate::external_insert::augment_insert_with_after(
                        text,
                        &committed.text,
                        gate_active,
                        config.effective_han_lo_auto_space(),
                        suppress_trailing,
                    );
                    // The pick's resolution names its own segment; the write
                    // is the whole composition, which `document_text` reports
                    // (`composing.proto` `CommitResolution`).
                    resolution.document_text = committed.text.clone();
                    resolution.leaves_trailing_auto_space = insert.leaves_trailing_auto_space;
                    resolution.appends_trailing_space = false;
                    committed.text.push_str(&insert.text);
                    let next_arm = if insert.leaves_trailing_auto_space {
                        AutoSpaceArmKind::AutoSpaceArmBracketSpace
                    } else if config.is_tps_layout() {
                        AutoSpaceArmKind::AutoSpaceArmNone
                    } else {
                        crate::auto_space::arm_after_plain_text(
                            &committed.text,
                            config.effective_han_lo_auto_space(),
                        )
                    };
                    resolution.next_arm = next_arm as i32;
                    state.auto_space.idle_arm = next_arm;
                    state.auto_space.composing_arm = AutoSpaceArmKind::AutoSpaceArmNone;
                }
            }
        }
    }
    applied
}

/// `Intent::CommitPrediction` (D1): the document text a NextWord prediction
/// tap writes, resolved by the Continuous pick's resolver
/// ([`resolve_commit_text`]), and its usage. The composition is left as it is
/// (the snapshot answers it unchanged). Neither Hanji nor romanization, no
/// `canonical_text`, no script, a script the prediction lacks, or an empty
/// document text is ignored: no usage. A prediction without Hanji is a word
/// written in romanization (Hàn-Lô lām, §42) and writes its romanization. The
/// usage is counted under `canonical_text`, the stored spelling, not the
/// shown `hanji`; it carries no `hanji`, so counting it touches no learned
/// phrase.
#[allow(clippy::too_many_arguments)]
fn commit_prediction(
    state: &mut EngineState,
    script: Option<CommitScript>,
    roman: &str,
    hanji: String,
    canonical_tl: String,
    canonical_text: String,
    config: &AppConfig,
    host_cursor: Option<&HostCursorContext>,
) -> Applied {
    let hanji = (!hanji.is_empty()).then_some(hanji.as_str());
    let resolved = script
        .filter(|_| (hanji.is_some() || !roman.is_empty()) && !canonical_text.is_empty())
        .and_then(|script| resolve_commit_text(script, roman, hanji, Some(&canonical_tl), config))
        // A Hanji-only prediction led by its (absent) romanization — the swap
        // turned off between the strip and the tap — writes nothing.
        .filter(|resolved| !resolved.text.is_empty());
    let verdict = resolved.as_ref().map(|r| {
        crate::auto_space::resolve_commit_auto_space(
            state.auto_space.idle_arm,
            &r.text,
            r.is_bracketed,
            true,
            config,
            host_cursor,
        )
    });
    let usage = resolved.is_some().then_some(Usage {
        display_text: canonical_text,
        canonical_tl,
        hanji: None,
        abbreviation: false,
    });
    let mut resolution = commit_resolution(CommitOutcome::Finalized, resolved);
    if let Some(verdict) = verdict {
        resolution.swallows_preceding_auto_space = verdict.swallows;
        resolution.prepends_leading_space = verdict.prepends;
        resolution.appends_trailing_space = verdict.appends;
        resolution.next_arm = verdict.next_arm as i32;
        state.auto_space.idle_arm = verdict.next_arm;
    }
    let mut response = snapshot(state, config);
    response.commit = Some(resolution);
    Applied {
        response,
        learning: ComposingLearning {
            composition: None,
            usage,
        },
    }
}

/// `Append { ch }` under `Phase::Continuous`. Appends to the pending tail;
/// nailed segments are untouched. The preedit re-renders the **whole
/// composition** (Model B). Empty `ch` collapses to noop.
fn append_continuous(
    state: &mut EngineState,
    pending: String,
    caret: usize,
    nailed: Vec<NailedSegment>,
    ch: &str,
    config: &AppConfig,
    frequency: Frequency<'_>,
) -> ComposingResponse {
    if ch.is_empty() {
        return noop(state, config);
    }
    let (new_pending, caret) = insert_at_caret(&pending, caret, ch);
    step_continuous(state, new_pending, caret, nailed, config, frequency)
}

fn update_preedit(preedit: &Preedit) -> Effect {
    Effect {
        kind: Some(effect::Kind::UpdatePreedit(UpdatePreedit {
            display: preedit.display_text.clone(),
            caret_utf16: preedit.caret_utf16,
        })),
    }
}

fn clear_preedit_without_commit() -> Effect {
    Effect {
        kind: Some(effect::Kind::ClearPreeditWithoutCommit(
            ClearPreeditWithoutCommit {},
        )),
    }
}

fn commit_text_replacing_preedit(text: String) -> Effect {
    Effect {
        kind: Some(effect::Kind::CommitTextReplacingPreedit(
            CommitTextReplacingPreedit { text },
        )),
    }
}

fn clear_candidates() -> Effect {
    Effect {
        kind: Some(effect::Kind::ClearCandidates(ClearCandidates {})),
    }
}

fn refresh_candidates() -> Effect {
    Effect {
        kind: Some(effect::Kind::RefreshCandidates(RefreshCandidates {})),
    }
}

fn reset_candidate_context() -> Effect {
    Effect {
        kind: Some(effect::Kind::ResetCandidateContext(
            ResetCandidateContext {},
        )),
    }
}

/// The abort trio every "drop Continuous state without writing to the
/// document" branch emits, in this order: clear the whole marked region,
/// reset autocomplete, tear down NextWord's continuous strip. A caller that
/// emits more (`start_under_continuous`) appends after the trio.
fn abort_continuous_effects() -> Vec<Effect> {
    vec![
        clear_preedit_without_commit(),
        clear_candidates(),
        next_word_clear_for_new_composing(),
    ]
}

/// The finalize trio every branch that commits text out of a composition
/// emits, in this order:
/// commit `text` replacing the preedit, reset autocomplete, reset the
/// autocomplete context. A caller that also fires a NextWord effect pushes
/// it after the trio.
fn finalize_effects(text: String) -> Vec<Effect> {
    vec![
        commit_text_replacing_preedit(text),
        clear_candidates(),
        reset_candidate_context(),
    ]
}
