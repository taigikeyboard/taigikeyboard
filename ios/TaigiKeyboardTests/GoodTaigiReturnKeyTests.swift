import KeyboardKit
@testable import TaigiKeyboard
import XCTest

/// English and the symbol pages have a key back to the GoodTaigi grid while it is on. Mirrors Android GoodTaigiReturnKeyTest.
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

    /// The bottom row on `type`, entered in English or Tâi-lô.
    private func bottomRow(
        _ type: Keyboard.KeyboardType,
        mode: InputMode,
        isGridOn: Bool,
        splitGapFraction: CGFloat? = nil,
    ) -> [KeyboardLayoutItem] {
        SharedSettings.shared.inputMode = mode
        defaults.set(isGridOn, forKey: "goodTaigi")
        let context = KeyboardContext(settings: KeyboardSettings())
        context.keyboardType = type
        return CustomLayoutService().keyboardLayout(for: context, splitGapFraction: splitGapFraction).itemRows.last ?? []
    }

    private func bottomLeftKey(
        _ type: Keyboard.KeyboardType,
        mode: InputMode,
        isGridOn: Bool,
        splitGapFraction: CGFloat? = nil,
    ) -> KeyboardAction? {
        bottomRow(type, mode: mode, isGridOn: isGridOn, splitGapFraction: splitGapFraction).first?.action
    }

    func testEnglish_hasItsOwnKeyBackToTheGridAndKeepsTheOthersInPlace() {
        let ordinary = bottomRow(.alphabetic, mode: .english, isGridOn: false)
        let row = bottomRow(.alphabetic, mode: .english, isGridOn: true)
        XCTAssertEqual(row.map(\.action), [.goodTaigi] + ordinary.dropFirst().dropLast().map(\.action) + [.keyboardType(.numeric), .primary(.return)])
        // The two keys share the wide Return's room, so Space stays as it is.
        func fraction(_ item: KeyboardLayoutItem?) -> CGFloat {
            guard case let .percentage(value) = item?.size.width else { return 0 }
            return value
        }
        XCTAssertEqual(row.suffix(2).map(fraction).reduce(0, +), fraction(ordinary.last), accuracy: 1e-9)
    }

    func testSymbolPages_haveItInPlaceOfTheScriptKeyAndLeadToEnglish() {
        for type in [Keyboard.KeyboardType.numeric, .symbolic] {
            for mode in [InputMode.english, .tl] {
                let row = bottomRow(type, mode: mode, isGridOn: true).map(\.action)
                let ordinary = bottomRow(type, mode: mode, isGridOn: false).map(\.action)
                XCTAssertEqual(ordinary.first, .keyboardType(.alphabetic))
                let kept = ordinary.dropFirst().dropLast().filter { $0 != .custom(named: "translate") }
                XCTAssertEqual(row, [.goodTaigi] + kept + [.goodTaigiEnglish, .primary(.return)])
            }
        }
    }

    func testSwitchKey_staysWithAnotherLayoutAndOnASplitKeyboard() {
        XCTAssertEqual(bottomLeftKey(.alphabetic, mode: .english, isGridOn: false), .keyboardType(.numeric))
        XCTAssertEqual(bottomLeftKey(.numeric, mode: .tl, isGridOn: false), .keyboardType(.alphabetic))
        XCTAssertEqual(bottomLeftKey(.alphabetic, mode: .english, isGridOn: true, splitGapFraction: 0.2), .keyboardType(.numeric))
        XCTAssertFalse(bottomRow(.alphabetic, mode: .english, isGridOn: true, splitGapFraction: 0.2).contains { $0.action == .goodTaigi })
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
                        XCTAssertFalse(actions.contains(where: \.isGoodTaigiSwitch), "\(choice) \(mode) \(type)")
                        XCTAssertEqual(rows.last?.first?.action, .keyboardType(key), "\(choice) \(mode) \(type)")
                    }
                }
            }
        }
    }
}
