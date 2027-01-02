//! The on-screen mini keyboard's rows (desktop TPS roadmap D6): the four
//! main-block rows of a US keyboard, each key cap carrying what it types
//! under the input mode and its Shift layer — the glyphs of the layout table
//! (`tps_layout.rs`) under TPS, so the panel cannot drift from what the keys
//! type, and the key's own characters under TL and POJ. The
//! windows that draw it — `ui/tps_keyboard.rs` (Windows),
//! `TpsKeyboardPanel.swift` (macOS, through `taigi-macos-ffi`),
//! `taigikeyboard-popup/src/keyboard.rs` (Linux) — only lay these out.

use super::chord::{NUMBER_ROW_KEY_CODES, SEMICOLON_KEY_CODE};
use super::tps_layout::{glyph_for_key_with_rules, TpsSwapBopomofoRules};
use super::{KeyEventSnapshot, KeyModifiers};
use crate::settings::InputMode;
use std::sync::LazyLock;

/// One key cap: the key's own label, what it types bare, and what it types
/// with Shift (`None` where the Shift layer types nothing on the panel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TpsKeyCap {
    /// The key as its cap is printed: the capital for a letter, the bare
    /// character for a digit or punctuation key. `None` under TL and POJ,
    /// where the glyph already is the key.
    pub label: Option<char>,
    pub glyph: &'static str,
    pub shift_glyph: Option<&'static str>,
    /// Whether a click on the cap's top half, where the Shift glyph is drawn,
    /// asks for the Shift layer. Off under TL and POJ: every cap has a Shift
    /// layer there, and half of all clicks would type a capital.
    pub is_top_half_shift: bool,
}

impl TpsKeyCap {
    /// What a click on the cap types: the Shift glyph when the click asks
    /// for the Shift layer (a held Shift, or the top half where
    /// `is_top_half_shift`) and the key has one, the bare glyph otherwise.
    pub fn pressed_glyph(&self, is_top_half: bool, is_shift_held: bool) -> &'static str {
        let is_shift_layer = is_shift_held || (is_top_half && self.is_top_half_shift);
        match self.shift_glyph {
            Some(shift_glyph) if is_shift_layer => shift_glyph,
            _ => self.glyph,
        }
    }
}

/// One row of caps and how far it starts from the left edge, in key widths
/// — the stagger of a physical keyboard, so the panel reads like the keys
/// under the user's hands.
#[derive(Clone, Debug, PartialEq)]
pub struct TpsKeyboardRow {
    pub indent: f32,
    pub caps: Vec<TpsKeyCap>,
}

/// Each row as `(base, shifted)` characters on a US layout, with its indent:
/// the ANSI stagger (Tab 1.5, Caps Lock 1.75, Shift 2.25 key widths) less the
/// backtick key the number row starts with, which types no glyph, and less
/// the `'` key ending the home row, which types none either. Every key here
/// types a TPS glyph bare (`every_bare_letter_digit_and_layout_punctuation_key_types_a_glyph`).
const ROWS: [(f32, &str, &str); 4] = [
    (0.0, "1234567890-=", "!@#$%^&*()_+"),
    (0.5, "qwertyuiop", "QWERTYUIOP"),
    (0.75, "asdfghjkl;", "ASDFGHJKL:"),
    (1.25, "zxcvbnm,./", "ZXCVBNM<>?"),
];

/// Like [`ROWS`], adding the `'` key to the home row for `ㆱ` under the
/// swapped-bopomofo-keys TPS layout (`tpsSwapBopomofoKeysEnabled`).
const SWAPPED_ROWS: [(f32, &str, &str); 4] = [
    (0.0, "1234567890-=", "!@#$%^&*()_+"),
    (0.5, "qwertyuiop", "QWERTYUIOP"),
    (0.75, "asdfghjkl;'", "ASDFGHJKL:\""),
    (1.25, "zxcvbnm,./", "ZXCVBNM<>?"),
];

/// The panel's four rows under `mode`, top to bottom.
pub fn tps_keyboard_rows(mode: InputMode) -> &'static [TpsKeyboardRow] {
    // Built once: a key typed, a click and every step of a drag read them.
    static TPS: LazyLock<Vec<TpsKeyboardRow>> =
        LazyLock::new(|| rows_of(InputMode::Tps, TpsSwapBopomofoRules::NONE));
    static ROMANIZATION: LazyLock<Vec<TpsKeyboardRow>> =
        LazyLock::new(|| rows_of(InputMode::Tl, TpsSwapBopomofoRules::NONE));
    match mode {
        InputMode::Tps => &TPS,
        InputMode::Tl | InputMode::Poj => &ROMANIZATION,
    }
}

/// Like [`tps_keyboard_rows`], applying `rules` for standalone bopomofo keys
/// under TPS (including the `'` cap for `ㆱ` when `rules.swap_om` is `true`).
pub fn tps_keyboard_rows_with_rules(
    mode: InputMode,
    rules: TpsSwapBopomofoRules,
) -> Vec<TpsKeyboardRow> {
    if mode != InputMode::Tps || !rules.is_active() {
        return tps_keyboard_rows(mode).to_vec();
    }
    rows_of(InputMode::Tps, rules)
}

fn rows_of(mode: InputMode, rules: TpsSwapBopomofoRules) -> Vec<TpsKeyboardRow> {
    let source = if mode == InputMode::Tps && rules.is_active() && rules.swap_om {
        &SWAPPED_ROWS
    } else {
        &ROWS
    };
    source
        .iter()
        .map(|(indent, base, shifted)| TpsKeyboardRow {
            indent: *indent,
            caps: single_characters(base)
                .zip(single_characters(shifted))
                .filter_map(|(base, shifted)| match mode {
                    InputMode::Tps => tps_cap(base, shifted, rules),
                    InputMode::Tl | InputMode::Poj => Some(TpsKeyCap {
                        label: None,
                        glyph: base,
                        shift_glyph: Some(shifted),
                        is_top_half_shift: false,
                    }),
                })
                .collect(),
        })
        .collect()
}

/// The cap of the key typing `base` bare and `shifted` with Shift, as TPS
/// reads it.
fn tps_cap(base: &str, shifted: &str, rules: TpsSwapBopomofoRules) -> Option<TpsKeyCap> {
    let key = base.chars().next()?;
    Some(TpsKeyCap {
        label: Some(key.to_ascii_uppercase()),
        glyph: glyph_for_key_with_rules(key, rules)?,
        shift_glyph: shifted
            .chars()
            .next()
            .and_then(|c| glyph_for_key_with_rules(c, rules)),
        is_top_half_shift: true,
    })
}

/// Each character of `row` as its own string.
fn single_characters(row: &'static str) -> impl Iterator<Item = &'static str> {
    row.char_indices()
        .map(|(start, character)| &row[start..start + character.len_utf8()])
}

/// Where a cap sits on the panel, both counted from 0: its row (top to
/// bottom) and its place in the row (left to right), as
/// [`tps_keyboard_rows`] lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TpsKeyCapIndex {
    pub row: usize,
    pub cap: usize,
}

/// The cap that types `glyph` under `mode`, bare or with Shift — what the
/// panels flash when a key typed it. `None` for anything no cap types, the
/// separator Space included. Glyphs are unique across the layout
/// (`tps_layout::no_key_and_no_glyph_is_assigned_twice`), as are the keys'
/// own characters, so one cap answers.
pub fn tps_keyboard_cap_of(glyph: &str, mode: InputMode) -> Option<TpsKeyCapIndex> {
    tps_keyboard_cap_of_with_rules(glyph, mode, TpsSwapBopomofoRules::NONE)
}

/// Like [`tps_keyboard_cap_of`], applying `rules` for standalone bopomofo keys
/// under TPS.
pub fn tps_keyboard_cap_of_with_rules(
    glyph: &str,
    mode: InputMode,
    rules: TpsSwapBopomofoRules,
) -> Option<TpsKeyCapIndex> {
    tps_keyboard_rows_with_rules(mode, rules)
        .iter()
        .enumerate()
        .find_map(|(row_index, row)| {
            row.caps
                .iter()
                .position(|cap| cap.glyph == glyph || cap.shift_glyph == Some(glyph))
                .map(|cap_index| TpsKeyCapIndex {
                    row: row_index,
                    cap: cap_index,
                })
        })
}

/// The key a click on a TL / POJ cap presses: `text` as that key types it,
/// held with Shift when `text` is the cap's Shift layer. The host got no
/// such key, so the input method writes whatever would pass through
/// (`is_remapped`). `None` for text no cap types. TPS clicks name a glyph
/// instead (`ComposingKeyIntent::tps_keyboard_press`).
pub fn mini_keyboard_key(text: &str) -> Option<KeyEventSnapshot> {
    let cap = tps_keyboard_rows(InputMode::Tl)
        .iter()
        .flat_map(|row| &row.caps)
        .find(|cap| cap.glyph == text || cap.shift_glyph == Some(text))?;
    let modifiers = if cap.glyph == text {
        KeyModifiers::NONE
    } else {
        KeyModifiers::SHIFT
    };
    Some(KeyEventSnapshot {
        key_code: slot_key_code(cap.glyph),
        is_remapped: true,
        ..KeyEventSnapshot::text(text, modifiers)
    })
}

/// The code of the keys the classifier reads by code rather than by text —
/// the candidate slot keys, whose Shift layer types something else.
fn slot_key_code(base: &str) -> Option<u16> {
    match base.as_bytes() {
        [digit @ b'1'..=b'9'] => Some(NUMBER_ROW_KEY_CODES[usize::from(digit - b'1')]),
        b";" => Some(SEMICOLON_KEY_CODE),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::tps_layout::{assigned_keys, glyph_for_key};

    fn cap(label: char) -> TpsKeyCap {
        tps_keyboard_rows(InputMode::Tps)
            .iter()
            .flat_map(|row| &row.caps)
            .copied()
            .find(|cap| cap.label == Some(label))
            .expect("a cap with that label")
    }

    #[test]
    fn every_key_of_the_four_rows_is_a_cap() {
        // trace: ROWS — 12 + 10 + 10 + 10 keys, each typing a glyph bare
        // (roadmap D2), so none is filtered out.
        let lengths: Vec<usize> = tps_keyboard_rows(InputMode::Tps)
            .iter()
            .map(|row| row.caps.len())
            .collect();
        assert_eq!(lengths, [12, 10, 10, 10]);
    }

    #[test]
    fn every_key_the_layout_assigns_is_on_the_panel_once() {
        // The panel is the layout drawn: the typed characters behind its caps
        // — a base key, and its shifted twin where that types a glyph — are
        // exactly the table's keys, each once. A key added to the table with
        // no cap, or a cap reading a key twice, fails here.
        let mut shown: Vec<char> = ROWS
            .iter()
            .flat_map(|(_, base, shifted)| base.chars().zip(shifted.chars()))
            .flat_map(|(base, shifted)| {
                [base, shifted]
                    .into_iter()
                    .filter(|key| glyph_for_key(*key).is_some())
            })
            .collect();
        let mut assigned: Vec<char> = assigned_keys().collect();
        shown.sort_unstable();
        assigned.sort_unstable();
        assert_eq!(shown, assigned);
    }

    #[test]
    fn the_shift_layers_with_no_glyph_are_the_ones_the_layout_leaves_out() {
        // trace: KEYS, row by row — no `@ $ % & +` (digits 2 4 5 7 and `=`),
        // no capital for Q W T I / A S F G H K / Z X C V B N M, no `:` (on
        // `;`), no `<` (on `,`); `!` `#` `^` `*` `(` `)` `_` `>` `?` and the
        // other capitals type glyphs.
        let bare: String = tps_keyboard_rows(InputMode::Tps)
            .iter()
            .flat_map(|row| row.caps.iter())
            .filter(|cap| cap.shift_glyph.is_none())
            .filter_map(|cap| cap.label)
            .collect();
        assert_eq!(bare, "2457=QWTIASFGHK;ZXCVBNM,");
    }

    #[test]
    fn a_cap_carries_its_label_and_both_layers() {
        // trace: KEYS — `e` ㄍ / `E` ㆣ; `1` ㄅ / `!` ㆠ; `6` ˊ / `^` ˆ;
        // `q` ㄆ with no Shift glyph; `-` ㆲ / `_` ㆱ; `=` types the hyphen,
        // `+` nothing.
        assert_eq!(
            cap('E'),
            TpsKeyCap {
                label: Some('E'),
                glyph: "ㄍ",
                shift_glyph: Some("ㆣ"),
                is_top_half_shift: true,
            }
        );
        assert_eq!(cap('1').shift_glyph, Some("ㆠ"));
        assert_eq!(cap('6').glyph, "\u{02ca}");
        assert_eq!(cap('6').shift_glyph, Some("\u{02c6}"));
        assert_eq!(cap('Q').shift_glyph, None);
        assert_eq!(cap('-').glyph, "ㆲ");
        assert_eq!(cap('-').shift_glyph, Some("ㆱ"));
        assert_eq!(cap('=').glyph, "-");
        assert_eq!(cap('=').shift_glyph, None);
        assert_eq!(cap('/').glyph, "ㆭ");
        assert_eq!(cap('/').shift_glyph, Some("ㄥ"));
    }

    #[test]
    fn a_press_on_the_shift_layer_types_the_shift_glyph_where_the_key_has_one() {
        // trace: KEYS — `e` ㄍ / `E` ㆣ; `q` ㄆ has no Shift glyph.
        assert_eq!(cap('E').pressed_glyph(false, false), "ㄍ");
        assert_eq!(cap('E').pressed_glyph(true, false), "ㆣ");
        assert_eq!(cap('Q').pressed_glyph(true, false), "ㄆ");
        assert_eq!(cap('/').pressed_glyph(false, false), "ㆭ");
        assert_eq!(cap('/').pressed_glyph(true, false), "ㄥ");
    }

    #[test]
    fn a_glyph_names_its_cap_on_either_layer() {
        // trace: ROWS — `1` is row 0 cap 0 (ㄅ bare, ㆠ on `!`); `e` is row 1
        // cap 2 (q w e; ㄍ bare, ㆣ on `E`); `=` is row 0 cap 11 (1 2 3 4 5 6
        // 7 8 9 0 - =), typing the hyphen; `-` (cap 10) types ㆲ, ㆱ on `_`.
        let index = |row, cap| Some(TpsKeyCapIndex { row, cap });
        assert_eq!(tps_keyboard_cap_of("ㄅ", InputMode::Tps), index(0, 0));
        assert_eq!(tps_keyboard_cap_of("ㆠ", InputMode::Tps), index(0, 0));
        assert_eq!(tps_keyboard_cap_of("ㄍ", InputMode::Tps), index(1, 2));
        assert_eq!(tps_keyboard_cap_of("ㆣ", InputMode::Tps), index(1, 2));
        assert_eq!(tps_keyboard_cap_of("-", InputMode::Tps), index(0, 11));
        assert_eq!(tps_keyboard_cap_of("ㆲ", InputMode::Tps), index(0, 10));
        assert_eq!(tps_keyboard_cap_of("ㆱ", InputMode::Tps), index(0, 10));
        assert_eq!(tps_keyboard_cap_of("ㆭ", InputMode::Tps), index(3, 9));
        assert_eq!(tps_keyboard_cap_of("ㄥ", InputMode::Tps), index(3, 9));
    }

    #[test]
    fn the_separator_and_text_no_cap_types_name_no_cap() {
        for text in [" ", "e", "ㄅㄚ", ""] {
            assert_eq!(tps_keyboard_cap_of(text, InputMode::Tps), None, "{text:?}");
        }
    }

    #[test]
    fn rows_are_staggered_like_a_keyboard() {
        let indents: Vec<f32> = tps_keyboard_rows(InputMode::Tps)
            .iter()
            .map(|row| row.indent)
            .collect();
        assert_eq!(indents, [0.0, 0.5, 0.75, 1.25]);
    }

    #[test]
    fn a_romanization_panel_shows_the_keys_themselves() {
        // trace: ROWS — the same 12 + 10 + 10 + 10 keys and stagger as TPS;
        // `q` / `Q` leads row 1, `1` / `!` row 0. TL and POJ type the same keys.
        let rows = tps_keyboard_rows(InputMode::Tl);
        assert_eq!(rows, tps_keyboard_rows(InputMode::Poj));
        let shape = |rows: &[TpsKeyboardRow]| -> Vec<(f32, usize)> {
            rows.iter()
                .map(|row| (row.indent, row.caps.len()))
                .collect()
        };
        assert_eq!(shape(rows), shape(tps_keyboard_rows(InputMode::Tps)));
        assert_eq!(
            rows[1].caps[0],
            TpsKeyCap {
                label: None,
                glyph: "q",
                shift_glyph: Some("Q"),
                is_top_half_shift: false,
            }
        );
        assert_eq!(rows[0].caps[0].shift_glyph, Some("!"));
    }

    #[test]
    fn a_romanization_cap_types_its_shift_layer_only_with_shift_held() {
        let q = tps_keyboard_rows(InputMode::Tl)[1].caps[0];
        assert_eq!(q.pressed_glyph(true, false), "q");
        assert_eq!(q.pressed_glyph(false, true), "Q");
        assert_eq!(cap('E').pressed_glyph(false, true), "ㆣ");
    }

    #[test]
    fn a_romanization_character_names_its_cap() {
        // trace: ROWS — `a` leads row 2, `A` is its Shift layer; `2` is row 0
        // cap 1. TPS glyphs name no cap here.
        let of = |text| tps_keyboard_cap_of(text, InputMode::Poj);
        assert_eq!(of("a"), Some(TpsKeyCapIndex { row: 2, cap: 0 }));
        assert_eq!(of("A"), Some(TpsKeyCapIndex { row: 2, cap: 0 }));
        assert_eq!(of("2"), Some(TpsKeyCapIndex { row: 0, cap: 1 }));
        assert_eq!(of("ㄅ"), None);
        assert_eq!(of(" "), None);
    }

    #[test]
    fn a_romanization_click_is_the_key_pressed() {
        // trace: ROWS — `#` is Shift+3, whose code is 0x33; `;` is 0xBA; a
        // letter carries no code. The host got none of them.
        let bare = mini_keyboard_key("a").expect("a cap");
        assert_eq!(bare.characters.as_deref(), Some("a"));
        assert_eq!((bare.modifiers, bare.key_code), (KeyModifiers::NONE, None));
        assert!(bare.is_remapped);
        let shifted = mini_keyboard_key("#").expect("a cap");
        assert_eq!(
            (shifted.modifiers, shifted.key_code),
            (KeyModifiers::SHIFT, Some(0x33))
        );
        assert_eq!(mini_keyboard_key(";").expect("a cap").key_code, Some(0xBA));
        for text in ["ㄅ", " ", "", "ab"] {
            assert_eq!(mini_keyboard_key(text), None, "{text:?}");
        }
    }

    #[test]
    fn swapped_tps_panel_updates_caps_for_all_and_partial_rules() {
        let cap_in = |rows: &[TpsKeyboardRow], label: char| {
            rows.iter()
                .flat_map(|row| &row.caps)
                .copied()
                .find(|cap| cap.label == Some(label))
                .expect("swapped cap")
        };

        let rows = tps_keyboard_rows_with_rules(InputMode::Tps, TpsSwapBopomofoRules::ALL);
        let lengths: Vec<usize> = rows.iter().map(|row| row.caps.len()).collect();
        assert_eq!(lengths, [12, 10, 11, 10]);

        let swapped_cap = |label: char| cap_in(&rows, label);
        assert_eq!(swapped_cap('T').glyph, "ㆢ");
        assert_eq!(swapped_cap('G').glyph, "ㆣ");
        assert_eq!(swapped_cap('B').glyph, "ㆡ");
        assert_eq!(swapped_cap('Z').glyph, "ㆠ");
        assert_eq!(swapped_cap('P').glyph, "ㆰ");
        assert_eq!(swapped_cap('P').shift_glyph, None);
        assert_eq!(swapped_cap('\'').glyph, "ㆱ");
        assert_eq!(swapped_cap('\'').shift_glyph, None);
        assert_eq!(swapped_cap('1').shift_glyph, Some("ㆴ"));
        assert_eq!(swapped_cap('2').shift_glyph, Some("ㆵ"));
        assert_eq!(swapped_cap('E').shift_glyph, Some("ㆻ"));
        assert_eq!(swapped_cap('C').shift_glyph, Some("ㆷ"));
        assert_eq!(swapped_cap('A').shift_glyph, Some("ㆬ"));
        assert_eq!(swapped_cap('S').shift_glyph, Some("ㄣ"));
        assert_eq!(swapped_cap('D').glyph, "ㄎ");
        assert_eq!(swapped_cap('D').shift_glyph, None);
        assert_eq!(swapped_cap('/').glyph, "ㄫ");
        assert_eq!(swapped_cap('/').shift_glyph, Some("ㆭ"));
        assert_eq!(swapped_cap('R').shift_glyph, None);
        assert_eq!(swapped_cap('Y').shift_glyph, None);
        assert_eq!(swapped_cap('0').shift_glyph, None);
        assert_eq!(swapped_cap('-').glyph, "ㆲ");
        assert_eq!(swapped_cap('-').shift_glyph, None);

        // `tps_keyboard_cap_of_with_rules` points to the swapped cap positions.
        assert_eq!(
            tps_keyboard_cap_of_with_rules("ㆢ", InputMode::Tps, TpsSwapBopomofoRules::ALL),
            Some(TpsKeyCapIndex { row: 1, cap: 4 })
        );
        assert_eq!(
            tps_keyboard_cap_of_with_rules("ㆠ", InputMode::Tps, TpsSwapBopomofoRules::ALL),
            Some(TpsKeyCapIndex { row: 3, cap: 0 })
        );
        assert_eq!(
            tps_keyboard_cap_of_with_rules("ㆱ", InputMode::Tps, TpsSwapBopomofoRules::ALL),
            Some(TpsKeyCapIndex { row: 2, cap: 10 })
        );
        assert_eq!(
            tps_keyboard_cap_of_with_rules("ㄫ", InputMode::Tps, TpsSwapBopomofoRules::ALL),
            Some(TpsKeyCapIndex { row: 3, cap: 9 })
        );

        // Without `swap_om`, row 2 keeps 10 caps (no `'` cap).
        let no_om = TpsSwapBopomofoRules {
            swap_om: false,
            ..TpsSwapBopomofoRules::ALL
        };
        let no_om_rows = tps_keyboard_rows_with_rules(InputMode::Tps, no_om);
        assert_eq!(no_om_rows[2].caps.len(), 10);
    }
}
