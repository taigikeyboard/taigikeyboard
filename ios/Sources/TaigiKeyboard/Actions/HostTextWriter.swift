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

    private(set) var isInEvent = false

    /// The commit made over the marked region during the current event, plus
    /// every literal written after it. The marked region stays on screen
    /// until `endEvent()` replaces it with this text.
    private var pendingCommit: String?

    /// Set when the pending commit should swallow the preceding auto-inserted
    /// space before writing `pendingCommit` (leading-hyphen commit, §23).
    private var pendingCommitSwallowsPrecedingSpace = false

    /// Turn 2 of a two-turn swallow commit (`setMarkedText("") + unmarkText()` in
    /// Turn 1, then `deleteBackward() + insertText(text)` on the next main-thread
    /// turn so UIKit/Compose hosts apply unmark before backward deletion).
    private var deferredWrite: (() -> Void)?

    /// The text before the caret when the current marked region was first
    /// written — the baseline the commit's echo is checked against.
    private var textBeforeMarkedText: String?

    /// What the host should report right after the last marked replacement,
    /// until one text-change callback has been checked against it.
    private var expectedEcho: (textBeforeCaret: String, textAfterCaret: String?, writtenAt: TimeInterval)?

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
    }

    /// Executes any queued Turn 2 swallow write synchronously under
    /// `performAsSelfCommit`, before another keystroke or write lands.
    func flushDeferredWrite() {
        guard let write = deferredWrite else { return }
        deferredWrite = nil
        performAsSelfCommit(write)
    }

    /// Drops any queued Turn 2 swallow write without running it (e.g. when
    /// switching input fields before the next run-loop turn fires).
    func cancelDeferredWrite() {
        deferredWrite = nil
    }

    /// Writes the held commit, if any, as one marked replacement — or splits
    /// into two turns when swallowing a preceding auto-inserted space.
    func endEvent() {
        isInEvent = false
        let shouldSwallow = pendingCommitSwallowsPrecedingSpace
        pendingCommitSwallowsPrecedingSpace = false
        guard let text = pendingCommit else { return }
        pendingCommit = nil
        if shouldSwallow, hasMarkedText, textBeforeMarkedText?.last == " " {
            let proxy = proxy()
            proxy.setMarkedText("", selectedRange: NSRange(location: 0, length: 0))
            proxy.unmarkText()
            hasMarkedText = false
            expectedEcho = nil
            textBeforeMarkedText = nil
            deferredWrite = { [weak self] in
                guard let self else { return }
                let proxy = self.proxy()
                let hasSelection = !(proxy.selectedText ?? "").isEmpty
                let docBefore = proxy.documentContextBeforeInput ?? ""
                let didDeleteSpace = !hasSelection && docBefore.last == " "
                if didDeleteSpace {
                    proxy.deleteBackward()
                }
                proxy.insertText(text)
                if !text.isEmpty {
                    let base = didDeleteSpace ? String(docBefore.dropLast()) : docBefore
                    expectedEcho = (base + text, proxy.documentContextAfterInput, now())
                }
            }
            schedule { [weak self] in
                self?.flushDeferredWrite()
            }
            return
        }
        replaceMarkedText(with: text)
    }

    /// Whether a host text-change callback is the echo of the keyboard's own
    /// commit rather than a real edit. UIKit hosts report `unmarkText()` of
    /// non-empty marked text as a text change; the commit it replaced
    /// (`insertText`) raised none. An echo arrives within
    /// `commitEchoWindow` and shows exactly the expected document around the
    /// caret: the text before the marked region plus the commit, and the text
    /// after the caret untouched — the before/after match azooKey's
    /// `ExpectedEditTracker` makes. Only the first callback after a commit is
    /// checked, so a host that never echoes (Flutter) leaves nothing behind;
    /// any doubt reads as a real edit.
    func isEchoOfOwnCommit() -> Bool {
        guard let expected = expectedEcho else { return false }
        expectedEcho = nil
        guard now() - expected.writtenAt <= Self.commitEchoWindow else { return false }
        let proxy = proxy()
        return (proxy.documentContextBeforeInput ?? "") == expected.textBeforeCaret
            && proxy.documentContextAfterInput == expected.textAfterCaret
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
        if !hasMarkedText {
            textBeforeMarkedText = proxy.documentContextBeforeInput ?? ""
        }
        proxy.setMarkedText(text, selectedRange: NSRange(location: min(caret ?? text.utf16.count, text.utf16.count), length: 0))
        hasMarkedText = !text.isEmpty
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
            pendingCommit = held + text
        } else {
            proxy().insertText(text)
        }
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

    private func replaceMarkedText(with text: String) {
        let proxy = proxy()
        proxy.setMarkedText(text, selectedRange: NSRange(location: text.utf16.count, length: 0))
        proxy.unmarkText()
        hasMarkedText = false
        expectedEcho = nil
        if let textBefore = textBeforeMarkedText, !text.isEmpty {
            expectedEcho = (textBefore + text, proxy.documentContextAfterInput, now())
        }
        textBeforeMarkedText = nil
    }
}
