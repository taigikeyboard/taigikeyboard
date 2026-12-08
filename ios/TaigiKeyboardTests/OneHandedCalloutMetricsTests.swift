@testable import TaigiKeyboard
import UIKit
import XCTest

/// Pins that the one-handed callout's four cells (Dismiss / Split / Left / Right) fit the docked key
/// area without truncating a label, on the narrowest keyboard that shows Split: 80% of a 424 pt
/// keyboard is 339.2 pt (`OneHandedMode.keyAreaSpan`, `SplitKeyboardTrigger.canOfferSplit`).
final class OneHandedCalloutMetricsTests: XCTestCase {
    private typealias Metrics = OneHandedModeCallout.Metrics

    private let narrowestSplitKeyboard: CGFloat = 424
    private let labelKeys: [StringKey] = [
        .keyboardDismissKeyboard, .keyboardSplitKeyboard, .keyboardOneHandedLeft, .keyboardOneHandedRight,
    ]

    private func labelWidths(_ language: DisplayLanguage, _ fontType: FontType) -> [CGFloat] {
        let resolver = StringResolver(language)
        let font = KeyboardFonts.uiFont(for: fontType, size: Metrics.labelFontSize)
        return labelKeys.map { key in
            ceil((resolver.resolve(key) as NSString).size(withAttributes: [.font: font]).width)
        }
    }

    func testOneHandedCallout_splitShowsFrom424Points() {
        XCTAssertNotNil(SplitKeyboardLayout.manualGeometry(keyboardWidth: narrowestSplitKeyboard))
        XCTAssertNil(SplitKeyboardLayout.manualGeometry(keyboardWidth: narrowestSplitKeyboard - 1))
    }

    func testOneHandedCallout_fourCellsFitTheDockedAreaWithEveryLanguageAndFont() {
        let docked = OneHandedMode.left.keyAreaSpan(inWidth: narrowestSplitKeyboard).width
        for language in DisplayLanguage.productionLanguages {
            for fontType in FontType.allCases {
                let width = Metrics.minimumWidth(labelWidths: labelWidths(language, fontType))
                XCTAssertLessThanOrEqual(width, docked, "\(language) in \(fontType) needs \(width) pt")
            }
        }
    }

    func testOneHandedCallout_minimumWidthCountsEdgeInsetsAndMinimumCells() {
        // Four short labels: four 56 pt cells with 4 pt padding a side, three 4 pt gaps, 6 pt
        // callout padding and 8 pt edge insets a side.
        XCTAssertEqual(Metrics.minimumWidth(labelWidths: [10, 10, 10, 10]), 4 * 64 + 12 + 12 + 16, accuracy: 0.001)
    }
}
