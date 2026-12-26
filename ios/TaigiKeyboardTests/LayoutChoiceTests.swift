@testable import TaigiKeyboard
import XCTest

/// Tests for the Layout tab: shelf grouping, what choosing a card writes, and that each script keeps its
/// own layout.
final class LayoutChoiceTests: XCTestCase {
    private var suiteName: String!
    private var defaults: UserDefaults!
    private var settings: SharedSettings!

    override func setUp() {
        super.setUp()
        suiteName = "LayoutChoiceTests.\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suiteName)!
        settings = SharedSettings(userDefaults: defaults)
    }

    /// Every card of one script, applied; the other two scripts keep the layout they had.
    func testEachScriptKeepsItsOwnLayout() {
        settings.selectGoodTaigi(.tl)
        pick(.moe1, in: .poj)
        pick(.tps, in: .tps)
        assertShown(tl: .goodTaigi(nil), poj: .builtIn(.moe1), tps: .builtIn(.tps))
        assertKeyboard(.tps, layout: .tps, showsGrid: false)

        settings.inputMode = .tl
        assertKeyboard(.tl, layout: .phahTaigi, showsGrid: true)
        settings.inputMode = .poj
        assertKeyboard(.poj, layout: .moe1, showsGrid: false)

        settings.selectGoodTaigi(.tps)
        pick(.qwerty, in: .tl)
        assertShown(tl: .builtIn(.qwerty), poj: .builtIn(.moe1), tps: .goodTaigi(nil))
        settings.inputMode = .tps
        assertKeyboard(.tps, layout: .tps, showsGrid: true)
    }

    func testFirstPickLeavesAScriptNeverPickedForAlone() {
        pick(.moe2, in: .tl)
        assertShown(tl: .builtIn(.moe2), poj: .builtIn(.phahTaigi), tps: .builtIn(.tps))
        settings.inputMode = .poj
        XCTAssertEqual(settings.keyboardLayoutType, .phahTaigi)
    }

    func testTpsCardFromPojReturnsToPojAndItsLayout() {
        pick(.moe1, in: .poj)
        settings.inputMode = .tps
        XCTAssertEqual(settings.romanizationInputMode, .poj)
        // The keyboard's panel picks a romanization layout while TPS shows.
        settings.keyboardLayoutType = .qwerty
        XCTAssertEqual(settings.inputMode, .poj)
        assertShown(tl: .builtIn(.phahTaigi), poj: .builtIn(.qwerty), tps: .builtIn(.tps))
    }

    func testTpsEnteredAgainFromItsEnglishStillLeavesToPoj() {
        for mode in [InputMode.poj, .tps, .english, .tps] {
            settings.inputMode = mode
        }
        XCTAssertEqual(settings.romanizationScript, .poj)
        settings.keyboardLayoutType = .qwerty
        assertKeyboard(.poj, layout: .qwerty, showsGrid: false)
    }

    func testPanelOffersTheScriptEnglishWasEnteredFrom() {
        settings.inputMode = .poj
        settings.inputMode = .english
        XCTAssertEqual(settings.romanizationScript, .poj)
        settings.inputMode = .tps
        XCTAssertEqual(settings.romanizationScript, .poj)
    }

    /// Versions before 2026-12 could leave TPS for Tâi-lô with Pe̍h-ōe-jī still stored as the owner.
    func testPickGoesToTheLiveScriptWhateverOwnerIsStored() {
        defaults.set("tl", forKey: "inputMode")
        defaults.set("poj", forKey: "layoutScriptOwner")
        defaults.set("moe2", forKey: "pojLayoutSelection")
        settings.keyboardLayoutType = .moe1
        assertShown(tl: .builtIn(.moe1), poj: .builtIn(.moe2), tps: .builtIn(.tps))
        settings.inputMode = .english
        assertShown(tl: .builtIn(.moe1), poj: .builtIn(.moe2), tps: .builtIn(.tps))
        settings.inputMode = .poj
        assertKeyboard(.poj, layout: .moe2, showsGrid: false)
        assertShown(tl: .builtIn(.moe1), poj: .builtIn(.moe2), tps: .builtIn(.tps))
    }

    func testEnglishKeepsTheLayoutItWasEnteredFrom() {
        settings.selectGoodTaigi(.poj)
        settings.inputMode = .english
        assertKeyboard(.english, layout: .phahTaigi, showsGrid: true)
        settings.inputMode = .tl
        settings.inputMode = .english
        assertKeyboard(.english, layout: .phahTaigi, showsGrid: false)

        // A layout picked in English, entered from the TPS grid, is the romanization script's.
        settings.selectGoodTaigi(.tps)
        settings.inputMode = .english
        settings.keyboardLayoutType = .qwerty
        assertKeyboard(.english, layout: .qwerty, showsGrid: false)
        assertShown(tl: .builtIn(.qwerty), poj: .goodTaigi(nil), tps: .goodTaigi(nil))
    }

    /// Before 2026-12 one switch turned the grid on for every script.
    func testGridOnBeforeTheUpdateStaysOnInEveryScriptUntilPicked() {
        defaults.set(true, forKey: "goodTaigi")
        assertShown(tl: .goodTaigi(nil), poj: .goodTaigi(nil), tps: .goodTaigi(nil))
        settings.inputMode = .poj
        assertKeyboard(.poj, layout: .phahTaigi, showsGrid: true)
        settings.keyboardLayoutType = .moe1
        assertShown(tl: .goodTaigi(nil), poj: .builtIn(.moe1), tps: .goodTaigi(nil))
    }

    func testReset_everyScriptIsBackOnItsDefault() {
        settings.selectGoodTaigi(.tl)
        pick(.moe1, in: .poj)
        settings.selectGoodTaigi(.tps)
        settings.resetToDefaults()
        assertShown(tl: .builtIn(.phahTaigi), poj: .builtIn(.phahTaigi), tps: .builtIn(.tps))
        assertKeyboard(.tl, layout: .phahTaigi, showsGrid: false)
    }

    private func assertShown(tl: ShownLayout, poj: ShownLayout, tps: ShownLayout, line: UInt = #line) {
        XCTAssertEqual(settings.shownLayout(in: .tl), tl, line: line)
        XCTAssertEqual(settings.shownLayout(in: .poj), poj, line: line)
        XCTAssertEqual(settings.shownLayout(in: .tps), tps, line: line)
    }

    /// What the keyboard reads: the live mode, layout and grid switch.
    private func assertKeyboard(_ mode: InputMode, layout: KeyboardLayoutType, showsGrid: Bool, line: UInt = #line) {
        XCTAssertEqual(settings.inputMode, mode, line: line)
        XCTAssertEqual(settings.keyboardLayoutType, layout, line: line)
        XCTAssertEqual(defaults.bool(forKey: "goodTaigi"), showsGrid, line: line)
    }

    override func tearDown() {
        defaults.removePersistentDomain(forName: suiteName)
        defaults = nil
        settings = nil
        suiteName = nil
        super.tearDown()
    }

    func testLayoutChoice_shelves_offerEveryLayoutOfTheirScript() {
        XCTAssertEqual(LayoutChoice.shelves.map(\.mode), [.tl, .poj, .tps])
        XCTAssertEqual(LayoutChoice.shelves.map { $0.choices.map(\.layout) }, [
            [.phahTaigi, .qwerty, .moe1, .moe2],
            [.phahTaigi, .qwerty, .moe1, .moe2],
            [.tps],
        ])
    }

    func testLayoutChoice_previewImageName_pojCardShowsPojTable() {
        XCTAssertEqual(LayoutChoice(layout: .moe2, mode: .poj).previewImageName, "layout_moe2_poj_preview")
        XCTAssertEqual(LayoutChoice(layout: .moe2, mode: .tl).previewImageName, "layout_moe2_preview")
        XCTAssertEqual(LayoutChoice(layout: .phahTaigi, mode: .poj).previewImageName, "layout_phahtaigi_preview")
    }

    func testKeyboardLayoutType_previewImageNameForMode_pojOnlyWhereTableDiffers() {
        XCTAssertEqual(KeyboardLayoutType.qwerty.previewImageName(for: .poj), "layout_standard_poj_preview")
        XCTAssertEqual(KeyboardLayoutType.moe2.previewImageName(for: .poj), "layout_moe2_poj_preview")
        XCTAssertEqual(KeyboardLayoutType.moe2.previewImageName(for: .tl), "layout_moe2_preview")
        XCTAssertEqual(KeyboardLayoutType.tps.previewImageName(for: .poj), "layout_tps_preview")
        XCTAssertEqual(KeyboardLayoutType.phahTaigi.previewImageName(for: .poj), "layout_phahtaigi_preview")
        XCTAssertEqual(KeyboardLayoutType.moe1.previewImageName(for: .english), "layout_moe1_preview")
    }

    func testChooseLayout_changesItsScriptOnlyAndKeepsTheMode() {
        for mode in [InputMode.tl, .poj, .tps, .english] {
            defaults.removePersistentDomain(forName: suiteName)
            settings.inputMode = mode
            settings.chooseLayout(.builtIn(.qwerty), for: .tl)
            assertShown(tl: .builtIn(.qwerty), poj: .builtIn(.phahTaigi), tps: .builtIn(.tps))
            settings.chooseLayout(.builtIn(.moe2), for: .poj)
            settings.chooseLayout(.goodTaigi(nil), for: .tps)
            assertShown(tl: .builtIn(.qwerty), poj: .builtIn(.moe2), tps: .goodTaigi(nil))
            XCTAssertEqual(settings.inputMode, mode)

            settings.inputMode = .poj
            assertKeyboard(.poj, layout: .moe2, showsGrid: false)
            settings.inputMode = .tl
            assertKeyboard(.tl, layout: .qwerty, showsGrid: false)
            settings.inputMode = .tps
            assertKeyboard(.tps, layout: .tps, showsGrid: true)
        }
    }

    func testChooseLayout_showsTheGridNowOnlyForTheScriptInUse() {
        settings.chooseLayout(.goodTaigi(nil), for: .poj)
        assertKeyboard(.tl, layout: .phahTaigi, showsGrid: false)
        settings.chooseLayout(.goodTaigi(nil), for: .tl)
        assertKeyboard(.tl, layout: .phahTaigi, showsGrid: true)
        settings.chooseLayout(.builtIn(.moe1), for: .poj)
        assertKeyboard(.tl, layout: .phahTaigi, showsGrid: true)
        // English shows the layout of the script it was entered from.
        settings.inputMode = .english
        settings.chooseLayout(.builtIn(.moe2), for: .tl)
        assertKeyboard(.english, layout: .moe2, showsGrid: false)
    }

    /// A pick in the keyboard's panel, after entering `mode`.
    private func pick(_ layout: KeyboardLayoutType, in mode: InputMode) {
        settings.inputMode = mode
        settings.keyboardLayoutType = layout
    }
}
