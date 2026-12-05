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
    ///
    /// The arm also keeps WHICH rule wrote the space (`AutoSpaceArm`), so the
    /// swap never has to work that out from the input mode of a later key:
    /// the mode may have changed in between (space-bar flick, toolbar).
    private var autoSpaceArm: AutoSpaceArm?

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
    private var autoSpaceArmAtEventStart: AutoSpaceArm?

    /// Uptime of the space the previous event's space press wrote, or nil. Not
    /// set by a space the keyboard adds itself (after a pick, a swiped word),
    /// which is no press: a double space after one replaces it together with
    /// its own first space (`insertSpaceOrDoubleSpacePeriod`). The
    /// first press after such a space writes nothing and is noted all the same
    /// (`shouldSwallowIdleSpace`). Event-scoped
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

    /// English auto-correction: the service that answers what Space writes in place of a typo
    /// (`applyEnglishAutocorrection`). Set while the English service is the active one.
    weak var englishAutocorrector: EnglishAutocompleteService?
    /// The correction the current event's Space made, or nil. Event-scoped like the arm: only a
    /// Backspace that comes right after it brings the typed word back.
    private var englishAutocorrection: EnglishWordEdit.Autocorrection?
    private var englishAutocorrectionAtEventStart: EnglishWordEdit.Autocorrection?
    /// Words whose correction the user took back: left as typed until the keyboard goes away.
    private var keptEnglishWords: Set<String> = []

    /// Swipe typing: the words the last swipe could also have meant, which the autocomplete
    /// services offer in the candidate strip (`ActionHandler+SwipeTyping`).
    let swipeAlternatives = SwipeAlternativesStore()

    /// Swipe typing: what the swipe that just ended wrote, with the arm of the space it was
    /// written after, or nil. Event-scoped like the arm: only a Backspace that comes right
    /// after the swipe takes the whole word back (`takeBackSwipedText`); any other key, pick
    /// or swipe in between clears it, and Backspace deletes one character as always.
    private var swipeTakeBack: SwipeTakeBack?
    private var swipeTakeBackAtEventStart: SwipeTakeBack?

    /// English: what the current event's Backspace did to the text before the caret, or nil.
    /// Cleared when an event begins, read once by `syncEnglishKeyboardCase`.
    private var englishBackspaceEdit: EnglishBackspaceEdit?

    /// The text before the caret around one English Backspace: as it stood, and as the
    /// Backspace left it.
    struct EnglishBackspaceEdit: Equatable {
        let before: String
        let after: String

        /// `count` characters deleted from the end of `text`, `inserted` written in their place.
        init(deleting count: Int, from text: String, inserting inserted: String = "") {
            before = text
            after = String(text.dropLast(max(count, 0))) + inserted
        }
    }

    private struct SwipeTakeBack {
        let text: SwipedText
        /// The arm to put back once the swipe is gone: the space now before the caret is the
        /// one that was there before the swipe, as much the keyboard's own as it was then.
        let armBefore: AutoSpaceArm?
    }

    /// Swipe typing: a touch has become a swipe across the letter keys
    /// (`SwipeTypingController`). KeyboardKit still tracks that touch as a press of its start
    /// key, so the character release it sends for the touch is swallowed, and long-press
    /// callouts stay away (`TaigiCallouts.isSwipeTypingActive`).
    private var isSwipeTypingActive = false
    /// The swipe's touch has had its character release swallowed already.
    private var hasSwallowedSwipeTypingRelease = false
    /// Uptime until which one character release is still swallowed after the swipe's finger
    /// lifted, or nil. KeyboardKit and the swipe recogniser see the same touch-up in no
    /// guaranteed order, and KeyboardKit sends no release at all for a finger lifted far from
    /// its key, so the swallow can neither wait for the release nor stay armed for long.
    private var swipeTypingReleaseDeadline: TimeInterval?
    private static let swipeTypingReleaseWindow: TimeInterval = 0.15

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
        autoSpaceArmAtEventStart = autoSpaceArm
        autoSpaceArm = nil
        let wasComposingAtEventStart = composingManager.isComposing
        plainSpaceUptimeAtEventStart = plainSpaceUptime
        plainSpaceUptime = nil
        englishAutocorrectionAtEventStart = englishAutocorrection
        englishAutocorrection = nil
        swipeTakeBackAtEventStart = swipeTakeBack
        swipeTakeBack = nil
        englishBackspaceEdit = nil
        hostText.beginEvent()
        defer {
            if !composingManager.isComposing {
                isCompositionAutoSpaceArmed = false
            } else if !wasComposingAtEventStart {
                isCompositionAutoSpaceArmed = autoSpaceArmAtEventStart != nil
            }
            // The held commit is the IME's own write: keep `textWillChange`
            // from reading it as a field switch, as the engine call did.
            composingManager.performAsSelfCommit { hostText.endEvent() }
        }
        body()
    }

    /// Emoji and symbol-panel picks: commit any live preedit together with
    /// the picked text (`INVARIANT_composing_external_insert_commits_preedit_atomically`).
    ///
    /// A punctuation mark picked from the symbol panel right after an auto
    /// space swaps with it as the same mark typed on a key does (`have ` +
    /// `？` → `have？`): the panel opens from the toolbar, which is no event, so
    /// the arm is still the one the auto space set.
    func insertExternalText(_ text: String) {
        performInputEvent {
            if !composingManager.isComposing, insertPunctuationOverOwnSpace(text) {
                // As the same mark typed on a key in a Taigi mode (`handleCharacterInput`).
                if settings.inputMode != .english {
                    nextWordController.clearDisplay()
                    if NextWordController.isContextCharacterOutsideComposition(text) {
                        nextWordController.noteCharacterTypedOutsideComposition(text)
                    }
                }
                return
            }
            composingManager.commitPreeditThenInsertExternal(text)
        }
    }

    /// Which rule wrote the armed space, fixed when the space is written.
    enum AutoSpaceArm: Equatable {
        /// After a Taigi commit, under Auto-Space or Annotate in Brackets
        /// (`isCandidateSpacingOn`): the swap asks that setting again.
        case candidateSpacing
        /// After an English pick or a swiped English word, written whatever
        /// the settings say (`writeEnglishPick`): so is its swap.
        case english
    }

    /// Arms after this handler has written an auto space the next attaching
    /// punctuation may swap with, under the input mode the space is written in.
    func armAutoSpaceSwap() {
        autoSpaceArm = settings.inputMode == .english ? .english : .candidateSpacing
    }

    /// Hands the arm this event consumed on to the next: for a key that writes
    /// nothing (`keepsAutoSpaceArm`): `Tâi-gí ` + 123 + `…` → `Tâi-gí…`; and for
    /// the swap's own re-inserted space, so `?!` chains keep swapping.
    /// CROSS-PLATFORM INVARIANT — mirrors Android `TaigiKeyboard.retainAutoSpaceArm`.
    func retainAutoSpaceArm() {
        autoSpaceArm = autoSpaceArmAtEventStart
    }

    /// True when the space in front of the caret is one this handler wrote and
    /// its rule still holds (`swapsOwnSpace`), enabling attaching-punctuation
    /// swaps and first-idle-Space swallowing. The provenance is the consumed
    /// arm, never the input mode now: a word swiped in English keeps its
    /// space's arm when the next key is typed in a Taigi mode.
    var isAutoSpaceSwapArmed: Bool {
        Self.swapsOwnSpace(armedBy: autoSpaceArmAtEventStart, isCandidateSpacingOn: isCandidateSpacingOn)
    }

    /// Whether the space an arm stands for may still be swapped or taken up.
    /// A Taigi commit's space asks the spacing settings live, so switching
    /// them off stops the swap; an English one asked no setting and asks none
    /// now. The arm is read first: it is nil for almost every keystroke, which
    /// keeps the App-Group defaults read off the common path.
    static func swapsOwnSpace(armedBy arm: AutoSpaceArm?, isCandidateSpacingOn: @autoclosure () -> Bool) -> Bool {
        switch arm {
        case nil: false
        case .english: true
        case .candidateSpacing: isCandidateSpacingOn()
        }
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
        autoSpaceArm = nil
        isCompositionAutoSpaceArmed = false
        plainSpaceUptime = nil
        englishAutocorrection = nil
        hostText.cancelDeferredWrite()
        swipeTakeBack = nil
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
                        syncEnglishKeyboardCase()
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
        if swallowsReleaseForSwipeTyping(of: action) {
            logger.debug("[SWIPE] swallowed release action=\(String(describing: action))")
            return
        }
        performRelease(of: action)
    }

    /// One key release: the Taigi handler first, KeyboardKit for anything it leaves.
    func performRelease(of action: KeyboardAction) {
        var handled = false
        // A key that writes moves the text on from the last swipe; the swipe paths set their
        // alternatives after their own releases.
        if !Self.keepsAutoSpaceArm(action) {
            swipeAlternatives.current = nil
        }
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
            if handled {
                syncEnglishKeyboardCase()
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

    // MARK: - Swipe Typing

    /// A touch became a swipe: from now until `endSwipeTyping(_:)` no key release types a
    /// character and no long-press callout opens.
    func beginSwipeTyping() {
        isSwipeTypingActive = true
        hasSwallowedSwipeTypingRelease = false
        swipeTypingReleaseDeadline = nil
        TaigiCallouts.isSwipeTypingActive = true
    }

    /// The swipe's finger lifted (or the swipe was abandoned, `.nothing`). Decoded words are
    /// written by `writeSwipedWords`; without a word list the letters of the keys passed are
    /// typed one by one through the same path as key taps.
    func endSwipeTyping(_ result: SwipeTypingResult) {
        isSwipeTypingActive = false
        TaigiCallouts.isSwipeTypingActive = false
        swipeTypingReleaseDeadline = hasSwallowedSwipeTypingRelease
            ? nil
            : ProcessInfo.processInfo.systemUptime + Self.swipeTypingReleaseWindow
        switch result {
        case .nothing:
            break
        case let .letters(letters):
            for letter in letters {
                performRelease(of: .character(letter))
            }
        case let .words(words):
            writeSwipedWords(words)
        }
    }

    /// A new touch went down: a release that arrives from here on is its own.
    func clearPendingSwipeTypingRelease() {
        swipeTypingReleaseDeadline = nil
    }

    /// Remembers what the swipe that is ending wrote, for the Backspace that may come next.
    /// Called inside the swipe's own event (English) or after its last one (Taigi).
    /// `keepsArmBefore`: the swipe wrote straight after the text that was there, so taking it
    /// back leaves that text's own space, if it had one, armed as it was.
    func noteSwipedText(_ text: SwipedText?, keepsArmBefore: Bool) {
        swipeTakeBack = text.map { text in
            SwipeTakeBack(text: text, armBefore: keepsArmBefore ? autoSpaceArmAtEventStart : nil)
        }
    }

    /// Backspace right after a swipe: the whole swipe goes, as on the system keyboard. English:
    /// the word with the spaces the swipe wrote around it, back to the text as it stood. Taigi:
    /// the swiped letters leave the pre-edit; letters typed before them stay. False when the
    /// previous event was no swipe, text is selected, or the text is no longer what the swipe
    /// left (the caret moved); Backspace then deletes as always.
    func takeBackSwipedText() -> Bool {
        guard let swiped = swipeTakeBackAtEventStart else { return false }
        // Once per event: a second delete of the same event is a plain one.
        swipeTakeBackAtEventStart = nil
        switch swiped.text {
        case .document:
            let proxy = controllerContext.textDocumentProxy
            let textBeforeCaret = proxy.documentContextBeforeInput
            guard !composingManager.isComposing, (proxy.selectedText ?? "").isEmpty,
                  let textBeforeCaret,
                  let count = swiped.text.documentDeleteCount(textBeforeCaret: textBeforeCaret)
            else { return false }
            for _ in 0 ..< count {
                hostText.deleteBackward()
            }
            autoSpaceArm = swiped.armBefore
            noteEnglishBackspaceEdit(EnglishBackspaceEdit(deleting: count, from: textBeforeCaret))
        case .preedit:
            guard composingManager.isComposing,
                  let count = swiped.text.preeditDeleteCount(rawInput: composingManager.rawInput)
            else { return false }
            for _ in 0 ..< count where composingManager.isComposing {
                composingManager.deleteBackward()
            }
        }
        logger.debug("[SWIPE] backspace took the swiped text back")
        return true
    }

    /// Whether this release is the one KeyboardKit sends for the touch that became a swipe —
    /// its start key, or a callout character should a callout have opened after all.
    private func swallowsReleaseForSwipeTyping(of action: KeyboardAction) -> Bool {
        guard case .character = action else { return false }
        if isSwipeTypingActive {
            hasSwallowedSwipeTypingRelease = true
            return true
        }
        guard let deadline = swipeTypingReleaseDeadline else { return false }
        swipeTypingReleaseDeadline = nil
        return ProcessInfo.processInfo.systemUptime <= deadline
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
    /// English has no engine NextWord: its strip is refreshed after a space, so that it holds the
    /// corrections of the word just finished and no longer its completions, or else the words
    /// likely to follow it (`EnglishNextWords`).
    private func shouldSkipAutocomplete(for action: KeyboardAction) -> Bool {
        guard !composingManager.isComposing else { return false }
        if action == .space {
            return settings.inputMode != .english
        }
        return action == .character(CustomLayout.cycleKey)
    }

    // KeyboardKit entry for a candidate tap: English mode replaces the word before the caret, Taigi mode takes our path.
    override public func handle(_ suggestion: AutocompleteSuggestion) {
        // A tap is an event like any key: consume the arm first, so a commit
        // that writes no auto space leaves none for the next punctuation key.
        // English mode: `writeEnglishPick`; the trailing space is the
        // keyboard's own, written whatever Auto-Space says (as the system
        // keyboard does after a pick), and arms the punctuation swap. KK's own
        // auto-learn has nothing to do here (`EnglishAutocompleteService`
        // exposes an empty engine collection); the strip refreshes as after a
        // key release.
        // Android (`CandidateClickHandler.handleEnglishCandidateClick`) still
        // replaces only up to the caret and spaces under Auto-Space alone.
        if settings.inputMode == .english {
            performInputEvent {
                let takesSpace = Self.writeEnglishPick(
                    suggestion.text,
                    madeFor: suggestion.additionalInfo[EnglishWordEdit.wordInfoKey],
                    after: suggestion.additionalInfo[EnglishWordEdit.previousWordInfoKey],
                    to: controllerContext.textDocumentProxy,
                )
                appendAutoSpace(ifEarned: takesSpace)
            }
            // A swipe alternative took the swiped word's place: the word is offered in turn.
            // Any other pick ends the swipe's alternatives.
            swipeAlternatives.current = swipeAlternatives.current?.picking(suggestion.text, anchor: suggestion.text)
            syncEnglishKeyboardCase()
            keyboardController?.performAutocomplete()
            return
        }
        // Taigi mode: a swipe alternative replaces the swiped letters in the pre-edit.
        if let pick = suggestion.additionalInfo[SwipeAlternatives.infoKey] {
            pickSwipeAlternative(pick)
            return
        }
        // Taigi mode: custom handling
        TraceContext.with(TraceId.next()) {
            performInputEvent { handleSuggestionSelection(suggestion) }
        }
    }

    /// Writes an English pick over the word before the caret, read at tap
    /// time (issue #826), and answers whether the pick takes a trailing space
    /// (`EnglishWordEdit.replacement`). The word is the one the strip was
    /// built for: after Space that is the word before the space, so the pick
    /// replaces it and keeps the space, where it used to be inserted as a
    /// second word (`teh ` + `the` → `teh the`). A pick whose word (`word`,
    /// carried by the suggestion) is no longer the one at the caret writes
    /// nothing: the strip is stale and the caller refreshes it. Not
    /// `insertAutocompleteSuggestion`: since KeyboardKit 11 it deletes only
    /// the suggestion's `deleteBackwardsCount`, fixed when the strip was built.
    /// A next word (`previousWord`, the word it was offered after;
    /// `EnglishNextWords`) replaces nothing: it is written after that word
    /// and its space (`EnglishWordEdit.nextWordInsertion`).
    @discardableResult
    static func writeEnglishPick(
        _ text: String,
        madeFor word: String?,
        after previousWord: String? = nil,
        to proxy: UITextDocumentProxy,
    ) -> Bool {
        let textBeforeCaret = proxy.documentContextBeforeInput
        let textAfterCaret = proxy.documentContextAfterInput
        let edit = if let previousWord {
            EnglishWordEdit.nextWordInsertion(
                pick: text,
                previousWord: previousWord,
                textBeforeCaret: textBeforeCaret,
                textAfterCaret: textAfterCaret,
            )
        } else {
            EnglishWordEdit.replacement(
                pick: text,
                expectedWord: word,
                textBeforeCaret: textBeforeCaret,
                textAfterCaret: textAfterCaret,
            )
        }
        guard let edit else {
            return false
        }
        for _ in 0 ..< edit.deleteCount {
            proxy.deleteBackward()
        }
        proxy.insertText(edit.insertText)
        return edit.appendsSpace
    }

    // MARK: - English Auto-correction

    /// Space in English, before the space is written: an obvious typo before the caret gives
    /// way to its correction (`teh` → `the`), as the system keyboard corrects on Space. Only
    /// with the setting on, in a field that has not turned auto-correction off, with nothing
    /// selected and the caret at the end of a word the user has not taken a correction back
    /// for. The service is asked now, for the word as it stands: the strip may lag behind.
    func applyEnglishAutocorrection() {
        guard settings.isEnglishAutocorrectEnabled, let service = englishAutocorrector else { return }
        let proxy = controllerContext.textDocumentProxy
        let isAllowed = Self.allowsEnglishAutocorrection(
            autocorrectionType: proxy.autocorrectionType,
            keyboardType: proxy.keyboardType,
        )
        guard isAllowed, (proxy.selectedText ?? "").isEmpty else { return }
        let word = EnglishWordEdit.wordFinishedBySpace(
            textBeforeCaret: proxy.documentContextBeforeInput,
            textAfterCaret: proxy.documentContextAfterInput,
        )
        guard let typed = word, !keptEnglishWords.contains(typed) else { return }
        guard let corrected = service.autocorrection(for: typed) else { return }
        for _ in 0 ..< typed.count {
            hostText.deleteBackward()
        }
        hostText.insert(corrected)
        englishAutocorrection = EnglishWordEdit.Autocorrection(typed: typed, corrected: corrected)
        logger.debug("[AUTOCORRECT] applied typedLength=\(typed.count) correctedLength=\(corrected.count)")
    }

    /// Backspace right after an auto-correction: the typed word comes back, with its space, and
    /// is left alone from then on. False when the previous event corrected nothing, or the text
    /// before the caret is no longer that correction; Backspace then deletes as always.
    func revertEnglishAutocorrection() -> Bool {
        guard let autocorrection = englishAutocorrectionAtEventStart else { return false }
        let textBeforeCaret = controllerContext.textDocumentProxy.documentContextBeforeInput
        guard let edit = EnglishWordEdit.revert(autocorrection, textBeforeCaret: textBeforeCaret) else { return false }
        for _ in 0 ..< edit.deleteCount {
            hostText.deleteBackward()
        }
        hostText.insert(edit.insertText)
        if let textBeforeCaret {
            noteEnglishBackspaceEdit(
                EnglishBackspaceEdit(deleting: edit.deleteCount, from: textBeforeCaret, inserting: edit.insertText),
            )
        }
        keptEnglishWords.insert(autocorrection.typed)
        logger.debug("[AUTOCORRECT] reverted")
        return true
    }

    /// Whether the field takes auto-correction: not one that turned it off (user names,
    /// passwords, code), nor one typed for an address or a number.
    static func allowsEnglishAutocorrection(
        autocorrectionType: UITextAutocorrectionType?,
        keyboardType: UIKeyboardType?,
    ) -> Bool {
        guard autocorrectionType != .no else { return false }
        switch keyboardType ?? .default {
        case .URL, .emailAddress, .namePhonePad, .numberPad, .phonePad, .decimalPad, .asciiCapableNumberPad,
             .numbersAndPunctuation:
            return false
        default:
            return true
        }
    }

    // MARK: - English Auto-capitalization

    /// English, after an event of the keyboard's own that wrote to the document (a key, a
    /// swiped word, a pick): Shift follows the text now before the caret, so the next letter or
    /// swipe starts a sentence with a capital and nothing else does. These events never reach
    /// KeyboardKit's `tryChangeKeyboardCase`, and the host's text-change callback, the only
    /// other thing that sets the case, comes after the next key of a fast typist, or not at
    /// all. Auto-capitalisation off and Caps Lock are left alone.
    /// The English service is told the same, for the next words it offers
    /// (`EnglishAutocompleteService.setNextWordStartsCapitalized`): it reads
    /// neither the field nor the keyboard case off the main thread.
    func syncEnglishKeyboardCase() {
        let backspaceEdit = englishBackspaceEdit
        englishBackspaceEdit = nil
        guard settings.inputMode == .english else { return }
        var startsCapitalized = false
        defer { englishAutocorrector?.setNextWordStartsCapitalized(startsCapitalized) }
        guard keyboardContext.settings.isAutocapitalizationEnabled,
              keyboardContext.keyboardCase != .capsLocked
        else { return }
        let proxy = controllerContext.textDocumentProxy
        // A host that reports no text (an empty field, or one that never tells) is left to
        // KeyboardKit: "no text" must not capitalise every letter there. After a Backspace
        // the text it left is known (`englishTextBeforeCaret`).
        guard let textBeforeCaret = Self.englishTextBeforeCaret(
            reported: proxy.documentContextBeforeInput,
            after: backspaceEdit,
        ) else { return }
        startsCapitalized = Self.englishStartsCapitalized(
            textBeforeCaret: textBeforeCaret,
            autocapitalizationType: proxy.autocapitalizationType,
        )
        let wanted: Keyboard.KeyboardCase = startsCapitalized ? .uppercased : .lowercased
        if keyboardContext.keyboardCase != wanted {
            keyboardContext.keyboardCase = wanted
            logger.debug("[AUTOCAP][SYNC] english keyboardCase=\(String(describing: wanted))")
        }
    }

    /// English Backspace (one character, a swiped word taken back, an auto-correction taken
    /// back): the text it left, for the case to follow (`syncEnglishKeyboardCase`).
    func noteEnglishBackspaceEdit(_ edit: EnglishBackspaceEdit) {
        guard settings.inputMode == .english else { return }
        englishBackspaceEdit = edit
    }

    /// The text before the caret the English case is read from after an event. The host's
    /// report, unless the event was a Backspace whose edit is known: right after the deletes a
    /// host may still report the text as it stood before them, or nothing at all once the
    /// field is empty, so the case would stay as the deleted word left it (lower case at the
    /// start of the text). Then the text the Backspace left is used.
    static func englishTextBeforeCaret(reported: String?, after backspace: EnglishBackspaceEdit?) -> String? {
        guard let backspace else { return reported }
        guard let reported, reported != backspace.before else { return backspace.after }
        return reported
    }

    /// Whether the next English letter is a capital, as the system keyboard decides it from the
    /// text before the caret and the field's capitalisation (sentences when it names none):
    /// - sentences: at the start of the text or of a line, and after `.`, `!` or `?` (and any
    ///   closing quote or bracket) followed by whitespace;
    /// - words: at the start of the text and after whitespace;
    /// - all characters: always; none: never.
    static func englishStartsCapitalized(
        textBeforeCaret: String?,
        autocapitalizationType: UITextAutocapitalizationType?,
    ) -> Bool {
        let text = textBeforeCaret ?? ""
        switch autocapitalizationType ?? .sentences {
        case .none:
            return false
        case .allCharacters:
            return true
        case .words:
            return text.last?.isWhitespace ?? true
        case .sentences:
            return startsSentence(after: text)
        @unknown default:
            return startsSentence(after: text)
        }
    }

    private static func startsSentence(after text: String) -> Bool {
        guard let last = text.last else { return true }
        guard last.isWhitespace else { return false }
        var rest = Substring(text)
        while let character = rest.last, character.isWhitespace {
            if character.isNewline {
                return true
            }
            rest.removeLast()
        }
        while let character = rest.last, "\"')]}\u{201D}\u{2019}".contains(character) {
            rest.removeLast()
        }
        guard let end = rest.last else { return true }
        return ".!?".contains(end)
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
