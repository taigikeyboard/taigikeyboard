@testable import TaigiKeyboard
import UIKit
import XCTest

/// Tests for `HostTextWriter` — the proxy call sequence behind every
/// Taigi-controlled host write (issue #352). A commit over a marked region
/// must replace and unmark it, never `insertText`; inside an event the commit
/// and the literals after it must reach the host as one replacement.
final class HostTextWriterTests: XCTestCase {
    private var writer: HostTextWriter!
    private var proxy: RecordingTextDocumentProxy!
    private var clock: TimeInterval = 0

    override func setUp() {
        super.setUp()
        let proxy = RecordingTextDocumentProxy()
        self.proxy = proxy
        clock = 0
        writer = HostTextWriter(proxy: { proxy }, now: { [unowned self] in clock })
    }

    func testCandidatePairMovesOnlyAfterMarkedReplacement() {
        writer.update("kuatho")
        writer.beginEvent()
        writer.commit("頭前（）")
        XCTAssertFalse(writer.centerCandidatePair("「」"))
        XCTAssertTrue(writer.centerCandidatePair("（）"))
        writer.endEvent()
        XCTAssertTrue(proxy.moves.isEmpty)
        writer.flushDeferredWrite()
        XCTAssertEqual(proxy.moves, [-1])
        XCTAssertEqual(proxy.calls.last, .unmark)
        XCTAssertFalse(writer.centerCandidatePair("（）"))
    }

    func testCandidatePairDoesNotMoveAfterAnotherInsertOrRepeatedMarks() {
        for text in ["「」", "--", "……", "↗︎"] {
            writer.update("mark")
            writer.beginEvent()
            writer.commit(text)
            XCTAssertEqual(writer.centerCandidatePair(text), text == "「」")
            writer.insert("。")
            writer.endEvent()
            writer.flushDeferredWrite()
            XCTAssertTrue(proxy.moves.isEmpty)
        }
    }

    // MARK: - Outside an event

    func testHostTextWriter_commitWithoutMarkedText_insertsAtCaret() {
        writer.commit("，")

        XCTAssertEqual(proxy.calls, [.insert("，")])
    }

    func testHostTextWriter_commitOverMarkedText_replacesThenUnmarksWithoutInsert() {
        writer.update("Taigi")
        writer.commit("Tâi-gí")

        XCTAssertEqual(proxy.calls, [
            .setMarked("Taigi", NSRange(location: 5, length: 0)),
            .setMarked("Tâi-gí", NSRange(location: 6, length: 0)),
            .unmark,
        ])
        XCTAssertFalse(writer.hasMarkedText)
    }

    func testHostTextWriter_commitEmptyTextOverMarkedText_removesPreedit() {
        writer.update("taigi")
        proxy.calls.removeAll()

        writer.commit("")

        XCTAssertEqual(proxy.calls, [.setMarked("", NSRange(location: 0, length: 0)), .unmark])
    }

    func testHostTextWriter_updateEmptyText_leavesNoMarkedRegion() {
        writer.update("t")
        writer.update("")
        proxy.calls.removeAll()

        writer.commit("，")

        XCTAssertEqual(proxy.calls, [.insert("，")])
    }

    func testHostTextWriter_clear_removesMarkedTextWithoutCommitting() {
        writer.update("taigi")
        proxy.calls.removeAll()

        writer.clear()
        writer.commit("，")

        XCTAssertEqual(proxy.calls, [
            .setMarked("", NSRange(location: 0, length: 0)),
            .unmark,
            .insert("，"),
        ])
    }

    func testHostTextWriter_updateCaret_countsUTF16Units() {
        // trace: "𪜶" is U+2A736 — one Character, two UTF-16 units.
        writer.update("𪜶")

        XCTAssertEqual(proxy.calls, [.setMarked("𪜶", NSRange(location: 2, length: 0))])
    }

    // MARK: - Inside an event

    // INVARIANT_COMPOSING_HOST_COMMIT_ONE_WRITE_PER_EVENT (behavioral-invariants.md §13, issue #352)

    func testHostTextWriter_commitThenLiteralInEvent_writesOneReplacement() {
        // (preedit, commit, literals written after it, expected replacement)
        let cases: [(String, String, [String], String)] = [
            ("taigi", "台語", [], "台語"), // candidate tap, no auto space
            ("taigi", "taigi", [" "], "taigi "), // Space
            ("taigi", "tâi-gí", [" "], "tâi-gí "), // candidate + auto space
            ("taigi", "taigi", ["，"], "taigi，"), // punctuation while composing
            ("taigi", "taigi😀", [], "taigi😀"), // emoji / symbol (engine joins them)
        ]
        for (preedit, committed, literals, expected) in cases {
            writer.update(preedit)
            proxy.calls.removeAll()

            writer.beginEvent()
            writer.commit(committed)
            literals.forEach { writer.insert($0) }
            XCTAssertEqual(proxy.calls, [], "nothing reaches the host before the event ends: \(expected)")
            writer.endEvent()

            XCTAssertEqual(
                proxy.calls,
                [.setMarked(expected, NSRange(location: expected.utf16.count, length: 0)), .unmark],
                "one marked replacement for \(expected)",
            )
            XCTAssertFalse(writer.hasMarkedText)
        }
    }

    func testHostTextWriter_insertInEventWithoutCommit_writesImmediately() {
        writer.beginEvent()
        writer.insert(" ")
        writer.endEvent()

        XCTAssertEqual(proxy.calls, [.insert(" ")])
    }

    func testHostTextWriter_commitWithoutMarkedTextInEvent_insertsImmediately() {
        // An un-preedited commit followed by a fresh composition in the same
        // event: the insert must land before the mark.
        writer.beginEvent()
        writer.commit("-")
        writer.update("a")
        writer.endEvent()

        XCTAssertEqual(proxy.calls, [.insert("-"), .setMarked("a", NSRange(location: 1, length: 0))])
    }

    func testHostTextWriter_endEventWithoutCommit_writesNothing() {
        writer.update("taigi")
        proxy.calls.removeAll()

        writer.beginEvent()
        writer.endEvent()

        XCTAssertEqual(proxy.calls, [])
        XCTAssertTrue(writer.hasMarkedText)
    }

    // MARK: - Echo of the keyboard's own commit

    /// Commits `我` over the preedit `gua` typed after `台語`, with `你好`
    /// after the caret.
    private func commitGuaAsWo() {
        proxy.textBeforeCaret = "台語"
        proxy.textAfterCaret = "你好"
        writer.update("gua")
        writer.beginEvent()
        writer.commit("我")
        writer.endEvent()
    }

    func testHostTextWriter_echoOfOwnCommit_firstCallbackInWindowWithCommitBeforeCaret() {
        commitGuaAsWo()
        clock = 0.06
        proxy.textBeforeCaret = "台語我"

        XCTAssertTrue(writer.isEchoOfOwnCommit(), "the commit's own echo")
        XCTAssertFalse(writer.isEchoOfOwnCommit(), "an echo is consumed once")
    }

    func testHostTextWriter_echoOfOwnCommit_rejectsRealEdits() {
        // (case, seconds after the commit, text before the caret, text after it)
        let cases: [(String, TimeInterval, String?, String?)] = [
            ("caret moved elsewhere", 0.06, "你", "你好"),
            ("nothing before the caret", 0.06, nil, "你好"),
            ("text before the commit edited", 0.06, "中文我", "你好"),
            ("text after the caret edited", 0.06, "台語我", "你"),
            ("callback long after the commit (host never echoed)", 5, "台語我", "你好"),
        ]
        for (name, elapsed, before, after) in cases {
            clock = 0
            commitGuaAsWo()
            clock = elapsed
            proxy.textBeforeCaret = before
            proxy.textAfterCaret = after

            XCTAssertFalse(writer.isEchoOfOwnCommit(), name)
        }
    }

    func testHostTextWriter_echoOfOwnCommit_matchesWhenHostReportsAnotherStretchOfTheSameText() {
        // Near a line or sentence end the proxy's text before the caret starts
        // at another place after the commit — seen on the iOS 27 simulator; the
        // NBSP case combines that with a WebKit host's trailing space.
        // (case, text before the composition, commit, text before the caret after it)
        let cases: [(String, String, String, String)] = [
            ("first word on a new line", "焦\n", "焦", "焦"),
            ("a line dropped", "順紲食飯。\n真好。\n", "焦", "真好。\n焦"),
            ("a sentence dropped", "順紲食飯。真好。", "焦", "真好。焦"),
            ("earlier lines added", "焦", "焦", "真好\n真好\n焦焦"),
            ("trailing space reported as NBSP", "焦\n", "guá ", "guá\u{00A0}"),
        ]
        for (name, base, commit, reported) in cases {
            clock = 0
            proxy.textBeforeCaret = base
            proxy.textAfterCaret = nil
            writer.update("ta")
            writer.beginEvent()
            writer.commit(commit)
            writer.endEvent()
            clock = 0.04
            proxy.textBeforeCaret = reported

            XCTAssertTrue(writer.isEchoOfOwnCommit(), name)
        }
    }

    func testHostTextWriter_echoOfOwnCommit_rejectsAStretchWithoutTheWholeCommit() {
        // (case, text before the caret after `台語` was committed on a new line)
        let cases: [(String, String?)] = [
            ("only the end of the commit", "語"),
            ("caret back on the line before", "焦"),
            ("commit under another line", "真\n台語"),
            ("nothing", nil),
        ]
        for (name, reported) in cases {
            clock = 0
            proxy.textBeforeCaret = "焦\n"
            proxy.textAfterCaret = nil
            writer.update("taigi")
            writer.beginEvent()
            writer.commit("台語")
            writer.endEvent()
            clock = 0.04
            proxy.textBeforeCaret = reported

            XCTAssertFalse(writer.isEchoOfOwnCommit(), name)
        }
    }

    func testHostTextWriter_echoOfOwnCommit_onlyFirstCallbackIsChecked() {
        // Flutter never echoes: the next callback is a real edit, and a later
        // one that happens to look like the echo must not be swallowed.
        commitGuaAsWo()
        clock = 0.06
        proxy.textBeforeCaret = "你"
        XCTAssertFalse(writer.isEchoOfOwnCommit(), "real edit")

        proxy.textBeforeCaret = "台語我"
        XCTAssertFalse(writer.isEchoOfOwnCommit(), "an echo-like edit after it")
    }

    func testHostTextWriter_echoOfOwnCommit_neverMatchesWithoutAMarkedReplacement() {
        proxy.textBeforeCaret = "我"
        let steps: [(String, () -> Void)] = [
            ("insert", { self.writer.insert("我") }),
            ("commit without marked text", { self.writer.commit("我") }),
            ("clear", { self.writer.update("gua"); self.writer.clear() }),
        ]
        for (step, write) in steps {
            write()
            XCTAssertFalse(writer.isEchoOfOwnCommit(), step)
        }
    }

    func testHostTextWriter_insertAfterEvent_goesStraightToHost() {
        writer.update("taigi")
        writer.beginEvent()
        writer.commit("台語")
        writer.endEvent()
        proxy.calls.removeAll()

        writer.insert("，")

        XCTAssertEqual(proxy.calls, [.insert("，")])
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    func testHostTextWriter_swallowPrecedingSpace_splitsUnmarkAndDeferredDeleteInsert() {
        var queued: [() -> Void] = []
        var selfCommitDepth = 0
        var activeSelfCommitCount = 0
        writer = HostTextWriter(
            proxy: { self.proxy },
            now: { [unowned self] in clock },
            performAsSelfCommit: { body in
                selfCommitDepth += 1
                activeSelfCommitCount += 1
                defer { selfCommitDepth -= 1 }
                body()
            },
            schedule: { work in queued.append(work) },
        )

        proxy.textBeforeCaret = "hó "
        writer.update("--ah")
        proxy.calls.removeAll()

        writer.beginEvent()
        writer.commit("--ah")
        writer.requestSwallowPrecedingSpace()
        writer.insert(" ")
        writer.endEvent()

        // Turn 1 clears marked text synchronously without deleting `" "` yet.
        XCTAssertEqual(proxy.calls, [
            .setMarked("", NSRange(location: 0, length: 0)),
            .unmark,
        ])
        XCTAssertFalse(writer.hasMarkedText)
        XCTAssertEqual(queued.count, 1)

        // Turn 2 runs inside performAsSelfCommit, deletes `" "`, inserts `"--ah "`, and records echo.
        queued.removeFirst()()
        XCTAssertEqual(activeSelfCommitCount, 1)
        XCTAssertEqual(selfCommitDepth, 0)
        XCTAssertEqual(proxy.calls, [
            .setMarked("", NSRange(location: 0, length: 0)),
            .unmark,
            .deleteBackward,
            .insert("--ah "),
        ])

        clock = 0.05
        proxy.textBeforeCaret = "hó--ah "
        XCTAssertTrue(writer.isEchoOfOwnCommit())
    }

    func testHostTextWriter_swallowPrecedingSpace_flushesBeforeNextEventAndCancelsOnFieldSwitch() {
        var queued: [() -> Void] = []
        writer = HostTextWriter(
            proxy: { self.proxy },
            now: { [unowned self] in clock },
            performAsSelfCommit: { body in body() },
            schedule: { work in queued.append(work) },
        )

        // Rapid next key flushes Turn 2 synchronously at beginEvent().
        proxy.textBeforeCaret = "hó "
        writer.update("--ah")
        proxy.calls.removeAll()
        writer.beginEvent()
        writer.commit("--ah")
        writer.requestSwallowPrecedingSpace()
        writer.endEvent()
        XCTAssertEqual(proxy.calls, [.setMarked("", NSRange(location: 0, length: 0)), .unmark])

        writer.beginEvent()
        writer.endEvent()
        XCTAssertEqual(proxy.calls, [
            .setMarked("", NSRange(location: 0, length: 0)),
            .unmark,
            .deleteBackward,
            .insert("--ah"),
        ])
        // Queued callback is now a safe no-op.
        queued.removeFirst()()
        XCTAssertEqual(proxy.calls.count, 4)

        // cancelDeferredWrite() drops Turn 2 across field switches.
        proxy.calls.removeAll()
        proxy.textBeforeCaret = "hó "
        writer.update("--ah")
        proxy.calls.removeAll()
        writer.beginEvent()
        writer.commit("--ah")
        writer.requestSwallowPrecedingSpace()
        writer.endEvent()
        writer.cancelDeferredWrite()
        queued.removeFirst()()
        XCTAssertEqual(proxy.calls, [.setMarked("", NSRange(location: 0, length: 0)), .unmark])

        // Without a preceding space (or when selection appears before Turn 2), no backward delete fires.
        proxy.calls.removeAll()
        proxy.textBeforeCaret = "hó"
        writer.update("--ah")
        proxy.calls.removeAll()
        writer.beginEvent()
        writer.commit("--ah")
        writer.requestSwallowPrecedingSpace()
        writer.endEvent()
        XCTAssertTrue(queued.isEmpty)
        XCTAssertEqual(proxy.calls, [.setMarked("--ah", NSRange(location: 4, length: 0)), .unmark])

        proxy.calls.removeAll()
        proxy.textBeforeCaret = "hó "
        writer.update("--ah")
        proxy.calls.removeAll()
        writer.beginEvent()
        writer.commit("--ah")
        writer.requestSwallowPrecedingSpace()
        writer.endEvent()
        proxy.selectedTextOverride = "x"
        queued.removeFirst()()
        XCTAssertEqual(proxy.calls, [
            .setMarked("", NSRange(location: 0, length: 0)),
            .unmark,
            .insert("--ah"),
        ])
    }

    // MARK: - HostCursorContext and armed caret anchor (auto-space revamp D6, D10)

    func testMakeCursorContext_preservesSupplementaryHanjiAndCombiningMarks() {
        // Supplementary-plane Hanji U+2334D ("𣍐") and decomposed POJ ("o\u{0358}") stay intact.
        let hanji = HostTextWriter.makeCursorContext(
            hasSelection: false,
            before: "我𣍐",
            after: "。rest",
            caretMatchesArm: true,
        )
        XCTAssertEqual(
            hanji,
            .available(caretMatchesArm: true, charBefore: "𣍐", charAfter: "。", canDeleteSurrounding: true),
        )

        let combining = HostTextWriter.makeCursorContext(
            hasSelection: false,
            before: "to\u{0358}",
            after: "\u{00A0}x",
            caretMatchesArm: false,
        )
        XCTAssertEqual(
            combining,
            .available(caretMatchesArm: false, charBefore: "o\u{0358}", charAfter: "\u{00A0}", canDeleteSurrounding: true),
        )

        let selected = HostTextWriter.makeCursorContext(
            hasSelection: true,
            before: "guá ",
            after: "",
            caretMatchesArm: true,
        )
        XCTAssertEqual(selected, .selection)
    }

    func testCursorContext_whileMarkedTextActive_usesPreMarkedBeforeText() {
        proxy.textBeforeCaret = "我 "
        proxy.textAfterCaret = ", rest"
        writer.update("gua")
        // UIKit includes marked text in `documentContextBeforeInput` while composing.
        proxy.textBeforeCaret = "我 gua"

        XCTAssertEqual(
            writer.cursorContext(caretMatchesArm: true),
            .available(caretMatchesArm: true, charBefore: " ", charAfter: ",", canDeleteSurrounding: true),
        )
    }

    func testMatchesArmedCaretAnchor_detectsTouchCaretMoveAndSelection() {
        proxy.textBeforeCaret = "guá "
        proxy.textAfterCaret = ""
        writer.snapshotArmedCaretAnchor(preWriteBefore: "guá", writtenText: " ", after: "")
        XCTAssertTrue(writer.matchesArmedCaretAnchor())

        // Touch-caret move to earlier in field.
        proxy.textBeforeCaret = "gu"
        proxy.textAfterCaret = "á "
        XCTAssertFalse(writer.matchesArmedCaretAnchor())

        // Back at armed offset, non-collapsed selection fails.
        proxy.textBeforeCaret = "guá "
        proxy.textAfterCaret = ""
        proxy.selectedTextOverride = " "
        XCTAssertFalse(writer.matchesArmedCaretAnchor())
    }

    func testReplaceMarkedText_withMidPreeditCaret_stripsMarkedSuffixFromAnchorAndEcho() {
        proxy.textBeforeCaret = "我 "
        proxy.textAfterCaret = " next"
        writer.update("gua", caret: 1)
        // UIKit reports text around the mid-preedit caret, including the marked suffix after it.
        proxy.textBeforeCaret = "我 g"
        proxy.textAfterCaret = "ua next"

        writer.beginEvent()
        writer.commit("guá ")
        writer.armCaretAnchorOnEndEvent()
        writer.endEvent()

        // After commit, the marked suffix is gone.
        proxy.textBeforeCaret = "我 guá "
        proxy.textAfterCaret = " next"
        clock = 0.05

        XCTAssertTrue(writer.matchesArmedCaretAnchor())
        XCTAssertTrue(writer.isEchoOfOwnCommit())

        // End of document: `effectiveAfterText()` strips the marked suffix to `""`, while a host may report `nil`.
        proxy.textBeforeCaret = "我 "
        proxy.textAfterCaret = nil
        writer.update("gua", caret: 1)
        proxy.textBeforeCaret = "我 g"
        proxy.textAfterCaret = "ua"

        writer.beginEvent()
        writer.commit("guá ")
        writer.armCaretAnchorOnEndEvent()
        writer.endEvent()

        proxy.textBeforeCaret = "我 guá "
        proxy.textAfterCaret = nil
        clock = 0.05

        XCTAssertTrue(writer.matchesArmedCaretAnchor())
        XCTAssertTrue(writer.isEchoOfOwnCommit())
    }

    func testHostTextWriter_cancelDeferredWrite_clearsOldFieldBaselineWhileKeepingMarkedFlag() {
        proxy.textBeforeCaret = "我"
        proxy.textAfterCaret = nil
        writer.update("g")
        XCTAssertTrue(writer.hasMarkedText)
        XCTAssertTrue(writer.hasActiveMarkedRegion)

        writer.cancelDeferredWrite()
        XCTAssertTrue(writer.hasMarkedText, "Flutter #352 keeps hasMarkedText across field switches")
        XCTAssertFalse(writer.hasActiveMarkedRegion)

        proxy.textBeforeCaret = ""
        let cursor = writer.cursorContext(caretMatchesArm: false)
        XCTAssertEqual(cursor, .available(caretMatchesArm: false, charBefore: "", charAfter: "", canDeleteSurrounding: true))

        writer.update("gua")
        writer.beginEvent()
        writer.commit("guá ")
        writer.armCaretAnchorOnEndEvent()
        writer.endEvent()

        proxy.textBeforeCaret = "guá "
        XCTAssertTrue(writer.matchesArmedCaretAnchor(), "anchor must reflect Field B, not Field A's '我'")
    }

    func testSlateZeroWidthSentinel_matchesEchoAndAnchor_andRejectsKeptNonSlateBOM() {
        // Empty Slate block: `\u{FEFF}` before marked text is removed on commit.
        proxy.textBeforeCaret = "\u{FEFF}"
        proxy.textAfterCaret = ""
        writer.update("gua")
        writer.beginEvent()
        writer.commit("guá ")
        writer.armCaretAnchorOnEndEvent()
        writer.endEvent()

        proxy.textBeforeCaret = "guá "
        proxy.textAfterCaret = ""
        clock = 0.05
        XCTAssertTrue(writer.matchesArmedCaretAnchor())
        XCTAssertTrue(writer.isEchoOfOwnCommit())

        // Non-Slate BOM kept immediately before stripped suffix must not falsely match.
        proxy.textBeforeCaret = "x\u{FEFF}"
        proxy.textAfterCaret = ""
        writer.update("gua")
        writer.beginEvent()
        writer.commit("guá ")
        writer.armCaretAnchorOnEndEvent()
        writer.endEvent()

        // Caret now sits after `\u{FEFF}xguá ` — exact fails, stripped matches, BOM guard rejects.
        proxy.textBeforeCaret = "\u{FEFF}xguá "
        clock = 0.1
        XCTAssertFalse(writer.matchesArmedCaretAnchor())
        XCTAssertFalse(writer.isEchoOfOwnCommit())
    }

    func testOwnNBSP_promotesOnlyWhenArmed_andTwoTurnSwallowDeletesOwnNBSP() {
        // Slate `\u{FEFF}` removal + trailing ASCII `" "` normalized to `\u{00A0}`.
        proxy.textBeforeCaret = "\u{FEFF}"
        proxy.textAfterCaret = ""
        writer.update("gua")
        writer.beginEvent()
        writer.commit("guá ")
        writer.armCaretAnchorOnEndEvent()
        writer.endEvent()

        proxy.textBeforeCaret = "guá\u{00A0}"
        proxy.textAfterCaret = ""
        clock = 0.05
        XCTAssertTrue(writer.matchesArmedCaretAnchor())
        XCTAssertTrue(writer.isEchoOfOwnCommit())

        // Armed cursor context promotes own NBSP to ASCII `" "`.
        XCTAssertEqual(
            writer.cursorContext(caretMatchesArm: true),
            .available(caretMatchesArm: true, charBefore: " ", charAfter: "", canDeleteSurrounding: true),
        )
        // Unarmed cursor context keeps `\u{00A0}` verbatim.
        XCTAssertEqual(
            writer.cursorContext(caretMatchesArm: false),
            .available(caretMatchesArm: false, charBefore: "\u{00A0}", charAfter: "", canDeleteSurrounding: true),
        )
        // Pure helper never promotes `\u{00A0}`.
        XCTAssertEqual(
            HostTextWriter.makeCursorContext(hasSelection: false, before: "guá\u{00A0}", after: "", caretMatchesArm: true),
            .available(caretMatchesArm: true, charBefore: "\u{00A0}", charAfter: "", canDeleteSurrounding: true),
        )

        // Two-turn swallow deletes own trailing `\u{00A0}`.
        var queued: [() -> Void] = []
        writer = HostTextWriter(
            proxy: { self.proxy },
            now: { [unowned self] in clock },
            performAsSelfCommit: { $0() },
            schedule: { queued.append($0) },
        )
        proxy.textBeforeCaret = "guá"
        proxy.textAfterCaret = ""
        writer.snapshotArmedCaretAnchor(preWriteBefore: "guá", writtenText: " ", after: "")
        proxy.textBeforeCaret = "guá\u{00A0}"
        writer.update("--ah")
        proxy.calls.removeAll()
        writer.beginEvent()
        writer.commit("--ah ")
        writer.requestSwallowPrecedingSpace()
        // Models `applyEngineArm(.autoSpaceArmNone)` clearing the anchor before `endEvent()`.
        writer.clearArmedCaretAnchor()
        writer.endEvent()
        XCTAssertEqual(queued.count, 1)
        queued.removeFirst()()
        XCTAssertEqual(proxy.calls, [
            .setMarked("", NSRange(location: 0, length: 0)),
            .unmark,
            .deleteBackward,
            .insert("--ah "),
        ])

        // Foreign NBSP without armed trailing space is never deleted.
        writer.clearArmedCaretAnchor()
        proxy.textBeforeCaret = "guá\u{00A0}"
        writer.update("--ah")
        proxy.calls.removeAll()
        writer.beginEvent()
        writer.commit("--ah")
        writer.requestSwallowPrecedingSpace()
        writer.endEvent()
        XCTAssertTrue(queued.isEmpty)
        XCTAssertEqual(proxy.calls, [
            .setMarked("--ah", NSRange(location: 4, length: 0)),
            .unmark,
        ])
    }
}

final class RecordingTextDocumentProxy: NSObject, UITextDocumentProxy {
    enum Call: Equatable {
        case setMarked(String, NSRange)
        case unmark
        case insert(String)
        case deleteBackward
    }

    var calls: [Call] = []
    var textBeforeCaret: String?
    var textAfterCaret: String?
    var selectedTextOverride: String?

    var documentContextBeforeInput: String? {
        textBeforeCaret
    }

    var documentContextAfterInput: String? {
        textAfterCaret
    }

    var selectedText: String? {
        selectedTextOverride
    }

    var documentInputMode: UITextInputMode? {
        nil
    }

    var documentIdentifier: UUID {
        UUID()
    }

    var hasText: Bool {
        false
    }

    var moves: [Int] = []
    func adjustTextPosition(byCharacterOffset offset: Int) {
        moves.append(offset)
    }

    func setMarkedText(_ markedText: String, selectedRange: NSRange) {
        calls.append(.setMarked(markedText, selectedRange))
    }

    func unmarkText() {
        calls.append(.unmark)
    }

    func insertText(_ text: String) {
        calls.append(.insert(text))
    }

    func deleteBackward() {
        calls.append(.deleteBackward)
    }
}
