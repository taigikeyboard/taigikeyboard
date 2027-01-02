// Candidate click handler, extracted from SmartbarManager: handles Taigi candidate selection,
// English suggestion replacement, and overlay candidate selection; the engine resolves what a
// Taigi tap writes.

package com.siansiansu.taigikeyboard.ime.text.candidates

import com.siansiansu.taigikeyboard.engine.ContinuousCommitOutcome
import com.siansiansu.taigikeyboard.engine.ContinuousPick
import com.siansiansu.taigikeyboard.engine.HostCursorContext
import com.siansiansu.taigikeyboard.engine.PredictionPick
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind
import com.siansiansu.taigikeyboard.engine.proto.CommitScript
import com.siansiansu.taigikeyboard.engine.proto.IdleAutoSpaceAction
import com.siansiansu.taigikeyboard.ime.core.TaigiKeyboard
import com.siansiansu.taigikeyboard.ime.core.logging.TraceContext
import com.siansiansu.taigikeyboard.ime.core.logging.TraceId
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import com.siansiansu.taigikeyboard.ime.dictionary.TaigiWord
import com.siansiansu.taigikeyboard.ime.text.composing.CaretArmMatch
import com.siansiansu.taigikeyboard.ime.text.composing.charAfterSuppressesTrailingSpace
import com.siansiansu.taigikeyboard.ime.text.composing.firstCluster
import com.siansiansu.taigikeyboard.ime.text.composing.lastCluster
import com.siansiansu.taigikeyboard.ime.text.composing.probeHostCursorContext

/**
 * Handles candidate click events extracted from SmartbarManager.
 *
 * Processes Taigi candidate selection, English suggestion replacement,
 * and overlay suggestion selection.
 */
class CandidateClickHandler(
    private val taigikeyboard: TaigiKeyboard,
    private val getCurrentSuggestions: () -> List<TaigiWord>,
    private val getComposingManager: () -> com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager?,
    private val getPublishedCandidatesToken: () -> com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager.StateToken? = { null },
    private val onClearCandidates: () -> Unit,
    private val onNextWordPrediction: (displayText: String, roman: String) -> Unit,
    /**
     * Schedule a Taigi candidate recompute. Called only after a Continuous
     * mid-commit where the engine's `RefreshCandidates` effect alone is
     * not enough to refresh the strip with the post-commit pending span.
     */
    private val onRequestCandidateRefresh: () -> Unit = {},
) {
    private val logger get() = taigikeyboard.compositionRoot.logger

    /**
     * Handle candidate click from RecyclerView.
     */
    fun handleCandidateClick(
        selectedWord: TaigiWord,
        index: Int,
    ) {
        TraceContext.withTrace(TraceId.next()) {
            logger.debug(TAG) { "[INPUT] fn=handleCandidateClick gesture=candidate-tap" }
            val composingManager = getComposingManager()
            val wasComposing = composingManager?.isComposing() == true
            taigikeyboard.beginInputEvent()
            try {
                if (logger.isDebugEnabled) {
                    val isNextWord = getCurrentSuggestions().firstOrNull()?.id?.let { it < 0 } ?: false
                    logger.d(
                        TAG,
                        "[CLICK-ENTRY] onClick triggered, isNextWordMode=$isNextWord, suggestionsCount=${getCurrentSuggestions().size}",
                    )
                    logger.d(TAG, "[CLICK] index=$index, suggestionsSize=${getCurrentSuggestions().size}")
                }

                val ic = taigikeyboard.currentInputConnection ?: return@withTrace

                // Continuous-input branch routes BEFORE the prediction path.
                // A final commit carries its next-word decision, which the
                // ComposingManager nextWordRouter routes — onNextWordPrediction
                // is intentionally NOT called from the continuous branch to avoid
                // double-firing predictions.
                if (selectedWord.additionalInfo[TaigiWord.MetadataKeys.IS_CONTINUOUS] == "true") {
                    // No composing manager (field became composing-ineligible under a
                    // stale strip) → drop the tap, as iOS drops a pick it cannot route.
                    val manager = composingManager ?: return@withTrace
                    handleContinuousCandidateClick(selectedWord, ic, manager)
                    return@withTrace
                }

                // A NextWord prediction (`id < 0`): the only other word the strip
                // carries (`TaigiAutocompleteService` produces Continuous cells,
                // `NextWordController` the predictions). English suggestions live
                // in their own strip ([handleEnglishCandidateClick]).
                commitNextWordPrediction(selectedWord, ic, composingManager)
            } finally {
                taigikeyboard.finalizeInputEvent(composingManager, wasComposing)
            }
        }
    }

    /**
     * Handle English candidate click (3-column layout).
     */
    fun handleEnglishCandidateClick(index: Int) {
        TraceContext.withTrace(TraceId.next()) {
            logger.debug(TAG) { "[INPUT] fn=handleEnglishCandidateClick gesture=candidate-tap" }
            val composingManager = getComposingManager()
            val wasComposing = composingManager?.isComposing() == true
            taigikeyboard.beginInputEvent()
            try {
                val currentSuggestions = getCurrentSuggestions()
                if (index >= currentSuggestions.size) return@withTrace

                val selectedWord = currentSuggestions[index]
                val ic = taigikeyboard.currentInputConnection ?: return@withTrace
                val tracker = taigikeyboard.autoSpaceTracker
                var wordToWrite = selectedWord.roman
                var shouldAppend = false
                var expectedCaret: Int? = null
                var sentinelIndex: Int? = null

                ic.beginBatchEdit()
                try {
                    // Read surrounding context and selection pre-mutation (Compose RecordingInputConnection).
                    val textBeforeCursor = ic.getTextBeforeCursor(100, 0)?.toString() ?: ""
                    val currentWord = currentWordBeforeCaret(textBeforeCursor)
                    val prefixBeforeWord = textBeforeCursor.dropLast(currentWord.length)
                    val hasSelection = !ic.getSelectedText(0).isNullOrEmpty()
                    val charAfter = if (hasSelection) "" else firstCluster(ic.getTextAfterCursor(8, 0)?.toString().orEmpty())
                    val preAnchor = tracker.computeIdleWriteAnchor(ic)

                    if (taigikeyboard.prefs.isAutoSpaceEnabled &&
                        taigikeyboard.prefs.isHanLoAutoSpaceEnabled &&
                        composingManager != null
                    ) {
                        val cursor =
                            if (hasSelection) {
                                HostCursorContext.SELECTION
                            } else {
                                HostCursorContext.available(
                                    caretMatchesArm = false,
                                    charBefore = lastCluster(prefixBeforeWord),
                                    charAfter = charAfter,
                                )
                            }
                        val res = composingManager.resolveIdleKey(
                            text = selectedWord.roman,
                            isBareSpace = false,
                            isExternalText = true,
                            hostCursor = cursor,
                        )
                        tracker.didUpdateEngineAutoSpaceInEvent = true
                        if (res.action == IdleAutoSpaceAction.IDLE_AUTO_SPACE_PREPEND_LEADING_SPACE_TO_TEXT) {
                            wordToWrite = res.replacementText
                        }
                        if (res.nextArm == AutoSpaceArmKind.AUTO_SPACE_ARM_BARE_HANJI) {
                            val bareHanjiCaret = preAnchor?.let { (it.offset - currentWord.length + wordToWrite.length).coerceAtLeast(0) }
                            taigikeyboard.applyEngineArm(res.nextArm, bareHanjiCaret, preAnchor?.sentinelIndex)
                        } else {
                            taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
                        }
                    } else if (tracker.wasEngineSpaceArmedAtEventStart || tracker.engineBareHanjiArmed) {
                        composingManager?.disarmAutoSpace()
                        taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
                    }

                    shouldAppend =
                        shouldAppendAutoSpace(taigikeyboard.prefs.isAutoSpaceEnabled, selectedWord.roman) &&
                        !charAfterSuppressesTrailingSpace(charAfter)
                    val totalWritten = if (shouldAppend) "$wordToWrite " else wordToWrite
                    if (currentWord.isNotEmpty()) {
                        ic.deleteSurroundingText(currentWord.length, 0)
                    }
                    ic.commitText(totalWritten, 1)
                    expectedCaret = preAnchor?.let { (it.offset - currentWord.length + totalWritten.length).coerceAtLeast(0) }
                    sentinelIndex = if (currentWord.isEmpty()) preAnchor?.sentinelIndex else null
                } finally {
                    ic.endBatchEdit()
                }
                onClearCandidates()
                if (shouldAppend) {
                    taigikeyboard.armEnglishAutoSpace(expectedCaret, sentinelIndex)
                }
                logger.debug(TAG) { "[ENGLISH-CLICK] Replaced with '$wordToWrite' appendSpace=$shouldAppend" }
            } finally {
                taigikeyboard.finalizeInputEvent(composingManager, wasComposing)
            }
        }
    }

    /**
     * Handle overlay suggestion selection.
     */
    fun handleOverlaySuggestionSelected(
        word: TaigiWord,
        index: Int,
    ) {
        val composingManager = getComposingManager()
        val wasComposing = composingManager?.isComposing() == true
        taigikeyboard.beginInputEvent()
        try {
            val ic = taigikeyboard.currentInputConnection ?: return
            // Continuous-input branch routes BEFORE the NextWord path. Overlay taps
            // on Continuous candidates must go through commitContinuous with the
            // consumedBytes / syllableCount sidechannel; a plain commitText would
            // write displayText only and mis-align the engine pending buffer.
            if (word.additionalInfo[TaigiWord.MetadataKeys.IS_CONTINUOUS] == "true") {
                val manager = composingManager ?: return
                handleContinuousCandidateClick(word, ic, manager)
                return
            }

            // A NextWord prediction (`id < 0`): the only non-Continuous word the
            // overlay carries.
            commitNextWordPrediction(word, ic, composingManager)

            logger.debug(TAG) { "[OVERLAY] Selected suggestion: ${word.displayText} at index $index" }
        } finally {
            taigikeyboard.finalizeInputEvent(composingManager, wasComposing)
        }
    }

    /**
     * One NextWord prediction tap, strip or expanded overlay (D1): the engine
     * resolves what it writes from the prediction's own scripts under the
     * live settings and counts the pick; the composition is then reset,
     * auto-space judged and the pair learned. No composing manager (a stale
     * strip in a composing-ineligible field) drops the tap, as a Continuous
     * tap does.
     */
    private fun commitNextWordPrediction(
        word: TaigiWord,
        ic: android.view.inputmethod.InputConnection,
        composingManager: com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager?,
    ) {
        val manager = composingManager ?: return
        // Reset an active composition BEFORE commitPrediction so reset never clobbers the new idle_arm.
        if (manager.isComposing()) {
            manager.reset(ic)
        }
        val pick = predictionPick(word)
        val tracker = taigikeyboard.autoSpaceTracker
        val applied: com.siansiansu.taigikeyboard.engine.PredictionCommit
        var expectedCaret: Int? = null
        var sentinelIndex: Int? = null
        ic.beginBatchEdit()
        try {
            val armMatch = tracker.checkArmedCaret(ic)
            val caretMatchesArm = tracker.wasEngineSpaceArmedAtEventStart && armMatch != CaretArmMatch.MISMATCH
            val hostCursor =
                probeHostCursorContext(
                    ic = ic,
                    composingDisplay = "",
                    caretMatchesArm = caretMatchesArm,
                    promoteOwnNbsp = tracker.wasEngineSpaceArmedAtEventStart && armMatch == CaretArmMatch.VERIFIED,
                )
            val preAnchor = tracker.computeIdleWriteAnchor(ic)
            val resolved =
                manager.commitPrediction(pick, hostCursor = hostCursor)
                    ?: run {
                        logger.debug(TAG) { "[NEXTWORD-CLICK] ignored by the engine id=${word.id} script=${pick.script}" }
                        return
                    }
            applied = resolved
            if (resolved.swallowsPrecedingAutoSpace) {
                ic.deleteSurroundingText(1, 0)
            }
            val written =
                (if (resolved.prependsLeadingSpace) " " else "") +
                    resolved.text +
                    (if (resolved.appendsTrailingSpace) " " else "")
            ic.commitText(written, 1)
            expectedCaret = preAnchor?.let { (it.offset - (if (resolved.swallowsPrecedingAutoSpace) 1 else 0) + written.length).coerceAtLeast(0) }
            sentinelIndex = if (resolved.swallowsPrecedingAutoSpace) null else preAnchor?.sentinelIndex
        } finally {
            ic.endBatchEdit()
        }
        logger.debug(TAG) { "[NEXTWORD-CLICK] id=${word.id}, roman='${word.roman}', hanji='${word.hanji}', text='${applied.text}'" }
        taigikeyboard.applyEngineArm(applied.nextArm, expectedCaret, sentinelIndex)
        // NextWord learns the canonical reading, not the rendered `roman` (the
        // Syllable Separator rewrites its hyphens, §49); iOS learns from the
        // same sidechannel.
        onNextWordPrediction(pick.canonicalText, pick.canonicalTl.ifEmpty { word.roman })
    }

    /**
     * Continuous-input candidate tap (slot 0 and slot N, identical contract),
     * strip and expanded overlay alike.
     *
     * R5: the engine resolves what the pick writes from the candidate's own
     * scripts under the live settings, counts the pick, and answers what it
     * did — so Continuous commits match iOS / macOS / Windows / Linux by
     * construction. The pick is read off the word's metadata ([continuousPick]);
     * a §42 split cell commits the script its marker names ([commitScript]).
     *
     * `DISPLAY_TEXT`, `CONSUMED_BYTES`, and `SYLLABLE_COUNT` are
     * strict-required (Item 4 fork F2=A); missing or unparseable → drop the
     * tap. No fallback to a plain commit of the text — would lose
     * `consumedBytes` and corrupt `Phase::Continuous { raw }` byte alignment.
     */
    private fun handleContinuousCandidateClick(
        selectedWord: TaigiWord,
        ic: android.view.inputmethod.InputConnection,
        composingManager: com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager,
    ) {
        val publishedToken = getPublishedCandidatesToken()
        val liveToken = composingManager.stateToken()
        if (isStaleCandidateTap(publishedToken, liveToken)) {
            logger.debug(TAG) { "[CONTINUOUS] dropping stale candidate tap (published=$publishedToken, live=$liveToken)" }
            return
        }
        val pick = continuousPick(selectedWord)
        if (pick == null) {
            val info = selectedWord.additionalInfo
            logger.w(
                TAG,
                "[CONTINUOUS] decode failed displayText=${info[TaigiWord.MetadataKeys.DISPLAY_TEXT]} consumedBytes=${info[TaigiWord.MetadataKeys.CONSUMED_BYTES]} syllableCount=${info[TaigiWord.MetadataKeys.SYLLABLE_COUNT]}",
            )
            return
        }
        val tracker = taigikeyboard.autoSpaceTracker
        val preAnchor = tracker.computeMarkedCommitAnchor(ic, composingManager.composingCaretUtf16)
        val outcome: ContinuousCommitOutcome
        ic.beginBatchEdit()
        try {
            outcome = composingManager.commitContinuous(pick, ic)
            if (outcome is ContinuousCommitOutcome.Finalized && outcome.appendsTrailingSpace) {
                ic.commitText(" ", 1)
            }
        } finally {
            ic.endBatchEdit()
        }
        logger.debug(TAG) { "[CONTINUOUS] commit script=${pick.script} outcome=$outcome" }

        when (outcome) {
            ContinuousCommitOutcome.Nailed -> onRequestCandidateRefresh()
            is ContinuousCommitOutcome.Finalized -> {
                val writtenLen = composingManager.lastCommitWrittenLength + if (outcome.appendsTrailingSpace) 1 else 0
                val expectedCaret = preAnchor?.let { (it.offset - (if (composingManager.lastCommitSwallowedSpace) 1 else 0) + writtenLen).coerceAtLeast(0) }
                val sentinelIndex = if (composingManager.lastCommitSwallowedSpace) null else preAnchor?.sentinelIndex
                taigikeyboard.applyEngineArm(outcome.nextArm, expectedCaret, sentinelIndex)
            }
            ContinuousCommitOutcome.Ignored -> Unit
        }
    }

    companion object {
        private const val TAG = "CandidateClickHandler"
    }
}

/**
 * The partial English word immediately before the caret, or empty when
 * trailing whitespace / punctuation separates the caret from the prior word
 * (so tapping an English suggestion after Backspace onto `"hello "` inserts
 * cleanly instead of deleting `"ello "`).
 */
internal fun currentWordBeforeCaret(textBeforeCursor: String): String {
    val extracted = EnglishAutocompleteService.extractCurrentWord(textBeforeCursor)
    return if (extracted.isNotEmpty() && textBeforeCursor.endsWith(extracted)) extracted else ""
}

internal fun isStaleCandidateTap(
    publishedToken: com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager.StateToken?,
    liveToken: com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager.StateToken,
): Boolean = publishedToken != null && publishedToken != liveToken

/**
 * The engine request for a Continuous candidate tap, read off the word's
 * metadata (`TaigiAutocompleteService.kt` `continuousSidechannels`) and its own
 * `roman` / `hanji` (the candidate's, never rewritten on Android). `null` when
 * a strict key is missing. Mirrors iOS `ActionHandler.continuousPick(for:)`.
 */
internal fun continuousPick(word: TaigiWord): ContinuousPick? {
    val info = word.additionalInfo
    val canonicalText = info[TaigiWord.MetadataKeys.DISPLAY_TEXT] ?: return null
    val consumedBytes = info[TaigiWord.MetadataKeys.CONSUMED_BYTES]?.toIntOrNull() ?: return null
    val syllableCount = info[TaigiWord.MetadataKeys.SYLLABLE_COUNT]?.toIntOrNull() ?: return null
    return ContinuousPick(
        script = commitScript(word),
        roman = word.roman,
        canonicalText = canonicalText,
        // Absent only when the pick carries no reading (TPS-OOV) → "" → the
        // engine uses the raw committed slice for NextWord.
        associationTl = info[TaigiWord.MetadataKeys.CANONICAL_TL] ?: "",
        // §50 — the pick's shown hanji, whatever script was committed: the
        // engine learns a composition only when every segment carried one.
        hanji = word.hanji?.takeIf { it.isNotEmpty() },
        consumedBytes = consumedBytes,
        syllableCount = syllableCount,
        listingToken = info[TaigiWord.MetadataKeys.LISTING_TOKEN]?.toLongOrNull(),
    )
}

// CROSS-PLATFORM INVARIANT — mirrors ios ActionHandler+Suggestions.swift `commitScript(for:)`.

/**
 * Which script a Continuous tap commits: a §42 split cell the one its
 * [TaigiWord.MetadataKeys.CELL_SCRIPT] marker names, every other cell what the
 * output settings lead with. An unknown marker commits the lead; a marker
 * whose script the pick lacks the engine resolves to the lead too.
 */
internal fun commitScript(word: TaigiWord): CommitScript =
    when (word.additionalInfo[TaigiWord.MetadataKeys.CELL_SCRIPT]) {
        TaigiWord.MetadataKeys.CELL_SCRIPT_HANJI -> CommitScript.COMMIT_SCRIPT_HANJI
        TaigiWord.MetadataKeys.CELL_SCRIPT_ROMAN -> CommitScript.COMMIT_SCRIPT_ROMAN
        else -> CommitScript.COMMIT_SCRIPT_LEAD
    }

/**
 * The engine request for a NextWord prediction tap, read off the word's own
 * `roman` / `hanji` (`NextWordController.kt` `predictionWord`: `roman` is
 * empty for a Hanji-only prediction) and its canonical-TL sidechannel. A §42
 * split cell commits the script its marker names ([commitScript]); a split
 * cell whose own script is missing commits the lead, as a Continuous pick
 * does. Mirrors iOS `ActionHandler.predictionPick(for:)`.
 */
internal fun predictionPick(word: TaigiWord): PredictionPick =
    PredictionPick(
        script = commitScript(word),
        roman = word.roman,
        hanji = word.hanji.orEmpty(),
        canonicalTl = word.additionalInfo[TaigiWord.MetadataKeys.CANONICAL_TL] ?: "",
        canonicalText = word.additionalInfo[TaigiWord.MetadataKeys.DISPLAY_TEXT] ?: "",
    )

// CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Actions/ActionHandler+Suggestions.swift
// `shouldAppendAutoSpace`. Drift causes silent divergence (one platform spacing after a
// hyphen continuation).

/**
 * Whether an English-word pick takes the trailing auto-space: the setting is
 * on and the word does not end in a hyphen continuation. The one commit that
 * never reaches the engine; every other commit reads the engine's
 * `CommitResolution.earns_auto_space`
 * (`engine/composing/src/commit_text.rs` `should_append_space`).
 */
internal fun shouldAppendAutoSpace(
    isAutoSpaceEnabled: Boolean,
    committedText: String,
): Boolean = isAutoSpaceEnabled && !committedText.endsWith("-")

// CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Actions/ActionHandler+Suggestions.swift
// `spacesCandidateCommits`. Drift causes silent divergence (one platform gluing bracket units).

/**
 * Whether a candidate or prediction commit may take the engine's earned space:
 * Auto-Space is on, or Annotate in Brackets is (EFFECTIVE, so never under
 * Romanization Only) — bracket units are always spaced apart, as one
 * composition already spaces them (`INVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS`,
 * roadmap D2). Also gates the swap of that space. Not for the Enter commit
 * (`TextInputKeyHandler.handleEnter`) and the English-word pick
 * ([CandidateClickHandler.handleEnglishCandidateClick]), which are not bracket units.
 */
internal fun spacesCandidateCommits(
    isAutoSpaceEnabled: Boolean,
    isOutputBothScripts: Boolean,
): Boolean = isAutoSpaceEnabled || isOutputBothScripts
