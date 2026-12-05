// Pins what a punctuation mark does with the space the keyboard wrote itself after a word (a
// swiped English word, an English pick, a Taigi candidate or prediction under Auto-Space): the
// mark goes onto the word, and which arm lets it. A space the user typed is never armed, so it is
// never taken. The engine's roster of marks is pinned in `phonetics::punctuation`.

@testable import TaigiKeyboard
import XCTest

@MainActor
final class ActionHandlerOwnSpaceTests: XCTestCase {
    private func written(
        _ char: String,
        before: String? = "have ",
        replacesWithJoiner: Bool = false,
        hasSelection: Bool = false,
    ) -> String? {
        ActionHandler.punctuationOverOwnSpace(
            char,
            replacesWithJoiner: replacesWithJoiner,
            textBeforeCaret: before,
            hasSelection: hasSelection,
        )
    }

    // MARK: - What the mark writes over the space

    /// `have ` + `？` → `have？`: a full-width mark takes the space's place and leaves none.
    func testPunctuationOverOwnSpace_fullWidthMarkLeavesNoSpace() {
        for mark in ["？", "！", "。", "，", "、", "：", "；", "）", "」", "』", "】"] {
            XCTAssertEqual(written(mark), mark, mark)
        }
    }

    /// `have ` + `?` → `have? `: a half-width mark puts the space back after itself.
    func testPunctuationOverOwnSpace_halfWidthMarkKeepsOneSpaceAfterIt() {
        for mark in ["?", "!", ".", ",", ":", ";", ")", "]"] {
            XCTAssertEqual(written(mark), mark + " ", mark)
        }
    }

    /// `have? ` + `!` → `have?! `: the space the swap put back is swapped again.
    func testPunctuationOverOwnSpace_chainsOverTheSpaceASwapPutBack() {
        XCTAssertEqual(written("!", before: "have? "), "! ")
        XCTAssertEqual(written("？", before: "have, "), "？")
    }

    /// Opening brackets and quotes, letters, digits and symbols keep the space before them.
    func testPunctuationOverOwnSpace_notForOpenersAndOtherCharacters() {
        for char in ["(", "（", "「", "『", "\"", "'", "a", "1", "@", "-", " ", ""] {
            XCTAssertNil(written(char), char)
        }
    }

    func testPunctuationOverOwnSpace_notWhenTheSpaceIsGoneOrTextIsSelected() {
        XCTAssertNil(written("？", before: "have"))
        XCTAssertNil(written("？", before: "have\n"))
        XCTAssertNil(written("？", before: ""))
        XCTAssertNil(written("？", before: nil))
        XCTAssertNil(written("？", hasSelection: true), "the mark replaces the selection")
        XCTAssertNil(written("?", hasSelection: true))
    }

    /// The khinsiann dot binds the next syllable: it takes the space's place where the caller
    /// lets a joiner do so (a Taigi mode, no Space separator), and is plain text elsewhere.
    func testPunctuationOverOwnSpace_joinerOnlyWhereTheCallerAllowsIt() {
        XCTAssertEqual(written("\u{00B7}", before: "hōo ", replacesWithJoiner: true), "\u{00B7}")
        XCTAssertNil(written("\u{00B7}", before: "hōo ", replacesWithJoiner: false))
        XCTAssertEqual(written("？", replacesWithJoiner: true), "？")
    }

    // MARK: - Which arm lets the mark take the space

    /// A space the user typed arms nothing: `have` + Space + `？` stays `have ？`.
    func testSwapsOwnSpace_neverWithoutAnArm() {
        XCTAssertFalse(ActionHandler.swapsOwnSpace(armedBy: nil, isCandidateSpacingOn: true))
        XCTAssertFalse(ActionHandler.swapsOwnSpace(armedBy: nil, isCandidateSpacingOn: false))
    }

    /// The space after a swiped or picked English word asked no setting and asks none for its
    /// swap, in whatever mode the mark is typed: a flick to a Taigi mode in between (where
    /// Auto-Space is off by default) used to leave `have ？`.
    func testSwapsOwnSpace_englishArmAsksNoSetting() {
        XCTAssertTrue(ActionHandler.swapsOwnSpace(armedBy: .english, isCandidateSpacingOn: false))
        XCTAssertTrue(ActionHandler.swapsOwnSpace(armedBy: .english, isCandidateSpacingOn: true))
    }

    /// The space after a Taigi commit is swapped only while a setting that spaces commits is on.
    func testSwapsOwnSpace_taigiArmAsksTheSpacingSettingLive() {
        XCTAssertTrue(ActionHandler.swapsOwnSpace(armedBy: .candidateSpacing, isCandidateSpacingOn: true))
        XCTAssertFalse(ActionHandler.swapsOwnSpace(armedBy: .candidateSpacing, isCandidateSpacingOn: false))
    }

    /// Almost every keystroke has no arm: the settings are not read for it.
    func testSwapsOwnSpace_readsTheSettingOnlyForATaigiArm() {
        var reads = 0
        func setting() -> Bool {
            reads += 1
            return true
        }
        _ = ActionHandler.swapsOwnSpace(armedBy: nil, isCandidateSpacingOn: setting())
        _ = ActionHandler.swapsOwnSpace(armedBy: .english, isCandidateSpacingOn: setting())
        XCTAssertEqual(reads, 0)
        _ = ActionHandler.swapsOwnSpace(armedBy: .candidateSpacing, isCandidateSpacingOn: setting())
        XCTAssertEqual(reads, 1)
    }

    // MARK: - Space after a Taigi pick's own space

    /// `tâi-gí ` (candidate + auto space) + Space stays `tâi-gí `: the same rule as in English,
    /// asked in every mode, with the arm that wrote the space.
    func testSpaceTakesOwnAutoSpace_afterATaigiPick() {
        XCTAssertTrue(ActionHandler.shouldSwallowIdleSpace(
            isAutoSpaceSwapArmed: ActionHandler.swapsOwnSpace(armedBy: .candidateSpacing, isCandidateSpacingOn: true),
            hasSelection: false,
            textBeforeCaret: "tâi-gí ",
        ))
        XCTAssertFalse(ActionHandler.shouldSwallowIdleSpace(
            isAutoSpaceSwapArmed: ActionHandler.swapsOwnSpace(armedBy: .candidateSpacing, isCandidateSpacingOn: false),
            hasSelection: false,
            textBeforeCaret: "tâi-gí ",
        ), "the spacing settings were switched off")
        XCTAssertFalse(ActionHandler.shouldSwallowIdleSpace(
            isAutoSpaceSwapArmed: ActionHandler.swapsOwnSpace(armedBy: nil, isCandidateSpacingOn: true),
            hasSelection: false,
            textBeforeCaret: "tâi-gí ",
        ), "a space the user typed")
    }
}
