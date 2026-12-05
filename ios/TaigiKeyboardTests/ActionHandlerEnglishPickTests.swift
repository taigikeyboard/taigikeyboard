// Pins the host writes of an English-mode suggestion tap (issue #826): the pick
// replaces the word before the caret, also once a space follows it, and which
// fields take auto-correction on Space. The edits themselves are pinned in
// `EnglishWordEditTests`.

@testable import TaigiKeyboard
import UIKit
import XCTest

@MainActor
final class ActionHandlerEnglishPickTests: XCTestCase {
    func testWriteEnglishPick_replacesTypedWord() {
        let proxy = proxy(before: "Win")

        let takesSpace = ActionHandler.writeEnglishPick("Windows", madeFor: nil, to: proxy)

        XCTAssertEqual(proxy.calls, [.deleteBackward, .deleteBackward, .deleteBackward, .insert("Windows")])
        XCTAssertTrue(takesSpace)
    }

    func testWriteEnglishPick_replacesOnlyLastWord() {
        let proxy = proxy(before: "hello Win")

        ActionHandler.writeEnglishPick("Windows", madeFor: nil, to: proxy)

        XCTAssertEqual(proxy.calls, [.deleteBackward, .deleteBackward, .deleteBackward, .insert("Windows")])
    }

    /// Space leaves the word's strip on screen; a tap then corrects that word
    /// and keeps the one space, instead of writing a second word after it.
    func testWriteEnglishPick_afterSpace_replacesWordAndKeepsSpace() {
        let proxy = proxy(before: "say teh ")

        let takesSpace = ActionHandler.writeEnglishPick("the", madeFor: "teh", to: proxy)

        XCTAssertEqual(
            proxy.calls,
            [.deleteBackward, .deleteBackward, .deleteBackward, .deleteBackward, .insert("the ")],
        )
        XCTAssertFalse(takesSpace, "the typed space is kept; a second one is not added")
    }

    /// The user typed on while the old strip was still up: its pick writes nothing.
    func testWriteEnglishPick_wordHasChanged_writesNothing() {
        let proxy = proxy(before: "say teh wor")

        let takesSpace = ActionHandler.writeEnglishPick("the", madeFor: "teh", to: proxy)

        XCTAssertEqual(proxy.calls, [])
        XCTAssertFalse(takesSpace)
    }

    /// Caret mid-word: only the part before the caret is replaced, and no
    /// space splits the word.
    func testWriteEnglishPick_caretMidWord_keepsTextAfterCaret() {
        let proxy = proxy(before: "Wi", after: "n")

        let takesSpace = ActionHandler.writeEnglishPick("Windows", madeFor: nil, to: proxy)

        XCTAssertEqual(proxy.calls, [.deleteBackward, .deleteBackward, .insert("Windows")])
        XCTAssertFalse(takesSpace)
    }

    /// A next word is written after the word and its space, which stay as they are.
    func testWriteEnglishPick_nextWord_writesAfterTheSpace() {
        let proxy = proxy(before: "This is the best ")

        let takesSpace = ActionHandler.writeEnglishPick("way", madeFor: nil, after: "best", to: proxy)

        XCTAssertEqual(proxy.calls, [.insert("way")])
        XCTAssertTrue(takesSpace)
    }

    /// The user typed on while the next words were still up: the pick writes nothing.
    func testWriteEnglishPick_nextWordAfterTheUserTypedOn_writesNothing() {
        let proxy = proxy(before: "This is the best w")

        let takesSpace = ActionHandler.writeEnglishPick("way", madeFor: nil, after: "best", to: proxy)

        XCTAssertEqual(proxy.calls, [])
        XCTAssertFalse(takesSpace)
    }

    /// A host that reports no context still gets the pick.
    func testWriteEnglishPick_noContext_inserts() {
        let proxy = proxy(before: nil)

        ActionHandler.writeEnglishPick("Windows", madeFor: nil, to: proxy)

        XCTAssertEqual(proxy.calls, [.insert("Windows")])
    }

    // MARK: - Space after the keyboard's own space

    private func spaceTakesOwnAutoSpace(
        armed: Bool = true,
        before: String? = "hello ",
        hasSelection: Bool = false,
    ) -> Bool {
        ActionHandler.shouldSwallowIdleSpace(
            isAutoSpaceSwapArmed: ActionHandler.swapsOwnSpace(
                armedBy: armed ? .english : nil,
                isCandidateSpacingOn: false,
            ),
            hasSelection: hasSelection,
            textBeforeCaret: before,
        )
    }

    /// A swiped or picked word comes with its space: Space right after it adds no second one,
    /// whatever the spacing settings say.
    func testSpaceTakesOwnAutoSpace_afterASwipedOrPickedWord() {
        XCTAssertTrue(spaceTakesOwnAutoSpace())
        XCTAssertTrue(spaceTakesOwnAutoSpace(before: "hello, "), "the space a punctuation swap put back")
    }

    func testSpaceTakesOwnAutoSpace_notForASpaceTheUserTyped() {
        XCTAssertFalse(spaceTakesOwnAutoSpace(armed: false))
    }

    func testSpaceTakesOwnAutoSpace_notWhenTheSpaceIsGoneOrTextIsSelected() {
        XCTAssertFalse(spaceTakesOwnAutoSpace(before: "hello"))
        XCTAssertFalse(spaceTakesOwnAutoSpace(before: "hello\n"))
        XCTAssertFalse(spaceTakesOwnAutoSpace(before: nil))
        XCTAssertFalse(spaceTakesOwnAutoSpace(hasSelection: true))
    }

    // MARK: - Auto-capitalisation

    private func startsCapitalized(_ before: String?, _ type: UITextAutocapitalizationType? = .sentences) -> Bool {
        ActionHandler.englishStartsCapitalized(textBeforeCaret: before, autocapitalizationType: type)
    }

    func testEnglishStartsCapitalized_atTheStartOfTheTextOrALine() {
        XCTAssertTrue(startsCapitalized(nil))
        XCTAssertTrue(startsCapitalized(""))
        XCTAssertTrue(startsCapitalized("   "))
        XCTAssertTrue(startsCapitalized("hello\n"))
        XCTAssertTrue(startsCapitalized("hello\n  "))
        XCTAssertTrue(startsCapitalized(nil, nil), "a field that names no capitalisation takes sentences")
    }

    /// Also after the period a double space wrote (`word. `), which no key typed.
    func testEnglishStartsCapitalized_afterTheEndOfASentenceAndASpace() {
        XCTAssertTrue(startsCapitalized("It leaves as is. "))
        XCTAssertTrue(startsCapitalized("Really? "))
        XCTAssertTrue(startsCapitalized("No!  "))
        XCTAssertTrue(startsCapitalized("He said \u{201C}no.\u{201D} "))
        XCTAssertTrue(startsCapitalized("(See below.) "))
    }

    func testEnglishStartsCapitalized_notInsideASentence() {
        XCTAssertFalse(startsCapitalized("hello "))
        XCTAssertFalse(startsCapitalized("hello, "))
        XCTAssertFalse(startsCapitalized("hello."), "no space yet: `e.g.`, a URL")
        XCTAssertFalse(startsCapitalized("H"), "Shift is spent after one letter")
        XCTAssertFalse(startsCapitalized("It leaves as is. I"))
        XCTAssertFalse(startsCapitalized("(hello) "))
    }

    func testEnglishStartsCapitalized_followsTheFieldsCapitalisation() {
        XCTAssertFalse(startsCapitalized("", UITextAutocapitalizationType.none))
        XCTAssertFalse(startsCapitalized("Hello. ", UITextAutocapitalizationType.none))
        XCTAssertTrue(startsCapitalized("hello ", .words))
        XCTAssertTrue(startsCapitalized("", .words))
        XCTAssertFalse(startsCapitalized("hello", .words))
        XCTAssertTrue(startsCapitalized("HELLO", .allCharacters))
    }

    // MARK: - Case after Backspace

    private func textAfterBackspace(
        reported: String?,
        deleting count: Int,
        from before: String,
        inserting inserted: String = "",
    ) -> String? {
        ActionHandler.englishTextBeforeCaret(
            reported: reported,
            after: ActionHandler.EnglishBackspaceEdit(deleting: count, from: before, inserting: inserted),
        )
    }

    /// A word swiped at the start of the text and taken back by Backspace: the host reports
    /// no text (or still the word) right after, and Shift must come back for the next word.
    func testCaseAfterBackspace_swipedWordTakenBackAtTheStart_capitalises() {
        let swiped = SwipedText.written(word: "Hello", hasLeadingSpace: false, hasTrailingSpace: true)
        XCTAssertEqual(swiped.documentDeleteCount(textBeforeCaret: "Hello "), 6)

        for reported in [nil, "Hello "] as [String?] {
            let text = textAfterBackspace(reported: reported, deleting: 6, from: "Hello ")
            XCTAssertEqual(text, "")
            XCTAssertTrue(startsCapitalized(text))
        }
    }

    func testCaseAfterBackspace_swipedWordTakenBackAfterASentence_capitalises() {
        let text = textAfterBackspace(reported: "Done. Hello ", deleting: 6, from: "Done. Hello ")
        XCTAssertEqual(text, "Done. ")
        XCTAssertTrue(startsCapitalized(text))
    }

    func testCaseAfterBackspace_swipedWordTakenBackMidSentence_staysLowerCase() {
        let text = textAfterBackspace(reported: nil, deleting: 6, from: "I said hello ")
        XCTAssertEqual(text, "I said ")
        XCTAssertFalse(startsCapitalized(text))
    }

    /// A plain Backspace: the last letter of the text goes, so the field is empty again.
    func testCaseAfterBackspace_lastLetterDeleted_capitalises() {
        XCTAssertTrue(startsCapitalized(textAfterBackspace(reported: nil, deleting: 1, from: "H")))
        XCTAssertTrue(startsCapitalized(textAfterBackspace(reported: "Hi. a", deleting: 1, from: "Hi. a")))
        XCTAssertFalse(startsCapitalized(textAfterBackspace(reported: "Hi. ", deleting: 1, from: "Hi. ")))
    }

    /// An auto-correction taken back writes the typed word and its space in place of the
    /// correction.
    func testCaseAfterBackspace_autocorrectionTakenBack() {
        let text = textAfterBackspace(reported: nil, deleting: 4, from: "say the ", inserting: "teh ")
        XCTAssertEqual(text, "say teh ")
        XCTAssertFalse(startsCapitalized(text))
    }

    /// A host that has caught up with the Backspace is believed; without a Backspace the
    /// report is all there is.
    func testCaseAfterBackspace_freshReportWins() {
        XCTAssertEqual(textAfterBackspace(reported: "Done. ", deleting: 1, from: "Done. a"), "Done. ")
        XCTAssertEqual(ActionHandler.englishTextBeforeCaret(reported: "hello ", after: nil), "hello ")
        XCTAssertNil(ActionHandler.englishTextBeforeCaret(reported: nil, after: nil))
    }

    // MARK: - Auto-correction gate

    func testAllowsEnglishAutocorrection_inOrdinaryTextFields() {
        XCTAssertTrue(ActionHandler.allowsEnglishAutocorrection(autocorrectionType: nil, keyboardType: nil))
        XCTAssertTrue(ActionHandler.allowsEnglishAutocorrection(autocorrectionType: .default, keyboardType: .default))
        XCTAssertTrue(ActionHandler.allowsEnglishAutocorrection(autocorrectionType: .yes, keyboardType: .webSearch))
    }

    func testAllowsEnglishAutocorrection_notWhereTheFieldTurnsItOffOrTakesAnAddress() {
        XCTAssertFalse(ActionHandler.allowsEnglishAutocorrection(autocorrectionType: .no, keyboardType: .default))
        XCTAssertFalse(ActionHandler.allowsEnglishAutocorrection(autocorrectionType: .default, keyboardType: .URL))
        XCTAssertFalse(ActionHandler.allowsEnglishAutocorrection(autocorrectionType: .yes, keyboardType: .emailAddress))
        XCTAssertFalse(ActionHandler.allowsEnglishAutocorrection(autocorrectionType: nil, keyboardType: .numberPad))
    }

    private func proxy(before: String?, after: String? = nil) -> RecordingTextDocumentProxy {
        let proxy = RecordingTextDocumentProxy()
        proxy.textBeforeCaret = before
        proxy.textAfterCaret = after
        return proxy
    }
}
