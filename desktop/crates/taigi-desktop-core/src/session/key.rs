//! One key, end to end: snapshot → classifier → engine, answered as the
//! emits a shell replays (Linux roadmap L4 / L13). Port of
//! `taigi-windows-tsf::session` (`key_down` + `run_key` + `perform_work`),
//! itself the port of `TaigiInputController.handle(_:client:)`, minus what
//! the framework does for us: the edit session (there is none — a commit is
//! the one write and cannot be refused), the caret rectangle (the panel
//! anchors itself), the handover commit (the framework's focus-out reached
//! the previous engine first and committed its preedit).
//!
//! The engine's work runs under the coordinator lock (`run_key`) and emits
//! nothing; the global chords above it (`global`) take the lock only where
//! they need the engine. The caller replays [`KeyReply::emits`] after every
//! lock is dropped.

use super::global::{perform_global, pick_symbol};
use super::{
    is_vertical_layout, present_table, Emit, EngineState, KeyReply, KeySurface, ListSelection,
    Recorder, SurroundingCursor,
};
use crate::composing::{
    pass_through_may_consume, perform_intent, spaces_candidate_commits, ArmedAutoSpace,
    ComposingEffectExecutor, ComposingManager, ContextToken,
};
use crate::engine::Effect;
use crate::keys::{
    mini_keyboard_key, CandidateNavigation, ComposingKeyBindings, ComposingKeyIntent,
    ComposingState, KeyEventSnapshot, ShortcutAction, SymbolPickerIntent,
};
use crate::runtime::DesktopRuntime;
use crate::settings::{keys, InputMode, SettingsDocument};

/// Whether an unhandled or pass-through key can edit document text or move
/// the caret. Non-editing keys (`Ctrl+S`, `Ctrl+C`, `Esc`, bare `F5`, etc.)
/// leave the host's surrounding-text report valid because GTK/Qt and
/// `ibus-daemon` suppress unchanged re-reports.
fn key_may_mutate_host_cursor(snapshot: &KeyEventSnapshot, input_mode: InputMode) -> bool {
    if snapshot.navigation_key.is_some() || snapshot.line_edge_key.is_some() {
        return true;
    }
    if ComposingKeyIntent::document_text(snapshot, input_mode).is_some() {
        return true;
    }
    if let Some(ch) = snapshot.unmodified_characters() {
        if matches!(ch, "\u{08}" | "\u{7F}" | "\u{F728}" | "\r" | "\n" | "\t") {
            return true;
        }
        let has_cmd_or_ctrl =
            (snapshot.modifiers.control || snapshot.modifiers.win) && !snapshot.modifiers.alt;
        if has_cmd_or_ctrl
            && ch.len() == 1
            && matches!(
                ch.as_bytes()[0].to_ascii_lowercase(),
                b'v' | b'x' | b'z' | b'y' | b'a' | b'h' | b'd' | b'k' | b'u' | b'w'
            )
        {
            return true;
        }
    }
    snapshot.is_named_special_key && snapshot.modifiers.shift
}

/// The classifier's answer plus everything the key does — the Windows
/// `key_down` for one context: the global chords and the two overlays
/// first, then the composing contract.
pub fn process_key(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
    snapshot: &KeyEventSnapshot,
) -> KeyReply {
    let settings = runtime.settings.current();
    let mut emits = Vec::new();
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    let global_action =
        ShortcutAction::matching_in(snapshot, &settings, runtime.platform(), state.language_mode);
    // A held toggle chord repeats on the wire as presses with no release
    // between them; the repeats are consumed without firing again.
    if let Some(latched) = state.latched_chord {
        if global_action == Some(latched) {
            return KeyReply {
                handled: true,
                emits,
            };
        }
        state.latched_chord = None;
    }
    // The global chords, before the classifier — the Carbon hotkey's
    // position on the Mac, and like it independent of whether a
    // composition is running.
    if let Some(action) = global_action {
        if action.fires_once_per_press() {
            state.latched_chord = Some(action);
        }
        emits.append(&mut perform_global(runtime, token, state, action));
        return KeyReply {
            handled: true,
            emits,
        };
    }
    // A password field gets every key untouched — composing a secret would
    // show it in the preedit and teach it to the stores. The global chords
    // above still run, as on Windows (`run_key` answers ToHost there). A
    // picker left up from before the field changed goes down unpicked, and
    // the auto-space promise is spent: its swap would delete in this field.
    if state.is_password_field {
        disarm_auto_space(runtime, token, state);
        if state.symbol_picker.take().is_some() {
            present_table(runtime, state, &settings, &bindings, &mut emits);
        }
        return KeyReply {
            handled: false,
            emits,
        };
    }
    // With the picker up, every key is the picker's first — read before the
    // composing contract so the slot keys and the arrows reach it rather
    // than a list that is not showing. A key the picker has no use for
    // takes it down and goes on below.
    if state.symbol_picker.is_some() {
        match SymbolPickerIntent::intent(snapshot, &bindings, runtime.platform()) {
            SymbolPickerIntent::Close => {
                state.symbol_picker = None;
                present_table(runtime, state, &settings, &bindings, &mut emits);
                return KeyReply {
                    handled: true,
                    emits,
                };
            }
            SymbolPickerIntent::Navigate(direction) => {
                if let Some(picker) = &mut state.symbol_picker {
                    picker
                        .selection
                        .navigate(direction, is_vertical_layout(&settings));
                }
                present_table(runtime, state, &settings, &bindings, &mut emits);
                return KeyReply {
                    handled: true,
                    emits,
                };
            }
            SymbolPickerIntent::PickSlot(slot) => {
                // An empty slot on a short last page is consumed all the
                // same: the key is the picker's while it is up.
                let index = state
                    .symbol_picker
                    .as_ref()
                    .and_then(|picker| picker.selection.candidate_index_for_key_slot(slot));
                emits.append(&mut pick_symbol(
                    runtime, token, state, &settings, &bindings, index,
                ));
                return KeyReply {
                    handled: true,
                    emits,
                };
            }
            SymbolPickerIntent::Confirm => {
                let index = state
                    .symbol_picker
                    .as_ref()
                    .and_then(|picker| picker.selection.selected_index());
                emits.append(&mut pick_symbol(
                    runtime, token, state, &settings, &bindings, index,
                ));
                return KeyReply {
                    handled: true,
                    emits,
                };
            }
            SymbolPickerIntent::CloseAndPassThrough => {
                state.symbol_picker = None;
                present_table(runtime, state, &settings, &bindings, &mut emits);
            }
        }
    }
    // English mode: below the global chords and the picker, above everything
    // that composes (the Windows `key_down` order). Every key is the
    // document's; entering the mode already ended the composition.
    if state.language_mode.is_english() {
        if key_may_mutate_host_cursor(snapshot, bindings.input_mode) {
            state.surrounding.outdate();
        }
        return KeyReply {
            handled: false,
            emits,
        };
    }
    // A list the user switched off since the last key comes down HERE,
    // before the key is read (`TaigiInputController.handle`): a Return
    // classified against a list still up would pick a candidate the user
    // asked never to see.
    if !settings.bool(&keys::IS_CANDIDATE_WINDOW_ENABLED) && !state.candidates.is_empty() {
        state.clear_list();
        emits.push(Emit::HideLookupTable);
        state.is_table_shown = false;
    }
    commit_left_by_mode_change(runtime, token, state, &settings, &bindings, &mut emits);
    let composing_state = composing_state(runtime, token);
    let is_composing = composing_state.is_composing();
    let is_showing_candidates = !state.candidates.is_empty();
    let intent = ComposingKeyIntent::intent_with_focus(
        snapshot,
        composing_state,
        is_showing_candidates,
        state.is_candidate_list_focused,
        &bindings,
        runtime.platform(),
    );
    log::debug!(
        "key.intent {intent:?} composing={is_composing} candidates={is_showing_candidates}"
    );
    let would_consume = match &intent {
        ComposingKeyIntent::PassThrough => {
            let armed = match (state.armed_auto_space, state.can_delete_surrounding) {
                (false, _) => ArmedAutoSpace::None,
                (true, false) => ArmedAutoSpace::SwallowOnly,
                (true, true) => ArmedAutoSpace::SwapAndSwallow,
            };
            pass_through_may_consume(snapshot, &settings, armed)
        }
        ComposingKeyIntent::CommitThenPassThrough => is_composing,
        _ => true,
    };
    if !would_consume && !matches!(intent, ComposingKeyIntent::CommitThenPassThrough) {
        // Not ours, and nothing to finish. The client acts on the key where
        // the swap cannot see — a typed `2`, a newline, a caret move — so the
        // arm is spent with it (#866). A character reaching the document
        // outside a composition also ends the next-word context.
        state.armed_auto_space = false;
        state.composing_auto_space = false;
        if key_may_mutate_host_cursor(snapshot, bindings.input_mode) {
            state.surrounding.outdate();
        }
        if let Some(coordinator) = runtime.coordinator_if_built() {
            if let Ok(mut coordinator) = coordinator.try_lock() {
                if let Some(manager) = coordinator.manager(token) {
                    manager.disarm_auto_space();
                    if let Some(typed) =
                        ComposingKeyIntent::document_text(snapshot, bindings.input_mode)
                    {
                        manager.note_character_typed_outside_composition(&typed);
                    }
                }
            }
        }
        return KeyReply {
            handled: false,
            emits,
        };
    }

    // From here the key is ours: the runtime comes up now, never for a key
    // merely observed.
    let setup = runtime.prepare_for_first_key();
    if setup.lexicon.is_none() {
        log::warn!("key.no_lexicon");
    }
    let mut reply = run_key(
        runtime, token, state, snapshot, intent, &settings, &bindings,
    );
    emits.append(&mut reply.emits);
    KeyReply {
        handled: reply.handled,
        emits,
    }
}

/// The lifecycle end of a composition: the framework has just committed (or
/// dropped) the preedit itself — on IBus `FocusOut` under `PREEDIT_COMMIT`,
/// `Reset`, `Disable`, `Destroy` — so only the engine is reset and the list
/// taken down. The token's ownership is released so the next context claims a
/// fresh session.
pub fn end_session(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
) -> Vec<Emit> {
    let emits = reset_session(runtime, token, state);
    state.surrounding = SurroundingCursor::Unavailable;
    emits
}

/// Ends the active composition and arms on a same-field `Reset` while keeping
/// the host's last surrounding-text report: `ibus-daemon` drops unchanged
/// re-reports after `Reset`, so clearing `surrounding` there would leave
/// look-behind/look-ahead `Unavailable` until the text or caret moves.
pub fn reset_session(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
) -> Vec<Emit> {
    let mut emits = Vec::new();
    if let Some(coordinator) = runtime.coordinator_if_built() {
        let mut coordinator = coordinator
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(manager) = coordinator.manager(token) {
            manager.disarm_auto_space();
            if manager.is_composing() {
                manager.cancel_composition(&mut NullRecorder);
            }
        }
        coordinator.release(token);
    }
    if state.is_table_shown {
        emits.push(Emit::HideLookupTable);
        state.is_table_shown = false;
    }
    state.clear_list();
    state.armed_auto_space = false;
    state.composing_auto_space = false;
    state.symbol_picker = None;
    state.latched_chord = None;
    emits
}

/// Re-fetch the open composition's candidates and draw the table again.
/// The web developer page calls this after changing the test sort order,
/// so the list on screen follows the new comparison without another key.
pub fn refresh_composition(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
) -> Vec<Emit> {
    let settings = runtime.settings.current();
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    if is_composing(runtime, token) {
        let mut coordinator = runtime.lock_coordinator();
        if let Some(manager) = coordinator.manager(token) {
            crate::composing::refresh_list(&settings, manager, &mut state.candidates);
            state.selection = ListSelection::new(0);
        }
    }
    let mut emits = Vec::new();
    present_table(runtime, state, &settings, &bindings, &mut emits);
    emits
}

/// A session gaining focus, or going on after a client's reset: the table as
/// things stand, which is what puts a wanted Telex guide back up.
pub fn begin_session(runtime: &DesktopRuntime, state: &mut EngineState) -> Vec<Emit> {
    let settings = runtime.settings.current();
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    let mut emits = Vec::new();
    present_table(runtime, state, &settings, &bindings, &mut emits);
    emits
}

/// Clears both shell and engine auto-space arms for `token` and outdates the
/// cached surrounding cursor (without bringing the runtime up when no key has
/// built it yet).
pub fn disarm_auto_space(runtime: &DesktopRuntime, token: ContextToken, state: &mut EngineState) {
    state.armed_auto_space = false;
    state.composing_auto_space = false;
    state.surrounding.outdate();
    if let Some(coordinator) = runtime.coordinator_if_built() {
        let mut coordinator = coordinator
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(manager) = coordinator.manager(token) {
            manager.disarm_auto_space();
        }
    }
}

/// The composition written to the document before the caret leaves it: as
/// typed, no auto space, because the user did not finish a word there (macOS
/// `Session::commit_composition`). What was on screen for it goes too. Linux
/// has no twin: the framework commits its own preedit ([`end_session`]).
pub fn commit_composition(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
) -> Vec<Emit> {
    let mut recorder = Recorder::new(state.can_delete_surrounding, state.surrounding.clone());
    if is_composing(runtime, token) {
        let mut coordinator = runtime.lock_coordinator();
        if let Some(manager) = coordinator.manager(token) {
            manager.commit_composition_lifecycle(&mut recorder);
        }
    } else {
        disarm_auto_space(runtime, token, state);
    }
    let mut emits = recorder.emits;
    let settings = runtime.settings.current();
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    clear_surface(runtime, state, &settings, &bindings, &mut emits);
    emits
}

/// What was on screen for the text just left, and the arm that promised it a
/// swap, go down together. A wanted Telex guide is a setting, not part of
/// that text, so the table it leaves is the guide (#684).
fn clear_surface(
    runtime: &DesktopRuntime,
    state: &mut EngineState,
    settings: &SettingsDocument,
    bindings: &ComposingKeyBindings,
    emits: &mut Vec<Emit>,
) {
    state.clear_list();
    state.armed_auto_space = false;
    state.composing_auto_space = false;
    state.surrounding = SurroundingCursor::Unavailable;
    state.symbol_picker = None;
    present_table(runtime, state, settings, bindings, emits);
}

/// The Shift tap's switch between Taigi and English — the Windows
/// `toggle_language_mode`: the composition is committed as rendered, a keyless
/// `Commit`, where [`commit_composition`] writes it as typed: this switch is
/// the user's own, like Enter. A commit that left it standing skips the switch
/// whole, because the
/// reset below would drop text still on screen. The arm, the list and the
/// picker belong to the mode being left; a wanted guide stays, as the Windows
/// card does across the switch.
pub fn toggle_language_mode(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
) -> Vec<Emit> {
    let settings = runtime.settings.current();
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    let mut emits = Vec::new();
    if is_composing(runtime, token) {
        let mut reply = run_key(
            runtime,
            token,
            state,
            &KeyEventSnapshot::default(),
            ComposingKeyIntent::Commit,
            &settings,
            &bindings,
        );
        emits.append(&mut reply.emits);
        if is_composing(runtime, token) {
            log::warn!("language_mode.commit_refused — switch skipped");
            return emits;
        }
    }
    clear_surface(runtime, state, &settings, &bindings, &mut emits);
    if let Some(coordinator) = runtime.coordinator_if_built() {
        let mut coordinator = coordinator
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(manager) = coordinator.manager(token) {
            manager.disarm_auto_space();
            manager.start_new_session();
        }
    }
    state.language_mode = state.language_mode.toggled();
    emits.push(Emit::ModeChanged);
    emits.push(Emit::AnnounceMode);
    emits
}

/// Whether `token`'s engine is mid-composition, read without bringing the
/// runtime up and without waiting on a held lock.
pub fn is_composing(runtime: &DesktopRuntime, token: ContextToken) -> bool {
    composing_state(runtime, token).is_composing()
}

/// The composition state `token`'s engine holds, read without bringing the
/// runtime up and without waiting on a held lock.
fn composing_state(runtime: &DesktopRuntime, token: ContextToken) -> ComposingState {
    runtime
        .coordinator_if_built()
        .and_then(|coordinator| {
            coordinator.try_lock().ok().and_then(|guard| {
                guard
                    .manager_ref(token)
                    .map(ComposingManager::composing_state)
            })
        })
        .unwrap_or(ComposingState::Idle)
}

/// The commit the picker chord runs before it opens: what is highlighted
/// when a list shows, the composition as rendered otherwise
/// (`ComposingKeyIntent::commit_first`).
pub(super) fn commit_for_picker(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
    settings: &SettingsDocument,
    bindings: &ComposingKeyBindings,
) -> KeyReply {
    let intent = ComposingKeyIntent::commit_first(
        !state.candidates.is_empty(),
        settings.choice(&keys::INPUT_MODE),
    );
    runtime.prepare_for_first_key();
    run_key(
        runtime,
        token,
        state,
        &KeyEventSnapshot::default(),
        intent,
        settings,
        bindings,
    )
}

/// The first key after a cross-family mode switch (full romanization,
/// Sok-phah, or TPS) that left a composition behind commits it under the
/// settings that drew it before the key is read: a `Commit` with no key, which
/// `perform_intent` opens with `commit_composition_left_by_mode_change` and
/// then finds nothing left to write. Only for an engine a key already built
/// — with none there is no composition.
fn commit_left_by_mode_change(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
    settings: &SettingsDocument,
    bindings: &ComposingKeyBindings,
    emits: &mut Vec<Emit>,
) {
    let Some(coordinator) = runtime.coordinator_if_built() else {
        return;
    };
    let coordinator = coordinator
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let is_left_by_mode_change = coordinator
        .manager_ref(token)
        .is_some_and(|manager| manager.is_left_by_mode_change(settings));
    if !is_left_by_mode_change {
        return;
    }
    drop(coordinator);
    let mut reply = run_key(
        runtime,
        token,
        state,
        &KeyEventSnapshot::default(),
        ComposingKeyIntent::Commit,
        settings,
        bindings,
    );
    emits.append(&mut reply.emits);
}

/// A panel navigation (`PageUp` … `CursorDown`): the same intents the keys
/// carry, run without a key.
pub fn navigate_from_panel(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
    direction: CandidateNavigation,
) -> Vec<Emit> {
    let settings = runtime.settings.current();
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    if let Some(picker) = &mut state.symbol_picker {
        picker
            .selection
            .navigate(direction, is_vertical_layout(&settings));
        let mut emits = Vec::new();
        present_table(runtime, state, &settings, &bindings, &mut emits);
        return emits;
    }
    if state.candidates.is_empty() {
        return Vec::new();
    }
    run_key(
        runtime,
        token,
        state,
        &KeyEventSnapshot::default(),
        ComposingKeyIntent::Navigate(direction),
        &settings,
        &bindings,
    )
    .emits
}

/// A click on the cell at `position` (`ListSelection::candidate_index_at`):
/// selects, never commits (macOS `CandidateItemView.onClick`, identical semantics).
pub fn click_from_panel(
    runtime: &DesktopRuntime,
    state: &mut EngineState,
    position: usize,
) -> Vec<Emit> {
    let settings = runtime.settings.current();
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    if let Some(picker) = &mut state.symbol_picker {
        let Some(index) = picker.selection.candidate_index_at(position) else {
            return Vec::new();
        };
        picker.selection.select(index);
    } else {
        let Some(index) = state.selection.candidate_index_at(position) else {
            return Vec::new();
        };
        state.selection.select(index);
        if settings.is_typing_sokphah() {
            state.is_candidate_list_focused = true;
        }
    }
    let mut emits = Vec::new();
    present_table(runtime, state, &settings, &bindings, &mut emits);
    emits
}

/// A click on a cap of the on-screen mini keyboard. Under TL and POJ it is
/// that key pressed ([`mini_keyboard_key`]), so the picker and the slot keys
/// read it as one. Under TPS its glyph is typed through the engine's `TpsKey`, whatever the list or the slot keys would make of
/// that key (`ComposingKeyIntent::tps_keyboard_press`). Nothing for text no
/// cap types, in English mode or in a password field, where a panel can still
/// be clicked. Under TPS a picker goes down first: the glyph is the document's, and it answers keys
/// the click did not press (`typeTpsKeyboardGlyph` in macOS). A wanted Telex
/// guide stays, as it does for a key.
pub fn tps_keyboard_press(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
    glyph: &str,
) -> Vec<Emit> {
    if state.language_mode.is_english() || state.is_password_field {
        return Vec::new();
    }
    let settings = runtime.settings.current();
    let input_mode = settings.choice(&keys::INPUT_MODE);
    if input_mode != InputMode::Tps {
        return mini_keyboard_key(glyph)
            .map(|key| process_key(runtime, token, state, &key).emits)
            .unwrap_or_default();
    }
    let Some(intent) = ComposingKeyIntent::tps_keyboard_press(glyph, input_mode) else {
        return Vec::new();
    };
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    let mut emits = Vec::new();
    if state.symbol_picker.take().is_some() {
        present_table(runtime, state, &settings, &bindings, &mut emits);
    }
    runtime.prepare_for_first_key();
    // No key: `perform_intent` commits a composition a switch across TPS left
    // behind before it types.
    let mut reply = run_key(
        runtime,
        token,
        state,
        &KeyEventSnapshot::default(),
        intent,
        &settings,
        &bindings,
    );
    emits.append(&mut reply.emits);
    emits
}

/// Handles a Shift tap while TPS manual conversion is enabled and `token` is
/// actively composing a TPS buffer. Returns `None` when the tap should fall
/// back to the caller's normal Shift-tap behaviour (e.g. toggling English mode).
pub fn tps_shift_tap(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
) -> Option<Vec<Emit>> {
    let settings = runtime.settings.current();
    if state.language_mode.is_english()
        || state.symbol_picker.is_some()
        || !settings.is_tps_manual_conversion_enabled()
    {
        return None;
    }
    let is_active_tps = {
        let mut coordinator = runtime.lock_coordinator();
        if coordinator.current_owner() != Some(token) {
            false
        } else {
            let manager = coordinator.claim(token);
            manager.is_composing()
                && manager.is_tps_composition()
                && !manager.is_left_by_mode_change(&settings)
        }
    };
    if !is_active_tps {
        return None;
    }
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    let reply = run_key(
        runtime,
        token,
        state,
        &KeyEventSnapshot::default(),
        ComposingKeyIntent::TpsManualConvert,
        &settings,
        &bindings,
    );
    Some(reply.emits)
}

/// A click on a cap of the on-screen Sok-phah mini keyboard: types that key
/// directly into the composition (unfocusing any focused list), ignored
/// outside Sok-phah, off the 36-cap panel, or in English mode.
pub fn sokphah_keyboard_press(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
    key: &str,
) -> Vec<Emit> {
    let settings = runtime.settings.current();
    let Some(intent) =
        ComposingKeyIntent::sokphah_keyboard_press(key, settings.is_typing_sokphah())
    else {
        return Vec::new();
    };
    if state.language_mode.is_english() {
        return Vec::new();
    }
    let bindings = ComposingKeyBindings::from_document(&settings, runtime.platform());
    let mut emits = Vec::new();
    if state.symbol_picker.take().is_some() {
        present_table(runtime, state, &settings, &bindings, &mut emits);
    }
    runtime.prepare_for_first_key();
    let mut reply = run_key(
        runtime,
        token,
        state,
        &KeyEventSnapshot::default(),
        intent,
        &settings,
        &bindings,
    );
    emits.append(&mut reply.emits);
    emits
}
/// The Windows `run_key` + `perform_work`, against the recorder.
fn run_key(
    runtime: &DesktopRuntime,
    token: ContextToken,
    state: &mut EngineState,
    snapshot: &KeyEventSnapshot,
    intent: ComposingKeyIntent,
    settings: &SettingsDocument,
    bindings: &ComposingKeyBindings,
) -> KeyReply {
    // Every key gets exactly one chance at the swap: the idle arm is consumed
    // here, and only the auto-space paths re-arm it. An idle arm that opens a
    // composition without writing to the document carries over to
    // `composing_auto_space` for the duration of that composition (§23).
    let is_swap_armed = std::mem::take(&mut state.armed_auto_space);
    let was_composing_armed = state.composing_auto_space;
    let mut coordinator = runtime.lock_coordinator();
    // Ownership: a key from this context while another owns the engine
    // takes it over. The other context's composition was already finished
    // by the framework's focus-out (`end_session`), so `claim` finds nothing
    // to drop in the ordinary case; if it does (a client that skipped it),
    // the outgoing composition is dropped — the text the framework shows
    // for it stays as it is.
    if coordinator.current_owner() != Some(token) {
        log::info!(
            "key.claim token={token:?} previous={:?}",
            coordinator.current_owner()
        );
    }
    let manager = coordinator.claim(token);
    let was_composing = manager.is_composing();
    let mut surface = KeySurface {
        recorder: Recorder::new(state.can_delete_surrounding, state.surrounding.clone()),
        is_swap_armed,
        is_composing_swallow_armed: was_composing
            && was_composing_armed
            && spaces_candidate_commits(settings),
        selection: &mut state.selection,
        is_candidate_list_focused: &mut state.is_candidate_list_focused,
        is_vertical: is_vertical_layout(settings),
    };
    let handled = perform_intent(
        &intent,
        snapshot,
        settings,
        manager,
        &mut state.candidates,
        &mut surface,
    );
    let now_composing = manager.is_composing();
    let recorder = surface.recorder;
    state.armed_auto_space = recorder.armed_swap;
    state.composing_auto_space = if !now_composing {
        false
    } else if !was_composing {
        is_swap_armed && !recorder.has_written()
    } else {
        was_composing_armed && !recorder.has_written()
    };
    if recorder.has_written()
        || (!handled && key_may_mutate_host_cursor(snapshot, bindings.input_mode))
    {
        state.surrounding.outdate();
    }
    drop(coordinator);
    let mut emits = recorder.emits;
    present_table(runtime, state, settings, bindings, &mut emits);
    KeyReply { handled, emits }
}

/// An executor that records nothing: for a composition the FRAMEWORK already
/// ended — only the engine is reset.
struct NullRecorder;

impl ComposingEffectExecutor for NullRecorder {
    fn execute(&mut self, _effect: &Effect) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KeyModifiers;
    use crate::session::test_support;
    use crate::session::PAGE_SIZE;

    fn runtime() -> DesktopRuntime {
        test_support::runtime(SettingsDocument::default())
    }

    fn letter(character: &str) -> KeyEventSnapshot {
        KeyEventSnapshot::text(character, KeyModifiers::NONE)
    }

    #[test]
    fn a_password_field_gets_the_key_and_no_engine_comes_up() {
        let runtime = runtime();
        let mut state = EngineState {
            is_password_field: true,
            armed_auto_space: true,
            ..EngineState::default()
        };
        let reply = process_key(&runtime, ContextToken(1), &mut state, &letter("a"));
        assert_eq!(
            reply,
            KeyReply {
                handled: false,
                emits: Vec::new()
            }
        );
        assert!(!state.armed_auto_space);
        assert!(runtime.coordinator_if_built().is_none());
    }

    #[test]
    fn a_letter_composes_and_end_session_leaves_nothing_behind() {
        let runtime = runtime();
        let token = ContextToken(1);
        let mut state = EngineState::default();
        let reply = process_key(&runtime, token, &mut state, &letter("a"));
        assert!(reply.handled);
        assert!(is_composing(&runtime, token));
        end_session(&runtime, token, &mut state);
        assert!(!is_composing(&runtime, token));
    }

    #[test]
    fn a_click_past_the_page_does_nothing() {
        let mut state = EngineState::default();
        assert!(click_from_panel(&runtime(), &mut state, PAGE_SIZE).is_empty());
    }
}
