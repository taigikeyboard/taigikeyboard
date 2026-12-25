// The symbol picker end to end: the chord that opens it, the keys that walk
// and pick, what a pick writes, and who takes it down.

import Carbon.HIToolbox
import InputMethodKit
import KeyboardShortcuts
@testable import TaigiInputMethodCore
import XCTest

/// Drives the real controller and the real engine against a recording
/// picker presenter. What is pinned is the routing — when the list goes up
/// and comes down, which key reaches it, what lands in the document — not
/// how the window draws.
@MainActor
final class TaigiInputControllerSymbolPickerTests: XCTestCase {
    private var suiteName = ""
    private var userDefaults = UserDefaults.standard
    /// What the machine running these tests had recorded on the picker row.
    /// The library writes to `UserDefaults.standard` and takes no suite, so
    /// the row is pinned to its default for the case and handed back after.
    private var savedPickerShortcut: KeyboardShortcuts.Shortcut?

    override func setUp() async throws {
        try await super.setUp()
        InstalledLexicon.installOnce()
        suiteName = "TaigiInputControllerSymbolPickerTests.\(UUID().uuidString)"
        userDefaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
        // The mid-composition cases assume the §34 literal at cell 0; Show Typed
        // Text First ships OFF since 2026-10-02, so it is pinned ON here.
        // In this suite's domain too, which the controller — and the core back
        // end's snapshot — reads.
        setSettingRestoredAtTeardown(SettingsStore.Keys.isLiteralRomanCandidateEnabled.name, to: true)
        userDefaults.set(true, forKey: SettingsStore.Keys.isLiteralRomanCandidateEnabled.name)
        savedPickerShortcut = KeyboardShortcuts.getShortcut(for: .showSymbolPicker)
        KeyboardShortcuts.setShortcut(ShortcutAction.showSymbolPicker.defaultShortcut, for: .showSymbolPicker)
    }

    override func tearDown() async throws {
        KeyboardShortcuts.setShortcut(savedPickerShortcut, for: .showSymbolPicker)
        userDefaults.removePersistentDomain(forName: suiteName)
        try await super.tearDown()
    }

    // MARK: - The chord

    /// One list, the whole table, so the first pick is a symbol (USER
    /// 2026-09-09: a category to choose first "it would interrupt the user's flow").
    func testTheChord_opensTheWholeTable_anchoredAtTheCaret() throws {
        let session = try makeSession()

        let handled = try session.pressPickerChord()

        XCTAssertTrue(handled)
        XCTAssertTrue(session.controller.isSymbolPickerOpen)
        let content = try XCTUnwrap(session.picker.shownContent)
        XCTAssertEqual(content.cells.map(\.text), try TestFixtures.shippedSymbols())
        XCTAssertEqual(content.cells.first?.text, "·", "punctuation leads: the khinsiann dot, then the most-typed marks, on the first page")
        XCTAssertEqual(content.slotKeySet, .bareKeys, "the picker is picked with the bar's own keys")
        XCTAssertFalse(content.leadCellIsUnkeyed)
        XCTAssertEqual(session.picker.calls.last, .show(content, caretRect: Self.caretRect))
        XCTAssertEqual(session.client.writes, [Self.placeholderUp], "opening marks the placeholder and nothing else")
    }

    /// The list stands on a placeholder marked region — one underlined
    /// space — not on a bare insertion point: a host that is not a Cocoa
    /// text view (Chromium, every Electron app) hands the real key to the
    /// page whenever nothing is marked, so the arrows moved the page's caret
    /// and Return submitted (USER 2026-09-18). Marked first, so the caret
    /// walk reads the placeholder's own rectangle.
    func testTheChord_marksAPlaceholder_beforeAnchoring() throws {
        let session = try makeSession()

        try session.pressPickerChord()

        XCTAssertEqual(session.client.writes, [Self.placeholderUp])
        XCTAssertEqual(session.client.caretRectQueries, [0], "the placeholder's own index")
    }

    // INVARIANT_MACOS_SYMBOL_PICKER_PLACEHOLDER_MARKED_TEXT (behavioral-invariants.md §47)
    /// What the user had is what they keep: the placeholder sits in the
    /// document only while the list is up, a pick replaces it, and Escape
    /// takes it out again — nothing else in the line moves.
    func testThePlaceholder_isInTheDocumentOnlyWhileTheListIsUp() throws {
        let session = try makeSession()
        session.client.documentTextForReads = "ab"
        session.client.selectedRangeToReturn = NSRange(location: 2, length: 0)

        try session.pressPickerChord()
        XCTAssertEqual(session.client.documentTextForReads, "ab ")
        try session.type("\u{1B}")
        XCTAssertEqual(session.client.documentTextForReads, "ab")
        XCTAssertEqual(session.client.selectedRangeToReturn, NSRange(location: 2, length: 0))

        try session.pressPickerChord()
        try session.type("q")

        XCTAssertEqual(session.client.documentTextForReads, "ab·")
    }

    /// Over a selection nothing is marked: marked text replaces a selection
    /// the way typing does, and clearing it on Escape would not bring the
    /// selected text back. The list still opens, and a pick replaces the
    /// selection as a typed character would.
    func testOverASelection_nothingIsMarked_andThePickReplacesIt() throws {
        let session = try makeSession()
        session.client.documentTextForReads = "abc"
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 3)

        try session.pressPickerChord()
        XCTAssertTrue(session.picker.isShowing)
        XCTAssertEqual(session.client.writes, [], "no placeholder over a selection")
        try session.type("\u{1B}")
        XCTAssertEqual(session.client.documentTextForReads, "abc", "Escape keeps the selection's text")
        XCTAssertEqual(session.client.writes, [], "nothing to clear either")

        try session.pressPickerChord()
        try session.type("q")

        XCTAssertEqual(session.client.documentTextForReads, "·")
    }

    /// The placeholder is the picker's alone: down with the list, and
    /// cleared exactly once, so a host never sees an empty marked region it
    /// did not have (McBopomofo #346).
    func testClosing_clearsThePlaceholder_once() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        try session.pressPickerChord()
        session.controller.hidePalettes()
        session.controller.deactivateServer(session.client)

        XCTAssertEqual(session.client.writes, [Self.placeholderUp, Self.placeholderDown])
    }

    func testTheChordAgain_closesIt() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        let handled = try session.pressPickerChord()

        XCTAssertTrue(handled)
        XCTAssertFalse(session.picker.isShowing)
        XCTAssertFalse(session.controller.isSymbolPickerOpen)
    }

    /// A held chord is the keyboard's auto-repeat, and one press: a picker
    /// that toggled on every repeat would flicker and land wherever the key
    /// happened to come up.
    func testAHeldChord_isOnePress() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        let handled = try session.pressPickerChord(isARepeat: true)

        XCTAssertTrue(handled, "the repeat is still the picker's key")
        XCTAssertTrue(session.picker.isShowing)
    }

    /// A user who moved the row keeps their key, and the shipped one goes
    /// back to the host. Read at activation, which recording a chord in the
    /// settings window always precedes on the way back to the document.
    func testTheRecordedChord_isTheOneRead() throws {
        KeyboardShortcuts.setShortcut(.init(.period, modifiers: [.control, .command]), for: .showSymbolPicker)
        let session = try makeSession()

        XCTAssertFalse(try session.pressPickerChord(), "the shipped chord is no longer the picker's")
        XCTAssertFalse(session.picker.isShowing)

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(
                characters: ".", modifiers: [.control, .command], keyCode: UInt16(kVK_ANSI_Period),
            ),
            client: session.client,
        )
        XCTAssertTrue(handled)
        XCTAssertTrue(session.picker.isShowing)
    }

    /// Rebinding, clearing, or resetting `.showSymbolPicker` while a session
    /// stays active updates `symbolPickerShortcut` immediately without requiring
    /// `deactivateServer` / `activateServer`.
    func testRebindingOrClearingThePickerChord_takesEffectWithoutReactivation() throws {
        let session = try makeSession()

        KeyboardShortcuts.setShortcut(.init(.period, modifiers: [.control, .command]), for: .showSymbolPicker)
        XCTAssertFalse(try session.pressPickerChord(), "the old default chord must stop firing")
        XCTAssertFalse(session.picker.isShowing)

        let periodEvent = try TestFixtures.keyDownEvent(
            characters: ".", modifiers: [.control, .command], keyCode: UInt16(kVK_ANSI_Period),
        )
        XCTAssertTrue(session.controller.handle(periodEvent, client: session.client))
        XCTAssertTrue(session.picker.isShowing)
        XCTAssertTrue(session.controller.handle(periodEvent, client: session.client))
        XCTAssertFalse(session.picker.isShowing)

        KeyboardShortcuts.setShortcut(nil, for: .showSymbolPicker)
        XCTAssertFalse(session.controller.handle(periodEvent, client: session.client))
        XCTAssertFalse(session.picker.isShowing)

        KeyboardShortcuts.reset(.showSymbolPicker)
        XCTAssertTrue(try session.pressPickerChord(), "resetting restores the default chord immediately")
        XCTAssertTrue(session.picker.isShowing)
    }

    /// A client that cannot say where its caret is cannot host the picker,
    /// for the reason it cannot host the bar. The chord is still consumed.
    func testAClientWithNoCaret_opensNothing() throws {
        let session = try makeSession(caretRects: [:])

        let handled = try session.pressPickerChord()

        XCTAssertTrue(handled)
        XCTAssertFalse(session.picker.isShowing)
        XCTAssertFalse(session.controller.isSymbolPickerOpen)
        XCTAssertEqual(session.client.writes, [Self.placeholderUp, Self.placeholderDown], "no placeholder left behind")
    }

    /// A list the window refused to put up — a caret on no display — leaves
    /// no level behind: a picker recorded as open over nothing would go on
    /// swallowing the slot keys until the user found Escape.
    func testAListTheWindowRefused_leavesNoPickerBehind() throws {
        let picker = RecordingCandidatePresenter()
        picker.refusesToShow = true
        let session = try makeSession(picker: picker)

        try session.pressPickerChord()

        XCTAssertFalse(session.controller.isSymbolPickerOpen)
        XCTAssertTrue(try session.type("q"), "q starts a composition, as it does with no picker")
        XCTAssertEqual(
            session.client.writes,
            [Self.placeholderUp, Self.placeholderDown, .setMarkedText("q", selectionLocation: 1)],
        )
    }

    /// The picker is not the candidate window: switching that one off does
    /// not take the symbols away.
    func testTheCandidateWindowToggle_doesNotGateThePicker() throws {
        let session = try makeSession()
        userDefaults.set(false, forKey: SettingsStore.Keys.isCandidateWindowEnabled.name)

        try session.pressPickerChord()

        XCTAssertTrue(session.picker.isShowing)
    }

    // MARK: - Walking and picking

    /// The first key after the chord is already a pick: no category to
    /// choose first.
    func testASlotKey_writesTheSymbolAndCloses() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        try session.type("w")

        XCTAssertEqual(session.client.insertedTexts, ["，"])
        XCTAssertFalse(session.picker.isShowing)
        XCTAssertFalse(session.controller.isSymbolPickerOpen)
    }

    /// One pick, both halves (USER 2026-09-09) — and one write, so the pair
    /// cannot be split by anything the host does between two inserts.
    func testABracketPair_isOneWrite() throws {
        let session = try makeSession()
        try session.pressPickerChord()
        let pair = try XCTUnwrap(TestFixtures.shippedSymbols().firstIndex(of: "「」"))

        try session.walkPicker(cells: pair)
        try session.type("\r")

        XCTAssertEqual(session.client.writes, [Self.placeholderUp, Self.placeholderDown, .insertText("「」")])
    }

    func testReturn_writesTheHighlightedSymbol() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        try session.type("\t")
        try session.type("\r")

        XCTAssertEqual(session.client.insertedTexts, ["，"])
        XCTAssertFalse(session.picker.isShowing)
    }

    /// The arrows walk the list, and walking writes nothing.
    func testTheArrows_walkTheList() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        try session.press(.rightArrow)
        try session.press(.rightArrow)

        XCTAssertEqual(session.picker.selectedIndex, 2)
        XCTAssertEqual(session.client.writes, [Self.placeholderUp], "the placeholder stays; walking rewrites nothing")
    }

    /// Escape closes and is swallowed: the host must not see the Escape
    /// that closed a list of ours.
    func testEscape_closes_andIsSwallowed() throws {
        let session = try makeSession()
        try session.pressPickerChord()
        try session.press(.rightArrow)

        XCTAssertTrue(try session.type("\u{1B}"))

        XCTAssertFalse(session.controller.isSymbolPickerOpen)
        XCTAssertFalse(session.picker.isShowing)
        XCTAssertEqual(session.client.writes, [Self.placeholderUp, Self.placeholderDown])
    }

    /// A letter is not the picker's: the list comes down and the letter goes
    /// on to start the composition it would have started anyway.
    func testALetter_closesThePicker_andStartsComposing() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        let handled = try session.type("t")

        XCTAssertTrue(handled)
        XCTAssertFalse(session.picker.isShowing)
        XCTAssertEqual(
            session.client.writes,
            [Self.placeholderUp, Self.placeholderDown, .setMarkedText("t", selectionLocation: 1)],
            "the placeholder goes before the letter marks its own composition",
        )
    }

    /// A pick is what the user chose, not what the full-width map would
    /// make of the key that typed it: `()` stays `()` under Hanji-first too.
    func testAPick_bypassesTheFullWidthMap() throws {
        let session = try makeSession()
        session.controller.settings.storedIsHanjiFirst = true
        try session.pressPickerChord()
        let asciiParentheses = try XCTUnwrap(TestFixtures.shippedSymbols().firstIndex(of: "()"))

        try session.walkPicker(cells: asciiParentheses)
        try session.type("\r")

        XCTAssertEqual(session.client.insertedTexts, ["()"])
    }

    // MARK: - Mid-composition

    /// Commit first, then open (vChewing's order): the symbol must land after
    /// the word, not inside a composition still marked in the document.
    func testMidComposition_theChordCommitsWhatIsHighlighted_thenOpens() throws {
        let session = try composedSession()
        XCTAssertTrue(session.presenter.isShowing)

        try session.pressPickerChord()

        XCTAssertEqual(session.client.insertedTexts, [Self.composition], "Return's commit: the highlighted literal")
        XCTAssertFalse(session.presenter.isShowing, "the bar went with the composition")
        XCTAssertTrue(session.picker.isShowing)

        try session.type("q")
        XCTAssertEqual(session.client.insertedTexts, [Self.composition, "·"])
    }

    /// With no bar to take a highlight from — the candidate window switched
    /// off — the composition is committed as typed, the way ⇧Return would.
    func testMidComposition_withNoBar_theChordCommitsAsTyped_thenOpens() throws {
        userDefaults.set(false, forKey: SettingsStore.Keys.isCandidateWindowEnabled.name)
        let session = try composedSession()
        XCTAssertFalse(session.presenter.isShowing)

        try session.pressPickerChord()

        XCTAssertEqual(session.client.insertedTexts, [Self.composition])
        XCTAssertTrue(session.picker.isShowing)
    }

    /// A highlight that only NAILS a segment leaves the composition running,
    /// and the picker does not open over it: the next key still belongs to
    /// the composition's tail.
    func testMidComposition_aNailingCommit_keepsComposing_andOpensNothing() throws {
        // Which cell nails is the dictionary's business, so it is searched
        // for — one fresh session per cell, since choosing one changes state
        // (`TaigiInputControllerCandidateTests` searches the same way).
        var nailed: Session?
        for cell in 0 ..< HorizontalPageLayout.pageSize where nailed == nil {
            let session = try composedSession()
            guard try cell < XCTUnwrap(session.presenter.shownContent).cells.count else { break }
            try session.walk(cells: cell)

            try session.pressPickerChord()

            if session.client.insertedTexts.isEmpty, session.presenter.isShowing {
                nailed = session
            }
        }

        let session = try XCTUnwrap(nailed, "taigi must offer a candidate shorter than the whole buffer")
        XCTAssertFalse(session.picker.isShowing)
        XCTAssertFalse(session.controller.isSymbolPickerOpen)
    }

    /// A picked attaching mark swaps with the auto space the commit left, as
    /// a typed one would (`guá ` + `，` → `guá，`) — walking the list in
    /// between does not spend the arm, since it touched neither the document
    /// nor the caret.
    func testAPickedAttachingMark_swapsWithTheAutoSpace() throws {
        let session = try composedSession()
        session.controller.settings.isAutoSpaceEnabled = true
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)

        try session.pressPickerChord()
        XCTAssertEqual(session.client.documentTextForReads, "\(Self.composition)  ", "auto space, then the placeholder")

        try session.press(.rightArrow)
        try session.press(.leftArrow)
        try session.type("w")

        XCTAssertEqual(session.client.documentTextForReads, "\(Self.composition)，")
    }

    /// The chord after an ordinary commit does not spend the arm either: the
    /// chord itself writes nothing, so the space Return left is still the one
    /// a picked `，` swaps with.
    func testTheChordAfterAReturnCommit_keepsTheAutoSpaceArm() throws {
        let session = try composedSession()
        session.controller.settings.isAutoSpaceEnabled = true
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        try session.type("\r")
        XCTAssertEqual(session.client.documentTextForReads, "\(Self.composition) ")

        try session.pressPickerChord()
        try session.pressPickerChord(isARepeat: true)
        try session.type("w")

        XCTAssertEqual(session.client.documentTextForReads, "\(Self.composition)，")
    }

    // MARK: - Who takes it down

    func testHidePalettes_closesThePicker() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        session.controller.hidePalettes()

        XCTAssertFalse(session.picker.isShowing)
        XCTAssertFalse(session.controller.isSymbolPickerOpen)
    }

    /// A Carbon chord bypasses the key path that would take the picker down,
    /// so the action does it itself.
    func testAnotherGlobalAction_closesThePicker() throws {
        let session = try makeSession()
        try session.pressPickerChord()

        session.controller.performShortcutAction(.toggleRomanization)

        XCTAssertFalse(session.picker.isShowing)
        XCTAssertFalse(session.controller.isSymbolPickerOpen)
        XCTAssertEqual(session.controller.settings.inputMode, .poj, "the switch itself still ran")
    }

    /// Switching input modes must not queue a delayed KVO `dismissPalettes()`
    /// that tears down a symbol picker opened right after the switch.
    func testOpeningPickerRightAfterInputModeSwitch_keepsPickerOpen() async throws {
        let session = try makeSession()
        session.controller.modeFlashOverride = { _ in }

        session.controller.performShortcutAction(.toggleRomanization)
        XCTAssertEqual(session.controller.settings.inputMode, .poj)
        try session.pressPickerChord()
        XCTAssertTrue(session.picker.isShowing)

        for _ in 0 ..< 20 {
            await Task.yield()
        }

        XCTAssertTrue(session.picker.isShowing)
        XCTAssertTrue(session.controller.isSymbolPickerOpen)
    }

    /// The settings doorway never reaches the key path, and the window it
    /// opens taking focus does not guarantee this session ends — so the
    /// doorway takes the picker down itself.
    func testOpeningSettings_closesThePicker() throws {
        let session = try makeSession()
        session.controller.settingsPresenterOverride = {}
        try session.pressPickerChord()

        session.controller.showPreferences(nil)

        XCTAssertFalse(session.picker.isShowing)
        XCTAssertFalse(session.controller.isSymbolPickerOpen)
    }

    /// IMK activates the incoming session before it deactivates the outgoing
    /// one, so the outgoing session's teardown must not close a picker the
    /// arriving session raised — the bar's rule, on the picker's own owner.
    func testDeactivate_ofAnotherSession_leavesTheLiveSessionsPickerAlone() throws {
        let picker = RecordingCandidatePresenter()
        let leaving = try makeSession(picker: picker)
        let arriving = try makeSession(picker: picker)
        try arriving.pressPickerChord()

        leaving.controller.deactivateServer(leaving.client)

        XCTAssertTrue(picker.isShowing, "a session that did not raise the picker took it down")
        XCTAssertEqual(arriving.client.writes, [Self.placeholderUp], "the placeholder is the arriving session's")
        XCTAssertEqual(leaving.client.writes, [], "a session with no placeholder clears none")

        arriving.controller.deactivateServer(arriving.client)

        XCTAssertFalse(picker.isShowing, "the picker goes with the focus of the session that raised it")
        XCTAssertEqual(arriving.client.writes, [Self.placeholderUp, Self.placeholderDown])
    }

    // MARK: - Recents

    /// A pick leads the next list (USER 2026-09-19: "sort by most recently typed"), from
    /// the store — a new controller over the same defaults sees it too —
    /// and the rest of the table keeps its order behind it.
    func testAPick_leadsTheNextOpening_andOutlivesTheController() throws {
        let table = try TestFixtures.shippedSymbols()
        let first = try makeSession()
        try first.pressPickerChord()
        try first.type("w")
        XCTAssertEqual(first.client.insertedTexts, ["，"])

        let second = try makeSession()
        try second.pressPickerChord()
        let cells = try XCTUnwrap(second.picker.shownContent).cells.map(\.text)
        XCTAssertEqual(cells, ["，"] + table.filter { $0 != "，" })

        try second.type("q")
        XCTAssertEqual(second.client.insertedTexts, ["，"], "the first slot key now picks the recent")
        XCTAssertEqual(SettingsStore(userDefaults: userDefaults).recentSymbols, ["，"])
    }

    /// Closing, walking and an empty slot record nothing; only a write does.
    func testOnlyAPick_isRecorded() throws {
        let session = try makeSession()
        try session.pressPickerChord()
        try session.press(.rightArrow)
        try session.type("\u{1B}")

        XCTAssertEqual(SettingsStore(userDefaults: userDefaults).recentSymbols, [])
    }

    /// The pick reads the list the window was shown, not the store as it is
    /// by then — another writer moving the recents under an open picker
    /// must not move what a slot key means.
    func testAPick_indexesTheListThatWasShown() throws {
        let session = try makeSession()
        try session.pressPickerChord()
        SettingsStore(userDefaults: userDefaults).noteRecentSymbol("★")

        try session.type("q")

        XCTAssertEqual(session.client.insertedTexts, ["·"])
        XCTAssertEqual(
            SettingsStore(userDefaults: userDefaults).recentSymbols, ["·", "★"],
            "the pick is recorded on top of the other write",
        )
    }

    /// If inserting the picked symbol fails (for example, the session lost
    /// ownership while clearing the placeholder), nothing enters the document
    /// and the symbol must not pollute `recentSymbols`.
    func testAFailedInsert_doesNotRecordRecentSymbol() throws {
        let session = try makeSession()
        try session.pressPickerChord()
        session.client.afterSetMarkedText = { text in
            guard text.isEmpty else { return }
            session.client.afterSetMarkedText = nil
            session.controller.deactivateServer(session.client)
        }

        try session.type("w")

        XCTAssertTrue(session.client.insertedTexts.isEmpty)
        XCTAssertEqual(SettingsStore(userDefaults: userDefaults).recentSymbols, [])
    }

    // MARK: - Harness

    private struct Session: CandidateBarSession {
        let controller: TaigiInputController
        let client: RecordingTextInputClient
        /// The composing bar.
        let presenter: RecordingCandidatePresenter
        let picker: RecordingCandidatePresenter

        /// ⇥ `count` cells along the open picker — `walk(cells:)` reads the
        /// bar's selection, and the picker keeps its own.
        @MainActor
        func walkPicker(cells count: Int) throws {
            for _ in 0 ..< count {
                try type("\t")
            }
            XCTAssertEqual(picker.selectedIndex, count)
        }

        @MainActor
        @discardableResult
        func pressPickerChord(isARepeat: Bool = false) throws -> Bool {
            try controller.handle(
                TestFixtures.keyDownEvent(
                    characters: ",", modifiers: [.control, .command],
                    keyCode: UInt16(kVK_ANSI_Comma), isARepeat: isARepeat,
                ),
                client: client,
            )
        }
    }

    /// An activated session that has typed nothing yet, reading its settings
    /// from this case's own suite and the repository's symbol table.
    private func makeSession(
        picker: RecordingCandidatePresenter = RecordingCandidatePresenter(),
        caretRects: [Int: CGRect]? = nil,
    ) throws -> Session {
        let client = RecordingTextInputClient()
        client.caretRects = caretRects ?? [0: Self.caretRect, Self.compositionCaretIndex: Self.caretRect]
        let controller = try TestFixtures.makeInputController()
        controller.settings = SettingsStore(userDefaults: userDefaults)
        controller.displayLanguageOverride = TestFixtures.makeDisplayLanguageStore(.hanji, userDefaults: userDefaults)
        let bar = RecordingCandidatePresenter()
        controller.candidatePresenter = bar
        controller.symbolPickerPresenter = picker
        controller.scheduleAfterClearMarkedText = { $0() }
        controller.activateServer(client)
        return Session(controller: controller, client: client, presenter: bar, picker: picker)
    }

    /// An activated session that has typed `taigi`, so a bar is up.
    private func composedSession() throws -> Session {
        let session = try makeSession()
        try session.type(Self.composition)
        return session
    }

    private static let composition = "taigi"
    /// The picker's placeholder going in (one underlined space, caret after
    /// it) and coming out.
    private static let placeholderUp = RecordingTextInputClient.Write.setMarkedText(" ", selectionLocation: 1)
    private static let placeholderDown = RecordingTextInputClient.Write.setMarkedText("", selectionLocation: 0)
    private static let compositionCaretIndex = composition.utf16.count - 1
    private static let caretRect = CGRect(x: 120, y: 400, width: 1, height: 18)
}
