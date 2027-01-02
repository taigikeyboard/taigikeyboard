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

    /// Tracks engine `idle_arm` space state (`RomanSpace` / `BracketSpace`)
    /// so idle keys only call `ResolveIdleKey` when armed (roadmap D9).
    var engineSpaceArmed = false

    /// Tracks engine `idle_arm == BareHanji` for `defer` disarming.
    var engineBareHanjiArmed = false

    // Only the immediately following input event may undo a candidate pair.
    var candidatePair: GridPair?
    private(set) var previousCandidatePair: GridPair?

    /// Tracks an auto-space written by an English-mode suggestion pick or
    /// punctuation swap (D13); `engine/composing` has no `RecordExternalCommit`
    /// arming `RomanSpace`.
    var englishAutoSpaceArmed = false

    /// True when any idle auto-space or bare-Hanji provenance arm is live.
    var hasAnyAutoSpaceArm: Bool {
        engineSpaceArmed || engineBareHanjiArmed || englishAutoSpaceArmed
    }

    /// Whether the active composition inherited an armed auto-space whose
    /// caret anchor matched the host document when composing began.
    var compositionCaretMatchesArm = false

    /// Event-start snapshots consumed in `performInputEvent`.
    var wasEngineSpaceArmedAtEventStart = false
    var wasEnglishAutoSpaceArmedAtEventStart = false
    var didUpdateEngineAutoSpaceInEvent = false

    /// Uptime of the plain space the previous event wrote, or nil. Event-scoped
    /// like the arm: any other key or candidate tap in between clears it, so
    /// `Space → Backspace → Space` never reads as a double space.
    private var plainSpaceUptime: TimeInterval?
    private var plainSpaceUptimeAtEventStart: TimeInterval?
    private var plainSpaceWasOwnNbsp = false
    private(set) var plainSpaceWasOwnNbspAtEventStart = false

    /// Space-bar flick: KeyboardKit still tracks a flick as a press of the space bar, so the
    /// release it sends is held back while the touch may be a flick (`SpaceFlickController`).
    private var spaceFlickGate = SpaceFlickReleaseGate()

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
        wasEngineSpaceArmedAtEventStart = engineSpaceArmed
        engineSpaceArmed = false
        wasEnglishAutoSpaceArmedAtEventStart = englishAutoSpaceArmed
        englishAutoSpaceArmed = false
        didUpdateEngineAutoSpaceInEvent = false
        let wasComposingAtEventStart = composingManager.isComposing
        plainSpaceUptimeAtEventStart = plainSpaceUptime
        plainSpaceUptime = nil
        plainSpaceWasOwnNbspAtEventStart = plainSpaceWasOwnNbsp
        plainSpaceWasOwnNbsp = false
        previousCandidatePair = candidatePair
        candidatePair = nil
        hostText.beginEvent()
        defer {
            previousCandidatePair = nil
            if !composingManager.isComposing {
                compositionCaretMatchesArm = false
                if wasComposingAtEventStart, !didUpdateEngineAutoSpaceInEvent {
                    // Composition exited without an explicit commit verdict (e.g. Backspace-abort
                    // to Idle). Engine `abort_to_idle` clears RomanSpace/BracketSpace and preserves
                    // BareHanji; keep the mirror aligned without calling `disarmAutoSpace()`.
                    if !engineBareHanjiArmed {
                        hostText.clearArmedCaretAnchor()
                    }
                } else if wasEngineSpaceArmedAtEventStart || engineBareHanjiArmed,
                          !engineSpaceArmed,
                          !didUpdateEngineAutoSpaceInEvent
                {
                    composingManager.disarmAutoSpace()
                    engineBareHanjiArmed = false
                    hostText.clearArmedCaretAnchor()
                }
            } else if !wasComposingAtEventStart {
                compositionCaretMatchesArm =
                    wasEngineSpaceArmedAtEventStart && hostText.matchesArmedCaretAnchor()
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
        performInputEvent {
            let hostCursor = composingManager.isComposing
                ? hostText.cursorContext(caretMatchesArm: compositionCaretMatchesArm)
                : nil
            let outcome = composingManager.commitPreeditThenInsertExternal(text, hostCursor: hostCursor)
            requestSwallowPrecedingSpaceIfNeeded(for: outcome)
            if case let .finalized(_, _, _, _, nextArm) = outcome {
                applyEngineArm(nextArm, fromMarkedCommit: true)
            } else {
                applyEngineArm(.autoSpaceArmNone, fromMarkedCommit: false)
            }
        }
    }

    /// Applies the engine's returned `AutoSpaceArmKind` and updates the host caret anchor.
    func applyEngineArm(
        _ nextArm: Taigi_Engine_AutoSpaceArmKind,
        fromMarkedCommit: Bool,
        preBefore: String? = nil,
        written: String = "",
        after: String? = nil,
    ) {
        didUpdateEngineAutoSpaceInEvent = true
        switch nextArm {
        case .autoSpaceArmRomanSpace:
            engineSpaceArmed = true
            engineBareHanjiArmed = false
            if fromMarkedCommit {
                hostText.armCaretAnchorOnEndEvent()
            } else {
                hostText.snapshotArmedCaretAnchor(
                    preWriteBefore: preBefore ?? "",
                    writtenText: written,
                    after: after,
                )
            }
        case .autoSpaceArmBracketSpace:
            engineSpaceArmed = true
            engineBareHanjiArmed = false
            if fromMarkedCommit {
                hostText.armCaretAnchorOnEndEvent()
            } else {
                hostText.snapshotArmedCaretAnchor(
                    preWriteBefore: preBefore ?? "",
                    writtenText: written,
                    after: after,
                )
            }
        case .autoSpaceArmBareHanji:
            engineSpaceArmed = false
            engineBareHanjiArmed = true
            if fromMarkedCommit {
                hostText.armCaretAnchorOnEndEvent()
            } else {
                hostText.snapshotArmedCaretAnchor(
                    preWriteBefore: preBefore ?? "",
                    writtenText: written,
                    after: after,
                )
            }
        case .autoSpaceArmNone, .UNRECOGNIZED:
            engineSpaceArmed = false
            engineBareHanjiArmed = false
            hostText.clearArmedCaretAnchor()
        }
    }

    /// Clears all host arms and disarms the engine's 2-slot provenance FSM.
    func disarmAutoSpace() {
        engineSpaceArmed = false
        engineBareHanjiArmed = false
        englishAutoSpaceArmed = false
        compositionCaretMatchesArm = false
        hostText.clearArmedCaretAnchor()
        composingManager.disarmAutoSpace()
    }

    /// Syncs the engine after committing a composition followed by a literal (e.g. GoodTaigi shortcut).
    func recordExternalCommitAfterComposition(_: String) {
        composingManager.disarmAutoSpace()
        didUpdateEngineAutoSpaceInEvent = true
        engineSpaceArmed = false
        engineBareHanjiArmed = false
        hostText.clearArmedCaretAnchor()
    }

    /// Hands the arm this event consumed on to the next, for a key that writes
    /// nothing (`keepsAutoSpaceArm`): `Tâi-gí ` + 123 + `…` → `Tâi-gí…`.
    /// CROSS-PLATFORM INVARIANT — mirrors Android `TaigiKeyboard.retainAutoSpaceArm`.
    func retainAutoSpaceArm() {
        engineSpaceArmed = wasEngineSpaceArmedAtEventStart
        englishAutoSpaceArmed = wasEnglishAutoSpaceArmedAtEventStart
        didUpdateEngineAutoSpaceInEvent = true
    }

    /// Requests a pre-commit space swallow on `hostText` when the engine verdict approved it.
    func requestSwallowPrecedingSpaceIfNeeded(for outcome: RustEngineBridge.ContinuousCommitOutcome) {
        if case let .finalized(_, swallowsPrecedingAutoSpace, _, _, _) = outcome,
           swallowsPrecedingAutoSpace
        {
            hostText.requestSwallowPrecedingSpace()
        }
    }

    /// Commits the composition via `composingManager` with the current host cursor context
    /// and requests a preceding auto-space swallow when the engine verdict approves it.
    @discardableResult
    func commitCompositionWithLeadingHyphenSwallow() -> RustEngineBridge.ContinuousCommitOutcome {
        let hostCursor = hostText.cursorContext(caretMatchesArm: compositionCaretMatchesArm)
        let outcome = composingManager.commitComposition(hostCursor: hostCursor)
        requestSwallowPrecedingSpaceIfNeeded(for: outcome)
        return outcome
    }

    /// Commits the composition for a caller that writes NO trailing auto-space (e.g. action Return,
    /// Space-flick mode switch, GoodTaigi "direct"), keeping the engine's `idle_arm` in sync.
    @discardableResult
    func commitCompositionWithoutTrailingSpace() -> RustEngineBridge.ContinuousCommitOutcome {
        let outcome = commitCompositionWithLeadingHyphenSwallow()
        if case let .finalized(_, _, _, appendsTrailingSpace, nextArm) = outcome {
            if appendsTrailingSpace {
                composingManager.disarmAutoSpace()
                applyEngineArm(.autoSpaceArmNone, fromMarkedCommit: true)
            } else {
                applyEngineArm(nextArm, fromMarkedCommit: true)
            }
        }
        return outcome
    }

    /// Forgets any armed space and plain-space mark — a new field's document is not ours to rewrite.
    // CROSS-PLATFORM INVARIANT — mirrors Android TaigiKeyboard.clearSpaceMarks.
    func clearSpaceMarks() {
        engineSpaceArmed = false
        engineBareHanjiArmed = false
        englishAutoSpaceArmed = false
        compositionCaretMatchesArm = false
        plainSpaceUptime = nil
        plainSpaceWasOwnNbsp = false
        candidatePair = nil
        previousCandidatePair = nil
        hostText.cancelDeferredWrite()
        composingManager.disarmAutoSpace()
    }

    /// Marks this event as a plain space press — either writing a literal space
    /// or swallowing the first idle Space against an armed auto-space, so a
    /// rapid second Space stays eligible for double-space-to-period.
    func notePlainSpace(wasOwnNbsp: Bool = false) {
        plainSpaceUptime = ProcessInfo.processInfo.systemUptime
        plainSpaceWasOwnNbsp = wasOwnNbsp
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
            disarmAutoSpace()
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
            // On press, as KeyboardKit's own page keys: `123` turns the page on press and leaves `ABC` under the
            // finger, so a release on `ABC` may belong to `123`.
            if gesture == .press, action == .goodTaigiEnglish {
                performInputEvent {
                    showLetters(of: .english)
                    retainAutoSpaceArm()
                }
            }
            return
        }

        if holdsReleaseForSpaceFlick(of: action) {
            return
        }
        performRelease(of: action)
    }

    /// KeyboardKit gives a custom action no click and no haptic; `台` and `ABC` of the GoodTaigi grid have those of
    /// the other page keys.
    override public func tryTriggerFeedback(for gesture: Keyboard.Gesture, on action: KeyboardAction) {
        super.tryTriggerFeedback(for: gesture, on: action.isGoodTaigiSwitch ? .keyboardType(.alphabetic) : action)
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
        spaceFlickGate.begin()
    }

    /// The armed touch ended. A flick types no space: the release is dropped, also when it is
    /// still on its way. Anything else (lifted too late, came back, a second finger) is the space
    /// bar's as always: a release already held back is typed now, a later one passes.
    func endSpaceFlick(isFlick: Bool) {
        if spaceFlickGate.end(isFlick: isFlick) {
            performRelease(of: .space)
        }
    }

    /// The watcher is going away mid-touch, or missed its end: nothing is held back or typed any more.
    func cancelSpaceFlick() {
        spaceFlickGate.cancel()
    }

    /// A new touch went down: a release that arrives from here on is its own.
    func clearPendingSpaceFlickRelease() {
        spaceFlickGate.clearLateRelease()
    }

    /// A flick made while composing: the composition is committed as it stands — no space, no
    /// TPS syllable boundary — before the mode switch, which would drop it (`syncSettings()`).
    func commitCompositionForSpaceFlick() {
        guard composingManager.isComposing else { return }
        performInputEvent {
            commitCompositionWithoutTrailingSpace()
            // As after a Space commit: the switch leaves Taigi, so no next-word row follows.
            nextWordController.clearDisplay()
        }
    }

    /// Whether this release is the one KeyboardKit sends for the space-bar touch that is, or has
    /// just been, a flick.
    private func holdsReleaseForSpaceFlick(of action: KeyboardAction) -> Bool {
        guard action == .space else { return false }
        return spaceFlickGate.holdsRelease()
    }

    /// Whether `action` writes nothing and moves no caret — shift, the layout-page keys (emoji page
    /// included), the `文/A` script-swap key and the TPS ↻ key (it edits only the composition) — so
    /// the auto-space arm outlives it.
    /// CROSS-PLATFORM INVARIANT — mirrors Android `keepsAutoSpaceArm`.
    static func keepsAutoSpaceArm(_ action: KeyboardAction) -> Bool {
        switch action {
        case .shift, .keyboardType, .custom("translate"), .goodTaigi, .goodTaigiEnglish: true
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
                let proxy = controllerContext.textDocumentProxy
                let docBefore = proxy.documentContextBeforeInput ?? ""
                let docAfter = proxy.documentContextAfterInput
                let hasSelection = !(proxy.selectedText ?? "").isEmpty
                let currentWord = proxy.currentWordPreCursorPart ?? ""
                let prefixBeforeCurrentWord = docBefore.hasSuffix(currentWord)
                    ? String(docBefore.dropLast(currentWord.count))
                    : docBefore
                let charAfter = hasSelection ? "" : (docAfter?.first.map(String.init) ?? "")
                var textToWrite = suggestion.text
                if settings.isAutoSpaceEnabled, settings.isHanLoAutoSpaceEnabled {
                    let cursor = HostTextWriter.makeCursorContext(
                        hasSelection: hasSelection,
                        before: prefixBeforeCurrentWord,
                        after: charAfter,
                        caretMatchesArm: false,
                    )
                    let res = composingManager.resolveIdleKey(
                        text: suggestion.text,
                        isBareSpace: false,
                        isExternalText: true,
                        hostCursor: cursor,
                    )
                    didUpdateEngineAutoSpaceInEvent = true
                    if res.action == .idleAutoSpacePrependLeadingSpaceToText {
                        textToWrite = res.replacementText
                    }
                    engineBareHanjiArmed = res.nextArm == .autoSpaceArmBareHanji
                } else if wasEngineSpaceArmedAtEventStart || engineBareHanjiArmed {
                    composingManager.disarmAutoSpace()
                    engineBareHanjiArmed = false
                    didUpdateEngineAutoSpaceInEvent = true
                }
                Self.writeEnglishPick(textToWrite, to: proxy)
                let shouldAppend = Self.shouldAppendAutoSpace(
                    isAutoSpaceEnabled: settings.isAutoSpaceEnabled,
                    documentText: suggestion.text,
                ) && !Self.charAfterSuppressesTrailingSpace(charAfter)
                if shouldAppend {
                    hostText.insert(" ")
                    englishAutoSpaceArmed = true
                    hostText.snapshotArmedCaretAnchor(
                        preWriteBefore: prefixBeforeCurrentWord,
                        writtenText: textToWrite + " ",
                        after: docAfter,
                    )
                } else {
                    hostText.clearArmedCaretAnchor()
                }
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
