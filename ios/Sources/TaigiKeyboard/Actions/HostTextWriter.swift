// Single writer of the keyboard's own host text: the marked composition, commits, literal inserts and deletes.

import UIKit

/// The keyboard's own proxy writes go through here (KeyboardKit's
/// fall-through actions, which run after an event has finished, and the
/// UIResponder text-input overrides still write directly). Two host
/// behaviours shape it (issue #352, `behavioral-invariants.md`
/// `INVARIANT_composing_host_commit_one_write_per_event`):
///
/// - A commit over the marked region uses Apple's documented flow — replace
///   the marked text, then `unmarkText()` — never `insertText`: Flutter
///   before flutter/flutter#191062 inserts at the caret and keeps the marked
///   text as committed text.
/// - Observed on iOS 27 (not documented by Apple): the proxy calls made in one
///   main-thread turn reach the host merged — all inserted text, then only the
///   last `setMarkedText`, then the unmark. So inside an input event the
///   commit is held, the literals written after it are appended to it, and
///   `endEvent()` writes the whole thing as one marked replacement.
final class HostTextWriter {
    /// How long after a commit the host's `textDidChange` echo of it is
    /// expected. Observed ~50–70 ms on the iOS 27 simulator.
    static let commitEchoWindow: TimeInterval = 0.5

    private let proxy: () -> UITextDocumentProxy
    private let now: () -> TimeInterval
    private let performAsSelfCommit: (@escaping () -> Void) -> Void
    private let schedule: (@escaping () -> Void) -> Void
    private let logger = DebugLogger(category: "HostTextWriter")

    /// A stale `true` only turns the next commit into replace-and-unmark at
    /// the caret (or over the selection), which inserts the same text; a stale
    /// `false` brings #352 back. So only the writer's own calls clear it — a
    /// field switch does not: the engine's generation bump already drops the
    /// old composition, and the field-switch detector is not trusted to fire
    /// only on switches.
    private(set) var hasMarkedText = false

    /// True when this field currently owns a live marked region (as opposed to
    /// `hasMarkedText` staying `true` across field switches for Flutter #352).
    var hasActiveMarkedRegion: Bool {
        hasMarkedText && textBeforeMarkedText != nil
    }

    private(set) var isInEvent = false

    /// The commit made over the marked region during the current event, plus
    /// every literal written after it. The marked region stays on screen
    /// until `endEvent()` replaces it with this text.
    private var pendingCommit: String?

    /// The held commit ends in a pair of marks (`insertPair(_:)`): the caret goes back between them.
    private var heldCommitEndsInPair = false

    /// Set when the pending commit should swallow the preceding auto-inserted
    /// space before writing `pendingCommit` (leading-hyphen commit, §23).
    private var pendingCommitSwallowsPrecedingSpace = false
    /// Captured at `requestSwallowPrecedingSpace()` before `applyEngineArm(.autoSpaceArmNone)`
    /// clears `armedCaretAnchor` ahead of `endEvent()`.
    private var pendingCommitAllowsOwnNbsp = false

    /// Turn 2 of a two-turn write: a swallow commit (`setMarkedText("") + unmarkText()` in
    /// Turn 1, then `deleteBackward() + insertText(text)` on the next main-thread
    /// turn so UIKit/Compose hosts apply unmark before backward deletion), or the caret
    /// move of a pair written with a commit (`insertPair(_:)`).
    private var deferredWrite: (() -> Void)?

    /// Bounded pre/post context captured at the end of an armed auto-space write
    /// so touch-caret moves inside the same field can be detected even when
    /// `textDidChange` does not fire.
    private static let anchorWindowChars = 32
    private var armedCaretAnchor: (beforeTail: String, strippedBeforeTail: String?, afterHead: String, expectsTrailingSpace: Bool)?
    private var shouldArmCaretAnchorOnEndEvent = false

    /// Last marked region and UTF-16 caret written via `update(_:caret:)`.
    private var lastMarkedText: String = ""
    private var lastCaretUTF16: Int = 0

    var hasDeferredWrite: Bool {
        deferredWrite != nil
    }

    /// The text before the caret when the current marked region was first
    /// written — the baseline the commit's echo is checked against.
    private var textBeforeMarkedText: String?

    /// What the host should report right after the last marked replacement,
    /// until one text-change callback has been checked against it.
    private var expectedEcho: (
        textBeforeCaret: String,
        strippedTextBeforeCaret: String?,
        textAfterCaret: String?,
        commit: String,
        writtenAt: TimeInterval,
    )?

    init(
        proxy: @escaping () -> UITextDocumentProxy,
        now: @escaping () -> TimeInterval = { ProcessInfo.processInfo.systemUptime },
        performAsSelfCommit: @escaping (@escaping () -> Void) -> Void = { $0() },
        schedule: @escaping (@escaping () -> Void) -> Void = { DispatchQueue.main.async(execute: $0) },
    ) {
        self.proxy = proxy
        self.now = now
        self.performAsSelfCommit = performAsSelfCommit
        self.schedule = schedule
    }

    // MARK: - Event scope

    func beginEvent() {
        flushDeferredWrite()
        isInEvent = true
    }

    /// Marks the active event's pending commit as eligible to swallow a
    /// preceding auto-inserted space in `endEvent()`.
    func requestSwallowPrecedingSpace() {
        guard pendingCommit != nil else { return }
        pendingCommitSwallowsPrecedingSpace = true
        pendingCommitAllowsOwnNbsp = (armedCaretAnchor?.expectsTrailingSpace == true)
    }

    /// Executes any queued Turn 2 write synchronously under
    /// `performAsSelfCommit`, before another keystroke or write lands.
    func flushDeferredWrite() {
        guard let write = deferredWrite else { return }
        deferredWrite = nil
        performAsSelfCommit(write)
    }

    /// Requests snapshotting the armed caret anchor once `endEvent()` writes the held commit.
    func armCaretAnchorOnEndEvent() {
        guard pendingCommit != nil else { return }
        shouldArmCaretAnchorOnEndEvent = true
    }

    /// Captures the bounded text immediately before and after an idle auto-space write.
    func snapshotArmedCaretAnchor(preWriteBefore: String, writtenText: String, after: String?) {
        let strippedBeforeTail: String? = preWriteBefore.hasSuffix("\u{FEFF}")
            ? String((String(preWriteBefore.dropLast()) + writtenText).suffix(Self.anchorWindowChars))
            : nil
        armedCaretAnchor = (
            beforeTail: String((preWriteBefore + writtenText).suffix(Self.anchorWindowChars)),
            strippedBeforeTail: strippedBeforeTail,
            afterHead: String((after ?? "").prefix(Self.anchorWindowChars)),
            expectsTrailingSpace: writtenText.hasSuffix(" "),
        )
    }

    func clearArmedCaretAnchor() {
        armedCaretAnchor = nil
        shouldArmCaretAnchorOnEndEvent = false
    }

    static func isSpaceOrOwnNbsp(_ ch: Character?) -> Bool {
        ch == " " || ch == "\u{00A0}"
    }

    /// Whether `actual` is the `expected` text before the caret, read from the
    /// same or another starting point. The proxy reports only a stretch of the
    /// document, and near a line or sentence end that stretch starts somewhere
    /// else after a commit (observed on iOS 27: `焦\n焦` read back as `焦`, or
    /// with earlier lines added). So the shorter text must end the longer one,
    /// and the whole `commit` must be in `actual`. A repeated word is ambiguous:
    /// `焦` after `焦焦` could also be a deletion, and reads as the same text.
    static func isSameTextBeforeCaret(_ actual: String, _ expected: String, commit: String) -> Bool {
        hasSuffixOrOwnTrailingNbsp(actual, expected)
            || (hasSuffixOrOwnTrailingNbsp(actual, commit) && isSuffixOrOwnTrailingNbsp(actual, of: expected))
    }

    private static func isSuffixOrOwnTrailingNbsp(_ actual: String, of expected: String) -> Bool {
        if expected.hasSuffix(actual) {
            return true
        }
        return expected.hasSuffix(" ")
            && actual.hasSuffix("\u{00A0}")
            && expected.dropLast().hasSuffix(actual.dropLast())
    }

    static func hasSuffixOrOwnTrailingNbsp(_ actual: String, _ expected: String) -> Bool {
        if actual.hasSuffix(expected) {
            return true
        }
        return expected.hasSuffix(" ")
            && actual.hasSuffix("\u{00A0}")
            && actual.dropLast().hasSuffix(expected.dropLast())
    }

    /// True when the live proxy reports a collapsed caret matching the last armed auto-space write.
    func matchesArmedCaretAnchor() -> Bool {
        guard let anchor = armedCaretAnchor else { return false }
        let proxy = proxy()
        guard (proxy.selectedText ?? "").isEmpty else { return false }
        let before = textBeforeMarkedText ?? proxy.documentContextBeforeInput ?? ""
        let after = effectiveAfterText() ?? ""
        let beforeMatches: Bool = if Self.hasSuffixOrOwnTrailingNbsp(before, anchor.beforeTail) {
            true
        } else if let stripped = anchor.strippedBeforeTail,
                  Self.hasSuffixOrOwnTrailingNbsp(before, stripped),
                  stripped.count >= Self.anchorWindowChars
                  || !Self.hasSuffixOrOwnTrailingNbsp(before, "\u{FEFF}" + stripped)
        {
            true
        } else {
            false
        }
        let afterMatches = anchor.afterHead.isEmpty ? after.isEmpty : after.hasPrefix(anchor.afterHead)
        return beforeMatches && afterMatches
    }

    /// Builds a 1-grapheme `HostCursorContext` from raw proxy strings (D6, D10).
    /// Swift `Character` keeps combining marks (`o\u{0358}`) and supplementary-plane
    /// Hanji (`𣍐`) intact.
    static func makeCursorContext(
        hasSelection: Bool,
        before: String?,
        after: String?,
        caretMatchesArm: Bool,
        canDeleteSurrounding: Bool = true,
    ) -> RustEngineBridge.HostCursorContext {
        if hasSelection {
            return .selection
        }
        let charBefore = before?.last.map(String.init) ?? ""
        let charAfter = after?.first.map(String.init) ?? ""
        return .available(
            caretMatchesArm: caretMatchesArm,
            charBefore: charBefore,
            charAfter: charAfter,
            canDeleteSurrounding: canDeleteSurrounding,
        )
    }

    func cursorContext(caretMatchesArm: Bool) -> RustEngineBridge.HostCursorContext {
        let proxy = proxy()
        let hasSelection = !(proxy.selectedText ?? "").isEmpty
        let rawBefore = textBeforeMarkedText ?? proxy.documentContextBeforeInput
        let before: String? = if caretMatchesArm,
                                 armedCaretAnchor?.expectsTrailingSpace == true,
                                 rawBefore?.last == "\u{00A0}"
        {
            rawBefore.map { String($0.dropLast()) + " " }
        } else {
            rawBefore
        }
        return Self.makeCursorContext(
            hasSelection: hasSelection,
            before: before,
            after: effectiveAfterText(),
            caretMatchesArm: caretMatchesArm,
        )
    }

    /// Drops any queued Turn 2 write without running it (e.g. when
    /// switching input fields before the next run-loop turn fires).
    func cancelDeferredWrite() {
        deferredWrite = nil
        pendingCommitAllowsOwnNbsp = false
        textBeforeMarkedText = nil
        lastMarkedText = ""
        lastCaretUTF16 = 0
        expectedEcho = nil
        clearArmedCaretAnchor()
    }

    /// Writes the held commit, if any, as one marked replacement — or splits
    /// into two turns when swallowing a preceding auto-inserted space.
    func endEvent() {
        isInEvent = false
        let shouldSwallow = pendingCommitSwallowsPrecedingSpace
        pendingCommitSwallowsPrecedingSpace = false
        let allowOwnNbsp = pendingCommitAllowsOwnNbsp
        pendingCommitAllowsOwnNbsp = false
        let shouldArmAnchor = shouldArmCaretAnchorOnEndEvent
        shouldArmCaretAnchorOnEndEvent = false
        let endsInPair = heldCommitEndsInPair
        heldCommitEndsInPair = false
        guard let text = pendingCommit else { return }
        pendingCommit = nil
        if shouldSwallow,
           hasMarkedText,
           textBeforeMarkedText?.last == " " || (allowOwnNbsp && textBeforeMarkedText?.last == "\u{00A0}")
        {
            let proxy = proxy()
            proxy.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
            proxy.unmarkText()
            hasMarkedText = false
            lastMarkedText = ""
            lastCaretUTF16 = 0
            expectedEcho = nil
            textBeforeMarkedText = nil
            deferredWrite = { [weak self] in
                guard let self else { return }
                let proxy = self.proxy()
                let hasSelection = !(proxy.selectedText ?? "").isEmpty
                let docBefore = proxy.documentContextBeforeInput ?? ""
                let docAfter = proxy.documentContextAfterInput
                let didDeleteSpace = !hasSelection
                    && (docBefore.last == " " || (allowOwnNbsp && docBefore.last == "\u{00A0}"))
                if didDeleteSpace {
                    proxy.deleteBackward()
                }
                proxy.insertText(text)
                if endsInPair {
                    proxy.adjustTextPosition(byCharacterOffset: -1)
                    return
                }
                let base = didDeleteSpace ? String(docBefore.dropLast()) : docBefore
                if !text.isEmpty {
                    let strippedBase = base.hasSuffix("\u{FEFF}") ? String(base.dropLast()) : nil
                    expectedEcho = (base + text, strippedBase.map { $0 + text }, docAfter, text, now())
                }
                if shouldArmAnchor {
                    snapshotArmedCaretAnchor(preWriteBefore: base, writtenText: text, after: docAfter)
                }
            }
            schedule { [weak self] in
                self?.flushDeferredWrite()
            }
            return
        }
        replaceMarkedText(with: text, armCaretAnchor: shouldArmAnchor)
        if endsInPair {
            deferredWrite = { [weak self] in
                self?.proxy().adjustTextPosition(byCharacterOffset: -1)
            }
            schedule { [weak self] in
                self?.flushDeferredWrite()
            }
        }
    }

    /// Whether a host text-change callback is the echo of the keyboard's own
    /// commit rather than a real edit. UIKit hosts report `unmarkText()` of
    /// non-empty marked text as a text change; the commit it replaced
    /// (`insertText`) raised none. An echo arrives within
    /// `commitEchoWindow` and shows the expected document around the caret:
    /// the text before the marked region plus the commit, as far as the proxy
    /// reports it (`isSameTextBeforeCaret`), and the text after the caret
    /// untouched — like azooKey's `ExpectedEditTracker`, which compares both
    /// for equality. Only the first callback after a commit is
    /// checked, so a host that never echoes (Flutter) leaves nothing behind;
    /// anything else reads as a real edit.
    func isEchoOfOwnCommit() -> Bool {
        guard let expected = expectedEcho else { return false }
        expectedEcho = nil
        guard now() - expected.writtenAt <= Self.commitEchoWindow else { return false }
        let proxy = proxy()
        let before = proxy.documentContextBeforeInput ?? ""
        let after = proxy.documentContextAfterInput ?? ""
        let beforeMatches: Bool = if Self.isSameTextBeforeCaret(
            before,
            expected.textBeforeCaret,
            commit: expected.commit,
        ) {
            true
        } else if let stripped = expected.strippedTextBeforeCaret,
                  Self.isSameTextBeforeCaret(before, stripped, commit: expected.commit),
                  !Self.hasSuffixOrOwnTrailingNbsp(before, "\u{FEFF}" + stripped)
        {
            true
        } else {
            false
        }
        return beforeMatches && after == (expected.textAfterCaret ?? "")
    }

    // MARK: - Composition

    /// Show `text` as the whole marked region, caret at the requested UTF-16 offset. **Model B**:
    /// `text` is the whole composition (`Σ nailed.display_text` + derived
    /// pending tail); the host renders it as one marked region until a hard
    /// finalize.
    func update(_ text: String, caret: Int? = nil) {
        flushDeferredWrite()
        writeHeldCommitBeforeUnsupportedWrite("update")
        let proxy = proxy()
        if !hasMarkedText || textBeforeMarkedText == nil {
            textBeforeMarkedText = proxy.documentContextBeforeInput ?? ""
        }
        let resolvedCaret = min(caret ?? text.utf16.count, text.utf16.count)
        proxy.setMarkedText(text, selectedRange: NSRange(location: resolvedCaret, length: 0))
        hasMarkedText = !text.isEmpty
        lastMarkedText = text
        lastCaretUTF16 = resolvedCaret
    }

    /// Remove the whole marked region (nailed + pending) without committing
    /// it — nailed segments were never literal document text. Two steps are
    /// required by UITextInput.
    func clear() {
        flushDeferredWrite()
        writeHeldCommitBeforeUnsupportedWrite("clear")
        let proxy = proxy()
        proxy.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
        proxy.unmarkText()
        hasMarkedText = false
        lastMarkedText = ""
        lastCaretUTF16 = 0
        textBeforeMarkedText = nil
    }

    /// Commit `text` in place of the marked region, or insert it at the caret
    /// when there is none. Inside an event the replacement is held until
    /// `endEvent()`.
    func commit(_ text: String) {
        flushDeferredWrite()
        if pendingCommit != nil || !hasMarkedText {
            insert(text)
        } else if isInEvent {
            pendingCommit = text
        } else {
            replaceMarkedText(with: text)
        }
    }

    // MARK: - Literal text

    /// Insert `text` at the caret — appended to a held commit, so the commit
    /// and the literal reach the host as one write.
    func insert(_ text: String) {
        flushDeferredWrite()
        if let held = pendingCommit {
            heldCommitEndsInPair = false
            pendingCommit = held + text
        } else {
            proxy().insertText(text)
        }
    }

    // A successful candidate pick already wrote the pair into the held commit.
    // Reuse the grid's deferred caret move without inserting it a second time.
    private static let candidatePairs: Set<String> = [
        "（）", "()", "「」", "『』", "《》", "〈〉", "【】", "[]", "［］", "｛｝", "{}", "〔〕", "〖〗", "⟦⟧", "〘〙", "〚〛", "“”", "‘’", "\"\"", "''", "«»", "‹›", "„“", "︽︾", "︿﹀",
    ]

    func centerCandidatePair(_ marks: String) -> Bool {
        guard Self.candidatePairs.contains(marks), pendingCommit?.hasSuffix(marks) == true else { return false }
        heldCommitEndsInPair = true
        return true
    }

    /// Inserts a pair of marks and puts the caret between them. After a held commit the caret moves on the
    /// next main-thread turn: in the same turn the move reaches the host before the text, and a caret set
    /// inside the marked text does not survive `unmarkText()` in WebKit.
    func insertPair(_ marks: String) {
        flushDeferredWrite()
        if let held = pendingCommit {
            pendingCommit = held + marks
            heldCommitEndsInPair = true
        } else {
            let proxy = proxy()
            proxy.insertText(marks)
            proxy.adjustTextPosition(byCharacterOffset: -1)
        }
    }

    /// The cursor as the host will report it once the held commit is written; `nil` when none is held.
    func heldCommitCursorContext() -> RustEngineBridge.HostCursorContext? {
        guard let held = pendingCommit else { return nil }
        return Self.makeCursorContext(
            hasSelection: false,
            before: (textBeforeMarkedText ?? "") + held,
            after: effectiveAfterText(),
            caretMatchesArm: shouldArmCaretAnchorOnEndEvent,
        )
    }

    /// Writes `text` in place of the auto space that ends the held commit.
    func replaceHeldTrailingSpace(with text: String) {
        guard let held = pendingCommit, held.hasSuffix(" ") else { return }
        pendingCommit = String(held.dropLast()) + text
    }

    func deleteBackward() {
        flushDeferredWrite()
        writeHeldCommitBeforeUnsupportedWrite("deleteBackward")
        proxy().deleteBackward()
    }

    // MARK: - Private

    /// A held commit only takes trailing inserts; no event commits and then
    /// re-marks, clears or deletes. Should one start to, the assertion
    /// catches it in tests; release writes the commit first.
    private func writeHeldCommitBeforeUnsupportedWrite(_ operation: String) {
        guard let text = pendingCommit else { return }
        assertionFailure("HostTextWriter.\(operation) while a commit is held")
        logger.error("[HOST] event=held_commit_unsupported_write op=\(operation)")
        pendingCommit = nil
        replaceMarkedText(with: text)
    }

    private func replaceMarkedText(with text: String, armCaretAnchor: Bool = false) {
        let proxy = proxy()
        let baseBefore = textBeforeMarkedText ?? proxy.documentContextBeforeInput ?? ""
        let docAfter = effectiveAfterText()
        proxy.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0))
        proxy.unmarkText()
        hasMarkedText = false
        lastMarkedText = ""
        lastCaretUTF16 = 0
        expectedEcho = nil
        if let textBefore = textBeforeMarkedText, !text.isEmpty {
            let stripped = textBefore.hasSuffix("\u{FEFF}") ? String(textBefore.dropLast()) : nil
            expectedEcho = (textBefore + text, stripped.map { $0 + text }, docAfter, text, now())
        }
        if armCaretAnchor {
            snapshotArmedCaretAnchor(preWriteBefore: baseBefore, writtenText: text, after: docAfter)
        }
        textBeforeMarkedText = nil
    }

    private func effectiveAfterText() -> String? {
        let after = proxy().documentContextAfterInput
        guard hasMarkedText, lastCaretUTF16 < lastMarkedText.utf16.count, let after else {
            return after
        }
        let utf16 = lastMarkedText.utf16
        guard let start = utf16.index(utf16.startIndex, offsetBy: lastCaretUTF16, limitedBy: utf16.endIndex) else {
            return after
        }
        let markedSuffix = String(lastMarkedText[start...])
        if !markedSuffix.isEmpty, after.hasPrefix(markedSuffix) {
            return String(after.dropFirst(markedSuffix.count))
        }
        return after
    }
}
