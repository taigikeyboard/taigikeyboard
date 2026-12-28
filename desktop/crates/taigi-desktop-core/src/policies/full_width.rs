//! Maps typed half-width punctuation to its full-width form for hanji-first
//! output, applied only while the
//! Hanji/Romanization Swap has Hanji coming first (the MOE rule: full-width in Hanji mode, TL mode
//! half-width); the caller reads the mode, and the auto-space swap is read first
//! and wins. The mode is the only switch: no chord types the other width
//! (USER 2026-10-07). TPS is full width only; there Ctrl on a key of this map
//! types its mark (`ComposingKeyIntent::tps_punctuation_chord`), except the
//! keys in [`HOST_CHORD_KEYS`], and the swap attaches the full-width glyph.
//! The web page and native macOS also take the chord on the bare keys in
//! [`BARE_SHIFTED_CHORD_KEYS`], typing the mark of their Shift layer, and on
//! a Mac they take Option (⌥) instead of Control (`taigi-web` /
//! `taigi-macos-ffi` `tps_punctuation_snapshot`, with native macOS excluding
//! `=` from the bare-shifted chord while keeping plain `+` → `＋`); native
//! Windows and Linux do not yet (#1243).

/// The MOE manual's symbol shortcut table, minus what this input method must keep
/// half-width: digits (tone markers), the hyphen (syllable separator),
/// letters, and the straight double quote (one glyph serves both sides). Plus
/// `~` (⇧ on the backtick key): the rest of the shifted number row is here, so
/// its first key is too (user report 2026-09-28), and backslash as an additional
/// key for the ideographic comma; apostrophe keeps the MOE shortcut.
///
/// Two keys depart from that table (#852): `^` types the ellipsis 刪節號 and
/// `_` the dash 破折號, where the table has `＾` and `＿`. The MOE punctuation
/// handbook (重訂標點符號手冊) sets both two cells wide, so each writes its
/// mark twice: `……` (U+2026, which the handbook's PDF and Taiwanese prose
/// use) and `——` (U+2014, the dash character; the PDF's U+2500 is box
/// drawing, which screen readers and search do not read as a dash).
const MAP: [(char, &str); 26] = [
    (',', "，"),
    ('.', "。"),
    ('?', "？"),
    ('!', "！"),
    (';', "；"),
    (':', "："),
    ('(', "（"),
    (')', "）"),
    ('[', "「"),
    (']', "」"),
    ('{', "『"),
    ('}', "』"),
    ('<', "《"),
    ('>', "》"),
    ('\'', "、"),
    ('\\', "、"),
    ('~', "～"),
    ('@', "＠"),
    ('#', "＃"),
    ('$', "＄"),
    ('%', "％"),
    ('^', "\u{2026}\u{2026}"),
    ('&', "＆"),
    ('*', "＊"),
    ('_', "\u{2014}\u{2014}"),
    ('+', "＋"),
];

/// Mapped keys whose Ctrl chord stays the host's even under TPS:
/// Ctrl+Shift+` (`~`) is VS Code's New Terminal on every desktop.
const HOST_CHORD_KEYS: [char; 1] = ['~'];

/// Bare keys whose TPS punctuation chord types the mark of the key's Shift
/// layer instead (USER 2026-12-21): the number row, `/`, `-` and `=`, so
/// Ctrl+1 types `！` as Ctrl+Shift+1 does. Their bare marks stay half width
/// (digits are tones, the hyphen separates syllables); `;` keeps `；`. Read
/// by the web page only (see the module doc).
const BARE_SHIFTED_CHORD_KEYS: [char; 13] = [
    '1', '2', '3', '4', '5', '6', '7', '8', '9', '0', '/', '-', '=',
];

/// Whether `text` is a bare key whose TPS punctuation chord types its Shift
/// layer's mark ([`BARE_SHIFTED_CHORD_KEYS`]).
pub fn is_bare_shifted_chord_key(text: &str) -> bool {
    let mut chars = text.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some(c), None) if BARE_SHIFTED_CHORD_KEYS.contains(&c)
    )
}

/// Whether Ctrl on the key that typed `text` is the TPS punctuation chord: a
/// mapped key outside [`HOST_CHORD_KEYS`].
pub fn is_punctuation_chord_key(text: &str) -> bool {
    full_width_mapped(text).is_some() && !text.chars().any(|c| HOST_CHORD_KEYS.contains(&c))
}

/// The full-width form of one typed character, or `None` when the key is
/// not punctuation this policy maps. Multi-character strings are never
/// mapped: a key event carries one typed character.
pub fn full_width_mapped(text: &str) -> Option<String> {
    let mut chars = text.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return None;
    };
    MAP.iter()
        .find(|(half, _)| *half == c)
        .map(|(_, full)| (*full).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mapped_pair_maps_to_its_full_width_mark() {
        // trace: the 26 rows of `MAP`, the MOE table plus `~` and backslash.
        for (half, full) in MAP {
            assert_eq!(full_width_mapped(&half.to_string()).as_deref(), Some(full));
        }
        assert_eq!(full_width_mapped(","), Some("，".into()));
        assert_eq!(full_width_mapped("'"), Some("、".into()));
        assert_eq!(full_width_mapped("\\"), Some("、".into()));
        assert_eq!(full_width_mapped("~"), Some("～".into()));
        assert_eq!(MAP.len(), 26);
    }

    #[test]
    fn caret_and_underscore_type_the_two_cell_ellipsis_and_dash() {
        // trace: #852 — U+2026 ×2 and U+2014 ×2, not the MOE table's `＾` `＿`.
        assert_eq!(full_width_mapped("^").as_deref(), Some("……"));
        assert_eq!(full_width_mapped("_").as_deref(), Some("——"));
        assert_eq!(full_width_mapped("^").unwrap().chars().count(), 2);
        // Still mapped keys, so their Ctrl chord types the mark under TPS.
        assert!(is_punctuation_chord_key("^"));
        assert!(is_punctuation_chord_key("_"));
    }

    #[test]
    fn bare_shifted_chord_keys_are_the_number_row_slash_minus_and_equal() {
        // trace: the 13 rows of `BARE_SHIFTED_CHORD_KEYS`; `;` has its own mark.
        for key in ["1", "5", "0", "/", "-", "="] {
            assert!(is_bare_shifted_chord_key(key), "{key}");
        }
        for key in [";", ",", "!", "a", "", "12", "`"] {
            assert!(!is_bare_shifted_chord_key(key), "{key}");
        }
    }

    #[test]
    fn ctrl_shift_backtick_stays_the_hosts_while_tilde_still_maps() {
        // trace: `~` is in `MAP` and in `HOST_CHORD_KEYS` → mapped, no chord.
        assert_eq!(full_width_mapped("~").as_deref(), Some("～"));
        assert!(!is_punctuation_chord_key("~"));
        assert!(is_punctuation_chord_key(","));
        assert!(is_punctuation_chord_key("<"));
        assert!(!is_punctuation_chord_key("5"));
    }

    #[test]
    fn tones_syllable_characters_hyphen_quote_space_and_multichar_never_map() {
        for text in ["5", "0", "a", "n", "-", "\"", " ", "?!", "", "台"] {
            assert_eq!(full_width_mapped(text), None, "{text:?}");
        }
    }
}
