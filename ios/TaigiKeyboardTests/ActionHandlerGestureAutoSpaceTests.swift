import KeyboardKit
@testable import TaigiKeyboard
import UIKit
import XCTest

/// Drives `ActionHandler.handle(_:on:)` through KeyboardKit's full
/// `.press` → `.release` → `.end` gesture sequence against the real Rust engine
/// so regressions that disarm during `.press` / `.end` (PR #1493 review) fail
/// in unit tests.
@MainActor
final class ActionHandlerGestureAutoSpaceTests: XCTestCase {
    private var controller: KeyboardViewController!
    private var handler: ActionHandler!
    private var proxy: StatefulTextDocumentProxy!

    private var savedInputMode: InputMode!
    private var savedAutoSpace: Bool!
    private var savedHanLoAutoSpace: Bool!
    private var savedHanLoInWordHyphen: Bool!
    private var savedStoredOutputBothScripts: Bool!
    private var savedStoredIsHanjiFirst: Bool!
    private var savedKeyboardLayoutType: KeyboardLayoutType!
    private var savedSyllableSeparator: SyllableSeparator!
    private var savedCandidateDisplayMode: CandidateDisplayMode!
    private var savedAutoCap: Bool!

    override func setUp() {
        super.setUp()
        let settings = SharedSettings.shared
        savedInputMode = settings.inputMode
        savedAutoSpace = settings.isAutoSpaceEnabled
        savedHanLoAutoSpace = settings.isHanLoAutoSpaceEnabled
        savedHanLoInWordHyphen = settings.isHanLoInWordHyphenEnabled
        savedStoredOutputBothScripts = settings.storedIsOutputBothScripts
        savedStoredIsHanjiFirst = settings.storedIsHanjiFirst
        savedKeyboardLayoutType = settings.keyboardLayoutType
        savedSyllableSeparator = settings.syllableSeparator
        savedCandidateDisplayMode = settings.candidateDisplayMode

        settings.inputMode = .tl
        settings.isAutoSpaceEnabled = true
        settings.isHanLoAutoSpaceEnabled = false
        settings.isHanLoInWordHyphenEnabled = false
        settings.storedIsOutputBothScripts = false
        settings.syllableSeparator = .hyphen

        let controller = KeyboardViewController()
        controller.loadViewIfNeeded()
        controller.viewWillAppear(false)
        savedAutoCap = controller.state.keyboardContext.settings.isAutocapitalizationEnabled
        controller.state.keyboardContext.settings.isAutocapitalizationEnabled = false
        controller.state.keyboardContext.keyboardCase = .lowercased
        let proxy = StatefulTextDocumentProxy()
        controller.state.controllerContext.originalTextDocumentProxy = proxy
        controller.state.controllerContext.textInputProxy = proxy

        self.controller = controller
        self.proxy = proxy
        guard let actionHandler = controller.actionHandler else {
            XCTFail("expected KeyboardViewController.viewWillAppear to construct ActionHandler")
            return
        }
        handler = actionHandler
        handler.clearSpaceMarks()
        handler.composingManager.bumpGeneration()
    }

    override func tearDown() {
        handler?.clearSpaceMarks()
        handler?.composingManager.bumpGeneration()
        if let savedAutoCap {
            controller?.state.keyboardContext.settings.isAutocapitalizationEnabled = savedAutoCap
        }
        controller?.viewWillDisappear(false)
        let settings = SharedSettings.shared
        settings.inputMode = savedInputMode
        settings.isAutoSpaceEnabled = savedAutoSpace
        settings.isHanLoAutoSpaceEnabled = savedHanLoAutoSpace
        settings.isHanLoInWordHyphenEnabled = savedHanLoInWordHyphen
        settings.storedIsOutputBothScripts = savedStoredOutputBothScripts
        settings.storedIsHanjiFirst = savedStoredIsHanjiFirst
        settings.syllableSeparator = savedSyllableSeparator
        settings.candidateDisplayMode = savedCandidateDisplayMode
        settings.keyboardLayoutType = savedKeyboardLayoutType
        handler = nil
        proxy = nil
        controller = nil
        super.tearDown()
    }

    private func tap(_ action: KeyboardAction) {
        handler.handle(.press, on: action)
        handler.handle(.release, on: action)
        handler.handle(.end, on: action)
    }

    func testGridPairedMarksRestoreSurroundingText() throws {
        for marks in ["（）", "「」", "〈〉", "《》", "()", "’’", "””", "\"\""] {
            proxy.reset()
            proxy.insertText("台文")
            proxy.adjustTextPosition(byCharacterOffset: -1)
            let pair = try XCTUnwrap(handler.insertGridMark(marks))
            XCTAssertEqual(proxy.documentContextBeforeInput, "台" + String(marks.prefix(1)))
            XCTAssertEqual(proxy.documentContextAfterInput, String(marks.suffix(1)) + "文")
            XCTAssertTrue(handler.deleteGridPair(pair))
            XCTAssertEqual(proxy.fullDocument, "台文")
            XCTAssertEqual(proxy.documentContextBeforeInput, "台")
        }
    }

    func testGridClosingMarkSuppressesAutomaticSpaceAndProtectsNonemptyPair() throws {
        let pair = try XCTUnwrap(handler.insertGridMark("()"))
        typeWordAndReturn("gua")
        handler.hostText.flushDeferredWrite()
        XCTAssertEqual(proxy.fullDocument, "(gua)")
        XCTAssertFalse(handler.deleteGridPair(pair))
        XCTAssertEqual(proxy.fullDocument, "(gua)")
    }

    func testGridHalfWidthEllipsisAttachesToTheWord() {
        typeWordAndReturn("gua")
        XCTAssertEqual(proxy.fullDocument, "gua ")
        XCTAssertNil(handler.insertGridMark("..."))
        XCTAssertEqual(proxy.fullDocument, "gua... ")
    }

    func testGridDeleteAfterCaretMoveLeavesTextAlone() throws {
        let pair = try XCTUnwrap(handler.insertGridMark("「」"))
        proxy.adjustTextPosition(byCharacterOffset: 1)
        XCTAssertFalse(handler.deleteGridPair(pair))
        XCTAssertEqual(proxy.fullDocument, "「」")
    }

    private func typeWordAndReturn(_ letters: String) {
        for ch in letters {
            tap(.character(String(ch)))
        }
        tap(.primary(.return))
    }

    func testGestureSequence_pressReleaseEnd_preservesPunctuationSwapAndFirstIdleSpaceSwallow() {
        typeWordAndReturn("gua")
        XCTAssertEqual(proxy.fullDocument, "gua ")
        XCTAssertTrue(handler.engineSpaceArmed)

        tap(.character(","))
        XCTAssertEqual(proxy.fullDocument, "gua, ", "attaching punctuation must swap across .press/.release/.end")
        XCTAssertTrue(handler.engineSpaceArmed)

        tap(.space)
        XCTAssertEqual(proxy.fullDocument, "gua, ", "first idle Space must be swallowed across .press/.release/.end")
        XCTAssertFalse(handler.engineSpaceArmed)
    }

    func testGestureSequence_joinerRespectsLiveSpacingSetting() {
        typeWordAndReturn("hoo")
        XCTAssertEqual(proxy.fullDocument, "hoo ")

        tap(.character("·"))
        XCTAssertEqual(proxy.fullDocument, "hoo·")

        proxy.reset()
        SharedSettings.shared.isAutoSpaceEnabled = true
        typeWordAndReturn("hoo")
        XCTAssertEqual(proxy.fullDocument, "hoo ")

        SharedSettings.shared.isAutoSpaceEnabled = false
        SharedSettings.shared.storedIsOutputBothScripts = false
        tap(.character("·"))
        XCTAssertEqual(proxy.fullDocument, "hoo ·", "joiner swap must respect live candidate-spacing setting")
    }

    func testGestureSequence_midCompositionPress_preservesLeadingHyphenSwallow() {
        typeWordAndReturn("hoo")
        XCTAssertEqual(proxy.fullDocument, "hoo ")

        typeWordAndReturn("--ah")
        handler.hostText.flushDeferredWrite()
        XCTAssertEqual(proxy.fullDocument, "hoo--ah ", "leading-hyphen swallow must survive .press/.end during composition")
    }

    func testGestureSequence_translateToggle_preservesAutoSpaceArmAcrossPressReleaseEnd() {
        let settings = SharedSettings.shared
        settings.candidateDisplayMode = .sideBySide
        settings.storedIsHanjiFirst = false

        typeWordAndReturn("gua")
        XCTAssertEqual(proxy.fullDocument, "gua ")
        XCTAssertTrue(handler.engineSpaceArmed)

        tap(.custom(named: "translate"))
        XCTAssertTrue(settings.storedIsHanjiFirst)
        XCTAssertTrue(handler.engineSpaceArmed, "文/A script-swap key must retain the auto-space arm")

        tap(.character("，"))
        XCTAssertEqual(proxy.fullDocument, "gua，", "attaching punctuation must swap after 文/A")

        proxy.reset()
        handler.clearSpaceMarks()
        typeWordAndReturn("gua")
        XCTAssertEqual(proxy.fullDocument, "gua ")

        tap(.custom(named: "translate"))
        XCTAssertFalse(settings.storedIsHanjiFirst)
        XCTAssertTrue(handler.engineSpaceArmed, "文/A script-swap key must retain the auto-space arm")

        tap(.space)
        XCTAssertEqual(proxy.fullDocument, "gua ", "first idle Space must be swallowed after 文/A")
        XCTAssertFalse(handler.engineSpaceArmed)
    }

    func testGestureSequence_fieldSwitchAfterComposing_doesNotLeakPreviousFieldContext() {
        let settings = SharedSettings.shared
        settings.isAutoSpaceEnabled = true
        settings.isHanLoAutoSpaceEnabled = true

        proxy.insertText("我")
        tap(.character("g"))
        XCTAssertTrue(handler.hostText.hasActiveMarkedRegion)

        // Simulate switching to an empty second field without committing.
        handler.composingManager.bumpGeneration()
        handler.clearSpaceMarks()
        proxy.reset()

        settings.inputMode = .english
        tap(.character("h"))
        tap(.character("i"))
        XCTAssertEqual(proxy.fullDocument, "hi", "Field B English input must not read Field A's '我'")

        settings.inputMode = .tl
        handler.composingManager.bumpGeneration()
        handler.clearSpaceMarks()
        proxy.reset()

        typeWordAndReturn("gua")
        XCTAssertEqual(proxy.fullDocument, "gua ", "Field B Taigi commit must not prepend Field A's '我'")
        tap(.space)
        XCTAssertEqual(proxy.fullDocument, "gua ", "first idle Space in Field B must still swallow cleanly")
        XCTAssertFalse(handler.engineSpaceArmed)
    }

    func testGestureSequence_joinerDoesNotReplaceBracketSpaceAfterComma() {
        typeWordAndReturn("gua")
        XCTAssertEqual(proxy.fullDocument, "gua ")
        XCTAssertTrue(handler.engineSpaceArmed)

        tap(.character(","))
        XCTAssertEqual(proxy.fullDocument, "gua, ")
        XCTAssertTrue(handler.engineSpaceArmed)

        tap(.character("·"))
        XCTAssertEqual(proxy.fullDocument, "gua, ·", "joiner must not replace BracketSpace after half-width punctuation")
    }

    func testGestureSequence_backspaceAbortToIdle_preservesBareHanjiArm() {
        let settings = SharedSettings.shared
        settings.isAutoSpaceEnabled = true
        settings.isHanLoAutoSpaceEnabled = true

        proxy.insertText("我")
        handler.composingManager.recordExternalCommit("我")
        handler.performInputEvent {
            handler.applyEngineArm(.autoSpaceArmBareHanji, fromMarkedCommit: false, preBefore: "", written: "我", after: nil)
        }
        XCTAssertTrue(handler.engineBareHanjiArmed)

        tap(.character("g"))
        XCTAssertTrue(handler.composingManager.isComposing)
        XCTAssertTrue(handler.engineBareHanjiArmed)

        tap(.backspace)
        XCTAssertFalse(handler.composingManager.isComposing)
        XCTAssertTrue(handler.engineBareHanjiArmed, "Backspace-abort to Idle must keep BareHanji aligned with engine abort_to_idle")

        tap(.backspace)
        XCTAssertFalse(handler.engineBareHanjiArmed, "Idle Backspace deleting committed text must disarm BareHanji")
    }
}

private final class StatefulTextDocumentProxy: NSObject, UITextDocumentProxy {
    private var beforeMarked = ""
    private var markedText = ""
    private var markedCaretUTF16 = 0
    private var afterMarked = ""

    var fullDocument: String {
        beforeMarked + markedText + afterMarked
    }

    func reset() {
        beforeMarked = ""
        markedText = ""
        markedCaretUTF16 = 0
        afterMarked = ""
    }

    private func splitMarked() -> (prefix: String, suffix: String) {
        let utf16 = markedText.utf16
        let clamped = min(max(markedCaretUTF16, 0), utf16.count)
        let idx = utf16.index(utf16.startIndex, offsetBy: clamped)
        return (String(markedText[..<idx]), String(markedText[idx...]))
    }

    var documentContextBeforeInput: String? {
        markedText.isEmpty ? beforeMarked : beforeMarked + splitMarked().prefix
    }

    var documentContextAfterInput: String? {
        let after = markedText.isEmpty ? afterMarked : splitMarked().suffix + afterMarked
        return after.isEmpty ? nil : after
    }

    var selectedText: String? {
        nil
    }

    var documentInputMode: UITextInputMode? {
        nil
    }

    let documentIdentifier = UUID()

    var hasText: Bool {
        !fullDocument.isEmpty
    }

    func adjustTextPosition(byCharacterOffset offset: Int) {
        guard markedText.isEmpty else { return }
        if offset == -1, let ch = beforeMarked.popLast() {
            afterMarked.insert(ch, at: afterMarked.startIndex)
        } else if offset == 1, !afterMarked.isEmpty {
            beforeMarked.append(afterMarked.removeFirst())
        }
    }

    func setMarkedText(_ markedText: String, selectedRange: NSRange) {
        self.markedText = markedText
        markedCaretUTF16 = min(max(selectedRange.location, 0), markedText.utf16.count)
    }

    func unmarkText() {
        let parts = splitMarked()
        beforeMarked += parts.prefix
        afterMarked = parts.suffix + afterMarked
        markedText = ""
        markedCaretUTF16 = 0
    }

    func insertText(_ text: String) {
        if !markedText.isEmpty {
            beforeMarked += text
            markedText = ""
            markedCaretUTF16 = 0
        } else {
            beforeMarked += text
        }
    }

    func deleteBackward() {
        if !markedText.isEmpty {
            var prefix = splitMarked().prefix
            if !prefix.isEmpty {
                prefix.removeLast()
            }
            markedText = prefix + splitMarked().suffix
            markedCaretUTF16 = prefix.utf16.count
        } else if !beforeMarked.isEmpty {
            beforeMarked.removeLast()
        }
    }
}
