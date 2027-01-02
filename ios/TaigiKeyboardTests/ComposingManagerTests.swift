@testable import TaigiKeyboard
import XCTest

/// Tests for `ComposingManager` — the iOS platform wrapper over
/// `ComposingState`. Focus:
/// - Published mirror (isComposing / rawInput / composingText),
/// - Delegate call order via the platform-neutral `Effect` enum,
/// - Public API routing to the right intents.
///
/// Pure-state behavior (phase transitions, effect ordering per intent) is
/// covered more densely in `ComposingStateTests`; this file verifies the
/// wrapper wires the engine's transitions to published state + delegate
/// correctly.
final class ComposingManagerTests: XCTestCase {
    /// Spy that records every `execute(_:)` call so tests can assert the
    /// wrapper fans out effects in the order the engine emitted them.
    private final class DelegateSpy: ComposingDelegate {
        var effects: [RustEngineBridge.ComposingTransition.Effect] = []

        func execute(_ effect: RustEngineBridge.ComposingTransition.Effect) {
            effects.append(effect)
        }
    }

    private var manager: ComposingManager!
    private var spy: DelegateSpy!

    /// Strictly-increasing generation seed, one bump per test (process-wide,
    /// XCTest runs methods serially within a process).
    private static var generationSeed: UInt64 = 0

    override func setUp() {
        super.setUp()
        manager = ComposingManager()
        spy = DelegateSpy()
        manager.delegate = spy

        // Test isolation. The composing engine is a PROCESS-WIDE Rust singleton
        // (`EngineHandle::instance()`, engine/composing/src/handle.rs:39); a fresh
        // `ComposingManager()` does NOT reset it. The singleton only drops to a
        // clean `EngineState::default()` on a generation MISMATCH (handle.rs:61-65)
        // — `Intent::Reset` alone is phase-scoped and narrower. Every fresh manager
        // starts at generation 1, so once the first test sets `last_generation = 1`,
        // no later test mismatches and the singleton leaks the prior test's
        // composing / next-word state (e.g. rawInput "ab" → next test sees "aba",
        // or stray next-word effects). Bump to a strictly
        // increasing per-test generation so each test's first engine request forces
        // the full reset. Bump count is bounded by tests-per-process (trivial).
        Self.generationSeed += 1
        for _ in 0 ..< Self.generationSeed {
            manager.bumpGeneration()
        }
    }

    override func tearDown() {
        manager = nil
        spy = nil
        super.tearDown()
    }

    // MARK: - Initial State

    func testFlickCaretEditsInsidePreedit() {
        manager.startComposing(with: "ka")
        spy.effects.removeAll()
        XCTAssertTrue(manager.moveCaret(.left))
        XCTAssertEqual(spy.effects, [.updatePreedit("ka", caret: 1), .refreshCandidates])
        XCTAssertEqual(manager.rawCaretBytes, 1)
        XCTAssertFalse(manager.isCaretAtEnd)
        manager.appendCharacter("h")
        XCTAssertEqual(manager.rawInput, "kha")
        XCTAssertEqual(manager.rawCaretBytes, 2)
        XCTAssertFalse(manager.isCaretAtEnd)
        manager.deleteBackward()
        XCTAssertEqual(manager.rawInput, "ka")
        XCTAssertEqual(manager.rawCaretBytes, 1)
    }

    func testEditBeforeSuffix_splitsATonedPreeditAndUndoesIt() {
        manager.startComposing(with: "tho2ang5")
        spy.effects.removeAll()
        XCTAssertTrue(manager.editBoundaryBeforeSuffix("ang5", remove: false))
        XCTAssertEqual(manager.rawInput, "tho2-ang5")
        XCTAssertTrue(manager.isCaretAtEnd)
        XCTAssertEqual(spy.effects, [.updatePreedit(manager.composingText), .refreshCandidates])

        manager.appendCharacter("a")
        XCTAssertEqual(manager.rawInput, "tho2-ang5a", "the caret is back at the end")
        manager.deleteBackward()
        spy.effects.removeAll()

        XCTAssertTrue(manager.editBoundaryBeforeSuffix("ang5", remove: true))
        XCTAssertEqual(manager.rawInput, "tho2ang5")
        XCTAssertTrue(manager.isCaretAtEnd)
        XCTAssertEqual(spy.effects, [.updatePreedit(manager.composingText), .refreshCandidates])
    }

    // INVARIANT_COMPOSING_CARET_SCOPED_CANDIDATES (behavioral-invariants.md §67)
    func testMoveCaret_leftAtZeroWithNailedSegment_unnailsForwardsNextWordContextAndSyncsCaret() {
        RustEngineBridge.install()
        var context = Taigi_Engine_NextWordContext()
        context.generation = 910_000 + Self.generationSeed
        context.nowMs = 1_000_000
        var contextReads = 0
        manager.nextWordContext = {
            contextReads += 1
            return context
        }

        manager.startComposing(with: "guabeh")
        let guaPick = RustEngineBridge.ContinuousPick(
            script: .lead,
            roman: "guá",
            canonicalText: "我",
            associationTl: "guá",
            hanji: "我",
            consumedBytes: UInt32("gua".utf8.count),
            syllableCount: 1,
        )
        XCTAssertEqual(manager.commitContinuous(guaPick), .nailed)
        XCTAssertEqual(manager.rawInput, "beh")
        XCTAssertTrue(manager.isCaretAtEnd)

        XCTAssertTrue(manager.moveCaret(.start))
        XCTAssertEqual(manager.rawCaretBytes, 0)
        XCTAssertFalse(manager.isCaretAtEnd)

        spy.effects.removeAll()
        let readsBeforeUnnail = contextReads
        XCTAssertTrue(manager.moveCaret(.left))
        XCTAssertGreaterThan(contextReads, readsBeforeUnnail, "moveCaret must forward nextWordContext for un-nail")
        XCTAssertEqual(manager.rawInput, "guabeh")
        XCTAssertEqual(manager.rawCaretBytes, 3)
        XCTAssertFalse(manager.isCaretAtEnd)
        XCTAssertTrue(spy.effects.contains(.refreshCandidates))
        XCTAssertTrue(spy.effects.contains { effect in
            if case .nextWordDecided = effect {
                return true
            }
            return false
        })
    }

    // INVARIANT_COMPOSING_CARET_SCOPED_CANDIDATES (behavioral-invariants.md §67)
    func testCommitContinuous_staleListingTokenAfterCaretMove_isIgnored() throws {
        RustEngineBridge.install()
        manager.startComposing(with: "guabeh")
        let guaPick = RustEngineBridge.ContinuousPick(
            script: .lead,
            roman: "guá",
            canonicalText: "我",
            associationTl: "guá",
            hanji: "我",
            consumedBytes: UInt32("gua".utf8.count),
            syllableCount: 1,
        )
        XCTAssertEqual(manager.commitContinuous(guaPick), .nailed)
        XCTAssertEqual(manager.rawInput, "beh")

        let tailCandidates = manager.fetchContinuousCandidates()
        let beh = try XCTUnwrap(tailCandidates.first { $0.hanji == "欲" && $0.consumedSpanEnd == 3 })
        let suggestion = try XCTUnwrap(TaigiAutocompleteService().buildContinuousSuggestions(from: [beh]).first)
        let stalePick = try XCTUnwrap(ActionHandler.continuousPick(for: suggestion))
        XCTAssertNotNil(stalePick.listingToken)

        XCTAssertTrue(manager.moveCaret(.start))
        XCTAssertEqual(manager.rawCaretBytes, 0)
        spy.effects.removeAll()

        XCTAssertEqual(manager.commitContinuous(stalePick), .ignored)
        XCTAssertTrue(spy.effects.isEmpty)
        XCTAssertEqual(manager.composingText, "我beh")
        XCTAssertEqual(manager.rawInput, "beh")
        XCTAssertEqual(manager.rawCaretBytes, 0)
    }

    // INVARIANT_COMPOSING_CARET_SCOPED_CANDIDATES (behavioral-invariants.md §67)
    func testMoveCaret_multiStepCoalescesRefreshCandidates() {
        manager.startComposing(with: "taigi")
        spy.effects.removeAll()

        XCTAssertTrue(manager.moveCaret(.left, steps: 3))
        let preeditCount = spy.effects.filter {
            if case .updatePreedit = $0 {
                return true
            }
            return false
        }.count
        let refreshCount = spy.effects.filter { $0 == .refreshCandidates }.count
        XCTAssertEqual(preeditCount, 3)
        XCTAssertEqual(refreshCount, 1)
        XCTAssertEqual(manager.rawCaretBytes, 2)

        XCTAssertTrue(manager.moveCaret(.start))
        spy.effects.removeAll()
        XCTAssertFalse(manager.moveCaret(.left, steps: 2))
        XCTAssertEqual(spy.effects.filter { $0 == .refreshCandidates }.count, 0)
    }

    func testMoveCaret_atTheEdges_reportsNoMove() {
        XCTAssertFalse(manager.moveCaret(.left), "idle")
        manager.startComposing(with: "ka")
        XCTAssertFalse(manager.moveCaret(.right))
        XCTAssertTrue(manager.moveCaret(.start))
        XCTAssertFalse(manager.moveCaret(.left))
        XCTAssertTrue(manager.moveCaret(.end))
    }

    func testInitialState_isIdle() {
        XCTAssertFalse(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "")
        XCTAssertEqual(manager.composingText, "")
        XCTAssertTrue(spy.effects.isEmpty)
    }

    // MARK: - startComposing / appendCharacter

    func testStartComposing_entersComposingAndFiresUpdateThenRefresh() {
        manager.startComposing(with: "a")

        XCTAssertTrue(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "a")
        XCTAssertEqual(spy.effects, [
            .updatePreedit(manager.composingText),
            .refreshCandidates,
        ])
    }

    func testAppendCharacter_whenIdle_startsComposing() {
        manager.appendCharacter("a")

        XCTAssertTrue(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "a")
        XCTAssertEqual(spy.effects, [
            .updatePreedit(manager.composingText),
            .refreshCandidates,
        ])
    }

    func testAppendCharacter_whenComposing_appendsToRawInput() {
        manager.startComposing(with: "a")
        spy.effects.removeAll()

        manager.appendCharacter("b")

        XCTAssertEqual(manager.rawInput, "ab")
        XCTAssertEqual(spy.effects, [
            .updatePreedit(manager.composingText),
            .refreshCandidates,
        ])
    }

    // MARK: - tpsKey

    func testTpsKey_fromIdle_startsComposing() {
        XCTAssertTrue(manager.tpsKey("ㄗ"))

        XCTAssertTrue(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "ㄗ")
    }

    // trace: engine `tps_input_adjust("ㄧ", "ㄗ")` asks ㄗ → ㄐ (palatalization);
    // one op replaces and inserts, so one preedit update.
    func testTpsKey_replacesThePreviousGlyphInOneStep() {
        manager.tpsKey("ㄗ")
        spy.effects.removeAll()

        XCTAssertTrue(manager.tpsKey("ㄧ"))

        XCTAssertEqual(manager.rawInput, "ㄐㄧ")
        XCTAssertEqual(spy.effects, [
            .updatePreedit(manager.composingText),
            .refreshCandidates,
        ])
    }

    // The Space key's signal: a separator the rule refuses answers false and
    // emits nothing, so the caller commits instead.
    func testTpsKey_space_isTakenOnceThenRefused() {
        manager.tpsKey("ㄚ")

        XCTAssertTrue(manager.tpsKey(" "))
        XCTAssertEqual(manager.rawInput, "ㄚ ")

        spy.effects.removeAll()
        XCTAssertFalse(manager.tpsKey(" "))
        XCTAssertEqual(manager.rawInput, "ㄚ ")
        XCTAssertTrue(spy.effects.isEmpty)
    }

    // MARK: - tpsCycle

    // trace: ㄅ after the vowel ㄚ folds to the coda ㆴ (engine auto-correct rule 2);
    // ↻ with ㄅ's ring [ㄅ, ㆴ] wraps ㆴ back to ㄅ, written as typed.
    func testTpsCycle_turnsAnAutoCorrectedGlyphBack() {
        manager.tpsKey("ㄚ")
        manager.tpsKey("ㄅ")
        XCTAssertEqual(manager.rawInput, "ㄚㆴ")
        spy.effects.removeAll()

        manager.tpsCycle([["ㄅ", "ㆴ"]])

        XCTAssertEqual(manager.rawInput, "ㄚㄅ")
        XCTAssertEqual(spy.effects, [
            .updatePreedit(manager.composingText),
            .refreshCandidates,
        ])
    }

    func testTpsCycle_whileIdle_doesNothing() {
        manager.tpsCycle([["ㄅ", "ㆴ"]])

        XCTAssertFalse(manager.isComposing)
        XCTAssertEqual(spy.effects, [])
    }

    // MARK: - appendHyphen

    func testAppendHyphen_behavesAsAppendCharacter() {
        manager.startComposing(with: "a")
        spy.effects.removeAll()

        manager.appendHyphen()

        XCTAssertEqual(manager.rawInput, "a-")
    }

    // MARK: - deleteBackward

    func testDeleteBackward_whenMultipleChars_shortensRaw() {
        manager.startComposing(with: "ab")
        spy.effects.removeAll()

        manager.deleteBackward()

        XCTAssertTrue(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "a")
        XCTAssertEqual(spy.effects, [
            .updatePreedit(manager.composingText),
            .refreshCandidates,
        ])
    }

    func testDeleteBackward_whenSingleChar_exitsWithOrderedEffects() {
        manager.startComposing(with: "a")
        spy.effects.removeAll()

        manager.deleteBackward()

        XCTAssertFalse(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "")
        // v3.5.8 Continuous: the single composing char lives in the PREEDIT,
        // never the document, so deleting it clears the preedit + exits to Idle
        // with NO DeleteBackwardFromDocument (matches engine/composing/tests/
        // continuous_phase.rs::delete_backward_under_continuous_with_empty_state_exits_to_idle).
        XCTAssertEqual(spy.effects, [
            .clearPreeditWithoutCommit,
            .clearCandidates,
        ])
    }

    func testDeleteBackward_whenIdle_isNoop() {
        manager.deleteBackward()

        XCTAssertFalse(manager.isComposing)
        XCTAssertTrue(spy.effects.isEmpty)
    }

    // MARK: - commitComposition

    func testCommitComposition_insertsDerivedTextAndExits() {
        manager.startComposing(with: "hello")
        let derived = manager.composingText
        spy.effects.removeAll()

        manager.commitComposition()

        XCTAssertFalse(manager.isComposing)
        // startComposing composes in Phase::Continuous (R12);
        // `commitComposition` routes through CommitRaw, which under Continuous
        // commits `derived_display(pending)` (matches
        // engine/composing/tests/continuous_phase.rs::commit_raw_under_continuous_commits_derived_display_and_fires_nextword
        // and testCommitRawInput below). With no next-word envelope set the
        // engine drops the commit's next-word handshake
        // (`testCommitComposition_withNextWordContext_runsTheDecision`).
        XCTAssertEqual(spy.effects, [
            .commitTextReplacingPreedit(derived),
            .clearCandidates,
            .resetCandidateContext,
        ])
    }

    /// With the next-word envelope set, the engine applies the commit's
    /// next-word handshake in the same call and the decision takes the
    /// handshake's place, last (roadmap E2). Its generations come from the
    /// process-wide next-word engine, so only the shape is asserted.
    func testCommitComposition_withNextWordContext_runsTheDecision() {
        var context = Taigi_Engine_NextWordContext()
        // A generation no other test uses, so the next-word engine starts clean.
        context.generation = 900_000 + Self.generationSeed
        context.nowMs = 1_000_000
        manager.nextWordContext = { context }
        manager.startComposing(with: "hello")
        let derived = manager.composingText
        spy.effects.removeAll()

        manager.commitComposition()

        XCTAssertEqual(Array(spy.effects.prefix(3)), [
            .commitTextReplacingPreedit(derived),
            .clearCandidates,
            .resetCandidateContext,
        ])
        guard spy.effects.count == 4, case let .nextWordDecided(decided) = spy.effects[3] else {
            return XCTFail("expected the decision last, got \(spy.effects)")
        }
        // trace: Enter's handshake has trigger_prediction on → decide.rs asks
        // for predictions after the word.
        XCTAssertTrue(decided.effects.contains { effect in
            if case .queryPredictions = effect {
                return true
            }
            return false
        })
    }

    func testCommitComposition_whenIdle_isNoop() {
        manager.commitComposition()
        XCTAssertTrue(spy.effects.isEmpty)
    }

    /// A space-bar flick while composing (`ActionHandler.commitCompositionForSpaceFlick`): the
    /// composition is committed as it stands, with no space, and the reset of the mode switch
    /// that follows (`syncSettings()`) finds nothing left to drop.
    // INVARIANT_space_flick_commits_without_space (docs/architecture/behavioral-invariants.md §65)
    func testCommitComposition_thenModeSwitchReset_keepsTheTextWithNoSpace() {
        manager.startComposing(with: "tai")
        let derived = manager.composingText
        spy.effects.removeAll()

        manager.commitComposition()
        manager.reset()

        XCTAssertFalse(manager.isComposing)
        XCTAssertEqual(spy.effects, [
            .commitTextReplacingPreedit(derived),
            .clearCandidates,
            .resetCandidateContext,
        ])
        XCTAssertFalse(derived.hasSuffix(" "))
    }

    // MARK: - commitPreeditThenInsertExternal (emoji / clipboard path)

    // INVARIANT_COMPOSING_EXTERNAL_INSERT_COMMITS_PREEDIT_ATOMICALLY (behavioral-invariants.md §13)
    func testCommitPreeditThenInsertExternal_whenComposing_commitsAtomicallyWithExternalText() {
        // Pins the iOS side of the parity fix with Android
        // `MediaInputManager.sendEmojiKeyPress`. Wrapper must emit a single
        // `.commitTextReplacingPreedit` carrying the derived preedit + the
        // external text — never a bare `.updatePreedit("")` or clear pair.
        manager.startComposing(with: "hello")
        let derived = manager.composingText
        spy.effects.removeAll()

        manager.commitPreeditThenInsertExternal("😀")

        XCTAssertFalse(manager.isComposing)
        // Under Continuous the pending derived + external commit atomically
        // (matches engine/composing/tests/
        // continuous_phase.rs::commit_preedit_then_insert_external_under_continuous_combines_pending_and_external).
        XCTAssertEqual(spy.effects, [
            .commitTextReplacingPreedit(derived + "😀"),
            .clearCandidates,
            .resetCandidateContext,
        ])
    }

    func testCommitPreeditThenInsertExternal_whenIdle_insertsExternalTextOnly() {
        manager.commitPreeditThenInsertExternal("😀")

        XCTAssertFalse(manager.isComposing)
        XCTAssertEqual(spy.effects, [.commitTextReplacingPreedit("😀")])
    }

    func testCommitPreeditThenInsertExternal_withEmptyText_whenComposing_isNoop() {
        manager.startComposing(with: "abc")
        spy.effects.removeAll()

        manager.commitPreeditThenInsertExternal("")

        XCTAssertTrue(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "abc")
        XCTAssertTrue(spy.effects.isEmpty)
    }

    // MARK: - reset

    /// INVARIANT_composing_clear_preedit_does_not_commit — the wrapper must
    /// emit `.clearPreeditWithoutCommit` (never `.commitTextReplacingPreedit`)
    /// on `.reset`, mirroring the Android binding's pre-zero before
    /// `finishComposingText()`. UIKit-side proxy integration is not covered
    /// here — this project has no UI test harness for `UITextDocumentProxy`.
    func testReset_whenComposing_returnsToIdleWithoutInserting() {
        manager.startComposing(with: "abc")
        spy.effects.removeAll()

        manager.reset()

        XCTAssertFalse(manager.isComposing)
        XCTAssertEqual(manager.rawInput, "")
        XCTAssertEqual(manager.composingText, "")
        // Under Continuous, reset exits to Idle with the composing clear pair
        // (engine `composing/tests/continuous_phase.rs`
        // `reset_under_continuous_emits_the_abort_trio`; the third effect is the
        // next-word clear, which does not reach the delegate).
        // The clear-not-commit invariant below is unaffected.
        XCTAssertEqual(spy.effects, [
            .clearPreeditWithoutCommit,
            .clearCandidates,
        ])
        XCTAssertFalse(spy.effects.contains { effect in
            if case .commitTextReplacingPreedit = effect {
                return true
            }
            return false
        })
    }

    /// INVARIANT_composing_reset_when_idle_is_noop — also pinned at the pure
    /// engine layer in `engine/composing/tests/invariants.rs` `invariant_reset_idle_is_noop`.
    func testReset_whenIdle_emitsNoEffects() {
        manager.reset()

        XCTAssertFalse(manager.isComposing)
        XCTAssertTrue(spy.effects.isEmpty)
    }
}
