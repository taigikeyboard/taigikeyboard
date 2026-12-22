@testable import TaigiKeyboard
import XCTest

/// Tests for `GoodTaigiCustomLayout`: the stored record, which one shows, and the
/// `SharedSettings` writes that select, save, delete and carry over one.
final class GoodTaigiCustomLayoutTests: XCTestCase {
    private var suiteName: String!
    private var defaults: UserDefaults!
    private var directory: URL!
    private var settings: SharedSettings!

    override func setUpWithError() throws {
        try super.setUpWithError()
        suiteName = "GoodTaigiCustomLayoutTests.\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suiteName)!
        directory = FileManager.default.temporaryDirectory.appendingPathComponent(suiteName)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        settings = SharedSettings(userDefaults: defaults, themesContainerURL: directory)
    }

    override func tearDownWithError() throws {
        defaults.removePersistentDomain(forName: suiteName)
        try FileManager.default.removeItem(at: directory)
        try super.tearDownWithError()
    }

    private func layout(_ use: LayoutUse = .universal, quick: String = "lí hó") -> GoodTaigiCustomLayout {
        var layout = GoodTaigiCustomLayout(name: "Mine", use: use)
        layout[.quick][3] = quick
        return layout
    }

    func testDefaults_everyBankIsComplete() {
        for bank in GoodTaigiSlotBank.allCases {
            XCTAssertEqual(bank.defaults.count, bank.slotCount, bank.rawValue)
        }
    }

    func testBank_backToTheDefaultsIsNoLongerCustomized() {
        var layout = layout()
        XCTAssertEqual(layout.customized(.quick)?[3], "lí hó")
        XCTAssertNil(layout.customized(.marks))
        layout[.quick] = GoodTaigiSlotBank.quick.defaults
        XCTAssertNil(layout.customized(.quick))
    }

    func testRecord_isTheOneAndroidReads() throws {
        // The same JSON as GoodTaigiCustomLayoutTest.kt.
        let ring = #"["", " ê ", "", "", "", "", "", "", ""]"#
        let json = #"[{"id":"0B0E7A5C-3B52-4C57-8B0B-0D9B5F0C5A11","name":"Mine","use":"poj","slots":{"ring":\#(ring)}},"#
            + #"{"id":"1B0E7A5C-3B52-4C57-8B0B-0D9B5F0C5A11","name":"Short","use":"tl","slots":{"quick":["a"]}}]"#
        try Data(json.utf8).write(to: directory.appendingPathComponent(GoodTaigiCustomLayout.fileName))
        let saved = settings.loadGoodTaigiLayouts()
        XCTAssertEqual(saved.map(\.name), ["Mine"], "an incomplete bank drops its record")
        XCTAssertEqual(saved.first?.use, .poj)
        XCTAssertEqual(saved.first?.customized(.ring)?[1], " ê ")
    }

    func testSave_selectsTheLayoutInAModeItShowsIn() {
        let cases: [(LayoutUse, from: InputMode, to: InputMode)] = [
            (.universal, .tl, .tl), (.universal, .poj, .poj), (.tl, .poj, .tl), (.poj, .tl, .poj), (.tps, .tl, .tps),
        ]
        for (use, from, to) in cases {
            settings.inputMode = from
            let saved = layout(use)
            XCTAssertTrue(settings.saveGoodTaigiLayout(saved))
            XCTAssertEqual(settings.inputMode, to, "\(use)")
            XCTAssertEqual(settings.goodTaigiLayout(for: to), saved, "\(use)")
        }
    }

    func testApplyUniversal_fromEnglishAndTpsReturnsToTheLastScript() {
        settings.inputMode = .poj
        for mode in [InputMode.english, .tps] {
            settings.inputMode = mode
            XCTAssertTrue(settings.saveGoodTaigiLayout(layout()))
            XCTAssertEqual(settings.inputMode, .poj, "\(mode)")
        }
    }

    func testActive_waitsWhileAnotherScriptShows() {
        let saved = layout(.tl)
        XCTAssertTrue(settings.saveGoodTaigiLayout(saved))
        XCTAssertNil(settings.goodTaigiLayout(for: .poj))
        XCTAssertNil(settings.goodTaigiLayout(for: .tps))
        XCTAssertEqual(settings.goodTaigiLayout(for: .tl), saved)
    }

    func testBuiltInAndRegularCardsEndTheSelection() {
        let saved = layout()
        XCTAssertTrue(settings.saveGoodTaigiLayout(saved))
        settings.selectGoodTaigi(.tl)
        XCTAssertNil(settings.goodTaigiLayout(for: .tl))

        settings.applyGoodTaigiLayout(saved)
        XCTAssertNotNil(settings.goodTaigiLayout(for: .tl))
        settings.keyboardLayoutType = .qwerty
        XCTAssertNil(settings.goodTaigiLayout(for: .tl))
        XCTAssertEqual(settings.loadGoodTaigiLayouts(), [saved])
    }

    func testDelete_theSelectedLayoutLeavesTheBuiltInGrid() {
        let saved = layout()
        XCTAssertTrue(settings.saveGoodTaigiLayout(saved))
        XCTAssertTrue(settings.deleteGoodTaigiLayout(id: saved.id))
        XCTAssertNil(settings.goodTaigiLayout(for: .tl))
        XCTAssertTrue(defaults.bool(forKey: "goodTaigi"))
    }

    func testCarryOver_sharedSlotsBecomeOneSelectedLayout() {
        var quick = GoodTaigiSlotBank.quick.defaults
        quick[1] = "to-siā"
        defaults.set(quick.joined(separator: "\u{1f}"), forKey: "gridShortcuts")
        defaults.set("", forKey: "gridMarks")
        settings.selectGoodTaigi(.poj)

        settings.carryOverGoodTaigiSlots(named: "Kut Tâi-gí")
        settings.carryOverGoodTaigiSlots(named: "Kut Tâi-gí")

        XCTAssertEqual(settings.loadGoodTaigiLayouts().count, 1)
        let carried = settings.goodTaigiLayout(for: .poj)
        XCTAssertEqual(carried?.name, "Kut Tâi-gí")
        XCTAssertEqual(carried?[.quick], quick)
        XCTAssertNil(defaults.object(forKey: "gridShortcuts"))
    }

    func testCarryOver_keepsTheSlotsWhenTheLayoutCannotBeSaved() {
        let settings = SharedSettings(userDefaults: defaults, themesContainerURL: nil)
        defaults.set(Array(repeating: "", count: 18).joined(separator: "\u{1f}"), forKey: "gridShortcuts")
        settings.carryOverGoodTaigiSlots(named: "x")
        XCTAssertNotNil(defaults.object(forKey: "gridShortcuts"))
    }
}
