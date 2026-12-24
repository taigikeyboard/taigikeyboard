//! The Linux half of the session: a key as the framework hands it, the
//! IBus capability bit, and what the shared session
//! (`taigi_desktop_core::session`) only asks for: opening the settings window
//! and moving the mini keyboard. Everything else a key does
//! happens there; the caller replays [`KeyReply::emits`] after every lock is
//! dropped.

use crate::mini_keyboard;
use crate::runtime::Runtime;
use taigi_desktop_core::composing::ContextToken;
use taigi_desktop_core::global_action::toggle_mini_keyboard;
use taigi_desktop_core::session::process_key;
use taigi_linux_platform::key_translation::state::RELEASE;
use taigi_linux_platform::{open_settings, snapshot, RawKeyEvent};

pub use taigi_desktop_core::session::{
    begin_session, click_from_panel, navigate_from_panel, Emit, EngineState, KeyReply,
    SurroundingCursor, TextBeforeCaret,
};

/// `IBUS_CAP_SURROUNDING_TEXT` (ibus `src/ibustypes.h:124`).
const CAP_SURROUNDING_TEXT: u32 = 1 << 5;

/// The client's `SetCapabilities` mask, read for the one bit the session
/// cares about. A client with surrounding text also reports it, so from here
/// the swap waits for that report rather than delete blind (#866).
pub fn set_capabilities(state: &mut EngineState, capabilities: u32) {
    state.can_delete_surrounding = capabilities & CAP_SURROUNDING_TEXT != 0;
    if !state.can_delete_surrounding {
        state.surrounding = SurroundingCursor::Unavailable;
        state.text_before_caret = TextBeforeCaret::Unreported;
    } else {
        state.text_before_caret = state.surrounding.to_text_before_caret();
    }
}

/// The client's surrounding text — IBus `SetSurroundingText`, Fcitx5
/// `InputContext::surroundingText` — with the caret and the selection's
/// anchor in characters; `None` when the client holds none valid. GTK/Qt
/// modules query it before keypresses, though clients and `ibus-daemon`
/// suppress unchanged reports.
pub fn set_surrounding_text(
    runtime: &Runtime,
    token: ContextToken,
    state: &mut EngineState,
    text: Option<(&str, usize, usize)>,
) {
    if apply_surrounding_cursor(state, text) {
        taigi_desktop_core::session::disarm_auto_space(runtime, token, state);
        state.surrounding = SurroundingCursor::Selection;
        state.text_before_caret = state.surrounding.to_text_before_caret();
    }
}

fn apply_surrounding_cursor(state: &mut EngineState, text: Option<(&str, usize, usize)>) -> bool {
    let surrounding = match text {
        Some((text, cursor, anchor)) => SurroundingCursor::from_surrounding(text, cursor, anchor),
        None => SurroundingCursor::Unavailable,
    };
    let is_selection = matches!(surrounding, SurroundingCursor::Selection);
    state.surrounding = surrounding;
    state.text_before_caret = state.surrounding.to_text_before_caret();
    is_selection
}

/// A key as the framework hands it — keysym, keycode, modifier mask with
/// the release bit. Releases and bare modifier presses are answered
/// unhandled; a release also unlatches a held toggle chord.
pub fn process_raw_key(
    runtime: &Runtime,
    token: ContextToken,
    state: &mut EngineState,
    raw: RawKeyEvent,
) -> KeyReply {
    mini_keyboard::note_key(raw);
    let reply = answer_raw_key(runtime, token, state, raw);
    if raw.state & RELEASE == 0 {
        mini_keyboard::sync(runtime, token);
    }
    #[cfg(feature = "e2e-trace")]
    crate::trace::key(raw, &reply, state);
    reply
}

fn answer_raw_key(
    runtime: &Runtime,
    token: ContextToken,
    state: &mut EngineState,
    raw: RawKeyEvent,
) -> KeyReply {
    let unhandled = KeyReply {
        handled: false,
        emits: Vec::new(),
    };
    if raw.state & RELEASE != 0 {
        state.latched_chord = None;
        return unhandled;
    }
    match snapshot(raw) {
        Some(snapshot) => {
            let mut reply = process_key(runtime, token, state, &snapshot);
            run_launches(runtime, token, &mut reply.emits);
            reply
        }
        None => unhandled,
    }
}

/// The lifecycle end of a composition: the daemon has just committed (or
/// dropped) the preedit itself. See `taigi_desktop_core::session::end_session`.
pub fn end_session(runtime: &Runtime, token: ContextToken, state: &mut EngineState) -> Vec<Emit> {
    #[cfg(feature = "e2e-trace")]
    crate::trace::session_end();
    taigi_desktop_core::session::end_session(runtime, token, state)
}

/// Ends the active composition on a same-field `Reset` while keeping the last
/// surrounding-text report (`ibus-daemon` drops unchanged re-reports).
pub fn reset_session(runtime: &Runtime, token: ContextToken, state: &mut EngineState) -> Vec<Emit> {
    #[cfg(feature = "e2e-trace")]
    crate::trace::session_end();
    taigi_desktop_core::session::reset_session(runtime, token, state)
}

/// Does what the shared session asked of this side and leaves what the shells
/// replay, so both shells act alike, before any signal goes out. Every path in
/// this crate into `process_key` and `perform_global` comes through here.
pub(crate) fn run_launches(runtime: &Runtime, token: ContextToken, emits: &mut Vec<Emit>) {
    take_launches(emits, |launch| match launch {
        Emit::OpenSettings => {
            open_settings(None);
        }
        Emit::ToggleTpsKeyboard => {
            // A wish that could not be stored leaves the panel as it is.
            toggle_mini_keyboard(runtime);
            mini_keyboard::sync(runtime, token);
        }
        Emit::TpsKeyboardCapTyped(cap) => mini_keyboard::flash(cap),
        _ => {}
    });
}

/// Takes the emits no shell replays out of the list, handing each to `launch`.
fn take_launches(emits: &mut Vec<Emit>, mut launch: impl FnMut(Emit)) {
    emits.retain(|emit| {
        let is_launch = matches!(
            emit,
            Emit::OpenSettings | Emit::ToggleTpsKeyboard | Emit::TpsKeyboardCapTyped(_)
        );
        if is_launch {
            launch(emit.clone());
        }
        !is_launch
    });
}

/// The emits a shell replays, with each run of adjacent commits joined into
/// one: a key that writes a word and then its auto space reaches the client as
/// one `CommitText`. On GNOME Wayland with IBus, a client given two commits
/// back to back kept only the second, and the word was lost (e2e `s853`,
/// observed 2026-11-16). Both shells replay through this.
pub fn coalesce_commits(emits: Vec<Emit>) -> Vec<Emit> {
    let mut joined = Vec::with_capacity(emits.len());
    for emit in emits {
        if let (Emit::Commit(text), Some(Emit::Commit(previous))) = (&emit, joined.last_mut()) {
            previous.push_str(text);
            continue;
        }
        joined.push(emit);
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launches_leave_the_list_and_everything_else_keeps_its_order() {
        let mut emits = vec![
            Emit::HideLookupTable,
            Emit::OpenSettings,
            Emit::ModeChanged,
            Emit::ToggleTpsKeyboard,
        ];
        let mut launched = Vec::new();
        take_launches(&mut emits, |launch| launched.push(launch));
        assert_eq!(launched, [Emit::OpenSettings, Emit::ToggleTpsKeyboard]);
        assert_eq!(emits, vec![Emit::HideLookupTable, Emit::ModeChanged]);
    }

    #[test]
    fn only_the_surrounding_text_bit_of_the_mask_counts() {
        let mut state = EngineState::default();
        set_capabilities(&mut state, CAP_SURROUNDING_TEXT | 1);
        assert!(state.can_delete_surrounding);
        set_capabilities(&mut state, !CAP_SURROUNDING_TEXT);
        assert!(!state.can_delete_surrounding);
    }

    #[test]
    fn a_client_with_surrounding_text_holds_the_swap_until_it_reports() {
        let mut state = EngineState::default();
        set_capabilities(&mut state, CAP_SURROUNDING_TEXT);
        assert_eq!(state.text_before_caret, TextBeforeCaret::Reported(None));
        apply_surrounding_cursor(&mut state, Some(("guá ", 4, 4)));
        // A repeated SetCapabilities keeps the report: the daemon sends only
        // a text that changed.
        set_capabilities(&mut state, CAP_SURROUNDING_TEXT);
        assert_eq!(
            state.text_before_caret,
            TextBeforeCaret::Reported(Some(' '))
        );
        // Dropping CAP_SURROUNDING_TEXT clears stale surrounding state.
        set_capabilities(&mut state, 0);
        assert_eq!(state.surrounding, SurroundingCursor::Unavailable);
        assert_eq!(state.text_before_caret, TextBeforeCaret::Unreported);
        assert!(apply_surrounding_cursor(&mut state, Some(("guá ", 4, 0))));
        assert_eq!(state.surrounding, SurroundingCursor::Selection);
        set_capabilities(&mut state, CAP_SURROUNDING_TEXT);
        assert_eq!(state.text_before_caret, TextBeforeCaret::Reported(None));
        apply_surrounding_cursor(&mut state, None);
        assert_eq!(state.text_before_caret, TextBeforeCaret::Reported(None));
    }

    #[test]
    fn adjacent_commits_join_and_anything_between_keeps_them_apart() {
        let commit = |text: &str| Emit::Commit(text.to_owned());
        let emits = vec![
            Emit::ClearPreedit,
            commit("ho"),
            commit(" "),
            Emit::HideLookupTable,
            Emit::DeleteSurrounding {
                offset: -1,
                count: 1,
            },
            commit(", "),
        ];
        assert_eq!(
            coalesce_commits(emits),
            vec![
                Emit::ClearPreedit,
                commit("ho "),
                Emit::HideLookupTable,
                Emit::DeleteSurrounding {
                    offset: -1,
                    count: 1,
                },
                commit(", "),
            ]
        );
    }
}
