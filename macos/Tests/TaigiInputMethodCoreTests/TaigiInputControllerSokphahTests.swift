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
