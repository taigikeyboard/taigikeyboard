//! How a click on the on-screen mini keyboard reaches the key sink (desktop
//! TPS roadmap D6): the panel injects one key with `SendInput` — a window
//! procedure may not ask for an edit session (W3), a key sink may — and
//! that key names what the cap types itself, so its delivery needs no state
//! the panel left behind. The key is the unassigned virtual key 0xE8, carrying
//! the text's number as its scan code (`lParam` bits 16–23): the TPS caps'
//! glyphs first, then the TL / POJ caps' characters, so a click delivered
//! after a mode switch is still read as the cap it was made on.
//! A click lost on its way (focus moved to another application between the
//! click and the delivery) reaches that application as a key no layout
//! gives a character, and a later click cannot pick up its glyph.

use taigi_desktop_core::keys::{
    mini_keyboard_key, tps_keyboard_rows, ComposingKeyIntent, KeyEventSnapshot,
};
use taigi_desktop_core::settings::InputMode;

/// The virtual key a click is injected as — "Unassigned" in the Win32
/// virtual-key table, so no keyboard layout gives it a character.
pub const TPS_KEYBOARD_CLICK_VIRTUAL_KEY: u16 = 0xE8;

/// What every cap of `mode`'s panel types, row by row, each cap's bare layer
/// then its Shift layer.
fn cap_texts(mode: InputMode) -> impl Iterator<Item = &'static str> {
    tps_keyboard_rows(mode)
        .iter()
        .flat_map(|row| &row.caps)
        .flat_map(|cap| [Some(cap.glyph), cap.shift_glyph])
        .flatten()
}

/// The numbering the scan code carries: the TPS panel, then the one TL and
/// POJ share, each text with whether it is a TPS glyph.
fn panel_texts() -> impl Iterator<Item = (bool, &'static str)> {
    let glyphs = cap_texts(InputMode::Tps).map(|text| (true, text));
    glyphs.chain(cap_texts(InputMode::Tl).map(|text| (false, text)))
}

/// The scan code a click typing `text` on `mode`'s panel is injected with:
/// its number, counted from 1, so 0 names nothing.
pub fn scan_code_for_click(text: &str, mode: InputMode) -> Option<u16> {
    let clicked = (mode == InputMode::Tps, text);
    let index = panel_texts().position(|panel_text| panel_text == clicked)?;
    u16::try_from(index + 1).ok()
}

/// What a click's scan code names, or `None` for a scan code no click
/// carries.
fn clicked_text(scan_code: u32) -> Option<(bool, &'static str)> {
    let index = usize::try_from(scan_code.checked_sub(1)?).ok()?;
    panel_texts().nth(index)
}

/// What a delivered click types under TPS: the glyph its scan code names,
/// through the same check every click takes
/// (`ComposingKeyIntent::tps_keyboard_press`) — `None` outside TPS or for a
/// scan code that names no glyph.
pub fn click_intent(scan_code: u32, input_mode: InputMode) -> Option<ComposingKeyIntent> {
    match clicked_text(scan_code)? {
        (true, glyph) => ComposingKeyIntent::tps_keyboard_press(glyph, input_mode),
        (false, _) => None,
    }
}

/// The key a delivered click presses under TL and POJ (`mini_keyboard_key`) —
/// `None` under TPS or for a scan code that names no TL / POJ cap.
pub fn click_key(scan_code: u32, input_mode: InputMode) -> Option<KeyEventSnapshot> {
    match clicked_text(scan_code)? {
        (false, text) if input_mode != InputMode::Tps => mini_keyboard_key(text),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_types_its_glyph_only_under_tps() {
        // trace: scan code 1 = ㄅ (the `1` cap's bare glyph).
        assert_eq!(
            click_intent(1, InputMode::Tps),
            Some(ComposingKeyIntent::TpsKey("ㄅ".into()))
        );
        assert_eq!(click_intent(1, InputMode::Tl), None);
        assert_eq!(click_intent(1, InputMode::Poj), None);
        assert_eq!(click_key(1, InputMode::Tl), None);
        assert_eq!(click_intent(0, InputMode::Tps), None);
        assert_eq!(click_intent(0xFF, InputMode::Tps), None);
    }

    #[test]
    fn a_romanization_click_is_its_key_only_under_a_romanization() {
        let scan_code = u32::from(scan_code_for_click("Q", InputMode::Poj).expect("a cap"));
        assert_eq!(click_key(scan_code, InputMode::Tl), mini_keyboard_key("Q"));
        assert_eq!(click_key(scan_code, InputMode::Poj), mini_keyboard_key("Q"));
        assert_eq!(click_key(scan_code, InputMode::Tps), None);
        assert_eq!(click_intent(scan_code, InputMode::Tps), None);
    }

    #[test]
    fn everything_the_panels_type_round_trips_through_its_scan_code() {
        let texts: Vec<(bool, &str)> = panel_texts().collect();
        for (is_tps, text) in &texts {
            let mode = if *is_tps {
                InputMode::Tps
            } else {
                InputMode::Tl
            };
            let scan_code = scan_code_for_click(text, mode).expect("on the panel");
            assert_eq!(clicked_text(u32::from(scan_code)), Some((*is_tps, *text)));
        }
        // `lParam` carries eight bits of scan code.
        assert!(texts.len() < 0xFF, "{} texts", texts.len());
    }

    #[test]
    fn the_hyphen_both_panels_type_is_told_apart() {
        // trace: under TPS the `=` cap types the hyphen; under TL the `-` cap.
        assert_ne!(
            scan_code_for_click("-", InputMode::Tps),
            scan_code_for_click("-", InputMode::Tl)
        );
    }

    #[test]
    fn the_numbering_starts_at_the_first_cap_and_skips_nothing() {
        // trace: tps_keyboard_rows — the first cap is `1` (ㄅ, Shift ㆠ),
        // the second `2` (ㄉ, no Shift glyph).
        assert_eq!(scan_code_for_click("ㄅ", InputMode::Tps), Some(1));
        assert_eq!(scan_code_for_click("ㆠ", InputMode::Tps), Some(2));
        assert_eq!(scan_code_for_click("ㄉ", InputMode::Tps), Some(3));
        assert_eq!(scan_code_for_click("a", InputMode::Tps), None);
        assert_eq!(scan_code_for_click("ㄅ", InputMode::Tl), None);
        assert_eq!(scan_code_for_click(" ", InputMode::Tl), None);
    }

    #[test]
    fn a_scan_code_no_click_carries_names_nothing() {
        assert_eq!(clicked_text(0), None);
        assert_eq!(clicked_text(0xFF), None);
    }
}
