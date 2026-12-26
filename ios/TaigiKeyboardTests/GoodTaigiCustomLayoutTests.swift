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

    func testBank_keyIsTheOneThatShowsItsSlots() throws {
        // The shortcut wheel is on no key's face: it opens from the shortcut key.
        for bank in GoodTaigiSlotBank.allCases where bank != .ring && bank != .stoppedTones {
            var layout = GoodTaigiCustomLayout()
            layout[bank][3] = bank.isTone ? "@x" : "x"
            let request = GoodTaigiSwitches().request(mode: .tl, isFullWidth: false, layout: layout)
            let labels = try XCTUnwrap(RustEngineBridge.goodTaigi(request)).labels
            XCTAssertEqual(labels[bank.key * GoodTaigiSlotBank.layerSlots + 3], "x", bank.rawValue)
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

    func testApply_selectsTheLayoutInAModeItShowsIn() {
        let cases: [(LayoutUse, from: InputMode, to: InputMode)] = [
            (.universal, .tl, .tl), (.universal, .poj, .poj), (.tl, .poj, .tl), (.poj, .tl, .poj), (.tps, .tl, .tps),
        ]
        for (use, from, to) in cases {
            settings.inputMode = from
            let saved = layout(use)
            XCTAssertTrue(settings.saveAndApply(saved))
            XCTAssertEqual(settings.inputMode, to, "\(use)")
            XCTAssertEqual(settings.goodTaigiLayout(for: to), saved, "\(use)")
        }
    }

    func testApplyUniversal_fromEnglishAndTpsReturnsToTheLastScript() {
        settings.inputMode = .poj
        for mode in [InputMode.english, .tps] {
            settings.inputMode = mode
            XCTAssertTrue(settings.saveAndApply(layout()))
            XCTAssertEqual(settings.inputMode, .poj, "\(mode)")
        }
    }

    func testActive_waitsWhileAnotherScriptShows() {
        let saved = layout(.tl)
        XCTAssertTrue(settings.saveAndApply(saved))
        XCTAssertNil(settings.goodTaigiLayout(for: .poj))
        XCTAssertNil(settings.goodTaigiLayout(for: .tps))
        XCTAssertEqual(settings.goodTaigiLayout(for: .tl), saved)
    }

    func testBuiltInAndRegularCardsEndTheSelection() {
        let saved = layout()
        XCTAssertTrue(settings.saveAndApply(saved))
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
        XCTAssertTrue(settings.saveAndApply(saved))
        XCTAssertTrue(settings.deleteGoodTaigiLayout(id: saved.id))
        XCTAssertNil(settings.goodTaigiLayout(for: .tl))
        XCTAssertTrue(defaults.bool(forKey: "goodTaigi"))
    }

    func testSave_theLayoutGoesToEveryModeItShowsInAndKeepsTheMode() {
        settings.inputMode = .tps
        var saved = layout()
        XCTAssertTrue(settings.saveGoodTaigiLayout(saved))
        XCTAssertEqual(settings.inputMode, .tps)
        XCTAssertEqual(settings.shownLayout(in: .tl), .goodTaigi(saved.id))
        XCTAssertEqual(settings.shownLayout(in: .poj), .goodTaigi(saved.id))
        XCTAssertEqual(settings.shownLayout(in: .tps), .builtIn(.tps))
        saved.use = .poj
        XCTAssertTrue(settings.saveGoodTaigiLayout(saved))
        XCTAssertEqual(settings.shownLayout(in: .tl), .goodTaigi(nil))
        XCTAssertEqual(settings.shownLayout(in: .poj), .goodTaigi(saved.id))
    }

    func testImport_addsAtTheEndWithoutSelecting_andStopsAtTheCap() {
        let selected = layout()
        XCTAssertTrue(settings.saveAndApply(selected))
        for count in 2 ... UserLayoutStore<GoodTaigiCustomLayout>.maxLayouts {
            let imported = layout(.tps)
            XCTAssertTrue(settings.importGoodTaigiLayout(imported))
            XCTAssertEqual(settings.loadGoodTaigiLayouts().count, count)
            XCTAssertEqual(settings.loadGoodTaigiLayouts().last, imported)
        }
        XCTAssertFalse(settings.importGoodTaigiLayout(layout()))
        XCTAssertEqual(settings.inputMode, .tl)
        XCTAssertEqual(settings.goodTaigiLayout(for: .tl), selected)
    }

    func testRomanizationAndTpsKeepTheirOwnSelection() {
        let romanization = layout()
        let tps = layout(.tps)
        XCTAssertTrue(settings.saveAndApply(romanization))
        XCTAssertTrue(settings.saveAndApply(tps))
        settings.inputMode = .tl
        XCTAssertEqual(settings.goodTaigiLayout(for: .tl), romanization)
        settings.inputMode = .tps
        XCTAssertEqual(settings.goodTaigiLayout(for: .tps), tps)

        settings.selectGoodTaigi(.tps)
        XCTAssertNil(settings.goodTaigiLayout(for: .tps))
        XCTAssertEqual(settings.goodTaigiLayout(for: .tl), romanization)
    }

    func testTheRomanizationsKeepTheirOwnSelection() {
        let tl = layout()
        let poj = layout()
        XCTAssertTrue(settings.saveAndApply(tl))
        settings.inputMode = .poj
        XCTAssertFalse(defaults.bool(forKey: "goodTaigi"))
        XCTAssertTrue(settings.saveAndApply(poj))
        XCTAssertEqual(settings.shownLayout(in: .tl), .goodTaigi(tl.id))
        XCTAssertEqual(settings.shownLayout(in: .poj), .goodTaigi(poj.id))
        XCTAssertTrue(settings.deleteGoodTaigiLayout(id: poj.id))
        XCTAssertEqual(settings.shownLayout(in: .poj), .goodTaigi(nil))
    }

    /// Until 2026-12 both romanizations shared one selection.
    func testASharedSelectionStaysInBothRomanizationsUntilPicked() {
        let shared = layout()
        XCTAssertTrue(settings.importGoodTaigiLayout(shared))
        defaults.set(true, forKey: "goodTaigi")
        defaults.set(shared.id.uuidString, forKey: "goodTaigiLayoutId")
        XCTAssertEqual(settings.shownLayout(in: .poj), .goodTaigi(shared.id))
        settings.selectGoodTaigi(.tl)
        XCTAssertEqual(settings.shownLayout(in: .tl), .goodTaigi(nil))
        XCTAssertEqual(settings.shownLayout(in: .poj), .goodTaigi(shared.id))
    }

    func testGoodTaigiUse_isNeverUniversal() {
        let cases: [(LayoutUse, current: InputMode, expected: LayoutUse)] = [
            (.universal, .tl, .tl), (.universal, .poj, .poj), (.universal, .tps, .tl), (.universal, .english, .tl),
            (.tl, .poj, .tl), (.poj, .tl, .poj), (.tps, .tl, .tps),
        ]
        for (use, current, expected) in cases {
            XCTAssertEqual(use.goodTaigiUse(current: current), expected, "\(use) in \(current)")
        }
    }

    func testDuplicate_ofAUniversalLayoutTakesTheScriptUsedLast() throws {
        let shared = layout(.universal)
        XCTAssertTrue(settings.importGoodTaigiLayout(shared))
        settings.inputMode = .poj
        settings.inputMode = .english
        XCTAssertTrue(settings.duplicateGoodTaigiLayout(shared, named: "Copy"))
        XCTAssertEqual(settings.loadGoodTaigiLayouts().map(\.use), [.universal, .poj])
    }

    func testCarryOver_sharedSlotsBecomeOneSelectedLayoutPerScript() {
        var quick = GoodTaigiSlotBank.quick.defaults
        quick.swapAt(1, 2)
        defaults.set(quick.joined(separator: "\u{1f}"), forKey: "gridShortcuts")
        defaults.set("", forKey: "gridMarks")
        defaults.set(true, forKey: "goodTaigi")

        settings.carryOverGoodTaigiSlots(named: "Kut Tâi-gí")
        settings.carryOverGoodTaigiSlots(named: "Kut Tâi-gí")

        XCTAssertEqual(settings.loadGoodTaigiLayouts().map(\.use), [.tl, .poj, .tps])
        for mode in [InputMode.tl, .poj, .tps] {
            let carried = settings.goodTaigiLayout(for: mode)
            XCTAssertEqual(carried?.name, "Kut Tâi-gí", "\(mode)")
            XCTAssertEqual(carried?[.quick], quick, "\(mode)")
        }
        XCTAssertNil(defaults.object(forKey: "gridShortcuts"))
    }

    func testCarryOver_leavesALayoutAlreadyCarriedOverAlone() throws {
        var quick = GoodTaigiSlotBank.quick.defaults
        quick.swapAt(1, 2)
        defaults.set(quick.joined(separator: "\u{1f}"), forKey: "gridShortcuts")
        settings.selectGoodTaigi(.tl)
        settings.carryOverGoodTaigiSlots(named: "x")
        var edited = try XCTUnwrap(settings.goodTaigiLayout(for: .tl))
        edited[.quick][2] = "lí hó"
        XCTAssertTrue(settings.saveAndApply(edited))

        // The other process still held old values and writes them back.
        defaults.set(Array(repeating: "", count: 18).joined(separator: "\u{1f}"), forKey: "gridMarks")
        settings.carryOverGoodTaigiSlots(named: "x")

        XCTAssertEqual(settings.goodTaigiLayout(for: .tl), edited)
        XCTAssertEqual(settings.loadGoodTaigiLayouts().count, 3)
        XCTAssertNil(defaults.object(forKey: "gridMarks"))
    }

    func testCarryOver_keepsTheSlotsWhenTheLayoutCannotBeSaved() {
        let settings = SharedSettings(userDefaults: defaults, themesContainerURL: nil)
        defaults.set(Array(repeating: "", count: 18).joined(separator: "\u{1f}"), forKey: "gridShortcuts")
        settings.carryOverGoodTaigiSlots(named: "x")
        XCTAssertNotNil(defaults.object(forKey: "gridShortcuts"))
    }

    func testCarryOver_leavesTypedTextBehind() {
        var quick = GoodTaigiSlotBank.quick.defaults
        quick[1] = "to-siā"
        defaults.set(quick.joined(separator: "\u{1f}"), forKey: "gridShortcuts")
        settings.carryOverGoodTaigiSlots(named: "x")
        XCTAssertEqual(settings.loadGoodTaigiLayouts(), [])
        XCTAssertNil(defaults.object(forKey: "gridShortcuts"))
    }

    func testClearTypedText_restoresTheDefaultsAndKeepsMovedAndEmptiedSlots() throws {
        var layout = GoodTaigiCustomLayout(name: "Mine")
        layout[.quick].swapAt(3, 5)
        layout[.quick][2] = ""
        layout[.quick][4] = "↻"
        layout[.openTones][2] = "9"
        layout[.openTones][3] = "#↻"
        layout.keyArrangement.swap(1, 2)
        let expected = layout
        layout[.quick][1] = "to-siā"
        layout[.openTones][0] = "@a"
        layout[.stoppedTones][1] = "#a"
        layout[.marks][1] = "abc"
        layout[.ring][1] = "x"
        XCTAssertTrue(settings.saveAndApply(layout))

        settings.clearTypedGoodTaigiText()

        XCTAssertEqual(settings.loadGoodTaigiLayouts(), [expected])

        // Once only, so a later change of the built-in contents erases nothing.
        XCTAssertTrue(settings.saveAndApply(layout))
        settings.clearTypedGoodTaigiText()
        XCTAssertEqual(settings.loadGoodTaigiLayouts(), [layout])
    }
}
