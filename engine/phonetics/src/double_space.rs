//! The double-space period, the one copy iOS and Android ask
//! (`DoubleSpacePeriod`): a second space press soon after a plain one, behind
//! a letter, number or mark, replaces the spaces before the caret with a
//! period.

use unicode_properties::{GeneralCategoryGroup, UnicodeGeneralCategory};

/// A second space this soon after a plain space is a double space.
const DOUBLE_SPACE_WINDOW_MS: i64 = 300;

/// What a double space writes in place of the spaces before the caret, or
/// `None` when it writes a plain space: the press must come under
/// [`DOUBLE_SPACE_WINDOW_MS`] after the plain one, and `text_before_caret`
/// must end in one or more ASCII spaces after a letter, number or combining
/// mark (a code point, so a supplementary-plane Hanji and POJ's U+0358 both
/// count; punctuation, emoji and a newline do not). However many spaces: its
/// own first press, and every space that already stood after the word (the
/// keyboard's auto space after a candidate pick, or
/// spaces typed earlier). Full width writes `。` with no space; half width
/// writes `. `.
///
/// CROSS-PLATFORM INVARIANT: the caller deletes every trailing space before
/// the caret before writing the answer, so the text it passes must hold them
/// all and the code point before them (iOS `ActionHandler.doubleSpaceTail`,
/// Android `doubleSpaceTail`).
pub(crate) fn double_space_period(
    text_before_caret: &str,
    millis_since_plain_space: i64,
    full_width: bool,
) -> Option<&'static str> {
    if !(0..DOUBLE_SPACE_WINDOW_MS).contains(&millis_since_plain_space) {
        return None;
    }
    let word = text_before_caret.trim_end_matches(' ');
    if word.len() == text_before_caret.len() {
        return None;
    }
    let previous = word.chars().next_back()?;
    match previous.general_category_group() {
        GeneralCategoryGroup::Letter
        | GeneralCategoryGroup::Number
        | GeneralCategoryGroup::Mark => Some(if full_width { "。" } else { ". " }),
        _ => None,
    }
}
