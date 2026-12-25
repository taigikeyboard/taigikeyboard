//! The composing effects, recorded as the signals a shell will replay. The
//! engine never emits while it holds the engine lock: one key produces a
//! list of [`Emit`]s under the lock, and the shell replays them after the
//! lock is dropped — the Windows rule that the candidate window is touched
//! only after the edit session returned.
//!
//! Counterpart of `taigi-windows-tsf::composition::CompositionEditor`, minus
//! the document: the preedit is the shell's, a commit is the one write, and
//! a preedit character never lives in the document.

use super::{ListSelection, SurroundingCursor, TextBeforeCaret};
use crate::composing::{
    CandidateCellContent, CandidateSource, ComposingEffectExecutor, IntentSurface,
};
use crate::engine::{Effect, HostContextAvailability, HostCursorContext};
use crate::keys::{CandidateNavigation, TpsKeyCapIndex};

/// One thing for the shell to do, in order. The IBus signal each maps to
/// names the contract; Fcitx5 and other shells render the same meaning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Emit {
    /// `UpdatePreeditText(text, cursor, visible = true, mode = COMMIT)`;
    /// `caret` in Unicode scalar values, not UTF-16 units.
    Preedit { text: String, caret: u32 },
    /// `UpdatePreeditText("", 0, visible = false, mode = COMMIT)`.
    ClearPreedit,
    /// `CommitText(text)`.
    Commit(String),
    /// `DeleteSurroundingText(offset, count)` — the auto-space swap, for a
    /// client that declared `IBUS_CAP_SURROUNDING_TEXT`.
    DeleteSurrounding { offset: i32, count: u32 },
    /// `UpdateLookupTable(table, visible = true)`.
    LookupTable(LookupTableContent),
    /// `UpdateLookupTable(<empty>, visible = false)`.
    HideLookupTable,
    /// The indicator changed: Fcitx5 re-reads `subModeIconImpl` /
    /// `subModeLabelImpl`, IBus gets `UpdateProperty` with the new symbol
    /// and icon. No payload — each shell asks the runtime for what it draws.
    ModeChanged,
    /// Show the mode briefly — the macOS / Windows HUD flash after a
    /// switch. Fcitx5 `showInputMethodInformation`; IBus has no equivalent
    /// and only the label changes (NAMED DIVERGENCE, Linux roadmap L4).
    AnnounceMode,
    /// Open the settings window where the user left it. On Linux the core
    /// starts this itself, before the replay
    /// (`taigi_linux_core::session::run_launches`).
    OpenSettings,
    /// Show the on-screen mini keyboard, or close it when it is up. Taken like
    /// [`Emit::OpenSettings`]: on Linux the core stores the wish and tells the
    /// panel's window.
    ToggleTpsKeyboard,
    /// A key the engine took: the on-screen mini keyboard lights its cap. The
    /// web page draws that panel; on Linux the core lights it before the replay
    /// (`taigi_linux_core::session::run_launches`).
    TpsKeyboardCapTyped(TpsKeyCapIndex),
}

/// What the panel draws: the cells as strings, the per-position labels, the
/// highlighted absolute index, the orientation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupTableContent {
    pub cells: Vec<CandidateCellContent>,
    pub labels: Vec<String>,
    pub cursor: u32,
    pub cursor_visible: bool,
    pub page_size: u32,
    pub vertical: bool,
}

impl LookupTableContent {
    /// Each cell as one string, for a panel with one text column.
    ///
    /// Linux draws the cells itself (`taigikeyboard-popup`) and does not use
    /// this. A horizontal list stacks the two scripts: the leading script,
    /// then the other on the next line. Classic UI splits that newline
    /// (`Text::splitByLine`, since 5.0.6) and an IBus label draws it, so the
    /// row is as wide as the wider script. A vertical list keeps them on one
    /// line — the other script after a space — because a column has the width
    /// and the panel cannot align a second column.
    pub fn joined_candidates(&self) -> Vec<String> {
        let separator = if self.vertical { " " } else { "\n" };
        self.cells
            .iter()
            .map(|cell| match &cell.annotation {
                Some(annotation) => format!("{}{separator}{annotation}", cell.text),
                None => cell.text.clone(),
            })
            .collect()
    }
}

/// Records what one key's composing work asks of the shell.
#[derive(Debug, Default)]
pub struct Recorder {
    pub emits: Vec<Emit>,
    /// Whether the auto-space swap is armed for the next key (the Windows
    /// `armed` range, minus the range: the swap reads the client's
    /// surrounding text, not a caret of ours).
    pub armed_swap: bool,
    /// Whether the client can take a `DeleteSurroundingText` — the shell
    /// reads it from the client.
    pub can_delete_surrounding: bool,
    /// What the client last said precedes the caret, which the swap checks.
    pub text_before_caret: TextBeforeCaret,
    /// Full 1-character before/after cursor snapshot for `host_cursor`.
    pub surrounding: SurroundingCursor,
}

impl Recorder {
    pub fn new(can_delete_surrounding: bool, text_before_caret: TextBeforeCaret) -> Self {
        Self {
            can_delete_surrounding,
            text_before_caret,
            ..Self::default()
        }
    }

    pub fn with_surrounding(mut self, surrounding: SurroundingCursor) -> Self {
        self.surrounding = surrounding;
        self
    }

    /// Whether this key wrote to the document, which makes the client's
    /// last report of it out of date.
    pub(crate) fn has_written(&self) -> bool {
        self.emits
            .iter()
            .any(|emit| matches!(emit, Emit::Commit(_) | Emit::DeleteSurrounding { .. }))
    }

    /// Text written outside any composition (the picker's symbol, a mapped
    /// punctuation, the auto space).
    pub fn insert_external(&mut self, text: &str) {
        self.emits.push(Emit::Commit(text.to_owned()));
    }

    pub fn arm_swap(&mut self) {
        self.armed_swap = true;
    }

    /// Absorbs the first idle Space while an auto-inserted space is armed.
    /// Unlike `swap_preceding_space`, this emits no `DeleteSurrounding`, so
    /// clients without surrounding-text support (such as terminals) still
    /// swallow based on the provenance arm alone. When the client DOES support
    /// surrounding text (`can_delete_surrounding`), verify that a collapsed
    /// caret still sits right after a space.
    #[cfg(test)]
    pub fn swallow_preceding_space(&self) -> bool {
        if self.can_delete_surrounding && !self.text_before_caret.may_be_the_auto_space() {
            log::debug!(
                "auto_space.swallow_refused before_caret={:?}",
                self.text_before_caret
            );
            return false;
        }
        true
    }

    /// The §23 swap: the space the last commit left, replaced by
    /// `replacement` (`text + " "`). Possible only where the client hands
    /// the shell its surrounding text; elsewhere the mark is written after
    /// the space, as typed — NAMED DIVERGENCE, logged once per key. Where
    /// the client reports that text, the character before the caret must be
    /// a space: the delete is blind, and anything else is the user's (#866).
    pub fn swap_preceding_space(&mut self, replacement: &str) -> bool {
        if !self.can_delete_surrounding {
            log::debug!("auto_space.swap_unavailable — client has no surrounding text");
            return false;
        }
        if !self.text_before_caret.may_be_the_auto_space() {
            log::debug!(
                "auto_space.swap_refused before_caret={:?}",
                self.text_before_caret
            );
            return false;
        }
        self.emits.push(Emit::DeleteSurrounding {
            offset: -1,
            count: 1,
        });
        self.emits.push(Emit::Commit(replacement.to_owned()));
        true
    }

    /// Commits `text` over the cleared preedit, swallowing the auto-inserted
    /// space immediately before the composition when the client supports
    /// surrounding text and still reports a collapsed space there (§23).
    /// Clients without surrounding-text support or with changed text before
    /// the caret keep the existing space and still commit `text`.
    pub fn commit_swallowing_preceding_space(&mut self, text: &str) {
        self.emits.push(Emit::ClearPreedit);
        if !self.can_delete_surrounding {
            log::debug!(
                "auto_space.composing_swallow_unavailable — client has no surrounding text"
            );
        } else if !self.text_before_caret.may_be_the_auto_space() {
            log::debug!(
                "auto_space.composing_swallow_refused before_caret={:?}",
                self.text_before_caret
            );
        } else {
            self.emits.push(Emit::DeleteSurrounding {
                offset: -1,
                count: 1,
            });
        }
        self.emits.push(Emit::Commit(text.to_owned()));
    }
}

impl ComposingEffectExecutor for Recorder {
    fn execute(&mut self, effect: &Effect) {
        match effect {
            Effect::UpdatePreedit { text, caret_utf16 } => self.emits.push(Emit::Preedit {
                text: text.clone(),
                caret: char_index_at_utf16(text, *caret_utf16),
            }),
            Effect::ClearPreeditWithoutCommit => self.emits.push(Emit::ClearPreedit),
            Effect::CommitTextReplacingPreedit(text) => {
                self.emits.push(Emit::ClearPreedit);
                self.emits.push(Emit::Commit(text.clone()));
            }
            // No autocomplete surface, no prediction UI (the engine applied the
            // next-word handshake already).
            Effect::ClearCandidates
            | Effect::RefreshCandidates
            | Effect::ResetCandidateContext
            | Effect::NextWordDecided => {}
        }
    }
}

/// One key's surface for the shared executor
/// (`crate::composing::perform_intent`): the recorder, whether
/// this key may swap the auto space, and the selection over the list.
pub(crate) struct KeySurface<'a> {
    pub recorder: Recorder,
    /// The arm this key took over (every key gets exactly one chance at the
    /// swap); the recorder's own `armed_swap` is the arm it leaves.
    pub is_swap_armed: bool,
    /// Whether a leading-hyphen commit finalizing during this key may swallow
    /// the auto-inserted space that preceded the composition (§23).
    pub is_composing_swallow_armed: bool,
    pub selection: &'a mut ListSelection,
    pub is_vertical: bool,
}

impl ComposingEffectExecutor for KeySurface<'_> {
    fn execute(&mut self, effect: &Effect) {
        self.recorder.execute(effect);
    }

    fn commit_swallowing_preceding_space(&mut self, text: &str) {
        if self.is_composing_swallow_armed {
            self.recorder.commit_swallowing_preceding_space(text);
        } else {
            self.recorder
                .execute(&Effect::CommitTextReplacingPreedit(text.to_owned()));
        }
    }

    fn host_cursor(&self, is_composing: bool) -> Option<HostCursorContext> {
        let caret_matches_arm = if is_composing {
            self.is_composing_swallow_armed
        } else {
            self.is_swap_armed
        };
        let can_delete_surrounding = self.recorder.can_delete_surrounding;
        let ctx = match &self.recorder.surrounding {
            SurroundingCursor::Available { before, after } => HostCursorContext {
                availability: HostContextAvailability::HostContextAvailable as i32,
                caret_matches_arm,
                char_before: before.clone(),
                char_after: after.clone(),
                can_delete_surrounding,
            },
            SurroundingCursor::Selection => HostCursorContext {
                availability: HostContextAvailability::HostContextSelection as i32,
                caret_matches_arm: false,
                char_before: String::new(),
                char_after: String::new(),
                can_delete_surrounding,
            },
            SurroundingCursor::Unavailable => HostCursorContext {
                availability: HostContextAvailability::HostContextUnavailable as i32,
                caret_matches_arm,
                char_before: String::new(),
                char_after: String::new(),
                can_delete_surrounding,
            },
        };
        Some(ctx)
    }
}

impl IntentSurface for KeySurface<'_> {
    fn insert_external(&mut self, text: &str) {
        self.recorder.insert_external(text);
    }

    fn swap_preceding_space(&mut self, replacement: &str) -> bool {
        self.is_swap_armed && self.recorder.swap_preceding_space(replacement)
    }

    fn arm_swap(&mut self) {
        self.recorder.arm_swap();
    }

    fn disarm_composing_swallow(&mut self) {
        self.is_composing_swallow_armed = false;
    }

    /// A recorded emit cannot fail: the shell replays it after the lock.
    fn has_write_failed(&self) -> bool {
        false
    }

    fn list_changed(&mut self, list: &mut CandidateSource) {
        *self.selection = ListSelection::new(list.len());
        self.selection
            .set_unkeyed_lead(list.leads_with_literal_roman());
    }

    fn list_closed(&mut self) {
        *self.selection = ListSelection::new(0);
    }

    fn selected_index(&self) -> Option<usize> {
        self.selection.selected_index()
    }

    fn index_for_key_slot(&self, slot: usize) -> Option<usize> {
        self.selection.candidate_index_for_key_slot(slot)
    }

    fn navigate(&mut self, direction: CandidateNavigation) {
        self.selection.navigate(direction, self.is_vertical);
    }

    fn tps_keyboard_cap_typed(&mut self, cap: TpsKeyCapIndex) {
        self.recorder.emits.push(Emit::TpsKeyboardCapTyped(cap));
    }
}

/// The engine measures the caret in UTF-16 units (the iOS / macOS / Windows
/// document unit); IBus counts characters.
fn char_index_at_utf16(text: &str, caret_utf16: u32) -> u32 {
    let mut units = 0u32;
    let mut chars = 0u32;
    for character in text.chars() {
        if units >= caret_utf16 {
            break;
        }
        units += character.len_utf16() as u32;
        chars += 1;
    }
    chars
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composing::CandidateCellContent;

    fn paired(vertical: bool) -> LookupTableContent {
        LookupTableContent {
            cells: vec![
                CandidateCellContent::new("ho", None),
                CandidateCellContent::new("好", Some("hó".into())),
            ],
            labels: vec!["1".into()],
            cursor: 0,
            cursor_visible: true,
            page_size: 9,
            vertical,
        }
    }

    #[test]
    fn a_horizontal_panel_stacks_the_two_scripts() {
        // trace: one text column. "好 hó" beside its neighbours is as wide as
        // both scripts; a newline is the break classic UI and the IBus label
        // draw. A one-script cell (the literal) stays one line.
        assert_eq!(paired(false).joined_candidates(), ["ho", "好\nhó"]);
    }

    #[test]
    fn a_vertical_panel_keeps_the_two_scripts_on_one_line() {
        assert_eq!(paired(true).joined_candidates(), ["ho", "好 hó"]);
    }

    #[test]
    fn the_caret_is_converted_from_utf16_units_to_characters() {
        // trace: "tâi" = 3 chars, 3 units; "𝄞a" = 2 chars, 3 units.
        assert_eq!(char_index_at_utf16("tâi", 0), 0);
        assert_eq!(char_index_at_utf16("tâi", 2), 2);
        assert_eq!(char_index_at_utf16("tâi", 3), 3);
        assert_eq!(char_index_at_utf16("tâi", 9), 3);
        assert_eq!(char_index_at_utf16("𝄞a", 2), 1);
        assert_eq!(char_index_at_utf16("𝄞a", 3), 2);
    }

    #[test]
    fn a_commit_replacing_the_preedit_clears_it_first() {
        let mut recorder = Recorder::new(false, TextBeforeCaret::Unreported);
        recorder.execute(&Effect::UpdatePreedit {
            text: "tai5".into(),
            caret_utf16: 4,
        });
        recorder.execute(&Effect::CommitTextReplacingPreedit("台".into()));
        assert_eq!(
            recorder.emits,
            vec![
                Emit::Preedit {
                    text: "tai5".into(),
                    caret: 4
                },
                Emit::ClearPreedit,
                Emit::Commit("台".into()),
            ]
        );
    }

    #[test]
    fn the_swap_needs_surrounding_text_support() {
        let mut without = Recorder::new(false, TextBeforeCaret::Unreported);
        assert!(!without.swap_preceding_space("， "));
        assert!(without.emits.is_empty());
        let mut with = Recorder::new(true, TextBeforeCaret::Unreported);
        assert!(with.swap_preceding_space("， "));
        assert_eq!(
            with.emits,
            vec![
                Emit::DeleteSurrounding {
                    offset: -1,
                    count: 1
                },
                Emit::Commit("， ".into())
            ]
        );
    }

    #[test]
    fn a_reported_text_lets_the_swap_delete_only_a_space() {
        for (before, is_swapped) in [
            (Some(' '), true),
            (Some('2'), false),
            (Some('\n'), false),
            (None, false),
        ] {
            let mut recorder = Recorder::new(true, TextBeforeCaret::Reported(before));
            assert_eq!(
                recorder.swap_preceding_space("， "),
                is_swapped,
                "before the caret: {before:?}"
            );
            assert_eq!(recorder.has_written(), is_swapped);
        }
    }

    #[test]
    fn the_character_before_the_caret_is_read_in_characters_and_only_without_a_selection() {
        let reported =
            |text, cursor, anchor| TextBeforeCaret::from_surrounding(text, cursor, anchor);
        assert_eq!(reported("guá ", 4, 4), TextBeforeCaret::Reported(Some(' ')));
        assert_eq!(
            reported("guá 2", 5, 5),
            TextBeforeCaret::Reported(Some('2'))
        );
        assert_eq!(reported("guá ", 3, 3), TextBeforeCaret::Reported(Some('á')));
        assert_eq!(reported("guá ", 0, 0), TextBeforeCaret::Reported(None));
        assert_eq!(reported("guá ", 4, 0), TextBeforeCaret::Reported(None));
    }

    #[test]
    fn swallow_preceding_space_needs_surrounding_check_only_when_client_reports_it() {
        for text_before in [TextBeforeCaret::Unreported, TextBeforeCaret::Reported(None)] {
            let without = Recorder::new(false, text_before);
            assert!(
                without.swallow_preceding_space(),
                "terminal without surrounding capability: {text_before:?}"
            );
            assert!(without.emits.is_empty());
        }
        for text_before in [
            TextBeforeCaret::Unreported,
            TextBeforeCaret::Reported(Some(' ')),
        ] {
            let with = Recorder::new(true, text_before);
            assert!(
                with.swallow_preceding_space(),
                "surrounding capability with {text_before:?}"
            );
            assert!(with.emits.is_empty());
        }
        for before in [Some('2'), Some('\n'), None] {
            let with = Recorder::new(true, TextBeforeCaret::Reported(before));
            assert!(
                !with.swallow_preceding_space(),
                "surrounding capability must refuse {before:?}"
            );
            assert!(with.emits.is_empty());
        }
    }

    #[test]
    fn surrounding_cursor_preserves_combining_clusters_surrogates_and_nbsp() {
        let bo_dot = "bô\u{0358}";
        let bo_len = bo_dot.chars().count();
        assert_eq!(
            SurroundingCursor::from_surrounding(bo_dot, bo_len, bo_len),
            SurroundingCursor::from_cursor("ô\u{0358}", "")
        );

        let m_bar = "m\u{0304}人";
        assert_eq!(
            SurroundingCursor::from_surrounding(m_bar, 2, 2),
            SurroundingCursor::from_cursor("m\u{0304}", "人")
        );

        let ivs = "邊\u{E0100}";
        assert_eq!(
            SurroundingCursor::from_surrounding(ivs, 2, 2),
            SurroundingCursor::from_cursor("邊\u{E0100}", "")
        );

        // A combining mark attached to a space must never project as an ASCII space.
        let space_mark = " \u{0304}";
        let cursor = SurroundingCursor::from_surrounding(space_mark, 2, 2);
        assert_eq!(cursor, SurroundingCursor::from_cursor(" \u{0304}", ""));
        assert_eq!(
            cursor.to_text_before_caret(),
            TextBeforeCaret::Reported(Some('\u{0304}'))
        );

        // Exact ASCII space projects as Some(' '), NBSP stays '\u{00A0}'.
        assert_eq!(
            SurroundingCursor::from_surrounding("a ", 2, 2).to_text_before_caret(),
            TextBeforeCaret::Reported(Some(' '))
        );
        assert_eq!(
            SurroundingCursor::from_surrounding("a\u{00A0}b", 2, 2),
            SurroundingCursor::from_cursor("\u{00A0}", "b")
        );
        assert_eq!(
            SurroundingCursor::from_surrounding("a\u{00A0}b", 2, 2).to_text_before_caret(),
            TextBeforeCaret::Reported(Some('\u{00A0}'))
        );

        // Supplementary-plane Hanji, BOF/EOF, selection, and out-of-bounds.
        assert_eq!(
            SurroundingCursor::from_surrounding("𣍐x", 1, 1),
            SurroundingCursor::from_cursor("𣍐", "x")
        );
        assert_eq!(
            SurroundingCursor::from_surrounding("a", 0, 0),
            SurroundingCursor::from_cursor("", "a")
        );
        assert_eq!(
            SurroundingCursor::from_surrounding("a", 1, 1),
            SurroundingCursor::from_cursor("a", "")
        );
        assert_eq!(
            SurroundingCursor::from_surrounding("ab", 2, 1),
            SurroundingCursor::Selection
        );
        assert_eq!(
            SurroundingCursor::from_surrounding("ab", 3, 3),
            SurroundingCursor::Unavailable
        );
    }
}
