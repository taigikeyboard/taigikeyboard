// Auto-space end to end: commits earn a trailing space, attaching punctuation
// swaps with it, and every unverifiable client degrades to pass-through.

import InputMethodKit
@testable import TaigiInputMethodCore
import XCTest

/// Drives the real controller and engine with auto-space turned ON — the
/// feature ships OFF, so every session here opts in explicitly. The sibling
/// controller suites leave it off, so this one owns the feature's whole
/// observable surface.
///
/// Every case also starts roman-first — the direction that earns the space —
/// though the shipped default is hanji-first (2026-09-18) — written to
/// `.standard`, the one domain the controller and the core back end's
/// snapshots all read here. The Hanji-first cases opt in on top, as they always did.
@MainActor
final class AutoSpaceControllerTests: XCTestCase {
    override func setUp() {
        super.setUp()
        restoreStandardSettingsAtTeardown()
        InstalledLexicon.installOnce()
        UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isHanjiFirst.name)
        // The literal-commit cases need the §34 literal at cell 0; Show Typed
        // Text First ships OFF since 2026-10-02, so it is pinned ON here.
        UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isLiteralRomanCandidateEnabled.name)
        // The alternate-commit cases drive Output the Other Script with
        // Space, its shipped key until 2026-10-15 — recorded here so they
        // keep pinning that action.
        UserDefaults.standard.set("|0020", forKey: "composingShortcut.commitAlternateScript")
    }

    // MARK: - Trailing space after a commit

    func testCommittingACandidate_appendsTheTrailingSpace() throws {
        let session = try composedSession()
        try session.walkToFirstTwoScriptCell()

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)

        XCTAssertEqual(session.client.insertedTexts.count, 2, "one commit, one auto space")
        XCTAssertEqual(session.client.insertedTexts.last, " ")
    }

    /// The core back end asks the swap's client check before it knows what a
    /// key will do, and only for an idle session — sound because every arm
    /// follows a commit that ended the composition: once armed there is no
    /// list, and the next letter starts a composition of its own rather than
    /// extending one.
    func testAnArmedSpace_followsACommitThatLeftNothingComposing() throws {
        let session = try composedSession()
        try session.walkToFirstTwoScriptCell()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        XCTAssertEqual(session.client.insertedTexts.last, " ", "the space is armed")
        XCTAssertFalse(session.presenter.isShowing)

        session.client.clearWrites()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: session.client)

        XCTAssertEqual(session.client.writes, [.setMarkedText("t", selectionLocation: 1)])
    }

    /// A client callback that takes the focus away mid-replay (roadmap D3,
    /// stale replies): the rest of the reply — the auto space here — belonged
    /// to a tenure that is over, even when the same session came straight
    /// back, or to a session another controller now drives. Both back ends,
    /// since the replay is the controller's.
    func testAFocusChangeDuringTheReplay_dropsTheRestOfTheReply() throws {
        var arriving: Session?
        defer {
            if let arriving {
                arriving.controller.deactivateServer(arriving.client)
            }
        }
        let interruptions: [(String, (TaigiInputController, RecordingTextInputClient) -> Void)] = [
            ("deactivated", { controller, client in controller.deactivateServer(client) }),
            ("deactivated and back", { controller, client in
                controller.deactivateServer(client)
                controller.activateServer(client)
            }),
            ("taken over", { _, _ in
                arriving = try? self.makeSession()
                if let arriving {
                    _ = try? arriving.controller.handle(
                        TestFixtures.keyDownEvent(characters: "a", modifiers: .command), client: arriving.client,
                    )
                }
            }),
        ]
        for (name, interrupt) in interruptions {
            let session = try composedSession()
            try session.walkToFirstTwoScriptCell()
            var hasInterrupted = false
            session.client.afterInsertText = { [controller = session.controller, client = session.client] _ in
                guard !hasInterrupted else { return }
                hasInterrupted = true
                interrupt(controller, client)
            }
            defer { session.client.afterInsertText = nil }

            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)

            XCTAssertTrue(hasInterrupted, name)
            XCTAssertEqual(session.client.insertedTexts.count, 1, "\(name): the commit landed; its auto space did not")
        }
    }

    func testALiteralCommitEndingInAHyphen_earnsNoSpace() throws {
        // trace: "tai-" is a syllable the user is about to continue; the
        // literal-commit chord (⇧Return) writes it verbatim.
        let session = try makeSession()
        for character in "tai-".map(String.init) {
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: character), client: session.client,
            )
        }

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client,
        )

        XCTAssertEqual(session.client.insertedTexts, ["tai-"])
    }

    func testSwappedMode_disablesTheSpace() throws {
        try withHanjiFirst(true) {
            let session = try composedSession()
            try session.walkToFirstTwoScriptCell()

            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)

            XCTAssertEqual(session.client.insertedTexts.count, 1, "swapped 漢字 mode commits without a space")
            XCTAssertNotEqual(session.client.insertedTexts.last, " ")
        }
    }

    /// Return on a fresh bar commits the §34 one-script literal, which is a
    /// romanization under EVERY mode — there is no Hanji on that candidate to
    /// lead with. So it is spaced in Hanji-first too: the gate follows the
    /// document, not the mode (the direction the old mode proxy refused).
    func testReturnOnTheLiteral_isSpacedUnderEveryMode() throws {
        for swapped in [false, true] {
            try withHanjiFirst(swapped) {
                let session = try composedSession()

                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)

                XCTAssertEqual(
                    session.client.insertedTexts, [Self.composition, " "],
                    "swapped=\(swapped)",
                )
            }
        }
    }

    func testTheToggleOff_disablesTheSpace() throws {
        let session = try composedSession(configure: { $0.isAutoSpaceEnabled = false })
        try session.walkToFirstTwoScriptCell()

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)

        XCTAssertEqual(session.client.insertedTexts.count, 1)
        XCTAssertNotEqual(session.client.insertedTexts.last, " ")
    }

    // MARK: - Punctuation mid-composition (one mutation)

    func testAttachingPunctuationMidComposition_landsBeforeTheSpace_inOneMutation() throws {
        let session = try composedSession()

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "?"), client: session.client)

        XCTAssertEqual(session.client.insertedTexts.count, 1, "commit and punctuation are one mutation")
        XCTAssertTrue(
            try XCTUnwrap(session.client.insertedTexts.last).hasSuffix("? "),
            "got \(session.client.insertedTexts)",
        )
    }

    func testAnOpeningBracketMidComposition_keepsTheLeadingSpace() throws {
        let session = try composedSession()

        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "("), client: session.client)

        XCTAssertEqual(session.client.insertedTexts.count, 1)
        XCTAssertTrue(
            try XCTUnwrap(session.client.insertedTexts.last).hasSuffix(" ("),
            "got \(session.client.insertedTexts)",
        )
    }

    // MARK: - The smart-punctuation swap

    func testAttachingPunctuationAfterTheAutoSpace_swapsWithIt() throws {
        let session = try swappableCommittedSession()
        let documentBefore = try XCTUnwrap(session.client.documentTextForReads)

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertTrue(handled, "the swap consumes the key")
        XCTAssertEqual(session.client.insertedTexts.last, "? ")
        XCTAssertEqual(
            session.client.insertReplacementRanges.last,
            NSRange(location: (documentBefore as NSString).length - 1, length: 1),
            "the rewrite must replace exactly the auto space",
        )
        XCTAssertEqual(
            session.client.documentTextForReads,
            documentBefore.dropLast() + "? ",
            "the space moves to AFTER the punctuation",
        )
    }

    func testConsecutiveAttachingPunctuation_keepsSwapping() throws {
        // The simulated document and caret follow each rewrite, so the second
        // swap is verified against the state the first one produced — a `?!`
        // chain re-arms on the NEW caret each time.
        let session = try swappableCommittedSession()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "?"), client: session.client)

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "!"), client: session.client,
        )

        XCTAssertTrue(handled, "`?!` chains re-arm on each successful swap")
        XCTAssertEqual(session.client.insertedTexts.last, "! ")
        XCTAssertTrue(
            try XCTUnwrap(session.client.documentTextForReads).hasSuffix("?! "),
            "got \(session.client.documentTextForReads ?? "nil")",
        )
    }

    func testAClientThatCannotAnswerItsSelection_neverArms() throws {
        // The default recording client answers NSNotFound — the state of a
        // host without TSMDocumentAccess.
        let session = try composedSession()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertFalse(handled, "no verified space to swap with — the host gets the key")
        XCTAssertTrue(session.client.writes.isEmpty, "degrading must not touch the document")
    }

    /// Chromium hosts answer `selectedRange()` right after a write with the
    /// caret from before it; the arm is computed from where the writes began,
    /// so the swap still finds its space once the renderer has caught up.
    func testAClientWhoseSelectionLagsItsWrites_stillSwaps() throws {
        let session = try makeSession()
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        session.client.selectionLagsWrites = true
        for character in Self.composition.map(String.init) {
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: character), client: session.client)
            session.client.settleSelection()
        }
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        session.client.settleSelection()
        let documentBefore = try XCTUnwrap(session.client.documentTextForReads)
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertTrue(handled)
        XCTAssertEqual(session.client.documentTextForReads, documentBefore.dropLast() + "? ")
    }

    func testAMovedCaret_declinesTheSwap() throws {
        let session = try swappableCommittedSession()
        session.client.selectedRangeToReturn = NSRange(
            location: session.client.selectedRangeToReturn.location + 3, length: 0,
        )

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertFalse(handled, "the caret is no longer where the space was measured")
        XCTAssertTrue(session.client.writes.isEmpty)
    }

    func testACharacterThatIsNotOurSpace_declinesTheSwap() throws {
        let session = try swappableCommittedSession()
        // Same caret, but the character in front of it is no longer a space —
        // the state a mouse edit this keydown-only controller never saw leaves.
        session.client.documentTextForReads = String(
            repeating: "x", count: session.client.selectedRangeToReturn.location,
        )

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertFalse(handled, "replacing anything but the verified space corrupts the document")
        XCTAssertTrue(session.client.writes.isEmpty)
    }

    func testTheToggleFlippedOffAfterTheCommit_declinesTheSwap() throws {
        let session = try swappableCommittedSession()
        session.store.isAutoSpaceEnabled = false

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertFalse(handled)
        XCTAssertTrue(session.client.writes.isEmpty)
    }

    /// `INVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS`: with Annotate in Brackets on,
    /// a candidate commit is spaced and its space swaps with Auto-Space off.
    func testBracketsWithAutoSpaceOff_spaceACandidateCommitAndKeepTheSwap() throws {
        UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isOutputBothScripts.name)
        let session = try composedSession { $0.isAutoSpaceEnabled = false }
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        try session.walkToFirstTwoScriptCell()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        XCTAssertEqual(session.client.insertedTexts.count, 2, "one commit, one space")
        XCTAssertTrue(session.client.insertedTexts.first?.hasSuffix(")") == true, "the commit is bracketed")
        XCTAssertEqual(session.client.insertedTexts.last, " ", "the bracket unit is spaced")
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertTrue(handled, "the swap consumes the key")
        XCTAssertEqual(session.client.insertedTexts.last, "? ")
    }

    func testAnInterveningKey_disarmsTheSwap() throws {
        let session = try swappableCommittedSession()
        // A letter starts a new composition — the caret has moved on.
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "t"), client: session.client)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\u{1B}"), client: session.client)
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertFalse(handled, "the arm is one key event wide")
        XCTAssertTrue(session.client.writes.isEmpty)
    }

    // MARK: - Idle Space swallow

    // INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
    func testFirstIdleSpaceAfterAutoSpace_isSwallowed_andSecondPassesThrough() throws {
        let session = try swappableCommittedSession()
        let documentBefore = try XCTUnwrap(session.client.documentTextForReads)
        XCTAssertTrue(documentBefore.hasSuffix(" "))

        let firstHandled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        )

        XCTAssertTrue(firstHandled, "first idle Space after auto-space is swallowed")
        XCTAssertTrue(session.client.writes.isEmpty)
        XCTAssertEqual(session.client.documentTextForReads, documentBefore)

        let secondHandled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        )

        XCTAssertFalse(secondHandled, "second idle Space passes through to insert a literal space")
        XCTAssertTrue(session.client.writes.isEmpty)
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
    func testIdleSpaceAfterSwallowedSpace_disarmsPunctuationSwap() throws {
        let session = try swappableCommittedSession()

        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        ))

        let punctHandled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertFalse(punctHandled, "swallowed Space consumes the arm")
        XCTAssertTrue(session.client.writes.isEmpty)
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
    func testIdleSpaceAfterPunctuationSwap_isSwallowed() throws {
        let session = try swappableCommittedSession()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "?"), client: session.client)
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        )

        XCTAssertTrue(handled, "punctuation swap re-arms auto-space so the next idle Space is swallowed")
        XCTAssertTrue(session.client.writes.isEmpty)
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
    func testIdleSpaceWithMovedCaretNonSpaceToggleOffOrShift_passesThrough() throws {
        // Moved caret
        let moved = try swappableCommittedSession()
        moved.client.selectedRangeToReturn = NSRange(
            location: moved.client.selectedRangeToReturn.location + 2, length: 0,
        )
        XCTAssertFalse(try moved.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: moved.client,
        ))
        XCTAssertTrue(moved.client.writes.isEmpty)

        // Character before caret is not a space
        let nonSpace = try swappableCommittedSession()
        nonSpace.client.documentTextForReads = String(
            repeating: "x", count: nonSpace.client.selectedRangeToReturn.location,
        )
        XCTAssertFalse(try nonSpace.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: nonSpace.client,
        ))
        XCTAssertTrue(nonSpace.client.writes.isEmpty)

        // Toggle flipped off after commit
        let toggleOff = try swappableCommittedSession()
        toggleOff.store.isAutoSpaceEnabled = false
        XCTAssertFalse(try toggleOff.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: toggleOff.client,
        ))
        XCTAssertTrue(toggleOff.client.writes.isEmpty)

        // Shift+Space is not bare Space
        let shifted = try swappableCommittedSession()
        XCTAssertFalse(try shifted.controller.handle(
            TestFixtures.keyDownEvent(characters: " ", modifiers: .shift), client: shifted.client,
        ))
        XCTAssertTrue(shifted.client.writes.isEmpty)
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
    func testIdleSpaceAfterBracketCandidateCommit_withAutoSpaceOff_isSwallowed() throws {
        UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isOutputBothScripts.name)
        let session = try composedSession { $0.isAutoSpaceEnabled = false }
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        try session.walkToFirstTwoScriptCell()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        session.client.clearWrites()

        XCTAssertTrue(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        ))
        XCTAssertTrue(session.client.writes.isEmpty)

        XCTAssertFalse(try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        ))
        XCTAssertTrue(session.client.writes.isEmpty)
    }

    // MARK: - Lifecycle and pass-through commits never append

    func testAClickOutsideTheComposition_commitsWithoutTheSpace() throws {
        let session = try composedSession()

        // IMK's click-outside entry point (`commitComposition(_:)`).
        session.controller.commitComposition(session.client)

        XCTAssertEqual(session.client.insertedTexts.count, 1, "the composition alone reaches the document")
        XCTAssertNotEqual(session.client.insertedTexts.last, " ")
    }

    func testAHostShortcutMidComposition_commitsWithoutTheSpace() throws {
        let session = try composedSession()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "s", modifiers: .command), client: session.client,
        )

        XCTAssertFalse(handled, "⌘S stays the host's")
        XCTAssertEqual(session.client.insertedTexts.count, 1, "commitThenPassThrough must not append")
        XCTAssertNotEqual(session.client.insertedTexts.last, " ")
    }

    // MARK: - The Hanji/romanization key

    /// Auto-space follows the DOCUMENT, not the output mode: spacing is a
    /// property of romanization (`guá beh khì` needs the gaps, 我欲去 does
    /// not), and the Hanji/romanization key is the one commit whose script disagrees with the
    /// mode. So Hanji mode writing a romanization is spaced — the direction the
    /// old mode-read would have refused (USER 2026-08-25).
    func testAlternateCommitOfARomanization_earnsItsSpace() throws {
        try withHanjiFirst(true) {
            let session = try composedSession { $0.isAutoSpaceEnabled = true }
            let cell = try session.walkToFirstTwoScriptCell()
            session.client.clearWrites()

            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: " "), client: session.client,
            )

            XCTAssertEqual(session.client.insertedTexts, [cell.annotation, " "], "the romanization, spaced")
        }
    }

    /// And the other direction takes none: a hanji written while the settings
    /// lead with romanization is still a hanji, whatever the mode says.
    func testAlternateCommitOfAHanji_takesNoSpace() throws {
        let session = try composedSession {
            $0.isAutoSpaceEnabled = true
            $0.storedIsHanjiFirst = false
        }
        let cell = try session.walkToFirstTwoScriptCell()
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        )

        XCTAssertEqual(session.client.insertedTexts, [cell.annotation], "the hanji, unspaced")
    }

    /// The toggle still outranks everything: OFF means no space from the Hanji/romanization
    /// key either, in the direction that would otherwise earn one.
    func testAlternateCommit_withTheToggleOff_takesNoSpace() throws {
        let session = try composedSession {
            $0.isAutoSpaceEnabled = false
            $0.storedIsHanjiFirst = true
        }
        let cell = try session.walkToFirstTwoScriptCell()
        session.client.clearWrites()

        _ = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: " "), client: session.client,
        )

        XCTAssertEqual(session.client.insertedTexts, [cell.annotation], "the romanization, unspaced")
    }

    /// The punctuation swap has to follow it. The space the Hanji/romanization key wrote is
    /// this controller's, so `?` must swap with it (`我ê？`) — re-reading the
    /// gate under the OUTPUT MODE instead would refuse, because Hanji mode says
    /// no commit earns a space, and the one that just did would be denied its
    /// own. What the armed script is stored for. The mark is Hanji mode's
    /// full width — punctuation follows the output, not the word before it —
    /// so it takes the space's place and leaves none.
    func testTheSwapFollowsASpaceTheAlternateCommitWrote() throws {
        try withHanjiFirst(true) {
            let session = try composedSession { $0.isAutoSpaceEnabled = true }
            session.client.documentTextForReads = ""
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            try session.walkToFirstTwoScriptCell()
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: " "), client: session.client,
            )
            session.client.clearWrites()

            let handled = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "?"), client: session.client,
            )

            XCTAssertTrue(handled)
            XCTAssertEqual(session.client.insertedTexts, ["？"])
        }
    }

    func testACommaAfterASpaceCommit_swapsWithTheAutoSpace() throws {
        try withHanjiFirst(true) {
            let session = try composedSession { $0.isAutoSpaceEnabled = true }
            session.client.documentTextForReads = ""
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            try session.walkToFirstTwoScriptCell()
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: " "), client: session.client,
            )
            session.client.clearWrites()

            let handled = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: ","), client: session.client,
            )

            XCTAssertTrue(handled)
            XCTAssertEqual(session.client.insertedTexts, ["，"])
        }
    }

    func testACommaAfterASpaceCommit_romanFirst_swapsWithTheAutoSpace() throws {
        let session = try composedSession()
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: ","), client: session.client,
        )

        XCTAssertTrue(handled)
        XCTAssertEqual(session.client.insertedTexts.last, ", ")
    }

    /// A mode change does NOT invalidate an armed space, deliberately: what
    /// the previous commit put in front of the caret is a fact, and a
    /// romanization does not become Hanji because the user switched displays
    /// afterwards. Only Auto-Space itself is re-read live
    /// (`testTheToggleFlippedOffAfterTheCommit_declinesTheSwap`).
    func testTheSwapSurvivesAModeFlipUnderAnAlternateArmedSpace() throws {
        let session = try withHanjiFirstSession()
        session.store.storedIsHanjiFirst = false

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: "?"), client: session.client,
        )

        XCTAssertTrue(handled, "the space this controller wrote is still ours to swap")
        XCTAssertEqual(session.client.insertedTexts, ["? "])
    }

    // MARK: - Hanji with Romanization: the gate follows the cell's script

    /// Under Hanji with Romanization a candidate is a Hanji cell and a romanization cell, and the
    /// script a commit resolves to is the CELL's, flipped for Space — the one
    /// value the commit and this gate both read. Space on the Hanji cell
    /// writes the romanization, which is spaced.
    func testCombined_SpaceOnTheHanjiCell_writesTheRomanizationAndEarnsItsSpace() throws {
        try withDisplayMode(.combined) {
            let session = try composedSession {
                $0.isAutoSpaceEnabled = true
                $0.candidateDisplayMode = .combined
            }
            let cells = try XCTUnwrap(session.presenter.shownContent).cells
            // §34's literal leads; the Hanji cell is one along, its
            // romanization right after (S27).
            try session.walk(cells: 1)
            session.client.clearWrites()

            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: " "), client: session.client,
            )

            XCTAssertEqual(session.client.insertedTexts, [cells[2].text, " "])
        }
    }

    /// And Space on the romanization cell comes back round to the Hanji, which
    /// takes no space — the flip is relative to the cell, not to the mode.
    func testCombined_SpaceOnTheRomanizationCell_writesTheHanjiAndTakesNoSpace() throws {
        try withDisplayMode(.combined) {
            let session = try composedSession {
                $0.isAutoSpaceEnabled = true
                $0.candidateDisplayMode = .combined
            }
            let cells = try XCTUnwrap(session.presenter.shownContent).cells
            // Past §34's literal and the Hanji cell: onto the romanization cell.
            try session.walk(cells: 2)
            session.client.clearWrites()

            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: " "), client: session.client,
            )

            XCTAssertEqual(session.client.insertedTexts, [cells[1].text])
        }
    }

    /// Return on the romanization cell is a romanization commit too, whatever
    /// the mode leads with: the space follows the document.
    func testCombined_ReturnOnTheRomanizationCell_earnsItsSpace() throws {
        try withDisplayMode(.combined) {
            let session = try composedSession {
                $0.isAutoSpaceEnabled = true
                $0.candidateDisplayMode = .combined
            }
            let cells = try XCTUnwrap(session.presenter.shownContent).cells
            try session.walk(cells: 2)
            session.client.clearWrites()

            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r"), client: session.client,
            )

            XCTAssertEqual(session.client.insertedTexts, [cells[2].text, " "])
        }
    }

    /// Hanji with Romanization forces the swap on, so the mode proxy called every `.primary`
    /// cell a hanji commit — including §34's literal, which has no hanji to
    /// commit. Both romanization cells of one list must agree: the literal at
    /// slot 0 and the dictionary candidate's own romanization cell write the
    /// same kind of string, so both earn the space.
    func testCombined_ReturnOnTheLiteral_earnsItsSpace() throws {
        try withDisplayMode(.combined) {
            let session = try composedSession {
                $0.isAutoSpaceEnabled = true
                $0.candidateDisplayMode = .combined
            }

            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r"), client: session.client,
            )

            XCTAssertEqual(session.client.insertedTexts, [Self.composition, " "])
        }
    }

    // MARK: - Leading-hyphen preceding auto-space swallow

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    func testLeadingHyphenCommits_swallowPrecedingAutoSpaceAcrossPathsAndPreserveTrailingSpace() throws {
        // 1. `tsia̍h ` + `--ah` (candidate pick) → `"tsia̍h--ah "` and follow-up `.` swaps!
        do {
            let session = try leadingHyphenSession(firstWord: "tsiah8")
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h ")
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            try session.walk(to: "--ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah ")

            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "."), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah. ")
        }

        // 2. `hó ` + `-siann` (candidate pick) → `"hó-siann "` (under Auto-Space on)
        do {
            let session = try leadingHyphenSession(firstWord: "ho2")
            XCTAssertEqual(session.client.documentTextForReads, "hó ")
            for ch in "-siann".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó-siann ")
        }

        // 3. `hó ` + `--ah` + `.` (mid-composition punctuation) → `"hó--ah. "` and chains.
        do {
            let session = try leadingHyphenSession(firstWord: "ho2")
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "."), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó--ah. ")
        }

        // 4. Hanji `--轉-去` under Hanji-first + khinsiann-in-Hanji swallows preceding space.
        do {
            UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isKautianEnabled.name)
            UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isKhinsiannInHanjiEnabled.name)
            let session = try leadingHyphenSession(firstWord: "tsiah8")
            session.store.storedIsHanjiFirst = true
            defer { UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isHanjiFirst.name) }
            try session.type("--tngkhi")
            try session.walk(to: "--轉-去")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--轉-去")
        }

        // 5. Untyped leading hyphens: `ah` picking `--ah` and `tngkhi` picking `--tńg-去` swallow too.
        do {
            let session = try leadingHyphenSession(firstWord: "tsiah8")
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h ")
            try session.type("ah")
            try session.walk(to: "--ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah ")

            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "."), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah. ")
        }
        do {
            UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isKautianEnabled.name)
            UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isKhinsiannInHanjiEnabled.name)
            let session = try leadingHyphenSession(firstWord: "tsiah8")
            session.store.storedIsHanjiFirst = true
            try session.type("tngkhi")
            try session.walk(to: "--tńg-去")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--tńg-去")
        }
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    func testLeadingHyphenStandaloneAndPartialNail_swallowAtFinalizeWithoutTrailingSpaceOnHyphen() throws {
        // Standalone `-` via Enter and `--` via Space.
        do {
            let session = try leadingHyphenSession(firstWord: "ho2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "-"), client: session.client)
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó-")
            // Trailing space was not earned, so `.` does not swap.
            XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: "."), client: session.client))
        }
        do {
            let session = try leadingHyphenSession(firstWord: "ho2")
            try session.type("--")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó-- ")
        }

        // Partial nail (`--tngkhi` → pick `--tńg`, then `khì`) swallows ONCE at finalize.
        do {
            let session = try leadingHyphenSession(firstWord: "tsiah8")
            try session.type("--tngkhi")
            session.client.clearWrites()
            try session.walk(to: "--tńg")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertTrue(session.controller.backend.isComposing(session.controller.sessionToken))
            XCTAssertTrue(session.client.insertedTexts.isEmpty, "nail must keep composing without committing or swallowing")
            try session.walk(to: "khì")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--tńg-khì ")
        }
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    func testLeadingHyphenCancelBackspaceAndDeletingHyphen_preservePrecedingSpace() throws {
        // Cancel (`Esc`) leaves preceding space intact and disarms.
        do {
            let session = try leadingHyphenSession(firstWord: "ho2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "-"), client: session.client)
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\u{1B}"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó ")
            XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: "."), client: session.client))
        }

        // Backspacing out to empty preserves space and disarms.
        do {
            let session = try leadingHyphenSession(firstWord: "ho2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "-"), client: session.client)
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\u{7F}"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó ")
            XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: "."), client: session.client))
        }

        // Deleting leading `-` inside buffer (`-tai` → `tai`) keeps preceding space.
        do {
            let session = try leadingHyphenSession(firstWord: "ho2")
            for ch in "-tai".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            for _ in 0 ..< 3 {
                _ = try session.controller.handle(
                    TestFixtures.arrowKeyDownEvent(.leftArrow, modifiers: .option), client: session.client,
                )
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\u{7F}"), client: session.client)
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó tai ")
        }
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    func testLeadingHyphenChromiumLaggedSelection_andBrackets_andSyllableSeparator() throws {
        // Chromium `selectionLagsWrites = true`: swallows `--ah` AND re-arms `.` swap cleanly!
        do {
            let session = try makeDocumentSession()
            session.client.selectionLagsWrites = true
            for ch in "tsiah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
                session.client.settleSelection()
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            session.client.settleSelection()
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
                session.client.settleSelection()
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            session.client.settleSelection()
            XCTAssertEqual(session.client.documentTextForReads, "tsiah--ah ")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: "."), client: session.client)
            session.client.settleSelection()
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "tsiah--ah. ")
        }

        // Annotate in Brackets ON with Auto-Space OFF: candidate commit arms space and raw Enter swallows
        // without adding a trailing space (raw Enter respects `isAutoSpaceEnabled = false`); both OFF does not.
        do {
            UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isOutputBothScripts.name)
            let session = try makeDocumentSession { $0.isAutoSpaceEnabled = false }
            try session.type("ho2")
            try session.walkToFirstTwoScriptCell()
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó (好) ")

            try session.type("--ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó (好)--ah")
        }

        do {
            UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isOutputBothScripts.name)
            let session = try makeDocumentSession { $0.isAutoSpaceEnabled = false }
            session.client.documentTextForReads = "hó "
            session.client.selectedRangeToReturn = NSRange(location: 3, length: 0)
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "hó --ah")
        }

        // SyllableSeparator = .noSeparator / .space preserve preceding space before `·ah`
        // (does not start with `-`), while raw Enter `--ah` still swallows.
        do {
            let session = try leadingHyphenSession(firstWord: "tsiah8") {
                $0.userDefaults.set(SyllableSeparator.noSeparator.rawValue, forKey: SettingsStore.Keys.syllableSeparator.name)
            }
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            try session.walk(to: "·ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h ·ah ")
        }
        do {
            let session = try leadingHyphenSession(firstWord: "tsiah8") {
                $0.userDefaults.set(SyllableSeparator.noSeparator.rawValue, forKey: SettingsStore.Keys.syllableSeparator.name)
            }
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah ")
        }

        do {
            let session = try leadingHyphenSession(firstWord: "tsiah8") {
                $0.userDefaults.set(SyllableSeparator.space.rawValue, forKey: SettingsStore.Keys.syllableSeparator.name)
            }
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            try session.walk(to: "·ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h ·ah ")
        }

        do {
            let session = try leadingHyphenSession(firstWord: "tsiah8") {
                $0.userDefaults.set(SyllableSeparator.space.rawValue, forKey: SettingsStore.Keys.syllableSeparator.name)
            }
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah ")
        }
    }

    private func makeDocumentSession(configure: ((SettingsStore) -> Void)? = nil) throws -> Session {
        let session = try makeSession(configure: configure)
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        session.client.caretRects[0] = CGRect(x: 120, y: 400, width: 1, height: 18)
        return session
    }

    private func leadingHyphenSession(
        firstWord: String,
        configure: ((SettingsStore) -> Void)? = nil,
    ) throws -> Session {
        let session = try makeDocumentSession(configure: configure)
        try session.type(firstWord)
        try session.walkToFirstTwoScriptCell()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        return session
    }

    // MARK: - Helpers

    private struct Session: CandidateBarSession {
        let controller: TaigiInputController
        let client: RecordingTextInputClient
        let store: SettingsStore
        let presenter: RecordingCandidatePresenter

        func walk(to cellText: String) throws {
            let cells = try XCTUnwrap(presenter.shownContent).cells
            let index = try XCTUnwrap(cells.firstIndex { $0.text == cellText }, "missing cell \(cellText) in \(cells)")
            try walk(cells: index)
        }
    }

    private static let composition = "taigi"
    private static let caretIndex = composition.utf16.count - 1

    /// An activated session under a scratch store carrying the shipped
    /// defaults — auto-space ON.
    private func makeSession(configure: ((SettingsStore) -> Void)? = nil) throws -> Session {
        let client = RecordingTextInputClient()
        client.caretRects = [Self.caretIndex: CGRect(x: 120, y: 400, width: 1, height: 18)]
        let controller = try TestFixtures.makeInputController()
        let presenter = RecordingCandidatePresenter()
        controller.candidatePresenter = presenter
        controller.scheduleAfterClearMarkedText = { $0() }
        // One domain for the controller and the engine settings the cases
        // flip with `withHanjiFirst` (`restoreStandardSettingsAtTeardown`).
        let store = SettingsStore()
        // The shipped default is OFF; this suite is about the feature ON. The
        // roman-first baseline is `setUp`'s, so a `withHanjiFirst` around the
        // session is what the session reads.
        store.isAutoSpaceEnabled = true
        configure?(store)
        controller.settings = store
        controller.activateServer(client)
        return Session(controller: controller, client: client, store: store, presenter: presenter)
    }

    /// A session that has typed `taigi`, so a commit is one Return away.
    private func composedSession(configure: ((SettingsStore) -> Void)? = nil) throws -> Session {
        let session = try makeSession(configure: configure)
        for character in Self.composition.map(String.init) {
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: character), client: session.client,
            )
        }
        return session
    }

    /// A Hanji-first session where Space has committed the romanization and its
    /// auto space is armed — the state both armed-alternate cases start from.
    ///
    /// The swap flag has to outlive the returned session, so it is written
    /// through `withHanjiFirst` around the setup only: the assertions
    /// that follow are about what was ALREADY committed, and one of them
    /// flips the mode back on purpose.
    private func withHanjiFirstSession() throws -> Session {
        var made: Session?
        try withHanjiFirst(true) {
            let session = try composedSession { $0.isAutoSpaceEnabled = true }
            session.client.documentTextForReads = ""
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            try session.walkToFirstTwoScriptCell()
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: " "), client: session.client,
            )
            session.client.clearWrites()
            made = session
        }
        return try XCTUnwrap(made)
    }

    /// A session whose commit has landed with the auto space armed for the
    /// swap. The client simulates an empty document from the start, so the
    /// commit, the auto space, and every later rewrite evolve one document —
    /// caret and substring answers included.
    private func swappableCommittedSession() throws -> Session {
        let session = try composedSession()
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        session.client.clearWrites()
        return session
    }

    func testProbeHostCursor_decodesSupplementaryPlaneHanjiAndTreatsEofAsAvailable() {
        let client = RecordingTextInputClient()
        // `𣍐` is a UTF-16 surrogate pair (length 2).
        client.documentTextForReads = "𣍐"
        client.selectedRangeToReturn = NSRange(location: 2, length: 0)
        let before = TaigiInputController.probeHostCursorWithAnchor(in: client, armedAnchor: nil, isComposing: false).snapshot
        XCTAssertEqual(before.availability, .available)
        XCTAssertEqual(before.charBefore, "𣍐")
        XCTAssertEqual(before.charAfter, "")
        XCTAssertTrue(before.canDeleteSurrounding)

        // Caret before `𣍐` (BOF): `charBefore == ""`, `canDeleteSurrounding == false`, `charAfter == "𣍐"`.
        client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        let after = TaigiInputController.probeHostCursorWithAnchor(in: client, armedAnchor: nil, isComposing: false).snapshot
        XCTAssertEqual(after.availability, .available)
        XCTAssertEqual(after.charBefore, "")
        XCTAssertEqual(after.charAfter, "𣍐")
        XCTAssertFalse(after.canDeleteSurrounding)
    }

    func testHanLoLookBehind_charAfterSuppression_romanSpaceHanjiSwallow_andBracketSpace() throws {
        // Han-Lo look-behind: `𣍐|` + `gua2` + ⇧Return → `" guá"` + trailing space.
        let hanLoSession = try makeSession {
            $0.isAutoSpaceEnabled = true
            $0.isHanLoAutoSpaceEnabled = true
        }
        hanLoSession.client.documentTextForReads = "𣍐"
        hanLoSession.client.selectedRangeToReturn = NSRange(location: 2, length: 0)
        for ch in "gua2".map(String.init) {
            _ = try hanLoSession.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: hanLoSession.client)
        }
        hanLoSession.client.clearWrites()
        _ = try hanLoSession.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: hanLoSession.client)
        XCTAssertEqual(hanLoSession.client.insertedTexts, [" guá", " "])

        // `char_after` suppression: `|,` suppresses trailing space.
        let afterSession = try makeSession {
            $0.isAutoSpaceEnabled = true
        }
        afterSession.client.documentTextForReads = ","
        afterSession.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        for ch in "gua2".map(String.init) {
            _ = try afterSession.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: afterSession.client)
        }
        afterSession.client.clearWrites()
        _ = try afterSession.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: afterSession.client)
        XCTAssertEqual(afterSession.client.insertedTexts, ["guá"])

        // RomanSpace + Hanji swallow: Han-Lo OFF swallows preceding space; Han-Lo ON keeps it.
        for hanLoOn in [false, true] {
            let session = try makeSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = hanLoOn
            }
            UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isHanjiFirst.name)
            session.client.caretRects[2] = CGRect(x: 120, y: 400, width: 1, height: 18)
            session.client.documentTextForReads = ""
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            for ch in "gua2".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            session.client.clearWrites()
            for ch in "gua".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            // Select 我 (`gua` -> first Hanji cell when literal is on is index 1).
            try session.walk(to: "我")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            let expectedDoc = hanLoOn ? "guá 我" : "guá我"
            XCTAssertEqual(session.client.documentTextForReads, expectedDoc, "hanLoOn=\(hanLoOn)")
            UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isHanjiFirst.name)
        }

        // BracketSpace never swallows before Hanji even with Han-Lo OFF.
        let bracketsSession = try makeSession {
            $0.isAutoSpaceEnabled = false
            $0.userDefaults.set(true, forKey: SettingsStore.Keys.isOutputBothScripts.name)
        }
        UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isHanjiFirst.name)
        bracketsSession.client.caretRects[2] = CGRect(x: 120, y: 400, width: 1, height: 18)
        bracketsSession.client.documentTextForReads = ""
        bracketsSession.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        for ch in "gua".map(String.init) {
            _ = try bracketsSession.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: bracketsSession.client)
        }
        try bracketsSession.walk(to: "我")
        _ = try bracketsSession.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: bracketsSession.client)
        for ch in "gua".map(String.init) {
            _ = try bracketsSession.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: bracketsSession.client)
        }
        try bracketsSession.walk(to: "我")
        _ = try bracketsSession.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: bracketsSession.client)
        XCTAssertEqual(bracketsSession.client.documentTextForReads, "我 (guá) 我 (guá) ")
        UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isHanjiFirst.name)
    }

    private func makeChromiumTelexHanLoSession(
        staleMarkedRange: Bool,
        hanLoAutoSpaceEnabled: Bool = true,
        documentText: String = "",
    ) throws -> Session {
        UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isHanjiFirst.name)
        UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isLiteralRomanCandidateEnabled.name)
        UserDefaults.standard.set("|0020", forKey: "composingShortcut.confirmHighlighted")
        UserDefaults.standard.set("|000D", forKey: "composingShortcut.commitAlternateScript")
        UserDefaults.standard.set("s|000D", forKey: "composingShortcut.commitLiteral")
        let session = try makeDocumentSession {
            $0.isAutoSpaceEnabled = true
            $0.isHanLoAutoSpaceEnabled = hanLoAutoSpaceEnabled
            $0.userDefaults.set(true, forKey: SettingsStore.Keys.isHanLoMixedEnabled.name)
            $0.userDefaults.set(ToneInputScheme.telex.rawValue, forKey: SettingsStore.Keys.toneInputScheme.name)
        }
        session.client.staleMarkedRangeAfterInsert = staleMarkedRange
        session.client.documentTextForReads = documentText
        session.client.selectedRangeToReturn = NSRange(location: (documentText as NSString).length, length: 0)
        return session
    }

    func testChromiumStaleMarkedRangeOnWord2_commitsEWithTrailingSpaceAndSwapsPunctuation() throws {
        let session = try makeChromiumTelexHanLoSession(staleMarkedRange: true)
        // Word 1: commit "我", then pass through an explicit space -> "我 ".
        try session.type("guav")
        try session.walk(to: "我")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client))
        session.client.documentTextForReads = "我 "
        session.client.selectedRangeToReturn = NSRange(location: 2, length: 0)
        XCTAssertEqual(session.client.documentTextForReads, "我 ")

        // Word 2: type "ed" (Telex tone 5 -> "ê"). Chromium leaves markedRange()
        // pinned at location 0 ({0, 1}), right over "我", with " " at index 1.
        try session.type("ed")
        XCTAssertEqual(session.client.markedRange(), NSRange(location: 0, length: 1))
        XCTAssertEqual(session.client.selectedRange(), NSRange(location: 3, length: 0))

        session.client.clearWrites()
        try session.walk(to: "ê")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertEqual(session.client.insertedTexts, ["ê", " "])
        XCTAssertEqual(session.client.documentTextForReads, "我 ê ")

        // Armed swap must use the reconciled caret (offset 4), not stale offset 1.
        // Hanji-first side-by-side maps `?` to full-width `？` (no trailing space).
        let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: "?"), client: session.client)
        XCTAssertTrue(swapped)
        XCTAssertEqual(session.client.documentTextForReads, "我 ê？")
    }

    func testChromiumStaleMarkedRangeAndStuckSelection_fallsBackToUnavailableAndAppendsSpace() throws {
        let session = try makeChromiumTelexHanLoSession(staleMarkedRange: true)
        try session.type("guav")
        try session.walk(to: "我")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client))
        session.client.documentTextForReads = "我 "
        session.client.selectedRangeToReturn = NSRange(location: 2, length: 0)
        try session.type("ed")
        // Simulate fast-typing race where both markedRange() ({0, 1}) and
        // selectedRange() ({1, 0}) are still stuck on Word 1 ("我").
        session.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
        let probe = TaigiInputController.probeHostCursorWithAnchor(
            in: session.client,
            armedAnchor: nil,
            isComposing: true,
            expectedMarkedText: "ê",
            expectedCaretUTF16: 1,
        ).snapshot
        XCTAssertEqual(probe.availability, .unavailable)

        session.client.clearWrites()
        try session.walk(to: "ê")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertEqual(session.client.insertedTexts, ["ê", " "])
        XCTAssertEqual(session.client.documentTextForReads, "我 ê ")
    }

    func testTrailingNewlineBeforeCaret_doesNotSuppressAutoSpace() throws {
        // Blink contenteditable editors expose a trailing '\n' immediately after the caret.
        do {
            let session = try makeChromiumTelexHanLoSession(staleMarkedRange: false, documentText: "\n")
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            try session.type("ed")
            session.client.clearWrites()
            try session.walk(to: "ê")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            XCTAssertEqual(session.client.insertedTexts, ["ê", " "])
            XCTAssertEqual(session.client.documentTextForReads, "ê \n")
        }

        // Multi-line field: Hanji before caret, '\n' after caret.
        do {
            let session = try makeChromiumTelexHanLoSession(staleMarkedRange: false, documentText: "我\nnext")
            session.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
            try session.type("ed")
            session.client.clearWrites()
            try session.walk(to: "ê")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            XCTAssertEqual(session.client.insertedTexts, [" ê", " "])
            XCTAssertEqual(session.client.documentTextForReads, "我 ê \nnext")
        }
    }

    func testFastTelexToneCommitWithLaggingAvailableText_armsAutoSpace() throws {
        let session = try makeChromiumTelexHanLoSession(staleMarkedRange: true, hanLoAutoSpaceEnabled: false)
        try session.type("ed")
        // Chromium `setMarkedText:` does not update `_availableText`, so fast
        // Telex `e` -> `ê` + Space still reads `"e"` from `attributedSubstring`.
        session.client.availableTextLagOverride = "e"
        try session.walk(to: "ê")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "ê ")
        XCTAssertEqual(session.controller.armedAutoSpaceAnchor?.caret, 2)

        session.client.availableTextLagOverride = nil
        try session.type("gua")
        try session.walk(to: "我")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "ê我")
    }

    func testChromiumStaleMarkedAndSelectionOnWord2_recoversViaArmedCaretAndSwallowsHanji() throws {
        let session = try makeChromiumTelexHanLoSession(staleMarkedRange: true, hanLoAutoSpaceEnabled: false)
        session.client.staleSelectionMatchesMarkedRange = true
        try session.type("ed")
        try session.walk(to: "ê")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "ê ")
        XCTAssertEqual(session.controller.armedAutoSpaceAnchor?.caret, 2)

        // Word 2: both markedRange() ({0, 3}) and selectedRange() ({3, 0}) are
        // pinned at Word 1's offset by Chromium's `setMarkedText:`.
        try session.type("gua")
        XCTAssertEqual(session.client.markedRange(), NSRange(location: 0, length: 3))
        XCTAssertEqual(session.client.selectedRange(), NSRange(location: 3, length: 0))

        try session.walk(to: "我")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "ê我")
    }

    func testComposingSwallowAfterClearMarkedText_defersReplacementUntilAfterKeyDown() throws {
        // Run leading-hyphen under `setUp()`'s standard defaults before
        // `makeChromiumTelexHanLoSession` switches `.standard` to Telex / Hanji-first.
        do {
            var queued: [@MainActor () -> Void] = []
            let session = try leadingHyphenSession(firstWord: "tsiah8")
            session.controller.scheduleAfterClearMarkedText = { queued.append($0) }
            for ch in "--ah".map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            session.client.clearWrites()
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.writes, [.setMarkedText("", selectionLocation: 0)])
            XCTAssertTrue(session.client.insertedTexts.isEmpty)
            XCTAssertEqual(queued.count, 1)

            queued.removeFirst()()
            XCTAssertEqual(session.client.insertedTexts, ["--ah "])
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah ")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: "."), client: session.client)
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah. ")
        }

        // `"ê "` + `"我"` (Telex, Hanji-first, Han-Lo OFF).
        do {
            var queued: [@MainActor () -> Void] = []
            let session = try makeChromiumTelexHanLoSession(staleMarkedRange: false, hanLoAutoSpaceEnabled: false)
            session.controller.scheduleAfterClearMarkedText = { queued.append($0) }
            try session.type("ed")
            try session.walk(to: "ê")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "ê ")

            try session.type("gua")
            session.client.clearWrites()
            try session.walk(to: "我")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            XCTAssertEqual(session.client.writes, [.setMarkedText("", selectionLocation: 0)])
            XCTAssertTrue(session.client.insertedTexts.isEmpty)
            XCTAssertEqual(queued.count, 1)

            queued.removeFirst()()
            XCTAssertEqual(session.client.insertedTexts, ["我"])
            XCTAssertEqual(session.client.insertReplacementRanges.last, NSRange(location: 1, length: 1))
            XCTAssertEqual(session.client.documentTextForReads, "ê我")
        }
    }

    func testPendingSwallowCommit_flushesOnFastNextKeyAndTeardownWithoutDoubleInsert() throws {
        // Fast next key flushes once in order; late timer closure is a no-op.
        do {
            var queued: [@MainActor () -> Void] = []
            let session = try makeChromiumTelexHanLoSession(staleMarkedRange: false, hanLoAutoSpaceEnabled: false)
            session.controller.scheduleAfterClearMarkedText = { queued.append($0) }
            try session.type("ed")
            try session.walk(to: "ê")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            try session.type("gua")
            session.client.clearWrites()
            try session.walk(to: "我")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            XCTAssertEqual(queued.count, 1)

            // Next key arrives before the 15ms timer fires.
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "a"), client: session.client)
            XCTAssertEqual(session.client.insertedTexts, ["我"])
            XCTAssertEqual(session.client.documentTextForReads, "ê我a")

            queued.removeFirst()()
            XCTAssertEqual(session.client.insertedTexts, ["我"])
            XCTAssertEqual(session.client.documentTextForReads, "ê我a")
        }

        // Teardown (`deactivateServer`) flushes once before invalidating tenure.
        do {
            var queued: [@MainActor () -> Void] = []
            let session = try makeChromiumTelexHanLoSession(staleMarkedRange: false, hanLoAutoSpaceEnabled: false)
            session.controller.scheduleAfterClearMarkedText = { queued.append($0) }
            try session.type("ed")
            try session.walk(to: "ê")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            try session.type("gua")
            session.client.clearWrites()
            try session.walk(to: "我")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
            XCTAssertEqual(queued.count, 1)

            session.controller.deactivateServer(session.client)
            XCTAssertEqual(session.client.insertedTexts, ["我"])
            XCTAssertEqual(session.client.documentTextForReads, "ê我")

            queued.removeFirst()()
            XCTAssertEqual(session.client.insertedTexts, ["我"])
            XCTAssertEqual(session.client.documentTextForReads, "ê我")
        }
    }

    func testCommitThenPassThroughLeadingHyphen_swallowsSynchronouslyWithoutDeferringPastHostKey() throws {
        // Use the shipped default (`isLiteralRomanCandidateEnabled = false`) so
        // non-dictionary `"-xyz"` has zero candidates and hits
        // `CommitThenPassThrough` rather than `CommitHighlightedCandidate`.
        UserDefaults.standard.set(false, forKey: SettingsStore.Keys.isLiteralRomanCandidateEnabled.name)
        defer { UserDefaults.standard.set(true, forKey: SettingsStore.Keys.isLiteralRomanCandidateEnabled.name) }
        for buffer in ["-", "--", "-xyz"] {
            var queued: [@MainActor () -> Void] = []
            let session = try leadingHyphenSession(firstWord: "tsiah8")
            session.controller.scheduleAfterClearMarkedText = { queued.append($0) }
            for ch in buffer.map(String.init) {
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
            }
            session.client.clearWrites()

            let handled = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r"), client: session.client,
            )

            XCTAssertFalse(handled, "buffer=\(buffer)")
            XCTAssertTrue(queued.isEmpty, "buffer=\(buffer): must swallow synchronously before returning false")
            XCTAssertEqual(session.client.documentTextForReads, "tsia̍h\(buffer)", "buffer=\(buffer)")
            XCTAssertNil(session.controller.armedAutoSpaceAnchor, "buffer=\(buffer)")

            let dotHandled = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "."), client: session.client,
            )
            XCTAssertFalse(dotHandled, "buffer=\(buffer): arm must not leak past pass-through key")
        }
    }

    func testOpenSymbolPicker_swallowsSynchronouslyBeforeMarkingPlaceholder() throws {
        var queued: [@MainActor () -> Void] = []
        let pickerPresenter = RecordingCandidatePresenter()
        let session = try leadingHyphenSession(firstWord: "tsiah8")
        session.controller.symbolPickerPresenter = pickerPresenter
        session.controller.scheduleAfterClearMarkedText = { queued.append($0) }
        for ch in "--ah".map(String.init) {
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ch), client: session.client)
        }
        session.client.clearWrites()

        session.controller.openSymbolPicker(client: session.client)

        XCTAssertTrue(queued.isEmpty, "symbol picker commit must swallow synchronously before placeholder")
        XCTAssertTrue(session.controller.isSymbolPickerOpen)
        // Committed `"tsia̍h--ah "` plus the open picker's `" "` placeholder.
        XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah  ")
        session.controller.dismissSymbolPicker()
        XCTAssertEqual(session.client.documentTextForReads, "tsia̍h--ah ")
    }

    func testSymbolPickerPickAndFallthroughSwap_deferPastPlaceholderClear() throws {
        // 1. Picking an attaching symbol (`,`) from the symbol picker clears the
        // placeholder outside `replay`, so the swap must defer past that clear.
        var queuedPick: [@MainActor () -> Void] = []
        let pickPresenter = RecordingCandidatePresenter()
        let pickSession = try composedSession()
        pickSession.client.documentTextForReads = ""
        pickSession.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        for index in 0 ... 30 {
            pickSession.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
        }
        pickSession.controller.symbolPickerPresenter = pickPresenter
        pickSession.controller.scheduleAfterClearMarkedText = { queuedPick.append($0) }
        try pickSession.walkToFirstTwoScriptCell()
        _ = try pickSession.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: pickSession.client)
        let beforeOpen = try XCTUnwrap(pickSession.client.documentTextForReads)
        pickSession.controller.openSymbolPicker(client: pickSession.client)
        XCTAssertTrue(pickSession.controller.isSymbolPickerPlaceholderMarked)
        let commaIndex = try XCTUnwrap(pickSession.controller.symbolPickerCells.firstIndex(of: "，"))
        for _ in 0 ..< commaIndex {
            _ = try pickSession.controller.handle(
                TestFixtures.arrowKeyDownEvent(.rightArrow),
                client: pickSession.client,
            )
        }
        pickSession.client.clearWrites()

        _ = try pickSession.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: pickSession.client)

        XCTAssertEqual(queuedPick.count, 1, "symbol-picker swap must defer past placeholder clear")
        XCTAssertTrue(
            pickSession.client.insertedTexts.isEmpty,
            "replacement must not execute synchronously before deferred flush",
        )
        XCTAssertEqual(pickSession.client.documentTextForReads, beforeOpen)
        queuedPick.forEach { $0() }
        XCTAssertEqual(pickSession.client.documentTextForReads, String(beforeOpen.dropLast()) + "，")

        // 2. Typing an attaching punctuation key directly while the picker is open
        // dismisses the placeholder and falls through — its swap must also defer.
        var queuedFallthrough: [@MainActor () -> Void] = []
        let fallPresenter = RecordingCandidatePresenter()
        let fallSession = try composedSession()
        fallSession.client.documentTextForReads = ""
        fallSession.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        for index in 0 ... 30 {
            fallSession.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
        }
        fallSession.controller.symbolPickerPresenter = fallPresenter
        fallSession.controller.scheduleAfterClearMarkedText = { queuedFallthrough.append($0) }
        try fallSession.walkToFirstTwoScriptCell()
        _ = try fallSession.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: fallSession.client)
        let fallBeforeOpen = try XCTUnwrap(fallSession.client.documentTextForReads)
        XCTAssertTrue(fallBeforeOpen.hasSuffix(" "))
        fallSession.controller.openSymbolPicker(client: fallSession.client)
        XCTAssertTrue(fallSession.controller.isSymbolPickerPlaceholderMarked)
        fallSession.client.clearWrites()

        let handled = try fallSession.controller.handle(
            TestFixtures.keyDownEvent(characters: ","),
            client: fallSession.client,
        )

        XCTAssertTrue(handled)
        XCTAssertEqual(queuedFallthrough.count, 1, "fallthrough swap must defer past placeholder clear")
        XCTAssertTrue(
            fallSession.client.insertedTexts.isEmpty,
            "fallthrough replacement must not execute synchronously before deferred flush",
        )
        queuedFallthrough.forEach { $0() }
        XCTAssertEqual(fallSession.client.documentTextForReads, String(fallBeforeOpen.dropLast()) + ", ")
    }

    func testSymbolPickerLaggedAvailableText_preservesTrailingSpaceForHalfWidthMark() throws {
        var queued: [@MainActor () -> Void] = []
        let presenter = RecordingCandidatePresenter()
        let session = try composedSession()
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        for index in 0 ... 30 {
            session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
        }
        session.controller.symbolPickerPresenter = presenter
        session.controller.scheduleAfterClearMarkedText = { queued.append($0) }
        try session.walkToFirstTwoScriptCell()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        let beforeOpen = try XCTUnwrap(session.client.documentTextForReads)
        XCTAssertTrue(beforeOpen.hasSuffix(" "))
        session.controller.openSymbolPicker(client: session.client)
        XCTAssertTrue(session.controller.isSymbolPickerPlaceholderMarked)
        // Simulate Chromium `_availableText` still holding the `" "` placeholder
        // even after `dismissSymbolPicker()` clears the marked region.
        session.client.availableTextLagOverride = beforeOpen + " "
        session.client.clearWrites()

        let handled = try session.controller.handle(
            TestFixtures.keyDownEvent(characters: ","),
            client: session.client,
        )

        XCTAssertTrue(handled)
        XCTAssertEqual(queued.count, 1)
        queued.forEach { $0() }
        let expected = String(beforeOpen.dropLast()) + ", "
        XCTAssertEqual(session.client.documentTextForReads, expected)
        XCTAssertEqual(session.controller.armedAutoSpaceAnchor?.caret, (expected as NSString).length)
    }

    func testOpenSymbolPicker_flushesPendingDeferredSwallowCommit() throws {
        var queued: [@MainActor () -> Void] = []
        let presenter = RecordingCandidatePresenter()
        let session = try composedSession()
        session.client.documentTextForReads = ""
        session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
        for index in 0 ... 30 {
            session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
        }
        session.controller.symbolPickerPresenter = presenter
        session.controller.scheduleAfterClearMarkedText = { queued.append($0) }
        try session.walkToFirstTwoScriptCell()
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
        let beforeComma = try XCTUnwrap(session.client.documentTextForReads)
        XCTAssertTrue(beforeComma.hasSuffix(" "))
        session.controller.openSymbolPicker(client: session.client)
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
        XCTAssertEqual(queued.count, 1, "comma swap should still be pending")
        XCTAssertEqual(session.client.documentTextForReads, beforeComma)

        // Opening the picker again without draining `queued` must flush the pending swap first.
        session.controller.openSymbolPicker(client: session.client)
        let expected = String(beforeComma.dropLast()) + ", "
        XCTAssertTrue(session.controller.isSymbolPickerOpen)
        XCTAssertEqual(session.client.documentTextForReads, expected + " ")
        session.controller.dismissSymbolPicker()
        XCTAssertEqual(session.client.documentTextForReads, expected)
    }

    func testProbeHostCursor_walksCombiningMarksAndVariationSelectors_andRefusesSpacePlusMark() throws {
        let client = RecordingTextInputClient()
        let samples: [(text: String, expected: String)] = [
            ("h\u{014D}\u{0358}", "\u{014D}\u{0358}"),
            ("m\u{0304}", "m\u{0304}"),
            ("漢\u{FE00}", "漢\u{FE00}"),
            (" \u{0301}", " \u{0301}"),
        ]
        for (text, expected) in samples {
            client.documentTextForReads = text
            client.selectedRangeToReturn = NSRange(location: (text as NSString).length, length: 0)
            let snap = TaigiInputController.probeHostCursorWithAnchor(
                in: client,
                armedAnchor: AutoSpaceCaretAnchor(caret: (text as NSString).length),
                isComposing: false,
            ).snapshot
            XCTAssertEqual(snap.availability, .available)
            XCTAssertEqual(snap.charBefore, expected, "text=\(text)")
            XCTAssertTrue(snap.canDeleteSurrounding)
        }

        // Han-Lo ON: decomposed POJ/TL and IVS Hanji prepend a space; `" \u{0301}"` never swallows.
        try withHanjiFirst(true) {
            for latin in ["h\u{014D}\u{0358}", "m\u{0304}"] {
                let session = try makeDocumentSession {
                    $0.isAutoSpaceEnabled = true
                    $0.isHanLoAutoSpaceEnabled = true
                }
                session.client.documentTextForReads = latin
                session.client.selectedRangeToReturn = NSRange(location: (latin as NSString).length, length: 0)
                try session.type("gua")
                try session.walk(to: "我")
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
                XCTAssertEqual(session.client.documentTextForReads, "\(latin) 我", "latin=\(latin)")
            }
        }
        let session = try makeDocumentSession {
            $0.isAutoSpaceEnabled = true
            $0.isHanLoAutoSpaceEnabled = true
        }
        session.client.documentTextForReads = "漢\u{FE00}"
        session.client.selectedRangeToReturn = NSRange(location: ("漢\u{FE00}" as NSString).length, length: 0)
        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "漢\u{FE00} guá ")
    }

    func testIdleAlphanumericKeys_prependHanLoSpaceAfterHanji_withoutTrailingAutoSpace() throws {
        // Telex: 我 + q + w -> "我 qw", then Hanji 人 -> "我 qw 人".
        let telex = try makeChromiumTelexHanLoSession(staleMarkedRange: false, documentText: "我")
        XCTAssertTrue(try telex.controller.handle(TestFixtures.keyDownEvent(characters: "q"), client: telex.client))
        XCTAssertEqual(telex.client.documentTextForReads, "我 q")
        XCTAssertFalse(try telex.controller.handle(TestFixtures.keyDownEvent(characters: "w"), client: telex.client))
        telex.client.documentTextForReads = "我 qw"
        telex.client.selectedRangeToReturn = NSRange(location: 4, length: 0)
        try telex.type("lang")
        try telex.walk(to: "人")
        _ = try telex.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: telex.client)
        XCTAssertEqual(telex.client.documentTextForReads, "我 qw 人")

        // Standard: 我 + 1 + 0 -> "我 10".
        let standard = try makeDocumentSession {
            $0.isAutoSpaceEnabled = true
            $0.isHanLoAutoSpaceEnabled = true
        }
        standard.client.documentTextForReads = "我"
        standard.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
        XCTAssertTrue(try standard.controller.handle(TestFixtures.keyDownEvent(characters: "1"), client: standard.client))
        XCTAssertEqual(standard.client.documentTextForReads, "我 1")
        XCTAssertFalse(try standard.controller.handle(TestFixtures.keyDownEvent(characters: "0"), client: standard.client))

        // Han-Lo OFF and TPS do not prepend.
        let hanLoOff = try makeDocumentSession {
            $0.isAutoSpaceEnabled = true
            $0.isHanLoAutoSpaceEnabled = false
        }
        hanLoOff.client.documentTextForReads = "我"
        hanLoOff.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
        XCTAssertFalse(try hanLoOff.controller.handle(TestFixtures.keyDownEvent(characters: "1"), client: hanLoOff.client))

        let tps = try makeDocumentSession {
            $0.userDefaults.set(InputMode.tps.rawValue, forKey: SettingsStore.Keys.inputMode.name)
            $0.isAutoSpaceEnabled = true
            $0.isHanLoAutoSpaceEnabled = true
        }
        tps.client.documentTextForReads = "我"
        tps.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
        // Use a non-TPS-layout alphanumeric key (`é`); ASCII `1` types `ㄅ` under TPS.
        XCTAssertFalse(try tps.controller.handle(TestFixtures.keyDownEvent(characters: "é"), client: tps.client))
    }

    func testDigitCursorLookAround_prependsBeforeHanjiUnderHanLo_andBeforeLatinUnderAutoSpace() throws {
        // Standalone test so `makeChromiumTelexHanLoSession`'s swapped Space/Return bindings do not leak in.
        // Commit look-around across digits: (ON, ON) 100| + 我 -> "100 我", 我 + 1 + 0 + 人 -> "我 10 人",
        // 100| + guá (raw Latin) -> "100 guá "; (ON, OFF) 100| + guá -> "100 guá " and 100| + 我 -> "100我";
        // (OFF, *, *) 100| + guá -> "100guá".
        try withHanjiFirst(true) {
            let digitBeforeHanji = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = true
            }
            for index in 0 ... 20 {
                digitBeforeHanji.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }
            digitBeforeHanji.client.documentTextForReads = "100"
            digitBeforeHanji.client.selectedRangeToReturn = NSRange(location: 3, length: 0)
            try digitBeforeHanji.type("gua")
            try digitBeforeHanji.walk(to: "我")
            _ = try digitBeforeHanji.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: digitBeforeHanji.client)
            XCTAssertEqual(digitBeforeHanji.client.documentTextForReads, "100 我")

            let hanjiDigitsHanji = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = true
            }
            for index in 0 ... 20 {
                hanjiDigitsHanji.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }
            hanjiDigitsHanji.client.documentTextForReads = "我"
            hanjiDigitsHanji.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
            XCTAssertTrue(try hanjiDigitsHanji.controller.handle(TestFixtures.keyDownEvent(characters: "1"), client: hanjiDigitsHanji.client))
            XCTAssertFalse(try hanjiDigitsHanji.controller.handle(TestFixtures.keyDownEvent(characters: "0"), client: hanjiDigitsHanji.client))
            hanjiDigitsHanji.client.documentTextForReads = "我 10"
            hanjiDigitsHanji.client.selectedRangeToReturn = NSRange(location: 4, length: 0)
            try hanjiDigitsHanji.type("lang")
            try hanjiDigitsHanji.walk(to: "人")
            _ = try hanjiDigitsHanji.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: hanjiDigitsHanji.client)
            XCTAssertEqual(hanjiDigitsHanji.client.documentTextForReads, "我 10 人")

            let digitBeforeLatin = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = true
            }
            for index in 0 ... 20 {
                digitBeforeLatin.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }
            digitBeforeLatin.client.documentTextForReads = "100"
            digitBeforeLatin.client.selectedRangeToReturn = NSRange(location: 3, length: 0)
            try digitBeforeLatin.type("gua2")
            _ = try digitBeforeLatin.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: digitBeforeLatin.client)
            XCTAssertEqual(digitBeforeLatin.client.documentTextForReads, "100 guá ")

            let hanLoOffLatin = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = false
            }
            for index in 0 ... 20 {
                hanLoOffLatin.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }
            hanLoOffLatin.client.documentTextForReads = "100"
            hanLoOffLatin.client.selectedRangeToReturn = NSRange(location: 3, length: 0)
            try hanLoOffLatin.type("gua2")
            _ = try hanLoOffLatin.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: hanLoOffLatin.client)
            XCTAssertEqual(hanLoOffLatin.client.documentTextForReads, "100 guá ")

            let hanLoOffHanji = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = false
            }
            for index in 0 ... 20 {
                hanLoOffHanji.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }
            hanLoOffHanji.client.documentTextForReads = "100"
            hanLoOffHanji.client.selectedRangeToReturn = NSRange(location: 3, length: 0)
            try hanLoOffHanji.type("gua")
            try hanLoOffHanji.walk(to: "我")
            _ = try hanLoOffHanji.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: hanLoOffHanji.client)
            XCTAssertEqual(hanLoOffHanji.client.documentTextForReads, "100我")

            let allOffLatin = try makeDocumentSession {
                $0.isAutoSpaceEnabled = false
                $0.isHanLoAutoSpaceEnabled = false
            }
            for index in 0 ... 20 {
                allOffLatin.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }
            allOffLatin.client.documentTextForReads = "100"
            allOffLatin.client.selectedRangeToReturn = NSRange(location: 3, length: 0)
            try allOffLatin.type("gua2")
            _ = try allOffLatin.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: allOffLatin.client)
            XCTAssertEqual(allOffLatin.client.documentTextForReads, "100guá")
        }
    }

    // MARK: - Slate zero-width sentinel, stale marked range recovery, and own NBSP

    private func makeSlateDocumentSession(
        stripSentinel: Bool = true,
        normalizeNBSP: Bool = false,
        staleMarkedRange: Bool = false,
        staleSelectionMatchesMarkedRange: Bool = false,
        schedule: ((@escaping @MainActor () -> Void) -> Void)? = nil,
        configure: ((SettingsStore) -> Void)? = nil,
    ) throws -> Session {
        let session = try makeDocumentSession(configure: configure)
        session.client.documentTextForReads = "\u{FEFF}"
        session.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
        session.client.stripLeadingZeroWidthSentinelOnCommit = stripSentinel
        session.client.normalizeTrailingSpaceToNBSP = normalizeNBSP
        session.client.staleMarkedRangeAfterInsert = staleMarkedRange
        session.client.staleSelectionMatchesMarkedRange = staleSelectionMatchesMarkedRange
        if let schedule {
            session.controller.scheduleAfterClearMarkedText = schedule
        }
        for index in 0 ... 30 {
            session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
        }
        return session
    }

    func testSlateZeroWidthSentinel_swallowsLeadingHyphenAndSwapsPunctuation() throws {
        // Synchronous replay.
        do {
            let session = try makeSlateDocumentSession()
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá ")
            XCTAssertEqual(session.controller.armedAutoSpaceAnchor, AutoSpaceCaretAnchor(caret: 5, sentinelIndex: 0))

            try session.type("--ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá--ah ")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "guá--ah, ")
        }

        // Deferred `pendingSwallowCommit` via `scheduleAfterClearMarkedText`.
        do {
            var queued: [@MainActor () -> Void] = []
            let session = try makeSlateDocumentSession(schedule: { queued.append($0) })
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá ")

            try session.type("--ah")
            session.client.clearWrites()
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.writes, [.setMarkedText("", selectionLocation: 0)])
            XCTAssertTrue(session.client.insertedTexts.isEmpty)
            XCTAssertEqual(queued.count, 1)

            queued.removeFirst()()
            XCTAssertEqual(session.client.documentTextForReads, "guá--ah ")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "guá--ah, ")
        }
    }

    func testSlateZeroWidthSentinel_swapsAttachingPunctuationWhenIdle() throws {
        // Half-width `,`.
        do {
            let session = try makeSlateDocumentSession()
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá ")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "guá, ")
        }

        // Full-width `，`.
        do {
            let session = try makeSlateDocumentSession()
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá ")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: "，"), client: session.client)
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "guá，")
        }
    }

    func testSlateZeroWidthSentinel_swallowsIdleBareSpace() throws {
        let session = try makeSlateDocumentSession()
        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "guá ")

        session.client.clearWrites()
        let handled = try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client)
        XCTAssertTrue(handled)
        XCTAssertTrue(session.client.insertedTexts.isEmpty, "idle bare Space must swallow instead of doubling space")
        XCTAssertEqual(session.client.documentTextForReads, "guá ")
        XCTAssertNil(session.controller.armedAutoSpaceAnchor)
    }

    func testNonSlateZeroWidthBOM_doesNotMatchShiftedCaretWhenCaretMovesLeft() throws {
        let session = try makeSlateDocumentSession(stripSentinel: false)
        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "\u{FEFF}guá ")
        XCTAssertEqual(session.controller.armedAutoSpaceAnchor, AutoSpaceCaretAnchor(caret: 5, sentinelIndex: 0))

        // Move caret left by 1 while `\u{FEFF}` is still intact at index 0.
        session.client.selectedRangeToReturn = NSRange(location: 4, length: 0)
        session.client.clearWrites()
        let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
        XCTAssertFalse(swapped)
        XCTAssertEqual(session.client.documentTextForReads, "\u{FEFF}guá ")
        XCTAssertNil(session.controller.armedAutoSpaceAnchor)
    }

    func testSlateZeroWidthSentinel_withChromiumStaleMarkedRangeAndSelection_swallowsLeadingHyphen() throws {
        let session = try makeSlateDocumentSession(
            stripSentinel: true,
            staleMarkedRange: true,
            staleSelectionMatchesMarkedRange: true,
        )
        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "guá ")
        XCTAssertEqual(session.controller.armedAutoSpaceAnchor, AutoSpaceCaretAnchor(caret: 5, sentinelIndex: 0))

        try session.type("--ah")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "guá--ah ")

        let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
        XCTAssertTrue(swapped)
        XCTAssertEqual(session.client.documentTextForReads, "guá--ah, ")
    }

    func testNonArmingHanjiCommit_thenRomanCommitWithStaleMarkedRange_recoversViaLastCommittedCaretAnchor() throws {
        try withHanjiFirst(true) {
            let session = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = false
            }
            session.client.staleMarkedRangeAfterInsert = true
            session.client.staleSelectionMatchesMarkedRange = true
            for index in 0 ... 30 {
                session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }

            // Word 1: non-arming Hanji commit ("我").
            try session.type("gua")
            try session.walk(to: "我")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "我")
            XCTAssertNil(session.controller.armedAutoSpaceAnchor)

            // Word 2: Roman commit under Chromium stale `_markedRange.location`.
            // `lastCommittedCaretAnchor` (caret: 1) recovers `writeStart` and arms the trailing space.
            try session.type("gua2")
            XCTAssertEqual(session.client.markedRange(), NSRange(location: 0, length: 3))
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "我guá ")
            XCTAssertEqual(session.controller.armedAutoSpaceAnchor?.caret, 5)

            // Word 3: leading hyphen swallows the space using the recovered arm.
            try session.type("--ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "我guá--ah ")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
            XCTAssertTrue(swapped)
            // Under Hanji-first mode, `,` maps to full-width `，`.
            XCTAssertEqual(session.client.documentTextForReads, "我guá--ah，")
        }
    }

    func testOwnNBSP_swapsAndSwallowsWhenArmed_andNeverDeletesUnarmedOrMovedCaretNBSP() throws {
        // Armed trailing NBSP swaps on punctuation.
        do {
            let session = try makeSlateDocumentSession(stripSentinel: false, normalizeNBSP: true)
            session.client.documentTextForReads = ""
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá\u{00A0}")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "guá,\u{00A0}")
        }

        // Armed trailing NBSP swallows on leading hyphen.
        do {
            let session = try makeSlateDocumentSession(stripSentinel: false, normalizeNBSP: true)
            session.client.documentTextForReads = ""
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá\u{00A0}")

            try session.type("--ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá--ah\u{00A0}")
        }

        // Unarmed NBSP is never deleted on leading hyphen or punctuation.
        do {
            let session = try makeDocumentSession()
            session.client.documentTextForReads = "guá\u{00A0}"
            session.client.selectedRangeToReturn = NSRange(location: 4, length: 0)
            session.client.caretRects[0] = CGRect(x: 120, y: 400, width: 1, height: 18)
            XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client))
            try session.type("--ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá\u{00A0}--ah ")
        }

        // Moved caret over own NBSP disarms and never deletes NBSP.
        do {
            let session = try makeSlateDocumentSession(stripSentinel: false, normalizeNBSP: true)
            session.client.documentTextForReads = "x"
            session.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "xguá\u{00A0}")

            // Pretend another identical NBSP sits earlier and caret moved there.
            session.client.documentTextForReads = "x\u{00A0}guá\u{00A0}"
            session.client.selectedRangeToReturn = NSRange(location: 2, length: 0)
            XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client))
            XCTAssertEqual(session.client.documentTextForReads, "x\u{00A0}guá\u{00A0}")
            XCTAssertNil(session.controller.armedAutoSpaceAnchor)
        }
    }

    func testSlateZeroWidthSentinel_withIdenticalTextAfterCaret_staysAtShiftedOffset() throws {
        for stale in [false, true] {
            let session = try makeSlateDocumentSession(
                stripSentinel: true,
                staleMarkedRange: stale,
                staleSelectionMatchesMarkedRange: stale,
            )
            session.client.documentTextForReads = "\u{FEFF}a"
            session.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá a", "stale=\(stale)")
            XCTAssertEqual(
                session.controller.armedAutoSpaceAnchor,
                AutoSpaceCaretAnchor(caret: 5, sentinelIndex: 0),
                "stale=\(stale)",
            )

            try session.type("a")
            let resolved = TaigiInputController.resolveMarkedRange(
                in: session.client,
                armedAnchor: session.controller.composingAutoSpaceAnchor,
                expectedMarkedText: "a",
                expectedCaretUTF16: 1,
                recentMarkedTexts: ["a"],
            )
            XCTAssertEqual(resolved, NSRange(location: 4, length: 1), "stale=\(stale): must stay at shifted offset 4, not jump to 5")

            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá a a", "stale=\(stale)")
        }
    }

    func testStaleMarkedRangeAfterPassedThroughKey_recoversViaCompositionStartAnchor() throws {
        // Case 1: `guá ` + unhandled `1` + `lí ` + `--ah` + `,` under stale `_markedRange`
        // (Switch 1 prepends before `lí` after ASCII `1`).
        do {
            let session = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = false
            }
            session.client.staleMarkedRangeAfterInsert = true
            session.client.staleSelectionMatchesMarkedRange = true
            for index in 0 ... 40 {
                session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }
            try session.type("gua2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá ")

            // Simulate passed-through digit `1` inserted by the host.
            XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: "1"), client: session.client))
            session.client.documentTextForReads = "guá 1"
            session.client.selectedRangeToReturn = NSRange(location: 5, length: 0)
            XCTAssertNil(session.controller.lastCommittedCaretAnchor)

            try session.type("li2")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá 1 lí ")
            XCTAssertEqual(session.controller.armedAutoSpaceAnchor?.caret, 9)

            try session.type("--ah")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "guá 1 lí--ah ")

            let swapped = try session.controller.handle(TestFixtures.keyDownEvent(characters: ","), client: session.client)
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "guá 1 lí--ah, ")
        }

        // Case 2: Hanji `我` + unhandled Space + `guá ` + `--ah`.
        do {
            try withHanjiFirst(true) {
                let session = try makeDocumentSession {
                    $0.isAutoSpaceEnabled = true
                    $0.isHanLoAutoSpaceEnabled = false
                }
                session.client.staleMarkedRangeAfterInsert = true
                session.client.staleSelectionMatchesMarkedRange = true
                for index in 0 ... 40 {
                    session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
                }
                try session.type("gua")
                try session.walk(to: "我")
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
                XCTAssertEqual(session.client.documentTextForReads, "我")

                XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client))
                session.client.documentTextForReads = "我 "
                session.client.selectedRangeToReturn = NSRange(location: 2, length: 0)

                try session.type("gua2")
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
                XCTAssertEqual(session.client.documentTextForReads, "我 guá ")
                XCTAssertEqual(session.controller.armedAutoSpaceAnchor?.caret, 6)

                try session.type("--ah")
                _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
                XCTAssertEqual(session.client.documentTextForReads, "我 guá--ah ")
            }
        }
    }

    func testSlateShiftEnterNewParagraph_recoversViaCompositionStartAnchorAndSentinelShift() throws {
        let session = try makeSlateDocumentSession(
            stripSentinel: true,
            staleMarkedRange: true,
            staleSelectionMatchesMarkedRange: true,
        )
        session.client.documentTextForReads = "hello"
        session.client.selectedRangeToReturn = NSRange(location: 5, length: 0)
        // First IME commit primes Chromium's stale `_markedRange.location`.
        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "helloguá ")

        // Simulate passed-through `Shift+Enter` opening a new Slate paragraph with `\u{FEFF}`.
        XCTAssertFalse(try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client))
        session.client.documentTextForReads = "helloguá \n\u{FEFF}"
        session.client.selectedRangeToReturn = NSRange(location: 11, length: 0)
        XCTAssertNil(session.controller.lastCommittedCaretAnchor)

        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "helloguá \nguá ")
        XCTAssertEqual(
            session.controller.armedAutoSpaceAnchor,
            AutoSpaceCaretAnchor(caret: 15, sentinelIndex: 10),
        )

        try session.type("--ah")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "helloguá \nguá--ah ")
    }

    func testStaleMarkedRangeReduplication_prefersFallbackHintOverIdenticalStaleWord() throws {
        let session = try makeDocumentSession {
            $0.isAutoSpaceEnabled = true
            $0.isHanLoAutoSpaceEnabled = false
        }
        session.client.staleMarkedRangeAfterInsert = true
        session.client.staleSelectionMatchesMarkedRange = true
        for index in 0 ... 40 {
            session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
        }

        // Word 1: `guá `
        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "guá ")

        // Swallowed bare Space disarms `armedAutoSpaceAnchor` while keeping `lastCommittedCaretAnchor = 4`.
        XCTAssertTrue(try session.controller.handle(TestFixtures.keyDownEvent(characters: " "), client: session.client))
        XCTAssertNil(session.controller.armedAutoSpaceAnchor)

        // Word 2: identical `guá ` must recover offset 4 instead of matching old `guá` at offset 0.
        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "guá guá ")
        XCTAssertEqual(session.controller.armedAutoSpaceAnchor?.caret, 8)

        // Word 3: identical `guá ` keeps its trailing space and arms offset 12.
        try session.type("gua2")
        _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift), client: session.client)
        XCTAssertEqual(session.client.documentTextForReads, "guá guá guá ")
        XCTAssertEqual(session.controller.armedAutoSpaceAnchor?.caret, 12)
    }

    func testSymbolPickerAfterClick_staleCommittedHintDoesNotOverrideLivePlaceholderPosition() throws {
        try withHanjiFirst(true) {
            let session = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = true
            }
            session.controller.symbolPickerPresenter = RecordingCandidatePresenter()
            for index in 0 ... 20 {
                session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
            }
            session.client.documentTextForReads = " x"
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)

            try session.type("gua")
            try session.walk(to: "我")
            _ = try session.controller.handle(TestFixtures.keyDownEvent(characters: "\r"), client: session.client)
            XCTAssertEqual(session.client.documentTextForReads, "我 x")
            XCTAssertEqual(session.controller.lastCommittedCaretAnchor, AutoSpaceCaretAnchor(caret: 1))
            XCTAssertNil(session.controller.armedAutoSpaceAnchor)

            // Simulate a mouse click to the end of the line (no keyDown event to clear hints).
            session.client.selectedRangeToReturn = NSRange(location: 3, length: 0)
            session.controller.openSymbolPicker(client: session.client)
            XCTAssertTrue(session.controller.isSymbolPickerOpen)
            XCTAssertTrue(session.controller.isSymbolPickerPlaceholderMarked)

            let handled = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "0"),
                client: session.client,
            )
            XCTAssertFalse(handled)
            XCTAssertFalse(session.controller.isSymbolPickerOpen)
            XCTAssertEqual(session.client.documentTextForReads, "我 x")
        }
    }

    func testSymbolPickerMidCompositionWithLaggingSelection_usesCommittedAnchorNotStaleSelection() throws {
        for staleMarked in [false, true] {
            try withHanjiFirst(true) {
                let session = try makeDocumentSession {
                    $0.isAutoSpaceEnabled = true
                    $0.isHanLoAutoSpaceEnabled = true
                }
                session.controller.symbolPickerPresenter = RecordingCandidatePresenter()
                for index in 0 ... 20 {
                    session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
                }
                session.client.documentTextForReads = "x y"
                session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
                session.client.staleMarkedRangeAfterInsert = staleMarked
                session.client.staleSelectionMatchesMarkedRange = staleMarked
                session.client.selectionLagsWrites = true

                try session.type("gua")
                session.client.settleSelection()
                try session.walk(to: "我")
                session.controller.openSymbolPicker(client: session.client)
                XCTAssertTrue(session.controller.isSymbolPickerOpen, "staleMarked=\(staleMarked)")
                XCTAssertTrue(session.controller.isSymbolPickerPlaceholderMarked, "staleMarked=\(staleMarked)")
                XCTAssertEqual(
                    session.controller.compositionStartAnchor,
                    AutoSpaceCaretAnchor(caret: 1),
                    "staleMarked=\(staleMarked)",
                )

                session.client.settleSelection()
                let handled = try session.controller.handle(
                    TestFixtures.keyDownEvent(characters: "0"),
                    client: session.client,
                )
                XCTAssertTrue(handled, "staleMarked=\(staleMarked)")
                XCTAssertEqual(session.client.documentTextForReads, "我 0x y", "staleMarked=\(staleMarked)")
            }
        }
    }

    // MARK: - Stale Chromium _availableText during composition

    func testStaleAvailableTextTrailingChars_prependsDigitSpaceForShortAndLongWords() throws {
        try withHanjiFirst(true) {
            let cases: [(trailing: String, typed: String, pick: String?, expected: String)] = [
                ("\n", "e5", nil, "1 ê \n"),
                ("\n", "e5", "个", "1 个\n"),
                ("\n", "e5", "的", "1 的\n"),
                ("\n", "khoo", "箍", "1 箍\n"),
                ("\n", "khoo", "khoo", "1 khoo \n"),
                ("z", "e5", nil, "1 ê z"),
                ("z", "e5", "个", "1 个z"),
                ("z", "khoo", "箍", "1 箍z"),
                ("z", "khoo", "khoo", "1 khoo z"),
                ("abcdef", "e5", nil, "1 ê abcdef"),
                ("abcdef", "e5", "个", "1 个abcdef"),
                ("abcdef", "khoo", "箍", "1 箍abcdef"),
                ("abcdef", "khoo", "khoo", "1 khoo abcdef"),
            ]
            for testCase in cases {
                let session = try makeDocumentSession {
                    $0.isAutoSpaceEnabled = true
                    $0.isHanLoAutoSpaceEnabled = true
                    $0.userDefaults.set(true, forKey: SettingsStore.Keys.isHanLoMixedEnabled.name)
                }
                for index in 0 ... 20 {
                    session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
                }
                let doc = "1\(testCase.trailing)"
                session.client.documentTextForReads = doc
                session.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
                session.client.availableTextLagOverride = doc
                try session.type(testCase.typed)
                if let pick = testCase.pick {
                    try session.walk(to: pick)
                    _ = try session.controller.handle(
                        TestFixtures.keyDownEvent(characters: "\r"),
                        client: session.client,
                    )
                } else {
                    _ = try session.controller.handle(
                        TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift),
                        client: session.client,
                    )
                }
                XCTAssertEqual(
                    session.client.documentTextForReads,
                    testCase.expected,
                    "trailing=\(testCase.trailing.debugDescription) typed=\(testCase.typed) pick=\(String(describing: testCase.pick))",
                )
            }
        }
    }

    func testStaleAvailableTextTrailingNewline_oneCharRomanCommitArmsSwapAndSwallowsIdleSpace() throws {
        // Half-width `,` swaps with armed trailing space after a 1-char commit.
        do {
            let session = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = true
            }
            session.client.documentTextForReads = "\n"
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            session.client.availableTextLagOverride = "\n"
            try session.type("e5")
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift),
                client: session.client,
            )
            XCTAssertEqual(session.client.documentTextForReads, "ê \n")
            XCTAssertEqual(session.controller.armedAutoSpaceAnchor, AutoSpaceCaretAnchor(caret: 2))

            session.client.availableTextLagOverride = nil
            let swapped = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: ","),
                client: session.client,
            )
            XCTAssertTrue(swapped)
            XCTAssertEqual(session.client.documentTextForReads, "ê, \n")
        }

        // Bare idle Space swallows without doubling.
        do {
            let session = try makeDocumentSession {
                $0.isAutoSpaceEnabled = true
                $0.isHanLoAutoSpaceEnabled = true
            }
            session.client.documentTextForReads = "\n"
            session.client.selectedRangeToReturn = NSRange(location: 0, length: 0)
            session.client.availableTextLagOverride = "\n"
            try session.type("e5")
            _ = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift),
                client: session.client,
            )
            XCTAssertEqual(session.client.documentTextForReads, "ê \n")
            XCTAssertEqual(session.controller.armedAutoSpaceAnchor, AutoSpaceCaretAnchor(caret: 2))

            session.client.availableTextLagOverride = nil
            session.client.clearWrites()
            let swallowed = try session.controller.handle(
                TestFixtures.keyDownEvent(characters: " "),
                client: session.client,
            )
            XCTAssertTrue(swallowed)
            XCTAssertTrue(session.client.writes.isEmpty)
            XCTAssertEqual(session.client.documentTextForReads, "ê \n")
        }
    }

    func testResolveMarkedRange_anchorConfirmationPrecedenceAndSafety() {
        // 1. Unconfirmed mismatch stays nil / .unavailable.
        do {
            let client = RecordingTextInputClient()
            client.documentTextForReads = "1\n"
            client.selectedRangeToReturn = NSRange(location: 2, length: 0)
            client.availableTextLagOverride = "1\n"
            XCTAssertNil(TaigiInputController.resolveMarkedRange(
                in: client,
                rawMarked: NSRange(location: 1, length: 1),
                expectedMarkedText: "ê",
                expectedCaretUTF16: 1,
            ))
            let probe = TaigiInputController.probeHostCursorWithAnchor(
                in: client,
                armedAnchor: nil,
                isComposing: true,
                expectedMarkedText: "ê",
                expectedCaretUTF16: 1,
            )
            XCTAssertEqual(probe.snapshot.availability, .unavailable)
        }

        // 2. Post-click safety: older lastCommittedCaretAnchor cannot confirm a
        // mismatched location when compositionStartAnchor is nil or disagrees.
        for startAnchor: AutoSpaceCaretAnchor? in [nil, AutoSpaceCaretAnchor(caret: 0)] {
            let client = RecordingTextInputClient()
            client.documentTextForReads = "1\n"
            client.selectedRangeToReturn = NSRange(location: 2, length: 0)
            client.availableTextLagOverride = "1\n"
            XCTAssertNil(
                TaigiInputController.resolveMarkedRange(
                    in: client,
                    rawMarked: NSRange(location: 1, length: 1),
                    compositionStartAnchor: startAnchor,
                    fallbackAnchors: [AutoSpaceCaretAnchor(caret: 1)],
                    expectedMarkedText: "ê",
                    expectedCaretUTF16: 1,
                ),
                "startAnchor=\(String(describing: startAnchor))",
            )
        }

        // 3. Lagging compositionStartAnchor still yields to an older hint that
        // matches live composition text in a synced buffer.
        do {
            let client = RecordingTextInputClient()
            client.documentTextForReads = "我guá"
            client.selectedRangeToReturn = NSRange(location: 3, length: 0)
            let resolved = TaigiInputController.resolveMarkedRangeWithBufferState(
                in: client,
                rawMarked: NSRange(location: 0, length: 3),
                compositionStartAnchor: AutoSpaceCaretAnchor(caret: 0),
                fallbackAnchors: [AutoSpaceCaretAnchor(caret: 1)],
                expectedMarkedText: "guá",
                expectedCaretUTF16: 3,
            )
            XCTAssertEqual(
                resolved,
                ResolvedMarkedRange(range: NSRange(location: 1, length: 3), bufferContainsMarkedText: true),
            )
        }

        // 4. Slate U+FEFF sentinel removed mid-composition: startAnchor captured
        // with sentinelIndex 0 confirms shifted offset 0 over stale "\n", while
        // an intact U+FEFF still rejects it.
        do {
            let client = RecordingTextInputClient()
            client.documentTextForReads = "\u{FEFF}\n"
            let start = TaigiInputController.startAnchor(at: NSRange(location: 1, length: 0), in: client)
            XCTAssertEqual(start, AutoSpaceCaretAnchor(caret: 1, sentinelIndex: 0))

            client.documentTextForReads = "ê\n"
            client.selectedRangeToReturn = NSRange(location: 1, length: 0)
            client.availableTextLagOverride = "\n"
            let shifted = TaigiInputController.resolveMarkedRangeWithBufferState(
                in: client,
                rawMarked: NSRange(location: 0, length: 1),
                compositionStartAnchor: start,
                expectedMarkedText: "ê",
                expectedCaretUTF16: 1,
            )
            XCTAssertEqual(
                shifted,
                ResolvedMarkedRange(range: NSRange(location: 0, length: 1), bufferContainsMarkedText: false),
            )

            client.availableTextLagOverride = "\u{FEFF}\n"
            XCTAssertNil(TaigiInputController.resolveMarkedRangeWithBufferState(
                in: client,
                rawMarked: NSRange(location: 0, length: 1),
                compositionStartAnchor: start,
                expectedMarkedText: "ê",
                expectedCaretUTF16: 1,
            ))
        }
    }

    func testStaleAvailableTextCharAfter_readsAtMarkedLocationWhenBufferLags() throws {
        try withHanjiFirst(true) {
            let cases: [(doc: String, lag: Bool, typed: String, pick: String?, expected: String)] = [
                ("1,", true, "e5", nil, "1 ê,"),
                ("1,", true, "khoo", "khoo", "1 khoo,"),
                ("1 ", true, "e5", nil, "1 ê "),
                ("1 ", true, "khoo", "khoo", "1 khoo "),
                ("1a,", true, "e5", nil, "1 ê a,"),
                ("1,", false, "e5", nil, "1 ê,"),
            ]
            for testCase in cases {
                let session = try makeDocumentSession {
                    $0.isAutoSpaceEnabled = true
                    $0.isHanLoAutoSpaceEnabled = true
                    $0.userDefaults.set(true, forKey: SettingsStore.Keys.isHanLoMixedEnabled.name)
                }
                for index in 0 ... 20 {
                    session.client.caretRects[index] = CGRect(x: 120, y: 400, width: 1, height: 18)
                }
                session.client.documentTextForReads = testCase.doc
                session.client.selectedRangeToReturn = NSRange(location: 1, length: 0)
                if testCase.lag {
                    session.client.availableTextLagOverride = testCase.doc
                }
                try session.type(testCase.typed)
                if let pick = testCase.pick {
                    try session.walk(to: pick)
                    _ = try session.controller.handle(
                        TestFixtures.keyDownEvent(characters: "\r"),
                        client: session.client,
                    )
                } else {
                    _ = try session.controller.handle(
                        TestFixtures.keyDownEvent(characters: "\r", modifiers: .shift),
                        client: session.client,
                    )
                }
                XCTAssertEqual(
                    session.client.documentTextForReads,
                    testCase.expected,
                    "doc=\(testCase.doc.debugDescription) lag=\(testCase.lag) typed=\(testCase.typed) pick=\(String(describing: testCase.pick))",
                )
            }
        }
    }
}
