// What the controller can ask of the candidate window, and what it hands over.

import AppKit

/// The full candidate list as the window renders it, in display order — a
/// cell's position IS the candidate's absolute index, which is the identity
/// every other call on the seam speaks in.
///
/// Rendered cells rather than candidates: which script a cell leads with
/// depends on the output settings the fetch used, and desktop-core resolves
/// it under the same snapshot (`composing/presentation.rs`), so the window
/// cannot render out of step with the fetch.
///
/// The whole list rather than one page, unlike the SwiftUI bar this window
/// replaced: page boundaries are now a function of measured glyph widths
/// (`HorizontalPageLayout`), so only the window — which owns the measuring —
/// can know where a page ends.
struct CandidateWindowContent: Equatable, Sendable {
    let cells: [CandidateCellContent]

    /// An in-place update only (`updateCells`): the cell the selection moves
    /// to — the same word on a list fetched again under new settings. Nil
    /// keeps the selection on its index; a fresh list (`show`) always starts
    /// on its first cell.
    var selectedIndex: Int?

    /// Which keys pick the candidates — what the window draws beside each
    /// cell (`CandidateIndexLabel`). Carried with the content rather than read
    /// by the window, so the keys drawn are the ones the keystroke that
    /// produced this list was classified against.
    let slotKeySet: CandidateSlotKeySet

    /// Whether the first cell is the §34 literal, which takes no key — the
    /// keys start on the cell after it (USER 2026-09-09:
    /// "selection keys start at the 2nd slot; the first slot needs no key"). False leaves every
    /// cell keyed. Carried with the cells for the same reason `slotKeySet`
    /// is: which cell the keys start on is a fact about THIS list.
    let leadCellIsUnkeyed: Bool
}

/// Which way a navigation key asks the candidate window to move.
///
/// The six physical keys are handed through raw rather than as a digested
/// "highlight vs page" pair, because what each key means depends on the layout:
/// `↓` pages a horizontal window and walks a vertical list. The window is where
/// the layout lives, so the window is where the key is interpreted.
///
/// `nextCandidate` and `previousCandidate` are the exception, and they are the
/// reason the two kinds share one type: they name an OUTCOME, not a key. Every
/// layout must read them as one step along the list and nothing else, so that a
/// binding whose label says "next candidate" cannot turn into a page jump on a
/// vertical window — which is exactly what `.right` does there
/// (`VerticalCandidatePanel.navigate`).
enum CandidateNavigation: Sendable, Equatable {
    case left
    case right
    case up
    case down
    case pageUp
    case pageDown
    /// One candidate forward in the list, clamped at the end.
    case nextCandidate
    /// One candidate back in the list, clamped at the start.
    case previousCandidate
}

/// The candidate window, as the controller sees it.
///
/// A protocol because the window is an `NSPanel`, and a window is not something
/// a unit test can bring up: the routing this seam separates — which key
/// reaches the window, which commit resolves to which absolute index, and
/// which session is allowed to hide it — is the part that has to be pinned by
/// tests.
///
/// The window is authoritative for the selection. desktop-core retains the
/// candidates and maps the absolute indices this seam answers with back onto
/// them; nothing mirrors the selection into the controller,
/// because a mirror is a second copy of the truth that can only ever disagree.
@MainActor
protocol CandidatePresenter {
    /// Shows `content` anchored to the caret, selects the first candidate, and
    /// records `owner` as the session the window now belongs to.
    ///
    /// `caretRect` and `hostWindowLevel` come from the client, and only from
    /// inside a key event: asking during activation deadlocks Chromium hosts
    /// (`TaigiInputController.activateServer`). `hostBundleIdentifier` feeds
    /// the Multicolour accent resolution — when the system has no fixed accent
    /// colour, the highlight takes the HOST app's own accent, which is what
    /// the native candidate window does.
    func show(
        _ content: CandidateWindowContent,
        anchoredTo caretRect: CGRect,
        hostWindowLevel: CGWindowLevel,
        hostBundleIdentifier: String?,
        ownedBy owner: ComposingSessionToken,
    )

    /// Replaces every cell's content in place — the same candidate list under
    /// a new rendering (the Hanji/romanization flip) — keeping the window up, its anchor,
    /// and the selection on the same absolute index. A no-op unless `owner`
    /// owns a visible, non-empty window.
    ///
    /// Takes the whole `CandidateWindowContent`, as `show` does: the Candidate Display
    /// refetch this path also serves re-presents a DIFFERENT list, so which
    /// cell the keys start on is set from the new one rather than left as the
    /// last `show` found it.
    ///
    /// A separate contract from `show` on purpose: `show` is the fresh-list
    /// path and resets the selection to the first candidate, which a pure
    /// display change must not do. Callable without a client — the window is
    /// already anchored, so no caret query is needed (the queries `show`
    /// depends on are only allowed inside key events).
    func updateCells(_ content: CandidateWindowContent, ownedBy owner: ComposingSessionToken)

    /// Updates only the slot-key labels drawn beside visible cells in place
    /// (Sok-phah D11 Option 1 passive ↔ focused transitions). No-op unless
    /// `owner` owns a visible, non-empty window or the set already matches.
    /// Callers must only switch between key sets with the same `pageSize`
    /// because this refreshes decorations in place without relayout/re-paging.
    func setSlotKeySet(_ slotKeySet: CandidateSlotKeySet, ownedBy owner: ComposingSessionToken)

    /// Moves the selection the way the current layout reads `direction`, if
    /// `owner` still owns the window. Clamps at both ends — never wraps
    /// (McBopomofo `HorizontalCandidateController.swift:509`; the D4 rule).
    func navigate(_ direction: CandidateNavigation, ownedBy owner: ComposingSessionToken)

    /// The absolute index of the selected candidate, or nil when `owner` does
    /// not own a visible window. What Space commits.
    func selectedCandidateIndex(ownedBy owner: ComposingSessionToken) -> Int?

    /// The absolute index the `slot`-th selection KEY addresses — a position
    /// within the page or row the user can currently see, never an absolute
    /// rank somewhere off screen, and shifted past the unkeyed §34 literal
    /// where that cell leads the keyed row
    /// (`CandidateIndexLabel.candidateIndex(forKeySlot:leadCellIsUnkeyed:indexForSlot:)`).
    /// Nil for a slot the row does not fill, which is what a short last page
    /// ends with.
    func candidateIndex(forKeySlot slot: Int, ownedBy owner: ComposingSessionToken) -> Int?

    /// Hides the window if `owner` still owns it, and does nothing if another
    /// session has taken it over since.
    ///
    /// The guard is what an owner token exists for. A session losing focus is
    /// told so AFTER the session gaining it has been activated, so an
    /// unconditional hide here would take down the incoming session's window.
    ///
    /// Hiding drops the candidate list and the selection with the window, not
    /// merely the pixels: state kept alive behind a hidden window would let
    /// `selectedCandidateIndex` answer for candidates nobody can see.
    func hide(ownedBy owner: ComposingSessionToken)

    /// Hides the window whoever owns it, and leaves it unowned — the incoming
    /// session's step, which is what makes the outgoing session's late
    /// `hide(ownedBy:)` a no-op.
    func hideForHandover()
}
