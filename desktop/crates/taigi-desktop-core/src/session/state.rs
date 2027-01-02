//! What one input context remembers between keys, and what a key answers.

use std::sync::Arc;

use super::{Emit, ListLayout, ListSelection};
use crate::composing::CandidateSource;
use crate::keys::{LanguageMode, ShortcutAction};

/// The symbol picker while it is up: the symbols in pick order (recents
/// first) and the highlight over them (Linux roadmap L4: a lookup table, not
/// a window of its own).
#[derive(Debug)]
pub struct SymbolPicker {
    pub symbols: Vec<String>,
    pub selection: ListSelection,
}

/// Combining diacritical mark and variation selector ranges used by
/// Taiwanese POJ/TL clusters (e.g. `o͘` U+0358, `m̄` U+0304, `a̍` U+030D, `a̋`
/// U+030B) and CJK IVS/VS sequences without pulling `unicode-normalization`
/// into `taigi-desktop-core`. (Not exhaustive across every Unicode Mn/Mc mark.)
fn is_combining_mark(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FE20}'..='\u{FE2F}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

/// Surrounding 1-character cursor snapshot reported by a shell (IBus / Fcitx5 /
/// Web / ChromeOS). Distinguishes BOF/EOF (`Available` with `""` on that side)
/// from an invalid cursor, selection, or outdated report (`Unavailable`).
///
/// `before` retains trailing combining marks attached to its base scalar so
/// `engine/phonetics` `trailing_script(&char_before)` classifies decomposed
/// POJ/TL syllables (e.g. `bô͘`, `m̄`, `a̍`) as Latin, while strict `before == " "`
/// still guards destructive space swallows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SurroundingCursor {
    /// Surrounding text is unavailable, outdated, or out of bounds.
    #[default]
    Unavailable,
    /// Host confirmed a non-collapsed selection; never fall back to BareHanji
    /// prepend and never swallow preceding space.
    Selection,
    /// A collapsed caret with the trailing base+combining cluster before it and
    /// the single scalar after it (BOF/EOF is `""`).
    Available { before: String, after: String },
}

impl SurroundingCursor {
    /// Constructs an `Available` snapshot directly from pre-extracted host
    /// strings (e.g. Web / Extension / ChromeOS).
    pub fn from_cursor(before: impl Into<String>, after: impl Into<String>) -> Self {
        Self::Available {
            before: before.into(),
            after: after.into(),
        }
    }

    /// From a client's surrounding text; `cursor` and `anchor` count
    /// characters, as IBus and Fcitx5 both do.
    pub fn from_surrounding(text: &str, cursor: usize, anchor: usize) -> Self {
        if cursor != anchor {
            return Self::Selection;
        }
        let chars: Vec<char> = text.chars().collect();
        if cursor > chars.len() {
            return Self::Unavailable;
        }
        let mut start = cursor;
        while start > 0 {
            start -= 1;
            if !is_combining_mark(chars[start]) {
                break;
            }
        }
        let before: String = chars[start..cursor].iter().collect();
        let after = chars.get(cursor).map(|c| c.to_string()).unwrap_or_default();
        Self::Available { before, after }
    }

    /// Whether a collapsed caret sits directly after one exact ASCII space.
    pub(crate) fn precedes_space(&self) -> bool {
        matches!(self, Self::Available { before, .. } if before == " ")
    }

    /// The cached report can no longer be trusted (after a write, disarm, or
    /// key that may mutate text or caret): wait for the client's next report.
    pub(crate) fn outdate(&mut self) {
        if !matches!(self, Self::Unavailable) {
            *self = Self::Unavailable;
        }
    }
}

/// What one engine object remembers between keys.
#[derive(Debug)]
pub struct EngineState {
    /// The fetched list and its presentation (cells, scripts).
    pub candidates: CandidateSource,
    /// The highlight over `candidates`' cells.
    pub selection: ListSelection,
    /// What lays a list out, for a shell that draws its own window. `None`:
    /// the shell's framework pages it.
    pub list_layout: Option<Arc<dyn ListLayout>>,
    /// The shell draws the Telex guide in a card of its own, apart from the
    /// list, as macOS does (`TelexGuidePanel.swift`): the table never carries
    /// it. `false`: the framework has one table, and the guide is that table.
    pub draws_telex_guide: bool,
    /// The auto-space swap promised to the next key.
    pub armed_auto_space: bool,
    /// Provenance of an armed auto-space carried across an active
    /// composition that began while `armed_auto_space` was set (§23). Consumed
    /// if a leading-hyphen commit finalizes and swallows the preceding space,
    /// or cleared when the composition exits without swallowing.
    pub composing_auto_space: bool,
    /// The client can take an [`Emit::DeleteSurrounding`].
    pub can_delete_surrounding: bool,
    /// Full 1-character before/after cursor snapshot for the engine auto-space FSM.
    pub surrounding: SurroundingCursor,
    /// The focused field hides what is typed (IBus content purpose
    /// `PASSWORD` / `PIN`, Fcitx5 `CapabilityFlag::Password`): nothing
    /// composes and nothing is learned there — the Windows
    /// `is_password_field` gate.
    pub is_password_field: bool,
    /// Whether the shell currently shows a lookup table of ours.
    pub is_table_shown: bool,
    /// Whether the Sok-phah live candidate window is focused (D11 Option 1).
    /// Always `false` outside focused candidate selection under Sok-phah.
    pub is_candidate_list_focused: bool,
    /// A toggle chord held down: auto-repeat is invisible on the wire, so
    /// the chord is latched until any other key or a release arrives
    /// (Windows `release_toggle_chord_on_other_key`).
    pub latched_chord: Option<ShortcutAction>,
    /// The symbol picker is up; every key is its first.
    pub symbol_picker: Option<SymbolPicker>,
    /// Taigi or English. A shell opts in by calling
    /// [`super::toggle_language_mode`]; Linux never does, its desktop switches
    /// engines itself (`taigi_linux_core::chrome::mode_indicator`).
    pub language_mode: LanguageMode,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            candidates: CandidateSource::default(),
            selection: ListSelection::new(0),
            list_layout: None,
            draws_telex_guide: false,
            armed_auto_space: false,
            composing_auto_space: false,
            can_delete_surrounding: false,
            surrounding: SurroundingCursor::default(),
            is_password_field: false,
            is_table_shown: false,
            is_candidate_list_focused: false,
            latched_chord: None,
            symbol_picker: None,
            language_mode: LanguageMode::default(),
        }
    }
}

impl EngineState {
    pub(crate) fn clear_list(&mut self) {
        self.candidates.clear();
        self.selection = ListSelection::new(0);
        self.is_candidate_list_focused = false;
    }
}

/// What a key did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyReply {
    /// `true` = consumed; `false` = the client processes the key itself.
    pub handled: bool,
    pub emits: Vec<Emit>,
}
