//! Punctuation classification for the auto-space "smart punctuation" swap —
//! the one copy every platform asks (`IsAttachingPunctuation`), plus the
//! joiner check iOS and Android ask (`IsJoinerPunctuation`). Behavioural
//! invariant §23 `INVARIANT_AUTO_SPACE_PUNCTUATION_SWAP`.
//!
//! When auto-space is active, every committed word is followed by a trailing
//! space. Typing *attaching* punctuation next must move that space to AFTER
//! the punctuation (`guá ` + `?` → `guá? `), not leave it before (`guá ?`).
//! Only a half-width (Latin) mark keeps the space after it: a full-width
//! mark carries its own spacing, so it takes the space's place and leaves
//! none (`taigi ` + `，` → `taigi，`; `IsSpacedPunctuation`). The ellipsis
//! and the dash are not ASCII either, so they too leave none: `啥mih ` +
//! `……` → `啥mih……`.
//! A *joiner* binds the next syllable to the word, so it takes the space's
//! place and leaves none (`hōo ` + `·` → `hōo·`).

/// Sentence-end + clause separators + CLOSING brackets/quotes + the
/// ellipsis and the dash. OPENING brackets/quotes (`(（[「『`) are
/// deliberately excluded — they need a LEADING space, not attachment. ASCII
/// straight quotes (`"` `'`) are excluded because the same glyph serves as
/// both opening and closing; attaching them would corrupt `guá "…"` into
/// `guá" …`. The ellipsis and the dash sit against the word before them
/// (#879; `伊——罕得`) in one cell (`…` `—`) or two (`……` `——`); `...` is the
/// half-width ellipsis, spaced like the full stop (`guá... `).
const ATTACHING: [&str; 25] = [
    "。", "！", "？", ".", "!", "?", "，", ",", "、", "；", ";", "：", ":", ")", "）", "]", "】",
    "」", "』", "…", "……", "⋯", "...", "—", "——",
];

/// True when `text` is, whole, one entry of [`ATTACHING`].
pub(crate) fn is_attaching_punctuation(text: &str) -> bool {
    ATTACHING.contains(&text)
}

/// True when `text` is attaching punctuation the auto space follows: a
/// half-width (Latin) mark, as in `guá? `. A full-width mark of
/// [`ATTACHING`] is set in a two-cell box that already holds its spacing, so
/// it takes the space's place and the space goes (`taigi，`).
pub(crate) fn is_spaced_punctuation(text: &str) -> bool {
    is_attaching_punctuation(text) && text.is_ascii()
}

/// True when `text` is the khinsiann dot, the one joiner: it stands between
/// two syllables of a phrase, so it never takes a space on either side.
pub(crate) fn is_joiner_punctuation(text: &str) -> bool {
    text == crate::separators::KHINSIANN_DOT
}

#[cfg(test)]
mod tests {
    use super::*;

    // INVARIANT_AUTO_SPACE_PUNCTUATION_SWAP (behavioral-invariants.md §23)
    #[test]
    fn attaching_set_is_the_cross_platform_roster() {
        // trace: the 25 entries of `ATTACHING` — the 19 glyphs iOS /
        // Android / macOS `AutoSpacePunctuation` and desktop-core
        // `policies::auto_space` each held before it moved here, plus the
        // ellipsis and the dash in one and two cells (#879) and `...`; openers and
        // straight quotes are outside it.
        for glyph in [
            "。", "！", "？", ".", "!", "?", "，", ",", "、", "；", ";", "：", ":", ")", "）", "]",
            "】", "」", "』", "…", "……", "⋯", "...", "—", "——",
        ] {
            assert!(is_attaching_punctuation(glyph), "{glyph}");
        }
        for glyph in ["(", "（", "[", "「", "『", "\"", "'"] {
            assert!(!is_attaching_punctuation(glyph), "{glyph}");
        }
    }

    #[test]
    fn only_a_whole_entry_attaches() {
        // trace: text is matched whole, so a set member with anything beside
        // it never matches — `?` + U+0301 is one Swift grapheme but not the
        // Character `?`, so every old platform copy answered false too. The
        // two-cell marks are entries; three cells, or `…` beside `⋯`, are not.
        for text in [
            "",
            "a",
            "台",
            " ",
            "?!",
            "? ",
            "guá?",
            "?\u{0301}",
            "………",
            "…⋯",
            "—— ",
            "..",
            "....",
            "-",
            "--",
        ] {
            assert!(!is_attaching_punctuation(text), "{text:?}");
        }
    }

    #[test]
    fn only_the_half_width_attaching_marks_keep_the_space() {
        // trace: the nine ASCII entries of `ATTACHING`; its sixteen
        // full-width ones are not spaced, nor is anything outside it.
        for glyph in [".", "!", "?", ",", ";", ":", ")", "]", "..."] {
            assert!(is_spaced_punctuation(glyph), "{glyph}");
        }
        for glyph in [
            "。", "！", "？", "，", "、", "；", "：", "）", "】", "」", "』", "…", "……", "⋯", "—",
            "——", "(", "a", "?!", "",
        ] {
            assert!(!is_spaced_punctuation(glyph), "{glyph:?}");
        }
    }

    #[test]
    fn the_khinsiann_dot_is_the_only_joiner() {
        // trace: `separators::KHINSIANN_DOT` = U+00B7. U+02D9 `˙` is the TPS tone 8
        // mark and `-` composes, neither is a joiner; the dot is not in
        // `ATTACHING`, so a character is never both.
        assert!(is_joiner_punctuation("\u{00b7}"));
        assert!(!is_attaching_punctuation("\u{00b7}"));
        for text in ["", "-", "\u{02d9}", "?", "\u{00b7}\u{00b7}", " \u{00b7}"] {
            assert!(!is_joiner_punctuation(text), "{text:?}");
        }
    }
}
