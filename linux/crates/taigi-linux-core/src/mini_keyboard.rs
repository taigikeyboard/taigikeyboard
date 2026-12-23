//! The on-screen mini keyboard on Linux (desktop TPS roadmap D6): a window of
//! the popup process, up while the user wants it (`tpsKeyboardShown`) and an
//! engine of this process has the keyboard focus. The shells report the focus
//! and hand a click back; what it types is the shared session's
//! ([`taigi_desktop_core::session::tps_keyboard_press`]).
//!
//! The focus moves it, never a session's end: a client's reset ends and begins
//! the session in place, and the panel must not blink on each.

use crate::popup;
use crate::runtime::Runtime;
use crate::session::{run_launches, Emit, EngineState};
use std::sync::Mutex;
use taigi_desktop_core::composing::ContextToken;
use taigi_desktop_core::keys::{
    tps_keyboard_rows, MiniKeyboardPlacement, TpsKeyCap, TpsKeyCapIndex,
};
use taigi_desktop_core::session::tps_keyboard_press;
use taigi_desktop_core::settings::{keys, InputMode, SettingChoice, SettingsDocument};
use taigi_linux_platform::{RawKeyEvent, ShiftKey};
use taigikeyboard_popup::KeyboardPanel;

/// One panel for the process, as there is one keyboard focus.
struct Shared {
    /// The engine with the keyboard focus: a click types into it.
    owner: Option<ContextToken>,
    /// Whether Shift is down. The window sees no modifiers, the engine sees
    /// every key.
    is_shift_held: bool,
    /// What the window was last asked for.
    shown: Option<KeyboardPanel>,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared {
    owner: None,
    is_shift_held: false,
    shown: None,
});

/// A click on a cap, as [`popup::Event::Press`] reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapPress {
    pub cap: TpsKeyCapIndex,
    pub is_top_half: bool,
}

impl CapPress {
    pub fn new(row: u32, cap: u32, is_top_half: bool) -> Self {
        Self {
            cap: TpsKeyCapIndex {
                row: row as usize,
                cap: cap as usize,
            },
            is_top_half,
        }
    }

    /// One number for the C ABI: the row, the cap and the half, a byte each.
    pub fn to_bits(self) -> u32 {
        (self.cap.row as u32) << 16 | (self.cap.cap as u32) << 8 | u32::from(self.is_top_half)
    }

    pub fn from_bits(bits: u32) -> Self {
        Self::new(bits >> 16, bits >> 8 & 0xff, bits & 1 != 0)
    }
}

fn shared() -> std::sync::MutexGuard<'static, Shared> {
    SHARED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// `token`'s engine took the keyboard focus, or this input method was switched
/// to in the focused field.
pub fn focus_in(runtime: &Runtime, token: ContextToken) {
    let mut shared = shared();
    shared.owner = Some(token);
    shared.is_shift_held = false;
    shared.sync(&runtime.settings.current());
}

/// `token`'s engine lost the focus, was switched away from or is gone. Another
/// engine's focus, which may have come first, stands.
pub fn focus_out(token: ContextToken) {
    let mut shared = shared();
    if shared.owner == Some(token) {
        shared.owner = None;
        shared.show(None);
    }
}

/// The panel as the settings want it now — asked after every key and menu row,
/// since a chord, a menu row or the settings window may have moved them.
pub(crate) fn sync(runtime: &Runtime, token: ContextToken) {
    let mut shared = shared();
    if shared.owner == Some(token) {
        shared.sync(&runtime.settings.current());
    }
}

/// Reads whether Shift is down off a key. A framework's modifier mask is the
/// state before the key, so Shift itself is read from the key.
pub(crate) fn note_key(raw: RawKeyEvent) {
    shared().is_shift_held = match ShiftKey::of(raw) {
        ShiftKey::Pressed => true,
        ShiftKey::Released => false,
        ShiftKey::Other { is_shift_held } => is_shift_held,
    };
}

/// The engine took the key of `cap`: it lights for a moment.
pub(crate) fn flash(cap: TpsKeyCapIndex) {
    if shared().shown.is_some() {
        popup::flash_keyboard(cap);
    }
}

/// A click on a cap types into `token`'s engine — nothing once the focus has
/// moved on from it.
pub fn press(
    runtime: &Runtime,
    token: ContextToken,
    state: &mut EngineState,
    press: CapPress,
) -> Vec<Emit> {
    let is_shift_held = {
        let shared = shared();
        if shared.owner != Some(token) {
            return Vec::new();
        }
        shared.is_shift_held
    };
    let mode = runtime.settings.current().choice(&keys::INPUT_MODE);
    let Some(cap) = cap_at(mode, press.cap) else {
        return Vec::new();
    };
    let text = cap.pressed_glyph(press.is_top_half, is_shift_held);
    let mut emits = tps_keyboard_press(runtime, token, state, text);
    run_launches(runtime, token, &mut emits);
    emits
}

/// The user dragged or resized the panel ([`popup::Event::Placed`]): the place
/// is stored, for the next focus and the next session.
pub fn store_placement(runtime: &Runtime, x: f64, y: f64, scale: f64) {
    let placement = MiniKeyboardPlacement {
        shares: Some((x, y)),
        scale,
    };
    runtime.update_settings("mini_keyboard_placed", |document| placement.store(document));
    let mut shared = shared();
    if shared.owner.is_some() {
        shared.sync(&runtime.settings.current());
    }
}

fn cap_at(mode: InputMode, index: TpsKeyCapIndex) -> Option<TpsKeyCap> {
    tps_keyboard_rows(mode)
        .get(index.row)?
        .caps
        .get(index.cap)
        .copied()
}

impl Shared {
    fn sync(&mut self, document: &SettingsDocument) {
        let wanted = panel(document).filter(|_| self.owner.is_some());
        self.show(wanted);
    }

    /// Nothing is sent when nothing changed: this runs after every key.
    fn show(&mut self, wanted: Option<KeyboardPanel>) {
        if wanted == self.shown {
            return;
        }
        popup::show_keyboard(wanted.clone());
        self.shown = wanted;
    }
}

/// The panel `document` asks for; `None` while the user does not want it.
fn panel(document: &SettingsDocument) -> Option<KeyboardPanel> {
    if !document.bool(&keys::TPS_KEYBOARD_SHOWN) {
        return None;
    }
    let mode: InputMode = document.choice(&keys::INPUT_MODE);
    let placement = MiniKeyboardPlacement::from_document(document);
    Some(KeyboardPanel {
        mode: mode.raw().to_owned(),
        place: placement.shares,
        scale: placement.scale,
        chrome: popup::chrome_from(document),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::composing_turn as turn;
    use crate::session::process_raw_key;
    use taigi_linux_platform::key_translation::state;

    const TOKEN: ContextToken = ContextToken(9001);
    const OTHER: ContextToken = ContextToken(9002);
    const SHIFT_L: u32 = 0xffe1;

    fn runtime(mode: InputMode) -> (tempfile::TempDir, Runtime) {
        let (directory, runtime) = crate::runtime::temporary_runtime();
        assert!(runtime.update_settings("test", |document| {
            document.set_choice(&keys::INPUT_MODE, mode);
            document.set_bool(&keys::TPS_KEYBOARD_SHOWN, true);
        }));
        (directory, runtime)
    }

    /// Leaves nothing composing: the engine under every runtime here is one per
    /// process.
    fn finish(runtime: &Runtime, token: ContextToken, state: &mut EngineState) {
        crate::session::end_session(runtime, token, state);
        focus_out(token);
    }

    fn click(row: usize, cap: usize) -> CapPress {
        CapPress {
            cap: TpsKeyCapIndex { row, cap },
            is_top_half: false,
        }
    }

    fn preedit(emits: &[Emit]) -> Option<&str> {
        emits.iter().rev().find_map(|emit| match emit {
            Emit::Preedit { text, .. } => Some(text.as_str()),
            _ => None,
        })
    }

    #[test]
    fn a_click_types_under_every_mode() {
        let _turn = turn();
        // trace: row 1 is `qwertyuiop` (`tps_keyboard_rows` ROWS), cap 4 `t`:
        // the letter under TL and POJ, its glyph ㄔ under TPS.
        for (mode, expected) in [
            (InputMode::Tl, "t"),
            (InputMode::Poj, "t"),
            (
                InputMode::Tps,
                cap_at(InputMode::Tps, click(1, 4).cap)
                    .expect("a cap")
                    .glyph,
            ),
        ] {
            let (_directory, runtime) = runtime(mode);
            let mut state = EngineState::default();
            focus_in(&runtime, TOKEN);
            let emits = press(&runtime, TOKEN, &mut state, click(1, 4));
            assert_eq!(preedit(&emits), Some(expected), "{mode:?} {emits:?}");
            finish(&runtime, TOKEN, &mut state);
        }
    }

    #[test]
    fn an_idle_punctuation_click_is_written_by_the_engine() {
        let _turn = turn();
        // The host got no such key, so nothing may pass through to it.
        let (_directory, runtime) = runtime(InputMode::Tl);
        let mut state = EngineState::default();
        focus_in(&runtime, TOKEN);
        // trace: row 3 is `zxcvbnm,./`, cap 9 `/`, no composing key of TL.
        let emits = press(&runtime, TOKEN, &mut state, click(3, 9));
        assert!(
            emits.iter().any(|emit| matches!(emit, Emit::Commit(_))),
            "{emits:?}"
        );
        finish(&runtime, TOKEN, &mut state);
    }

    #[test]
    fn a_click_after_the_focus_left_types_nothing() {
        let _turn = turn();
        let (_directory, runtime) = runtime(InputMode::Tl);
        let mut state = EngineState::default();
        focus_in(&runtime, TOKEN);
        // The new field's focus may arrive before the old one's loss.
        focus_in(&runtime, OTHER);
        focus_out(TOKEN);
        assert!(press(&runtime, TOKEN, &mut state, click(1, 4)).is_empty());
        assert!(!press(&runtime, OTHER, &mut state, click(1, 4)).is_empty());
        finish(&runtime, OTHER, &mut state);
        assert!(shared().shown.is_none());
    }

    #[test]
    fn a_password_field_takes_no_click() {
        let _turn = turn();
        let (_directory, runtime) = runtime(InputMode::Tl);
        let mut state = EngineState {
            is_password_field: true,
            ..EngineState::default()
        };
        focus_in(&runtime, TOKEN);
        assert!(press(&runtime, TOKEN, &mut state, click(1, 4)).is_empty());
        focus_out(TOKEN);
    }

    #[test]
    fn shift_is_read_from_the_keys() {
        let _turn = turn();
        let key = |keyval, state| RawKeyEvent {
            keyval,
            keycode: 0,
            state,
        };
        // The mask of a Shift press does not have Shift yet, and that of its
        // release still does.
        note_key(key(SHIFT_L, 0));
        assert!(shared().is_shift_held);
        note_key(key(SHIFT_L, state::SHIFT | state::RELEASE));
        assert!(!shared().is_shift_held);
        note_key(key(0x41, state::SHIFT));
        assert!(shared().is_shift_held);
        note_key(key(0x61, 0));
        assert!(!shared().is_shift_held);
    }

    #[test]
    fn the_chord_shows_and_hides_the_panel_and_a_mode_switch_redraws_it() {
        let _turn = turn();
        let (_directory, runtime) = runtime(InputMode::Tl);
        let mut state = EngineState::default();
        focus_in(&runtime, TOKEN);
        let mode = || shared().shown.as_ref().map(|panel| panel.mode.clone());
        assert_eq!(mode().as_deref(), Some(InputMode::Tl.raw()));
        let activate = |state: &mut EngineState, action: &str| {
            crate::chrome::activate_menu(&runtime, TOKEN, state, action)
        };
        activate(&mut state, "toggleTps");
        assert_eq!(mode().as_deref(), Some(InputMode::Tps.raw()));
        let row = taigi_desktop_core::keys::ShortcutAction::ShowTpsKeyboard.raw();
        activate(&mut state, row);
        assert_eq!(mode(), None);
        activate(&mut state, row);
        assert!(mode().is_some());
        // A reset in place keeps it: only the focus takes it down.
        crate::session::end_session(&runtime, TOKEN, &mut state);
        assert!(mode().is_some());
        focus_out(TOKEN);
        assert_eq!(mode(), None);
    }

    #[test]
    fn a_dragged_panel_is_stored_and_asked_for_again() {
        let _turn = turn();
        let (_directory, runtime) = runtime(InputMode::Tl);
        focus_in(&runtime, TOKEN);
        let placement = MiniKeyboardPlacement {
            shares: Some((0.25, 0.5)),
            scale: 1.5,
        };
        store_placement(&runtime, 0.25, 0.5, 1.5);
        assert_eq!(
            MiniKeyboardPlacement::from_document(&runtime.settings.current()),
            placement
        );
        let shown = shared().shown.clone().expect("up");
        assert_eq!((shown.place, shown.scale), (Some((0.25, 0.5)), 1.5));
        focus_out(TOKEN);
    }

    #[test]
    fn a_typed_key_keeps_the_panel_in_step_with_the_settings() {
        let _turn = turn();
        let (_directory, runtime) = runtime(InputMode::Tl);
        let mut state = EngineState::default();
        focus_in(&runtime, TOKEN);
        // The settings window, another process, takes the panel down.
        assert!(runtime.update_settings("test", |document| {
            document.set_bool(&keys::TPS_KEYBOARD_SHOWN, false);
        }));
        assert!(shared().shown.is_some());
        process_raw_key(
            &runtime,
            TOKEN,
            &mut state,
            RawKeyEvent {
                keyval: 0x61,
                keycode: 38,
                state: 0,
            },
        );
        assert!(shared().shown.is_none());
        finish(&runtime, TOKEN, &mut state);
    }

    #[test]
    fn a_press_survives_the_c_abi() {
        for press in [
            click(3, 11),
            CapPress {
                is_top_half: true,
                ..click(0, 0)
            },
        ] {
            assert_eq!(CapPress::from_bits(press.to_bits()), press);
        }
    }
}
