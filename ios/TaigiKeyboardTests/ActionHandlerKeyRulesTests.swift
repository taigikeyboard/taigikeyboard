// Pins the pure key rules ActionHandler shares with Android TextInputKeyHandler.kt:
// the action-field Return, single-shot Shift consumption, which keys keep
// the auto-space arm, and first-idle-Space swallowing.

import KeyboardKit
@testable import TaigiKeyboard
import UIKit
import XCTest

final class ActionHandlerKeyRulesTests: XCTestCase {
    func testActionReturnKey_actionLabels_areActions() {
        let actions: [UIReturnKeyType] = [
            .go, .google, .join, .next, .route, .search, .send, .yahoo, .done, .emergencyCall, .continue,
        ]
        for type in actions {
            XCTAssertTrue(ActionHandler.isActionReturnKey(type), "\(type.rawValue)")
        }
    }

    func testActionReturnKey_defaultOrUnknown_isNewline() {
        XCTAssertFalse(ActionHandler.isActionReturnKey(.default))
        XCTAssertFalse(ActionHandler.isActionReturnKey(nil))
    }

    func testConsumesSingleShift_casedLettersOnly() {
        // U+10400 DESERET CAPITAL LONG I — a scalar, as Android reads a code point.
        for char in ["a", "Z", "á", "o\u{0358}", "\u{10400}"] {
            XCTAssertTrue(ActionHandler.consumesSingleShift(char), char)
        }
        for char in ["-", "2", "8", "ㄅ", "ˋ", "", "."] {
            XCTAssertFalse(ActionHandler.consumesSingleShift(char), char)
        }
    }

    func testKeepsAutoSpaceArm_shiftPageTranslateAndCycleKeyOnly() {
        // trace: `keepsAutoSpaceArm` — `.shift`, every `.keyboardType`, `.custom("translate")`,
        // `.goodTaigi`, `.goodTaigiEnglish` and the TPS ↻ key write nothing; another custom action, character, space or backspace
        // writes or leaves the document path.
        let keeps: [KeyboardAction] = [
            .shift(.lowercased), .keyboardType(.numeric),
            .keyboardType(.symbolic), .keyboardType(.alphabetic), .keyboardType(.emojis),
            .custom(named: "translate"), .goodTaigi, .goodTaigiEnglish,
            .character(CustomLayout.cycleKey),
        ]
        for action in keeps {
            XCTAssertTrue(ActionHandler.keepsAutoSpaceArm(action), "\(action)")
        }
        let writes: [KeyboardAction] = [.custom(named: "other"), .character("…"), .character("?"), .space, .backspace]
        for action in writes {
            XCTAssertFalse(ActionHandler.keepsAutoSpaceArm(action), "\(action)")
        }
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
    func testINVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE_requiresArmNoSelectionAndSpace() {
        XCTAssertTrue(ActionHandler.shouldSwallowIdleSpace(isAutoSpaceSwapArmed: true, hasSelection: false, textBeforeCaret: "guá "))
        XCTAssertTrue(ActionHandler.shouldSwallowIdleSpace(isAutoSpaceSwapArmed: true, hasSelection: false, textBeforeCaret: " "))

        XCTAssertFalse(ActionHandler.shouldSwallowIdleSpace(isAutoSpaceSwapArmed: false, hasSelection: false, textBeforeCaret: "guá "))
        XCTAssertFalse(ActionHandler.shouldSwallowIdleSpace(isAutoSpaceSwapArmed: true, hasSelection: true, textBeforeCaret: "guá "))
        XCTAssertFalse(ActionHandler.shouldSwallowIdleSpace(isAutoSpaceSwapArmed: true, hasSelection: false, textBeforeCaret: nil))
        XCTAssertFalse(ActionHandler.shouldSwallowIdleSpace(isAutoSpaceSwapArmed: true, hasSelection: false, textBeforeCaret: ""))
        XCTAssertFalse(ActionHandler.shouldSwallowIdleSpace(isAutoSpaceSwapArmed: true, hasSelection: false, textBeforeCaret: "guá"))
        // Combining mark on a space is one grapheme cluster, not a plain space.
        XCTAssertFalse(ActionHandler.shouldSwallowIdleSpace(isAutoSpaceSwapArmed: true, hasSelection: false, textBeforeCaret: " \u{0301}"))
    }

    func testIsAsciiDigit_acceptsAsciiDigitsOnly() {
        for digit in "0123456789" {
            XCTAssertTrue(ActionHandler.isAsciiDigit(String(digit)), String(digit))
        }
        for excluded in ["０", "５", "²", "①", "٣", "a", "我", " ", ""] {
            XCTAssertFalse(ActionHandler.isAsciiDigit(excluded), excluded)
        }
    }

    func testDoubleSpacePeriodLookbehind_promotesOwnNbspOnlyWhenFlagged() {
        XCTAssertEqual(ActionHandler.doubleSpacePeriodLookbehind(context: "guá\u{00A0}", wasOwnNbsp: true), "á ")
        XCTAssertEqual(ActionHandler.doubleSpacePeriodLookbehind(context: "guá\u{00A0}", wasOwnNbsp: false), "á\u{00A0}")
        XCTAssertEqual(ActionHandler.doubleSpacePeriodLookbehind(context: "guá ", wasOwnNbsp: false), "á ")
    }
}
