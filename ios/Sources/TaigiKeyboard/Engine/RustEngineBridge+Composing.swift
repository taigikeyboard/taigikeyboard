import Foundation
import SwiftProtobuf

// MARK: - RustEngineBridge Composing surface

/// Composing slice extension for `RustEngineBridge`. Holds the composing
/// and continuous-input ops (v3.5.8 Phase 6) + their synthesized value
/// types (`ComposingTransition` / `ContinuousCandidate` /
/// `ContinuousPick` / `ContinuousCommitResult` / `ContinuousFetchResult`) +
/// the composing-specific dispatch helpers
/// (`composingProtoRoundtrip` / `composingDispatch` / `composingFetchDispatch`
/// / `synthComposing` / `continuousAppConfig`). The four dispatch helpers
/// stay `private` to the composing surface; `continuousAppConfig` is
/// internal so the tests can pin the wire config.
public extension RustEngineBridge {
    // MARK: - Synthesized value types

    /// Bridge-synthesized companion to the proto `ComposingResponse`.
    /// Consumed by `ComposingManager` and its delegate.
    struct ComposingTransition: Equatable {
        public enum Effect: Equatable {
            case updatePreedit(String, caret: Int? = nil)
            case clearPreeditWithoutCommit
            case commitTextReplacingPreedit(String)
            case clearCandidates
            case refreshCandidates
            case resetCandidateContext
            /// The composition's next-word handshake, applied by the engine in this
            /// same call (the request's `nextWordContext`): a commit's learning, or
            /// an unnail's or abort's clear. `NextWordController.applyComposingDecision`
            /// runs it at this position, as every other `DecideResult`.
            case nextWordDecided(NextWordDecideResult)
        }

        public let rawInput: String
        public let displayText: String
        public let effects: [Effect]
        public let isComposing: Bool
        public let caretUtf16: Int
        public let rawCaretBytes: Int

        public init(
            rawInput: String,
            displayText: String,
            effects: [Effect],
            isComposing: Bool,
            caretUtf16: Int? = nil,
            rawCaretBytes: Int? = nil,
        ) {
            self.rawInput = rawInput
            self.displayText = displayText
            self.effects = effects
            self.isComposing = isComposing
            self.caretUtf16 = caretUtf16 ?? displayText.utf16.count
            self.rawCaretBytes = rawCaretBytes ?? rawInput.utf8.count
        }

        public static let noop = ComposingTransition(
            rawInput: "",
            displayText: "",
            effects: [],
            isComposing: false,
        )
    }

    /// Single span-local continuous-input candidate. Wire mirror of
    /// `protos::engine::CandidateMessage` (Phase 6).
    ///
    /// `consumedSpanEnd` is a byte offset into the **original raw user
    /// input** stored in `Phase::Continuous { raw }` — TL/POJ users → ASCII
    /// bytes, TPS users → Bopomofo bytes. The pick sends it back as
    /// `consumedBytes` so the engine knows how much of the pending buffer
    /// the commit consumes.
    struct ContinuousCandidate: Equatable {
        public let consumedSpanEnd: UInt32
        public let syllableCount: UInt32
        public let displayText: String
        /// v3.5.8 Phase 9 Item 5 — display-romanization sidechannel for
        /// dual-line cell render. Always non-empty for dictionary-
        /// sourced candidates; the engine renders it for the active
        /// input mode (TL, or POJ-display in POJ mode). UI reads
        /// `displayText` for commit / `user_frequency.db` writes and
        /// `roman` only for cell-title display.
        public let roman: String
        /// v3.5.8 Phase 9 Item 5 — hanji display sidechannel. `nil`
        /// iff the proto3 `optional string hanji` was absent on the
        /// wire (roman-only candidate). Present-empty is treated as
        /// present (engine never emits `Some("")` today; defensive).
        public let hanji: String?
        /// v3.6.1 R2 — canonical TL identity sidechannel
        /// (`CandidateMessage.canonical_tl`). Unlike `roman` (the
        /// POJ-rendered display form in POJ mode), this stays the
        /// canonical TL the `(hanji, canonical-TL)` word identity is keyed
        /// on. The tap path round-trips it into
        /// `ContinuousPick.associationTl` so the NextWord association
        /// learns the same TL a normal candidate commit records. Empty
        /// only for TPS-OOV hanji-absent candidates with no dict TL.
        public let canonicalTl: String
        /// What the cell shows under the TPS layout (`CandidateMessage.tps_text`):
        /// the Hanji, or the Bopomofo reading of a Hanji-less candidate; empty
        /// off TPS.
        public let tpsText: String
        /// The §42 split cell this row is (`CandidateMessage.cell_script`): under
        /// Hanji with Romanization the engine lists a candidate as a Hanji row
        /// then a romanization row; `.paired` under every other display.
        public let cellScript: Taigi_Engine_CellScript
        /// Non-zero 63-bit fingerprint of the `ListingBasis` that produced this row
        /// (`ContinuousResponse.listing_token`), or `nil` when absent.
        public let listingToken: UInt64?

        public init(
            consumedSpanEnd: UInt32,
            syllableCount: UInt32,
            displayText: String,
            roman: String,
            hanji: String?,
            canonicalTl: String,
            tpsText: String = "",
            cellScript: Taigi_Engine_CellScript = .paired,
            listingToken: UInt64? = nil,
        ) {
            self.consumedSpanEnd = consumedSpanEnd
            self.syllableCount = syllableCount
            self.displayText = displayText
            self.roman = roman
            self.hanji = hanji
            self.canonicalTl = canonicalTl
            self.tpsText = tpsText
            self.cellScript = cellScript
            self.listingToken = listingToken
        }
    }

    /// One continuous-candidate pick (R5): which of its scripts the document
    /// gets, and the candidate metadata the engine resolves the text from
    /// (`engine/composing/src/commit_text.rs`) — never the view-rewritten
    /// suggestion. Every field but `script` round-trips verbatim from the
    /// `ContinuousCandidate` the user picked; `consumedBytes` is its
    /// `consumedSpanEnd`, an absolute offset into the pending raw buffer.
    struct ContinuousPick: Equatable {
        public let script: Taigi_Engine_CommitScript
        /// The candidate's display romanization (`ContinuousCandidate.roman`).
        public let roman: String
        /// Identity keys the engine counts the pick under — the canonical
        /// `hanji ?? roman` and TL (Core Principle #6), never the rendering.
        public let canonicalText: String
        public let associationTl: String
        /// §50 — the pick's hanji, `nil` for a hanji-less candidate.
        public let hanji: String?
        public let consumedBytes: UInt32
        public let syllableCount: UInt32
        public let listingToken: UInt64?

        public init(
            script: Taigi_Engine_CommitScript,
            roman: String,
            canonicalText: String,
            associationTl: String,
            hanji: String?,
            consumedBytes: UInt32,
            syllableCount: UInt32,
            listingToken: UInt64? = nil,
        ) {
            self.script = script
            self.roman = roman
            self.canonicalText = canonicalText
            self.associationTl = associationTl
            self.hanji = hanji
            self.consumedBytes = consumedBytes
            self.syllableCount = syllableCount
            self.listingToken = listingToken
        }

        /// The wire request.
        var request: Taigi_Engine_CommitContinuous {
            var request = Taigi_Engine_CommitContinuous()
            request.script = script
            request.roman = roman
            request.canonicalText = canonicalText
            // R2: canonical TL of the chosen candidate → NextWord `next_tl` /
            // `prev_tl`. Empty → engine falls back to the raw committed slice.
            request.associationTl = associationTl
            if let hanji, !hanji.isEmpty {
                request.hanji = hanji
            }
            request.consumedBytes = consumedBytes
            request.syllableCount = syllableCount
            if let listingToken {
                request.listingToken = listingToken
            }
            return request
        }
    }

    /// Host cursor snapshot sent with commit / idle auto-space ops (auto-space revamp D9–D10).
    struct HostCursorContext: Equatable {
        public enum Availability: Equatable {
            case available
            case unavailable
            case selection
        }

        public let availability: Availability
        public let caretMatchesArm: Bool
        public let charBefore: String
        public let charAfter: String
        public let canDeleteSurrounding: Bool

        public static let unavailable = HostCursorContext(
            availability: .unavailable,
            caretMatchesArm: false,
            charBefore: "",
            charAfter: "",
            canDeleteSurrounding: false,
        )

        public static let selection = HostCursorContext(
            availability: .selection,
            caretMatchesArm: false,
            charBefore: "",
            charAfter: "",
            canDeleteSurrounding: false,
        )

        public static func available(
            caretMatchesArm: Bool,
            charBefore: String,
            charAfter: String,
            canDeleteSurrounding: Bool = true,
        ) -> HostCursorContext {
            HostCursorContext(
                availability: .available,
                caretMatchesArm: caretMatchesArm,
                charBefore: charBefore,
                charAfter: charAfter,
                canDeleteSurrounding: canDeleteSurrounding,
            )
        }

        var proto: Taigi_Engine_HostCursorContext {
            var p = Taigi_Engine_HostCursorContext()
            p.availability = switch availability {
            case .available: .hostContextAvailable
            case .unavailable: .hostContextUnavailable
            case .selection: .hostContextSelection
            }
            p.caretMatchesArm = caretMatchesArm
            p.charBefore = charBefore
            p.charAfter = charAfter
            p.canDeleteSurrounding = canDeleteSurrounding
            return p
        }
    }

    /// Verdict returned by `composingResolveIdleKey` (op 47).
    struct IdleAutoSpaceResolution: Equatable {
        public let action: Taigi_Engine_IdleAutoSpaceAction
        public let replacementText: String
        public let nextArm: Taigi_Engine_AutoSpaceArmKind

        public static let none = IdleAutoSpaceResolution(
            action: .idleAutoSpaceNone,
            replacementText: "",
            nextArm: .autoSpaceArmNone,
        )

        init(
            action: Taigi_Engine_IdleAutoSpaceAction,
            replacementText: String,
            nextArm: Taigi_Engine_AutoSpaceArmKind,
        ) {
            self.action = action
            self.replacementText = replacementText
            self.nextArm = nextArm
        }

        init(_ proto: Taigi_Engine_IdleAutoSpaceResolution) {
            action = proto.action
            replacementText = proto.replacementText
            nextArm = proto.nextArm
        }
    }

    /// What a continuous pick or an Enter commit (`CommitRaw`, which never
    /// nails) did, as the engine answered it
    /// (`ComposingResponse.commit`) — never read off the composing mirror: a
    /// generation mismatch resets the engine to Idle before the intent runs
    /// (`engine/composing/src/handle.rs`), so a mirror read would report a
    /// commit that never happened.
    enum ContinuousCommitOutcome: Equatable {
        /// Nothing changed: a stale generation, a rejected pick, or a failed
        /// round-trip.
        case ignored
        /// The segment was nailed and the composition continues (Model B: no
        /// document write).
        case nailed
        /// The whole composition was written and the engine is Idle.
        /// `earnsAutoSpace` is the engine's §23 verdict on what the pick wrote;
        /// `swallowsPrecedingAutoSpace` / `prependsLeadingSpace` /
        /// `appendsTrailingSpace` / `nextArm` are the auto-space revamp verdicts
        /// (`CommitResolution` tags 7–10).
        case finalized(
            earnsAutoSpace: Bool,
            swallowsPrecedingAutoSpace: Bool,
            prependsLeadingSpace: Bool,
            appendsTrailingSpace: Bool,
            nextArm: Taigi_Engine_AutoSpaceArmKind,
        )

        // CROSS-PLATFORM INVARIANT — mirrors desktop-core `CandidateCommitOutcome::from_resolution`
        // and android `RustEngineBridge.ContinuousCommitOutcome.from`.
        init(_ resolution: Taigi_Engine_CommitResolution) {
            switch resolution.outcome {
            case .nailed: self = .nailed
            case .finalized:
                self = .finalized(
                    earnsAutoSpace: resolution.earnsAutoSpace,
                    swallowsPrecedingAutoSpace: resolution.swallowsPrecedingAutoSpace,
                    prependsLeadingSpace: resolution.prependsLeadingSpace,
                    appendsTrailingSpace: resolution.appendsTrailingSpace,
                    nextArm: resolution.nextArm,
                )
            // UNSPECIFIED: an answer without a resolution changed nothing this
            // side can tell.
            case .ignored, .unspecified, .UNRECOGNIZED: self = .ignored
            }
        }
    }

    /// Result of `composingCommitContinuous` / `composingCommitRaw`: the
    /// transition to replay and what the commit did.
    struct ContinuousCommitResult: Equatable {
        public let transition: ComposingTransition
        public let outcome: ContinuousCommitOutcome

        static let failed = ContinuousCommitResult(transition: .noop, outcome: .ignored)
    }

    /// One NextWord prediction tap (D1): which of its scripts the document
    /// gets, and the prediction's own fields the engine resolves the text
    /// from (`engine/composing/src/commit_text.rs`) and counts the usage
    /// under — never the view-rewritten suggestion.
    struct PredictionPick: Equatable {
        public let script: Taigi_Engine_CommitScript
        /// The prediction's display romanization (`EnginePrediction.text` of a
        /// prediction with a subtitle, or of a romanization-only prediction);
        /// empty for a Hanji-only prediction.
        public let roman: String
        public let hanji: String
        /// The canonical TL the engine counts the usage under.
        public let canonicalTl: String
        /// The stored Hanji spelling the engine counts the usage under
        /// (`EnginePrediction.display_text`).
        public let canonicalText: String

        /// The wire request.
        var request: Taigi_Engine_CommitPrediction {
            var request = Taigi_Engine_CommitPrediction()
            request.script = script
            request.roman = roman
            request.hanji = hanji
            request.canonicalTl = canonicalTl
            request.canonicalText = canonicalText
            return request
        }
    }

    /// What a prediction tap writes into the document, as the engine resolved
    /// it. `earnsAutoSpace` is descriptive; hosts follow `swallowsPrecedingAutoSpace`,
    /// `prependsLeadingSpace`, `appendsTrailingSpace`, and `nextArm` directly
    /// (resolved from `AppConfig` tags 23–25, provenance arm, and `hostCursor`).
    struct PredictionCommit: Equatable {
        public let text: String
        public let earnsAutoSpace: Bool
        public let swallowsPrecedingAutoSpace: Bool
        public let prependsLeadingSpace: Bool
        public let appendsTrailingSpace: Bool
        public let nextArm: Taigi_Engine_AutoSpaceArmKind

        public init(
            text: String,
            earnsAutoSpace: Bool,
            swallowsPrecedingAutoSpace: Bool = false,
            prependsLeadingSpace: Bool = false,
            appendsTrailingSpace: Bool = false,
            nextArm: Taigi_Engine_AutoSpaceArmKind = .autoSpaceArmNone,
        ) {
            self.text = text
            self.earnsAutoSpace = earnsAutoSpace
            self.swallowsPrecedingAutoSpace = swallowsPrecedingAutoSpace
            self.prependsLeadingSpace = prependsLeadingSpace
            self.appendsTrailingSpace = appendsTrailingSpace
            self.nextArm = nextArm
        }
    }

    /// Read-query result for `composingFetchAtPos`. The `candidates` tri-state
    /// is only authoritative when `isBridgeFailure == false`:
    /// - `nil` → engine reached `handle_fetch_at_pos` but `Phase::Continuous`
    ///   was not active (proto `continuous` field absent).
    /// - `[]` → continuous phase active but no candidates (no syllable
    ///   inventory installed, no FST hits, or a hanji-contaminated buffer).
    /// - non-empty → candidates returned in score-desc order.
    ///
    /// `transition` carries the engine snapshot (preedit / `isComposing`);
    /// FetchAtPos is read-only so its `effects` is empty.
    ///
    /// `isBridgeFailure` distinguishes "the engine returned Idle" (legit
    /// generation-mismatch reset; `transition` reflects the new Idle state,
    /// caller should `apply()` it) from "the FFI roundtrip itself failed"
    /// (encode / decode / non-OK engine response; `transition == .noop`
    /// is synthesized and `apply()`-ing it would clobber the mirror with
    /// false state). Set `true` only on the `composingFetchDispatch` early-
    /// return path via `ContinuousFetchResult.noop`; every successful
    /// dispatch sets `false`. `ComposingManager.fetchContinuousCandidates`
    /// relies on this to leave the mirror untouched on a failed round-trip.
    /// Codex PR #265
    /// r3216857164.
    struct ContinuousFetchResult: Equatable {
        public let transition: ComposingTransition
        public let candidates: [ContinuousCandidate]?
        public let isBridgeFailure: Bool

        public static let noop = ContinuousFetchResult(
            transition: .noop,
            candidates: nil,
            isBridgeFailure: true,
        )
    }

    // MARK: Composing slice (9 ops)

    internal static func composingStart(
        _ text: String,
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        var payload = Taigi_Engine_Start()
        payload.text = text
        return composingDispatch(
            method: .start(payload),
            op: "composingStart",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
        )
    }

    internal static func composingAppend(
        _ char: String,
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        var payload = Taigi_Engine_Append()
        payload.char = char
        return composingDispatch(
            method: .append(payload),
            op: "composingAppend",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
        )
    }

    internal static func composingAppendHyphen(
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        composingDispatch(
            method: .appendHyphen(Taigi_Engine_AppendHyphen()),
            op: "composingAppendHyphen",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
        )
    }

    /// One TPS key — the engine adjusts it against the pending tail, applies
    /// any replacement of the previous glyph and inserts it; `" "` is the
    /// syllable separator, a no-op (no effects) where the rule refuses it.
    internal static func composingTpsKey(
        _ key: String,
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        var payload = Taigi_Engine_TpsKey()
        payload.key = key
        return composingDispatch(
            method: .tpsKey(payload),
            op: "composingTpsKey",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
        )
    }

    /// The ↻ key: one ring per board key (label, then its long-press list); the engine turns the
    /// glyph before the caret into the next member of its ring, as typed — a no-op (no effects)
    /// when no ring holds it.
    internal static func composingTpsCycle(
        _ rings: [[String]],
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        var payload = Taigi_Engine_TpsCycle()
        payload.rings = rings.map { members in
            var ring = Taigi_Engine_TpsCycleRing()
            ring.members = members
            return ring
        }
        return composingDispatch(
            method: .tpsCycle(payload),
            op: "composingTpsCycle",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
        )
    }

    internal static func composingMoveCaret(
        _ direction: Taigi_Engine_CaretDirection,
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        var move = Taigi_Engine_MoveCaret()
        move.direction = direction
        return composingDispatch(
            method: .moveCaret(move),
            op: "composingMoveCaret",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
        )
    }

    internal static func composingEditBoundaryBeforeSuffix(
        _ suffix: String,
        remove: Bool,
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        var edit = Taigi_Engine_EditBoundaryBeforeSuffix()
        edit.suffix = suffix
        edit.remove = remove
        return composingDispatch(
            method: .editBoundaryBeforeSuffix(edit),
            op: "composingEditBoundaryBeforeSuffix",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
        )
    }

    internal static func composingDeleteBackward(
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        composingDispatch(
            method: .deleteBackward(Taigi_Engine_DeleteBackward()),
            op: "composingDeleteBackward",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
        )
    }

    // The engine commits the whole composition
    // (`combined_display(nailed, pending, config)`), not the literal keystrokes,
    // and answers its auto-space verdict (`finalized_composition_resolution`).
    internal static func composingCommitRaw(
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
        hostCursor: HostCursorContext? = nil,
    ) -> ContinuousCommitResult {
        guard let payload = composingProtoRoundtrip(
            method: .commitRaw(Taigi_Engine_CommitRaw()),
            op: "composingCommitRaw",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
            hostCursor: hostCursor,
        ) else {
            return .failed
        }
        // Idle → no `commit` → UNSPECIFIED → ignored.
        return ContinuousCommitResult(
            transition: synthComposing(payload),
            outcome: ContinuousCommitOutcome(payload.commit),
        )
    }

    // E.g. an emoji tap mid-composition: the engine commits the rendered
    // composition first, then inserts `text`.
    internal static func composingCommitPreeditThenInsertExternal(
        _ text: String,
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
        hostCursor: HostCursorContext? = nil,
    ) -> ContinuousCommitResult {
        var payload = Taigi_Engine_CommitPreeditThenInsertExternal()
        payload.text = text
        guard let response = composingProtoRoundtrip(
            method: .commitPreeditThenInsertExternal(payload),
            op: "composingCommitPreeditThenInsertExternal",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
            hostCursor: hostCursor,
        ) else {
            return .failed
        }
        return ContinuousCommitResult(
            transition: synthComposing(response),
            outcome: ContinuousCommitOutcome(response.commit),
        )
    }

    static func composingReset(
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
    ) -> ComposingTransition {
        composingDispatch(
            method: .reset(Taigi_Engine_Reset()),
            op: "composingReset",
            generation: generation,
            nextWordContext: nextWordContext,
            config: nil,
        )
    }

    // MARK: Continuous-input + next-word prediction tap (3 ops)

    /// Read-only candidate query for the current `Phase::Continuous { raw }`.
    /// Caller MUST share the active composing-session generation — FetchAtPos
    /// is read-only and bumping generation would reset engine state before
    /// the fetch (`engine/composing/src/requests.rs::query`).
    ///
    /// The user's own data is not among the arguments: the engine reads its
    /// stores itself and ranks in the same call
    /// (`docs/architecture/user-data-engine-roadmap.md` P7b). `nowMs` is the
    /// clock its recency ranking reads. Mirrors desktop-core
    /// `engine::composing::fetch_at_pos`.
    internal static func composingFetchAtPos(
        settings: EngineSettings,
        generation: UInt64,
        nowMs: Int64,
        // §34/S22 — invert of the Show Typed Text First setting. Default `false` = show
        // (proto3-absent sentinel → engine prepends the literal-roman
        // candidate, the pre-toggle always-on behaviour for callers/tests).
        literalRomanCandidateDisabled: Bool = false,
    ) -> ContinuousFetchResult {
        var payload = Taigi_Engine_FetchAtPos()
        payload.nowMs = nowMs
        payload.literalRomanCandidateDisabled = literalRomanCandidateDisabled
        return composingFetchDispatch(
            method: .fetchAtPos(payload),
            op: "composingFetchAtPos",
            generation: generation,
            // Carries the dictionary toggles the Tab3 browse path resolves too as
            // the fetch's source filter (every dictionary off offers no
            // dictionary candidates, §57).
            config: continuousAppConfig(settings),
        )
    }

    /// Commit a candidate segment in `Phase::Continuous`. The pick MUST come
    /// from a `ContinuousCandidate` returned by an immediately preceding
    /// `composingFetchAtPos` call — mismatched values mis-align the committed
    /// segment. `consumedBytes >= pending.utf8.count` makes a final commit
    /// (exit to Idle); anything less nails the segment, writing nothing
    /// (Model B). The engine resolves the document text from the pick's
    /// scripts under `settings` and — with the user data open — counts the
    /// pick itself (R5). Mirrors desktop-core
    /// `engine::composing::commit_continuous`.
    internal static func composingCommitContinuous(
        _ pick: ContinuousPick,
        settings: EngineSettings,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
        hostCursor: HostCursorContext? = nil,
    ) -> ContinuousCommitResult {
        guard let payload = composingProtoRoundtrip(
            method: .commitContinuous(pick.request),
            op: "composingCommitContinuous",
            generation: generation,
            nextWordContext: nextWordContext,
            config: continuousAppConfig(settings),
            hostCursor: hostCursor,
        ) else {
            return .failed
        }
        // Always set on this path; an absent one reads as UNSPECIFIED → ignored.
        return ContinuousCommitResult(
            transition: synthComposing(payload),
            outcome: ContinuousCommitOutcome(payload.commit),
        )
    }

    /// Resolve a NextWord prediction tap (D1). The engine answers the
    /// document text under `settings` and counts the usage itself; the
    /// composition is left as it is, so the response's snapshot carries
    /// nothing to replay. `nil` when the engine wrote nothing (IGNORED, or a
    /// failed round-trip). Mirrors android `RustEngineBridge.composingCommitPrediction`.
    internal static func composingCommitPrediction(
        _ pick: PredictionPick,
        settings: EngineSettings,
        generation: UInt64,
        hostCursor: HostCursorContext? = nil,
    ) -> PredictionCommit? {
        guard let payload = composingProtoRoundtrip(
            method: .commitPrediction(pick.request),
            op: "composingCommitPrediction",
            generation: generation,
            config: continuousAppConfig(settings),
            hostCursor: hostCursor,
        ), case let .finalized(
            earnsAutoSpace,
            swallowsPrecedingAutoSpace,
            prependsLeadingSpace,
            appendsTrailingSpace,
            nextArm,
        ) = ContinuousCommitOutcome(payload.commit) else {
            return nil
        }
        return PredictionCommit(
            text: payload.commit.documentText,
            earnsAutoSpace: earnsAutoSpace,
            swallowsPrecedingAutoSpace: swallowsPrecedingAutoSpace,
            prependsLeadingSpace: prependsLeadingSpace,
            appendsTrailingSpace: appendsTrailingSpace,
            nextArm: nextArm,
        )
    }

    // MARK: Auto-space idle ops (tags 47–49; auto-space revamp D9–D10, D13)

    /// Resolve an idle key (attaching punctuation, bare Space, or external/English text)
    /// against the engine's `idle_arm` and `hostCursor`.
    internal static func composingResolveIdleKey(
        text: String,
        isBareSpace: Bool,
        isExternalText: Bool,
        settings: EngineSettings,
        generation: UInt64,
        hostCursor: HostCursorContext? = nil,
    ) -> IdleAutoSpaceResolution {
        var req = Taigi_Engine_ResolveIdleKey()
        req.text = text
        req.isBareSpace = isBareSpace
        req.isExternalText = isExternalText
        guard let payload = composingProtoRoundtrip(
            method: .resolveIdleKey(req),
            op: "composingResolveIdleKey",
            generation: generation,
            config: continuousAppConfig(settings),
            hostCursor: hostCursor,
        ), payload.hasIdleAutoSpace else {
            return .none
        }
        return IdleAutoSpaceResolution(payload.idleAutoSpace)
    }

    /// Clear both `idle_arm` and `composing_arm` inside the engine (caret jump, focus loss, reset, TPS).
    internal static func composingDisarmAutoSpace(generation: UInt64) {
        _ = composingProtoRoundtrip(
            method: .disarmAutoSpace(Taigi_Engine_DisarmAutoSpace()),
            op: "composingDisarmAutoSpace",
            generation: generation,
            config: nil,
        )
    }

    /// Record an external commit so engine `idle_arm` reflects its trailing script.
    internal static func composingRecordExternalCommit(
        _ text: String,
        settings: EngineSettings,
        generation: UInt64,
    ) {
        var req = Taigi_Engine_RecordExternalCommit()
        req.text = text
        _ = composingProtoRoundtrip(
            method: .recordExternalCommit(req),
            op: "composingRecordExternalCommit",
            generation: generation,
            config: continuousAppConfig(settings),
        )
    }

    // MARK: - Private dispatch (composing envelope)

    /// The composing `AppConfig`: the live settings through `appConfig`,
    /// including `is_hanji_first` (commit-script resolution) and
    /// `output_both_scripts` (consumed by `has_word_space_boundary`,
    /// `docs/engine/continuous-commit-and-display.md` §10.2).
    ///
    /// The swap is the Candidate-Display-projected setting; a TPS layout is
    /// sent as `"tps"` and the engine reads it as Hanji-first itself
    /// (`AppConfig::renders_hanji_first`). `outputBothScripts`
    /// distinguishes single-script Hanji (`彼隻`) from bracketed both-scripts
    /// (`彼 (hit) 隻 (tui)` — space wanted); `is_hanji_first` is `true` for
    /// both, so the second flag is required.
    ///
    /// Every composing op that renders the composition sends it — under
    /// Model B that is every mutation and every snapshot, not only the
    /// commits: `Append` / `DeleteBackward` after a nail re-render the
    /// nailed prefix through `combined_display(nailed, raw, config)` too,
    /// so a nail and the keystroke after it must agree on the prefix
    /// (the 2026-05-18 "commit entry points only" split left Hanji-first
    /// showing `台 gi` while typing after `台`; desktop closed the same
    /// drift in #31, S37). Only `Reset`, which carries no config, stays
    /// outside.
    // `candidateDisplayMode` (proto field 9) travels with the pair: under Romanization Only the callers already
    // pass the DERIVED `(false, false)` pair, and FetchAtPos uses the mode to collapse same-roman rows.
    // CROSS-PLATFORM INVARIANT — mirrors android/app/src/main/java/com/siansiansu/taigikeyboard/engine/EngineAppConfig.kt continuousAppConfig.
    // Drift causes silent divergence (hanji-first spurious word-boundary spaces).
    internal static func continuousAppConfig(_ settings: EngineSettings) -> Taigi_Engine_AppConfig {
        appConfig(
            mode: settings.inputMode,
            pojMarkers: settings.pojMarkerOptions,
            isHanjiFirst: settings.isHanjiFirst,
            isOutputBothScripts: settings.isOutputBothScripts,
            candidateDisplayMode: settings.candidateDisplayMode,
            syllableSeparator: settings.syllableSeparator,
            isTpsOrMappedToER: settings.isTpsOrMappedToER,
            isKhinsiannInHanjiEnabled: settings.isKhinsiannInHanjiEnabled,
            isHanLoMixedEnabled: settings.isHanLoMixedEnabled,
            isAutoSpaceEnabled: settings.isAutoSpaceEnabled,
            isHanLoAutoSpaceEnabled: settings.isHanLoAutoSpaceEnabled,
            isHanLoInWordHyphenEnabled: settings.isHanLoInWordHyphenEnabled,
            dictionarySources: dictionaryTogglesProto(DictionaryToggles(from: settings)),
            isCustomDictionaryDisabled: !settings.isCustomDictEnabled,
        )
    }

    /// Encode → FFI roundtrip → decode for the composing slice. Returns the
    /// raw `ComposingResponse` proto so callers that need access to the
    /// `continuous` carrier (FetchAtPos) can reach it without a second
    /// dispatch. Generation is passed through verbatim — composing-slice
    /// generation bumping is owned by `ComposingManager.bumpGeneration()`,
    /// not this layer.
    private static func composingProtoRoundtrip(
        method: Taigi_Engine_ComposingRequest.OneOf_Method,
        op: String,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext? = nil,
        config: Taigi_Engine_AppConfig?,
        hostCursor: HostCursorContext? = nil,
    ) -> Taigi_Engine_ComposingResponse? {
        let logger = LoggerFactory.make(category: "RustEngineBridge")
        var composing = Taigi_Engine_ComposingRequest()
        composing.method = method
        if let nextWordContext {
            composing.nextWordContext = nextWordContext
        }
        if let hostCursor {
            composing.hostCursor = hostCursor.proto
        }

        var request = Taigi_Engine_Request()
        request.id = nextRequestID()
        request.generation = generation
        request.payload = .composing(composing)
        if let config {
            request.configSnapshot = config
        }

        guard let bytes = encodeRequest(request, op: op) else { return nil }
        logger.debug("[FFI->] fn=composingDispatch op=\(op) id=\(request.id) generation=\(generation)")
        guard let response = dispatch(bytes, op: op) else { return nil }
        guard response.error == .ok else {
            recordFailure(op: op, message: "engine returned \(response.error)")
            return nil
        }
        guard case let .composing(payload) = response.payload else {
            recordFailure(op: op, message: "missing composing payload")
            return nil
        }
        return payload
    }

    private static func composingDispatch(
        method: Taigi_Engine_ComposingRequest.OneOf_Method,
        op: String,
        generation: UInt64,
        nextWordContext: Taigi_Engine_NextWordContext?,
        config: Taigi_Engine_AppConfig?,
    ) -> ComposingTransition {
        guard let payload = composingProtoRoundtrip(
            method: method,
            op: op,
            generation: generation,
            nextWordContext: nextWordContext,
            config: config,
        ) else {
            return .noop
        }
        let transition = synthComposing(payload)
        let logger = LoggerFactory.make(category: "RustEngineBridge")
        logger.debug("[FFI<-] fn=composingDispatch op=\(op) effects=\(transition.effects.count) composing=\(transition.isComposing)")
        return transition
    }

    /// Phase 6 FetchAtPos dispatcher. Synthesizes both the standard
    /// `ComposingTransition` (for engine snapshot mirroring) and the
    /// `ContinuousFetchResult.candidates` tri-state read off
    /// `ComposingResponse.continuous`.
    private static func composingFetchDispatch(
        method: Taigi_Engine_ComposingRequest.OneOf_Method,
        op: String,
        generation: UInt64,
        config: Taigi_Engine_AppConfig?,
    ) -> ContinuousFetchResult {
        guard let payload = composingProtoRoundtrip(
            method: method,
            op: op,
            generation: generation,
            config: config,
        ) else {
            return .noop
        }
        let transition = synthComposing(payload)
        let listingToken: UInt64? = payload.hasContinuous && payload.continuous.listingToken != 0
            ? payload.continuous.listingToken
            : nil
        let candidates: [ContinuousCandidate]? = payload.hasContinuous
            ? payload.continuous.candidates.map { msg in
                // v3.5.8 Phase 9 Item 5 — `hanji` is proto3 `optional`;
                // SwiftProtobuf exposes presence via `hasHanji`. Map
                // absent → `nil` (NOT empty string) so the bridge
                // struct's `hanji: String?` carries the wire-absent
                // distinction faithfully (roman-only candidate). `roman` is
                // never empty: dictionary rows carry it, a custom entry cannot
                // be saved without one, the literal is the typed text.
                ContinuousCandidate(
                    consumedSpanEnd: msg.consumedSpanEnd,
                    syllableCount: msg.syllableCount,
                    displayText: msg.displayText,
                    roman: msg.roman,
                    hanji: msg.hasHanji ? msg.hanji : nil,
                    canonicalTl: msg.canonicalTl,
                    tpsText: msg.tpsText,
                    cellScript: msg.cellScript,
                    listingToken: listingToken,
                )
            }
            : nil
        let logger = LoggerFactory.make(category: "RustEngineBridge")
        let candidateCount = candidates?.count ?? -1
        logger.debug("[FFI<-] fn=composingFetchDispatch op=\(op) effects=\(transition.effects.count) candidates=\(candidateCount)")
        return ContinuousFetchResult(
            transition: transition,
            candidates: candidates,
            isBridgeFailure: false,
        )
    }

    private static func synthComposing(_ proto: Taigi_Engine_ComposingResponse) -> ComposingTransition {
        // Phase 6 effect contract is exhaustive — every emitted Effect.kind
        // maps to a Swift case. The platform delegate
        // (`KeyboardViewController+TextInput`) decides how to dispatch each.
        let effects: [ComposingTransition.Effect] = proto.effect.compactMap { eff -> ComposingTransition.Effect? in
            guard let kind = eff.kind else { return nil }
            switch kind {
            case let .updatePreedit(m): return .updatePreedit(m.display, caret: Int(m.caretUtf16) == m.display.utf16.count ? nil : Int(m.caretUtf16))
            case .clearPreeditWithoutCommit_p: return .clearPreeditWithoutCommit
            case let .commitTextReplacingPreedit(m): return .commitTextReplacingPreedit(m.text)
            case .clearCandidates_p: return .clearCandidates
            case .refreshCandidates: return .refreshCandidates
            case .resetCandidateContext: return .resetCandidateContext
            case let .nextWordDecided(decided):
                return .nextWordDecided(synthDecideResult(decided))
            // Composing-to-engine handshakes: the engine applies or drops them
            // before answering, so one here is an engine bug.
            case .nextWordWordSelected, .nextWordClearForNewComposing:
                LoggerFactory.make(category: "RustEngineBridge")
                    .error("composing answer carried an unapplied next-word handshake")
                return nil
            }
        }
        return ComposingTransition(
            rawInput: proto.preedit.rawInput,
            displayText: proto.preedit.displayText,
            effects: effects,
            isComposing: proto.isComposing,
            caretUtf16: proto.hasPreedit ? Int(proto.preedit.caretUtf16) : 0,
            rawCaretBytes: proto.hasPreedit ? Int(proto.preedit.rawCaret) : 0,
        )
    }
}
