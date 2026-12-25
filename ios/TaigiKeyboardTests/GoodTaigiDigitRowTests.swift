import KeyboardKit
@testable import TaigiKeyboard
import XCTest

/// The symbol page opens with a digit row while the GoodTaigi grid is on. Mirrors Android GoodTaigiDigitRowTest.
@MainActor
final class GoodTaigiDigitRowTests: XCTestCase {
    private let defaults = SharedSettings.sharedUserDefaults
    private var stored: Any?

    override func setUp() async throws {
        stored = defaults.object(forKey: "goodTaigi")
    }

    override func tearDown() async throws {
        defaults.set(stored, forKey: "goodTaigi")
    }

    private func layout(_ type: Keyboard.KeyboardType, isGridOn: Bool, splitGapFraction: CGFloat? = nil) -> KeyboardLayout {
        defaults.set(isGridOn, forKey: "goodTaigi")
        let context = KeyboardContext(settings: KeyboardSettings())
        context.keyboardType = type
        return CustomLayoutService().keyboardLayout(for: context, splitGapFraction: splitGapFraction)
    }

    func testSymbolPage_opensWithTheDigitsAndKeepsItsHeight() {
        let ordinary = layout(.numeric, isGridOn: false)
        let withDigits = layout(.numeric, isGridOn: true)
        XCTAssertEqual(withDigits.itemRows.first?.map(\.action), "1234567890".map { .character(String($0)) })
        XCTAssertEqual(withDigits.itemRows.dropFirst().map { $0.map(\.action) }, ordinary.itemRows.map { $0.map(\.action) })
        XCTAssertEqual(withDigits.totalHeight, ordinary.totalHeight, accuracy: 0.01)
    }

    func testOtherPagesAndASplitKeyboardGetNoDigitRow() {
        for type in [Keyboard.KeyboardType.alphabetic, .symbolic] {
            XCTAssertEqual(layout(type, isGridOn: true).itemRows.count, layout(type, isGridOn: false).itemRows.count, "\(type)")
        }
        XCTAssertEqual(
            layout(.numeric, isGridOn: true, splitGapFraction: 0.2).itemRows.count,
            layout(.numeric, isGridOn: false, splitGapFraction: 0.2).itemRows.count,
        )
    }
}
