import KeyboardKit
@testable import TaigiKeyboard
import XCTest

/// English and the symbol pages lead back to the GoodTaigi grid while it is on. Mirrors Android GoodTaigiReturnKeyTest.
@MainActor
final class GoodTaigiReturnKeyTests: XCTestCase {
    private let defaults = SharedSettings.sharedUserDefaults
    private var stored: [String: Any] = [:]

    override func setUp() async throws {
        stored = defaults.dictionaryRepresentation()
    }

    override func tearDown() async throws {
        for key in defaults.dictionaryRepresentation().keys where stored[key] == nil {
            defaults.removeObject(forKey: key)
        }
        for key in ["goodTaigi", "goodTaigiScripts", "inputMode", "lastTaigiInputMode", "keyboardLayoutType"] {
            defaults.set(stored[key], forKey: key)
        }
    }

    /// The first key of the bottom row on `type`, entered in English or Tâi-lô.
    private func bottomLeftKey(
        _ type: Keyboard.KeyboardType,
        mode: InputMode,
        isGridOn: Bool,
        splitGapFraction: CGFloat? = nil,
    ) -> KeyboardAction? {
        SharedSettings.shared.inputMode = mode
        defaults.set(isGridOn, forKey: "goodTaigi")
        let context = KeyboardContext(settings: KeyboardSettings())
        context.keyboardType = type
        return CustomLayoutService().keyboardLayout(for: context, splitGapFraction: splitGapFraction).itemRows.last?.first?.action
    }

    func testSwitchKey_goesBackToTheGridWhileItIsOn() {
        XCTAssertEqual(bottomLeftKey(.alphabetic, mode: .english, isGridOn: true), .goodTaigi)
        for mode in [InputMode.english, .tl] {
            XCTAssertEqual(bottomLeftKey(.numeric, mode: mode, isGridOn: true), .goodTaigi)
            XCTAssertEqual(bottomLeftKey(.symbolic, mode: mode, isGridOn: true), .goodTaigi)
        }
    }

    func testSwitchKey_staysWithAnotherLayoutAndOnASplitKeyboard() {
        XCTAssertEqual(bottomLeftKey(.alphabetic, mode: .english, isGridOn: false), .keyboardType(.numeric))
        XCTAssertEqual(bottomLeftKey(.numeric, mode: .tl, isGridOn: false), .keyboardType(.alphabetic))
        XCTAssertEqual(bottomLeftKey(.alphabetic, mode: .english, isGridOn: true, splitGapFraction: 0.2), .keyboardType(.numeric))
        XCTAssertEqual(bottomLeftKey(.numeric, mode: .tl, isGridOn: true, splitGapFraction: 0.2), .keyboardType(.alphabetic))
    }

    func testDoubleTapMarkersStopOnlyWhileTheGridShows() {
        let settings = SharedSettings.shared
        let saved = (settings.isDoubleTapOOEnabled, settings.isDoubleTapNNEnabled)
        settings.isDoubleTapOOEnabled = true
        settings.isDoubleTapNNEnabled = true
        settings.selectGoodTaigi(.poj)
        defer {
            settings.isSplitKeyboardShown = false
            (settings.isDoubleTapOOEnabled, settings.isDoubleTapNNEnabled) = saved
        }
        for isSplit in [false, true] {
            settings.isSplitKeyboardShown = isSplit
            XCTAssertEqual(settings.pojMarkerOptions.isDoubleTapOOEnabled, isSplit)
            XCTAssertEqual(settings.pojMarkerOptions.isDoubleTapNNEnabled, isSplit)
        }
    }

    /// Every other layout, picked right after the grid as from its card, in its own mode and in the English entered
    /// from it: the switch key of all three pages stays, whole or split.
    func testEveryOtherLayoutKeepsItsKeys() {
        let settings = SharedSettings.shared
        let romanization = KeyboardLayoutType.romanizationLayouts.flatMap { layout in
            [InputMode.tl, .poj].map { LayoutChoice(layout: layout, mode: $0) }
        }
        for choice in romanization + [LayoutChoice(layout: .tps, mode: .tps)] {
            settings.selectGoodTaigi(choice.mode)
            XCTAssertTrue(settings.isGoodTaigiGridOn)
            settings.chooseLayout(.builtIn(choice.layout), for: choice.mode)
            for mode in [choice.mode, .english] {
                settings.inputMode = mode
                XCTAssertFalse(settings.isGoodTaigiGridOn, "\(choice) \(mode)")
                for (type, key) in [(Keyboard.KeyboardType.alphabetic, Keyboard.KeyboardType.numeric), (.numeric, .alphabetic), (.symbolic, .alphabetic)] {
                    for split in [nil, 0.2] as [CGFloat?] {
                        let context = KeyboardContext(settings: KeyboardSettings())
                        context.keyboardType = type
                        let rows = CustomLayoutService().keyboardLayout(for: context, splitGapFraction: split).itemRows
                        let actions = rows.flatMap { $0.map(\.action) }
                        XCTAssertFalse(actions.contains(.goodTaigi), "\(choice) \(mode) \(type)")
                        XCTAssertEqual(rows.last?.first?.action, .keyboardType(key), "\(choice) \(mode) \(type)")
                    }
                }
            }
        }
    }
}
