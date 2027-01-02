// Android platform shell for the Rust composing engine (engine/composing crate): pipes Intent → Effect into
// InputConnection. State lives in the Rust singleton EngineHandle; this layer only mirrors the latest
// raw/display/isComposing into 3 StateFlows for sync callers (.value) and Compose
// observers, without rebuilding the state machine. bumpGeneration fires from
// onStartInputView on a new editor so Rust can detect an input-context change; a same-editor restart
// keeps the manager and reconciles it against the host (reconcileWithHost).

package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.ComposingTransition
import com.siansiansu.taigikeyboard.engine.ContinuousCandidate
import com.siansiansu.taigikeyboard.engine.ContinuousCommitOutcome
import com.siansiansu.taigikeyboard.engine.ContinuousPick
import com.siansiansu.taigikeyboard.engine.HostCursorContext
import com.siansiansu.taigikeyboard.engine.IdleAutoSpaceResolution
import com.siansiansu.taigikeyboard.engine.NextWordDecideResult
import com.siansiansu.taigikeyboard.engine.PredictionCommit
import com.siansiansu.taigikeyboard.engine.PredictionPick
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.composingAppend
import com.siansiansu.taigikeyboard.engine.composingAppendHyphen
import com.siansiansu.taigikeyboard.engine.composingCommitContinuous
import com.siansiansu.taigikeyboard.engine.composingCommitPrediction
import com.siansiansu.taigikeyboard.engine.composingCommitPreeditThenInsertExternal
import com.siansiansu.taigikeyboard.engine.composingCommitRaw
import com.siansiansu.taigikeyboard.engine.composingDeleteBackward
import com.siansiansu.taigikeyboard.engine.composingDisarmAutoSpace
import com.siansiansu.taigikeyboard.engine.composingEditBoundaryBeforeSuffix
import com.siansiansu.taigikeyboard.engine.composingFetchAtPos
import com.siansiansu.taigikeyboard.engine.composingMoveCaret
import com.siansiansu.taigikeyboard.engine.composingRecordExternalCommit
import com.siansiansu.taigikeyboard.engine.composingReset
import com.siansiansu.taigikeyboard.engine.composingResolveIdleKey
import com.siansiansu.taigikeyboard.engine.composingStart
import com.siansiansu.taigikeyboard.engine.composingTpsCycle
import com.siansiansu.taigikeyboard.engine.composingTpsKey
import com.siansiansu.taigikeyboard.engine.continuousAppConfig
import com.siansiansu.taigikeyboard.engine.proto.NextWordContext
import com.siansiansu.taigikeyboard.ime.core.logging.LoggerBackend
import com.siansiansu.taigikeyboard.ime.core.logging.NullLoggerBackend
import com.siansiansu.taigikeyboard.ime.core.logging.tdebug
import com.siansiansu.taigikeyboard.ime.settings.EngineSettingsProvider
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.util.concurrent.atomic.AtomicLong

/**
 * Android platform wrapper around the Rust shared-core composing engine
 * (`engine/composing` crate, accessed via `RustEngineBridge.composing*`).
 *
 * Engine state (phase + raw input) lives inside
 * the Rust singleton EngineHandle; this wrapper:
 * - mirrors the latest response into per-field [StateFlow]s
 *   ([rawInput] / [displayText] / [isComposing])
 *   so existing synchronous callers (TextInputManager,
 *   CandidateUpdateCoordinator, SmartbarManager, CandidateClickHandler)
 *   keep their `.value`-equivalent read shape while future Compose
 *   observers can `collectAsStateWithLifecycle()` on the same flows,
 * - dispatches the bridge-emitted `Effect[]` through [ComposingDelegate]
 *   in proto-list order against the live [InputConnection],
 * - encodes the documented Android divergence for the 1-char delete path
 *   (plan §5b.1): query state first, route through `composingReset` when
 *   the buffer holds exactly one character so `deleteSurroundingText` does
 *   NOT remove a pre-existing document char.
 *
 * Lifecycle: [bumpGeneration] is called from
 * `TextInputManager.onStartInputView(restarting=false)` (commit 11) when a
 * real input-context change occurs. Engine compares incoming generation to
 * its last-seen and silently drops state on mismatch (no effects emitted
 * from the drop itself; the request's own effects then apply against
 * fresh state).
 */
class ComposingManager(
    private val settingsProvider: EngineSettingsProvider,
    private val delegate: ComposingDelegate = DefaultComposingDelegate,
    // Runs the composition's next-word decision (`ComposingTransition.Effect.NextWordDecided`: the
    // engine applied the commit's, unnail's or abort's next-word handshake in the composing call) on
    // `NextWordController`, at its place in the effect list. A no-op for tests and non-IME callers.
    private val nextWordRouter: (NextWordDecideResult) -> Unit = {},
    // The next-word envelope (`NextWordController.requestContext`) sent with every request that
    // can commit, nail or reset, so the engine applies the composition's next-word handshake in
    // the same call and answers `NextWordDecided`. `null` (tests), the engine drops the handshake.
    private val nextWordContext: () -> NextWordContext? = { null },
    private val isCompositionCaretArmed: () -> Boolean = { false },
    private val isCompositionCaretVerified: () -> Boolean = { false },
    private val onCompositionEnded: () -> Unit = {},
    private val logger: LoggerBackend = NullLoggerBackend,
) {
    /** Exact UTF-16 length and swallow flag written by the most recent commit effect (for caret-anchor math). */
    @Volatile
    var lastCommitWrittenLength: Int = 0
        private set

    @Volatile
    var lastCommitSwallowedSpace: Boolean = false
        private set

    /** Host-applied UTF-16 caret offset inside the active preedit (`displayText`). */
    @Volatile
    var composingCaretUtf16: Int = 0
        private set

    /** Engine-reported UTF-16 caret offset inside `displayText` (used for `StateToken`). */
    @Volatile
    var engineCaretUtf16: Int = 0
        private set

    /** UTF-8 byte offset of the caret inside the pending raw tail (`rawInput`). */
    @Volatile
    var rawCaretBytes: Int = 0
        private set

    val isCaretAtEnd: Boolean
        get() = rawCaretBytes == _rawInput.value.toByteArray(Charsets.UTF_8).size

    // Engine-mirror state: 3 MutableStateFlow, public read-only StateFlow surface; sync getters read `.value`.
    // CROSS-PLATFORM PAIR — mirrors iOS `ComposingManager.swift` @Observable mirror.
    private val _rawInput = MutableStateFlow("")
    val rawInput: StateFlow<String> = _rawInput.asStateFlow()

    private val _displayText = MutableStateFlow("")
    val displayText: StateFlow<String> = _displayText.asStateFlow()

    private val _isComposing = MutableStateFlow(false)
    val isComposing: StateFlow<Boolean> = _isComposing.asStateFlow()

    /**
     * Generation source. Lives on the companion so it survives
     * `ComposingManager` reconstruction across `onStartInputView` calls.
     * Engine-side `last_generation` is also process-singleton; both must
     * be monotonic in the same address space so the generation-mismatch
     * silent-drop semantics actually fire on real input-context changes.
     */
    private val currentGeneration: Long
        get() = sharedGeneration.get()

    /**
     * Value snapshot of the composing state a worker-side candidate fetch is
     * computed against: the raw buffer (`null` when not composing), displayed
     * preedit text, engine-reported UTF-16 caret, UTF-8 raw caret
     * (disambiguates hidden tone digits such as `ka2|` vs `ka|2`), and the
     * input-context generation. Two tokens compare equal iff a result fetched
     * under one is still valid to publish or tap under the other.
     */
    data class StateToken(
        val rawInput: String?,
        val displayText: String = "",
        val engineCaretUtf16: Int = 0,
        val rawCaretBytes: Int = 0,
        val generation: Long,
    )

    fun stateToken(): StateToken =
        StateToken(
            rawInput = getRawInput(),
            displayText = if (_isComposing.value) _displayText.value else "",
            engineCaretUtf16 = if (_isComposing.value) engineCaretUtf16 else 0,
            rawCaretBytes = if (_isComposing.value) rawCaretBytes else 0,
            generation = currentGeneration,
        )

    /**
     * `true` while the manager is dispatching effects from a self-driven
     * commit. Suppresses redundant generation bumps from `textWillChange`
     * / `onUpdateSelection` firing on candidate taps / self-commits.
     * Platform suppression flag — not view state — so kept as `@Volatile`
     * rather than wrapped in StateFlow.
     */
    @Volatile
    var selfCommitInProgress: Boolean = false
        internal set

    fun isComposing(): Boolean = _isComposing.value

    fun getRawInput(): String? = if (_isComposing.value) _rawInput.value else null

    fun getComposingText(): String? = if (_isComposing.value) _displayText.value.ifEmpty { _rawInput.value } else null

    /**
     * Bump on real input-context change. Engine drops state silently on the
     * next request, so the mirror is zeroed here too — a mirror still
     * claiming "composing" after a bump would let [reconcileWithHost] keep a
     * composition the engine has already discarded (Codex post-impl,
     * 2026-09-12). Wired by
     * [com.siansiansu.taigikeyboard.ime.text.TextInputManager] in commit 11.
     *
     * Process-singleton via companion `AtomicLong` so it survives
     * `ComposingManager` reconstruction.
     */
    fun bumpGeneration() {
        _rawInput.value = ""
        _displayText.value = ""
        _isComposing.value = false
        composingCaretUtf16 = 0
        engineCaretUtf16 = 0
        rawCaretBytes = 0
        onCompositionEnded()
        sharedGeneration.incrementAndGet()
    }

    /**
     * Keyboard hidden: `InputMethodService.onFinishInputView` has already
     * run `finishComposingText()`, so the host keeps the preedit as plain
     * text (LatinIME `finishInput` convention). Drop the mirror so the
     * host's follow-up `-1/-1` report cannot let [reconcileWithHost]
     * re-mark that text, which the next show's region clear would delete
     * (USER device report 2026-10-12, `tsit` lost on re-show).
     */
    fun onInputViewFinished() {
        if (_isComposing.value) bumpGeneration()
    }

    companion object {
        private const val TAG = "ComposingManager"

        // Starts at 1; first bump → 2. Engine-side `last_generation`
        // initializes to 0 so the very first request is already a
        // mismatch (silent reset of fresh engine = no-op).
        private val sharedGeneration: AtomicLong = AtomicLong(1L)
    }

    // region Intent dispatch API

    fun startComposing(
        char: String,
        ic: InputConnection,
    ) {
        logger.tdebug(TAG) { "[COMPOSE] fn=startComposing char='$char'" }
        val settings = settingsProvider.current
        applyTransition(
            RustEngineBridge.composingStart(
                char,
                settings,
                currentGeneration,
                nextWordContext(),
            ),
            ic,
        )
    }

    fun appendCharacter(
        char: String,
        ic: InputConnection,
    ) {
        logger.tdebug(TAG) { "[COMPOSE] fn=appendCharacter char='$char'" }
        val settings = settingsProvider.current
        applyTransition(
            RustEngineBridge.composingAppend(
                char,
                settings,
                currentGeneration,
                nextWordContext(),
            ),
            ic,
        )
    }

    fun appendHyphen(ic: InputConnection) {
        logger.tdebug(TAG) { "[COMPOSE] fn=appendHyphen" }
        val settings = settingsProvider.current
        applyTransition(
            RustEngineBridge.composingAppendHyphen(
                settings,
                currentGeneration,
                nextWordContext(),
            ),
            ic,
        )
    }

    /**
     * One TPS key, idle or composing: the engine applies the TPS auto-correct
     * and inserts it. Returns `false` when the engine refused the key — a
     * Space the syllable-separator rule turns down — so the caller handles it.
     */
    fun tpsKey(
        key: String,
        ic: InputConnection,
    ): Boolean {
        logger.tdebug(TAG) { "[COMPOSE] fn=tpsKey key='$key'" }
        val transition =
            RustEngineBridge.composingTpsKey(
                key,
                settingsProvider.current,
                currentGeneration,
                nextWordContext(),
            )
        applyTransition(transition, ic)
        return transition.effects.isNotEmpty()
    }

    /**
     * The ↻ key while composing: the engine turns the glyph before the caret into the next member of its
     * ring, as typed (`TpsCycle`). Returns `false` when a glyph in no ring changed nothing (no effects).
     * iOS `ComposingManager.tpsCycle`.
     */
    fun tpsCycle(
        rings: List<List<String>>,
        ic: InputConnection,
    ): Boolean {
        logger.tdebug(TAG) { "[COMPOSE] fn=tpsCycle rings=${rings.size}" }
        val transition =
            RustEngineBridge.composingTpsCycle(
                rings,
                settingsProvider.current,
                currentGeneration,
                nextWordContext(),
            )
        applyTransition(transition, ic)
        return transition.effects.isNotEmpty()
    }

    /**
     * Delete one grapheme. Returns `true` if the wrapper consumed the key.
     *
     * **Model B** (v3.5.8 Phase 9, Codex pre-impl point 5): route ALL
     * composing backspace to the engine. The engine never deletes from the
     * document on backspace (the composition lives only in the marked
     * region), and `Continuous { raw: "", nailed: [...] }` is a valid
     * live state where the next backspace must **unnail** the last segment.
     * The old `_rawInput.value.isEmpty()` early-return wrongly let that key
     * fall through to the host (deleting a real document char); the
     * `length == 1` reset shortcut would wrongly abort the whole
     * composition when a nailed prefix exists.
     *
     * The engine owns every sub-case (pending shrink / unnail / exit).
     */
    fun moveCaret(
        ic: InputConnection,
        right: Boolean,
    ): Boolean {
        if (!_isComposing.value) return false
        val transition = RustEngineBridge.composingMoveCaret(right, settingsProvider.current, currentGeneration, nextWordContext())
        val asksRefresh = transition.effects.any { it is ComposingTransition.Effect.RefreshCandidates }
        applyTransition(transition, ic)
        return asksRefresh
    }

    /**
     * Atomically inserts or removes a single `-` immediately before [suffix]
     * at the end of the pending tail and places the caret at the end. Returns
     * whether the engine requested a candidate refresh.
     */
    fun editBoundaryBeforeSuffix(
        suffix: String,
        remove: Boolean,
        ic: InputConnection,
    ): Boolean {
        if (!_isComposing.value) return false
        val transition = RustEngineBridge.composingEditBoundaryBeforeSuffix(
            suffix = suffix,
            remove = remove,
            settings = settingsProvider.current,
            generation = currentGeneration,
            nextWordContext = nextWordContext(),
        )
        val asksRefresh = transition.effects.any { it is ComposingTransition.Effect.RefreshCandidates }
        applyTransition(transition, ic)
        return asksRefresh
    }

    fun deleteBackward(ic: InputConnection): Boolean {
        logger.tdebug(TAG) { "[COMPOSE] fn=deleteBackward" }
        if (!_isComposing.value) return false
        val settings = settingsProvider.current
        applyTransition(
            RustEngineBridge.composingDeleteBackward(
                settings,
                currentGeneration,
                nextWordContext(),
            ),
            ic,
        )
        return true
    }

    /**
     * Returns what the commit did ([ContinuousCommitOutcome.Finalized] carries
     * the engine's auto-space verdict for the Enter key).
     */
    fun commitComposition(ic: InputConnection): ContinuousCommitOutcome {
        logger.tdebug(TAG) { "[COMPOSE] fn=commitComposition" }
        if (!_isComposing.value) return ContinuousCommitOutcome.Ignored
        val caretArmed = isCompositionCaretArmed()
        val hostCursor =
            probeHostCursorContext(
                ic,
                _displayText.value,
                caretArmed,
                composingCaretUtf16,
                promoteOwnNbsp = isCompositionCaretVerified(),
            )
        val result = RustEngineBridge.composingCommitRaw(
            settingsProvider.current,
            currentGeneration,
            nextWordContext(),
            hostCursor = hostCursor,
        )
        val finalized = result.outcome as? ContinuousCommitOutcome.Finalized
        applyAsSelfCommit(
            result.transition,
            ic,
            swallowPrecedingAutoSpace = finalized?.swallowsPrecedingAutoSpace == true,
            prependLeadingSpace = finalized?.prependsLeadingSpace == true,
        )
        return result.outcome
    }

    fun commitPreeditThenInsertExternal(
        text: String,
        ic: InputConnection,
        hostCursor: HostCursorContext? = null,
    ): ContinuousCommitOutcome {
        logger.tdebug(TAG) { "[COMPOSE] fn=commitPreeditThenInsertExternal len=${text.length}" }
        val settings = settingsProvider.current
        val resolvedHostCursor =
            hostCursor
                ?: if (_isComposing.value) {
                    val caretArmed = isCompositionCaretArmed()
                    probeHostCursorContext(
                        ic,
                        _displayText.value,
                        caretArmed,
                        composingCaretUtf16,
                        promoteOwnNbsp = isCompositionCaretVerified(),
                    )
                } else {
                    null
                }
        val result = RustEngineBridge.composingCommitPreeditThenInsertExternal(
            text,
            settings,
            currentGeneration,
            nextWordContext(),
            hostCursor = resolvedHostCursor,
        )
        val finalized = result.outcome as? ContinuousCommitOutcome.Finalized
        applyAsSelfCommit(
            result.transition,
            ic,
            swallowPrecedingAutoSpace = finalized?.swallowsPrecedingAutoSpace == true,
            prependLeadingSpace = finalized?.prependsLeadingSpace == true,
        )
        return result.outcome
    }

    fun reset(ic: InputConnection) {
        logger.tdebug(TAG) { "[COMPOSE] fn=reset" }
        applyAsSelfCommit(
            RustEngineBridge.composingReset(currentGeneration, nextWordContext()),
            ic,
        )
    }

    // region Continuous-input platform integration (v3.5.8)

    /**
     * Span-local candidate query for the current `Phase::Continuous { raw }`.
     * Read-only; engine returns the candidate set in score-desc order.
     * Returns `emptyList()` when not in Continuous phase, when no syllable
     * inventory is installed, or when the FST returns no hits — the caller
     * cannot distinguish these cases. Graceful degrade is OK because the
     * lexicon path handles the same input via its own search.
     *
     * One fetch: the engine reads the user's own data itself — the counts,
     * the custom dictionary (unless the setting turns it off) and the learned
     * phrases — and ranks in the same call
     * (`docs/architecture/user-data-engine-roadmap.md` P8b). `nowMs` is the
     * clock its recency ranking reads. An FFI failure, or an answer for a
     * generation a `bumpGeneration` has since replaced (an Idle snapshot, no
     * carrier), is "no candidates this frame".
     *
     * CROSS-PLATFORM INVARIANT — mirrors iOS
     * `ComposingManager.fetchContinuousCandidates` and desktop-core `ComposingManager::fetch_candidates`
     * (`desktop/crates/taigi-desktop-core/src/composing/manager.rs`).
     *
     * Android divergence (intentional, per `docs/contributing/cross-platform-alignment.md`
     * §3): iOS and desktop-core run the fetch on the key path's thread and
     * mirror its snapshot; Android runs this function on `Dispatchers.Default`
     * (`CandidateUpdateCoordinator`) so the dictionary scan never blocks a
     * keystroke, and mirrors nothing — `FetchAtPos` is read-only in the
     * engine (no effects, no state change), so there is no transition to
     * apply; the coordinator validates [stateToken] before publishing. Same
     * observable behaviour, different threading model. A GoodTaigi key that picks by
     * position finishes an outstanding fetch on Main
     * (`CandidateUpdateCoordinator.settleTaigiCandidates`).
     *
     * Thread-agnostic: touches only `StateFlow` / atomic state, the volatile
     * prefs cache behind [settingsProvider], and the JNI bridge (the engine
     * serialises internally). Never touches `InputConnection`.
     */
    suspend fun fetchContinuousCandidates(): List<ContinuousCandidate> {
        val settings = settingsProvider.current
        return RustEngineBridge.composingFetchAtPos(
            // Carries the dictionary toggles the Tab3 browse path resolves too
            // (12 source toggles + kautian subcollections) as the fetch's source
            // filter; every dictionary off offers no dictionary candidates (§57).
            config = continuousAppConfig(settings),
            generation = currentGeneration,
            nowMs = System.currentTimeMillis(),
            // §34/S22 — invert of the Show Typed Text First setting.
            literalRomanCandidateDisabled = !settings.isLiteralRomanCandidateEnabled,
        )
    }

    /**
     * Commit one Continuous candidate. The pick MUST come verbatim from a
     * [ContinuousCandidate] returned by an immediately
     * preceding [fetchContinuousCandidates] call.
     *
     * The engine resolves the document text, counts the pick (R5), and
     * answers what the pick did — the outcome callers gate the auto space and
     * the strip refresh on. **Model B** (§10): mid-commit (nail) emits
     * `[UpdatePreedit(whole composition), RefreshCandidates]` and stays
     * Continuous; final-commit
     * (`consumedBytes >= pending.utf8.size`) emits `[CommitTextReplacingPreedit
     * (whole composition), ClearCandidates, ResetCandidateContext,
     * NextWordDecided]` and exits Continuous; a stale generation or a
     * rejected pick emits nothing and answers `Ignored`.
     */
    fun commitContinuous(
        pick: ContinuousPick,
        ic: InputConnection,
    ): ContinuousCommitOutcome {
        logger.tdebug(TAG) {
            "[COMPOSE] fn=commitContinuous script=${pick.script} canonicalLen=${pick.canonicalText.length} consumedBytes=${pick.consumedBytes} syllCount=${pick.syllableCount}"
        }
        val caretArmed = isCompositionCaretArmed()
        val hostCursor =
            probeHostCursorContext(
                ic,
                _displayText.value,
                caretArmed,
                composingCaretUtf16,
                promoteOwnNbsp = isCompositionCaretVerified(),
            )
        val result = RustEngineBridge.composingCommitContinuous(
            pick = pick,
            settings = settingsProvider.current,
            generation = currentGeneration,
            nextWordContext = nextWordContext(),
            hostCursor = hostCursor,
        )
        val finalized = result.outcome as? ContinuousCommitOutcome.Finalized
        selfCommitInProgress = true
        try {
            applyTransition(
                result.transition,
                ic,
                swallowPrecedingAutoSpace = finalized?.swallowsPrecedingAutoSpace == true,
                prependLeadingSpace = finalized?.prependsLeadingSpace == true,
            )
        } finally {
            selfCommitInProgress = false
        }
        return result.outcome
    }

    /**
     * Resolve one NextWord prediction tap (D1): the engine answers what the
     * tap writes into the document and counts the usage itself; the
     * composition is left as it is. `null` → write nothing.
     */
    fun commitPrediction(
        pick: PredictionPick,
        hostCursor: HostCursorContext? = null,
    ): PredictionCommit? {
        logger.tdebug(TAG) { "[COMPOSE] fn=commitPrediction script=${pick.script} romanLen=${pick.roman.length}" }
        return RustEngineBridge.composingCommitPrediction(
            pick = pick,
            settings = settingsProvider.current,
            generation = currentGeneration,
            hostCursor = hostCursor,
        )
    }

    fun resolveIdleKey(
        text: String,
        isBareSpace: Boolean,
        isExternalText: Boolean,
        hostCursor: HostCursorContext?,
    ): IdleAutoSpaceResolution =
        RustEngineBridge.composingResolveIdleKey(
            text = text,
            isBareSpace = isBareSpace,
            isExternalText = isExternalText,
            settings = settingsProvider.current,
            generation = currentGeneration,
            hostCursor = hostCursor,
        )

    fun disarmAutoSpace() {
        RustEngineBridge.composingDisarmAutoSpace(currentGeneration)
    }

    fun recordExternalCommit(text: String) {
        RustEngineBridge.composingRecordExternalCommit(
            text = text,
            settings = settingsProvider.current,
            generation = currentGeneration,
        )
    }

    // endregion

    /**
     * Sync internal cache after the host editor reports no composing region
     * (cursor move via tap, selection change). Bumps the generation so the
     * next intent dispatch causes the engine to silently drop its state.
     * Local cache is cleared immediately so `getComposingText()` returns
     * null right away.
     *
     * Self-commit suppression: if the manager is mid-self-commit, skip —
     * the region clear is the IME's own write, not an external user action.
     */
    fun onExternalComposingRegionCleared() {
        if (selfCommitInProgress) return
        if (!_isComposing.value) return
        bumpGeneration()
    }

    /**
     * Host `onUpdateSelection` entry point. `-1/-1` means the host reports no
     * composing region — but that report may predate the IME's own last
     * `setComposingText` (an app focus / draft-restore selection move sent
     * before it processed our write). Treating every such report as current
     * lost the first key after an IME / app switch (USER report 2026-09-12),
     * so the decision is delegated to [reconcileWithHost].
     */
    fun onHostSelectionUpdate(
        candidatesStart: Int,
        candidatesEnd: Int,
        ic: InputConnection?,
    ) {
        if (hostReportsNoComposingRegion(candidatesStart, candidatesEnd)) reconcileWithHost(ic)
    }

    /**
     * Re-reads the host to decide whether a "no composing region" signal is
     * current. One `getExtractedText` snapshot supplies both the text and
     * the cursor — the report's own selection may predate our write, so it
     * is never used as a coordinate. The snapshot is proxied to the editor
     * after our earlier `setComposingText`, so on hosts that honour the
     * read-after-edit contract a stale report sees the applied preedit; a
     * host that answers from a cache (Chromium UI-thread path, older Compose
     * batches) can only be stale as a whole, which lands on the clear
     * branch ([displayText] is what the last `UpdatePreedit` wrote;
     * `_displayText` is assigned before the effects run, so a host callback
     * re-entering from inside `setComposingText` already compares against
     * the new text). Preedit found around a collapsed cursor, at its own caret → keep
     * state (no generation bump; an in-flight fetch still publishes) and
     * re-assert the composing span over it — the FlorisBoard
     * `setComposingRegion` shape — so a host that really dropped the span
     * composes on again instead of inserting the whole preedit on the next
     * key. Anything else — mismatch, selection, `null` (dead connection or
     * an editor without extraction) — is the pre-existing
     * [onExternalComposingRegionCleared].
     * Remaining heuristic: a cursor at the same place in identical text elsewhere
     * is kept too (`behavioral-invariants.md` §13).
     */
    fun reconcileWithHost(ic: InputConnection?) {
        if (selfCommitInProgress || !_isComposing.value) return
        val expected = _displayText.value
        val region = if (expected.isEmpty()) null else hostPreeditRegion(ic, expected, composingCaretUtf16)
        if (region == null) {
            logger.tdebug(TAG) { "[COMPOSE] fn=reconcileWithHost cleared expectedLen=${expected.length}" }
            onExternalComposingRegionCleared()
            return
        }
        logger.tdebug(TAG) { "[COMPOSE] fn=reconcileWithHost kept region=$region" }
        ic?.setComposingRegion(region.first, region.second)
    }

    // endregion

    private fun applyAsSelfCommit(
        transition: ComposingTransition,
        ic: InputConnection,
        swallowPrecedingAutoSpace: Boolean = false,
        prependLeadingSpace: Boolean = false,
    ) {
        selfCommitInProgress = true
        try {
            applyTransition(
                transition,
                ic,
                swallowPrecedingAutoSpace = swallowPrecedingAutoSpace,
                prependLeadingSpace = prependLeadingSpace,
            )
        } finally {
            selfCommitInProgress = false
        }
    }

    // `internal` so JVM tests can feed a transition without dispatching the
    // engine (JNI); production callers are all inside this class.
    internal fun applyTransition(
        transition: ComposingTransition,
        ic: InputConnection,
        swallowPrecedingAutoSpace: Boolean = false,
        prependLeadingSpace: Boolean = false,
    ) {
        // Snapshot preedit text and caret BEFORE mutating mirror state: DefaultComposingDelegate
        // needs the active preedit prefix to verify `" $markedPrefix"` before clearing it.
        val previousDisplayText = _displayText.value
        val previousCaretUtf16 = composingCaretUtf16
        lastCommitWrittenLength = 0
        lastCommitSwallowedSpace = false

        // Write order: raw → display → isComposing
        // (mirrors iOS @Observable apply() — see CROSS-PLATFORM PAIR note above).
        _rawInput.value = transition.rawInput
        _displayText.value = transition.displayText
        _isComposing.value = transition.isComposing
        rawCaretBytes = if (transition.isComposing) transition.rawCaretBytes else 0
        engineCaretUtf16 =
            if (transition.isComposing) {
                transition.caretUtf16.coerceIn(0, transition.displayText.length)
            } else {
                0
            }
        for (effect in transition.effects) {
            logger.tdebug("ComposingDelegate") {
                "[COMMIT] fn=applyTransition effect=${effect.describeKind()}"
            }
            when (effect) {
                is ComposingTransition.Effect.NextWordDecided -> {
                    nextWordRouter(effect.result)
                }

                is ComposingTransition.Effect.CommitTextReplacingPreedit -> {
                    val textToCommit = if (prependLeadingSpace) " ${effect.text}" else effect.text
                    lastCommitWrittenLength = textToCommit.length
                    lastCommitSwallowedSpace = swallowPrecedingAutoSpace
                    if (swallowPrecedingAutoSpace) {
                        delegate.commitSwallowingPrecedingSpace(textToCommit, previousDisplayText, ic, previousCaretUtf16)
                    } else {
                        delegate.execute(ComposingTransition.Effect.CommitTextReplacingPreedit(textToCommit), ic)
                    }
                }

                is ComposingTransition.Effect.UpdatePreedit -> {
                    // Where the write itself leaves the cursor, for a host callback from inside it.
                    composingCaretUtf16 = effect.display.length
                    composingCaretUtf16 = delegate.updatePreedit(effect, ic, previousDisplayText, previousCaretUtf16).coerceIn(0, effect.display.length)
                }

                else -> {
                    delegate.execute(effect, ic)
                }
            }
        }
        if (!transition.isComposing) {
            composingCaretUtf16 = 0
            engineCaretUtf16 = 0
            rawCaretBytes = 0
            onCompositionEnded()
        }
    }
}

/**
 * One-line debug name for a [ComposingTransition.Effect].
 * Centralises the per-variant pretty-printer used by [ComposingManager.applyTransition]
 * and [DefaultComposingDelegate]; keeping it here means new variants only need
 * one update site for log readability.
 */
private fun ComposingTransition.Effect.describeKind(): String =
    when (this) {
        is ComposingTransition.Effect.UpdatePreedit -> "UpdatePreedit len=${display.length}"
        ComposingTransition.Effect.ClearPreeditWithoutCommit -> "ClearPreeditWithoutCommit"
        is ComposingTransition.Effect.CommitTextReplacingPreedit -> "CommitTextReplacingPreedit len=${text.length}"
        ComposingTransition.Effect.ClearCandidates -> "ClearCandidates"
        ComposingTransition.Effect.RefreshCandidates -> "RefreshCandidates"
        ComposingTransition.Effect.ResetCandidateContext -> "ResetCandidateContext"
        is ComposingTransition.Effect.NextWordDecided -> "NextWordDecided effects=${result.effects.size}"
    }

/**
 * Policy helper: does an `onUpdateSelection` payload indicate the host
 * editor no longer reports a composing region? Both coordinates are `-1`
 * when no region exists.
 */
private fun hostReportsNoComposingRegion(
    candidatesStart: Int,
    candidatesEnd: Int,
): Boolean = candidatesStart == -1 && candidatesEnd == -1

/**
 * Clear the host editor's composing region at the [InputConnection] layer
 * without committing whatever text it contains. Issues
 * `setComposingText("", 1)` then `finishComposingText()` — pre-zero is
 * mandatory because `finishComposingText()` on its own silently commits.
 *
 * Used by bare-IC sites that do NOT route through [ComposingManager.reset]
 * (e.g. `TextInputManager.resetComposingText` when composingManager is
 * null or the keyboard mode bypasses composing).
 *
 * The zero is skipped while the host holds a selection: with no composing
 * span active, `setComposingText` removes the selected characters first
 * (`InputConnection` contract), so a session start would delete a host's
 * initial selection — the basename a file-rename dialog pre-selects. A stale
 * region beside a selection is then kept as plain text:
 * `finishComposingText()` leaves the text as-is. A caller that already read
 * the selection passes [hostHasSelection] to save the synchronous probe.
 */
internal fun clearHostComposingRegion(
    ic: InputConnection?,
    hostHasSelection: Boolean = !ic?.getSelectedText(0).isNullOrEmpty(),
) {
    if (ic == null) return
    if (!hostHasSelection) ic.setComposingText("", 1)
    ic.finishComposingText()
}
