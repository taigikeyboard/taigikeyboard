//! What one classified key DOES to a composition — every desktop input
//! method runs it (macOS through `taigi-macos-ffi`): the engine calls per
//! [`ComposingKeyIntent`], the candidate commit, the trailing auto space and
//! its swap (§23), the punctuation this input method writes itself. Each
//! shell keeps its document and its list window behind [`IntentSurface`].

use super::{
    CandidateCommitOutcome, CandidateListChange, CandidateSource, ComposingEffectExecutor,
    ComposingManager, ConfirmCompositionThenInsertOutcome, TpsKeyOutcome,
};
use crate::engine;
use crate::keys::{
    sokphah_keyboard_cap_of, tps_keyboard_cap_of, CandidateNavigation, ComposingKeyBindings,
    ComposingKeyIntent, ComposingState, KeyEventSnapshot, ToneInputScheme, TpsKeyCapIndex,
};
use crate::platform::DesktopPlatform;
use crate::policies;
use crate::settings::{keys, InputMode, SettingsDocument, SyllableSeparator};

/// What an armed auto space allows a pass-through key to do on this surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmedAutoSpace {
    /// No auto space is armed for this key.
    None,
    /// An auto space is armed, and the client cannot delete surrounding text
    /// (e.g. a Linux terminal): an idle Space can still be swallowed, while
    /// attaching punctuation cannot swap.
    SwallowOnly,
    /// An auto space is armed and the client can replace it: attaching
    /// punctuation may swap and an idle Space may be swallowed.
    SwapAndSwallow,
}

/// The document and the list window, as the executor reaches them. It is
/// also the executor the engine's effects are replayed on.
pub trait IntentSurface: ComposingEffectExecutor {
    /// Writes `text` outside any composition (a mapped punctuation, a
    /// picked symbol, the auto space).
    fn insert_external(&mut self, text: &str);

    /// Replaces the space the last commit left with `replacement` (the
    /// swap, `guá ` + `，` → `guá，`). `false` when no swap is armed for
    /// this key, or the document cannot take it.
    fn swap_preceding_space(&mut self, replacement: &str) -> bool;

    /// Arms the swap for the next key, at the caret the last write left.
    fn arm_swap(&mut self);

    /// Disarms any preceding auto-space swallow on this key before a
    /// lifecycle / mode-change commit runs (default: no-op).
    fn disarm_composing_swallow(&mut self) {}

    /// Whether a write of this key has failed so far (a surface keeps its
    /// first failure). A surface that cannot fail answers `false`.
    fn has_write_failed(&self) -> bool;

    /// The list was refetched: show it, update it in place, or hide it.
    fn list_changed(&mut self, list: &mut CandidateSource);

    /// The list closed with the composition.
    fn list_closed(&mut self);

    /// The highlighted cell, if a list shows one.
    fn selected_index(&self) -> Option<usize>;

    /// The cell the `slot`-th selection key addresses on the page shown.
    fn index_for_key_slot(&self, slot: usize) -> Option<usize>;

    fn navigate(&mut self, direction: CandidateNavigation);

    /// The engine took what the key at `cap` types: the on-screen mini
    /// keyboard flashes that cap. A click on the panel arrives here too, as
    /// the same key; the separator Space, which has no cap, does not.
    /// Desktop TPS roadmap D6.
    fn tps_keyboard_cap_typed(&mut self, cap: TpsKeyCapIndex);

    /// Focuses the passive Sok-phah candidate list (D11 Option 1) and
    /// optionally navigates immediately.
    fn focus_candidates(&mut self, _direction: Option<CandidateNavigation>) {}

    /// Returns a focused Sok-phah candidate list to passive typing mode.
    fn unfocus_candidates(&mut self) {}

    /// A Sok-phah key was accepted: the on-screen mini keyboard flashes its cap.
    fn sokphah_keyboard_cap_typed(&mut self, _cap: TpsKeyCapIndex) {}
}

/// Runs `intent` for the key `snapshot`. Answers whether the key was
/// consumed; `false` hands it to the client.
pub fn perform_intent(
    intent: &ComposingKeyIntent,
    snapshot: &KeyEventSnapshot,
    settings: &SettingsDocument,
    manager: &mut ComposingManager,
    list: &mut CandidateSource,
    surface: &mut impl IntentSurface,
) -> bool {
    // A key path reads the key as idle once this ran (the shells call it
    // before classifying); the commits that run with no key — the picker's
    // commit-first, a host's Finalize, the Shift-tap English switch — reach
    // it only here, and a commit or pick after it finds nothing left.
    commit_composition_left_by_mode_change(settings, manager, list, surface);
    match intent {
        ComposingKeyIntent::Input(text) => {
            if is_sokphah(settings) {
                surface.unfocus_candidates();
                let mut chars = text.chars();
                if let (Some(ch), None) = (chars.next(), chars.next()) {
                    if let Some(cap) = sokphah_keyboard_cap_of(ch) {
                        surface.sokphah_keyboard_cap_typed(cap);
                    }
                }
            }
            manager.append(text, surface);
            flash_romanization_cap(text, settings, surface);
            refresh(settings, manager, list, surface);
            true
        }
        ComposingKeyIntent::TelexKey(key) => {
            manager.telex_key(key, surface);
            flash_romanization_cap(key, settings, surface);
            refresh(settings, manager, list, surface);
            true
        }
        ComposingKeyIntent::TpsKey(key) => {
            match manager.tps_key(key, surface) {
                // Typing TPS fetches nothing: the window opens on demand
                // (roadmap § D7), and a key typed over it takes it down. The
                // engine's answer already carries the converted preedit.
                TpsKeyOutcome::Taken => {
                    if let Some(cap) = tps_keyboard_cap_of(key, InputMode::Tps) {
                        surface.tps_keyboard_cap_typed(cap);
                    }
                    if settings.is_tps_direct_candidate_window_enabled() {
                        refresh(settings, manager, list, surface);
                    } else {
                        close_open_list(list, surface);
                    }
                }
                // A Space after the closed last syllable (O1, revised by D7):
                // it opens the window for the last word, as Zhuyin input
                // methods do — a window already up took the Space as its
                // confirm in the classifier. With the window switched off it
                // commits the composition as shown — no space after, TPS
                // takes none.
                TpsKeyOutcome::Refused {
                    is_caret_at_end: true,
                } if key == " " => {
                    if settings.bool(&keys::IS_CANDIDATE_WINDOW_ENABLED) {
                        refresh(settings, manager, list, surface);
                    } else {
                        manager.commit_composition(surface);
                        close_list(list, surface);
                    }
                }
                // Refused inside the composition, or the round trip failed:
                // nothing to type and nothing to commit.
                TpsKeyOutcome::Refused { .. } | TpsKeyOutcome::Failed => {}
            }
            true
        }
        ComposingKeyIntent::TpsManualConvert => {
            if manager.tps_manual_convert(
                settings.is_tps_manual_conversion_inn_variant_enabled(),
                surface,
            ) {
                if settings.is_tps_direct_candidate_window_enabled() {
                    refresh(settings, manager, list, surface);
                } else {
                    close_open_list(list, surface);
                }
            }
            true
        }
        ComposingKeyIntent::DeleteBackward => {
            if is_sokphah(settings) {
                surface.unfocus_candidates();
            }
            manager.delete_backward(surface);
            if is_tps(settings) && !settings.is_tps_direct_candidate_window_enabled() {
                close_open_list(list, surface);
            } else {
                refresh(settings, manager, list, surface);
            }
            true
        }
        ComposingKeyIntent::Commit => {
            // The preedit as rendered, whichever script the candidate list
            // led with: the romanization as typed under TL and POJ, the
            // Hanji conversion as shown under TPS.
            let appends_trailing_space = manager
                .commit_composition(surface)
                .is_some_and(|commit| commit.appends_trailing_space);
            close_list(list, surface);
            append_auto_space(appends_trailing_space, surface);
            true
        }
        ComposingKeyIntent::CommitAsTyped => {
            // TPS only: glyphs, which earn no space.
            manager.commit_composition_as_typed(surface);
            close_list(list, surface);
            true
        }
        ComposingKeyIntent::Cancel => {
            manager.cancel_composition(surface);
            close_list(list, surface);
            true
        }
        ComposingKeyIntent::CommitThenInsert(text) => {
            flash_romanization_cap(text, settings, surface);
            let document_text =
                document_punctuation(settings, text).unwrap_or_else(|| text.to_owned());
            let candidate = surface
                .selected_index()
                .and_then(|index| list.resolve(index, false));
            match manager.confirm_composition_then_insert(candidate, &document_text, surface) {
                ConfirmCompositionThenInsertOutcome::Finalized {
                    leaves_trailing_auto_space,
                } => {
                    close_list(list, surface);
                    if leaves_trailing_auto_space && !surface.has_write_failed() {
                        surface.arm_swap();
                    }
                }
                ConfirmCompositionThenInsertOutcome::Ignored
                | ConfirmCompositionThenInsertOutcome::Unavailable => {
                    refresh(settings, manager, list, surface)
                }
            }
            true
        }
        ComposingKeyIntent::CommitThenPassThrough => {
            manager.commit_composition(surface);
            // The key itself passes through to the host (Enter, Tab, Arrow,
            // host shortcut), so no trailing auto space is appended and any
            // engine arm left by the commit (`RomanSpace` / `BareHanji`)
            // cannot outlive the host action.
            manager.disarm_auto_space();
            close_list(list, surface);
            false
        }
        ComposingKeyIntent::PassThrough => {
            let Some(typed) =
                ComposingKeyIntent::document_text(snapshot, settings.choice(&keys::INPUT_MODE))
            else {
                return false;
            };
            if is_bare_space(snapshot, &typed) {
                if manager
                    .resolve_idle_key(" ", true, false, surface)
                    .is_some_and(|res| {
                        res.action()
                            == engine::IdleAutoSpaceAction::IdleAutoSpaceSwallowPrecedingSpaceOnly
                    })
                {
                    return true;
                }
                if !snapshot.is_remapped {
                    manager.note_character_typed_outside_composition(&typed);
                    return false;
                }
            }
            let punctuation = document_punctuation(settings, &typed);
            // The swap attaches what the key writes: the mark follows the
            // output's width, not the script of the word before the caret.
            let swapping = punctuation.as_deref().unwrap_or(&typed);
            if resolve_idle_pass_through(swapping, manager, surface) {
                return true;
            }
            // Text this input method writes itself: punctuation the client
            // cannot map a key to, and a remapped key's text, which the host
            // would type as the QWERTY key's (mid-composition the classifier
            // already makes printable text `CommitThenInsert`).
            let written = punctuation.or_else(|| snapshot.is_remapped.then(|| typed.clone()));
            if let Some(text) = written {
                surface.insert_external(&text);
                manager.record_external_commit(&text);
                manager.note_character_typed_outside_composition(&text);
                return true;
            }
            manager.record_external_commit(&typed);
            manager.note_character_typed_outside_composition(&typed);
            false
        }
        ComposingKeyIntent::CommitHighlightedCandidate => {
            let cell = surface.selected_index();
            commit_candidate(cell, false, settings, manager, list, surface);
            true
        }
        // Output the Other Script: the highlighted cell's OTHER script.
        ComposingKeyIntent::CommitAlternateScript => {
            let cell = surface.selected_index();
            commit_candidate(cell, true, settings, manager, list, surface);
            true
        }
        ComposingKeyIntent::SelectCandidateSlot { slot, flip } => {
            // A chord aimed at an empty slot is consumed all the same. `flip`
            // is Shift on the key: the same cell in its other script.
            let cell = surface.index_for_key_slot(*slot);
            commit_candidate(cell, *flip, settings, manager, list, surface);
            true
        }
        ComposingKeyIntent::Navigate(direction) => {
            surface.navigate(*direction);
            true
        }
        ComposingKeyIntent::FocusCandidates(direction) => {
            surface.focus_candidates(*direction);
            true
        }
        ComposingKeyIntent::UnfocusCandidates => {
            surface.unfocus_candidates();
            true
        }
        ComposingKeyIntent::OpenCandidates => {
            // An empty fetch leaves the composition up and the window shut.
            refresh(settings, manager, list, surface);
            true
        }
        ComposingKeyIntent::CloseCandidates => {
            close_list(list, surface);
            true
        }
        ComposingKeyIntent::MoveCaret(direction) => {
            // No refetch: the text did not change, so the candidates, the
            // highlight and the page still describe it. Under on-demand TPS
            // the window goes: it is opened for the word before the caret, and
            // the caret left it. Under TPS direct candidate window mode,
            // Hanji conversion is off so the list is the whole tail's
            // sentence list (as under TL / POJ) and stays up untouched.
            if is_sokphah(settings) {
                surface.unfocus_candidates();
            }
            manager.move_caret(*direction, surface);
            if is_tps(settings) && !settings.is_tps_direct_candidate_window_enabled() {
                close_open_list(list, surface);
            }
            true
        }
    }
}

/// Flashes the mini keyboard's cap for a key the composition took under TL or
/// POJ. Only while the panel is wanted: these keys are typed far more often
/// than the panel is up, and each flash is an effect the shell replays.
fn flash_romanization_cap(
    text: &str,
    settings: &SettingsDocument,
    surface: &mut impl IntentSurface,
) {
    if is_tps(settings) || is_sokphah(settings) || !settings.bool(&keys::TPS_KEYBOARD_SHOWN) {
        return;
    }
    if let Some(cap) = tps_keyboard_cap_of(text, settings.choice(&keys::INPUT_MODE)) {
        surface.tps_keyboard_cap_typed(cap);
    }
}

/// Ends a composition left behind by a cross-family mode switch (full
/// romanization, Sok-phah, or TPS; `ComposingManager::is_left_by_mode_change`):
/// commits it under the settings that drew it (Hanji conversion as shown for
/// TPS, decoded TL/POJ for Sok-phah, derived romanization for TL/POJ) and
/// closes its list so buffers never mix alphabets. `perform_intent`
/// runs it first for whatever reaches it, and every shell sends a keyless
/// `Commit` through it at the start of a key, before the key is classified
/// as idle (`ComposingManager::is_left_by_mode_change`); that covers both
/// switch chords, the menu, the settings window and a restore, without an
/// edit session outside a key. No auto space: the switch, not a word
/// boundary, ended it. Answers whether it committed.
fn commit_composition_left_by_mode_change(
    settings: &SettingsDocument,
    manager: &mut ComposingManager,
    list: &mut CandidateSource,
    surface: &mut impl IntentSurface,
) -> bool {
    if !manager.is_left_by_mode_change(settings) {
        return false;
    }
    surface.disarm_composing_swallow();
    manager.commit_composition_lifecycle(surface);
    close_list(list, surface);
    true
}

/// A symbol from the symbol picker, written at the caret as one string (so a
/// bracket pair lands as both halves) and not through the full-width map:
/// what the user picked is what they get. An attaching mark swaps with the
/// auto space a commit left, as a typed one would.
pub fn insert_symbol(
    symbol: &str,
    _settings: &SettingsDocument,
    manager: &mut ComposingManager,
    surface: &mut impl IntentSurface,
) {
    if !resolve_idle_pass_through(symbol, manager, surface) {
        surface.insert_external(symbol);
        manager.record_external_commit(symbol);
        manager.note_character_typed_outside_composition(symbol);
    }
}

/// Whether a key the classifier passes through while idle may prepend a Han-Lo
/// leading space (`我` + `q` → `我 q`, `我` + `1` → `我 1`, `100` + `箍` → `100 箍`).
pub fn pass_through_may_prepend(snapshot: &KeyEventSnapshot, settings: &SettingsDocument) -> bool {
    if !settings.effective_han_lo_auto_space() {
        return false;
    }
    let input_mode = settings.choice(&keys::INPUT_MODE);
    let tone_scheme: ToneInputScheme = if settings.is_typing_sokphah() {
        ToneInputScheme::Standard
    } else {
        settings.choice(&keys::TONE_INPUT_SCHEME)
    };
    let Some(typed) = ComposingKeyIntent::document_text(snapshot, input_mode) else {
        return false;
    };
    (dispatch::starts_with_han_lo_alphanumeric(&typed) || dispatch::starts_with_hanji(&typed))
        && !ComposingKeyIntent::starts_composition_when_idle(&typed, input_mode, tone_scheme)
}

/// Whether a key the classifier passes through is one this input method
/// consumes all the same: punctuation it writes itself (full width, the TPS
/// punctuation chord included), the text of a remapped key
/// (`KeyEventSnapshot::is_remapped`), an idle alphanumeric key eligible for
/// Han-Lo leading-space prepend ([`pass_through_may_prepend`]), an attaching
/// mark right after an auto space, or the first bare idle Space immediately
/// after an auto space (`armed`: the shell's best answer before the key runs —
/// at least the arm; a shell that knows its document cannot take the swap folds
/// that in via [`ArmedAutoSpace::SwallowOnly`]).
pub fn pass_through_may_consume(
    snapshot: &KeyEventSnapshot,
    settings: &SettingsDocument,
    armed: ArmedAutoSpace,
) -> bool {
    let Some(typed) =
        ComposingKeyIntent::document_text(snapshot, settings.choice(&keys::INPUT_MODE))
    else {
        return false;
    };
    if snapshot.is_remapped || document_punctuation(settings, &typed).is_some() {
        return true;
    }
    if pass_through_may_prepend(snapshot, settings) {
        return true;
    }
    if !spaces_candidate_commits(settings) {
        return false;
    }
    match armed {
        ArmedAutoSpace::None => false,
        ArmedAutoSpace::SwallowOnly => is_bare_space(snapshot, &typed),
        ArmedAutoSpace::SwapAndSwallow => {
            is_bare_space(snapshot, &typed) || text_may_swap(&typed, settings)
        }
    }
}

/// Whether a key the classifier passes through outside a composition would
/// consume an armed auto space: the spacing switch on
/// (`spaces_candidate_commits`), and either a bare idle Space (swallowed) or
/// attaching punctuation (`swap_auto_space`). For a shell that must make the
/// client checks before the key runs (macOS), and only asks them when this
/// holds.
pub fn pass_through_may_swap(snapshot: &KeyEventSnapshot, settings: &SettingsDocument) -> bool {
    let Some(typed) =
        ComposingKeyIntent::document_text(snapshot, settings.choice(&keys::INPUT_MODE))
    else {
        return false;
    };
    if !spaces_candidate_commits(settings) {
        return false;
    }
    if is_bare_space(snapshot, &typed) {
        return true;
    }
    let punctuation = document_punctuation(settings, &typed);
    text_may_swap(punctuation.as_deref().unwrap_or(&typed), settings)
}

/// Whether a key arriving mid-composition could commit the composition to the
/// document while the preceding-space spacing switch is active
/// (`spaces_candidate_commits`). For a shell that must make the client checks
/// before the key runs (macOS), and only asks them when this holds.
pub fn composing_key_may_swallow(
    snapshot: &KeyEventSnapshot,
    is_showing_candidates: bool,
    settings: &SettingsDocument,
    platform: DesktopPlatform,
) -> bool {
    if !spaces_candidate_commits(settings) {
        return false;
    }
    let bindings = ComposingKeyBindings::from_document(settings, platform);
    let is_showing_candidates = is_showing_candidates && bindings.is_candidate_window_enabled;
    let may_commit = |state, focused| {
        matches!(
            ComposingKeyIntent::intent_with_focus(
                snapshot,
                state,
                is_showing_candidates,
                focused,
                &bindings,
                platform,
            ),
            ComposingKeyIntent::Commit
                | ComposingKeyIntent::CommitThenInsert(_)
                | ComposingKeyIntent::CommitThenPassThrough
                | ComposingKeyIntent::CommitHighlightedCandidate
                | ComposingKeyIntent::CommitAlternateScript
                | ComposingKeyIntent::SelectCandidateSlot { .. }
        )
    };
    let may_commit_any_focus = |state| {
        may_commit(state, is_showing_candidates)
            || (is_showing_candidates && settings.is_typing_sokphah() && may_commit(state, false))
    };
    may_commit_any_focus(ComposingState::Composing)
        || (!is_showing_candidates && may_commit_any_focus(ComposingState::HyphenOnly))
}

/// Whether a picked `symbol` (`insert_symbol`) would take an armed auto
/// space's place: the swap's switch on (`spaces_candidate_commits`) and
/// `symbol` attaching punctuation or the khinsiann `·` joiner outside the
/// Space separator. For a shell that must make the swap's client checks
/// before the pick runs (macOS), and only asks them when this holds.
pub fn symbol_may_swap(symbol: &str, settings: &SettingsDocument) -> bool {
    spaces_candidate_commits(settings) && text_may_swap(symbol, settings)
}

fn text_may_swap(text: &str, settings: &SettingsDocument) -> bool {
    engine::is_attaching_punctuation(text)
        || (engine::is_joiner_punctuation(text)
            && settings.choice(&keys::SYLLABLE_SEPARATOR) != SyllableSeparator::Space)
}

/// Re-reads the candidates for the composition as it now stands. With the
/// Show Candidate Window setting off nothing is fetched, not merely not
/// shown: a list kept behind no window would hand Space and the slot keys to
/// candidates the user cannot see.
pub fn refresh_list(
    settings: &SettingsDocument,
    manager: &mut ComposingManager,
    list: &mut CandidateSource,
) {
    if !settings.bool(&keys::IS_CANDIDATE_WINDOW_ENABLED) {
        list.clear();
        return;
    }
    match manager.fetch_candidates().list_change() {
        CandidateListChange::Replace(candidates) => list.set(candidates, manager),
        CandidateListChange::Clear => list.clear(),
    }
}

/// Re-presents an OPEN list under the settings in force right now, after a
/// switch that changed them: refetched when the change alters which
/// candidates exist (`refetch`), otherwise the same list re-rendered in
/// place. An empty list stays empty — a switch never opens one — and a
/// refetch obeys the Show Candidate Window setting like any other. Under
/// TPS the list closes: it was opened for one word of a conversion the new
/// settings may walk differently (Hanji conversion H8). Answers whether a
/// list is left to show.
pub fn represent_list(
    settings: &SettingsDocument,
    manager: &mut ComposingManager,
    list: &mut CandidateSource,
    refetch: bool,
) -> bool {
    represent_list_following(settings, manager, list, refetch, 0).is_some()
}

/// [`represent_list`], answering where the selection on cell `selected`
/// goes: the same cell when the list is only re-rendered, the cell showing
/// the same word when it was fetched again
/// ([`CandidateSource::cell_following`] — a word the new list lacks hands it
/// to a neighbour). `None` when no list is left to show.
pub fn represent_list_following(
    settings: &SettingsDocument,
    manager: &mut ComposingManager,
    list: &mut CandidateSource,
    refetch: bool,
    selected: usize,
) -> Option<usize> {
    if manager.is_tps_composition() {
        list.clear();
    }
    if list.is_empty() {
        return None;
    }
    let selected = if refetch {
        let previous = list.clone();
        refresh_list(settings, manager, list);
        list.cell_following(&previous, selected)
    } else {
        list.refresh_presentation(manager);
        selected.min(list.len().saturating_sub(1))
    };
    (!list.is_empty()).then_some(selected)
}

fn refresh(
    settings: &SettingsDocument,
    manager: &mut ComposingManager,
    list: &mut CandidateSource,
    surface: &mut impl IntentSurface,
) {
    refresh_list(settings, manager, list);
    surface.list_changed(list);
}

fn close_list(list: &mut CandidateSource, surface: &mut impl IntentSurface) {
    list.clear();
    surface.list_closed();
}

/// `close_list` for a list that may not be up — under TPS typing, where the
/// window is shut on almost every key and a close each time would be noise.
fn close_open_list(list: &mut CandidateSource, surface: &mut impl IntentSurface) {
    if !list.is_empty() {
        close_list(list, surface);
    }
}

fn is_tps(settings: &SettingsDocument) -> bool {
    settings.choice(&keys::INPUT_MODE) == InputMode::Tps
}

fn is_sokphah(settings: &SettingsDocument) -> bool {
    settings.is_typing_sokphah()
}

/// Commits the candidate behind cell `cell`, in the cell's own script or
/// (`flip`) the other one; the engine resolves what that script writes and
/// whether it earns the auto space. No cell (no list, an index past it)
/// commits nothing. Under TPS there is no other script to flip to — the
/// engine's `Other` would write raw TL — so a flip commits the cell's own.
/// A nail refetches the list when the engine asks for it; a pick under a TPS
/// Hanji conversion does not, and the window closes (H4).
fn commit_candidate(
    cell: Option<usize>,
    flip: bool,
    settings: &SettingsDocument,
    manager: &mut ComposingManager,
    list: &mut CandidateSource,
    surface: &mut impl IntentSurface,
) {
    let flip = flip && !is_tps(settings);
    let Some((candidate, script)) = cell.and_then(|index| list.resolve(index, flip)) else {
        return;
    };
    let outcome = manager.commit_candidate(candidate, script, surface);
    log::debug!("candidate.commit {outcome:?}");
    match outcome {
        CandidateCommitOutcome::Finalized {
            appends_trailing_space,
            ..
        } => {
            close_list(list, surface);
            append_auto_space(appends_trailing_space, surface);
        }
        CandidateCommitOutcome::Nailed { refetch: false } => {
            if settings.is_tps_direct_candidate_window_enabled() {
                refresh(settings, manager, list, surface);
            } else {
                close_list(list, surface);
            }
        }
        CandidateCommitOutcome::Nailed { refetch: true } => {
            if is_sokphah(settings) {
                surface.unfocus_candidates();
            }
            refresh(settings, manager, list, surface);
        }
        CandidateCommitOutcome::Ignored | CandidateCommitOutcome::Unavailable => {
            refresh(settings, manager, list, surface)
        }
    }
}

fn is_bare_space(snapshot: &KeyEventSnapshot, typed: &str) -> bool {
    typed == " " && snapshot.modifiers.is_empty()
}

/// Asks the engine whether `text` written outside a composition swaps with an
/// armed auto space or prepends a Han-Lo leading space, and executes the
/// verdict against `surface`.
fn resolve_idle_pass_through(
    text: &str,
    manager: &mut ComposingManager,
    surface: &mut impl IntentSurface,
) -> bool {
    let Some(res) = manager.resolve_idle_key(text, false, false, surface) else {
        return false;
    };
    match res.action() {
        engine::IdleAutoSpaceAction::IdleAutoSpaceSwapPrecedingSpaceWithText => {
            if !surface.swap_preceding_space(&res.replacement_text) {
                return false;
            }
            manager.note_character_typed_outside_composition(text);
            if matches!(
                res.next_arm(),
                engine::AutoSpaceArmKind::AutoSpaceArmRomanSpace
                    | engine::AutoSpaceArmKind::AutoSpaceArmBracketSpace
            ) {
                surface.arm_swap();
            }
            true
        }
        engine::IdleAutoSpaceAction::IdleAutoSpacePrependLeadingSpaceToText => {
            surface.insert_external(&res.replacement_text);
            manager.note_character_typed_outside_composition(text);
            true
        }
        _ => false,
    }
}

/// The trailing auto space after an explicit commit that the engine marked
/// `appends_trailing_space`, and the swap armed on it when no write of this
/// key failed. Lifecycle commits never come here.
fn append_auto_space(appends_trailing_space: bool, surface: &mut impl IntentSurface) {
    if !appends_trailing_space {
        return;
    }
    surface.insert_external(" ");
    if !surface.has_write_failed() {
        surface.arm_swap();
    }
}

/// The switch a candidate commit and the swap read (`policies::spaces_candidate_commits`):
/// effective Romanization Auto-Space, or effective Annotate in Brackets (both TPS-exempt).
pub fn spaces_candidate_commits(settings: &SettingsDocument) -> bool {
    policies::spaces_candidate_commits(
        settings.effective_auto_space(),
        settings.effective_output_both_scripts(),
    )
}

/// The full-width mark this input method writes for `text`, or `None` when
/// the host writes the key: mapped only under the DERIVED width, so
/// roman-only stays half-width, combined follows the stored swap and TPS is
/// always full.
fn document_punctuation(settings: &SettingsDocument, text: &str) -> Option<String> {
    settings
        .engine_settings()
        .is_full_width_punctuation
        .then(|| policies::full_width_mapped(text))
        .flatten()
}
