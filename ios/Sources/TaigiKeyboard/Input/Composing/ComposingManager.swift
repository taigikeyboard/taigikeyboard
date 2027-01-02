// iOS composing manager — thin wrapper between the Rust composing engine and KeyboardKit / SwiftUI.
// Engine state (phase / rawInput) lives in Rust; this only mirrors it and dispatches effects.

import Foundation
import Observation

/// Minimal write-only view of the composing-context state that the keyboard
/// extension needs updated when composing starts/stops. KeyboardKit's
/// `KeyboardContext` conforms via `KeyboardContext+Composing` so this
/// wrapper stays Foundation-only.
protocol ComposingContextSink: AnyObject {
    var isComposingText: Bool { get set }
}

/// iOS platform wrapper around the Rust shared-core composing engine
/// (`engine/composing` crate, accessed through
/// `RustEngineBridge.composing*` methods).
///
/// Engine state (phase + raw input) lives inside
/// the Rust singleton `EngineHandle`; this wrapper:
/// - mirrors the latest response into Observation-tracked properties for SwiftUI,
/// - dispatches the bridge-emitted `Effect[]` through `ComposingDelegate`
///   in proto-list order,
/// - notifies the `ComposingContextSink` once state is settled.
///
/// Lifecycle: `currentGeneration` ticks once per real input-context
/// change (per plan §4.2 + Codex P1.4). The bridge passes it on every call;
/// the engine compares against last-seen and silently drops state on
/// mismatch.
@Observable
public class ComposingManager: ComposingStateProvider, ContinuousCandidateFetcher {
    // MARK: - Observable Mirror

    public private(set) var isComposing: Bool = false
    public private(set) var composingText: String = ""
    public private(set) var rawInput: String = ""
    public private(set) var rawCaretBytes: Int = 0

    public var isCaretAtEnd: Bool {
        rawCaretBytes == rawInput.utf8.count
    }

    // MARK: - Lifecycle Generation

    /// Bumped by `KeyboardViewController` lifecycle hooks (commit 11) when
    /// a real input-context change is detected. Engine-side generation
    /// mismatch then drops state silently before applying the next request.
    @ObservationIgnored
    private(set) var currentGeneration: UInt64 = 1

    /// `true` while the platform is dispatching effects from a self-driven
    /// commit. Suppresses redundant generation bumps from `textWillChange`
    /// firing on candidate taps / self-commits. Platform suppression flag —
    /// not view state — so excluded from the observation graph.
    @ObservationIgnored
    public internal(set) var selfCommitInProgress: Bool = false

    // MARK: - Collaborators

    @ObservationIgnored
    private weak var contextSink: ComposingContextSink?

    @ObservationIgnored
    weak var delegate: (any ComposingDelegate)?

    /// The next-word envelope (`NextWordController.requestContext`) sent with
    /// every request that can commit, nail or reset, so the engine applies the
    /// composition's next-word handshake in the same call and answers
    /// `.nextWordDecided`. Unset (a preview keyboard, a test), the engine drops
    /// the handshake and nothing is learned.
    @ObservationIgnored
    var nextWordContext: (() -> Taigi_Engine_NextWordContext)?

    private let settingsProvider: EngineSettingsProvider
    private let logger = DebugLogger(category: "ComposingManager")

    // MARK: - Init

    init(settingsProvider: EngineSettingsProvider = SharedSettings.shared) {
        self.settingsProvider = settingsProvider
    }

    func setContextSink(_ sink: ComposingContextSink) {
        contextSink = sink
    }

    /// Called by `KeyboardViewController` lifecycle hooks (per plan §4.2)
    /// when a NEW input context is detected. Subsequent bridge calls carry
    /// the bumped generation; engine drops stale state silently.
    public func bumpGeneration() {
        rawCaretBytes = 0
        currentGeneration &+= 1
    }

    // MARK: - Composing Operations

    public func startComposing(with text: String) {
        logger.debug("[COMPOSE] fn=startComposing text='\(text)'")
        let settings = settingsProvider.current
        apply(RustEngineBridge.composingStart(
            text,
            settings: settings,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
        ))
    }

    public func appendCharacter(_ char: String) {
        logger.debug("[COMPOSE] fn=appendCharacter char='\(char)'")
        let settings = settingsProvider.current
        apply(RustEngineBridge.composingAppend(
            char,
            settings: settings,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
        ))
    }

    // The hyphen is the POJ / TL syllable separator.
    public func appendHyphen() {
        logger.debug("[COMPOSE] fn=appendHyphen")
        let settings = settingsProvider.current
        apply(RustEngineBridge.composingAppendHyphen(
            settings: settings,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
        ))
    }

    /// One TPS key, idle or composing: the engine applies the TPS auto-correct
    /// and inserts it. Returns false when the engine refused the key — a Space
    /// the syllable-separator rule turns down — so the caller handles it itself.
    @discardableResult
    public func tpsKey(_ key: String) -> Bool {
        logger.debug("[COMPOSE] fn=tpsKey key='\(key)'")
        let transition = RustEngineBridge.composingTpsKey(
            key,
            settings: settingsProvider.current,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
        )
        apply(transition)
        return !transition.effects.isEmpty
    }

    /// The ↻ key while composing: the engine turns the glyph before the caret into the next member
    /// of its ring, as typed (`TpsCycle`); a glyph in no ring changes nothing.
    public func tpsCycle(_ rings: [[String]]) {
        logger.debug("[COMPOSE] fn=tpsCycle rings=\(rings.count)")
        apply(RustEngineBridge.composingTpsCycle(
            rings,
            settings: settingsProvider.current,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
        ))
    }

    // MARK: - v3.5.8 Phase 7B — Continuous-input adapters

    /// Synchronous span-local candidate query. Read-only; engine returns the
    /// current `Phase::Continuous { raw }` candidate set in score-desc order.
    /// Returns `[]` when not in Continuous phase, when no syllable inventory
    /// is installed, or when the FST returns no hits — the caller cannot
    /// distinguish these cases (Codex Risk 4: graceful degrade is OK because
    /// the lexicon path then handles the same input via its own search).
    ///
    /// One fetch: the engine reads the user's own data itself — the counts,
    /// the custom dictionary (unless the setting turns it off) and the learned
    /// phrases — and ranks in the same call
    /// (`docs/architecture/user-data-engine-roadmap.md` P7b). `nowMs` is the
    /// clock its recency ranking reads. CROSS-PLATFORM INVARIANT — mirrors
    /// desktop-core `ComposingManager::fetch_candidates`.
    ///
    /// Bridge-failure handling distinguishes "engine returned Idle" (legit
    /// reset — a `bumpGeneration` the engine saw first; apply the Idle
    /// transition, return `[]`) from "FFI roundtrip failed" (engine state
    /// unchanged — apply nothing, return `[]`): applying the synthesized
    /// `.noop` would clobber the mirror with false Idle state. Codex PR #265
    /// r3216857164.
    public func fetchContinuousCandidates() -> [RustEngineBridge.ContinuousCandidate] {
        let settings = settingsProvider.current
        let fetched = RustEngineBridge.composingFetchAtPos(
            settings: settings,
            generation: currentGeneration,
            nowMs: Int64(Date().timeIntervalSince1970 * 1000),
            // §34/S22 — invert of the Show Typed Text First setting.
            literalRomanCandidateDisabled: !settings.isLiteralRomanCandidateEnabled,
        )
        if fetched.isBridgeFailure {
            return []
        }
        apply(fetched.transition)
        return fetched.candidates ?? []
    }

    /// Commit one Continuous candidate. The pick MUST come verbatim from a
    /// `ContinuousCandidate` returned by an immediately preceding
    /// `fetchContinuousCandidates()` call — the engine collapses to noop on
    /// UTF-8/syllable boundary violations, so caller-side validation is
    /// unnecessary.
    ///
    /// The engine resolves the document text, counts the pick (R5), and
    /// answers what the pick did — the outcome callers gate the auto space on.
    /// Model B mid-commit (nail) emits `[UpdatePreedit(whole composition),
    /// RefreshCandidates]` and stays
    /// Continuous; final-commit (`consumedBytes >= pending.utf8.count`)
    /// emits `[CommitTextReplacingPreedit(whole composition),
    /// ClearCandidates, ResetCandidateContext, NextWordDecided]`
    /// and exits Continuous; a stale generation or a rejected pick emits
    /// nothing and answers `.ignored`.
    public func commitContinuous(
        _ pick: RustEngineBridge.ContinuousPick,
        hostCursor: RustEngineBridge.HostCursorContext? = nil,
    ) -> RustEngineBridge.ContinuousCommitOutcome {
        logger.debug(
            "[COMPOSE] fn=commitContinuous script=\(pick.script) "
                + "canonicalLen=\(pick.canonicalText.count) "
                + "consumedBytes=\(pick.consumedBytes) syllCount=\(pick.syllableCount)",
        )
        let result = RustEngineBridge.composingCommitContinuous(
            pick,
            settings: settingsProvider.current,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
            hostCursor: hostCursor,
        )
        let prepends: Bool = if case let .finalized(_, _, prependsLeadingSpace, _, _) = result.outcome {
            prependsLeadingSpace
        } else {
            false
        }
        applyAsSelfCommit(result.transition, prependsLeadingSpace: prepends)
        return result.outcome
    }

    /// Resolve one NextWord prediction tap (D1): the engine answers what the
    /// tap writes into the document and counts the usage itself; the
    /// composition is left as it is. `nil` → write nothing.
    public func commitPrediction(
        _ pick: RustEngineBridge.PredictionPick,
        hostCursor: RustEngineBridge.HostCursorContext? = nil,
    ) -> RustEngineBridge.PredictionCommit? {
        logger.debug("[COMPOSE] fn=commitPrediction script=\(pick.script) romanLen=\(pick.roman.count)")
        return RustEngineBridge.composingCommitPrediction(
            pick,
            settings: settingsProvider.current,
            generation: currentGeneration,
            hostCursor: hostCursor,
        )
    }

    func resolveIdleKey(
        text: String,
        isBareSpace: Bool,
        isExternalText: Bool,
        hostCursor: RustEngineBridge.HostCursorContext?,
    ) -> RustEngineBridge.IdleAutoSpaceResolution {
        RustEngineBridge.composingResolveIdleKey(
            text: text,
            isBareSpace: isBareSpace,
            isExternalText: isExternalText,
            settings: settingsProvider.current,
            generation: currentGeneration,
            hostCursor: hostCursor,
        )
    }

    func disarmAutoSpace() {
        RustEngineBridge.composingDisarmAutoSpace(generation: currentGeneration)
    }

    func recordExternalCommit(_ text: String) {
        RustEngineBridge.composingRecordExternalCommit(
            text,
            settings: settingsProvider.current,
            generation: currentGeneration,
        )
    }

    /// Steps the caret inside `rawInput`; false when it could not move.
    @discardableResult
    func moveCaret(_ direction: Taigi_Engine_CaretDirection) -> Bool {
        moveCaret(direction, steps: 1)
    }

    /// Steps the caret `count` times inside `rawInput`, applying every step's
    /// preedit and NextWord effects in engine order while coalescing
    /// `.refreshCandidates` to at most one dispatch at the end.
    @discardableResult
    func moveCaret(_ direction: Taigi_Engine_CaretDirection, steps count: Int) -> Bool {
        guard isComposing, count > 0 else { return false }
        var moved = false
        var needsRefresh = false
        for _ in 0 ..< count {
            let transition = RustEngineBridge.composingMoveCaret(
                direction,
                settings: settingsProvider.current,
                generation: currentGeneration,
                nextWordContext: nextWordContext?(),
            )
            if !transition.effects.isEmpty {
                moved = true
            }
            if transition.effects.contains(.refreshCandidates) {
                needsRefresh = true
            }
            let coalesced = RustEngineBridge.ComposingTransition(
                rawInput: transition.rawInput,
                displayText: transition.displayText,
                effects: transition.effects.filter { $0 != .refreshCandidates },
                isComposing: transition.isComposing,
                caretUtf16: transition.caretUtf16,
                rawCaretBytes: transition.rawCaretBytes,
            )
            apply(coalesced)
        }
        if needsRefresh {
            delegate?.execute(.refreshCandidates)
        }
        return moved
    }

    /// Atomically inserts or removes a single `-` immediately before `suffix`
    /// at the end of `rawInput`, placing the caret at the end.
    @discardableResult
    func editBoundaryBeforeSuffix(_ suffix: String, remove: Bool) -> Bool {
        guard isComposing else { return false }
        let transition = RustEngineBridge.composingEditBoundaryBeforeSuffix(
            suffix,
            remove: remove,
            settings: settingsProvider.current,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
        )
        apply(transition)
        return !transition.effects.isEmpty
    }

    public func deleteBackward() {
        logger.debug("[COMPOSE] fn=deleteBackward")
        let settings = settingsProvider.current
        apply(RustEngineBridge.composingDeleteBackward(
            settings: settings,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
        ))
    }

    /// Returns what the commit did (`.finalized` carries the engine's
    /// auto-space verdict for the Return key).
    @discardableResult
    public func commitComposition(
        hostCursor: RustEngineBridge.HostCursorContext? = nil,
    ) -> RustEngineBridge.ContinuousCommitOutcome {
        logger.debug("[COMPOSE] fn=commitComposition")
        // Model B (§10.3 + v3.5.8 Phase 9 Finding 2): finalize the WHOLE
        // current composition. Route through `CommitRaw` — under Continuous
        // the engine commits `Σ nailed.display_text + derived(pending)` (the
        // whole composition) and applies its terminal next-word handshake; it builds the
        // string from engine state, so there is no prefix duplication.
        // Idle → `CommitRaw` is a no-op.
        let result = RustEngineBridge.composingCommitRaw(
            settings: settingsProvider.current,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
            hostCursor: hostCursor,
        )
        let prepends: Bool = if case let .finalized(_, _, prependsLeadingSpace, _, _) = result.outcome {
            prependsLeadingSpace
        } else {
            false
        }
        applyAsSelfCommit(result.transition, prependsLeadingSpace: prepends)
        return result.outcome
    }

    @discardableResult
    public func commitPreeditThenInsertExternal(
        _ text: String,
        hostCursor: RustEngineBridge.HostCursorContext? = nil,
    ) -> RustEngineBridge.ContinuousCommitOutcome {
        logger.debug("[COMPOSE] fn=commitPreeditThenInsertExternal len=\(text.count)")
        let settings = settingsProvider.current
        let result = RustEngineBridge.composingCommitPreeditThenInsertExternal(
            text,
            settings: settings,
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
            hostCursor: hostCursor,
        )
        let prepends: Bool = if case let .finalized(_, _, prependsLeadingSpace, _, _) = result.outcome {
            prependsLeadingSpace
        } else {
            false
        }
        applyAsSelfCommit(result.transition, prependsLeadingSpace: prepends)
        return result.outcome
    }

    // Clears the composition without committing it.
    public func reset() {
        logger.debug("[COMPOSE] fn=reset")
        applyAsSelfCommit(RustEngineBridge.composingReset(
            generation: currentGeneration,
            nextWordContext: nextWordContext?(),
        ))
    }

    // MARK: - Apply Transition (three-phase, see boundary doc §2.4)

    // `apply` as one of the IME's own writes (`performAsSelfCommit`).
    private func applyAsSelfCommit(
        _ transition: RustEngineBridge.ComposingTransition,
        prependsLeadingSpace: Bool = false,
    ) {
        performAsSelfCommit { apply(transition, prependsLeadingSpace: prependsLeadingSpace) }
    }

    /// Runs `body` with `selfCommitInProgress` set, which keeps the IME's own
    /// document writes from reading as a field switch — including a commit
    /// the platform writes after the engine call returned (iOS
    /// `HostTextWriter.endEvent`).
    func performAsSelfCommit(_ body: () -> Void) {
        selfCommitInProgress = true
        defer { selfCommitInProgress = false }
        body()
    }

    private func apply(
        _ transition: RustEngineBridge.ComposingTransition,
        prependsLeadingSpace: Bool = false,
    ) {
        // Phase 1 — mutate observable mirror (guarded-inequality writes keep
        // idle→idle silent and avoid redundant SwiftUI invalidation).
        if isComposing != transition.isComposing {
            isComposing = transition.isComposing
        }
        if rawInput != transition.rawInput {
            rawInput = transition.rawInput
        }
        let nextRawCaretBytes = transition.isComposing ? transition.rawCaretBytes : 0
        if rawCaretBytes != nextRawCaretBytes {
            rawCaretBytes = nextRawCaretBytes
        }
        if !transition.effects.isEmpty, composingText != transition.displayText {
            composingText = transition.displayText
        }

        // Phase 2 — execute platform effects in proto-list order.
        for effect in transition.effects {
            if prependsLeadingSpace, case let .commitTextReplacingPreedit(text) = effect {
                delegate?.execute(.commitTextReplacingPreedit(" " + text))
            } else {
                delegate?.execute(effect)
            }
        }

        // Phase 3 — notify composing-context sink once state is settled.
        contextSink?.isComposingText = transition.isComposing
    }
}
