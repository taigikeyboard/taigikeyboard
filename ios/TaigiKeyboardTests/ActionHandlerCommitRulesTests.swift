// Pins the commit rules the platform still owns: the §42 split-cell marker the
// render guard and the tap's `CommitScript` share (a defective marker is declined
// by `CandidateCellScript.marker`, so both fall back to the lead together), and
// the auto-space verdict of the one commit the engine does not resolve (an
// English word). Android parity: `AutoSpaceVerdictTest`.

import KeyboardKit
@testable import TaigiKeyboard
import XCTest

final class ActionHandlerCommitRulesTests: XCTestCase {
    // MARK: - Marker recognition (render guard + commit script share it)

    /// `CandidateCellScript.marker` is the ONE predicate deciding "this is a §42
    /// split cell". A wire defect resolves to nil so the render guard
    /// (`suggestionToHandle`) and the tap (`commitScript(for:)`) fall back to the
    /// lead together — a marker honoured by one and declined by the other would
    /// skip the swap rewrite and then commit a script the cell does not show.
    func testMarker_recognizesOnlyKnownMarkersWithAPayload() {
        XCTAssertEqual(
            CandidateCellScript.marker(for: markedCell(CandidateCellScript.hanji, text: "台語")),
            CandidateCellScript.hanji,
        )
        XCTAssertEqual(
            CandidateCellScript.marker(for: markedCell(CandidateCellScript.roman, text: "tâi-gí")),
            CandidateCellScript.roman,
        )
        XCTAssertNil(
            CandidateCellScript.marker(for: markedCell("both", text: "tâi-gí")),
            "unknown marker value — not a split cell",
        )
        XCTAssertNil(
            CandidateCellScript.marker(for: markedCell(CandidateCellScript.hanji, text: "")),
            "marker without a payload to commit — not a split cell",
        )
        XCTAssertNil(
            CandidateCellScript.marker(for: AutocompleteSuggestion(text: "tâi-gí", title: "tâi-gí", subtitle: "台語")),
            "unmarked dual-script suggestion",
        )
    }

    // MARK: - Double-space period

    /// trace: `ActionHandler.doubleSpaceTrailingSpaces` — the spaces the period
    /// replaces: "a " one (the first press), "a  " two (a space already after
    /// the word, then the first press), and every one of a longer run, so
    /// `word     ` becomes `word. `. U+3000 and a newline are not ASCII
    /// spaces. Mirrors Android
    /// `doubleSpaceTrailingSpaces counts the ASCII spaces the text ends in`.
    func testDoubleSpaceTrailingSpaces_countsTheASCIISpacesTheTextEndsIn() {
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: "a "), 1)
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: "a  "), 2)
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: "word     "), 5)
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: "a" + String(repeating: " ", count: 200)), 200)
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: "\u{20895}  "), 2)
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: "ab"), 0)
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: ""), 0)
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: "a \u{3000}"), 0)
        XCTAssertEqual(ActionHandler.doubleSpaceTrailingSpaces(in: "a\n "), 1)
    }

    /// The tail holds every trailing space and the whole Character before
    /// them, however many spaces, so the rule sees what the period follows.
    /// Mirrors Android `doubleSpaceTail holds every trailing space and the
    /// code point before them`.
    func testDoubleSpaceTail_holdsEveryTrailingSpaceAndTheCharacterBeforeThem() {
        XCTAssertEqual(ActionHandler.doubleSpaceTail(of: "word "), "d ")
        XCTAssertEqual(ActionHandler.doubleSpaceTail(of: "word     "), "d     ")
        XCTAssertEqual(ActionHandler.doubleSpaceTail(of: "o\u{0358}  "), "o\u{0358}  ")
        XCTAssertEqual(ActionHandler.doubleSpaceTail(of: "a\u{20895}   "), "\u{20895}   ")
        XCTAssertEqual(ActionHandler.doubleSpaceTail(of: "word.   "), ".   ")
        XCTAssertEqual(ActionHandler.doubleSpaceTail(of: "   "), "   ")
        XCTAssertEqual(ActionHandler.doubleSpaceTail(of: "word"), "d")
        XCTAssertEqual(ActionHandler.doubleSpaceTail(of: ""), "")
    }

    // MARK: - Auto-space verdict (the §42 refactor's shared predicate)

    /// Mirrors Android `shouldAppendAutoSpace_requiresSettingAndNoHyphenTail`.
    func testShouldAppendAutoSpace_requiresSettingAndNoHyphenTail() {
        XCTAssertTrue(ActionHandler.shouldAppendAutoSpace(isAutoSpaceEnabled: true, documentText: "tâi-gí"))
        XCTAssertFalse(
            ActionHandler.shouldAppendAutoSpace(isAutoSpaceEnabled: false, documentText: "tâi-gí"),
            "setting off",
        )
        XCTAssertFalse(
            ActionHandler.shouldAppendAutoSpace(isAutoSpaceEnabled: true, documentText: "tâi-"),
            "trailing hyphen = 連字 continuation, keep composing",
        )
    }

    /// Either setting spaces a candidate commit. Mirrors Android
    /// `INVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS_eitherSettingSpaces`.
    func testINVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS_eitherSettingSpaces() {
        XCTAssertTrue(ActionHandler.spacesCandidateCommits(isAutoSpaceEnabled: true, isOutputBothScripts: false))
        XCTAssertTrue(
            ActionHandler.spacesCandidateCommits(isAutoSpaceEnabled: false, isOutputBothScripts: true),
            "brackets on, Auto-Space off",
        )
        XCTAssertTrue(ActionHandler.spacesCandidateCommits(isAutoSpaceEnabled: true, isOutputBothScripts: true))
        XCTAssertFalse(
            ActionHandler.spacesCandidateCommits(isAutoSpaceEnabled: false, isOutputBothScripts: false),
            "neither setting",
        )
    }

    /// A joiner takes the auto space's place outside English, unless the Space
    /// separator wants that space (`hōo ·guá`).
    func test_joinerReplacesAutoSpace_exceptInEnglishAndUnderTheSpaceSeparator() {
        for separator in [SyllableSeparator.hyphen, .noSeparator] {
            XCTAssertTrue(ActionHandler.joinerReplacesAutoSpace(isEnglishMode: false, syllableSeparator: separator))
            XCTAssertFalse(ActionHandler.joinerReplacesAutoSpace(isEnglishMode: true, syllableSeparator: separator))
        }
        XCTAssertFalse(ActionHandler.joinerReplacesAutoSpace(isEnglishMode: false, syllableSeparator: .space))
    }

    // MARK: - Helpers

    private func markedCell(_ marker: String, text: String) -> AutocompleteSuggestion {
        AutocompleteSuggestion(
            text: text,
            title: text,
            subtitle: nil,
            additionalInfo: [CandidateCellScript.infoKey: marker],
        )
    }
}
