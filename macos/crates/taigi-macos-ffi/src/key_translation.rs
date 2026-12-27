//! An `NSEvent`'s fields, as Swift sends them (`KeyEvent`), turned into the
//! core's `KeyEventSnapshot` (docs/architecture/macos-desktop-core-roadmap.md
//! D3) — the `taigi-linux-platform` `key_translation` precedent, tested
//! without an event. The constants are AppKit's and Carbon's, checked with a
//! `swift` probe against the macOS 27 SDK.

use taigi_desktop_core::keys::{
    is_keypad_key_code, mini_keyboard_key, KeyEventSnapshot, KeyModifiers, LineEdgeKey,
    NavigationKey, RecordedPress,
};
use taigi_desktop_core::policies::{is_bare_shifted_chord_key, is_punctuation_chord_key};

use crate::proto::KeyEvent;

/// `NSEvent.ModifierFlags` bits, by role (`KeyModifiers`): ⌘ is the host
/// chord the core calls `win`, ⌥ its `alt`. Caps Lock, the numeric pad,
/// Help and Fn say how a key was reached, not which key it is, and are
/// dropped — as `KeyEventSnapshot.chordingModifiers` drops them.
pub(crate) const SHIFT: u64 = 1 << 17;
pub(crate) const CONTROL: u64 = 1 << 18;
pub(crate) const OPTION: u64 = 1 << 19;
pub(crate) const COMMAND: u64 = 1 << 20;
const NUMERIC_PAD: u64 = 1 << 21;

/// Carbon's ANSI key codes (`kVK_ANSI_*`, positions on the keyboard) for the
/// number row and keypad keys the core reads by position, each with the code
/// the core spells it with (the Windows virtual key). `6` and `9` sit out of
/// numeric order on Carbon's side. The semicolon follows its layout character
/// instead (`core_key_code`).
const KEY_CODES: [(u32, u16); 25] = [
    (0x12, 0x31), // 1
    (0x13, 0x32), // 2
    (0x14, 0x33), // 3
    (0x15, 0x34), // 4
    (0x17, 0x35), // 5
    (0x16, 0x36), // 6
    (0x1A, 0x37), // 7
    (0x1C, 0x38), // 8
    (0x19, 0x39), // 9
    // The keypad (`kVK_ANSI_Keypad*`): its `1`…`9` are the TPS slot keys
    // (`CandidateSlotKeySet::TpsDigits`) and no keypad key is a TPS layout key
    // (`tps_layout.rs`). `8` and `9` skip 0x5A; `=` has no Windows keypad
    // key and takes `VK_OEM_NEC_EQUAL`.
    (0x52, 0x60),
    (0x43, 0x6A),
    (0x45, 0x6B),
    (0x4E, 0x6D),
    (0x41, 0x6E),
    (0x4B, 0x6F),
    (0x51, 0x92),
    (0x53, 0x61),
    (0x54, 0x62),
    (0x55, 0x63),
    (0x56, 0x64),
    (0x57, 0x65),
    (0x58, 0x66),
    (0x59, 0x67),
    (0x5B, 0x68),
    (0x5C, 0x69),
];

/// The snapshot the classifier reads off `event`. `special_key` is
/// `NSEvent.specialKey?.rawValue`: any value makes a named special key
/// (Return and Delete included, as AppKit names them), and six of them are
/// the navigation keys (`NavigationKey.init(NSEvent.SpecialKey)`).
///
/// A mini-keyboard click is the core's key for its cap; text no cap types is a
/// key that types nothing (`is_stale_click` turns it away first).
pub(crate) fn snapshot(event: &KeyEvent) -> KeyEventSnapshot {
    if let Some(text) = &event.mini_keyboard_text {
        return mini_keyboard_key(text).unwrap_or_default();
    }
    let unmodified = event
        .characters_ignoring_modifiers
        .as_deref()
        .or(event.characters.as_deref());
    KeyEventSnapshot {
        characters: event.characters.clone(),
        characters_ignoring_modifiers: event.characters_ignoring_modifiers.clone(),
        key_code: event
            .key_code
            .and_then(|carbon| core_key_code(carbon, unmodified)),
        modifiers: modifiers(event.modifier_flags),
        is_named_special_key: event.special_key.is_some(),
        navigation_key: event.special_key.and_then(navigation_key),
        line_edge_key: event.special_key.and_then(line_edge_key),
        is_remapped: false,
    }
}

/// The US Shift layer for non-letter keys, used to resolve bare-shifted TPS
/// punctuation chords (e.g. `⌥1` → `!` → `！`) and shifted Option chords.
fn us_shifted_character(unshifted: &str) -> Option<&'static str> {
    match unshifted {
        "`" => Some("~"),
        "1" => Some("!"),
        "2" => Some("@"),
        "3" => Some("#"),
        "4" => Some("$"),
        "5" => Some("%"),
        "6" => Some("^"),
        "7" => Some("&"),
        "8" => Some("*"),
        "9" => Some("("),
        "0" => Some(")"),
        "-" => Some("_"),
        "=" => Some("+"),
        "[" => Some("{"),
        "]" => Some("}"),
        "\\" => Some("|"),
        ";" => Some(":"),
        "'" => Some("\""),
        "," => Some("<"),
        "." => Some(">"),
        "/" => Some("?"),
        _ => None,
    }
}

/// Rewrites a macOS snapshot for TPS punctuation chords (#1243, aligned with
/// #1413/#1414) so `taigi_desktop_core`'s `tps_punctuation_chord` handles
/// them without altering Windows/Linux behavior:
/// - Option (⌥) replaces Control (⌃) as the TPS punctuation chord modifier on
///   macOS, and Control on a mapped punctuation key is rewritten to a host
///   chord (Alt) so the core leaves it to the host app.
/// - Bare main-block keys in `policies::is_bare_shifted_chord_key` (except
///   `=`) type the full-width mark of their US Shift layer (e.g. `⌥1` → `！`,
///   `⌥/` → `？`, `⌥-` → `——`). Keypad keys (`is_keypad_key_code` /
///   `NUMERIC_PAD`) are excluded.
/// - `⌥=` and `⌃=` are excluded from TPS punctuation chords; plain `+`
///   (`Shift + =`) still maps to `＋` via `full_width_mapped`.
pub(crate) fn tps_punctuation_snapshot(
    event: &KeyEvent,
    snapshot: &KeyEventSnapshot,
) -> Option<KeyEventSnapshot> {
    if snapshot.is_named_special_key {
        return None;
    }
    let mods = snapshot.modifiers;
    if mods.control && !mods.alt && !mods.win {
        if snapshot
            .unmodified_characters()
            .is_some_and(is_punctuation_chord_key)
        {
            return Some(KeyEventSnapshot {
                modifiers: KeyModifiers {
                    control: false,
                    alt: true,
                    ..mods
                },
                ..snapshot.clone()
            });
        }
        return None;
    }
    if !mods.alt || mods.control || mods.win {
        return None;
    }
    if event.modifier_flags & NUMERIC_PAD != 0 || snapshot.key_code.is_some_and(is_keypad_key_code)
    {
        return None;
    }
    let unmodified = snapshot.unmodified_characters()?;
    let mark_key = if mods.shift || (is_bare_shifted_chord_key(unmodified) && unmodified != "=") {
        us_shifted_character(unmodified).unwrap_or(unmodified)
    } else {
        unmodified
    };
    if !is_punctuation_chord_key(mark_key) {
        return None;
    }
    Some(KeyEventSnapshot {
        characters_ignoring_modifiers: Some(mark_key.to_owned()),
        modifiers: KeyModifiers {
            shift: mods.shift,
            control: true,
            alt: false,
            win: false,
        },
        ..snapshot.clone()
    })
}

/// Whether `event` is a click on a cap TL and POJ do not have — a TPS glyph
/// clicked as the mode changed under the panel.
pub(crate) fn is_stale_click(event: &KeyEvent) -> bool {
    event
        .mini_keyboard_text
        .as_deref()
        .is_some_and(|text| mini_keyboard_key(text).is_none())
}

/// `kVK_Escape` — the Escape KEY, which the recorder leaves on whatever the
/// layout types for it (`key_rules.rs` `press` reads the key code).
pub(crate) const ESCAPE_KEY_CODE: u32 = 0x35;

/// `NSDeleteFunctionKey`, the forward Delete (⌦).
const FORWARD_DELETE: u32 = 0xF728;

/// The press a shortcut-recording field hands `evaluate_press`: what the
/// key types with no modifier held, the chording modifiers and the core's
/// key code. A repeat never gets here — Swift drops it first.
///
/// A bare forward Delete is read as Delete (`\u{7F}`), so the core blanks
/// the field as the Swift recorder does for `.deleteForward`; with a
/// modifier it stays `F728` and records (⌃⌦, ⇧⌦). Only here: on the key
/// path ⌦ stays what it is — read as `\u{7F}` it would delete backward
/// (roadmap D3).
pub(crate) fn recorded_press(event: &KeyEvent) -> RecordedPress {
    let modifiers = modifiers(event.modifier_flags);
    let key = if modifiers.is_empty() && event.special_key == Some(FORWARD_DELETE) {
        Some("\u{7F}".to_owned())
    } else {
        event
            .characters_ignoring_modifiers
            .clone()
            .or_else(|| event.characters.clone())
    };
    let key_code = event
        .key_code
        .and_then(|carbon| core_key_code(carbon, key.as_deref()));
    RecordedPress {
        key,
        modifiers,
        key_code,
        is_repeat: false,
    }
}

pub(crate) fn modifiers(flags: u64) -> KeyModifiers {
    KeyModifiers {
        shift: flags & SHIFT != 0,
        control: flags & CONTROL != 0,
        alt: flags & OPTION != 0,
        win: flags & COMMAND != 0,
    }
}

/// The core's key identity. Number-row and keypad keys retain their positions;
/// semicolon follows the selected layout's `;` / shifted `:` character.
/// Carbon 0x29 types S under Dvorak and O under Colemak, so treating that
/// position as semicolon would select slot nine instead of typing the letter.
fn core_key_code(carbon: u32, unmodified: Option<&str>) -> Option<u16> {
    match KEY_CODES.iter().find(|(mac, _)| *mac == carbon) {
        Some((_, core)) => Some(*core),
        None if matches!(unmodified, Some(";" | ":")) => {
            Some(0xBA) // VK_OEM_1, the core's semicolon key.
        }
        None => None,
    }
}

/// `NSUpArrowFunctionKey` … `NSPageDownFunctionKey`.
fn navigation_key(special_key: u32) -> Option<NavigationKey> {
    match special_key {
        0xF700 => Some(NavigationKey::UpArrow),
        0xF701 => Some(NavigationKey::DownArrow),
        0xF702 => Some(NavigationKey::LeftArrow),
        0xF703 => Some(NavigationKey::RightArrow),
        0xF72C => Some(NavigationKey::PageUp),
        0xF72D => Some(NavigationKey::PageDown),
        _ => None,
    }
}

/// `NSHomeFunctionKey` / `NSEndFunctionKey` (fn+← / fn+→ on a laptop).
fn line_edge_key(special_key: u32) -> Option<LineEdgeKey> {
    match special_key {
        0xF729 => Some(LineEdgeKey::Home),
        0xF72B => Some(LineEdgeKey::End),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::key_event;
    use taigi_desktop_core::keys::{
        evaluate_press, ChordRejection, ComposingKeyBindings, ComposingKeyIntent, ComposingState,
        RecorderOutcome, RecorderTier,
    };
    use taigi_desktop_core::platform::DesktopPlatform;

    fn event(characters: &str, modifier_flags: u64) -> KeyEvent {
        key_event(characters, modifier_flags, None)
    }

    #[test]
    fn modifiers_map_by_role_and_the_rest_are_dropped() {
        // trace: NSEvent.ModifierFlags — capsLock 0x10000, shift 0x20000,
        // control 0x40000, option 0x80000, command 0x100000, numericPad
        // 0x200000, help 0x400000, function 0x800000.
        let cases = [
            (0x20000, KeyModifiers::SHIFT),
            (0x40000, KeyModifiers::CONTROL),
            (0x80000, KeyModifiers::ALT),
            (0x100000, KeyModifiers::WIN),
            (0x10000 | 0x200000 | 0x400000 | 0x800000, KeyModifiers::NONE),
            (
                0x1E0000 | 0x800000,
                KeyModifiers::SHIFT
                    .with(KeyModifiers::CONTROL)
                    .with(KeyModifiers::ALT)
                    .with(KeyModifiers::WIN),
            ),
        ];
        for (flags, expected) in cases {
            assert_eq!(
                snapshot(&event("a", flags)).modifiers,
                expected,
                "{flags:#x}"
            );
        }
    }

    #[test]
    fn the_number_row_and_keypad_reach_the_core_as_its_codes() {
        // trace: kVK_ANSI_1…9 = 12 13 14 15 17 16 1A 1C 19 (Carbon
        // HIToolbox); core NUMBER_ROW_KEY_CODES = 0x31…0x39.
        let carbon = [0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1A, 0x1C, 0x19];
        for (index, code) in carbon.into_iter().enumerate() {
            assert_eq!(
                core_key_code(code, None),
                Some(0x31 + index as u16),
                "digit {}",
                index + 1
            );
        }
        // kVK_ANSI_Keypad1…9 = 53 54 55 56 57 58 59 5B 5C → VK_NUMPAD1…9.
        let keypad = [0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5B, 0x5C];
        for (index, code) in keypad.into_iter().enumerate() {
            assert_eq!(
                core_key_code(code, None),
                Some(0x61 + index as u16),
                "keypad {}",
                index + 1
            );
        }
        // The rest of the keypad: 0 52, . 41, * 43, + 45, / 4B, - 4E, = 51.
        for (carbon, core) in [
            (0x52, 0x60),
            (0x41, 0x6E),
            (0x43, 0x6A),
            (0x45, 0x6B),
            (0x4B, 0x6F),
            (0x4E, 0x6D),
            (0x51, 0x92),
        ] {
            assert_eq!(core_key_code(carbon, None), Some(core), "{carbon:#x}");
        }
        // kVK_ANSI_0, kVK_ANSI_A, kVK_Return, kVK_ANSI_Quote: no code the core reads.
        for other in [0x1D, 0x00, 0x24, 0x27, 0x29] {
            assert_eq!(core_key_code(other, None), None, "{other:#x}");
        }
    }

    /// ⇧3 on a US layout: `#` in both character fields, the `3` key's code
    /// still saying which key it was.
    #[test]
    fn a_shifted_digit_keeps_its_key_code() {
        let mut shifted_three = event("#", 0x20000);
        shifted_three.key_code = Some(0x14);
        assert_eq!(
            snapshot(&shifted_three),
            KeyEventSnapshot::chord(Some("#"), "#", KeyModifiers::SHIFT).with_key_code(0x33)
        );
    }

    #[test]
    fn romanization_layouts_keep_shifted_letters_as_input() {
        // System layout probe: Carbon 0x29 types S under Dvorak and O under
        // Colemak with Shift held. Neither letter is a candidate slot key.
        for letter in ["S", "O"] {
            let mut key = event(letter, SHIFT);
            key.key_code = Some(0x29);
            for showing_candidates in [false, true] {
                assert_eq!(
                    ComposingKeyIntent::intent(
                        &snapshot(&key),
                        ComposingState::Composing,
                        showing_candidates,
                        &ComposingKeyBindings::default(),
                        DesktopPlatform::MacOS,
                    ),
                    ComposingKeyIntent::Input(letter.to_owned()),
                    "{letter}, showing_candidates={showing_candidates}",
                );
            }
        }
    }

    #[test]
    fn romanization_layouts_pick_the_semicolon_at_its_layout_position() {
        // System layouts: the semicolon is at Carbon 0x29 under QWERTY,
        // 0x06 under Dvorak and 0x23 under Colemak. Shift types a colon.
        for carbon in [0x29, 0x06, 0x23] {
            for (character, flags, flip) in [(";", 0, false), (":", SHIFT, true)] {
                let mut key = event(character, flags);
                key.key_code = Some(carbon);
                assert_eq!(
                    ComposingKeyIntent::intent(
                        &snapshot(&key),
                        ComposingState::Composing,
                        true,
                        &ComposingKeyBindings::default(),
                        DesktopPlatform::MacOS,
                    ),
                    ComposingKeyIntent::SelectCandidateSlot { slot: 8, flip },
                    "{character} at {carbon:#x}",
                );
                assert_eq!(
                    evaluate_press(
                        RecorderTier::Composing,
                        &recorded_press(&key),
                        DesktopPlatform::MacOS,
                    ),
                    RecorderOutcome::Refused(ChordRejection::TypesRomanization),
                    "the recorder must reserve the same slot key at {carbon:#x}",
                );
            }
        }
    }

    #[test]
    fn special_keys_are_named_and_six_of_them_navigate() {
        // trace: NSEvent.SpecialKey — up F700, down F701, left F702, right
        // F703, pageUp F72C, pageDown F72D; carriageReturn 0xD, delete 0x7F,
        // deleteForward F728, home F729.
        let navigation = [
            (0xF700, NavigationKey::UpArrow),
            (0xF701, NavigationKey::DownArrow),
            (0xF702, NavigationKey::LeftArrow),
            (0xF703, NavigationKey::RightArrow),
            (0xF72C, NavigationKey::PageUp),
            (0xF72D, NavigationKey::PageDown),
        ];
        for (special_key, key) in navigation {
            let mut arrow = event(&char::from_u32(special_key).unwrap().to_string(), 0);
            arrow.special_key = Some(special_key);
            let snapshot = snapshot(&arrow);
            assert!(snapshot.is_named_special_key);
            assert_eq!(snapshot.navigation_key, Some(key), "{special_key:#x}");
        }
        for (characters, special_key) in [
            ("\r", 0xD),
            ("\u{7F}", 0x7F),
            ("\u{F728}", 0xF728),
            ("\u{F729}", 0xF729),
        ] {
            let mut named = event(characters, 0);
            named.special_key = Some(special_key);
            let snapshot = snapshot(&named);
            assert!(snapshot.is_named_special_key, "{special_key:#x}");
            assert_eq!(snapshot.navigation_key, None, "{special_key:#x}");
            assert_eq!(snapshot.characters.as_deref(), Some(characters));
        }
        // trace: home F729, end F72B — named, not navigation, a line edge.
        for (special_key, edge) in [(0xF729, LineEdgeKey::Home), (0xF72B, LineEdgeKey::End)] {
            let mut key = event(&char::from_u32(special_key).unwrap().to_string(), 0);
            key.special_key = Some(special_key);
            assert_eq!(snapshot(&key).line_edge_key, Some(edge), "{special_key:#x}");
        }
        let plain = snapshot(&event("a", 0));
        assert!(!plain.is_named_special_key);
        assert_eq!(plain.navigation_key, None);
        assert_eq!(plain.line_edge_key, None);
    }

    /// A field AppKit leaves nil stays absent: a dead key's first press
    /// carries no characters.
    #[test]
    fn absent_fields_stay_absent() {
        let empty = KeyEvent {
            key_code: None,
            characters: None,
            characters_ignoring_modifiers: None,
            modifier_flags: 0,
            special_key: None,
            mini_keyboard_text: None,
        };
        assert_eq!(snapshot(&empty), KeyEventSnapshot::default());
    }

    /// `charactersIgnoringModifiers` is carried as AppKit gave it — absent
    /// or empty — and the core falls back to `characters` where Swift's
    /// snapshot did (`?? characters`, `unmodified_characters`).
    #[test]
    fn the_unmodified_characters_keep_the_swift_fallback() {
        let mut without = event("a", 0);
        without.characters_ignoring_modifiers = None;
        assert_eq!(snapshot(&without).unmodified_characters(), Some("a"));
        let mut empty = event("a", 0);
        empty.characters_ignoring_modifiers = Some(String::new());
        assert_eq!(snapshot(&empty).unmodified_characters(), Some(""));
    }

    #[test]
    fn tps_punctuation_chord_uses_option_on_mac_and_excludes_equal_and_keypad() {
        let make = |chars: &str, unmod: &str, flags: u64, key_code: Option<u32>| KeyEvent {
            key_code,
            characters: Some(chars.to_owned()),
            characters_ignoring_modifiers: Some(unmod.to_owned()),
            modifier_flags: flags,
            special_key: None,
            mini_keyboard_text: None,
        };

        // Bare shifted keys (1..0, /, -) and mapped bare punctuation (, . ; [)
        // under Option rewrite to Control + mark_key.
        for (chars, unmod, key_code, expected) in [
            ("¡", "1", Some(0x12), "!"),
            ("™", "2", Some(0x13), "@"),
            ("£", "3", Some(0x14), "#"),
            ("¢", "4", Some(0x15), "$"),
            ("∞", "5", Some(0x17), "%"),
            ("§", "6", Some(0x16), "^"),
            ("¶", "7", Some(0x1A), "&"),
            ("•", "8", Some(0x1C), "*"),
            ("ª", "9", Some(0x19), "("),
            ("º", "0", Some(0x1D), ")"),
            ("–", "-", Some(0x1B), "_"),
            ("÷", "/", Some(0x2C), "?"),
            ("≤", ",", Some(0x2B), ","),
            ("≥", ".", Some(0x2F), "."),
            ("…", ";", Some(0x29), ";"),
            ("“", "[", Some(0x21), "["),
        ] {
            let ev = make(chars, unmod, OPTION, key_code);
            let snap = snapshot(&ev);
            let rewritten = tps_punctuation_snapshot(&ev, &snap).expect(unmod);
            assert_eq!(
                rewritten.characters_ignoring_modifiers.as_deref(),
                Some(expected),
                "{unmod}"
            );
            assert_eq!(rewritten.modifiers, KeyModifiers::CONTROL, "{unmod}");
        }

        // Option + Shift + punctuation keeps Shift and resolves the shifted mark.
        let opt_shift_comma = make("¯", "<", OPTION | SHIFT, Some(0x2B));
        let rewritten =
            tps_punctuation_snapshot(&opt_shift_comma, &snapshot(&opt_shift_comma)).unwrap();
        assert_eq!(
            rewritten.characters_ignoring_modifiers.as_deref(),
            Some("<")
        );
        assert_eq!(
            rewritten.modifiers,
            KeyModifiers::CONTROL.with(KeyModifiers::SHIFT)
        );

        // `=` is excluded from bare Option/Control chords (`⌥=`, `⌃=`), as are
        // host-reserved `~`, letters, and keypad keys.
        for (chars, unmod, flags, key_code) in [
            ("≠", "=", OPTION, Some(0x18)),
            ("=", "=", CONTROL, Some(0x18)),
            ("`", "~", OPTION | SHIFT, Some(0x32)),
            ("ß", "s", OPTION, Some(0x01)),
            ("¡", "1", OPTION, Some(0x53)),         // kVK_ANSI_Keypad1
            ("–", "-", OPTION, Some(0x4E)),         // kVK_ANSI_KeypadMinus
            ("÷", "/", OPTION, Some(0x4B)),         // kVK_ANSI_KeypadDivide
            ("≠", "=", OPTION, Some(0x51)),         // kVK_ANSI_KeypadEquals
            ("–", "-", OPTION | NUMERIC_PAD, None), // numericPad flag without key_code
        ] {
            let ev = make(chars, unmod, flags, key_code);
            assert!(
                tps_punctuation_snapshot(&ev, &snapshot(&ev)).is_none(),
                "{unmod} flags={flags:#x} key_code={key_code:?}"
            );
        }

        // Control on mapped punctuation keys (`,`, `[`) is rewritten to a host
        // chord (Alt) so the core passes it to the host.
        for (chars, unmod, flags) in [(",", ",", CONTROL), ("\u{1B}", "[", CONTROL)] {
            let ev = make(chars, unmod, flags, None);
            let rewritten = tps_punctuation_snapshot(&ev, &snapshot(&ev)).expect(unmod);
            assert!(!rewritten.modifiers.control, "{unmod}");
            assert!(rewritten.modifiers.alt, "{unmod}");
        }
    }
}
