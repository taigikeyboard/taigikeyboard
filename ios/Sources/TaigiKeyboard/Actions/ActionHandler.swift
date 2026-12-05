import Foundation
import KeyboardKit
import UIKit

/// TaigiKeyboard action handler — dispatches keyboard gestures to per-action handlers.
///
/// **Action flow** (gesture → output):
/// 1. `handle(_:on:)` — KeyboardKit entry point, filters gesture type
/// 2. `handleTaigiSpecificAction` — dispatches by action type
/// 3. Per-action handlers (in extension files):
///    - `handleCharacterInput` → composing / direct output  (KeyActions)
///    - `handleSpaceAction` → commit composing / insert space  (KeyActions)
///    - `handleReturnAction` → commit raw or selected candidate  (KeyActions)
///    - `handleBackspaceAction` → delete / re-predict NextWord  (KeyActions)
///    - `handleSuggestionSelection` → commit + frequency + NextWord  (Suggestions)
/// 4. `nextWordController` — a composing commit's decision (`applyComposingDecision`, learned in the engine call);
///    a prediction tap or a character typed outside a composition (`process`)  (NextWordController)
public class ActionHandler: StandardKeyboardActionHandler {
    // MARK: - Properties

    let logger = DebugLogger(category: "ActionHandler")

    let settings = SharedSettings.shared
    public let composingManager = ComposingManager()
    let nextWordController = NextWordController()

    /// The keyboard's own writes to the host document (issue #352).
    lazy var hostText = HostTextWriter(
        proxy: { [unowned self] in
            controllerContext.textDocumentProxy
        },
        performAsSelfCommit: { [unowned self] body in
            composingManager.performAsSelfCommit(body)
        },
    )

    /// Set when this handler has just written an auto space, so the space now
    /// in front of the caret is known to be OURS — the question the
    /// punctuation swap and first-idle-Space swallow have to answer before
    /// deleting or absorbing anything (`isAutoSpaceSwapArmed`).
    ///
    /// Provenance, not a mode: the space was written for a commit that has
    /// already happened, so neither a display mode changed since then nor
    /// "the output mode would space a word like that" may authorize eating a
    /// space the USER typed. Mirrors the desktop's `armedAutoSpaceCaret`,
    /// minus the caret verification iOS has no client query for.
    private var isAutoSpaceArmed = false

    /// Set when an idle armed auto-space opened a composition, so committing
    /// that composition with a leading hyphen can swallow the preceding space
    /// even across multiple composing keystrokes and partial nails (§23).
    private var isCompositionAutoSpaceArmed = false

    /// The arm as it stood when the current event began. Every event consumes
    /// the arm before dispatching (`performInputEvent`), so a keystroke that
    /// writes anything else to the document leaves nothing for the next
    /// punctuation key to swap with — exactly the desktop's rule that the arm
    /// is taken before any early return and only the auto-space paths put it
    /// back.
    private var wasAutoSpaceArmedAtEventStart = false

    /// Uptime of the space the previous event's space press wrote, or nil. Not
    /// set by a space the keyboard adds itself (the auto space after a pick),
    /// which is no press: a double space after one replaces it together with
    /// its own first space (`insertSpaceOrDoubleSpacePeriod`). Event-scoped
    /// like the arm: any other key or candidate tap in between clears it, so
    /// `Space → Backspace → Space` never reads as a double space.
    private var plainSpaceUptime: TimeInterval?
    private var plainSpaceUptimeAtEventStart: TimeInterval?

    /// Space-bar flick: a touch on the space bar has moved like a flick (`SpaceFlickController`).
    /// KeyboardKit still tracks it as a press of the space bar, so the release it sends is held
    /// back: dropped when the touch ends as a flick, typed after all when it does not.
    private var isSpaceFlickArmed = false
    /// The armed touch has had its space release held back already.
    private var hasHeldSpaceFlickRelease = false
    /// Uptime until which one space release is still dropped after a flick's finger lifted, or
    /// nil. KeyboardKit and the touch watcher see the same touch-up in no guaranteed order, and
    /// KeyboardKit sends no release at all for a finger lifted far from its key, so the drop can
    /// neither wait for the release nor stay armed for long.
    private var spaceFlickReleaseDeadline: TimeInterval?
    private static let spaceFlickReleaseWindow: TimeInterval = 0.15

    /// Runs one user event — a key, a backspace repeat, a candidate tap, an
    /// emoji or symbol pick — as one host write.
    ///
    /// Consumes the auto-space arm first, so an action that does not re-arm
    /// disarms by doing nothing. The host writer holds a commit over the
    /// marked text until `body` returns and then writes it together with the
    /// literals that followed it (`HostTextWriter`, issue #352). A call
    /// nested in a running event joins it, so the arm is read once per event.
    func performInputEvent(_ body: () -> Void) {
        guard !hostText.isInEvent else {
            body()
            return
        }
        wasAutoSpaceArmedAtEventStart = isAutoSpaceArmed
        isAutoSpaceArmed = false
        let wasComposingAtEventStart = composingManager.isComposing
        plainSpaceUptimeAtEventStart = plainSpaceUptime
        plainSpaceUptime = nil
        hostText.beginEvent()
        defer {
            if !composingManager.isComposing {
                isCompositionAutoSpaceArmed = false
            } else if !wasComposingAtEventStart {
                isCompositionAutoSpaceArmed = wasAutoSpaceArmedAtEventStart
            }
            // The held commit is the IME's own write: keep `textWillChange`
            // from reading it as a field switch, as the engine call did.
            composingManager.performAsSelfCommit { hostText.endEvent() }
        }
        body()
    }

    /// Emoji and symbol-panel picks: commit any live preedit together with
    /// the picked text (`INVARIANT_composing_external_insert_commits_preedit_atomically`).
    func insertExternalText(_ text: String) {
        performInputEvent { composingManager.commitPreeditThenInsertExternal(text) }
    }

    /// Re-arms after this handler has written a space the next attaching
    /// punctuation may swap with — the auto space itself, and the swap's own
    /// re-inserted space so `?!` chains keep swapping.
    func armAutoSpaceSwap() {
        isAutoSpaceArmed = true
    }

    /// Hands the arm this event consumed on to the next, for a key that writes
    /// nothing (`keepsAutoSpaceArm`): `Tâi-gí ` + 123 + `…` → `Tâi-gí…`.
    /// CROSS-PLATFORM INVARIANT — mirrors Android `TaigiKeyboard.retainAutoSpaceArm`.
    func retainAutoSpaceArm() {
        isAutoSpaceArmed = wasAutoSpaceArmedAtEventStart
    }

    /// True when the space in front of the caret is one this handler wrote and
    /// a setting that spaces candidate commits is still on (`isCandidateSpacingOn`),
    /// enabling attaching-punctuation swaps and first-idle-Space swallowing. The
    /// settings are read live so switching them off stops both; the provenance
    /// is the consumed arm.
    /// The stored flag is read first: it is false for almost every keystroke,
    /// which keeps the App-Group defaults read off the common path.
    var isAutoSpaceSwapArmed: Bool {
        wasAutoSpaceArmedAtEventStart && isCandidateSpacingOn
    }

    /// True when an active composition inherited an armed auto space from the
    /// preceding idle state and a candidate-spacing setting is still live.
    var isCompositionAutoSpaceSwallowArmed: Bool {
        isCompositionAutoSpaceArmed && isCandidateSpacingOn
    }

    /// Clears the composition-scoped auto-space arm (used when resetting or
    /// switching modes outside `performInputEvent`).
    func clearCompositionAutoSpaceArm() {
        isCompositionAutoSpaceArmed = false
    }

    /// Requests a pre-commit space swallow on `hostText` when a finalizing
    /// commit reported `swallowsPrecedingAutoSpace` and the composition arm is live.
    func requestSwallowPrecedingSpaceIfNeeded(for outcome: RustEngineBridge.ContinuousCommitOutcome) {
        if case let .finalized(_, swallowsPrecedingAutoSpace) = outcome,
           swallowsPrecedingAutoSpace,
           isCompositionAutoSpaceSwallowArmed
        {
            hostText.requestSwallowPrecedingSpace()
        }
    }

    /// Commits the composition via `composingManager` and requests a preceding
    /// auto-space swallow when the engine verdict and live arm agree.
    @discardableResult
    func commitCompositionWithLeadingHyphenSwallow() -> RustEngineBridge.ContinuousCommitOutcome {
        let outcome = composingManager.commitComposition()
        requestSwallowPrecedingSpaceIfNeeded(for: outcome)
        return outcome
    }

    /// Forgets any armed space and plain-space mark — a new field's document is not ours to rewrite.
    // CROSS-PLATFORM INVARIANT — mirrors Android TaigiKeyboard.clearSpaceMarks.
    func clearSpaceMarks() {
        isAutoSpaceArmed = false
        isCompositionAutoSpaceArmed = false
        plainSpaceUptime = nil
        hostText.cancelDeferredWrite()
    }

    /// Marks this event as a space press — one that wrote a space, or swallowed
    /// the first idle Space against an armed auto-space — the first half of a
    /// double space, so a rapid second Space stays eligible for
    /// double-space-to-period.
    func notePlainSpace() {
        plainSpaceUptime = ProcessInfo.processInfo.systemUptime
    }

    /// Milliseconds since the plain space press the event before this one wrote,
    /// or nil when that event wrote none. The engine owns the double-space window.
    // CROSS-PLATFORM INVARIANT — mirrors Android TaigiKeyboard.millisSincePlainSpace.
    var millisSincePlainSpace: Int64? {
        guard let uptime = plainSpaceUptimeAtEventStart else { return nil }
        return Int64((ProcessInfo.processInfo.systemUptime - uptime) * 1000)
    }

    // MARK: - Action Dispatch

    /// - Returns: true if handled (skip KeyboardKit default)
    private func handleTaigiSpecificAction(_ action: KeyboardAction) -> Bool {
        switch action {
        case .settings:
            openMainAppSettings()
            return false

        case let .character(char):
            return handleCharacterInput(char)

        case .space:
            return handleSpaceAction()

        case .primary(.return):
            return handleReturnAction()

        case .backspace:
            return handleBackspaceAction()

        case let .custom(name):
            handleCustomAction(name)
            return false

        default:
            return false
        }
    }

    // MARK: - KeyboardKit Override

    // KeyboardKit gesture entry: spacebar drag-end first, then release / repeatPress are dispatched to the
    // Taigi handler; anything unhandled falls through to super.
    override public func handle(_ gesture: Keyboard.Gesture, on action: KeyboardAction) {
        if action == .space, isSpacebarDragGestureEnding(gesture) {
            // A spacebar long-press moves the cursor instead of typing, so this gesture
            // must not emit a space — hand the teardown to KeyboardKit.
            // KeyboardKit 10.9 rebuilt `SpacebarDragGestureHandler` as closure-driven and
            // removed the public `currentDragTextPositionOffset` this branch once reset
            // (the issue-#545 workaround for a leaked drag offset that permanently killed
            // the spacebar). Whether KK still keeps equivalent private state is unknowable
            // (binary-only); drag-end behavior must be re-verified on device after any KK
            // upgrade.
            super.handle(gesture, on: action)
            return
        }

        guard gesture == .release else {
            if action == .backspace {
                // Allow backspace repeat-press gesture
                if gesture == .repeatPress {
                    TraceContext.with(TraceId.next()) {
                        logger.debug("[INPUT] fn=handle gesture=repeatPress action=\(String(describing: action))")
                        performInputEvent { _ = handleBackspaceAction() }
                    }
                }
                return
            }

            super.handle(gesture, on: action)
            return
        }

        if holdsReleaseForSpaceFlick(of: action) {
            return
        }
        performRelease(of: action)
    }

    /// One key release: the Taigi handler first, KeyboardKit for anything it leaves.
    private func performRelease(of action: KeyboardAction) {
        var handled = false
        TraceContext.with(TraceId.next()) {
            logger.debug("[INPUT] fn=handle gesture=release action=\(String(describing: action))")
            // Every release gets exactly one chance at the swap: the arm is
            // consumed here, before any dispatch — including the ones that
            // fall through to KeyboardKit below, which write to the document
            // without telling us. Only the auto-space paths put it back. The
            // event closes before autocomplete and before KeyboardKit's
            // fall-through, so both start with the host text written.
            performInputEvent {
                handled = handleTaigiSpecificAction(action)
                if Self.keepsAutoSpaceArm(action) {
                    retainAutoSpaceArm()
                }
            }
            if handled, !shouldSkipAutocomplete(for: action) {
                keyboardController?.performAutocomplete()
            }
        }
        if handled {
            return
        }
        super.handle(.release, on: action)
    }

    // MARK: - Space-bar Flick

    /// A touch on the space bar has moved like a flick: until `endSpaceFlick(isFlick:)` its space
    /// release is held back. A long press that begins meanwhile is untouched — the cursor drag's
    /// end never comes this way (`isSpacebarDragGestureEnding`).
    func beginSpaceFlick() {
        isSpaceFlickArmed = true
        hasHeldSpaceFlickRelease = false
        spaceFlickReleaseDeadline = nil
    }

    /// The armed touch ended. A flick types no space: the release is dropped, also when it is
    /// still on its way. Anything else (lifted too late, came back, a second finger) is the space
    /// bar's as always: a release already held back is typed now, a later one passes.
    func endSpaceFlick(isFlick: Bool) {
        guard isSpaceFlickArmed else { return }
        isSpaceFlickArmed = false
        let wasHeld = hasHeldSpaceFlickRelease
        hasHeldSpaceFlickRelease = false
        if isFlick {
            spaceFlickReleaseDeadline = wasHeld
                ? nil
                : ProcessInfo.processInfo.systemUptime + Self.spaceFlickReleaseWindow
        } else if wasHeld {
            performRelease(of: .space)
        }
    }

    /// The watcher is going away mid-touch: nothing is held back or typed any more.
    func cancelSpaceFlick() {
        isSpaceFlickArmed = false
        hasHeldSpaceFlickRelease = false
        spaceFlickReleaseDeadline = nil
    }

    /// A new touch went down: a release that arrives from here on is its own.
    func clearPendingSpaceFlickRelease() {
        spaceFlickReleaseDeadline = nil
    }

    /// Whether this release is the one KeyboardKit sends for the space-bar touch that is, or has
    /// just been, a flick.
    private func holdsReleaseForSpaceFlick(of action: KeyboardAction) -> Bool {
        guard action == .space else { return false }
        if isSpaceFlickArmed {
            hasHeldSpaceFlickRelease = true
            return true
        }
        guard let deadline = spaceFlickReleaseDeadline else { return false }
        spaceFlickReleaseDeadline = nil
        return ProcessInfo.processInfo.systemUptime <= deadline
    }

    /// Whether `action` writes nothing and moves no caret — shift, the layout-page keys (emoji page
    /// included) and the TPS ↻ key (it edits only the composition) — so the auto-space arm outlives it.
    /// CROSS-PLATFORM INVARIANT — mirrors Android `keepsAutoSpaceArm`.
    static func keepsAutoSpaceArm(_ action: KeyboardAction) -> Bool {
        switch action {
        case .shift, .keyboardType: true
        case let .character(char): char == CustomLayout.cycleKey
        default: false
        }
    }

    /// Whether `gesture` ends an active spacebar drag gesture — the long-press sequence
    /// that moves the input cursor, whether or not the finger actually moved.
    ///
    /// `keyboardContext.isSpacebarDragGestureActive` is KeyboardKit's own drag state.
    /// Observed on KK ≤ 10.4: `.longPress` sets it, and `.release` / `.end` clear it
    /// *inside* `super.handle`, so it must be read before dispatching to `super`. KK is
    /// binary-only since 10.9 — the timing is an observation to re-verify on device, not
    /// a documented contract. `.end` is checked as well because a cancelled gesture
    /// delivers `.end` without a preceding `.release`.
    private func isSpacebarDragGestureEnding(_ gesture: Keyboard.Gesture) -> Bool {
        switch gesture {
        case .release, .end:
            keyboardContext.isSpacebarDragGestureActive
        default:
            false
        }
    }

    /// Align with Android: skip autocomplete to preserve NextWord suggestions
    /// when not composing and pressing space (or the TPS ↻ key, which then does nothing) during NextWord.
    private func shouldSkipAutocomplete(for action: KeyboardAction) -> Bool {
        !composingManager.isComposing && (action == .space || action == .character(CustomLayout.cycleKey))
    }

    // KeyboardKit entry for a candidate tap: English mode replaces the word before the caret, Taigi mode takes our path.
    override public func handle(_ suggestion: AutocompleteSuggestion) {
        // A tap is an event like any key: consume the arm first, so a commit
        // that writes no auto space leaves none for the next punctuation key.
        // English mode: `writeEnglishPick`; the trailing space is ours, so it
        // obeys Auto-Space and arms the punctuation swap. KK's own auto-learn has
        // nothing to do here (`EnglishAutocompleteService` exposes an empty
        // engine collection); the strip refreshes as after a key release.
        // CROSS-PLATFORM INVARIANT — mirrors Android
        // CandidateClickHandler.handleEnglishCandidateClick.
        if settings.inputMode == .english {
            performInputEvent {
                Self.writeEnglishPick(suggestion.text, to: controllerContext.textDocumentProxy)
                appendAutoSpaceIfEarned(documentText: suggestion.text)
            }
            keyboardController?.performAutocomplete()
            return
        }
        // Taigi mode: custom handling
        TraceContext.with(TraceId.next()) {
            performInputEvent { handleSuggestionSelection(suggestion) }
        }
    }

    /// Writes an English pick over the word fragment before the caret, read
    /// at tap time (issue #826). Not `insertAutocompleteSuggestion`: since
    /// KeyboardKit 11 it deletes only the suggestion's `deleteBackwardsCount`,
    /// and a count fixed when the strip was built goes stale once Space
    /// leaves that strip on screen. After a space the fragment is empty, so
    /// the pick is inserted and nothing is deleted.
    static func writeEnglishPick(_ text: String, to proxy: UITextDocumentProxy) {
        proxy.replaceCurrentWordPreCursorPart(with: text)
    }

    override public func handle(_ action: KeyboardAction) {
        handle(.release, on: action)
    }

    /// FIXME: Workaround for KeyboardKit 10 auto-capitalization override.
    /// Part of 3-layer workaround — see KeyboardViewController.setupKeyboardCaseProtection() (Layer 2).
    /// 2026-08-28: removing all layers after migrating to `setupKeyboardKit(for:)`
    /// (KK 10.9.0) still produced sentence-initial uppercase on device with
    /// auto-cap OFF — the benchmark-extension result did not reproduce in this
    /// app, so the workaround stays. Do NOT remove again without a passing
    /// on-device dogfood of the standard path in THIS app.
    ///
    /// - Shift: always let super handle (preserves doubleTap → Caps Lock)
    /// - Other actions: only call super when auto-cap is on
    override public func tryChangeKeyboardCase(
        after gesture: Keyboard.Gesture,
        on action: KeyboardAction,
    ) {
        let beforeCase = keyboardContext.keyboardCase
        let isAutoCap = keyboardContext.settings.isAutocapitalizationEnabled

        logger.debug("[CASE][tryChange] gesture=\(String(describing: gesture)) action=\(String(describing: action)) before=\(String(describing: beforeCase)) isAutoCap=\(isAutoCap)")

        // Shift: always let super handle (preserves doubleTap → Caps Lock)
        if case .shift = action {
            super.tryChangeKeyboardCase(after: gesture, on: action)
            logger.debug("[CASE][tryChange] after shift: \(String(describing: keyboardContext.keyboardCase))")
            return
        }

        // Other actions: only call super when auto-cap is on
        if isAutoCap {
            super.tryChangeKeyboardCase(after: gesture, on: action)
            logger.debug("[CASE][tryChange] after autoCap: \(String(describing: keyboardContext.keyboardCase))")
        } else {
            logger.debug("[CASE][tryChange] skipped (autoCap=false)")
        }
    }
}

// MARK: - AutocompleteContextUpdater

extension ActionHandler: AutocompleteContextUpdater {
    /// Engine-side predictions arrive here and are mapped to KeyboardKit
    /// `AutocompleteSuggestion` values. This is the only place the
    /// engine's `RustEngineBridge.NextWordEnginePrediction` touches
    /// KeyboardKit types.
    func setNextWordPredictions(_ predictions: [RustEngineBridge.NextWordEnginePrediction]) {
        keyboardController?.state.autocompleteContext.suggestionsFromService =
            Self.predictionSuggestions(predictions)
    }

    /// NextWord prediction cells. Hanji with Romanization (§42): the engine lists a
    /// prediction with romanization as a Hanji row then a romanization row sharing
    /// its identity, deduped per script (`EnginePrediction.cell_script`), each a
    /// `singleScriptCell`. Every other display lists `.paired` rows, one
    /// dual-script suggestion each.
    // CROSS-PLATFORM INVARIANT — mirrors android/.../nextword/NextWordController.kt buildPredictionWords.
    // Drift causes silent divergence (one platform's Hanji with Romanization predictions render hanji-led).
    static func predictionSuggestions(
        _ predictions: [RustEngineBridge.NextWordEnginePrediction],
    ) -> [AutocompleteSuggestion] {
        predictions.map { prediction in
            let roman = romanization(of: prediction)
            switch prediction.cellScript {
            case .hanji, .roman:
                return singleScriptCell(
                    showingHanji: prediction.cellScript == .hanji,
                    hanji: prediction.hanji,
                    roman: roman.isEmpty ? nil : roman,
                    sidechannels: predictionIdentity(prediction),
                )
            case .paired, .UNRECOGNIZED:
                return AutocompleteSuggestion(
                    text: prediction.text,
                    title: prediction.text,
                    subtitle: prediction.subtitle,
                    additionalInfo: predictionIdentity(prediction),
                )
            }
        }
    }

    private static func predictionIdentity(
        _ prediction: RustEngineBridge.NextWordEnginePrediction,
    ) -> [String: String] {
        [
            "isNextWord": "true",
            "hanzi": prediction.hanji,
            // The stored spelling the tap is counted under and NextWord learns;
            // `hanzi` is the shown Hanji the document gets.
            "displayText": prediction.displayText,
            // R5 pair-key (#7): canonical-TL reading for the
            // `(hanji, canonicalTl)` usage the engine counts.
            // `prediction.tl` is the engine-side canonical TL (only
            // `text`/`subtitle` are mode-shaped), matching the
            // Continuous read key. Without it the freq write would
            // land in the legacy `tl == ""` bucket and 重/tāng could
            // inherit a count learned from 重/tîng.
            "canonicalTl": prediction.tl,
            // D1: the romanization the engine resolves the tap from — the
            // view swaps `text` / `subtitle` in swapped and TPS modes, so the
            // tap never reads them back. Empty for a Hanji-only prediction.
            "roman": romanization(of: prediction),
        ]
    }

    /// The romanization a prediction tap is resolved from: `text` when the engine
    /// shaped a subtitle, or when the prediction has no Hanji — Hàn-Lô lām's
    /// word written in romanization, a romanization-only prediction whose `text`
    /// the tap writes. Empty for a Hanji-only prediction.
    // CROSS-PLATFORM INVARIANT — mirrors android/.../nextword/NextWordController.kt predictionWord.
    static func romanization(of prediction: RustEngineBridge.NextWordEnginePrediction) -> String {
        prediction.subtitle != nil || prediction.hanji.isEmpty ? prediction.text : ""
    }

    func resetNextWordSuggestions() {
        keyboardController?.state.autocompleteContext.reset()
    }
}
