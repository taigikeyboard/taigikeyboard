// Composing + Continuous-input ops — extensions on RustEngineBridge mirroring
// iOS RustEngineBridge+Composing.swift via the shared JNI roundtrip; its DTOs are top-level types here.

package com.siansiansu.taigikeyboard.engine

import com.siansiansu.taigikeyboard.engine.proto.AppConfig
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind
import com.siansiansu.taigikeyboard.engine.proto.CellScript
import com.siansiansu.taigikeyboard.engine.proto.CommitContinuous
import com.siansiansu.taigikeyboard.engine.proto.CommitOutcome
import com.siansiansu.taigikeyboard.engine.proto.CommitPrediction
import com.siansiansu.taigikeyboard.engine.proto.CommitResolution
import com.siansiansu.taigikeyboard.engine.proto.CommitScript
import com.siansiansu.taigikeyboard.engine.proto.ComposingRequest
import com.siansiansu.taigikeyboard.engine.proto.ComposingResponse
import com.siansiansu.taigikeyboard.engine.proto.DisarmAutoSpace
import com.siansiansu.taigikeyboard.engine.proto.HostContextAvailability
import com.siansiansu.taigikeyboard.engine.proto.IdleAutoSpaceAction
import com.siansiansu.taigikeyboard.engine.proto.NextWordContext
import com.siansiansu.taigikeyboard.engine.proto.RecordExternalCommit
import com.siansiansu.taigikeyboard.engine.proto.ResolveIdleKey
import com.siansiansu.taigikeyboard.ime.core.logging.tdebug
import com.siansiansu.taigikeyboard.ime.settings.EngineSettings
import com.siansiansu.taigikeyboard.engine.proto.HostCursorContext as ProtoHostCursorContext
import com.siansiansu.taigikeyboard.engine.proto.IdleAutoSpaceResolution as ProtoIdleAutoSpaceResolution

// region Composing DTOs

/**
 * Bridge-synthesized companion to the proto `ComposingResponse`.
 * Consumed by `ComposingManager` and its delegate.
 */
data class ComposingTransition(
    val rawInput: String,
    val displayText: String,
    val effects: List<Effect>,
    val isComposing: Boolean,
    val caretUtf16: Int = displayText.length,
    val rawCaretBytes: Int = rawInput.toByteArray(Charsets.UTF_8).size,
) {
    sealed class Effect {
        data class UpdatePreedit(
            val display: String,
            val caret: Int = display.length,
        ) : Effect()

        object ClearPreeditWithoutCommit : Effect()

        data class CommitTextReplacingPreedit(
            val text: String,
        ) : Effect()

        object ClearCandidates : Effect()

        object RefreshCandidates : Effect()

        object ResetCandidateContext : Effect()

        /**
         * The composition's next-word handshake, applied by the engine in this
         * same call (the request's `nextWordContext`): a commit's learning, or
         * an unnail's or abort's clear. `NextWordController.applyComposingDecision`
         * runs it at this position, as every other [NextWordDecideResult].
         */
        data class NextWordDecided(
            val result: NextWordDecideResult,
        ) : Effect()
    }

    companion object {
        val NOOP = ComposingTransition(
            rawInput = "",
            displayText = "",
            effects = emptyList(),
            isComposing = false,
        )
    }
}

/**
 * Single span-local continuous-input candidate. Wire mirror of
 * `protos::engine::CandidateMessage` (Phase 6).
 *
 * `consumedSpanEnd` is a byte offset into the **original raw user input**
 * stored in `Phase::Continuous { raw }` — TL/POJ users → ASCII bytes, TPS
 * users → Bopomofo bytes. The tap path hands it back as `consumedBytes`
 * so the engine drops that many bytes from `pending` on commit.
 */
data class ContinuousCandidate(
    val consumedSpanEnd: Int,
    val syllableCount: Int,
    val displayText: String,
    /**
     * v3.5.8 Phase 9 Item 5 — display-romanization sidechannel for
     * dual-line cell render. Always non-empty for dictionary-
     * sourced candidates; the engine renders it for the active
     * input mode (TL, or POJ-display in POJ mode). UI reads
     * `displayText` for commit / `user_frequency.db` writes and
     * `roman` only for cell-title display.
     */
    val roman: String,
    /**
     * v3.5.8 Phase 9 Item 5 — hanji display sidechannel. `null`
     * iff the proto3 `optional string hanji` was absent on the
     * wire (TAILO candidate). Present-empty is treated as
     * present (engine never emits `Some("")` today; defensive).
     */
    val hanji: String?,
    /**
     * v3.6.1 R2 — canonical TL identity sidechannel
     * (`CandidateMessage.canonical_tl`). Unlike `roman` (the
     * POJ-rendered display form in POJ mode), this stays the canonical
     * TL the `(hanji, canonical-TL)` word identity is keyed on. The tap
     * path round-trips it into `commitContinuous(associationTl = …)` so
     * the NextWord association learns the same TL a normal candidate
     * commit records. Empty only for TPS-OOV hanji-absent candidates
     * with no dict TL.
     */
    val canonicalTl: String,
    /**
     * What the cell shows under the TPS layout (`CandidateMessage.tps_text`): the
     * Hanji, or the Bopomofo reading of a Hanji-less candidate; empty off TPS.
     */
    val tpsText: String = "",
    /**
     * The §42 split cell this row is (`CandidateMessage.cell_script`): under Hanji with
     * Romanization the engine lists a candidate as a Hanji row then a romanization row;
     * PAIRED under every other display.
     */
    val cellScript: CellScript = CellScript.CELL_SCRIPT_PAIRED,
    /**
     * Non-zero 63-bit fingerprint of the `ListingBasis` that produced this row
     * (`ContinuousResponse.listing_token`), or `null` when absent.
     */
    val listingToken: Long? = null,
)

/**
 * One continuous-candidate pick (R5): which of its scripts the document
 * gets, and the candidate metadata the engine resolves the text from
 * (`engine/composing/src/commit_text.rs`). Every field but [script]
 * round-trips verbatim from the [ContinuousCandidate] the user picked;
 * [consumedBytes] is its `consumedSpanEnd`, an absolute offset into the
 * pending raw buffer. Mirrors iOS `RustEngineBridge.ContinuousPick`.
 */
data class ContinuousPick(
    val script: CommitScript,
    /** The candidate's display romanization ([ContinuousCandidate.roman]). */
    val roman: String,
    /**
     * Identity keys the engine counts the pick under — the canonical
     * `hanji ?: roman` and TL (Core Principle #6), never the rendering.
     */
    val canonicalText: String,
    val associationTl: String,
    /** §50 — the pick's hanji, null for a hanji-less candidate. */
    val hanji: String?,
    val consumedBytes: Int,
    val syllableCount: Int,
    val listingToken: Long? = null,
) {
    /** The wire request. */
    fun toRequest(): CommitContinuous {
        // A local, not the property: inside `apply` the builder's own
        // `hanji` would shadow it.
        val hanji = hanji
        val token = listingToken
        return CommitContinuous
            .newBuilder()
            .setScript(script)
            .setRoman(roman)
            .setCanonicalText(canonicalText)
            // R2: canonical TL → NextWord next_tl/prev_tl. Empty → engine
            // falls back to the raw committed slice.
            .setAssociationTl(associationTl)
            .apply {
                if (!hanji.isNullOrEmpty()) setHanji(hanji)
                if (token != null) setListingToken(token)
            }.setConsumedBytes(consumedBytes)
            .setSyllableCount(syllableCount)
            .build()
    }
}

/** Host cursor snapshot sent with commit / idle auto-space ops (auto-space revamp D9–D10). */
data class HostCursorContext(
    val availability: HostContextAvailability,
    val caretMatchesArm: Boolean,
    val charBefore: String,
    val charAfter: String,
    val canDeleteSurrounding: Boolean,
) {
    fun toProto(): ProtoHostCursorContext =
        ProtoHostCursorContext
            .newBuilder()
            .setAvailability(availability)
            .setCaretMatchesArm(caretMatchesArm)
            .setCharBefore(charBefore)
            .setCharAfter(charAfter)
            .setCanDeleteSurrounding(canDeleteSurrounding)
            .build()

    companion object {
        val UNAVAILABLE =
            HostCursorContext(
                availability = HostContextAvailability.HOST_CONTEXT_UNAVAILABLE,
                caretMatchesArm = false,
                charBefore = "",
                charAfter = "",
                canDeleteSurrounding = false,
            )
        val SELECTION =
            HostCursorContext(
                availability = HostContextAvailability.HOST_CONTEXT_SELECTION,
                caretMatchesArm = false,
                charBefore = "",
                charAfter = "",
                canDeleteSurrounding = false,
            )

        fun available(
            caretMatchesArm: Boolean,
            charBefore: String,
            charAfter: String,
            canDeleteSurrounding: Boolean = true,
        ) = HostCursorContext(
            availability = HostContextAvailability.HOST_CONTEXT_AVAILABLE,
            caretMatchesArm = caretMatchesArm,
            charBefore = charBefore,
            charAfter = charAfter,
            canDeleteSurrounding = canDeleteSurrounding,
        )
    }
}

/** Verdict returned by [RustEngineBridge.composingResolveIdleKey] (op 47). */
data class IdleAutoSpaceResolution(
    val action: IdleAutoSpaceAction,
    val replacementText: String,
    val nextArm: AutoSpaceArmKind,
) {
    companion object {
        val NONE =
            IdleAutoSpaceResolution(
                action = IdleAutoSpaceAction.IDLE_AUTO_SPACE_NONE,
                replacementText = "",
                nextArm = AutoSpaceArmKind.AUTO_SPACE_ARM_NONE,
            )

        fun from(proto: ProtoIdleAutoSpaceResolution) =
            IdleAutoSpaceResolution(
                action = proto.action,
                replacementText = proto.replacementText,
                nextArm = proto.nextArm,
            )
    }
}

/**
 * What a continuous pick or an Enter commit (`CommitRaw`, which never nails)
 * did, as the engine answered it
 * (`ComposingResponse.commit`) — never read off the composing mirror: a
 * generation mismatch resets the engine to Idle before the intent runs
 * (`engine/composing/src/handle.rs`), so a mirror read would report a
 * commit that never happened.
 */
sealed interface ContinuousCommitOutcome {
    /** Nothing changed: a stale generation, a rejected pick, or a failed round-trip. */
    data object Ignored : ContinuousCommitOutcome

    /** The segment was nailed and the composition continues (Model B: no document write). */
    data object Nailed : ContinuousCommitOutcome

    /**
     * The whole composition was written and the engine is Idle.
     * [earnsAutoSpace] is the engine's §23 verdict on what the pick wrote;
     * [swallowsPrecedingAutoSpace], [prependsLeadingSpace], [appendsTrailingSpace],
     * and [nextArm] carry the auto-space revamp verdicts (`CommitResolution` tags 7–10).
     */
    data class Finalized(
        val earnsAutoSpace: Boolean,
        val swallowsPrecedingAutoSpace: Boolean = false,
        val prependsLeadingSpace: Boolean = false,
        val appendsTrailingSpace: Boolean = false,
        val nextArm: AutoSpaceArmKind = AutoSpaceArmKind.AUTO_SPACE_ARM_NONE,
    ) : ContinuousCommitOutcome

    companion object {
        // CROSS-PLATFORM INVARIANT — mirrors iOS `RustEngineBridge.ContinuousCommitOutcome.init(_:)`.
        fun from(resolution: CommitResolution): ContinuousCommitOutcome =
            when (resolution.outcome) {
                CommitOutcome.COMMIT_OUTCOME_NAILED -> Nailed
                CommitOutcome.COMMIT_OUTCOME_FINALIZED ->
                    Finalized(
                        earnsAutoSpace = resolution.earnsAutoSpace,
                        swallowsPrecedingAutoSpace = resolution.swallowsPrecedingAutoSpace,
                        prependsLeadingSpace = resolution.prependsLeadingSpace,
                        appendsTrailingSpace = resolution.appendsTrailingSpace,
                        nextArm = resolution.nextArm,
                    )
                // UNSPECIFIED: an answer without a resolution changed
                // nothing this side can tell.
                else -> Ignored
            }
    }
}

/** Result of [composingCommitContinuous] / [composingCommitRaw]: the transition to replay and what the commit did. */
data class ContinuousCommitResult(
    val transition: ComposingTransition,
    val outcome: ContinuousCommitOutcome,
) {
    companion object {
        val FAILED = ContinuousCommitResult(ComposingTransition.NOOP, ContinuousCommitOutcome.Ignored)
    }
}

/**
 * One NextWord prediction tap (D1): which of its scripts the document
 * gets, and the prediction's own fields the engine resolves the text from
 * (`engine/composing/src/commit_text.rs`) and counts the usage under.
 * Mirrors iOS `RustEngineBridge.PredictionPick`.
 */
data class PredictionPick(
    val script: CommitScript,
    /**
     * The prediction's display romanization (`EnginePrediction.text` of a
     * prediction with a subtitle, or of a romanization-only prediction);
     * empty for a Hanji-only prediction.
     */
    val roman: String,
    val hanji: String,
    /** The canonical TL the engine counts the usage under. */
    val canonicalTl: String,
    /**
     * The stored Hanji spelling the engine counts the usage under
     * (`EnginePrediction.display_text`).
     */
    val canonicalText: String,
) {
    /** The wire request. */
    fun toRequest(): CommitPrediction =
        CommitPrediction
            .newBuilder()
            .setScript(script)
            .setRoman(roman)
            .setHanji(hanji)
            .setCanonicalTl(canonicalTl)
            .setCanonicalText(canonicalText)
            .build()
}

/**
 * What a prediction tap writes into the document, as the engine resolved
 * it. [earnsAutoSpace] is descriptive; hosts follow [swallowsPrecedingAutoSpace],
 * [prependsLeadingSpace], [appendsTrailingSpace], and [nextArm] directly
 * (resolved from `AppConfig` tags 23–25, provenance arm, and `hostCursor`).
 */
data class PredictionCommit(
    val text: String,
    val earnsAutoSpace: Boolean,
    val swallowsPrecedingAutoSpace: Boolean = false,
    val prependsLeadingSpace: Boolean = false,
    val appendsTrailingSpace: Boolean = false,
    val nextArm: AutoSpaceArmKind = AutoSpaceArmKind.AUTO_SPACE_ARM_NONE,
)

// endregion

// region Composing slice (9 ops)

fun RustEngineBridge.composingStart(
    text: String,
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload = com.siansiansu.taigikeyboard.engine.proto.Start
        .newBuilder()
        .setText(text)
        .build()
    return composingDispatch(
        methodSetter = { it.start = payload },
        op = "composingStart",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
    )
}

fun RustEngineBridge.composingAppend(
    ch: String,
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload = com.siansiansu.taigikeyboard.engine.proto.Append
        .newBuilder()
        .setChar(ch)
        .build()
    return composingDispatch(
        methodSetter = { it.append = payload },
        op = "composingAppend",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
    )
}

// Separator hyphen distinguishes raw "tai-uan" from "taiuan", which changes the candidate trie key.
fun RustEngineBridge.composingAppendHyphen(
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload = com.siansiansu.taigikeyboard.engine.proto.AppendHyphen
        .newBuilder()
        .build()
    return composingDispatch(
        methodSetter = { it.appendHyphen = payload },
        op = "composingAppendHyphen",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
    )
}

// One TPS key — the engine adjusts it against the pending tail, applies any
// replacement of the previous glyph and inserts it; " " is the syllable
// separator, a no-op (no effects) where the rule refuses it.
fun RustEngineBridge.composingTpsKey(
    key: String,
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload = com.siansiansu.taigikeyboard.engine.proto.TpsKey
        .newBuilder()
        .setKey(key)
        .build()
    return composingDispatch(
        methodSetter = { it.tpsKey = payload },
        op = "composingTpsKey",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
    )
}

// The ↻ key: one ring per board key (label, then its long-press list); the engine turns the glyph
// before the caret into the next member of its ring, as typed — a no-op (no effects) when no ring
// holds it.
fun RustEngineBridge.composingTpsCycle(
    rings: List<List<String>>,
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload =
        com.siansiansu.taigikeyboard.engine.proto.TpsCycle
            .newBuilder()
            .addAllRings(
                rings.map { members ->
                    com.siansiansu.taigikeyboard.engine.proto.TpsCycleRing
                        .newBuilder()
                        .addAllMembers(members)
                        .build()
                },
            ).build()
    return composingDispatch(
        methodSetter = { it.tpsCycle = payload },
        op = "composingTpsCycle",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
    )
}

// Engine owns the delete-to-empty → Idle transition and the 1-char delete path that must not eat document text.
fun RustEngineBridge.composingDeleteBackward(
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload = com.siansiansu.taigikeyboard.engine.proto.DeleteBackward
        .newBuilder()
        .build()
    return composingDispatch(
        methodSetter = { it.deleteBackward = payload },
        op = "composingDeleteBackward",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
    )
}

fun RustEngineBridge.composingMoveCaret(
    right: Boolean,
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload = com.siansiansu.taigikeyboard.engine.proto.MoveCaret
        .newBuilder()
        .setDirection(
            if (right) {
                com.siansiansu.taigikeyboard.engine.proto.CaretDirection.CARET_DIRECTION_RIGHT
            } else {
                com.siansiansu.taigikeyboard.engine.proto.CaretDirection.CARET_DIRECTION_LEFT
            },
        ).build()
    return composingDispatch(
        methodSetter = { it.moveCaret = payload },
        op = "composingMoveCaret",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
    )
}

// Atomically inserts or removes a single ASCII `-` immediately before `suffix` at the end of the
// pending tail and places the caret at the end, emitting one UpdatePreedit + RefreshCandidates.
fun RustEngineBridge.composingEditBoundaryBeforeSuffix(
    suffix: String,
    remove: Boolean,
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload = com.siansiansu.taigikeyboard.engine.proto.EditBoundaryBeforeSuffix
        .newBuilder()
        .setSuffix(suffix)
        .setRemove(remove)
        .build()
    return composingDispatch(
        methodSetter = { it.editBoundaryBeforeSuffix = payload },
        op = "composingEditBoundaryBeforeSuffix",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
    )
}

// The engine commits the whole composition
// (`combined_display(nailed, pending, config)`), not the literal keystrokes,
// and answers its auto-space verdict (`finalized_composition_resolution`).
// Mirrors iOS `RustEngineBridge.composingCommitRaw`.
fun RustEngineBridge.composingCommitRaw(
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
    hostCursor: HostCursorContext? = null,
): ContinuousCommitResult {
    val request = com.siansiansu.taigikeyboard.engine.proto.CommitRaw
        .newBuilder()
        .build()
    val payload = composingProtoRoundtrip(
        methodSetter = { it.commitRaw = request },
        op = "composingCommitRaw",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
        hostCursor = hostCursor,
    ) ?: return ContinuousCommitResult.FAILED
    // Idle → no `commit` → UNSPECIFIED → ignored.
    return ContinuousCommitResult(
        transition = synthComposing(payload),
        outcome = ContinuousCommitOutcome.from(payload.commit),
    )
}

// Commits the preedit and inserts the external string (space / Enter / punctuation) atomically, to avoid flicker.
// E.g. an emoji tap mid-composition: the engine commits the rendered
// composition first, then inserts `text`.
fun RustEngineBridge.composingCommitPreeditThenInsertExternal(
    text: String,
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
    hostCursor: HostCursorContext? = null,
): ContinuousCommitResult {
    val payload = com.siansiansu.taigikeyboard.engine.proto
        .CommitPreeditThenInsertExternal
        .newBuilder()
        .setText(text)
        .build()
    val response = composingProtoRoundtrip(
        methodSetter = { it.commitPreeditThenInsertExternal = payload },
        op = "composingCommitPreeditThenInsertExternal",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
        hostCursor = hostCursor,
    ) ?: return ContinuousCommitResult.FAILED
    return ContinuousCommitResult(
        transition = synthComposing(response),
        outcome = ContinuousCommitOutcome.from(response.commit),
    )
}

fun RustEngineBridge.composingReset(
    generation: Long,
    nextWordContext: NextWordContext? = null,
): ComposingTransition {
    val payload = com.siansiansu.taigikeyboard.engine.proto.Reset
        .newBuilder()
        .build()
    return composingDispatch(
        methodSetter = { it.reset = payload },
        op = "composingReset",
        generation = generation,
        nextWordContext = nextWordContext,
        config = null,
    )
}

// endregion
// region Continuous-input (2 ops)

/**
 * Read-only candidate query for the current `Phase::Continuous { raw }`.
 * Caller MUST share the active composing-session generation — FetchAtPos
 * is read-only and bumping generation would reset engine state before
 * the fetch (`engine/composing/src/requests.rs::query`).
 *
 * The user's own data is not among the arguments: the engine reads its
 * stores itself and ranks in the same call
 * (`docs/architecture/user-data-engine-roadmap.md` P8b). `nowMs` is the
 * clock its recency ranking reads. Mirrors desktop-core
 * `engine::composing::fetch_at_pos`.
 */
fun RustEngineBridge.composingFetchAtPos(
    // Built once by the caller (`continuousAppConfig`) from
    // one snapshot of the live settings; its `dictionarySources` is the
    // fetch's source filter.
    config: AppConfig,
    generation: Long,
    nowMs: Long,
    // §34/S22 — invert of the Show Typed Text First setting. Default `false` = show
    // (proto3-absent sentinel → engine prepends the literal-roman
    // candidate, the pre-toggle always-on behaviour for callers/tests).
    literalRomanCandidateDisabled: Boolean = false,
): List<ContinuousCandidate> {
    val payload = com.siansiansu.taigikeyboard.engine.proto.FetchAtPos
        .newBuilder()
        .setNowMs(nowMs)
        .setLiteralRomanCandidateDisabled(literalRomanCandidateDisabled)
        .build()
    return composingFetchDispatch(
        methodSetter = { it.fetchAtPos = payload },
        op = "composingFetchAtPos",
        generation = generation,
        config = config,
    )
}

/**
 * Commit a candidate segment in `Phase::Continuous`. The pick MUST come from
 * a [ContinuousCandidate] returned by an immediately
 * preceding [composingFetchAtPos] call — mismatched values mis-align the
 * committed segment. `consumedBytes >= pending.utf8.size` makes a final
 * commit (exit to Idle); anything less nails the segment, writing nothing
 * (Model B). The engine resolves the document text from the pick's scripts
 * under [settings] and counts the pick itself (R5). Mirrors iOS
 * `RustEngineBridge.composingCommitContinuous`.
 */
fun RustEngineBridge.composingCommitContinuous(
    pick: ContinuousPick,
    settings: EngineSettings,
    generation: Long,
    nextWordContext: NextWordContext? = null,
    hostCursor: HostCursorContext? = null,
): ContinuousCommitResult {
    val request = pick.toRequest()
    val payload = composingProtoRoundtrip(
        methodSetter = { it.commitContinuous = request },
        op = "composingCommitContinuous",
        generation = generation,
        nextWordContext = nextWordContext,
        config = continuousAppConfig(settings),
        hostCursor = hostCursor,
    ) ?: return ContinuousCommitResult.FAILED
    // Always set on this path; an absent one reads as UNSPECIFIED → ignored.
    return ContinuousCommitResult(
        transition = synthComposing(payload),
        outcome = ContinuousCommitOutcome.from(payload.commit),
    )
}

// endregion
// region NextWord prediction tap (1 op) — D1

/**
 * Resolve a NextWord prediction tap. The engine answers the document text
 * under [settings] and counts the usage itself; the composition is left as
 * it is, so the response's snapshot carries nothing to replay. `null` when
 * the engine wrote nothing (IGNORED, or a failed round-trip). Mirrors iOS
 * `RustEngineBridge.composingCommitPrediction`.
 */
fun RustEngineBridge.composingCommitPrediction(
    pick: PredictionPick,
    settings: EngineSettings,
    generation: Long,
    hostCursor: HostCursorContext? = null,
): PredictionCommit? {
    val request = pick.toRequest()
    val payload = composingProtoRoundtrip(
        methodSetter = { it.commitPrediction = request },
        op = "composingCommitPrediction",
        generation = generation,
        config = continuousAppConfig(settings),
        hostCursor = hostCursor,
    ) ?: return null
    val outcome = ContinuousCommitOutcome.from(payload.commit)
    if (outcome !is ContinuousCommitOutcome.Finalized) return null
    return PredictionCommit(
        text = payload.commit.documentText,
        earnsAutoSpace = outcome.earnsAutoSpace,
        swallowsPrecedingAutoSpace = outcome.swallowsPrecedingAutoSpace,
        prependsLeadingSpace = outcome.prependsLeadingSpace,
        appendsTrailingSpace = outcome.appendsTrailingSpace,
        nextArm = outcome.nextArm,
    )
}

// endregion
// region Auto-space idle ops (tags 47–49; auto-space revamp D9–D10, D13)

fun RustEngineBridge.composingResolveIdleKey(
    text: String,
    isBareSpace: Boolean,
    isExternalText: Boolean,
    settings: EngineSettings,
    generation: Long,
    hostCursor: HostCursorContext? = null,
): IdleAutoSpaceResolution {
    val req =
        ResolveIdleKey
            .newBuilder()
            .setText(text)
            .setIsBareSpace(isBareSpace)
            .setIsExternalText(isExternalText)
            .build()
    val payload =
        composingProtoRoundtrip(
            methodSetter = { it.resolveIdleKey = req },
            op = "composingResolveIdleKey",
            generation = generation,
            config = continuousAppConfig(settings),
            hostCursor = hostCursor,
        ) ?: return IdleAutoSpaceResolution.NONE
    return if (payload.hasIdleAutoSpace()) {
        IdleAutoSpaceResolution.from(payload.idleAutoSpace)
    } else {
        IdleAutoSpaceResolution.NONE
    }
}

fun RustEngineBridge.composingDisarmAutoSpace(generation: Long) {
    val req = DisarmAutoSpace.newBuilder().build()
    composingProtoRoundtrip(
        methodSetter = { it.disarmAutoSpace = req },
        op = "composingDisarmAutoSpace",
        generation = generation,
        config = null,
    )
}

fun RustEngineBridge.composingRecordExternalCommit(
    text: String,
    settings: EngineSettings,
    generation: Long,
) {
    val req = RecordExternalCommit.newBuilder().setText(text).build()
    composingProtoRoundtrip(
        methodSetter = { it.recordExternalCommit = req },
        op = "composingRecordExternalCommit",
        generation = generation,
        config = continuousAppConfig(settings),
    )
}

// endregion
// region Private dispatch

/**
 * Encode → FFI roundtrip → decode for the composing slice. Returns the
 * raw `ComposingResponse` proto so callers that need access to the
 * `continuous` carrier (FetchAtPos) can reach it without a second
 * dispatch. Generation is passed through verbatim — composing-slice
 * generation bumping is owned by `ComposingManager.bumpGeneration()`,
 * not this layer.
 */
private inline fun composingProtoRoundtrip(
    methodSetter: (ComposingRequest.Builder) -> Unit,
    op: String,
    generation: Long,
    config: AppConfig?,
    nextWordContext: NextWordContext? = null,
    hostCursor: HostCursorContext? = null,
): ComposingResponse? {
    val composingBuilder = ComposingRequest.newBuilder()
    methodSetter(composingBuilder)
    if (nextWordContext != null) composingBuilder.nextWordContext = nextWordContext
    if (hostCursor != null) composingBuilder.hostCursor = hostCursor.toProto()
    val composingRequest = composingBuilder.build()
    val response = RustEngineBridge.dispatch(op) {
        setGeneration(generation)
        setComposing(composingRequest)
        if (config != null) {
            configSnapshot = config
        }
        RustEngineBridge.backend.tdebug("RustEngineBridge") {
            "[FFI->] fn=composingDispatch op=$op id=$id generation=$generation"
        }
    } ?: return null
    if (!response.hasComposing()) {
        RustEngineBridge.recordFailure(op, "missing composing payload")
        return null
    }
    return response.composing
}

private inline fun composingDispatch(
    methodSetter: (ComposingRequest.Builder) -> Unit,
    op: String,
    generation: Long,
    config: AppConfig?,
    nextWordContext: NextWordContext?,
): ComposingTransition {
    val payload = composingProtoRoundtrip(methodSetter, op, generation, config, nextWordContext)
        ?: return ComposingTransition.NOOP
    val transition = synthComposing(payload)
    RustEngineBridge.backend.tdebug("RustEngineBridge") {
        "[FFI<-] fn=composingDispatch op=$op effects=${transition.effects.size} composing=${transition.isComposing}"
    }
    return transition
}

/**
 * Phase 6 FetchAtPos dispatcher: the candidates read off
 * `ComposingResponse.continuous`. Empty when the round-trip failed, when
 * `Phase::Continuous` was not active (the carrier absent — e.g. a generation
 * a `bumpGeneration` has since replaced), or when nothing matched: each is
 * "no candidates this frame".
 */
private inline fun composingFetchDispatch(
    methodSetter: (ComposingRequest.Builder) -> Unit,
    op: String,
    generation: Long,
    config: AppConfig?,
): List<ContinuousCandidate> {
    val payload = composingProtoRoundtrip(methodSetter, op, generation, config)
        ?: return emptyList()
    // FetchAtPos is read-only: the response carries no effects and the
    // platform mirrors nothing from it, so only the candidate carrier is
    // decoded (no `synthComposing` walk per fetch).
    val candidates: List<ContinuousCandidate> = if (payload.hasContinuous()) {
        val listingToken = payload.continuous.listingToken.takeIf { it != 0L }
        payload.continuous.candidatesList.map { msg ->
            // v3.5.8 Phase 9 Item 5 — `hanji` is proto3 `optional`;
            // protobuf-javalite exposes presence via `hasHanji()`.
            // Map absent → `null` (NOT empty string) so the
            // bridge data class's `hanji: String?` carries the
            // wire-absent distinction faithfully (hanji-less candidate).
            ContinuousCandidate(
                consumedSpanEnd = msg.consumedSpanEnd,
                syllableCount = msg.syllableCount,
                displayText = msg.displayText,
                roman = msg.roman,
                hanji = if (msg.hasHanji()) msg.hanji else null,
                canonicalTl = msg.canonicalTl,
                tpsText = msg.tpsText,
                cellScript = msg.cellScript,
                listingToken = listingToken,
            )
        }
    } else {
        emptyList()
    }
    RustEngineBridge.backend.tdebug("RustEngineBridge") {
        val count = candidates.size
        "[FFI<-] fn=composingFetchDispatch op=$op candidates=$count"
    }
    return candidates
}

private fun synthComposing(proto: ComposingResponse): ComposingTransition {
    // Effect contract is exhaustive — every emitted Effect.kind maps to a
    // Kotlin case. The InputConnection-bound effects route through
    // DefaultComposingDelegate; the next-word decision routes through
    // SmartbarManager.dispatchComposingNextWordDecision via the
    // nextWordRouter sibling on ComposingManager.
    val effects: List<ComposingTransition.Effect> = proto.effectList.mapNotNull { eff ->
        when {
            eff.hasUpdatePreedit() -> {
                ComposingTransition.Effect.UpdatePreedit(eff.updatePreedit.display, eff.updatePreedit.caretUtf16)
            }

            eff.hasClearPreeditWithoutCommit() -> {
                ComposingTransition.Effect.ClearPreeditWithoutCommit
            }

            eff.hasCommitTextReplacingPreedit() -> {
                ComposingTransition.Effect.CommitTextReplacingPreedit(
                    eff.commitTextReplacingPreedit.text,
                )
            }

            eff.hasClearCandidates() -> {
                ComposingTransition.Effect.ClearCandidates
            }

            eff.hasRefreshCandidates() -> {
                ComposingTransition.Effect.RefreshCandidates
            }

            eff.hasResetCandidateContext() -> {
                ComposingTransition.Effect.ResetCandidateContext
            }

            eff.hasNextWordDecided() -> {
                ComposingTransition.Effect.NextWordDecided(synthDecideResult(eff.nextWordDecided))
            }

            // Composing-to-engine handshakes: the engine applies or drops them
            // before answering, so one here is an engine bug.
            eff.hasNextWordWordSelected() ||
                eff.hasNextWordClearForNewComposing() -> {
                RustEngineBridge.backend.e(
                    "RustEngineBridge",
                    "composing answer carried an unapplied next-word handshake",
                )
                null
            }

            else -> {
                null
            }
        }
    }
    return ComposingTransition(
        rawInput = proto.preedit.rawInput,
        displayText = proto.preedit.displayText,
        effects = effects,
        isComposing = proto.isComposing,
        caretUtf16 = if (proto.hasPreedit()) proto.preedit.caretUtf16 else 0,
        rawCaretBytes = if (proto.hasPreedit()) proto.preedit.rawCaret else 0,
    )
}

// endregion
