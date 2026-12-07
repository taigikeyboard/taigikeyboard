@testable import TaigiKeyboard
import UIKit
import XCTest

/// Pins that the expanded tool-shortcut bar fits the one-handed docked bar on the narrowest
/// supported iPhone: 80% of a 375 pt keyboard is 300 pt (`OneHandedMode.keyAreaSpan`).
final class ToolShortcutsMetricsTests: XCTestCase {
    private let dockedWidthOn375 = OneHandedMode.left.keyAreaSpan(inWidth: 375).width

    /// Each chip label's width in `fontType` at the bar's 16 pt, the selected chip's semibold
    /// approximated by a 1 pt allowance per label.
    private func chipLabelWidths(_ fontType: FontType) -> [CGFloat] {
        let font = KeyboardFonts.uiFont(for: fontType, size: 16)
        return ToolShortcutsMetrics.inputModeChips.map { chip in
            ceil((chip.label as NSString).size(withAttributes: [.font: font]).width) + 1
        }
    }

    func testToolShortcutsMetrics_dockedSpanOn375IsThe300PointCase() {
        XCTAssertEqual(dockedWidthOn375, 300, accuracy: 0.001)
    }

    func testToolShortcutsMetrics_compactFitsTheDockedBarOn375WithEveryFont() {
        for fontType in FontType.allCases {
            let width = ToolShortcutsMetrics.compact.minimumExpandedWidth(chipLabelWidths: chipLabelWidths(fontType))
            XCTAssertLessThanOrEqual(width, dockedWidthOn375, "\(fontType) needs \(width) pt")
        }
    }

    // The regular bar is the one the review measured at about 335.5 pt: it must not fit, or the
    // compact fallback would never be picked where it is needed.
    func testToolShortcutsMetrics_regularOverflowsTheDockedBarOn375() {
        let width = ToolShortcutsMetrics.regular.minimumExpandedWidth(chipLabelWidths: chipLabelWidths(.system))
        XCTAssertGreaterThan(width, dockedWidthOn375)
    }

    func testToolShortcutsMetrics_compactKeepsTheToggleWidth() {
        // The collapsed bar is the toggle alone: the same width in both, so expanding never moves it.
        XCTAssertEqual(ToolShortcutsMetrics.compact.toggleWidth, ToolShortcutsMetrics.regular.toggleWidth)
    }
}
