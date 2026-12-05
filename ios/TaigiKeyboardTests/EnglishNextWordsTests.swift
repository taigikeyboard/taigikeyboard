// Pins the English next words: how the list is read, what the bundled list offers, when the strip
// offers them and in which case, and the edit a next-word pick makes.

import KeyboardKit
@testable import TaigiKeyboard
import XCTest

final class EnglishNextWordsTests: XCTestCase {
    private let list = EnglishNextWords(lines: """
    # a comment
    the\tsame first following most world
    I\thave am was
    no tab here
    empty\t
    the\tnever read
    """)

    private func strip(
        _ text: String,
        isEnabled: Bool = true,
        startsCapitalized: Bool = false,
        nextWords: EnglishNextWords? = nil,
    ) -> [String] {
        EnglishAutocompleteService.nextWordStrip(
            after: EnglishWordEdit.fragment(before: text),
            isEnabled: isEnabled,
            startsCapitalized: startsCapitalized,
            nextWords: nextWords ?? list,
        )
    }

    // MARK: - Reading

    func testInit_skipsCommentsAndLinesThatDoNotParse() {
        XCTAssertFalse(list.isEmpty)
        XCTAssertEqual(list.next(after: "no tab here", limit: 3), [])
        XCTAssertEqual(list.next(after: "empty", limit: 3), [])
        XCTAssertTrue(EnglishNextWords(lines: "# nothing\n").isEmpty)
        XCTAssertTrue(EnglishNextWords.empty.isEmpty)
    }

    func testNext_likeliestFirstUpToTheLimit() {
        XCTAssertEqual(list.next(after: "the", limit: 3), ["same", "first", "following"], "a second line is ignored")
        XCTAssertEqual(list.next(after: "the", limit: 9).count, 5)
        XCTAssertEqual(list.next(after: "the", limit: 0), [])
    }

    func testNext_whateverTheCaseOfTheWord() {
        XCTAssertEqual(list.next(after: "The", limit: 1), ["same"])
        XCTAssertEqual(list.next(after: "THE", limit: 1), ["same"])
        XCTAssertEqual(list.next(after: "i", limit: 2), ["have", "am"])
    }

    func testNext_unknownWord_isEmpty() {
        XCTAssertEqual(list.next(after: "taigi", limit: 3), [])
        XCTAssertEqual(list.next(after: "", limit: 3), [])
        XCTAssertEqual(EnglishNextWords.empty.next(after: "the", limit: 3), [])
    }

    // MARK: - Case

    func testCased_capitalisesTheFirstLetterAtTheStartOfASentence() {
        XCTAssertEqual(EnglishNextWords.cased(["same", "I", "first"], startsCapitalized: true), ["Same", "I", "First"])
        XCTAssertEqual(EnglishNextWords.cased(["same", "I"], startsCapitalized: false), ["same", "I"])
    }

    // MARK: - Strip

    func testNextWordStrip_afterAWordAndItsSpace() {
        XCTAssertEqual(strip("This is the "), ["same", "first", "following"])
        XCTAssertEqual(strip("the  "), ["same", "first", "following"], "a second space still follows the word")
    }

    func testNextWordStrip_capitalisedWhenTheNextWordStartsCapitalised() {
        XCTAssertEqual(strip("the ", startsCapitalized: true), ["Same", "First", "Following"])
    }

    func testNextWordStrip_settingOff_offersNothing() {
        XCTAssertEqual(strip("This is the ", isEnabled: false), [])
    }

    func testNextWordStrip_notWhileTypingNorAfterAMarkOrALineBreak() {
        XCTAssertEqual(strip("the"), [], "the word is still being typed")
        XCTAssertEqual(strip("the, "), [])
        XCTAssertEqual(strip("the. "), [])
        XCTAssertEqual(strip("the\n"), [])
        XCTAssertEqual(strip(""), [])
        XCTAssertEqual(strip("Taigi "), [], "a word the list does not hold")
    }

    // MARK: - Pick

    private func insertion(
        _ pick: String,
        after word: String,
        before: String?,
        followedBy textAfterCaret: String? = nil,
    ) -> EnglishWordEdit.Replacement? {
        EnglishWordEdit.nextWordInsertion(
            pick: pick,
            previousWord: word,
            textBeforeCaret: before,
            textAfterCaret: textAfterCaret,
        )
    }

    func testNextWordInsertion_writesAfterTheSpaceAndAddsOne() {
        XCTAssertEqual(
            insertion("way", after: "best", before: "This is the best "),
            .init(deleteCount: 0, insertText: "way", appendsSpace: true),
        )
        XCTAssertEqual(
            insertion("way", after: "best", before: "the best ", followedBy: " ever"),
            .init(deleteCount: 0, insertText: "way", appendsSpace: false),
            "no space before more text",
        )
    }

    /// The user typed on, or the caret moved: the stale strip writes nothing.
    func testNextWordInsertion_wordOrSpaceGone_writesNothing() {
        XCTAssertNil(insertion("way", after: "best", before: "the best w"))
        XCTAssertNil(insertion("way", after: "best", before: "the best"))
        XCTAssertNil(insertion("way", after: "best", before: "the worst "))
        XCTAssertNil(insertion("way", after: "best", before: "the best. "))
        XCTAssertNil(insertion("way", after: "best", before: nil))
    }

    // MARK: - Bundled list

    /// The list is a resource of the app the tests are hosted in, generated with
    /// `ios/tools/build_swipe_lexicons.py` from the SymSpell bigram dictionary.
    func testBundledList_offersTheLikelyNextWords() {
        let bundled = EnglishNextWords.read(from: .main)

        XCTAssertFalse(bundled.isEmpty)
        XCTAssertEqual(bundled.next(after: "the", limit: 3), ["same", "first", "following"])
        XCTAssertEqual(bundled.next(after: "best", limit: 3), ["of", "to", "in"])
        XCTAssertEqual(bundled.next(after: "is", limit: 3), ["a", "the", "not"], "one-letter words may follow")
        XCTAssertEqual(bundled.next(after: "I", limit: 2), ["have", "am"])
        XCTAssertEqual(bundled.next(after: "thank", limit: 1), ["you"])
        XCTAssertEqual(bundled.next(after: "zzzz", limit: 3), [])
        XCTAssertEqual(strip("This is the best ", nextWords: bundled), ["of", "to", "in"])
    }

    /// `This is the best ` typed: `best` is a known word, so nothing corrects it and the next
    /// words take the strip, where it used to show `breast` and `beat`.
    func testBundledList_afterATypedKnownWord_theNextWordsTakeTheStrip() {
        let frequencies = EnglishWordFrequencies.read(from: .main)
        let isKnownWord = EnglishTypoModel.isKnownWord("best", rarity: frequencies.rarity(of:))
        XCTAssertTrue(isKnownWord)

        let corrections = EnglishTypoModel.suggestions(
            typed: "best",
            isWordFinished: true,
            isKnownWord: isKnownWord,
            expansion: nil,
            names: [],
            completions: [],
            guesses: ["breast", "beat"],
            rarity: frequencies.rarity(of:),
        )
        XCTAssertEqual(corrections, [])
        XCTAssertEqual(strip("This is the best ", nextWords: EnglishNextWords.read(from: .main)), ["of", "to", "in"])
    }

    /// `This is the best ` swiped: `best` and its best alternative stay, the next words follow,
    /// each tapped through its own path.
    func testBundledList_afterASwipedWord_theNextWordsFollowTheBestAlternative() {
        let next = strip("This is the best ", nextWords: EnglishNextWords.read(from: .main))
        let swiped = EnglishAutocompleteService.swipeStrip(
            word: "best",
            alternatives: ["breast", "beat", "jersey"],
            nextWords: next,
        )

        XCTAssertEqual(swiped.map(\.text), ["best", "breast", "of", "to"])
        XCTAssertEqual(swiped[1].additionalInfo[EnglishWordEdit.wordInfoKey], "best", "replaces the swiped word")
        XCTAssertEqual(swiped[2].additionalInfo[EnglishWordEdit.previousWordInfoKey], "best", "written after it")
        XCTAssertEqual(
            EnglishAutocompleteService.swipeStrip(
                word: "best",
                alternatives: ["breast", "beat", "jersey"],
                nextWords: strip("This is the best ", isEnabled: false, nextWords: EnglishNextWords.read(from: .main)),
            ).map(\.text),
            ["best", "breast", "beat", "jersey"],
            "setting off: every alternative",
        )
    }
}
