//! How a click on the on-screen mini keyboard reaches the key sink (desktop
//! TPS roadmap D6): the panel injects one key with `SendInput` — a window
//! procedure may not ask for an edit session (W3), a key sink may — and
//! that key names what the cap types itself, so its delivery needs no state
//! the panel left behind. The key is `VK_NONAME`, carrying the text's number
//! as its `dwExtraInfo`: the TPS caps' glyphs first, then the TL / POJ caps'
//! characters, so a click delivered after a mode switch is still read as the
//! cap it was made on.
//!
//! WPF decides both. It hands TSF a key rebuilt from its own `Key` enum with
//! scan code 0 (`TextServicesManager.TextServicesKeystroke`), so an unassigned
//! virtual key such as 0xE8 never reaches the sink and a number in the scan
//! code reaches it as 0. `VK_NONAME` is in that enum (`Key.NoName`), and the
//! extra information stays with the thread's last message: WPF, WinForms,
//! Chrome and Notepad were each seen to deliver both (2026-12-23). A host that
//! dropped it would deliver 0, which names nothing.
//!
//! A click lost on its way (focus moved to another application between the
//! click and the delivery) reaches that application as a key no layout
//! gives a character, and a later click cannot pick up its glyph.

use taigi_desktop_core::keys::{
    mini_keyboard_key, tps_keyboard_rows, ComposingKeyIntent, KeyEventSnapshot,
};
use taigi_desktop_core::settings::InputMode;

/// The virtual key a click is injected as: `VK_NONAME`, "Reserved" in the
/// Win32 virtual-key table, so no keyboard layout gives it a character. (The
/// Japanese IME's `VK_DBE_DETERMINESTRING` shares the value.)
pub const TPS_KEYBOARD_CLICK_VIRTUAL_KEY: u16 = 0xFC;

/// What every cap of `mode`'s panel types, row by row, each cap's bare layer
/// then its Shift layer.
fn cap_texts(mode: InputMode) -> impl Iterator<Item = &'static str> {
    tps_keyboard_rows(mode)
        .iter()
        .flat_map(|row| &row.caps)
        .flat_map(|cap| [Some(cap.glyph), cap.shift_glyph])
        .flatten()
}

/// The numbering a click carries: the TPS panel, then the one TL and
/// POJ share, each text with whether it is a TPS glyph.
fn panel_texts() -> impl Iterator<Item = (bool, &'static str)> {
    let glyphs = cap_texts(InputMode::Tps).map(|text| (true, text));
    glyphs.chain(cap_texts(InputMode::Tl).map(|text| (false, text)))
}

/// The number a click typing `text` on `mode`'s panel is injected with,
/// counted from 1: 0 is the extra information of a key that carries none.
pub fn click_number(text: &str, mode: InputMode) -> Option<usize> {
    let clicked = (mode == InputMode::Tps, text);
    let index = panel_texts().position(|panel_text| panel_text == clicked)?;
    Some(index + 1)
}

/// What a click's number names, or `None` for a number no click carries.
fn clicked_text(number: usize) -> Option<(bool, &'static str)> {
    panel_texts().nth(number.checked_sub(1)?)
}

/// What a delivered click types under TPS: the glyph its number names,
/// through the same check every click takes
/// (`ComposingKeyIntent::tps_keyboard_press`) — `None` outside TPS or for a
/// number that names no glyph.
pub fn click_intent(number: usize, input_mode: InputMode) -> Option<ComposingKeyIntent> {
    match clicked_text(number)? {
        (true, glyph) => ComposingKeyIntent::tps_keyboard_press(glyph, input_mode),
        (false, _) => None,
    }
}

/// The key a delivered click presses under TL and POJ (`mini_keyboard_key`) —
/// `None` under TPS or for a number that names no TL / POJ cap.
pub fn click_key(number: usize, input_mode: InputMode) -> Option<KeyEventSnapshot> {
    match clicked_text(number)? {
        (false, text) if input_mode != InputMode::Tps => mini_keyboard_key(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_types_its_glyph_only_under_tps() {
        // trace: number 1 = ㄅ (the `1` cap's bare glyph).
        assert_eq!(
            click_intent(1, InputMode::Tps),
            Some(ComposingKeyIntent::TpsKey("ㄅ".into()))
        );
        assert_eq!(click_intent(1, InputMode::Tl), None);
        assert_eq!(click_intent(1, InputMode::Poj), None);
        assert_eq!(click_key(1, InputMode::Tl), None);
        assert_eq!(click_intent(0, InputMode::Tps), None);
        assert_eq!(click_intent(usize::MAX, InputMode::Tps), None);
    }

    #[test]
    fn a_romanization_click_is_its_key_only_under_a_romanization() {
        let number = click_number("Q", InputMode::Poj).expect("a cap");
        assert_eq!(click_key(number, InputMode::Tl), mini_keyboard_key("Q"));
        assert_eq!(click_key(number, InputMode::Poj), mini_keyboard_key("Q"));
        assert_eq!(click_key(number, InputMode::Tps), None);
        assert_eq!(click_intent(number, InputMode::Tps), None);
    }

    #[test]
    fn everything_the_panels_type_round_trips_through_its_number() {
        let texts: Vec<(bool, &str)> = panel_texts().collect();
        for (is_tps, text) in &texts {
            let mode = if *is_tps {
                InputMode::Tps
            } else {
                InputMode::Tl
            };
            let number = click_number(text, mode).expect("on the panel");
            assert_eq!(clicked_text(number), Some((*is_tps, *text)));
        }
    }

    #[test]
    fn the_hyphen_both_panels_type_is_told_apart() {
        // trace: under TPS the `=` cap types the hyphen; under TL the `-` cap.
        assert_ne!(
            click_number("-", InputMode::Tps),
            click_number("-", InputMode::Tl)
        );
    }

    #[test]
    fn the_numbering_starts_at_the_first_cap_and_skips_nothing() {
        // trace: tps_keyboard_rows — the first cap is `1` (ㄅ, Shift ㆠ),
        // the second `2` (ㄉ, no Shift glyph).
        assert_eq!(click_number("ㄅ", InputMode::Tps), Some(1));
        assert_eq!(click_number("ㆠ", InputMode::Tps), Some(2));
        assert_eq!(click_number("ㄉ", InputMode::Tps), Some(3));
        assert_eq!(click_number("a", InputMode::Tps), None);
        assert_eq!(click_number("ㄅ", InputMode::Tl), None);
        assert_eq!(click_number(" ", InputMode::Tl), None);
    }

    #[test]
    fn a_number_no_click_carries_names_nothing() {
        assert_eq!(clicked_text(0), None);
        assert_eq!(clicked_text(usize::MAX), None);
    }
}
