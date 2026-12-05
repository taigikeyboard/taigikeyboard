import CoreGraphics
@testable import TaigiKeyboard
import XCTest

/// Pins the split keyboard: where each row breaks and the gap between the halves
/// (`SplitKeyboardLayout`), the Automatic trigger (`SplitKeyboardTrigger`) and the setting
/// (`SplitKeyboardMode`; its storage is in `SettingsKeyTests`). Expected halves are traced by hand
/// from `TaigiLayouts` and the key weights (letter 1, Shift / Backspace / 123 / emoji / globe 1.3,
/// Return 1.5, 文 2 on PhahTaigi and MOE 1 and 1.5 elsewhere, space 0).
final class SplitKeyboardTests: XCTestCase {
    private typealias Metrics = SplitKeyboardTrigger.Metrics

    // MARK: - Halves of the built-in rows

    func testSplitKeyboardLayout_qwertyLetterRows_splitLikeTheIPadKeyboard() {
        let rows = TaigiLayouts.Alphabetic.qwerty_TL_iPhone
        // 10 letters: 5 | 5.
        assertHalves(of: rows[1], left: chars("qwert"), right: chars("yuiop"))
        // 9 letters: a 4.5 | 4.5 tie puts the extra key on the left.
        assertHalves(of: rows[2], left: chars("asdfg"), right: chars("hjkl"))
        // Shift 1.3 + z x c v = 5.3 against b n m + Backspace 1.3 = 4.3; the other split is the same
        // imbalance the other way, and the tie goes left.
        assertHalves(of: rows[3], left: [.shift] + chars("zxcv"), right: chars("bnm") + [.backspace])
    }

    func testSplitKeyboardLayout_tlBottomRow_givesEachHalfASpaceBar() {
        // Without the space: 123 1.3, emoji 1.3, ',' 1 | '-' 1, 文 1.5, Return 1.5 (3.6 | 4.0) beats
        // any other split; the space sat right after ',' so it stays left and the right half gets one.
        assertHalves(
            of: TaigiLayouts.Alphabetic.qwerty_TL_iPhone[4],
            left: [.numeric, .emoji, .char(",", fullWidth: "，"), .space],
            right: [.space, .char("-"), .translate, .return],
        )
    }

    func testSplitKeyboardLayout_englishBottomRow_givesEachHalfASpaceBar() {
        // 123 1.3 + emoji 1.3 | Return 1.5 (2.6 | 1.5) beats 1.3 | 2.8.
        assertHalves(
            of: TaigiLayouts.Alphabetic.qwerty_English_iPhone[4],
            left: [.numeric, .emoji, .space],
            right: [.space, .return],
        )
    }

    func testSplitKeyboardLayout_phahTaigiBottomRow_weighsTheWiderTranslateKey() {
        // Without the space: 123 1.3 + emoji 1.3 | 文 2 + Return 1.5 (2.6 | 3.5) beats 3.9 | 1.5.
        assertHalves(
            of: TaigiLayouts.Alphabetic.phahTaigi_iPhone[4],
            layoutType: .phahTaigi,
            left: [.numeric, .emoji, .space],
            right: [.space, .translate, .return],
        )
    }

    func testSplitKeyboardLayout_translateKeyWeight_matchesItsKeyWidth() {
        for layoutType in KeyboardLayoutType.allCases {
            XCTAssertEqual(
                SplitKeyboardLayout.weight(of: .translate, layoutType: layoutType),
                LayoutConverter.translateKeyScale(for: layoutType),
                layoutType.rawValue,
            )
        }
        XCTAssertEqual(LayoutConverter.translateKeyScale(for: .phahTaigi), 2.0)
        XCTAssertEqual(LayoutConverter.translateKeyScale(for: .moe1), 2.0)
        XCTAssertEqual(LayoutConverter.translateKeyScale(for: .qwerty), 1.5)
    }

    func testSplitKeyboardLayout_tpsBottomRow_closesTheLeftHalfWithASpaceBar() {
        // Without the space: 123 1.3 + ㄌ ㆡ ㄙ = 4.3 | ㆨ ㆤ emoji 1.3 Return 1.5 = 4.8. The space sits
        // in the right half, so the left half closes with a second one.
        assertHalves(
            of: TaigiLayouts.Alphabetic.tps_iPhone[4],
            layoutType: .tps,
            left: [.numeric, .char("ㄌ"), .char("ㆡ"), .char("ㄙ"), .space],
            right: [.char("ㆨ"), .char("ㆤ"), .space, .emoji, .return],
        )
    }

    /// Every built-in page (all layouts and scripts, globe or not, both symbol pages): no key is lost
    /// or moved, only the space bar repeats, and a row with one has it in both halves.
    func testSplitKeyboardLayout_everyBuiltInRow_keepsItsKeysInOrder() {
        for (name, layoutType, rows) in Self.builtInPages {
            for (index, row) in rows.enumerated() {
                let (left, right) = SplitKeyboardLayout.halves(of: row, layoutType: layoutType)
                let label = "\(name) row \(index)"
                XCTAssertFalse(left.isEmpty, label)
                XCTAssertFalse(right.isEmpty, label)
                if row.contains(.space) {
                    XCTAssertEqual(left.count + right.count, row.count + 1, label)
                    XCTAssertTrue(left.contains(.space) && right.contains(.space), label)
                    XCTAssertTrue(
                        Array(left.dropLast()) + right == row || left + Array(right.dropFirst()) == row,
                        "\(label): only the added space bar may differ",
                    )
                } else {
                    XCTAssertEqual(left + right, row, label)
                }
            }
        }
    }

    func testSplitKeyboardLayout_emptyRow_hasTwoEmptyHalves() {
        let (left, right) = SplitKeyboardLayout.halves(of: [], layoutType: .qwerty)
        XCTAssertEqual(left, [])
        XCTAssertEqual(right, [])
    }

    // MARK: - Gap

    func testSplitKeyboardLayout_gapFraction_isAQuarterOfTheWidth() {
        XCTAssertEqual(SplitKeyboardLayout.gapFraction, 0.25)
    }

    // MARK: - Automatic trigger

    func testSplitKeyboardTrigger_phoneInPortrait_staysWhole() {
        XCTAssertFalse(SplitKeyboardTrigger.automaticSplit(phone(keyboard: 393, screen: 393, 852)))
    }

    func testSplitKeyboardTrigger_largePhoneInLandscape_staysWhole() {
        // Wide enough, but 932 / 430 ≈ 2.17 is a phone's shape.
        XCTAssertFalse(SplitKeyboardTrigger.automaticSplit(phone(keyboard: 932, screen: 932, 430)))
    }

    func testSplitKeyboardTrigger_wideNearSquareScreen_splitsInBothOrientations() {
        XCTAssertTrue(SplitKeyboardTrigger.automaticSplit(phone(keyboard: 700, screen: 700, 860)))
        XCTAssertTrue(SplitKeyboardTrigger.automaticSplit(phone(keyboard: 860, screen: 860, 700)))
    }

    func testSplitKeyboardTrigger_thresholdsAreInclusive() {
        // Exactly 600 pt on a 960 / 600 = 1.6 screen.
        XCTAssertTrue(SplitKeyboardTrigger.automaticSplit(phone(keyboard: 600, screen: 600, 960)))
        XCTAssertFalse(SplitKeyboardTrigger.automaticSplit(phone(keyboard: 599, screen: 599, 700)))
        XCTAssertFalse(SplitKeyboardTrigger.automaticSplit(phone(keyboard: 600, screen: 600, 961)))
    }

    func testSplitKeyboardTrigger_iPad_staysWhole() {
        let iPad = Metrics(keyboardWidth: 1024, screenSize: CGSize(width: 1024, height: 1366), isPhone: false)
        XCTAssertFalse(SplitKeyboardTrigger.automaticSplit(iPad))
    }

    func testSplitKeyboardTrigger_emptyScreen_staysWhole() {
        XCTAssertFalse(SplitKeyboardTrigger.automaticSplit(phone(keyboard: 700, screen: 0, 0)))
    }

    // MARK: - Setting

    func testSplitKeyboardMode_rawValues() {
        XCTAssertEqual(SplitKeyboardMode.allCases.map(\.rawValue), ["automatic", "always", "never"])
    }

    func testSplitKeyboardMode_alwaysSplitsWithoutLookingAtTheScreen() {
        var measured = false
        func probe() -> Metrics {
            measured = true
            return phone(keyboard: 393, screen: 393, 852)
        }
        XCTAssertTrue(SplitKeyboardMode.always.isSplit(for: probe()))
        XCTAssertFalse(SplitKeyboardMode.never.isSplit(for: probe()))
        XCTAssertFalse(measured, "Always and Never must not depend on any detection")
    }

    func testSplitKeyboardMode_automaticFollowsTheTrigger() {
        XCTAssertTrue(SplitKeyboardMode.automatic.isSplit(for: phone(keyboard: 700, screen: 700, 860)))
        XCTAssertFalse(SplitKeyboardMode.automatic.isSplit(for: phone(keyboard: 393, screen: 393, 852)))
    }

    // MARK: - Helpers

    private func phone(keyboard width: CGFloat, screen screenWidth: CGFloat, _ screenHeight: CGFloat) -> Metrics {
        Metrics(keyboardWidth: width, screenSize: CGSize(width: screenWidth, height: screenHeight), isPhone: true)
    }

    private func chars(_ letters: String) -> [KeyDef] {
        letters.map { .char(String($0)) }
    }

    private func assertHalves(
        of row: [KeyDef],
        layoutType: KeyboardLayoutType = .qwerty,
        left: [KeyDef],
        right: [KeyDef],
        file: StaticString = #filePath,
        line: UInt = #line,
    ) {
        let halves = SplitKeyboardLayout.halves(of: row, layoutType: layoutType)
        XCTAssertEqual(halves.left, left, "left half", file: file, line: line)
        XCTAssertEqual(halves.right, right, "right half", file: file, line: line)
    }

    /// Every page with the layout type it is shown under; the shared pages (English, numeric,
    /// symbolic) are shown under every layout type, which sets their 文 key's width.
    private static var builtInPages: [(String, KeyboardLayoutType, [[KeyDef]])] {
        var pages: [(String, KeyboardLayoutType, [[KeyDef]])] = []
        let sharedPages: [(String, [[KeyDef]])] = [
            ("english", TaigiLayouts.Alphabetic.qwerty_English_iPhone),
            ("english/globe", TaigiLayouts.Alphabetic.qwerty_English_withGlobe),
            ("numeric", TaigiLayouts.Numeric.iPhone),
            ("numeric/globe", TaigiLayouts.Numeric.withGlobe),
            ("symbolic", TaigiLayouts.Symbolic.iPhone),
            ("symbolic/globe", TaigiLayouts.Symbolic.withGlobe),
        ]
        for layout in KeyboardLayoutType.allCases {
            for script in [LayoutScript.tl, .poj] {
                for withGlobe in [false, true] {
                    pages.append((
                        "\(layout.rawValue)/\(script.rawValue)/globe=\(withGlobe)",
                        layout,
                        TaigiLayouts.Alphabetic.table(layout, script: script, withGlobe: withGlobe),
                    ))
                }
            }
            for (name, rows) in sharedPages {
                pages.append(("\(layout.rawValue)/\(name)", layout, rows))
            }
        }
        return pages
    }
}
