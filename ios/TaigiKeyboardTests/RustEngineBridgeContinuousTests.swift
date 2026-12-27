import SwiftProtobuf
@testable import TaigiKeyboard
import XCTest

/// v3.5.8 Phase 7A — iOS bridge surface tests for the continuous-input slice.
///
/// Scope: Swift-side decode the engine cannot see — the `candidates` nil
/// branch of `ContinuousFetchResult`, the partial-consume next-word decision,
/// the engine-resolved commit (`earnsAutoSpace`, `ContinuousPick.request`),
/// spacing flags, the bridge-failure flag. Phase transitions, fetch, reset
/// and stale-generation behaviour are
/// engine tests (`engine/composing/tests/continuous_phase.rs`,
/// `dispatch_continuous.rs`, `continuous_commit_resolution.rs`); the
/// manager-level flow is `ComposingManagerContinuousTests`.
final class RustEngineBridgeContinuousTests: XCTestCase {
    override class func setUp() {
        super.setUp()
        RustEngineBridge.install()
    }

    /// Per-test envelope generation. Engine `EngineHandle::handle` resets
    /// state on mismatch BEFORE applying the request, so every test starts
    /// with a clean phase regardless of prior test residue.
    private static var nextEnvelopeGen: UInt64 = 200_000
    private var envelopeGen: UInt64 = 0
    private let settings = StubEngineSettings()
    private let hanjiFirst = StubEngineSettings(isHanjiFirst: true)

    /// The 台 / `tâi` pick over the leading `tai` of the pending buffer.
    private let taiPick = RustEngineBridge.ContinuousPick(
        script: .lead,
        roman: "tâi",
        canonicalText: "台",
        associationTl: "tâi",
        hanji: "台",
        consumedBytes: UInt32("tai".utf8.count),
        syllableCount: 1,
    )

    override func setUp() {
        super.setUp()
        Self.nextEnvelopeGen &+= 1
        envelopeGen = Self.nextEnvelopeGen
    }

    // MARK: - FetchAtPos outside Continuous (nil carrier)

    func testFetchAtPos_FromIdle_CandidatesIsNil() {
        // Phase::Idle → engine returns snapshot without `continuous` carrier.
        let result = RustEngineBridge.composingFetchAtPos(
            settings: settings, generation: envelopeGen,
            nowMs: 0,
        )
        XCTAssertNil(result.candidates, "Idle phase must yield nil candidates (carrier absent)")
        XCTAssertFalse(result.transition.isComposing)
        // Read-only RPC emits no effects.
        XCTAssertTrue(result.transition.effects.isEmpty)
        XCTAssertFalse(
            result.isBridgeFailure,
            "Successful Idle dispatch must not flag as bridge failure (Codex r3216857164)",
        )
    }

    // MARK: - CommitContinuous mid-commit tells NextWord nothing

    func testCommitContinuous_PartialConsume_CarriesNoNextWordDecision() {
        // Multi-syllable buffer; consume only the leading syllable so the
        // engine stays in Continuous (mid-commit branch). A nail teaches
        // NextWord nothing — the final commit's `preceding` carries the
        // segment (behavioral-invariants §40) — so no decision comes back.
        var context = Taigi_Engine_NextWordContext()
        context.generation = envelopeGen
        context.nowMs = 1_000_000
        _ = RustEngineBridge.composingStart(
            "taibak", settings: settings, generation: envelopeGen,
        )
        let commit = RustEngineBridge.composingCommitContinuous(
            taiPick,
            settings: settings,
            generation: envelopeGen,
            nextWordContext: context,
        ).transition
        XCTAssertTrue(commit.isComposing, "Mid-commit must stay in Continuous phase")
        XCTAssertEqual(commit.rawInput, "bak", "Pending tail should remain after mid-commit")
        let hasDecision = commit.effects.contains { effect in
            if case .nextWordDecided = effect {
                return true
            }
            return false
        }
        XCTAssertFalse(
            hasDecision,
            "Mid-commit carries no next-word decision; got \(commit.effects)",
        )
    }

    // MARK: - Spacing flags ride every rendering op

    // INVARIANT_EVERY_COMPOSING_OP_CARRIES_THE_RENDERING_CONFIG (behavioral-invariants.md §54)
    /// The keystroke after a nail re-renders the nailed prefix from the
    /// request's own settings, so every op builds its config from the same
    /// snapshot. Under Hanji-first (`isHanjiFirst`, no both-scripts) the
    /// prefix has no word-boundary space: `台` + `bak` reads `台bak`, never
    /// `台 bak` (desktop #31 / S37).
    func testAppendAfterNail_HanjiFirst_KeepsPrefixUnspaced() {
        _ = RustEngineBridge.composingStart(
            "taibak", settings: hanjiFirst, generation: envelopeGen,
        )
        _ = RustEngineBridge.composingCommitContinuous(
            taiPick,
            settings: hanjiFirst,
            generation: envelopeGen,
        )
        let append = RustEngineBridge.composingAppend(
            "k", settings: hanjiFirst, generation: envelopeGen,
        )
        XCTAssertEqual(append.displayText, "台bakk", "hanji-first Append must not insert a word-boundary space")
        let delete = RustEngineBridge.composingDeleteBackward(
            settings: hanjiFirst, generation: envelopeGen,
        )
        XCTAssertEqual(delete.displayText, "台bak", "hanji-first DeleteBackward must not insert a word-boundary space")
    }

    // INVARIANT_EVERY_COMPOSING_OP_CARRIES_THE_RENDERING_CONFIG (behavioral-invariants.md §54)
    /// The TPS layout with the swap stored OFF: the bridge sends `"tps"` and the stored swap, and
    /// the engine reads the layout as Hanji-first itself — the prefix after a nail stays unspaced.
    func testAppendAfterNail_TpsLayoutSwapStoredOff_KeepsPrefixUnspaced() {
        let tps = StubEngineSettings(inputMode: .tps, isHanjiFirst: false)
        _ = RustEngineBridge.composingStart(
            "taibak", settings: tps, generation: envelopeGen,
        )
        _ = RustEngineBridge.composingCommitContinuous(
            taiPick,
            settings: tps,
            generation: envelopeGen,
        )
        let append = RustEngineBridge.composingAppend(
            "k", settings: tps, generation: envelopeGen,
        )
        XCTAssertEqual(append.displayText, "台bakk", "TPS Append must not insert a word-boundary space")
        let delete = RustEngineBridge.composingDeleteBackward(
            settings: tps, generation: envelopeGen,
        )
        XCTAssertEqual(delete.displayText, "台bak", "TPS DeleteBackward must not insert a word-boundary space")
    }

    private func finalized(
        earnsAutoSpace: Bool,
        swallowsPrecedingAutoSpace: Bool = false,
        prependsLeadingSpace: Bool = false,
        appendsTrailingSpace: Bool = false,
        nextArm: Taigi_Engine_AutoSpaceArmKind = .autoSpaceArmNone,
    ) -> RustEngineBridge.ContinuousCommitOutcome {
        .finalized(
            earnsAutoSpace: earnsAutoSpace,
            swallowsPrecedingAutoSpace: swallowsPrecedingAutoSpace,
            prependsLeadingSpace: prependsLeadingSpace,
            appendsTrailingSpace: appendsTrailingSpace,
            nextArm: nextArm,
        )
    }

    // MARK: - Engine-resolved commits (R5)

    /// The engine writes what the pick resolves to and answers the auto-space
    /// verdict: roman-led TL writes the romanization and earns the space.
    func testCommitContinuous_RomanLedFinalPick_WritesRomanization_EarnsAutoSpace() {
        _ = RustEngineBridge.composingStart("tai", settings: settings, generation: envelopeGen)
        let result = RustEngineBridge.composingCommitContinuous(taiPick, settings: settings, generation: envelopeGen)
        XCTAssertEqual(result.outcome, finalized(earnsAutoSpace: true))
        XCTAssertTrue(result.transition.effects.contains(.commitTextReplacingPreedit("tâi")), "\(result.transition.effects)")
    }

    /// R5 P2 (parity, USER 2026-09-30): on the TPS layout a hanji-less pick writes the Bopomofo
    /// its cell shows (`CandidateMessage.tps_text`), which earns no space. Was: the view-rewritten
    /// `tlNumericToTPS` of the display romanization. Android pins the same row engine-side
    /// (`commit_text.rs` `tps_truth_table`).
    func testCommitContinuous_TpsHanjilessPick_WritesItsBopomofo_EarnsNoSpace() {
        let tps = StubEngineSettings(inputMode: .tps)
        _ = RustEngineBridge.composingStart("tai", settings: tps, generation: envelopeGen)
        let hanjiless = RustEngineBridge.ContinuousPick(
            script: .lead,
            roman: "tâi",
            canonicalText: "tâi",
            associationTl: "tâi",
            hanji: nil,
            consumedBytes: UInt32("tai".utf8.count),
            syllableCount: 1,
        )
        let result = RustEngineBridge.composingCommitContinuous(hanjiless, settings: tps, generation: envelopeGen)
        // trace: tâi → tai5 → ㄉㄞˊ (tone 5 = ˊ).
        let bopomofo = "ㄉㄞˊ"
        XCTAssertEqual(result.outcome, finalized(earnsAutoSpace: false))
        XCTAssertTrue(result.transition.effects.contains(.commitTextReplacingPreedit(bopomofo)), "\(result.transition.effects)")
    }

    // MARK: - CommitRaw answers the engine's auto-space verdict

    /// trace: `finalized_composition_resolution` — "li2" writes "lí",
    /// romanization off the TPS layout → earns; "li2-" ends in a hyphen →
    /// none; the TPS layout writes Bopomofo → none; Idle writes nothing →
    /// ignored. Mirrors engine `continuous_phase.rs`
    /// `commit_raw_answers_the_auto_space_verdict_of_what_it_wrote`.
    func testCommitRaw_AnswersTheEngineAutoSpaceVerdict() {
        func commitRaw(_ raw: String, _ settings: StubEngineSettings) -> RustEngineBridge.ContinuousCommitOutcome {
            _ = RustEngineBridge.composingStart(raw, settings: settings, generation: envelopeGen)
            return RustEngineBridge.composingCommitRaw(settings: settings, generation: envelopeGen).outcome
        }
        XCTAssertEqual(commitRaw("li2", settings), finalized(earnsAutoSpace: true))
        XCTAssertEqual(commitRaw("li2-", settings), finalized(earnsAutoSpace: false))
        XCTAssertEqual(commitRaw("ㄌㄧˋ", StubEngineSettings(inputMode: .tps)), finalized(earnsAutoSpace: false))
        XCTAssertEqual(
            RustEngineBridge.composingCommitRaw(settings: settings, generation: envelopeGen).outcome,
            .ignored,
            "Idle: nothing written",
        )
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    func testLeadingHyphen_ReportsSwallowAcrossModesAndSyllableSeparators() {
        let autoSettings = StubEngineSettings(isAutoSpaceEnabled: true)
        let hostSpace = RustEngineBridge.HostCursorContext.available(
            caretMatchesArm: true,
            charBefore: " ",
            charAfter: "",
        )
        func armSpace(_ s: StubEngineSettings) {
            _ = RustEngineBridge.composingStart("gua", settings: s, generation: envelopeGen)
            _ = RustEngineBridge.composingCommitRaw(settings: s, generation: envelopeGen)
        }
        func commitRaw(_ raw: String, _ s: StubEngineSettings) -> RustEngineBridge.ContinuousCommitOutcome {
            armSpace(s)
            _ = RustEngineBridge.composingStart(raw, settings: s, generation: envelopeGen)
            return RustEngineBridge.composingCommitRaw(
                settings: s,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ).outcome
        }

        // Phase 5 removes the legacy `host_cursor: nil` fallback: unverified commits never swallow.
        armSpace(autoSettings)
        _ = RustEngineBridge.composingStart("--ah", settings: autoSettings, generation: envelopeGen)
        XCTAssertEqual(
            RustEngineBridge.composingCommitRaw(settings: autoSettings, generation: envelopeGen).outcome,
            finalized(earnsAutoSpace: true, swallowsPrecedingAutoSpace: false, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace),
        )

        XCTAssertEqual(
            commitRaw("--ah", autoSettings),
            finalized(earnsAutoSpace: true, swallowsPrecedingAutoSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace),
        )
        XCTAssertEqual(commitRaw("-", autoSettings), finalized(earnsAutoSpace: false, swallowsPrecedingAutoSpace: true))

        // SyllableSeparator.space keeps space for `·ah` candidate, while `--ah` raw still swallows.
        let spaceSep = StubEngineSettings(syllableSeparator: .space, isAutoSpaceEnabled: true)
        armSpace(spaceSep)
        _ = RustEngineBridge.composingStart("--ah", settings: spaceSep, generation: envelopeGen)
        let dotAhPick = RustEngineBridge.ContinuousPick(
            script: .lead,
            roman: "·ah",
            canonicalText: "·ah",
            associationTl: "--ah",
            hanji: "仔",
            consumedBytes: UInt32("--ah".utf8.count),
            syllableCount: 1,
        )
        XCTAssertEqual(
            RustEngineBridge.composingCommitContinuous(
                dotAhPick,
                settings: spaceSep,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ).outcome,
            finalized(earnsAutoSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace),
        )
        XCTAssertEqual(
            commitRaw("--ah", spaceSep),
            finalized(earnsAutoSpace: true, swallowsPrecedingAutoSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace),
        )

        // SyllableSeparator.noSeparator / .space keep space for `·ah` candidate, while `--ah` raw still swallows.
        let noSep = StubEngineSettings(syllableSeparator: .noSeparator, isAutoSpaceEnabled: true)
        armSpace(noSep)
        _ = RustEngineBridge.composingStart("--ah", settings: noSep, generation: envelopeGen)
        XCTAssertEqual(
            RustEngineBridge.composingCommitContinuous(
                dotAhPick,
                settings: noSep,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ).outcome,
            finalized(earnsAutoSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace),
        )
        XCTAssertEqual(
            commitRaw("--ah", noSep),
            finalized(earnsAutoSpace: true, swallowsPrecedingAutoSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace),
        )

        // Untyped-hyphen pick: `ah` picking `--ah` swallows preceding space.
        armSpace(autoSettings)
        _ = RustEngineBridge.composingStart("ah", settings: autoSettings, generation: envelopeGen)
        let untypedAhPick = RustEngineBridge.ContinuousPick(
            script: .lead,
            roman: "--ah",
            canonicalText: "--ah",
            associationTl: "--ah",
            hanji: nil,
            consumedBytes: UInt32("ah".utf8.count),
            syllableCount: 1,
        )
        XCTAssertEqual(
            RustEngineBridge.composingCommitContinuous(
                untypedAhPick,
                settings: autoSettings,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ).outcome,
            finalized(earnsAutoSpace: true, swallowsPrecedingAutoSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace),
        )

        // NextWord prediction tap swallows when armed + verified and committed text starts with `-`.
        armSpace(autoSettings)
        XCTAssertEqual(
            RustEngineBridge.composingCommitPrediction(
                RustEngineBridge.PredictionPick(script: .lead, roman: "--ah", hanji: "", canonicalTl: "--ah", canonicalText: "--ah"),
                settings: autoSettings,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ),
            RustEngineBridge.PredictionCommit(
                text: "--ah",
                earnsAutoSpace: true,
                swallowsPrecedingAutoSpace: true,
                appendsTrailingSpace: true,
                nextArm: .autoSpaceArmRomanSpace,
            ),
        )
        let hanjiFirstAuto = StubEngineSettings(isHanjiFirst: true, isAutoSpaceEnabled: true)
        armSpace(hanjiFirstAuto)
        XCTAssertEqual(
            RustEngineBridge.composingCommitPrediction(
                RustEngineBridge.PredictionPick(script: .lead, roman: "--tńg-khì", hanji: "--轉-去", canonicalTl: "tńg-khì", canonicalText: "轉去"),
                settings: hanjiFirstAuto,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ),
            RustEngineBridge.PredictionCommit(text: "--轉-去", earnsAutoSpace: false, swallowsPrecedingAutoSpace: true),
        )
        armSpace(autoSettings)
        XCTAssertEqual(
            RustEngineBridge.composingCommitPrediction(
                RustEngineBridge.PredictionPick(script: .lead, roman: "tâi-gí", hanji: "台語", canonicalTl: "tâi-gí", canonicalText: "台語"),
                settings: autoSettings,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ),
            RustEngineBridge.PredictionCommit(
                text: "tâi-gí",
                earnsAutoSpace: true,
                swallowsPrecedingAutoSpace: false,
                appendsTrailingSpace: true,
                nextArm: .autoSpaceArmRomanSpace,
            ),
        )
        armSpace(autoSettings)
        XCTAssertEqual(
            RustEngineBridge.composingCommitPrediction(
                RustEngineBridge.PredictionPick(script: .lead, roman: "·ah", hanji: "", canonicalTl: "--ah", canonicalText: "·ah"),
                settings: autoSettings,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ),
            RustEngineBridge.PredictionCommit(
                text: "·ah",
                earnsAutoSpace: true,
                swallowsPrecedingAutoSpace: false,
                appendsTrailingSpace: true,
                nextArm: .autoSpaceArmRomanSpace,
            ),
        )

        // TPS: D5 exempts TPS from auto-space, so neither standalone `-` nor `·ah` -> `˙ㄚㆷ` swallows.
        let tps = StubEngineSettings(inputMode: .tps, isAutoSpaceEnabled: true)
        XCTAssertEqual(commitRaw("-", tps), finalized(earnsAutoSpace: false, swallowsPrecedingAutoSpace: false))
        armSpace(tps)
        _ = RustEngineBridge.composingStart("--ah", settings: tps, generation: envelopeGen)
        let tpsDotAhPick = RustEngineBridge.ContinuousPick(
            script: .lead,
            roman: "--ah",
            canonicalText: "--ah",
            associationTl: "--ah",
            hanji: nil,
            consumedBytes: UInt32("--ah".utf8.count),
            syllableCount: 1,
        )
        XCTAssertEqual(
            RustEngineBridge.composingCommitContinuous(
                tpsDotAhPick,
                settings: tps,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ).outcome,
            finalized(earnsAutoSpace: false),
        )

        // Partial nail swallows ONCE on final commit (nail returns `.nailed`).
        armSpace(autoSettings)
        _ = RustEngineBridge.composingStart("--tngkhi", settings: autoSettings, generation: envelopeGen)
        let nailPick = RustEngineBridge.ContinuousPick(
            script: .lead,
            roman: "--tńg",
            canonicalText: "轉",
            associationTl: "--tńg",
            hanji: "轉",
            consumedBytes: UInt32("--tng".utf8.count),
            syllableCount: 1,
        )
        XCTAssertEqual(
            RustEngineBridge.composingCommitContinuous(
                nailPick,
                settings: autoSettings,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ).outcome,
            .nailed,
        )
        let tailPick = RustEngineBridge.ContinuousPick(
            script: .lead,
            roman: "khì",
            canonicalText: "去",
            associationTl: "khì",
            hanji: "去",
            consumedBytes: UInt32("khi".utf8.count),
            syllableCount: 1,
        )
        XCTAssertEqual(
            RustEngineBridge.composingCommitContinuous(
                tailPick,
                settings: autoSettings,
                generation: envelopeGen,
                hostCursor: hostSpace,
            ).outcome,
            finalized(earnsAutoSpace: true, swallowsPrecedingAutoSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace),
        )
    }

    // MARK: - Auto-space revamp ops 47–49 & HostCursorContext round-trip

    func testAutoSpaceRevamp_commitAndIdleOpsThroughFfi() {
        let onNoHanLo = StubEngineSettings(
            isHanjiFirst: false,
            isAutoSpaceEnabled: true,
            isHanLoAutoSpaceEnabled: false,
            isHanLoInWordHyphenEnabled: false,
        )
        let onHanLoSpace = StubEngineSettings(
            isHanjiFirst: true,
            isAutoSpaceEnabled: true,
            isHanLoAutoSpaceEnabled: true,
            isHanLoInWordHyphenEnabled: false,
        )
        let onHanLoHyphen = StubEngineSettings(
            isHanjiFirst: true,
            isAutoSpaceEnabled: true,
            isHanLoAutoSpaceEnabled: true,
            isHanLoInWordHyphenEnabled: true,
        )

        // 1. Roman commit appends trailing space and arms RomanSpace; char_after suppresses trailing.
        _ = RustEngineBridge.composingStart("gua", settings: onNoHanLo, generation: envelopeGen)
        let guaPick = RustEngineBridge.ContinuousPick(
            script: .roman,
            roman: "guá",
            canonicalText: "我",
            associationTl: "guá",
            hanji: "我",
            consumedBytes: UInt32("gua".utf8.count),
            syllableCount: 1,
        )
        let first = RustEngineBridge.composingCommitContinuous(
            guaPick,
            settings: onNoHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "", charAfter: ""),
        )
        XCTAssertEqual(first.outcome, finalized(earnsAutoSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace))

        // 2. Idle bare Space swallows armed space; verified user space (caretMatchesArm=false) does not.
        let declined = RustEngineBridge.composingResolveIdleKey(
            text: " ",
            isBareSpace: true,
            isExternalText: false,
            settings: onNoHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: " ", charAfter: ""),
        )
        XCTAssertEqual(declined.action, .idleAutoSpaceNone)

        // Re-arm and swap attaching punctuation.
        _ = RustEngineBridge.composingStart("gua", settings: onNoHanLo, generation: envelopeGen)
        _ = RustEngineBridge.composingCommitContinuous(
            guaPick,
            settings: onNoHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "", charAfter: ""),
        )
        let swap = RustEngineBridge.composingResolveIdleKey(
            text: ",",
            isBareSpace: false,
            isExternalText: false,
            settings: onNoHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: true, charBefore: " ", charAfter: ""),
        )
        XCTAssertEqual(swap.action, .idleAutoSpaceSwapPrecedingSpaceWithText)
        XCTAssertEqual(swap.replacementText, ", ")
        XCTAssertEqual(swap.nextArm, .autoSpaceArmBracketSpace)

        // 3. char_after == "," or NBSP suppresses trailing space.
        _ = RustEngineBridge.composingStart("gua", settings: onNoHanLo, generation: envelopeGen)
        let suppressed = RustEngineBridge.composingCommitContinuous(
            guaPick,
            settings: onNoHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "", charAfter: "\u{00A0}"),
        )
        XCTAssertEqual(suppressed.outcome, finalized(earnsAutoSpace: true, appendsTrailingSpace: false, nextArm: .autoSpaceArmNone))

        // 4. (ON, ON, OFF) vs (ON, ON, ON) Han-Lo in-word formatting for `啥mih`.
        let siannhmihPick = RustEngineBridge.ContinuousPick(
            script: .hanji,
            roman: "siánn-mih",
            canonicalText: "啥mih",
            associationTl: "siánn-mih",
            hanji: "啥mih",
            consumedBytes: UInt32("siannhmih".utf8.count),
            syllableCount: 2,
        )
        _ = RustEngineBridge.composingStart("siannhmih", settings: onHanLoSpace, generation: envelopeGen)
        let spaced = RustEngineBridge.composingCommitContinuous(
            siannhmihPick,
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "", charAfter: ""),
        )
        XCTAssertTrue(spaced.transition.effects.contains(.commitTextReplacingPreedit("啥 mih")), "\(spaced.transition.effects)")

        _ = RustEngineBridge.composingStart("siannhmih", settings: onHanLoHyphen, generation: envelopeGen)
        let hyphenated = RustEngineBridge.composingCommitContinuous(
            siannhmihPick,
            settings: onHanLoHyphen,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "", charAfter: ""),
        )
        XCTAssertTrue(hyphenated.transition.effects.contains(.commitTextReplacingPreedit("啥-mih")), "\(hyphenated.transition.effects)")

        // 5. D13 English prepend after Hanji (`我|` + "h" → " h"), then RecordExternalCommit + DisarmAutoSpace.
        let enPrepend = RustEngineBridge.composingResolveIdleKey(
            text: "h",
            isBareSpace: false,
            isExternalText: true,
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "我", charAfter: ""),
        )
        XCTAssertEqual(enPrepend.action, .idleAutoSpacePrependLeadingSpaceToText)
        XCTAssertEqual(enPrepend.replacementText, " h")

        RustEngineBridge.composingRecordExternalCommit("我", settings: onHanLoSpace, generation: envelopeGen)
        RustEngineBridge.composingDisarmAutoSpace(generation: envelopeGen)
        let afterDisarm = RustEngineBridge.composingResolveIdleKey(
            text: "h",
            isBareSpace: false,
            isExternalText: true,
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .unavailable,
        )
        XCTAssertEqual(afterDisarm.action, .idleAutoSpaceNone)

        // 5b. Idle digit and non-TL Latin letter prepend after Hanji, exempt under Han-Lo OFF and TPS.
        for text in ["1", "q"] {
            let res = RustEngineBridge.composingResolveIdleKey(
                text: text,
                isBareSpace: false,
                isExternalText: true,
                settings: onHanLoSpace,
                generation: envelopeGen,
                hostCursor: .available(caretMatchesArm: false, charBefore: "我", charAfter: ""),
            )
            XCTAssertEqual(res.action, .idleAutoSpacePrependLeadingSpaceToText, text)
            XCTAssertEqual(res.replacementText, " \(text)", text)
            XCTAssertEqual(res.nextArm, .autoSpaceArmNone, text)

            let offRes = RustEngineBridge.composingResolveIdleKey(
                text: text,
                isBareSpace: false,
                isExternalText: true,
                settings: onNoHanLo,
                generation: envelopeGen,
                hostCursor: .available(caretMatchesArm: false, charBefore: "我", charAfter: ""),
            )
            XCTAssertEqual(offRes.action, .idleAutoSpaceNone, "Han-Lo OFF \(text)")
        }
        let tpsIdle = StubEngineSettings(
            inputMode: .tps,
            isHanjiFirst: true,
            isAutoSpaceEnabled: true,
            isHanLoAutoSpaceEnabled: true,
            isHanLoInWordHyphenEnabled: true,
        )
        let tpsDigit = RustEngineBridge.composingResolveIdleKey(
            text: "1",
            isBareSpace: false,
            isExternalText: true,
            settings: tpsIdle,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "我", charAfter: ""),
        )
        XCTAssertEqual(tpsDigit.action, .idleAutoSpaceNone)

        // 5c. Symmetric alphanumeric cursor look-around across commits, predictions, and idle keys.
        let khooPick = RustEngineBridge.ContinuousPick(
            script: .hanji,
            roman: "khoo",
            canonicalText: "箍",
            associationTl: "khoo",
            hanji: "箍",
            consumedBytes: UInt32("khoo".utf8.count),
            syllableCount: 1,
        )
        _ = RustEngineBridge.composingStart("khoo", settings: onHanLoSpace, generation: envelopeGen)
        let afterDigit = RustEngineBridge.composingCommitContinuous(
            khooPick,
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(afterDigit.outcome, finalized(earnsAutoSpace: false, prependsLeadingSpace: true, nextArm: .autoSpaceArmBareHanji))

        let oneOneZeroPick = RustEngineBridge.ContinuousPick(
            script: .hanji,
            roman: "it-it-khòng",
            canonicalText: "110",
            associationTl: "it-it-khòng",
            hanji: "110",
            consumedBytes: UInt32("ititkhong".utf8.count),
            syllableCount: 3,
        )
        _ = RustEngineBridge.composingStart("ititkhong", settings: onHanLoSpace, generation: envelopeGen)
        let digitAfterHanji = RustEngineBridge.composingCommitContinuous(
            oneOneZeroPick,
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "我", charAfter: ""),
        )
        XCTAssertEqual(digitAfterHanji.outcome, finalized(earnsAutoSpace: false, prependsLeadingSpace: true, nextArm: .autoSpaceArmNone))

        _ = RustEngineBridge.composingStart("gua", settings: onHanLoSpace, generation: envelopeGen)
        let romanAfterDigit = RustEngineBridge.composingCommitContinuous(
            guaPick,
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(romanAfterDigit.outcome, finalized(earnsAutoSpace: true, prependsLeadingSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace))

        _ = RustEngineBridge.composingStart("gua", settings: onNoHanLo, generation: envelopeGen)
        let romanAfterDigitNoHanLo = RustEngineBridge.composingCommitContinuous(
            guaPick,
            settings: onNoHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(romanAfterDigitNoHanLo.outcome, finalized(earnsAutoSpace: true, prependsLeadingSpace: true, appendsTrailingSpace: true, nextArm: .autoSpaceArmRomanSpace))

        let allOff = StubEngineSettings(
            isHanjiFirst: true,
            isAutoSpaceEnabled: false,
            isHanLoAutoSpaceEnabled: false,
            isHanLoInWordHyphenEnabled: false,
        )
        _ = RustEngineBridge.composingStart("gua", settings: allOff, generation: envelopeGen)
        let romanAfterDigitAllOff = RustEngineBridge.composingCommitContinuous(
            guaPick,
            settings: allOff,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(romanAfterDigitAllOff.outcome, finalized(earnsAutoSpace: true, prependsLeadingSpace: false))

        let romanPredAfterDigitNoHanLo = RustEngineBridge.composingCommitPrediction(
            RustEngineBridge.PredictionPick(script: .roman, roman: "guá", hanji: "我", canonicalTl: "guá", canonicalText: "我"),
            settings: onNoHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(romanPredAfterDigitNoHanLo?.prependsLeadingSpace, true)
        XCTAssertEqual(romanPredAfterDigitNoHanLo?.appendsTrailingSpace, true)
        XCTAssertEqual(romanPredAfterDigitNoHanLo?.nextArm, .autoSpaceArmRomanSpace)

        _ = RustEngineBridge.composingStart("khoo", settings: onHanLoSpace, generation: envelopeGen)
        let fullWidthBefore = RustEngineBridge.composingCommitContinuous(
            khooPick,
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "５", charAfter: ""),
        )
        XCTAssertEqual(fullWidthBefore.outcome, finalized(earnsAutoSpace: false, prependsLeadingSpace: false, nextArm: .autoSpaceArmBareHanji))

        _ = RustEngineBridge.composingStart("khoo", settings: onNoHanLo, generation: envelopeGen)
        let offAfterDigit = RustEngineBridge.composingCommitContinuous(
            khooPick,
            settings: onNoHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(offAfterDigit.outcome, finalized(earnsAutoSpace: false, prependsLeadingSpace: false))

        let tpsHanLo = StubEngineSettings(
            inputMode: .tps,
            isHanjiFirst: true,
            isAutoSpaceEnabled: true,
            isHanLoAutoSpaceEnabled: true,
            isHanLoInWordHyphenEnabled: false,
        )
        _ = RustEngineBridge.composingStart("khoo", settings: tpsHanLo, generation: envelopeGen)
        let tpsAfterDigit = RustEngineBridge.composingCommitContinuous(
            khooPick,
            settings: tpsHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(tpsAfterDigit.outcome, finalized(earnsAutoSpace: false, prependsLeadingSpace: false))

        _ = RustEngineBridge.composingStart("gua", settings: tpsHanLo, generation: envelopeGen)
        let tpsRomanAfterDigit = RustEngineBridge.composingCommitContinuous(
            guaPick,
            settings: tpsHanLo,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(tpsRomanAfterDigit.outcome, finalized(earnsAutoSpace: true, prependsLeadingSpace: false))

        let predAfterDigit = RustEngineBridge.composingCommitPrediction(
            RustEngineBridge.PredictionPick(script: .hanji, roman: "khoo", hanji: "箍", canonicalTl: "khoo", canonicalText: "箍"),
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(predAfterDigit?.prependsLeadingSpace, true)
        XCTAssertEqual(predAfterDigit?.appendsTrailingSpace, false)
        XCTAssertEqual(predAfterDigit?.nextArm, .autoSpaceArmBareHanji)

        let idleHanjiAfterDigit = RustEngineBridge.composingResolveIdleKey(
            text: "箍",
            isBareSpace: false,
            isExternalText: true,
            settings: onHanLoSpace,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: false, charBefore: "0", charAfter: ""),
        )
        XCTAssertEqual(idleHanjiAfterDigit.action, .idleAutoSpacePrependLeadingSpaceToText)
        XCTAssertEqual(idleHanjiAfterDigit.replacementText, " 箍")
        XCTAssertEqual(idleHanjiAfterDigit.nextArm, .autoSpaceArmBareHanji)

        // 6. TPS mode is fully exempt from Han-Lo spacing & hyphenation.
        let tpsAllOn = StubEngineSettings(
            inputMode: .tps,
            isHanjiFirst: true,
            isAutoSpaceEnabled: true,
            isHanLoAutoSpaceEnabled: true,
            isHanLoInWordHyphenEnabled: true,
        )
        _ = RustEngineBridge.composingStart("siannhmih", settings: tpsAllOn, generation: envelopeGen)
        let tpsRes = RustEngineBridge.composingCommitContinuous(
            siannhmihPick,
            settings: tpsAllOn,
            generation: envelopeGen,
            hostCursor: .available(caretMatchesArm: true, charBefore: " ", charAfter: ""),
        )
        XCTAssertTrue(tpsRes.transition.effects.contains(.commitTextReplacingPreedit("啥mih")), "\(tpsRes.transition.effects)")
        // Legacy `earnsAutoSpace` reflects `ends_in_romanization("啥mih")`; TPS suppresses
        // `swallows`/`prepends`/`appends` and clears `nextArm` in `auto_space.rs`.
        XCTAssertEqual(tpsRes.outcome, finalized(earnsAutoSpace: true))
    }

    // MARK: - Dictionary toggles

    /// The fetch's config carries the toggles from `settings` and the engine
    /// filters by them; the user's custom dictionary is left out so only `dictionary.bin`
    /// rows carry hanji. Mirrors engine `golden_fetch_at_pos.rs`
    /// `fetch_at_pos_filters_by_the_config_dictionary_sources` and desktop-core
    /// `engine_roundtrip.rs` `all_sources_off_fetches_no_candidates`.
    // INVARIANT_DICTIONARIES_ALL_OFF_OFFERS_NO_DICTIONARY_CANDIDATES (behavioral-invariants.md §57)
    func testFetchAtPos_EveryDictionaryOff_OffersNoDictionaryCandidates() {
        var allOff = settings
        allOff.isMoeDictEnabled = false
        allOff.isNewwordDictEnabled = false
        allOff.isITaigiDictEnabled = false
        allOff.isTaiwanPlantDictEnabled = false
        allOff.isTaiHuaDictEnabled = false
        allOff.isTaiwanJapanDictEnabled = false
        allOff.isKunggeDictEnabled = false
        allOff.isSttiDictEnabled = false
        allOff.isKhpooDictEnabled = false
        allOff.isVariantEnabled = false
        allOff.isKhiinEnabled = false
        allOff.isLkkDictEnabled = false
        allOff.isDevDictEnabled = false

        XCTAssertFalse(fetchedHanji("taigi", settings: settings).isEmpty, "the default toggles offer dictionary hanji")
        // Draw from the shared counter so the next test's `setUp` still gets
        // an unused generation (and the engine resets for it).
        Self.nextEnvelopeGen &+= 1
        envelopeGen = Self.nextEnvelopeGen
        XCTAssertEqual(fetchedHanji("taigi", settings: allOff), [])
    }

    private func fetchedHanji(_ raw: String, settings: StubEngineSettings) -> [String] {
        var settings = settings
        settings.isCustomDictEnabled = false
        _ = RustEngineBridge.composingStart(raw, settings: settings, generation: envelopeGen)
        let result = RustEngineBridge.composingFetchAtPos(
            settings: settings, generation: envelopeGen,
            nowMs: 0,
        )
        return (result.candidates ?? []).compactMap(\.hanji)
    }

    // MARK: - isBridgeFailure flag

    /// Static `.noop` is the only producer of `isBridgeFailure == true`.
    /// Pins the invariant that a successful round-trip — including an
    /// Idle snapshot — never appears as the static `.noop`. Caller code
    /// in `ComposingManager.fetchContinuousCandidates` relies on this
    /// to distinguish FFI failure from engine reset. Codex PR #265
    /// r3216857164.
    func testNoopStatic_IsFlaggedAsBridgeFailure() {
        XCTAssertTrue(
            RustEngineBridge.ContinuousFetchResult.noop.isBridgeFailure,
            "ContinuousFetchResult.noop must signal bridge failure — the static is " +
                "synthesized only when composingProtoRoundtrip fails",
        )
        XCTAssertNil(RustEngineBridge.ContinuousFetchResult.noop.candidates)
        XCTAssertEqual(
            RustEngineBridge.ContinuousFetchResult.noop.transition,
            RustEngineBridge.ComposingTransition.noop,
        )
    }
}
