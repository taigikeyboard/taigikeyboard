// Pins what the English strip takes from the system's supplementary lexicon.

@testable import TaigiKeyboard
import XCTest

final class EnglishUserLexiconTests: XCTestCase {
    private let lexicon = EnglishUserLexicon(entries: [
        .init(userInput: "omw", documentText: "On my way!"),
        .init(userInput: "gregory", documentText: "Gregory"),
        .init(userInput: "Bîng Lîm-Ông", documentText: "Bîng Lîm-Ông"),
        .init(userInput: "gretchen", documentText: "Gretchen"),
        .init(userInput: "omw", documentText: "Second entry loses"),
        .init(userInput: "", documentText: "ignored"),
    ])

    func testContains_shortcutsNamesAndTheirWords_whateverTheCase() {
        XCTAssertTrue(lexicon.contains("omw"))
        XCTAssertTrue(lexicon.contains("OMW"))
        XCTAssertTrue(lexicon.contains("Gregory"))
        XCTAssertTrue(lexicon.contains("bîng"))
        XCTAssertTrue(lexicon.contains("lîm-ông"))
        XCTAssertTrue(lexicon.contains("way"), "a word of a replacement is the user's own too")
        XCTAssertFalse(lexicon.contains("teh"))
        XCTAssertFalse(lexicon.contains("ignored"))
        XCTAssertFalse(EnglishUserLexicon.empty.contains("omw"))
    }

    func testExpansion_wholeWordOnly_andNotWhenItReadsAsTyped() {
        XCTAssertEqual(lexicon.expansion(for: "omw"), "On my way!")
        XCTAssertEqual(lexicon.expansion(for: "Omw"), "On my way!")
        XCTAssertEqual(lexicon.expansion(for: "gregory"), "Gregory")
        XCTAssertNil(lexicon.expansion(for: "Gregory"))
        XCTAssertNil(lexicon.expansion(for: "om"))
        XCTAssertNil(lexicon.expansion(for: "teh"))
    }

    func testCompletions_entriesThePrefixBegins_inTheSystemsOrder() {
        XCTAssertEqual(lexicon.completions(for: "gre", limit: 3), ["Gregory", "Gretchen"])
        XCTAssertEqual(lexicon.completions(for: "GRE", limit: 1), ["Gregory"])
        XCTAssertEqual(lexicon.completions(for: "om", limit: 3), ["On my way!", "Second entry loses"])
        XCTAssertEqual(lexicon.completions(for: "gregory", limit: 3), [], "a finished entry is an expansion")
        XCTAssertEqual(lexicon.completions(for: "g", limit: 3), [], "one letter would list every contact")
        XCTAssertEqual(lexicon.completions(for: "zz", limit: 3), [])
    }
}
