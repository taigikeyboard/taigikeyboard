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

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    func testINVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN_predictionSwallowRequiresVerdictArmNoMarkedTextNoSelectionAndSpace() {
        XCTAssertTrue(
            ActionHandler.shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace: true,
                isAutoSpaceSwapArmed: true,
                hasMarkedText: false,
                hasSelection: false,
                textBeforeCaret: "tsia̍h ",
            ),
        )
        XCTAssertFalse(
            ActionHandler.shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace: false,
                isAutoSpaceSwapArmed: true,
                hasMarkedText: false,
                hasSelection: false,
                textBeforeCaret: "tsia̍h ",
            ),
            "engine verdict must be true",
        )
        XCTAssertFalse(
            ActionHandler.shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace: true,
                isAutoSpaceSwapArmed: false,
                hasMarkedText: false,
                hasSelection: false,
                textBeforeCaret: "tsia̍h ",
            ),
            "auto-space arm and spacing setting must be active",
        )
        XCTAssertFalse(
            ActionHandler.shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace: true,
                isAutoSpaceSwapArmed: true,
                hasMarkedText: true,
                hasSelection: false,
                textBeforeCaret: "tsia̍h ",
            ),
            "must not swallow when marked text is active",
        )
        XCTAssertFalse(
            ActionHandler.shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace: true,
                isAutoSpaceSwapArmed: true,
                hasMarkedText: false,
                hasSelection: true,
                textBeforeCaret: "tsia̍h ",
            ),
            "must not swallow when text is selected",
        )
        for before in [nil, "", "tsia̍h"] {
            XCTAssertFalse(
                ActionHandler.shouldSwallowPredictionSpace(
                    swallowsPrecedingAutoSpace: true,
                    isAutoSpaceSwapArmed: true,
                    hasMarkedText: false,
                    hasSelection: false,
                    textBeforeCaret: before,
                ),
                "must require space before caret: \(String(describing: before))",
            )
        }
    }

    func testCharAfterSuppressesTrailingSpace_whitespaceNbspAndAttachingPunctOnly() {
        for after in [" ", "\u{00A0}", "\t", "\u{3000}", ",", "，", "。", "？"] {
            XCTAssertTrue(
                ActionHandler.charAfterSuppressesTrailingSpace(after),
                "expected suppress for \(after.debugDescription)",
            )
        }
        for after in ["", "(", "a", "\n", "\r", "\u{000B}", "\u{000C}", "\u{0085}", "\u{2028}", "\u{2029}"] {
            XCTAssertFalse(
                ActionHandler.charAfterSuppressesTrailingSpace(after),
                "expected no suppress for \(after.debugDescription)",
            )
        }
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
