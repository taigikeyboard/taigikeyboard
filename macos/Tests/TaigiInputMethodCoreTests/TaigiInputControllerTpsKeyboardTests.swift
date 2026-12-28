// The mini keyboard end to end: the chord that asks for it, its caps per mode, its clicks and drags, and who may take it down.

import InputMethodKit
@testable import TaigiInputMethodCore
import XCTest

/// Drives the real controller against the shared panel. What is pinned is
/// the routing — the stored wish, when the panel is up, whose teardown may
/// close it — not how the caps are drawn.
@MainActor
final class TaigiInputControllerTpsKeyboardTests: XCTestCase {
    private var suiteName = ""
    private var userDefaults = UserDefaults.standard

    override func setUp() async throws {
        try await super.setUp()
        InstalledLexicon.installOnce()
        suiteName = "TaigiInputControllerTpsKeyboardTests.\(UUID().uuidString)"
        userDefaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
        // Process-wide, like the guide: a panel left up by one case would be
        // the panel the next case finds.
        TpsKeyboardPanel.shared.hideNow()
    }

    override func tearDown() async throws {
        TpsKeyboardPanel.shared.flashSleep = { try await Task.sleep(for: $0) }
        TpsKeyboardPanel.shared.hideNow()
        userDefaults.removePersistentDomain(forName: suiteName)
        try await super.tearDown()
    }

    // MARK: - The chord

    func testTheChord_underTps_showsThePanel_andStoresTheWish() throws {
        let session = try makeSession(under: .tps)

        session.controller.performShortcutAction(.showTpsKeyboard)

        XCTAssertTrue(session.controller.settings.isTpsKeyboardShown)
        XCTAssertTrue(TpsKeyboardPanel.shared.isShowing)
        XCTAssertNotNil(TpsKeyboardPanel.shared.owner, "a panel on screen names the session that raised it")
    }

    /// trace: `tps_keyboard_rows` — 12 + 10 + 10 + 10 caps, read from the
    /// core through `KeyRules.tpsKeyboardRows`.
    func testThePanel_drawsTheCoresRows() throws {
        let session = try makeSession(under: .tps)

        session.controller.performShortcutAction(.showTpsKeyboard)

        XCTAssertEqual(TpsKeyboardPanel.shared.caps.count, 42)
    }

    func testTheChord_again_hidesThePanel_andClearsTheWish() throws {
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)

        session.controller.performShortcutAction(.showTpsKeyboard)

        XCTAssertFalse(session.controller.settings.isTpsKeyboardShown)
        XCTAssertFalse(TpsKeyboardPanel.shared.isShowing)
    }

    // MARK: - The mode

    /// Up under every mode, its caps the mode's: a switch redraws them.
    /// trace: `tps_keyboard_rows` — row 1 starts with `q`: ㄆ under TPS.
    func testTheModeSwitch_keepsThePanel_andRedrawsItsCaps() throws {
        let session = try makeSession(under: .tl)
        session.controller.performShortcutAction(.showTpsKeyboard)
        XCTAssertTrue(TpsKeyboardPanel.shared.isShowing)
        XCTAssertEqual(TpsKeyboardPanel.shared.caps[12].glyph, "q")

        session.controller.performShortcutAction(.toggleTps)
        XCTAssertTrue(TpsKeyboardPanel.shared.isShowing)
        XCTAssertEqual(TpsKeyboardPanel.shared.caps[12].glyph, "ㄆ")

        session.controller.performShortcutAction(.toggleTps)
        XCTAssertEqual(TpsKeyboardPanel.shared.caps[12].glyph, "q")
        XCTAssertEqual(TpsKeyboardPanel.shared.caps.count, 42)
    }

    /// The wish stored by an earlier session: the next one to take focus
    /// under TPS puts the panel up.
    func testActivation_underTps_withTheWishStored_showsThePanel() throws {
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsKeyboardShown.name)

        _ = try makeSession(under: .tps)

        XCTAssertTrue(TpsKeyboardPanel.shared.isShowing)
    }

    func testHidePalettes_hidesThePanel() throws {
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)

        session.controller.hidePalettes()

        XCTAssertFalse(TpsKeyboardPanel.shared.isShowing)
        XCTAssertTrue(session.controller.settings.isTpsKeyboardShown, "the system's hide is not the user's")
    }

    // MARK: - Ownership

    /// IMK activates the incoming session before it deactivates the outgoing
    /// one: the outgoing session's teardown must not close the panel the
    /// arriving one now shows — the guide's rule.
    func testDeactivate_ofAnotherSession_leavesTheLiveSessionsPanelAlone() throws {
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsKeyboardShown.name)
        let leaving = try makeSession(under: .tps)
        let arriving = try makeSession(under: .tps)

        leaving.controller.deactivateServer(leaving.client)

        XCTAssertTrue(TpsKeyboardPanel.shared.isShowing, "a session that no longer showed the panel took it down")

        arriving.controller.deactivateServer(arriving.client)

        XCTAssertFalse(TpsKeyboardPanel.shared.isShowing, "the panel goes with the focus of the session showing it")
        XCTAssertTrue(arriving.controller.settings.isTpsKeyboardShown, "focus leaving is not the user's hide")
    }

    // MARK: - Clicks

    /// A click types its glyph into the client of the session showing the
    /// panel, through the core's `TpsKey` (`a_tps_keyboard_press_types_its_glyph_even_over_an_open_list`).
    func testAPress_typesTheGlyphIntoTheSessionShowingThePanel() throws {
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)

        TpsKeyboardPanel.shared.press("ㄍ")
        TpsKeyboardPanel.shared.press("ㄚ")

        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄍㄚ", selectionLocation: 2))
    }

    /// The session the panel was handed to types; the one that left it
    /// types nothing, even called directly.
    func testAPress_afterAHandover_reachesOnlyTheArrivingSession() throws {
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsKeyboardShown.name)
        let leaving = try makeSession(under: .tps)
        let arriving = try makeSession(under: .tps)
        leaving.controller.deactivateServer(leaving.client)
        leaving.client.clearWrites()

        TpsKeyboardPanel.shared.press("ㄍ")
        leaving.controller.typeTpsKeyboardGlyph("ㄚ", generation: 1)

        XCTAssertEqual(leaving.client.writes, [])
        XCTAssertEqual(arriving.client.writes.last, .setMarkedText("ㄍ", selectionLocation: 1))
    }

    /// A press carrying a tenure that has ended — the panel shown before
    /// this session went and came back — types nothing.
    func testAPress_fromAnEndedTenure_typesNothing() throws {
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)
        session.controller.deactivateServer(session.client)
        session.controller.activateServer(session.client)
        session.client.clearWrites()

        // trace: tenure 1 at the first activation, 2 at the teardown, 3 now.
        session.controller.typeTpsKeyboardGlyph("ㄍ", generation: 1)
        XCTAssertEqual(session.client.writes, [])

        TpsKeyboardPanel.shared.press("ㄍ")
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄍ", selectionLocation: 1))
    }

    /// A TPS glyph clicked as the mode changed under the panel types nothing.
    func testAGlyphPress_underARomanization_typesNothing() throws {
        let session = try makeSession(under: .tl)

        // trace: one activation → tenure 1, the live one; only the mode refuses.
        session.controller.typeTpsKeyboardGlyph("ㄍ", generation: 1)

        XCTAssertEqual(session.client.writes, [])
    }

    /// Under TL and POJ a click is the key pressed: letters compose, and a
    /// digit with no composition is written, the client having got no key.
    func testAPress_underARomanization_typesTheKey() throws {
        for mode in [InputMode.tl, .poj] {
            let session = try makeSession(under: mode)
            session.controller.settings.isTpsKeyboardShown = false
            session.controller.performShortcutAction(.showTpsKeyboard)

            TpsKeyboardPanel.shared.press("7")
            XCTAssertEqual(session.client.writes.last, .insertText("7"), "\(mode)")

            TpsKeyboardPanel.shared.press("g")
            TpsKeyboardPanel.shared.press("u")
            XCTAssertEqual(session.client.writes.last, .setMarkedText("gu", selectionLocation: 2), "\(mode)")
            XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.row, 1, "\(mode)")
            XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.cap, 6, "\(mode)")
            session.controller.deactivateServer(session.client)
        }
    }

    /// trace: `tps_keyboard_rows` — `E` ㄍ / ㆣ, `Q` ㄆ with no Shift glyph;
    /// the top half asks for the Shift layer under TPS alone.
    func testThePressedGlyph_isTheShiftGlyphOnlyWhereTheKeyHasOne() throws {
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)
        let caps = TpsKeyboardPanel.shared.caps
        let capE = try XCTUnwrap(caps.first { $0.label == "E" })
        let capQ = try XCTUnwrap(caps.first { $0.label == "Q" })
        func pressed(_ cap: Taigi_DesktopShell_TpsKeyCap, isTopHalf: Bool, isShiftHeld: Bool) -> String {
            TpsKeyboardPanel.pressedGlyph(of: cap, isTopHalf: isTopHalf, isShiftHeld: isShiftHeld)
        }

        XCTAssertEqual(pressed(capE, isTopHalf: false, isShiftHeld: false), "ㄍ")
        XCTAssertEqual(pressed(capE, isTopHalf: true, isShiftHeld: false), "ㆣ")
        XCTAssertEqual(pressed(capE, isTopHalf: false, isShiftHeld: true), "ㆣ")
        XCTAssertEqual(pressed(capQ, isTopHalf: true, isShiftHeld: true), "ㄆ")

        session.controller.performShortcutAction(.toggleTps)
        let latinQ = try XCTUnwrap(TpsKeyboardPanel.shared.caps.first { $0.glyph == "q" })
        XCTAssertEqual(pressed(latinQ, isTopHalf: true, isShiftHeld: false), "q")
        XCTAssertEqual(pressed(latinQ, isTopHalf: false, isShiftHeld: true), "Q")
    }

    // MARK: - The mouse, through the window

    /// A real click on a cap, dispatched by the window, types it.
    /// trace: the `g` cap is row 2 (indent 0.75) cap 4 on a 54-point pitch
    /// with 12 points of padding: centre x = 12 + 4.75 × 54 + 24, y from the
    /// top = 12 + 2 × 54 + 24.
    func testAClickOnACap_typesItsKey() throws {
        let session = try makeSession(under: .tl)
        session.controller.performShortcutAction(.showTpsKeyboard)
        let window = try XCTUnwrap(TpsKeyboardPanel.shared.window)
        let point = NSPoint(x: 292.5, y: window.frame.height - 144)

        try drag(window, from: point, by: .zero)

        XCTAssertEqual(session.client.writes.last, .setMarkedText("g", selectionLocation: 1))
        XCTAssertNil(session.controller.settings.miniKeyboardPlacement.shares, "a click moves nothing")
    }

    /// Dragging the ground moves the panel, the place is stored, and the next
    /// session finds the panel there.
    func testADragOnTheGround_movesThePanel_andTheNextSessionKeepsThePlace() throws {
        let session = try makeSession(under: .tl)
        session.controller.performShortcutAction(.showTpsKeyboard)
        let window = try XCTUnwrap(TpsKeyboardPanel.shared.window)
        let before = window.frame

        try drag(window, from: NSPoint(x: 5, y: 40), by: CGVector(dx: -60, dy: 90))

        XCTAssertEqual(window.frame.minX, before.minX - 60, accuracy: 1)
        XCTAssertEqual(window.frame.minY, before.minY + 90, accuracy: 1)
        XCTAssertEqual(window.frame.size, before.size)
        XCTAssertEqual(session.client.writes, [], "a drag types nothing")

        let moved = window.frame
        session.controller.deactivateServer(session.client)
        XCTAssertFalse(TpsKeyboardPanel.shared.isShowing)
        _ = try makeSession(under: .poj)
        XCTAssertEqual(window.frame.minX, moved.minX, accuracy: 1)
        XCTAssertEqual(window.frame.minY, moved.minY, accuracy: 1)
    }

    /// Dragging the corner resizes the panel in proportion, its top left where
    /// it was, and a cap still types at the new size.
    func testADragOnTheCorner_resizesThePanel_andItsCapsStillType() throws {
        let session = try makeSession(under: .tl)
        session.controller.performShortcutAction(.showTpsKeyboard)
        let window = try XCTUnwrap(TpsKeyboardPanel.shared.window)
        // Room under the corner first.
        try drag(window, from: NSPoint(x: 5, y: 40), by: CGVector(dx: -100, dy: 200))
        let before = window.frame

        try drag(window, from: NSPoint(x: before.width - 6, y: 6), by: CGVector(dx: before.width / 4, dy: 0))

        XCTAssertEqual(window.frame.width, before.width * 1.25, accuracy: 1)
        XCTAssertEqual(window.frame.height, before.height * 1.25, accuracy: 1)
        XCTAssertEqual(window.frame.minX, before.minX, accuracy: 1)
        XCTAssertEqual(window.frame.maxY, before.maxY, accuracy: 1)
        XCTAssertEqual(session.controller.settings.miniKeyboardPlacement.scale, 1.25, accuracy: 0.01)

        try drag(window, from: NSPoint(x: 292.5 * 1.25, y: window.frame.height - 144 * 1.25), by: .zero)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("g", selectionLocation: 1))
    }

    /// From where it ships, just above the bottom of the screen, the corner
    /// still takes the panel to a larger size: it grows upwards.
    func testADragOnTheCorner_fromTheShippedPlace_growsUpwards() throws {
        let session = try makeSession(under: .tl)
        session.controller.performShortcutAction(.showTpsKeyboard)
        let window = try XCTUnwrap(TpsKeyboardPanel.shared.window)
        let before = window.frame

        try drag(window, from: NSPoint(x: before.width - 6, y: 6), by: CGVector(dx: before.width / 2, dy: 0))

        XCTAssertEqual(window.frame.width, before.width * 1.5, accuracy: 1)
        XCTAssertEqual(window.frame.height, before.height * 1.5, accuracy: 1)
        XCTAssertGreaterThan(window.frame.maxY, before.maxY)
    }

    /// A panel taken down in the middle of a drag comes back where it is
    /// stored, not where the interrupted drag left it.
    func testAPanelHiddenMidDrag_comesBackWhereItIsStored() throws {
        let session = try makeSession(under: .tl)
        session.controller.performShortcutAction(.showTpsKeyboard)
        let window = try XCTUnwrap(TpsKeyboardPanel.shared.window)
        let before = window.frame

        try drag(window, from: NSPoint(x: 5, y: 40), by: CGVector(dx: -60, dy: 90), isReleased: false)
        XCTAssertNotEqual(window.frame, before)
        session.controller.performShortcutAction(.showTpsKeyboard)
        session.controller.performShortcutAction(.showTpsKeyboard)

        XCTAssertEqual(window.frame, before)
    }

    /// The guide clears a panel in its way: above it, or below where there is
    /// no room above; untouched by one that is elsewhere.
    func testTheTelexGuide_standsClearOfThePanel() {
        let area = NSRect(x: 0, y: 0, width: 1000, height: 800)
        let guide = NSSize(width: 300, height: 200)
        func origin(clearing keyboard: NSRect?) -> NSPoint {
            TelexGuidePanel.origin(of: guide, in: area, clearing: keyboard)
        }
        let shipped = origin(clearing: nil)
        XCTAssertEqual(origin(clearing: NSRect(x: 0, y: 500, width: 600, height: 200)), shipped)

        let inTheWay = NSRect(x: 200, y: 24, width: 600, height: 230)
        XCTAssertGreaterThanOrEqual(origin(clearing: inTheWay).y, inTheWay.maxY)
        XCTAssertEqual(origin(clearing: inTheWay).x, shipped.x)

        let tall = NSRect(x: 100, y: 210, width: 800, height: 460)
        let below = NSRect(origin: origin(clearing: tall), size: guide)
        XCTAssertFalse(below.intersects(tall))
        XCTAssertTrue(area.contains(below))
    }

    // MARK: - Flash

    /// A key the engine takes lights its cap; the next key moves the light.
    /// trace: `tps_keyboard_rows` — `e` (ㄍ) is row 1 cap 2, `8` (ㄚ) row 0 cap 7.
    func testAKeyTypingAGlyph_flashesItsCap() throws {
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "e"), client: session.client)
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.row, 1)
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.cap, 2)

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "8"), client: session.client)
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.row, 0)
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.cap, 7)
    }

    /// A click runs the same key, so its cap lights too; the light goes out
    /// on its own.
    func testAPress_flashesItsCap_untilTheFlashEnds() async throws {
        let sleep = FlashSleep()
        defer { sleep.resumeAll() }
        let sleeping = expectation(description: "flash timer started")
        sleep.onSleep = { sleeping.fulfill() }
        TpsKeyboardPanel.shared.flashSleep = { await sleep.pause(for: $0) }
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)

        TpsKeyboardPanel.shared.press("ㆣ")
        // trace: ㆣ is `E` with Shift — the same cap as ㄍ, row 1 cap 2.
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.row, 1)
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.cap, 2)

        let flash = try XCTUnwrap(TpsKeyboardPanel.shared.flashTask)
        await fulfillment(of: [sleeping], timeout: 5)
        XCTAssertEqual(sleep.durations, [.milliseconds(150)])
        sleep.resumeFirst()
        await flash.value
        XCTAssertNil(TpsKeyboardPanel.shared.flashedCapIndex)
    }

    /// A key typed mid-flash restarts the light on its own cap: the first
    /// flash's end, when its time comes, does not put out the second.
    /// Complete the cancelled `e` sleep after `8` has lit, then complete `8`.
    /// No elapsed-time window is needed to observe either state.
    func testAFlash_endingLate_leavesTheNewerFlashLit() async throws {
        let sleep = FlashSleep()
        defer { sleep.resumeAll() }
        TpsKeyboardPanel.shared.flashSleep = { await sleep.pause(for: $0) }
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)

        let firstSleeping = expectation(description: "first flash timer started")
        sleep.onSleep = { firstSleeping.fulfill() }
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "e"), client: session.client)
        let first = try XCTUnwrap(TpsKeyboardPanel.shared.flashTask)
        await fulfillment(of: [firstSleeping], timeout: 5)

        let secondSleeping = expectation(description: "second flash timer started")
        sleep.onSleep = { secondSleeping.fulfill() }
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "8"), client: session.client)
        let second = try XCTUnwrap(TpsKeyboardPanel.shared.flashTask)
        await fulfillment(of: [secondSleeping], timeout: 5)

        sleep.resumeFirst()
        await first.value
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.cap, 7, "the `8` cap is still lit")

        sleep.resumeFirst()
        await second.value
        XCTAssertNil(TpsKeyboardPanel.shared.flashedCapIndex)
    }

    @MainActor
    private final class FlashSleep {
        var onSleep: (() -> Void)?
        private(set) var durations: [Duration] = []
        private var continuations: [CheckedContinuation<Void, Never>] = []

        func pause(for duration: Duration) async {
            await withCheckedContinuation { continuation in
                durations.append(duration)
                continuations.append(continuation)
                onSleep?()
            }
        }

        func resumeFirst() {
            continuations.removeFirst().resume()
        }

        func resumeAll() {
            let pending = continuations
            continuations.removeAll()
            pending.forEach { $0.resume() }
        }
    }

    /// A handover puts the leaving session's light out; the leaving
    /// session's teardown leaves the arriving one's alone.
    func testAHandover_endsTheLeavingFlash_andTheTeardownKeepsTheArrivingOne() throws {
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsKeyboardShown.name)
        let leaving = try makeSession(under: .tps)
        _ = try leaving.controller.handle(TestFixtures.keyDownEvent(characters: "e"), client: leaving.client)
        XCTAssertNotNil(TpsKeyboardPanel.shared.flashedCapIndex)

        let arriving = try makeSession(under: .tps)
        _ = try arriving.controller.handle(
            TestFixtures.keyDownEvent(characters: "a", modifiers: .command), client: arriving.client,
        )
        XCTAssertNil(TpsKeyboardPanel.shared.flashedCapIndex, "the handover ended the flash")

        _ = try arriving.controller.handle(TestFixtures.keyDownEvent(characters: "8"), client: arriving.client)
        leaving.controller.deactivateServer(leaving.client)
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.cap, 7)
    }

    /// Nothing lights while the panel is down, and taking it down ends a flash.
    func testAFlash_needsThePanelUp_andEndsWithIt() throws {
        let session = try makeSession(under: .tps)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "e"), client: session.client)
        XCTAssertNil(TpsKeyboardPanel.shared.flashedCapIndex, "no panel, no flash")

        session.controller.performShortcutAction(.showTpsKeyboard)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "8"), client: session.client)
        XCTAssertNotNil(TpsKeyboardPanel.shared.flashedCapIndex)

        session.controller.performShortcutAction(.showTpsKeyboard)
        XCTAssertNil(TpsKeyboardPanel.shared.flashedCapIndex)
    }

    /// TPS keystroke auto-conversion: on by default (`2` after `8` converts
    /// `ㄉ` → `ㆵ`, Rule 2-2); off skips all 16 rules including Rule 6 (`ㆵ` + `˙`
    /// keeps spacing `˙`), while per-rule toggles disable only their own rule.
    func testTpsAutoCorrect_onConvertsDualKeys_andOffKeepsTypedGlyphsWithPerRuleControl() throws {
        userDefaults.set(false, forKey: SettingsStore.Keys.isHanjiFirst.name)
        let onSession = try makeSession(under: .tps)
        for ch in ["8", "2"] {
            _ = try onSession.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: onSession.client)
        }
        XCTAssertEqual(onSession.client.writes.last, .setMarkedText("ㄚㆵ", selectionLocation: 2))

        userDefaults.set(false, forKey: SettingsStore.Keys.isTpsAutoCorrectEnabled.name)
        let offRule2Session = try makeSession(under: .tps)
        for ch in ["8", "2", "u"] {
            _ = try offRule2Session.controller.handle(
                TestFixtures.keyDownEvent(characters: ch), client: offRule2Session.client,
            )
        }
        XCTAssertEqual(offRule2Session.client.writes.last, .setMarkedText("ㄚㄉㄧ", selectionLocation: 3))

        let offRule1Session = try makeSession(under: .tps)
        for ch in ["y", "u"] {
            _ = try offRule1Session.controller.handle(
                TestFixtures.keyDownEvent(characters: ch), client: offRule1Session.client,
            )
        }
        XCTAssertEqual(offRule1Session.client.writes.last, .setMarkedText("ㄗㄧ", selectionLocation: 2))

        let toneEightSession = try makeSession(under: .tps)
        for ch in ["e", "8", "g", "7"] {
            _ = try toneEightSession.controller.handle(
                TestFixtures.keyDownEvent(characters: ch), client: toneEightSession.client,
            )
        }
        XCTAssertEqual(toneEightSession.client.writes.last, .setMarkedText("ㄍㄚㆵ\u{02d9}", selectionLocation: 4))

        // Re-enable master and disable only Rule 2-2 (`stopT`): ㄗ+ㄧ still
        // palatalizes while ㄚ+ㄉ stays ㄚㄉ.
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsAutoCorrectEnabled.name)
        userDefaults.set(false, forKey: SettingsStore.Keys.isTpsAcStopTEnabled.name)
        let perRuleSession = try makeSession(under: .tps)
        for ch in ["y", "u", "8", "2"] {
            _ = try perRuleSession.controller.handle(
                TestFixtures.keyDownEvent(characters: ch), client: perRuleSession.client,
            )
        }
        XCTAssertEqual(perRuleSession.client.writes.last, .setMarkedText("ㄐㄧㄚㄉ", selectionLocation: 4))
    }

    // MARK: - Shift-tap manual conversion

    func testTpsShiftTap_convertsSymbolBeforeCaret_andRespectsInnVariantAndThreshold() throws {
        let session = try makeSession(under: .tps)
        let leftShift: UInt16 = 56
        let rightShift: UInt16 = 60

        func tapShift(keyCode: UInt16 = leftShift, downAt: TimeInterval, upAt: TimeInterval) throws -> Bool {
            let down = try TestFixtures.flagsChangedEvent(keyCode: keyCode, modifiers: .shift, timestamp: downAt)
            XCTAssertFalse(session.controller.handle(down, client: session.client))
            let up = try TestFixtures.flagsChangedEvent(keyCode: keyCode, modifiers: [], timestamp: upAt)
            return session.controller.handle(up, client: session.client)
        }

        // Idle: Shift-tap is unhandled and writes nothing.
        XCTAssertFalse(try tapShift(downAt: 1.0, upAt: 1.1))
        XCTAssertEqual(session.client.writes, [])

        // ㄚ (`8`) -> ㆩ -> ㄚ (left and right Shift both work).
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "8"), client: session.client)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄚ", selectionLocation: 1))
        XCTAssertTrue(try tapShift(keyCode: leftShift, downAt: 2.0, upAt: 2.15))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㆩ", selectionLocation: 1))
        XCTAssertTrue(try tapShift(keyCode: rightShift, downAt: 3.0, upAt: 3.15))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄚ", selectionLocation: 1))

        // Held >= 500 ms: does not trigger conversion.
        XCTAssertFalse(try tapShift(downAt: 4.0, upAt: 4.5))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄚ", selectionLocation: 1))

        // Caret at index 0: unhandled, no conversion.
        _ = try session.controller.handle(TestFixtures.arrowKeyDownEvent(.leftArrow), client: session.client)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄚ", selectionLocation: 0))
        XCTAssertFalse(try tapShift(downAt: 5.0, upAt: 5.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄚ", selectionLocation: 0))

        // Option disabled: unhandled even with caret > 0.
        _ = try session.controller.handle(TestFixtures.arrowKeyDownEvent(.rightArrow), client: session.client)
        userDefaults.set(false, forKey: SettingsStore.Keys.isTpsManualConversionEnabled.name)
        XCTAssertFalse(try tapShift(downAt: 6.0, upAt: 6.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄚ", selectionLocation: 1))

        // Re-enable and verify ㄣ (`p`) <-> ㆬ and ㄇ (`a`) no-op.
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsManualConversionEnabled.name)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\u{1B}"), client: session.client)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "p"), client: session.client)
        XCTAssertTrue(try tapShift(downAt: 7.0, upAt: 7.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㆬ", selectionLocation: 1))
        XCTAssertTrue(try tapShift(downAt: 8.0, upAt: 8.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄣ", selectionLocation: 1))

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\u{1B}"), client: session.client)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: session.client)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄇ", selectionLocation: 1))
        _ = try tapShift(downAt: 9.0, upAt: 9.1)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄇ", selectionLocation: 1))

        // ㄧ (`u`) cycle: default OFF is ㄧ <-> ㆪ; ON is ㄧ -> ㆪ -> ㆳ -> ㄧ.
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\u{1B}"), client: session.client)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "u"), client: session.client)
        XCTAssertTrue(try tapShift(downAt: 10.0, upAt: 10.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㆪ", selectionLocation: 1))
        XCTAssertTrue(try tapShift(downAt: 11.0, upAt: 11.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄧ", selectionLocation: 1))

        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsManualConversionInnVariantEnabled.name)
        XCTAssertTrue(try tapShift(downAt: 12.0, upAt: 12.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㆪ", selectionLocation: 1))
        XCTAssertTrue(try tapShift(downAt: 13.0, upAt: 13.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㆳ", selectionLocation: 1))
        XCTAssertTrue(try tapShift(downAt: 14.0, upAt: 14.1))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㄧ", selectionLocation: 1))
    }

    /// Holding physical Shift and clicking a Shift glyph on the TPS panel must
    /// disarm the pending Shift-tap so releasing Shift does not immediately
    /// convert the glyph that was just clicked.
    func testTpsPanelShiftGlyphClick_bypassesPendingShiftTap() throws {
        let session = try makeSession(under: .tps)
        session.controller.performShortcutAction(.showTpsKeyboard)

        let down = try TestFixtures.flagsChangedEvent(keyCode: 56, modifiers: .shift, timestamp: 1.0)
        XCTAssertFalse(session.controller.handle(down, client: session.client))

        // Simulate clicking the Shift glyph `ㆣ` on the TPS panel while Shift is held.
        TpsKeyboardPanel.shared.press("ㆣ")
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㆣ", selectionLocation: 1))

        let up = try TestFixtures.flagsChangedEvent(keyCode: 56, modifiers: [], timestamp: 1.1)
        XCTAssertFalse(session.controller.handle(up, client: session.client))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㆣ", selectionLocation: 1))

        // A subsequent standalone Shift tap still works normally (`ㆣ` -> `ㆻ`).
        let nextDown = try TestFixtures.flagsChangedEvent(keyCode: 56, modifiers: .shift, timestamp: 2.0)
        XCTAssertFalse(session.controller.handle(nextDown, client: session.client))
        let nextUp = try TestFixtures.flagsChangedEvent(keyCode: 56, modifiers: [], timestamp: 2.1)
        XCTAssertTrue(session.controller.handle(nextUp, client: session.client))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ㆻ", selectionLocation: 1))
    }

    // MARK: - Harness

    /// Presses at `start` (window coordinates), drags by `delta` on screen and
    /// releases — each event through `NSWindow.sendEvent`, as the system
    /// delivers it. The window moves under the pointer, so each location is
    /// worked out from where the window then is.
    private func drag(
        _ window: NSWindow,
        from start: NSPoint,
        by delta: CGVector,
        isReleased: Bool = true,
    ) throws {
        let pressed = window.convertPoint(toScreen: start)
        let released = NSPoint(x: pressed.x + delta.dx, y: pressed.y + delta.dy)
        var steps = [(NSEvent.EventType.leftMouseDown, pressed), (.leftMouseDragged, released)]
        if isReleased {
            steps.append((.leftMouseUp, released))
        }
        for (type, pointer) in steps {
            try window.sendEvent(XCTUnwrap(NSEvent.mouseEvent(
                with: type,
                location: window.convertPoint(fromScreen: pointer),
                modifierFlags: [],
                timestamp: 0,
                windowNumber: window.windowNumber,
                context: nil,
                eventNumber: 0,
                clickCount: 1,
                pressure: 1,
            )))
        }
    }

    private struct Session {
        let controller: TaigiInputController
        let client: RecordingTextInputClient
    }

    /// An activated session under `mode`, reading its settings from this
    /// case's own suite.
    private func makeSession(under mode: InputMode) throws -> Session {
        userDefaults.set(mode.rawValue, forKey: SettingsStore.Keys.inputMode.name)
        let client = RecordingTextInputClient()
        let controller = try TestFixtures.makeInputController()
        controller.settings = SettingsStore(userDefaults: userDefaults)
        controller.displayLanguageOverride = TestFixtures.makeDisplayLanguageStore(.hanji, userDefaults: userDefaults)
        controller.candidatePresenter = RecordingCandidatePresenter()
        controller.activateServer(client)
        return Session(controller: controller, client: client)
    }
}
