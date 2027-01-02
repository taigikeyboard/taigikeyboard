// The candidate slice end to end: keys in, bar content and document text out.

import Carbon.HIToolbox
import InputMethodKit
@testable import TaigiInputMethodCore
import XCTest

/// Drives the real controller, the real engine and the real dictionary against a
/// recording bar. What is asserted is the routing — which key changes which part
/// of the list, when the bar goes up and comes down, and who is allowed to take
/// it down — not the ranking the dictionary happens to produce.
@MainActor
final class TaigiInputControllerCandidateTests: XCTestCase {
    override func setUp() async throws {
        try await super.setUp()
        InstalledLexicon.installOnce()
        // Auto-space ships ON and would append " " after every commit here —
        // orthogonal noise to the candidate routing this suite pins, so it is
        // OFF, which doubles as OFF-gate coverage; `AutoSpaceControllerTests`
        // owns the ON behaviour. Written to `.standard` rather than through an
        // injected scratch store because the swap-rerender case needs the
        // controller and the shared coordinator's engine reading ONE domain.
        UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isAutoSpaceEnabled.name)
        // The swap starts from the factory default (Hanji-first), whatever
        // the machine's xctest domain holds — a stored value left behind by
        // an earlier run would otherwise flip which script leads every cell
        // here, and a fresh CI runner has none.
        clearSettingRestoredAtTeardown(SettingsStore.Keys.isHanjiFirst.name)
        // The cell-routing cases here are written around the §34 literal at
        // cell 0, so Show Typed Text First is pinned ON — it ships OFF since
        // 2026-10-02; the OFF bar is `…_withTheLiteralRowOff_writesTheDictionaryWord`.
        setSettingRestoredAtTeardown(SettingsStore.Keys.isLiteralRomanCandidateEnabled.name, to: true)
        // The Hanji/romanization key cases drive Output the Other Script with
        // Space, its shipped key until 2026-10-15 — recorded here so they keep
        // pinning that action; `testSpace_confirmsByDefault` clears it.
        setSettingRestoredAtTeardown(Self.otherScriptOnSpace, to: "|0020")
    }

    private static let otherScriptOnSpace = "composingShortcut.commitAlternateScript"

    override func tearDown() async throws {
        UserDefaults.standard.removeObject(forKey: SettingsStore.Keys.isAutoSpaceEnabled.name)
        try await super.tearDown()
    }

    // MARK: - Which key picks

    /// The window draws the set the scheme derives, whatever the buffer —
    /// under Standard a tone digit changes nothing about which keys pick.
    func testSlotKeyHint_followsTheScheme_whateverTheBuffer() throws {
        for scheme in ToneInputScheme.allCases {
            let session = try composedSession(under: scheme)
            XCTAssertEqual(try XCTUnwrap(session.presenter.shownContent).slotKeySet, scheme.slotKeySet, "\(scheme)")
        }

        let session = try composedSession(under: .standard)
        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "5"), client: session.client,
        )
        XCTAssertEqual(
            try XCTUnwrap(session.presenter.shownContent).slotKeySet, .bareKeys,
            "`taigi5` is picked from with the same keys as `taigi`",
        )
    }

    /// A bare digit after a tone is still typed under Standard, not a pick
    /// (USER 2026-08-28, retiring the 2026-08-24 rule): `taigi5` + `1`
    /// composes `taigi51`, and nothing reaches the document.
    func testAfterATone_aBareDigitIsStillTyped_underStandard() throws {
        let session = try composedSession(under: .standard)
        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "5"), client: session.client,
        )
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "1"), client: session.client,
        )

        XCTAssertEqual(session.client.insertedTexts.last, nil)
        guard case .setMarkedText = session.client.writes.last else {
            return XCTFail("the digit should have re-rendered the composition — got \(session.client.writes)")
        }
    }

    /// The drawn keys are the digits once Telex holds the letters.
    func testSlotKeyHint_isTheDigits_underTelex() throws {
        try withToneScheme(.telex) {
            let session = try composedSession()

            XCTAssertEqual(
                try XCTUnwrap(session.presenter.shownContent).slotKeySet,
                .digits,
            )
        }
    }

    /// The hint is a per-show snapshot, so a scheme change reaches it on the
    /// very next keystroke — the window is never told a key set that has been
    /// replaced.
    func testSlotKeyHint_followsASchemeChangeOnTheNextKeystroke() throws {
        let session = try composedSession()
        XCTAssertEqual(try XCTUnwrap(session.presenter.shownContent).slotKeySet, .bareKeys)

        try withToneScheme(.telex) {
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "k"), client: session.client,
            )

            XCTAssertEqual(
                try XCTUnwrap(session.presenter.shownContent).slotKeySet, .digits,
            )
        }
    }

    // MARK: - Telex

    /// S32: `te` + `v` marks the pending syllable with tone 2 — the engine
    /// keeps `te2` and renders `té`. The key reaches the engine as a Telex
    /// key, not as a letter appended to the buffer.
    func testTelex_aToneLetter_marksThePendingSyllable() throws {
        try withToneScheme(.telex) {
            let session = try makeSession()
            for character in ["t", "e"] {
                _ = try session.controller.handle(
                    TestFixtures.keyDownEvent(characters: character), client: session.client,
                )
            }
            session.client.clearWrites()

            let handled = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "v"), client: session.client,
            )

            XCTAssertTrue(handled)
            XCTAssertEqual(session.client.insertedTexts, [], "nothing is committed by a tone")
            guard case let .setMarkedText(marked, _) = try XCTUnwrap(session.client.writes.last) else {
                return XCTFail("the tone should have re-rendered the composition — got \(session.client.writes)")
            }
            XCTAssertEqual(marked, "té")
        }
    }

    /// Under Standard the same `v` is a letter, appended verbatim — the
    /// negative control for the case above.
    func testStandard_theSameLetter_isAppended() throws {
        let session = try makeSession()
        for character in ["t", "e", "v"] {
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: character), client: session.client,
            )
        }

        guard case let .setMarkedText(marked, _) = try XCTUnwrap(session.client.writes.last) else {
            return XCTFail("expected a marked-text write — got \(session.client.writes)")
        }
        XCTAssertEqual(marked, "tev")
    }

    // MARK: - Type - with f

    /// INVARIANT_F_TYPES_HYPHEN / INVARIANT_LEADING_HYPHENS_COMPOSE_IN_BUFFER:
    /// with the setting on, an idle `f` is the `-` key under either scheme —
    /// `ff` composes `"--"` in-buffer with no premature inserts and no
    /// candidate bar, then `ah` renders marked text `"--ah"`.
    func testTypeHyphenWithF_anIdleF_typesTheKhinsiannMarker_underEitherScheme() throws {
        try withSetting(SettingsStore.Keys.isFHyphenEnabled.name, to: true) {
            for scheme in ToneInputScheme.allCases {
                try withToneScheme(scheme) {
                    let session = try makeSession()
                    for character in ["f", "f"] {
                        let handled = try session.controller.handle(
                            TestFixtures.keyDownEvent(characters: character), client: session.client,
                        )
                        XCTAssertTrue(handled, "\(scheme)")
                    }
                    XCTAssertEqual(session.client.insertedTexts, [], "\(scheme)")
                    XCTAssertNil(session.presenter.shownContent, "\(scheme): hyphen-only buffer lists nothing")
                    guard case let .setMarkedText(markedHyphens, _) = try XCTUnwrap(session.client.writes.last) else {
                        return XCTFail("\(scheme): expected marked '--' — got \(session.client.writes)")
                    }
                    XCTAssertEqual(markedHyphens, "--", "\(scheme)")

                    for character in ["a", "h"] {
                        _ = try session.controller.handle(
                            TestFixtures.keyDownEvent(characters: character), client: session.client,
                        )
                    }
                    guard case let .setMarkedText(marked, _) = try XCTUnwrap(session.client.writes.last) else {
                        return XCTFail("\(scheme): expected a composition — got \(session.client.writes)")
                    }
                    XCTAssertEqual(marked, "--ah", "\(scheme)")
                }
            }
        }
    }

    /// Under Standard with the setting on, `f` is no slot key: with the bar up
    /// it reaches the composition as the hyphen instead of picking, and the
    /// bar draws the row without it (`bareKeysWithoutF`).
    func testTypeHyphenWithF_underStandard_fHyphenatesInsteadOfPicking() throws {
        try withSetting(SettingsStore.Keys.isFHyphenEnabled.name, to: true) {
            let session = try composedSession(under: .standard)
            XCTAssertEqual(try XCTUnwrap(session.presenter.shownContent).slotKeySet, .bareKeysWithoutF)
            session.client.clearWrites()

            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "f"), client: session.client,
            )

            XCTAssertEqual(session.client.insertedTexts, [], "`f` picks nothing")
            guard case let .setMarkedText(marked, _) = try XCTUnwrap(session.client.writes.last) else {
                return XCTFail("`f` should have re-rendered the composition — got \(session.client.writes)")
            }
            XCTAssertTrue(marked.hasSuffix("-"), marked)
        }
    }

    /// With the setting off (the default), `f` is a plain letter under Telex
    /// too — it is no Telex key — so an idle `f` starts a composition.
    func testTelex_withTypeHyphenWithFOff_fIsALetter() throws {
        try withToneScheme(.telex) {
            let session = try makeSession()
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "f"), client: session.client,
            )

            XCTAssertEqual(session.client.insertedTexts, [])
            guard case let .setMarkedText(marked, _) = try XCTUnwrap(session.client.writes.last) else {
                return XCTFail("expected a composition — got \(session.client.writes)")
            }
            XCTAssertEqual(marked, "f")
        }
    }

    // MARK: - The Hanji/romanization key

    /// Out of the box Space is a second Confirm Key (USER 2026-10-15): it
    /// writes what Return writes.
    func testSpace_confirmsByDefault() throws {
        UserDefaults.standard.removeObject(forKey: Self.otherScriptOnSpace)
        let viaReturn = try composedSession()
        try viaReturn.walkToFirstTwoScriptCell()
        viaReturn.client.clearWrites()
        _ = try viaReturn.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r"), client: viaReturn.client,
        )

        let viaSpace = try composedSession()
        try viaSpace.walkToFirstTwoScriptCell()
        viaSpace.client.clearWrites()
        _ = try viaSpace.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: viaSpace.client,
        )

        XCTAssertEqual(viaSpace.client.insertedTexts.last, viaReturn.client.insertedTexts.last)
    }

    /// Space on Output the Other Script writes the highlighted candidate in
    /// the script Return does not — what makes `我ê名` cost one key for the
    /// romanized word instead of a round trip through the output setting.
    func testSpace_commitsTheOtherScript() throws {
        let session = try composedSession()
        // Whichever script the output leads with (Hanji by default), the
        // cell's annotation IS the other one — on screen under the primary.
        let otherScript = try XCTUnwrap(session.walkToFirstTwoScriptCell().annotation)
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        )

        XCTAssertEqual(session.client.insertedTexts.last, otherScript)
    }

    /// And Return still writes the primary one, from the same list — the two
    /// keys are the two scripts, and neither moves the output setting.
    func testReturnAndSpace_writeTheTwoScriptsOfTheSameCandidate() throws {
        let viaReturn = try composedSession()
        try viaReturn.walkToFirstTwoScriptCell()
        viaReturn.client.clearWrites()
        _ = try viaReturn.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r"), client: viaReturn.client,
        )

        let viaSpace = try composedSession()
        try viaSpace.walkToFirstTwoScriptCell()
        viaSpace.client.clearWrites()
        _ = try viaSpace.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: viaSpace.client,
        )

        XCTAssertNotEqual(
            viaSpace.client.insertedTexts.last,
            viaReturn.client.insertedTexts.last,
            "the same candidate, the two scripts",
        )
        XCTAssertEqual(
            viaSpace.controller.settings.storedIsHanjiFirst,
            viaReturn.controller.settings.storedIsHanjiFirst,
            "neither key moves the output setting — that is the point",
        )
    }

    /// ⇧ on a slot key is Space aimed at that slot: the cell's OTHER script,
    /// without walking the highlight there first (USER 2026-09-10). Under
    /// Standard the letter's capital, under Telex the digit's key code —
    /// `⇧2` types `@` on a US layout.
    /// Carbon's `1`…`9` key codes, in digit order (`6` and `9` sit out of
    /// numeric order): the key the core reads a shifted digit off.
    private static let numberRowKeyCodes: [UInt16] = [
        kVK_ANSI_1, kVK_ANSI_2, kVK_ANSI_3, kVK_ANSI_4, kVK_ANSI_5,
        kVK_ANSI_6, kVK_ANSI_7, kVK_ANSI_8, kVK_ANSI_9,
    ].map(UInt16.init)

    func testShiftOnASlotKey_writesThatSlotsOtherScript_withoutWalking() throws {
        let keys: [(name: String, scheme: ToneInputScheme, event: (Int) throws -> NSEvent)] = [
            ("⇧letter", .standard, { slot in
                try TestFixtures.keyDownEvent(
                    characters: CandidateSlotKeySet.bareKeyRow[slot].uppercased(), modifiers: .shift,
                )
            }),
            ("⇧digit", .telex, { slot in
                try TestFixtures.keyDownEvent(
                    characters: "@", modifiers: .shift, keyCode: Self.numberRowKeyCodes[slot],
                )
            }),
        ]
        for (name, scheme, event) in keys {
            try withToneScheme(scheme) {
                let session = try composedSession()
                let cells = try XCTUnwrap(session.presenter.shownContent).cells
                let index = try XCTUnwrap(cells.firstTwoScriptIndex, name)
                let otherScript = try XCTUnwrap(cells[index].annotation, name)
                // Cell 0 is the unkeyed §34 literal, so the keys start one
                // cell in (`CandidateIndexLabel.keySlotShift`).
                let keySlot = index - 1
                session.client.clearWrites()

                let handled = try session.controller.handle(event(keySlot), client: session.client)

                XCTAssertTrue(handled, name)
                XCTAssertEqual(session.client.insertedTexts.last, otherScript, name)
                XCTAssertFalse(
                    session.presenter.calls.contains {
                        if case .navigate = $0 {
                            true
                        } else {
                            false
                        }
                    },
                    "\(name): the highlight never walked there first",
                )
            }
        }
    }

    /// The mode never moves, however many times the key is used: this is a
    /// per-word choice, not a toggle wearing a different hat.
    func testSpace_leavesTheOutputSettingAlone() throws {
        let session = try composedSession()
        let before = session.controller.settings.storedIsHanjiFirst

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        )

        XCTAssertEqual(session.controller.settings.storedIsHanjiFirst, before)
    }

    /// The mirror image, in Hanji mode — the direction the `我ê名` example is
    /// actually typed in: Return writes the hanji, Space writes the
    /// romanization, and the key is the same key either way.
    func testSwappedMode_ReturnWritesHanjiAndSpaceWritesRomanization() throws {
        try withRestoredSwapSetting {
            UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isHanjiFirst.name)

            let viaReturn = try composedSession()
            let cell = try viaReturn.walkToFirstTwoScriptCell()
            viaReturn.client.clearWrites()
            _ = try viaReturn.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r"), client: viaReturn.client,
            )

            let viaSpace = try composedSession()
            try viaSpace.walkToFirstTwoScriptCell()
            viaSpace.client.clearWrites()
            _ = try viaSpace.controller.handle(
                TestFixtures.keyDownEvent(characters: " "), client: viaSpace.client,
            )

            // Swapped, the cell leads with the hanji and annotates the roman.
            XCTAssertEqual(viaReturn.client.insertedTexts.last, cell.text, "Return: the hanji")
            XCTAssertEqual(
                viaSpace.client.insertedTexts.last, cell.annotation, "Space: the romanization",
            )
        }
    }

    /// A candidate with only one script has nothing to flip to, so Output the
    /// Other Script writes that one script, as Return does (USER 2026-11-07).
    ///
    /// Driven through the real production source of a hanji-less candidate: the
    /// §34 literal-romanization candidate, which the engine prepends at index 0
    /// under the shipped Show Typed Text First default, and which the bar opens
    /// highlighted.
    func testSpace_onASingleScriptCandidate_writesItsOneScript() throws {
        let session = try composedSession()
        let leading = try XCTUnwrap(session.presenter.shownContent).cells[0]
        XCTAssertNil(leading.annotation, "the literal candidate has no second script to offer")
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        )

        XCTAssertEqual(session.client.insertedTexts.last, leading.text)
    }

    // MARK: - Hanji with Romanization: two cells per candidate

    /// Under Hanji with Romanization a candidate is two adjacent one-script cells — the Hanji, then
    /// its romanization — not one formatted label (USER 2026-09-02). Pinned
    /// against the Hanji–Romanization Pairing bar for the same composition, so the assertion follows
    /// whatever the dictionary ranks first rather than naming it.
    func testCombined_showsTheHanjiAndItsRomanizationAsAdjacentCells() throws {
        let sideBySideSession = try composedSession()
        let sideBySide = try XCTUnwrap(sideBySideSession.presenter.shownContent).cells
        let leading = try XCTUnwrap(sideBySide.firstTwoScriptCell, "taigi has a candidate carrying both scripts")
        let annotation = try XCTUnwrap(leading.annotation)
        // Side by side, the cell leads with the script the stored swap puts
        // first; Hanji with Romanization orders its cells Hanji-first whatever
        // is stored (desktop-core `effective_hanji_first`).
        let isHanjiFirst = sideBySideSession.controller.settings.storedIsHanjiFirst
        let hanji = isHanjiFirst ? leading.text : annotation
        let romanization = isHanjiFirst ? annotation : leading.text

        try withDisplayMode(.combined) {
            let cells = try XCTUnwrap(composedSession().presenter.shownContent).cells

            XCTAssertEqual(cells[0].text, Self.composition, "§34's literal still leads, one script")
            try assertRomanizationFollowsHanji(in: cells, hanji: hanji, romanization: romanization)
            XCTAssertTrue(cells.allSatisfy { $0.annotation == nil }, "one script per cell, no annotation")
            XCTAssertFalse(cells.contains { $0.text == "\(hanji) \(romanization)" }, "no formatted label")
        }
    }

    // MARK: - No selection mode

    /// `↓` walks into the list and nothing more (USER 2026-08-28, retiring the
    /// latch that made a bare digit pick after it): under Standard the `1`
    /// that follows is still the tone of the syllable, and the hint has not
    /// moved. (Under Telex a digit IS the pick, by design — S32.)
    func testDownArrow_doesNotTurnABareDigitIntoAPick_underStandard() throws {
        let session = try composedSession(under: .standard)
        session.press(.downArrow)
        XCTAssertEqual(try XCTUnwrap(session.presenter.shownContent).slotKeySet, .bareKeys)
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "1"), client: session.client,
        )

        XCTAssertEqual(
            session.client.insertedTexts.last, nil,
            "`taigi` + `1` tones the last syllable — nothing is written",
        )
    }

    /// Walking the bar is how a Taigi typist LOOKS at the homophones before
    /// deciding which tone to add — a glance, not a mode change.
    func testWalkingTheBar_leavesTheDigitsAsTones() throws {
        let session = try composedSession()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\t"), client: session.client,
        )

        XCTAssertEqual(try XCTUnwrap(session.presenter.shownContent).slotKeySet, .bareKeys)
    }

    // MARK: - Showing

    func testTypingRomanization_putsCandidatesOnTheBar() throws {
        let session = try composedSession()

        let content = try XCTUnwrap(session.presenter.shownContent)
        XCTAssertFalse(content.cells.isEmpty, "the dictionary has entries for taigi")
        XCTAssertEqual(
            session.presenter.selectedIndex,
            0,
            "a fresh list starts on its first candidate",
        )
    }

    /// A cell leads with the script the commit leads with, under one settings
    /// snapshot. A bar showing the romanization while the document gets the
    /// hanji is a visible defect, and what keeps them together is that the cell
    /// and the commit resolve the swap setting from the same snapshot
    /// (desktop-core's `composing/presentation.rs` and the commit).
    ///
    /// Under the shipped defaults the two are the same string; the general
    /// rule — the cell leads with the script the commit leads with, whatever
    /// the output settings — is pinned at the mapping level by desktop-core
    /// (`tests/composing_manager.rs`
    /// `the_mac_commits_what_each_cell_shows_and_the_flip_the_other_script`).
    func testBarCellPrimary_isWhatCommittingWrites() throws {
        let session = try composedSession()
        let firstCell = try XCTUnwrap(session.presenter.shownContent).cells[0]
        session.client.clearWrites()

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)

        XCTAssertEqual(session.client.insertedTexts.last, firstCell.text)
    }

    // INVARIANT_CANDIDATE_CELL_SHOWS_BOTH_SCRIPTS (behavioral-invariants.md §42)
    /// The window shows BOTH scripts by default, matching iOS and Android: a
    /// Taigi word is the `(Hanji, romanization)` pair, and a bar showing one of them
    /// makes different words read identically.
    func testBarCells_carryBothScriptsByDefault() throws {
        let session = try composedSession()

        let cells = try XCTUnwrap(session.presenter.shownContent).cells

        XCTAssertTrue(
            cells.contains { $0.annotation?.isEmpty == false },
            "taigi has hanji candidates, so some cell must show its other script",
        )
    }

    func testCandidatesAreAnchoredToTheCaret_notToTheStartOfTheMarkedRegion() throws {
        let session = try composedSession()

        guard case let .show(_, caretRect) = try XCTUnwrap(session.presenter.calls.last) else {
            return XCTFail("the bar must have been shown")
        }
        XCTAssertEqual(caretRect, Self.caretRectAtEndOfComposition)
        XCTAssertEqual(
            session.client.caretRectQueries.last,
            Self.caretIndex,
            "the anchor is the last character of the marked region; index 0 is its start, "
                + "so the bar would drift further from the caret the longer the composition ran",
        )
    }

    /// Clients that cannot place an index answer with a zero rectangle, and the
    /// walk goes back until one of them is real — McBopomofo's loop
    /// (`InputMethodController.swift:886-891`).
    func testCaretAnchor_walksBackUntilTheClientAnswers() throws {
        let session = try composedSession(caretRects: [0: Self.caretRectAtEndOfComposition])

        XCTAssertNotNil(session.presenter.shownContent, "an earlier index answered, so the bar can be placed")
        XCTAssertEqual(
            session.client.caretRectQueries.suffix(2),
            [1, 0],
            "the walk steps back one index at a time rather than giving up at the end",
        )
    }

    func testCaretAnchorUnavailable_keepsTheBarHidden() throws {
        let session = try composedSession(caretRects: [:])

        XCTAssertFalse(
            session.presenter.isShowing,
            "a bar parked at the screen's corner would point at text that is not there",
        )
    }

    /// The list has to be dropped with the window, not merely hidden behind it.
    /// The key contract turns on whether candidates are on screen, so a model
    /// left alive behind a hidden bar swallows the arrows and lets Space commit a
    /// candidate nobody can see.
    func testCaretAnchorUnavailable_returnsTheArrowsToTheHost() throws {
        let session = try composedSession(caretRects: [:])

        let handled = try session.controller.handle(
            TestFixtures.arrowKeyDownEvent(.rightArrow),
            client: session.client,
        )

        XCTAssertFalse(handled, "there is no visible list for an arrow to walk")
    }

    func testCaretAnchorUnavailable_leavesSpaceAsTheDocumentsSpace() throws {
        let session = try composedSession(caretRects: [:])
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "),
            client: session.client,
        )

        XCTAssertEqual(
            session.client.insertedTexts.joined(),
            "taigi ",
            "committing an unseen candidate would put a word in the document the user never saw offered",
        )
    }

    /// A client whose caret really is at the screen origin still reports a line
    /// height, and rejecting it would hide the bar for a client that answered.
    func testCaretAtTheScreenOrigin_isARealAnchor() throws {
        let atOrigin = CGRect(x: 0, y: 0, width: 1, height: 18)
        let session = try composedSession(caretRects: [Self.caretIndex: atOrigin])

        guard case let .show(_, caretRect) = try XCTUnwrap(session.presenter.calls.last) else {
            return XCTFail("the bar must have been shown")
        }
        XCTAssertEqual(caretRect, atOrigin)
    }

    /// INVARIANT_TPS_PREEDIT_HANJI_CONVERSION (§59): under TPS the list is the
    /// word before the caret's, so the bar sits under that word, not at the
    /// end of the marked text. trace, read by running (seam
    /// `under_tps_the_list_anchors_at_the_caret`): `e` `8` Space `1` `8` `5`
    /// marks 家罷; ← steps over 罷 to caret 1, so ↓ lists 家 and the walk
    /// starts at index 0.
    func testTpsList_anchorsUnderTheWordBeforeTheCaret() throws {
        let key = SettingsStore.Keys.inputMode.name
        clearSettingRestoredAtTeardown(key)
        UserDefaults.standard.set(InputMode.tps.rawValue, forKey: key)
        let underJia = CGRect(x: 100, y: 400, width: 1, height: 18)
        let underBa = CGRect(x: 120, y: 400, width: 1, height: 18)
        let session = try makeSession(caretRects: [0: underJia, 1: underBa])
        for character in ["e", "8", " ", "1", "8", "5"] {
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: character),
                client: session.client,
            )
        }

        session.press(.leftArrow)
        session.press(.downArrow)

        guard case let .show(_, caretRect) = try XCTUnwrap(session.presenter.calls.last) else {
            return XCTFail("↓ must have shown the list of 家")
        }
        XCTAssertEqual(caretRect, underJia, "the bar points at 家, whose list it is, not at 罷 at the end")
    }

    // MARK: - Navigating

    func testArrowKeys_moveTheHighlightAndClampAtTheStart() throws {
        let session = try composedSession()

        session.press(.rightArrow)
        XCTAssertEqual(session.presenter.selectedIndex, 1)

        session.press(.leftArrow)
        session.press(.leftArrow)
        XCTAssertEqual(
            session.presenter.selectedIndex,
            0,
            "the highlight stops at the first candidate rather than wrapping to the last",
        )
    }

    /// Where a page turn LANDS depends on measured widths, so the geometry is
    /// pinned by `HorizontalPageLayoutTests` — what this seam owes is that the
    /// key reaches the window as the right direction and is consumed.
    func testPagingKeys_reachTheWindowAsDirections() throws {
        let session = try composedSession()

        session.press(.pageDown)
        session.press(.pageUp)

        XCTAssertTrue(session.presenter.calls.contains(.navigate(.pageDown)))
        XCTAssertTrue(session.presenter.calls.contains(.navigate(.pageUp)))
    }

    /// ⌥← steps the caret inside the marked text and refreshes the caret-scoped
    /// candidate bar for `"taig"`. The next typed character lands at the caret
    /// and the bar refreshes again for the new prefix.
    func testOptionLeft_movesTheCaretAndRefreshesTheBar_andTheNextKeyLandsThere() throws {
        let session = try composedSession()
        let callsBefore = session.presenter.calls.count
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.arrowKeyDownEvent(.leftArrow, modifiers: .option),
            client: session.client,
        )

        XCTAssertTrue(handled)
        let callsAfterMove = session.presenter.calls.count
        XCTAssertGreaterThan(callsAfterMove, callsBefore, "caret move refreshes the bar for the prefix before the caret")
        XCTAssertEqual(session.client.writes, [.setMarkedText("taigi", selectionLocation: 4)])

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "h"), client: session.client)

        XCTAssertEqual(session.client.writes.last, .setMarkedText("taighi", selectionLocation: 5))
        XCTAssertGreaterThan(session.presenter.calls.count, callsAfterMove, "typing refetches the bar")
    }

    func testOptionLeft_reachesTheHostWhenNothingIsComposing() throws {
        let session = try makeSession()

        let handled = try session.controller.handle(
            TestFixtures.arrowKeyDownEvent(.leftArrow, modifiers: .option),
            client: session.client,
        )

        XCTAssertFalse(handled, "with no composition, ⌥← is the host's word jump")
    }

    func testArrowKeys_reachTheHostWhenNoBarIsUp() throws {
        let session = try makeSession()

        let handled = try session.controller.handle(
            TestFixtures.arrowKeyDownEvent(.rightArrow),
            client: session.client,
        )

        XCTAssertFalse(handled, "with nothing to navigate, the arrow moves the host's caret")
    }

    // MARK: - Committing

    func testReturn_commitsTheHighlightedCandidate() throws {
        let session = try composedSession()
        session.press(.rightArrow)
        let highlighted = try XCTUnwrap(session.presenter.shownContent).cells[1].text
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r"),
            client: session.client,
        )

        XCTAssertTrue(handled)
        XCTAssertEqual(
            session.client.insertedTexts.last,
            highlighted,
            "Return takes the candidate the user moved to, not the one the list opened on",
        )
    }

    /// ⇥ walks the bar rather than committing from it, pairing with the ⇧⇥ that
    /// already walked back (the Next Candidate row's default). Space held this
    /// job until 2026-08-25, when it became the Hanji/romanization key.
    func testTab_walksToTheNextCandidateWithoutCommitting() throws {
        let session = try composedSession()
        let cells = try XCTUnwrap(session.presenter.shownContent).cells
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\t"),
            client: session.client,
        )

        XCTAssertTrue(handled)
        XCTAssertTrue(session.client.insertedTexts.isEmpty, "walking the bar writes nothing")
        XCTAssertEqual(session.presenter.selectedIndex, 1)
        XCTAssertEqual(try XCTUnwrap(session.presenter.shownContent).cells, cells)
    }

    /// Each key that names the second slot commits the second candidate,
    /// under the scheme that puts it there: the bare `w` under Standard, the
    /// bare `2` under Telex.
    func testEverySlotKey_commitsThatSlotOfTheVisiblePage() throws {
        let keys: [(name: String, scheme: ToneInputScheme, event: () throws -> NSEvent)] = [
            ("w", .standard, { try TestFixtures.keyDownEvent(characters: "w") }),
            ("2", .telex, { try TestFixtures.keyDownEvent(characters: "2") }),
        ]
        for (name, scheme, event) in keys {
            try withToneScheme(scheme) {
                let session = try composedSession()
                // Key slot 1 is cell 2: cell 0 is the unkeyed §34 literal, so
                // the keys start one cell in (`CandidateIndexLabel.keySlotShift`).
                let secondKeyedCell = try XCTUnwrap(session.presenter.shownContent).cells[2].text
                session.client.clearWrites()

                let handled = try session.controller.handle(event(), client: session.client)

                XCTAssertTrue(handled, name)
                XCTAssertEqual(session.client.insertedTexts.last, secondKeyedCell, name)
            }
        }
    }

    /// A candidate that consumes only part of the buffer is nailed rather than
    /// finalized: nothing reaches the document, the rest of the composition
    /// carries on, and the bar has to come back holding candidates for the tail
    /// that is left. Without the refresh it would keep offering spans measured
    /// against bytes the nail has already consumed.
    func testCommittingAPartialCandidate_keepsTheBarUpWithFreshCandidates() throws {
        // Which slot holds a shorter-than-the-buffer candidate is the
        // dictionary's business, so it is searched for rather than hardcoded —
        // one fresh session per slot, since choosing one changes the state.
        var nailed: (session: Session, firstPage: CandidateWindowContent)?
        // Every index answers, like a real text view: the nail re-marks the
        // buffer shorter than `taigi` (`台gi` Hanji-first), and the tail's bar
        // must still find an anchor there.
        let everyIndex = Dictionary(
            uniqueKeysWithValues: (0 ... Self.caretIndex).map { ($0, Self.caretRectAtEndOfComposition) },
        )
        for slot in 0 ..< HorizontalPageLayout.pageSize where nailed == nil {
            let session = try composedSession(caretRects: everyIndex)
            let firstPage = try XCTUnwrap(session.presenter.shownContent)
            guard slot < firstPage.cells.count else { break }
            session.client.clearWrites()

            let slotKey = CandidateSlotKeySet.bareKeyRow[slot]
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: slotKey),
                client: session.client,
            )

            // A nail re-marks the composition with its head resolved; a key
            // that wrote nothing, or was typed onto the buffer, is no nail.
            guard session.client.insertedTexts.isEmpty, session.presenter.isShowing,
                  case let .setMarkedText(marked, _) = session.client.writes.last,
                  marked != Self.composition, marked != Self.composition + slotKey
            else { continue }
            nailed = (session, firstPage)
        }

        let (session, firstPage) = try XCTUnwrap(
            nailed,
            "taigi must offer a candidate shorter than the whole buffer for a nail to be reachable",
        )
        let tailPage = try XCTUnwrap(
            session.presenter.shownContent,
            "the composition is still running, so the user still needs candidates for its tail",
        )
        XCTAssertNotEqual(tailPage.cells, firstPage.cells, "the tail is a different buffer to segment")
        XCTAssertEqual(session.presenter.selectedIndex, 0, "a fresh list starts on its first candidate")
    }

    /// Choosing candidates until there is no tail left must end — with the
    /// document written and the bar down — rather than loop.
    func testCommittingCandidatesUntilTheBufferRunsOut_endsWithTheBarDown() throws {
        let session = try composedSession()
        let confirm = try TestFixtures.keyDownEvent(characters: "\r")

        // One press per syllable is the most that can be needed; the extra
        // iterations exist so a failure reads as "never ended" rather than
        // "ended one press later than the fixture guessed".
        for _ in 0 ..< (Self.composition.count + 1) where session.presenter.isShowing {
            _ = session.controller.handle(confirm, client: session.client)
        }

        XCTAssertFalse(
            session.presenter.isShowing,
            "an ended composition has nothing left to choose between",
        )
        XCTAssertFalse(
            session.client.insertedTexts.isEmpty,
            "the chosen candidates must reach the document",
        )
    }

    // MARK: - §34 literal leads under Show Typed Text First

    /// The bar opens on the typed letters — the §34 literal, one script, with
    /// Show Typed Text First ON (pinned in `setUp`) — so Return writes
    /// exactly what was typed in either output mode; the dictionary's first
    /// candidate is one cell along.
    func testReturn_onAFreshBar_writesTheTypedLiteral_inEitherMode() throws {
        for swapped in [false, true] {
            try withSetting(SettingsStore.Keys.isHanjiFirst.name, to: swapped) {
                let session = try composedSession()
                let cells = try XCTUnwrap(session.presenter.shownContent).cells
                XCTAssertEqual(cells[0].text, Self.composition, "swapped=\(swapped)")
                XCTAssertNil(cells[0].annotation, "one script — swapped=\(swapped)")
                XCTAssertNotNil(cells[1].annotation, "the dictionary's first candidate is next — swapped=\(swapped)")
                session.client.clearWrites()

                _ = try session.controller.handle(
                    TestFixtures.keyDownEvent(characters: "\r"), client: session.client,
                )

                XCTAssertEqual(session.client.insertedTexts.last, Self.composition, "swapped=\(swapped)")
                XCTAssertFalse(session.presenter.isShowing, "swapped=\(swapped)")
            }
        }
    }

    /// Show Typed Text First OFF, driven through the real `UserDefaults` the shipped
    /// settings provider reads: the forced §34 row is gone, so the bar opens on
    /// a dictionary candidate that carries both scripts and Return writes that
    /// word rather than the typed letters.
    func testReturn_onAFreshBar_withTheLiteralRowOff_writesTheDictionaryWord() throws {
        try withSetting(SettingsStore.Keys.isLiteralRomanCandidateEnabled.name, to: false) {
            let session = try composedSession()
            let cells = try XCTUnwrap(session.presenter.shownContent).cells
            XCTAssertNotNil(cells[0].annotation, "nothing forces a one-script row to the front")
            session.client.clearWrites()

            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r"), client: session.client,
            )

            let written = try XCTUnwrap(session.client.insertedTexts.last)
            XCTAssertNotEqual(written, Self.composition, "the dictionary word, not the typed letters")
            XCTAssertEqual(written, cells[0].text)
        }
    }

    /// Off the literal the two commit keys part ways: Return takes the
    /// highlighted candidate (`testReturn_commitsTheHighlightedCandidate`),
    /// ⇧Return still the letters that were typed.
    func testShiftReturn_afterWalking_stillWritesTheLiteral() throws {
        let session = try composedSession()
        try session.walkToFirstTwoScriptCell()
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client,
        )

        XCTAssertEqual(session.client.insertedTexts.last, Self.composition)
    }

    func testShiftReturn_commitsTheLiteralAndTakesTheBarDown() throws {
        let session = try composedSession()
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift),
            client: session.client,
        )

        XCTAssertEqual(
            session.client.insertedTexts.last,
            "taigi",
            "⇧Return keeps the letters that were typed, not the candidate the bar suggested",
        )
        XCTAssertFalse(session.presenter.isShowing)
    }

    func testEscape_takesTheBarDownWithTheComposition() throws {
        let session = try composedSession()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\u{1B}"),
            client: session.client,
        )

        XCTAssertFalse(session.presenter.isShowing)
    }

    // MARK: - Ownership

    func testDeactivate_afterAnotherSessionTookOver_leavesTheNewBarAlone() throws {
        let presenter = RecordingCandidatePresenter()
        let leaving = try composedSession(presenter: presenter)
        // IMK activates the incoming session before it deactivates the outgoing
        // one, and the arriving session is what takes the bar over.
        _ = try composedSession(presenter: presenter)
        XCTAssertTrue(presenter.isShowing, "the arriving session put its own bar up")

        leaving.controller.deactivateServer(leaving.client)

        XCTAssertTrue(
            presenter.isShowing,
            """
            the outgoing session no longer owns the bar, so its late teardown must not take down \
            the incoming session's candidates
            """,
        )
    }

    func testActivate_takesDownABarLeftByAnEarlierSession() throws {
        let presenter = RecordingCandidatePresenter()
        _ = try composedSession(presenter: presenter)
        XCTAssertTrue(presenter.isShowing)

        _ = try makeSession(presenter: presenter)

        XCTAssertFalse(
            presenter.isShowing,
            "a session that starts typing must not inherit the candidates of the one before it",
        )
    }

    func testHidePalettes_takesTheBarDownWithoutEndingTheComposition() throws {
        let session = try composedSession()
        session.client.clearWrites()

        session.controller.hidePalettes()

        XCTAssertFalse(session.presenter.isShowing)
        XCTAssertTrue(
            session.client.insertedTexts.isEmpty,
            "the system asked for the screen back, not for the user's composition to be finished",
        )
        // The composition is still the engine's, so the next character extends it.
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: session.client)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("taigia", selectionLocation: 6))
    }

    /// Switching romanization has to take the bar with it. The candidates on
    /// screen were fetched under the old romanization, and Space commits
    /// whichever one is highlighted — a bar left standing would write a
    /// candidate the new mode would never have offered.
    ///
    /// Driven through `performShortcutAction`, the path the ⌃⌘R hotkey takes —
    /// the input-source menu no longer carries the switch (USER 2026-08-21) —
    /// against a real composition: asserting only that a hide was requested
    /// would pass against a bar that stayed up because the hide named the
    /// wrong session.
    func testSwitchingRomanization_takesTheBarDown() throws {
        let session = try composedSession()
        session.controller.settings = try makeScratchSettingsStore()
        XCTAssertTrue(session.presenter.isShowing, "the composition put a bar up to take down")

        session.controller.performShortcutAction(.toggleRomanization)

        XCTAssertFalse(session.presenter.isShowing)
        XCTAssertEqual(session.controller.settings.inputMode, .poj)
    }

    /// The Hanji/romanization swap keeps the bar UP: it changes how a candidate displays and
    /// commits, never which candidates exist — dismissing here read as the
    /// window vanishing on the hotkey (real device, 2026-08-21). The same list
    /// re-renders with the scripts flipped, and the selection keeps its index.
    /// Saves and restores the REAL stored swap value around `body`: the toggle
    /// must land in the same defaults domain the manager's settings provider
    /// reads — `.standard` — so a suite cannot stand in, and a flip left
    /// behind would fail unrelated cases on the NEXT run (the
    /// `savedShortcuts` pattern).
    private func withRestoredSwapSetting(_ body: () throws -> Void) rethrows {
        try withSetting(SettingsStore.Keys.isHanjiFirst.name, to: nil, body)
    }

    /// Hanji with Romanization's adjacency: the Hanji is a cell of its own, its romanization the
    /// very next one.
    private func assertRomanizationFollowsHanji(
        in cells: [CandidateCellContent], hanji: String, romanization: String,
        file: StaticString = #filePath, line: UInt = #line,
    ) throws {
        let hanjiCell = try XCTUnwrap(
            cells.firstIndex { $0.text == hanji }, "the Hanji is a cell of its own", file: file, line: line,
        )
        XCTAssertEqual(cells[hanjiCell + 1].text, romanization, "its romanization right after it", file: file, line: line)
    }

    /// The tone scheme the sessions inside `body` read, put back afterwards.
    private func withToneScheme(_ scheme: ToneInputScheme, _ body: () throws -> Void) rethrows {
        try withSetting(SettingsStore.Keys.toneInputScheme.name, to: scheme.rawValue, body)
    }

    func testTogglingTranslateSwapped_rerendersTheBarInPlace() throws {
        try withRestoredSwapSetting { try togglingTranslateSwappedRerendersTheBarInPlace() }
    }

    private func togglingTranslateSwappedRerendersTheBarInPlace() throws {
        let session = try composedSession()
        _ = try session.controller.handle(TestFixtures.arrowKeyDownEvent(.rightArrow), client: session.client)
        let before = try XCTUnwrap(session.presenter.shownContent).cells
        let keptIndex = session.presenter.selectedIndex
        let swappedBefore = session.controller.settings.storedIsHanjiFirst
        let callsBefore = session.presenter.calls.count

        session.controller.performShortcutAction(.toggleTranslateSwapped)

        XCTAssertEqual(session.controller.settings.storedIsHanjiFirst, !swappedBefore)
        XCTAssertTrue(session.presenter.isShowing, "the bar must stay up across a display-only flip")
        XCTAssertFalse(
            session.presenter.calls.dropFirst(callsBefore)
                .contains {
                    if case .hide = $0 {
                        true
                    } else {
                        false
                    }
                },
            "a swap must not route through dismissal",
        )
        XCTAssertEqual(session.presenter.selectedIndex, keptIndex)
        // Announced over the open list too (USER 2026-10-31).
        XCTAssertEqual(session.flashes.texts.count, 1, "the HUD names what a commit now writes")
        let after = try XCTUnwrap(session.presenter.shownContent).cells
        XCTAssertEqual(after.count, before.count)
        for (befores, afters) in zip(before, after) where befores.annotation != nil {
            XCTAssertEqual(afters.text, befores.annotation, "primary and annotation must flip")
            XCTAssertEqual(afters.annotation, befores.text)
        }
    }

    /// With a composition but no bar on screen, the swap flips the setting and
    /// leaves the presenter alone — no candidate window may appear from a
    /// hotkey; the HUD says what a commit now writes.
    func testTogglingTranslateSwapped_withNoBar_touchesNoPresenterButFlashes() throws {
        try withRestoredSwapSetting {
            let session = try composedSession()
            session.controller.hidePalettes()
            XCTAssertFalse(session.presenter.isShowing)
            let callsBefore = session.presenter.calls.count

            session.controller.performShortcutAction(.toggleTranslateSwapped)

            XCTAssertFalse(session.presenter.isShowing)
            XCTAssertEqual(
                session.presenter.calls.count, callsBefore,
                "a hotkey with no bar on screen must not touch the presenter",
            )
            XCTAssertEqual(session.flashes.texts.count, 1, "with no bar, the HUD says what a commit writes")
        }
    }

    /// The Appearance pane's display-mode row writes `UserDefaults` straight through
    /// `@AppStorage`, so unlike the swap chord no controller code runs the
    /// write — the open bar has to notice on its own. Written to the domain
    /// the way the pane writes it, then awaited: the observation hops to the
    /// main actor before re-reading, so the re-render is one turn away.
    func testChangingTheDisplayMode_refetchesTheOpenBarInPlace() async throws {
        let key = SettingsStore.Keys.candidateDisplayMode.name
        // The mode starts from "never touched" and the swap roman-first — so
        // a Hanji–Romanization Pairing cell's `text` IS the romanization the assertions compare —
        // and both go back to whatever they held: `withSetting` is
        // synchronous, and this case has to await.
        clearSettingRestoredAtTeardown(key)
        setSettingRestoredAtTeardown(SettingsStore.Keys.isHanjiFirst.name, to: false)
        let session = try composedSession()
        let before = try XCTUnwrap(session.presenter.shownContent).cells
        XCTAssertTrue(before.contains { $0.annotation != nil }, "side by side shows both scripts")
        let callsBefore = session.presenter.calls.count

        UserDefaults.standard.set(CandidateDisplayMode.romanOnly.rawValue, forKey: key)
        for _ in 0 ..< 50 where session.presenter.calls.count == callsBefore {
            await Task.yield()
        }

        XCTAssertTrue(session.presenter.isShowing, "the bar must stay up across a display-only change")
        XCTAssertFalse(
            session.presenter.calls.dropFirst(callsBefore)
                .contains {
                    if case .hide = $0 {
                        true
                    } else {
                        false
                    }
                },
            "a display-mode change must not route through dismissal",
        )
        let after = try XCTUnwrap(session.presenter.shownContent).cells
        // Fetched again, not repainted: the engine may have collapsed
        // same-roman rows (§44), so the list can only shrink, and every
        // surviving romanization was already on screen.
        XCTAssertFalse(after.isEmpty)
        XCTAssertLessThanOrEqual(after.count, before.count)
        XCTAssertTrue(
            Set(after.map(\.text)).isSubset(of: Set(before.map(\.text))),
            "romanization-only keeps only romanizations that were already listed",
        )
        XCTAssertEqual(Set(after.map(\.text)).count, after.count, "no two cells read the same")
        XCTAssertTrue(after.allSatisfy { $0.annotation == nil }, "romanization-only cells carry no Hanji")
    }

    /// The ⌃⌘H chord writes the setting under the self-write guard, refetches
    /// the open bar synchronously, and leaves external KVO writes updating it
    /// too. One press, side by side → Hanji with Romanization: every two-script cell
    /// becomes two adjacent one-script cells, the bar stays up.
    func testCycleCandidateDisplayShortcut_refetchesTheOpenBar() async throws {
        let key = SettingsStore.Keys.candidateDisplayMode.name
        // Roman-first like the case above: the leading cell's `text` is the
        // romanization `assertRomanizationFollowsHanji` looks for.
        clearSettingRestoredAtTeardown(key)
        setSettingRestoredAtTeardown(SettingsStore.Keys.isHanjiFirst.name, to: false)
        let session = try composedSession()
        let before = try XCTUnwrap(session.presenter.shownContent).cells
        XCTAssertTrue(before.contains { $0.annotation != nil }, "side by side shows both scripts")
        let callsBefore = session.presenter.calls.count

        session.controller.performShortcutAction(.cycleCandidateDisplayMode)
        for _ in 0 ..< 50 where session.presenter.calls.count == callsBefore {
            await Task.yield()
        }

        XCTAssertEqual(session.controller.settings.candidateDisplayMode, .combined)
        XCTAssertTrue(session.presenter.isShowing, "the bar must stay up across a display-mode change")
        XCTAssertFalse(
            session.presenter.calls.dropFirst(callsBefore)
                .contains {
                    if case .hide = $0 {
                        true
                    } else {
                        false
                    }
                },
            "a display-mode change must not route through dismissal",
        )
        let after = try XCTUnwrap(session.presenter.shownContent).cells
        XCTAssertFalse(after.isEmpty)
        XCTAssertTrue(after.allSatisfy { $0.annotation == nil }, "合用 cells carry one script each")
        let leading = try XCTUnwrap(before.firstTwoScriptCell)
        try assertRomanizationFollowsHanji(in: after, hanji: XCTUnwrap(leading.annotation), romanization: leading.text)
    }

    /// The bar must repaint BEFORE the mode flash fires — not on a later KVO
    /// turn — and the suppressed KVO task must not refetch a second time.
    func testCycleCandidateDisplayShortcut_repaintsBeforeFlashing_withNoDuplicateRefetch() async throws {
        let key = SettingsStore.Keys.candidateDisplayMode.name
        clearSettingRestoredAtTeardown(key)
        let session = try composedSession()
        defer { session.controller.deactivateServer(session.client) }
        var shownDuringFlash: CandidateWindowContent?
        session.controller.modeFlashOverride = { [flashes = session.flashes, presenter = session.presenter] text in
            flashes.texts.append(text)
            shownDuringFlash = presenter.shownContent
        }
        let callsBefore = session.presenter.calls.count

        session.controller.performShortcutAction(.cycleCandidateDisplayMode)

        let duringFlash = try XCTUnwrap(shownDuringFlash)
        XCTAssertTrue(
            duringFlash.cells.allSatisfy { $0.annotation == nil },
            "bar must already be repainted to .combined when the flash fires",
        )
        let callsRightAfter = session.presenter.calls.dropFirst(callsBefore)
        XCTAssertEqual(callsRightAfter.count, 1)

        for _ in 0 ..< 20 {
            await Task.yield()
        }
        XCTAssertEqual(
            session.presenter.calls.dropFirst(callsBefore).count,
            1,
            "self-triggered KVO must not trigger a second refetch",
        )
    }

    /// A mode switch suppresses its own async KVO `dismissPalettes()`, so a
    /// keystroke typed right after switching brings up a bar that stays up.
    func testSwitchingRomanization_thenTypingImmediately_keepsTheNewBarOnScreen() async throws {
        clearSettingRestoredAtTeardown(SettingsStore.Keys.inputMode.name)
        let session = try composedSession()
        defer { session.controller.deactivateServer(session.client) }
        XCTAssertTrue(session.presenter.isShowing)

        session.controller.performShortcutAction(.toggleRomanization)
        XCTAssertFalse(session.presenter.isShowing)
        XCTAssertEqual(session.controller.settings.inputMode, .poj)

        session.client.caretRects[0] = Self.caretRectAtEndOfComposition
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: session.client)
        XCTAssertTrue(session.presenter.isShowing)

        for _ in 0 ..< 20 {
            await Task.yield()
        }

        XCTAssertTrue(
            session.presenter.isShowing,
            "delayed KVO from switchInputMode must not tear down a bar opened after the switch",
        )
    }

    /// External `inputMode` writes (General pane / `defaults write`) still
    /// dismiss an open candidate bar through KVO.
    func testExternalInputModeWrite_dismissesTheOpenBar() async throws {
        clearSettingRestoredAtTeardown(SettingsStore.Keys.inputMode.name)
        let session = try composedSession()
        defer { session.controller.deactivateServer(session.client) }
        XCTAssertTrue(session.presenter.isShowing)

        UserDefaults.standard.set(InputMode.poj.rawValue, forKey: SettingsStore.Keys.inputMode.name)
        for _ in 0 ..< 50 where session.presenter.isShowing {
            await Task.yield()
        }

        XCTAssertFalse(session.presenter.isShowing)
    }

    func testHidePalettes_returnsTheCandidateKeysToTheHost() throws {
        let session = try composedSession()

        session.controller.hidePalettes()
        let handled = try session.controller.handle(TestFixtures.arrowKeyDownEvent(.rightArrow), client: session.client)

        XCTAssertFalse(
            handled,
            "with no bar on screen the arrows are the host's again — navigating an invisible list "
                + "would take a key away for nothing",
        )
    }

    // MARK: - Candidate window off (S33)

    /// With the window off nothing is ever shown, and Return writes the
    /// romanization as typed — `tai5` → `tâi` — without the paragraph break
    /// the host would get from a Return that fell through.
    func testWindowOff_neverShowsTheBar_andReturnWritesTheTypedText() throws {
        try withCandidateWindow(false) {
            let session = try makeSession()
            for character in ["t", "a", "i", "5"] {
                _ = try session.controller.handle(
                    TestFixtures.keyDownEvent(characters: character), client: session.client,
                )
            }
            XCTAssertFalse(session.presenter.isShowing)
            XCTAssertFalse(
                session.presenter.calls.contains {
                    if case .show = $0 {
                        true
                    } else {
                        false
                    }
                },
                "no window is ever put up with the setting off — got \(session.presenter.calls)",
            )
            XCTAssertEqual(session.client.writes.last, .setMarkedText("tâi", selectionLocation: 3))

            let handled = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r"), client: session.client,
            )

            XCTAssertTrue(handled, "Return is consumed — the host must not also get a newline")
            XCTAssertEqual(session.client.insertedTexts, ["tâi"])
        }
    }

    /// Space is the other candidate key: with no window it too writes what
    /// was typed rather than the document's space.
    func testWindowOff_spaceWritesTheTypedText() throws {
        try withCandidateWindow(false) {
            let session = try makeSession()
            for character in ["t", "a", "i", "5"] {
                _ = try session.controller.handle(
                    TestFixtures.keyDownEvent(characters: character), client: session.client,
                )
            }

            let handled = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: " "), client: session.client,
            )

            XCTAssertTrue(handled)
            XCTAssertEqual(session.client.insertedTexts, ["tâi"])
        }
    }

    /// Flipping the setting off while a bar is up takes the bar down at once
    /// — through the observation armed at activation, not the next key —
    /// and leaves the composition where it was: the next character still
    /// extends it, with no window coming back.
    func testTurningTheWindowOff_midComposition_hidesTheBarAndKeepsTheMarkedText() async throws {
        clearSettingRestoredAtTeardown(SettingsStore.Keys.isCandidateWindowEnabled.name)
        let session = try composedSession()
        XCTAssertTrue(session.presenter.isShowing)
        let callsBefore = session.presenter.calls.count

        UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isCandidateWindowEnabled.name)
        for _ in 0 ..< 50 where session.presenter.calls.count == callsBefore {
            await Task.yield()
        }

        XCTAssertFalse(session.presenter.isShowing, "the setting went off, so the bar goes down")
        XCTAssertTrue(session.client.insertedTexts.isEmpty, "only the presentation changed — nothing was committed")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: session.client)
        XCTAssertEqual(session.client.writes.last, .setMarkedText("taigia", selectionLocation: 6))
        XCTAssertFalse(session.presenter.isShowing, "a keystroke after the flip fetches nothing")
    }

    /// The setting can go off between two keys faster than its observer
    /// runs. The next key must not be read against the bar that is still up:
    /// Return then commits the typed text rather than picking a candidate.
    func testReturnRightAfterTheWindowGoesOff_commitsTheTypedText_notACandidate() throws {
        clearSettingRestoredAtTeardown(SettingsStore.Keys.isCandidateWindowEnabled.name)
        let session = try composedSession()
        XCTAssertTrue(session.presenter.isShowing)

        UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isCandidateWindowEnabled.name)
        // No yield: the observer has not run yet.
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)

        XCTAssertFalse(session.presenter.isShowing)
        XCTAssertEqual(session.client.insertedTexts, ["taigi"], "the typed text, not the highlighted candidate")
    }

    /// The way back: flipping the setting on mid-composition takes effect on
    /// the next keystroke, which fetches anyway — the controller does not ask
    /// the client for its caret outside a key event.
    func testTurningTheWindowOn_midComposition_fetchesOnTheNextKey() throws {
        clearSettingRestoredAtTeardown(SettingsStore.Keys.isCandidateWindowEnabled.name)
        UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isCandidateWindowEnabled.name)
        let session = try composedSession()
        XCTAssertFalse(session.presenter.isShowing)

        UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isCandidateWindowEnabled.name)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: session.client)

        XCTAssertTrue(session.presenter.isShowing, "the setting went on, so the next key brings the bar up")
        XCTAssertFalse(try XCTUnwrap(session.presenter.shownContent).cells.isEmpty)
        XCTAssertTrue(session.client.insertedTexts.isEmpty)
    }

    /// Runs `body` with the Show Candidate Window setting on or off, in the `.standard`
    /// domain the controller reads, and puts it back after.
    private func withCandidateWindow(_ isEnabled: Bool, _ body: () throws -> Void) rethrows {
        try withSetting(SettingsStore.Keys.isCandidateWindowEnabled.name, to: isEnabled, body)
    }

    // MARK: - Fixtures

    /// `taigi`, the composition every case here types: it segments into two
    /// syllables, so the dictionary offers both whole-buffer and shorter
    /// candidates.
    private static let composition = "taigi"

    /// The index of the last character of `taigi`'s marked region, which is where
    /// the caret is and therefore the first index the anchor walk asks about.
    private static let caretIndex = composition.utf16.count - 1

    private static let caretRectAtEndOfComposition = CGRect(x: 120, y: 400, width: 1, height: 18)

    /// What the HUD was asked to say, recorded rather than shown.
    private final class FlashLog {
        var texts: [String] = []
    }

    private struct Session: CandidateBarSession {
        let controller: TaigiInputController
        let client: RecordingTextInputClient
        let presenter: RecordingCandidatePresenter
        let flashes = FlashLog()

        @MainActor
        func press(_ key: NavigationKey) {
            guard let event = try? TestFixtures.arrowKeyDownEvent(key) else { return XCTFail("could not build \(key)") }
            _ = controller.handle(event, client: client)
        }
    }

    /// An activated session that has typed nothing yet.
    private func makeSession(
        presenter: RecordingCandidatePresenter = RecordingCandidatePresenter(),
        caretRects: [Int: CGRect]? = nil,
    ) throws -> Session {
        let client = RecordingTextInputClient()
        client.caretRects = caretRects ?? [Self.caretIndex: Self.caretRectAtEndOfComposition]
        let controller = try TestFixtures.makeInputController()
        controller.candidatePresenter = presenter
        controller.activateServer(client)
        let session = Session(controller: controller, client: client, presenter: presenter)
        controller.modeFlashOverride = { [flashes = session.flashes] text in flashes.texts.append(text) }
        return session
    }

    /// An activated session that has typed `taigi`, so a bar is up.
    /// A session under `scheme`, which stays in force for the whole case —
    /// every keystroke re-reads it — and is put back at teardown.
    private func composedSession(under scheme: ToneInputScheme) throws -> Session {
        let key = SettingsStore.Keys.toneInputScheme.name
        clearSettingRestoredAtTeardown(key)
        UserDefaults.standard.set(scheme.rawValue, forKey: key)
        return try composedSession()
    }

    private func composedSession(
        presenter: RecordingCandidatePresenter = RecordingCandidatePresenter(),
        caretRects: [Int: CGRect]? = nil,
    ) throws -> Session {
        let session = try makeSession(presenter: presenter, caretRects: caretRects)
        for character in Self.composition.map(String.init) {
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: character),
                client: session.client,
            )
        }
        return session
    }
}
