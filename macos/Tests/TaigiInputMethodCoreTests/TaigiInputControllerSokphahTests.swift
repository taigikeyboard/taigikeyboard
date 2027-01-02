// Sok-phah (速拍) end to end on macOS: spaced preedit, D11 passive/focused candidate slots,
// caret stepping over virtual syllable spaces, space-free commits, and TL/POJ output switching.

import AppKit
import Carbon.HIToolbox
@testable import TaigiInputMethodCore
import XCTest

@MainActor
final class TaigiInputControllerSokphahTests: XCTestCase {
    private var suiteName = ""
    private var userDefaults = UserDefaults.standard

    override func setUp() async throws {
        try await super.setUp()
        InstalledLexicon.installOnce()
        suiteName = "TaigiInputControllerSokphahTests.\(UUID().uuidString)"
        userDefaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
        userDefaults.set(true, forKey: SettingsStore.Keys.isSokphahEnabled.name)
    }

    override func tearDown() async throws {
        TpsKeyboardPanel.shared.flashSleep = { try await Task.sleep(for: $0) }
        TpsKeyboardPanel.shared.hideNow()
        userDefaults.removePersistentDomain(forName: suiteName)
        try await super.tearDown()
    }

    func testSpacedPreedit_passiveQuickPick_andFocusedDigitSelection() throws {
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        try session.type("tj5gi2")
        XCTAssertEqual(session.client.writes.last, .setMarkedText("tj5 gi2", selectionLocation: 7))
        XCTAssertEqual(session.presenter.slotKeySet, .sokphahPassive)

        // While passive, a digit appends to the buffer instead of picking a candidate.
        XCTAssertTrue(try session.type("3"))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("tj5 gi2 3", selectionLocation: 9))
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{8}", keyCode: UInt16(kVK_Delete)),
            client: session.client,
        ))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("tj5 gi2", selectionLocation: 7))

        // Down arrow focuses the list, flipping slot labels to digits in place.
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{F701}", keyCode: UInt16(kVK_DownArrow)),
            client: session.client,
        ))
        XCTAssertEqual(session.presenter.slotKeySet, .digits)
        XCTAssertTrue(session.presenter.calls.contains(.setSlotKeySet(.digits, isOwner: true)))

        // First Escape returns to passive typing; second cancels composition.
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{1B}", keyCode: UInt16(kVK_Escape)),
            client: session.client,
        ))
        XCTAssertEqual(session.presenter.slotKeySet, .sokphahPassive)
        XCTAssertTrue(session.presenter.isShowing)

        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{1B}", keyCode: UInt16(kVK_Escape)),
            client: session.client,
        ))
        XCTAssertFalse(session.presenter.isShowing)

        // Passive `;` picks candidate index 1 (second cell).
        try session.type("tj5gi2")
        let expectedPick = try XCTUnwrap(session.presenter.shownContent?.cells[1].text)
        session.client.clearWrites()
        XCTAssertTrue(try session.type(";"))
        XCTAssertEqual(session.client.writes.last, .insertText(expectedPick))
        XCTAssertFalse(session.presenter.isShowing)
    }

    func testFocusedDigitPick_commitsIndexedCandidate() throws {
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        try session.type("tj5gi2")
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{F701}", keyCode: UInt16(kVK_DownArrow)),
            client: session.client,
        ))
        XCTAssertEqual(session.presenter.slotKeySet, .digits)
        let expectedPick = try XCTUnwrap(session.presenter.shownContent?.cells[1].text)
        session.client.clearWrites()

        XCTAssertTrue(try session.type("2"))
        XCTAssertEqual(session.client.writes.last, .insertText(expectedPick))
        XCTAssertFalse(session.presenter.isShowing)
    }

    func testCaretStepsAcrossVirtualSpace_andCommitsStaySpaceFree() throws {
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        try session.type("tj5gi2")
        var carets = [7]
        for _ in 0 ..< 3 {
            XCTAssertTrue(try session.controller.handle(
                TestFixtures.keyDownEvent(
                    characters: "\u{F702}",
                    modifiers: .option,
                    keyCode: UInt16(kVK_LeftArrow),
                ),
                client: session.client,
            ))
            if case let .setMarkedText(text, location)? = session.client.writes.last {
                XCTAssertEqual(text, "tj5 gi2")
                carets.append(location)
            } else {
                XCTFail("expected setMarkedText, got \(session.client.writes)")
            }
        }
        XCTAssertEqual(carets, [7, 6, 5, 3])

        // Shift+Enter commits decoded TL without any virtual space.
        session.client.clearWrites()
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift, keyCode: UInt16(kVK_Return)),
            client: session.client,
        ))
        XCTAssertEqual(session.client.writes.last, .insertText("tâigí"))

        // Lifecycle commitComposition also commits decoded text without virtual space.
        try session.type("tj5gi2")
        session.client.clearWrites()
        session.controller.commitComposition(session.client)
        XCTAssertEqual(session.client.writes.last, .insertText("tâigí"))
    }

    func testFocusedSecretSymbolQuickPicks_andFocusPersistsAcrossPartialPick() throws {
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        // Capture candidates 2, 3, and 4 for `tj5`.
        try session.type("tj5")
        let tj5Cells = try XCTUnwrap(session.presenter.shownContent?.cells)
        XCTAssertGreaterThanOrEqual(tj5Cells.count, 4)
        let picks: [(String, String)] = [
            (";", tj5Cells[1].text),
            ("'", tj5Cells[2].text),
            ("/", tj5Cells[3].text),
        ]
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{1B}", keyCode: UInt16(kVK_Escape)),
            client: session.client,
        ))

        // Focused mode (`.digits` labels) secretly keeps `;`, `'`, and `/` picking slots 1–3.
        for (key, expected) in picks {
            try session.type("tj5")
            XCTAssertTrue(try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\u{F701}", keyCode: UInt16(kVK_DownArrow)),
                client: session.client,
            ))
            XCTAssertEqual(session.presenter.slotKeySet, .digits)
            session.client.clearWrites()
            XCTAssertTrue(try session.type(key))
            XCTAssertEqual(session.client.writes.last, .insertText(expected))
            XCTAssertFalse(session.presenter.isShowing)
        }

        // Partial pick (nailing `台` out of 3 syllables `tj5wzn5gi2`) keeps `.digits` active.
        func focusAndNailTai() throws {
            try session.type("tj5wzn5gi2")
            XCTAssertEqual(session.presenter.slotKeySet, .sokphahPassive)
            let cells = try XCTUnwrap(session.presenter.shownContent?.cells)
            let taiIndex = try XCTUnwrap(cells.firstIndex(where: { $0.text == "台" }))

            // First Tab focuses and advances from 0 to 1 in RecordingCandidatePresenter.
            XCTAssertTrue(try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\t", keyCode: UInt16(kVK_Tab)),
                client: session.client,
            ))
            XCTAssertEqual(session.presenter.slotKeySet, .digits)
            while session.presenter.selectedIndex < taiIndex {
                XCTAssertTrue(try session.controller.handle(
                    TestFixtures.keyDownEvent(characters: "\t", keyCode: UInt16(kVK_Tab)),
                    client: session.client,
                ))
            }
            if session.presenter.selectedIndex > taiIndex {
                XCTAssertTrue(try session.controller.handle(
                    TestFixtures.keyDownEvent(characters: "\u{F702}", keyCode: UInt16(kVK_LeftArrow)),
                    client: session.client,
                ))
            }
            XCTAssertEqual(session.presenter.selectedIndex, taiIndex)

            XCTAssertTrue(try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r", keyCode: UInt16(kVK_Return)),
                client: session.client,
            ))
            XCTAssertTrue(session.presenter.isShowing)
            XCTAssertEqual(session.presenter.slotKeySet, .digits)
            if case let .setMarkedText(text, _)? = session.client.writes.last {
                XCTAssertTrue(text.hasPrefix("台"), "expected nailed marked text starting with 台, got \(text)")
            } else {
                XCTFail("expected setMarkedText after nail, got \(session.client.writes)")
            }
        }

        try focusAndNailTai()
        // Next a-z keystroke returns to passive symbol labels.
        XCTAssertTrue(try session.type("a"))
        XCTAssertEqual(session.presenter.slotKeySet, .sokphahPassive)
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{1B}", keyCode: UInt16(kVK_Escape)),
            client: session.client,
        ))

        // Full commit back to idle resets the next composition to passive mode.
        try focusAndNailTai()
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r", keyCode: UInt16(kVK_Return)),
            client: session.client,
        ))
        XCTAssertFalse(session.presenter.isShowing)
        try session.type("tj5")
        XCTAssertEqual(session.presenter.slotKeySet, .sokphahPassive)
    }

    func testOutputScriptFollowsTlAndPojUnderSokphah() throws {
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        try session.type("cqh")
        let tlRomans = try XCTUnwrap(session.presenter.shownContent?.cells.compactMap(\.annotation))
        XCTAssertTrue(tlRomans.contains("tsia\u{030D}h"), "expected TL tsia̍h, got \(tlRomans)")
        session.controller.commitComposition(session.client)

        session.controller.settings.switchInputMode(.pick(.poj))
        try session.type("cqh")
        let pojRomans = try XCTUnwrap(session.presenter.shownContent?.cells.compactMap(\.annotation))
        XCTAssertTrue(pojRomans.contains("chia\u{030D}h"), "expected POJ chia̍h, got \(pojRomans)")
    }

    func testToggleTpsMidComposition_commitsDecodedTextOnNextKeyAndOnFocusLoss() throws {
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        try session.type("tj5gi2")
        session.controller.performShortcutAction(.toggleTps)
        session.client.clearWrites()
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "1", keyCode: UInt16(kVK_ANSI_1)),
            client: session.client,
        ))
        XCTAssertTrue(
            session.client.writes.contains(.insertText("tâigí")),
            "expected decoded tâigí after toggleTps + next key, got \(session.client.writes)",
        )
        XCTAssertFalse(session.client.writes.contains(.insertText("tj5gi2")))

        session.controller.commitComposition(session.client)
        session.controller.performShortcutAction(.toggleTps)
        try session.type("cqh8")
        session.controller.performShortcutAction(.toggleTps)
        session.client.clearWrites()
        session.controller.commitComposition(session.client)
        XCTAssertEqual(session.client.writes.last, .insertText("tsia\u{030D}h"))
    }

    func testUnifiedMiniKeyboard_rendersSokphah36Caps_swapsWithTps_flashes_clicksWhileFocused_andPersistsPlacement() async throws {
        var releaseSleep: CheckedContinuation<Void, Never>?
        defer { releaseSleep?.resume() }
        let sleeping = expectation(description: "flash timer started")
        TpsKeyboardPanel.shared.flashSleep = { _ in
            await withCheckedContinuation { continuation in
                releaseSleep = continuation
                sleeping.fulfill()
            }
        }
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        session.controller.performShortcutAction(.showTpsKeyboard)
        XCTAssertTrue(TpsKeyboardPanel.shared.isShowing)
        XCTAssertEqual(TpsKeyboardPanel.shared.sokphahCaps.count, 36)
        XCTAssertEqual(TpsKeyboardPanel.shared.caps.count, 0)
        XCTAssertEqual(TpsKeyboardPanel.shared.sokphahLegendText, TpsKeyboardPanel.sokphahLegend)

        // Switching to TPS shows 42 TPS caps without the Sok-phah legend; back restores Sok-phah.
        session.controller.performShortcutAction(.toggleTps)
        XCTAssertEqual(TpsKeyboardPanel.shared.caps.count, 42)
        XCTAssertEqual(TpsKeyboardPanel.shared.sokphahCaps.count, 0)
        XCTAssertNil(TpsKeyboardPanel.shared.sokphahLegendText)

        session.controller.performShortcutAction(.toggleTps)
        XCTAssertEqual(TpsKeyboardPanel.shared.sokphahCaps.count, 36)
        XCTAssertEqual(TpsKeyboardPanel.shared.sokphahLegendText, TpsKeyboardPanel.sokphahLegend)

        // Typing `c` flashes row 3, cap 2 (36-cap Sok-phah coordinates) and clears after flashSleep.
        XCTAssertTrue(try session.type("c"))
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.row, 3)
        XCTAssertEqual(TpsKeyboardPanel.shared.flashedCapIndex?.cap, 2)
        let flashTask = try XCTUnwrap(TpsKeyboardPanel.shared.flashTask)
        await fulfillment(of: [sleeping], timeout: 5)
        releaseSleep?.resume()
        releaseSleep = nil
        await flashTask.value
        XCTAssertNil(TpsKeyboardPanel.shared.flashedCapIndex)

        // Reset flashSleep for the remaining interactions.
        TpsKeyboardPanel.shared.flashSleep = { try await Task.sleep(for: $0) }
        session.controller.commitComposition(session.client)

        // Clicking cap `2` (row 0, cap 1) through OS dispatch appends '2' even while candidate list is focused.
        try session.type("tj5gi2")
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{F701}", keyCode: UInt16(kVK_DownArrow)),
            client: session.client,
        ))
        XCTAssertEqual(session.presenter.slotKeySet, .digits)
        let window = try XCTUnwrap(TpsKeyboardPanel.shared.window)
        try drag(window, from: NSPoint(x: 102, y: window.frame.height - 36), by: .zero)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("tj5 gi2 2", selectionLocation: 9))
        XCTAssertEqual(session.presenter.slotKeySet, .sokphahPassive)

        // Dragging the panel ground persists MiniKeyboardPlacement.
        let before = window.frame
        try drag(window, from: NSPoint(x: 5, y: 40), by: CGVector(dx: -40, dy: 60))
        XCTAssertEqual(window.frame.minX, before.minX - 40, accuracy: 1)
        XCTAssertNotNil(session.controller.settings.miniKeyboardPlacement.shares)
    }

    func testMiniKeyboardLayoutSwitchDuringDrag_cancelsDragAndReplacesFrame() throws {
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        session.controller.performShortcutAction(.showTpsKeyboard)
        let window = try XCTUnwrap(TpsKeyboardPanel.shared.window)
        let sokphahHeight = window.frame.height
        let pressed = window.convertPoint(toScreen: NSPoint(x: 5, y: 40))
        let dragged = NSPoint(x: pressed.x - 20, y: pressed.y + 20)
        for (type, pointer) in [(NSEvent.EventType.leftMouseDown, pressed), (.leftMouseDragged, dragged)] {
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

        // Switching layout mid-drag cancels the drag and resizes to the new layout's aspect ratio.
        session.controller.performShortcutAction(.toggleTps)
        XCTAssertLessThan(window.frame.height, sokphahHeight)

        // Finishing the cancelled mouse gesture must not persist a bogus scale.
        try window.sendEvent(XCTUnwrap(NSEvent.mouseEvent(
            with: .leftMouseUp,
            location: window.convertPoint(fromScreen: dragged),
            modifierFlags: [],
            timestamp: 0,
            windowNumber: window.windowNumber,
            context: nil,
            eventNumber: 0,
            clickCount: 1,
            pressure: 1,
        )))
        XCTAssertNil(session.controller.settings.miniKeyboardPlacement.shares)
    }

    func testMiniKeyboardShiftClick_capitalizesLettersAndPreservesDigits() throws {
        var letter = Taigi_DesktopShell_SokphahKeyCap()
        letter.key = "c"
        var digit = Taigi_DesktopShell_SokphahKeyCap()
        digit.key = "5"
        var hyphen = Taigi_DesktopShell_SokphahKeyCap()
        hyphen.key = "-"
        XCTAssertEqual(TpsKeyboardPanel.pressedSokphahKey(of: letter, isShiftHeld: false), "c")
        XCTAssertEqual(TpsKeyboardPanel.pressedSokphahKey(of: letter, isShiftHeld: true), "C")
        XCTAssertEqual(TpsKeyboardPanel.pressedSokphahKey(of: digit, isShiftHeld: true), "5")
        XCTAssertEqual(TpsKeyboardPanel.pressedSokphahKey(of: hyphen, isShiftHeld: true), "-")

        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }

        session.controller.performShortcutAction(.showTpsKeyboard)
        let window = try XCTUnwrap(TpsKeyboardPanel.shared.window)
        // Shift-click cap `c` (row 3, cap 2) -> uppercase `C`, then finish `qh8`.
        try drag(
            window,
            from: NSPoint(x: 241.5, y: window.frame.height - 198),
            by: .zero,
            modifiers: .shift,
        )
        try session.type("qh8")
        XCTAssertEqual(session.client.writes.last, .setMarkedText("Cqh8", selectionLocation: 4))
        session.client.clearWrites()
        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift, keyCode: UInt16(kVK_Return)),
            client: session.client,
        ))
        XCTAssertEqual(session.client.writes.last, .insertText("Tsia\u{030D}h"))

        // Shift-click digit cap `2` (row 0, cap 1) keeps `2`.
        try session.type("tj5")
        try drag(
            window,
            from: NSPoint(x: 102, y: window.frame.height - 36),
            by: .zero,
            modifiers: .shift,
        )
        XCTAssertEqual(session.client.writes.last, .setMarkedText("tj5 2", selectionLocation: 5))
    }

    private func drag(
        _ window: NSWindow,
        from start: NSPoint,
        by delta: CGVector,
        modifiers: NSEvent.ModifierFlags = [],
    ) throws {
        let pressed = window.convertPoint(toScreen: start)
        let released = NSPoint(x: pressed.x + delta.dx, y: pressed.y + delta.dy)
        for (type, pointer) in [
            (NSEvent.EventType.leftMouseDown, pressed),
            (.leftMouseDragged, released),
            (.leftMouseUp, released),
        ] {
            try window.sendEvent(XCTUnwrap(NSEvent.mouseEvent(
                with: type,
                location: window.convertPoint(fromScreen: pointer),
                modifierFlags: modifiers,
                timestamp: 0,
                windowNumber: window.windowNumber,
                context: nil,
                eventNumber: 0,
                clickCount: 1,
                pressure: 1,
            )))
        }
    }

    private struct Session: CandidateBarSession {
        let controller: TaigiInputController
        let client: RecordingTextInputClient
        let presenter: RecordingCandidatePresenter
    }

    private func makeSession() throws -> Session {
        let controller = try TestFixtures.makeInputController()
        controller.settings = SettingsStore(userDefaults: userDefaults)
        let presenter = RecordingCandidatePresenter()
        controller.candidatePresenter = presenter
        controller.modeFlashOverride = { _ in }
        let client = RecordingTextInputClient()
        client.caretRects = [0: CGRect(x: 120, y: 400, width: 1, height: 18)]
        controller.activateServer(client)
        return Session(controller: controller, client: client, presenter: presenter)
    }
}
