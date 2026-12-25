import InputMethodKit
@testable import TaigiInputMethodCore
import XCTest

// INVARIANT_MACOS_INPUT_SESSION_OWNERSHIP (behavioral-invariants.md §61):
// activation is eligibility; a delivered key selects the owner.
@MainActor
final class TaigiInputControllerOwnershipTests: XCTestCase {
    /// Device trace: session 2 activates, session 3 activates, then the host
    /// delivers keys to session 2. The extra activation must not mute it.
    func testAnAdditionalActivation_doesNotRejectKeysFromTheTypingSession() throws {
        let typing = try makeSession()
        let auxiliary = try makeSession()
        defer {
            typing.controller.deactivateServer(typing.client)
            auxiliary.controller.deactivateServer(auxiliary.client)
        }

        let handled = try typing.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: typing.client)

        XCTAssertTrue(handled)
        XCTAssertEqual(typing.client.writes, [.setMarkedText("t", selectionLocation: 1)])
        XCTAssertEqual(auxiliary.client.writes, [])
    }

    func testAnAdditionalActivation_keepsTheTypingSessionsComposition() throws {
        let typing = try makeSession()
        _ = try typing.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: typing.client)
        let auxiliary = try makeSession()
        defer {
            typing.controller.deactivateServer(typing.client)
            auxiliary.controller.deactivateServer(auxiliary.client)
        }
        typing.client.clearWrites()

        let handled = try typing.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: typing.client)

        XCTAssertTrue(handled)
        XCTAssertEqual(typing.client.writes, [.setMarkedText("ta", selectionLocation: 2)])
    }

    func testAKeyDeliveredToAnotherActiveSession_handsOverWithoutSharingComposition() throws {
        let leaving = try makeSession()
        _ = try leaving.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: leaving.client)
        let arriving = try makeSession()
        defer { arriving.controller.deactivateServer(arriving.client) }

        XCTAssertTrue(try arriving.controller.handle(TestFixtures.keyDownEvent(characters: "k"), client: arriving.client))
        leaving.controller.deactivateServer(leaving.client)
        XCTAssertTrue(try arriving.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: arriving.client))

        XCTAssertEqual(arriving.client.writes.last, .setMarkedText("ka", selectionLocation: 2))
        XCTAssertEqual(leaving.client.writes.last, .setMarkedText("", selectionLocation: 0))
        XCTAssertTrue(leaving.client.insertedTexts.isEmpty)
    }

    func testADeactivatedSession_cannotReclaimThroughALateKey() throws {
        let leaving = try makeSession()
        let arriving = try makeSession()
        defer { arriving.controller.deactivateServer(arriving.client) }
        leaving.controller.deactivateServer(leaving.client)
        leaving.client.clearWrites()

        XCTAssertFalse(try leaving.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: leaving.client))
        XCTAssertEqual(leaving.client.writes, [])
        XCTAssertTrue(try arriving.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: arriving.client))
        XCTAssertEqual(arriving.client.writes.last, .setMarkedText("a", selectionLocation: 1))
    }

    func testASoleWaitingSession_receivesShortcutsWhenTheOwnerEnds() throws {
        let leaving = try makeSession()
        let arriving = try makeSession()
        defer { arriving.controller.deactivateServer(arriving.client) }

        leaving.controller.deactivateServer(leaving.client)
        ComposingSessionCoordinator.shared.performShortcutAction(.toggleRomanization)

        XCTAssertEqual(arriving.controller.settings.inputMode, .poj)
        XCTAssertEqual(leaving.controller.settings.inputMode, .tl)
    }

    func testSeveralWaitingSessions_needKeyDeliveryToSelectTheShortcutTarget() throws {
        let leaving = try makeSession()
        let auxiliary = try makeSession()
        let arriving = try makeSession()
        defer {
            auxiliary.controller.deactivateServer(auxiliary.client)
            arriving.controller.deactivateServer(arriving.client)
        }

        leaving.controller.deactivateServer(leaving.client)
        ComposingSessionCoordinator.shared.performShortcutAction(.toggleRomanization)
        XCTAssertEqual(auxiliary.controller.settings.inputMode, .tl)
        XCTAssertEqual(arriving.controller.settings.inputMode, .tl)

        XCTAssertTrue(try arriving.controller.handle(TestFixtures.keyDownEvent(characters: "k"), client: arriving.client))
        ComposingSessionCoordinator.shared.performShortcutAction(.toggleRomanization)

        XCTAssertEqual(arriving.controller.settings.inputMode, .poj)
        XCTAssertEqual(auxiliary.controller.settings.inputMode, .tl)
    }

    func testClosingAnAuxiliarySession_doesNotEndTheTypingComposition() throws {
        let typing = try makeSession()
        defer { typing.controller.deactivateServer(typing.client) }
        _ = try typing.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: typing.client)
        let auxiliary = try makeSession()

        auxiliary.controller.inputControllerWillClose()
        XCTAssertTrue(try typing.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: typing.client))

        XCTAssertEqual(typing.client.writes.last, .setMarkedText("ta", selectionLocation: 2))
    }

    func testExternalInputSourceSwitch_commitsCompositionHidesCandidatesAndDisarmsShortcuts() throws {
        var availability: [Bool] = []
        ComposingSessionCoordinator.shared.shortcutAvailabilityDidChange = { availability.append($0) }
        defer {
            ComposingSessionCoordinator.shared.shortcutAvailabilityDidChange = nil
            ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true)
        }

        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }
        for character in "taigi" {
            XCTAssertTrue(try session.controller.handle(
                TestFixtures.keyDownEvent(characters: String(character)),
                client: session.client,
            ))
        }
        XCTAssertTrue(session.presenter.isShowing)
        XCTAssertEqual(availability.last, true)
        session.client.clearWrites()

        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: false)

        XCTAssertFalse(session.presenter.isShowing, "the candidate window must dismiss when switching away")
        XCTAssertEqual(session.client.insertedTexts, ["taigi"])
        XCTAssertEqual(availability.last, false)
        XCTAssertFalse(ComposingSessionCoordinator.shared.performShortcutAction(.toggleRomanization))

        // Live macOS trace: a late `commitComposition` on return after skipped
        // `deactivateServer` must not double-insert or clear an unowned mark.
        session.client.clearWrites()
        session.controller.commitComposition(session.client)
        XCTAssertEqual(session.client.writes, [])
    }

    func testReturningAfterSkippedDeactivate_acceptsKeysReappliesLayoutAndResumesShortcuts() throws {
        var availability: [Bool] = []
        ComposingSessionCoordinator.shared.shortcutAvailabilityDidChange = { availability.append($0) }
        defer {
            ComposingSessionCoordinator.shared.shortcutAvailabilityDidChange = nil
            ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true)
        }

        // Case A: return notification arrives before the next keystroke.
        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }
        session.controller.settings.userDefaults.set("dvorak", forKey: SettingsStore.Keys.keyboardLayout.name)
        session.controller.deactivateServer(session.client)
        session.controller.activateServer(session.client)
        let overridesBeforeSuspend = session.client.keyboardLayoutOverrides.count
        XCTAssertEqual(session.client.keyboardLayoutOverrides.last, KeyboardLayout.dvorak.inputSourceID)

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: session.client)
        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: false)
        XCTAssertEqual(availability.last, false)

        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true)

        XCTAssertTrue(ComposingSessionCoordinator.shared.owns(session.controller.sessionToken))
        XCTAssertEqual(availability.last, true)
        XCTAssertEqual(session.client.keyboardLayoutOverrides.count, overridesBeforeSuspend + 1)
        XCTAssertEqual(session.client.keyboardLayoutOverrides.last, KeyboardLayout.dvorak.inputSourceID)
        XCTAssertTrue(try session.controller.handle(TestFixtures.keyDownEvent(characters: "k"), client: session.client))
        XCTAssertTrue(try session.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: session.client))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("ka", selectionLocation: 2))
        XCTAssertTrue(session.presenter.isShowing)

        // Case B: a keystroke reaches the existing controller BEFORE the return
        // notification runs (macOS skips `activateServer`).
        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: false)
        XCTAssertTrue(try session.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: session.client))
        XCTAssertTrue(ComposingSessionCoordinator.shared.owns(session.controller.sessionToken))
        XCTAssertEqual(availability.last, true)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("t", selectionLocation: 1))
        XCTAssertTrue(session.presenter.isShowing)
    }

    func testExternalInputSourceSwitch_hidesSymbolPickerAndFloatingPanels_andRestoresFloatingPanelsOnReturn() throws {
        defer {
            TelexGuidePanel.shared.hideNow()
            TpsKeyboardPanel.shared.hideNow()
            ComposingSessionCoordinator.shared.shortcutAvailabilityDidChange = nil
            ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true)
        }

        // Romanization: Telex guide + open symbol picker with placeholder marked text.
        let roman = try makeSession()
        roman.client.documentTextForReads = ""
        roman.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        let pickerPresenter = RecordingCandidatePresenter()
        roman.controller.symbolPickerPresenter = pickerPresenter
        roman.controller.performShortcutAction(.showTelexGuide)
        roman.controller.openSymbolPicker(client: roman.client)
        XCTAssertTrue(TelexGuidePanel.shared.isShowing)
        XCTAssertTrue(pickerPresenter.isShowing)
        XCTAssertTrue(roman.controller.isSymbolPickerPlaceholderMarked)
        XCTAssertNotNil(roman.client.markedRangeInDocument)

        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: false)

        XCTAssertFalse(pickerPresenter.isShowing)
        XCTAssertFalse(roman.controller.isSymbolPickerOpen)
        XCTAssertNil(roman.client.markedRangeInDocument, "picker placeholder must be cleared when switching away")
        XCTAssertFalse(TelexGuidePanel.shared.isShowing)
        XCTAssertTrue(roman.controller.settings.isTelexGuideShown, "panel wish stays across input-source switches")

        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true)

        XCTAssertTrue(TelexGuidePanel.shared.isShowing)
        XCTAssertFalse(pickerPresenter.isShowing)
        roman.controller.deactivateServer(roman.client)

        // TPS: the on-screen mini keyboard hides while away and returns when switched back.
        let tps = try makeSession()
        tps.controller.performShortcutAction(.toggleTps)
        tps.controller.performShortcutAction(.showTpsKeyboard)
        XCTAssertTrue(TpsKeyboardPanel.shared.isShowing)

        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: false)
        XCTAssertFalse(TpsKeyboardPanel.shared.isShowing)
        XCTAssertTrue(tps.controller.settings.isTpsKeyboardShown)

        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true)
        XCTAssertTrue(TpsKeyboardPanel.shared.isShowing)
        tps.controller.deactivateServer(tps.client)
    }

    func testDeactivatedSession_staysRetiredAcrossExternalInputSourceRoundTrip() throws {
        defer { ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true) }

        let session = try makeSession()
        session.controller.deactivateServer(session.client)

        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: false)
        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true)

        XCTAssertFalse(ComposingSessionCoordinator.shared.owns(session.controller.sessionToken))
        XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: session.client))
    }

    func testReactivationDuringExternalSwitchCommit_keepsNewTenureOwning() throws {
        defer { ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: true) }

        let session = try makeSession()
        defer { session.controller.deactivateServer(session.client) }
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: session.client)
        session.client.afterInsertText = { _ in
            session.client.afterInsertText = nil
            session.controller.activateServer(session.client)
        }

        ComposingSessionCoordinator.shared.inputSourceDidChange(isOwnSourceSelected: false)

        XCTAssertTrue(ComposingSessionCoordinator.shared.owns(session.controller.sessionToken))
        XCTAssertTrue(try session.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: session.client))
        XCTAssertEqual(session.client.writes.last, .setMarkedText("a", selectionLocation: 1))
    }

    private func makeSession() throws -> (
        controller: TaigiInputController,
        client: RecordingTextInputClient,
        presenter: RecordingCandidatePresenter,
    ) {
        let controller = try TestFixtures.makeInputController()
        let settings = try makeScratchSettingsStore()
        controller.settings = settings
        controller.displayLanguageOverride = TestFixtures.makeDisplayLanguageStore(
            .hanji, userDefaults: settings.userDefaults,
        )
        let presenter = RecordingCandidatePresenter()
        controller.candidatePresenter = presenter
        controller.modeFlashOverride = { _ in }
        let client = RecordingTextInputClient()
        client.caretRects = [0: CGRect(x: 120, y: 400, width: 1, height: 18)]
        controller.activateServer(client)
        return (controller, client, presenter)
    }
}
