// What the controller and the key path exchange: one request in, the effects
// to replay out.

import Foundation

/// The session a request is for and what only the controller can answer.
@MainActor
struct ComposingRequest {
    let session: ComposingSessionToken

    /// The controller's own store — the one a test points at its own suite —
    /// read for every setting the key path consults.
    let settings: SettingsStore

    let panel: ComposingPanelState
}

/// The controller's side of a request: its window and its client.
///
/// The list on screen is the window's truth: a request that says none is up
/// drops whatever list the core still holds before anything reads it (a
/// list the client gave no caret rectangle for, a dismissal outside the key
/// path). The three questions are closures so the back end asks only those
/// a request needs, all before it sends.
@MainActor
struct ComposingPanelState {
    let isListOnScreen: Bool

    /// The window's highlighted cell, if it shows one.
    let selectedIndex: @MainActor () -> Int?

    /// The cell the `slot`-th selection key addresses on the page shown.
    let indexForKeySlot: @MainActor (Int) -> Int?

    /// 1-character host cursor snapshot around the caret (or marked text when
    /// composing). Provided for composing requests whenever a client is present
    /// so Han-Lo look-behind and `char_after` suppression run even without a
    /// prior arm; for idle requests when an auto space is armed or when Han-Lo
    /// Auto-Space is enabled outside TPS (for idle alphanumeric prepend).
    let hostCursorContext: (@MainActor () -> HostCursorContextSnapshot)?

    /// Whether an idle auto-space swap/swallow arm is live for this request.
    var isHostSwapArmed: Bool = false
}

/// A key's answer: whether it was consumed, and what to replay.
struct ComposingKeyReply {
    let handled: Bool
    let effects: [ComposingEffect]
}

/// One thing the controller does to its client or its window, in reply order.
enum ComposingEffect: Equatable {
    /// The composition, underlined, with the caret at `caretUTF16`.
    case setMarkedText(String, caretUTF16: Int)

    /// The composition ended without writing anything.
    case clearMarkedText

    /// Written at the insertion point, over the marked region if there is one.
    case insertText(String)

    /// The armed auto space replaced by `replacement` (`guá ` + `?` → `guá? `).
    case swapPrecedingSpace(replacement: String)

    /// Arm the swap at the caret the writes before it left.
    case armSwap

    /// A list to show, anchored at the caret.
    case candidatesChanged(CandidateListUpdate)

    case candidatesClosed

    case navigate(CandidateNavigation)

    /// The engine took a key: the mini keyboard flashes the cap at `row`,
    /// `cap` (both counted from 0, as `KeyRules.tpsKeyboardRows` lists them).
    case tpsKeyboardKeyTyped(row: Int, cap: Int)

    /// Transitions the Sok-phah candidate window between passive quick-pick
    /// labels (`;`, `'`, `/`) and focused digit labels (`1`–`9`) in place.
    case setCandidateFocus(isFocused: Bool)
}

/// What a represent did to the list on screen — repainted in place, never
/// anchored again.
enum CandidateListRepresentation: Equatable {
    case unchanged
    case changed(CandidateListUpdate)
    case closed
}

/// A list as the window takes it, with what anchors it.
struct CandidateListUpdate: Equatable {
    let cells: [CandidateCellContent]

    /// The first cell is the §34 literal, which takes no slot key.
    let leadsWithLiteralRoman: Bool

    /// The window sits under the character of the marked text that ends
    /// here — where the caret walk starts. The end of the marked text, or the
    /// caret under TPS, whose list is usually the word before it.
    let anchorEndUTF16: Int

    /// A represent's list fetched again: the cell the selection follows to
    /// (`CandidatesChanged.selected_index`). Nil everywhere else.
    var selectedIndex: Int?

    /// True while Sok-phah is active and the candidate list is unfocused (D11
    /// Option 1): slots 1–3 draw `;`, `'`, `/` instead of `1`–`9`.
    var isPassiveSokphah: Bool = false
}
