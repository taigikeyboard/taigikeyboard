// Per-keystroke dispatch + composing/handler logic extracted from
// TextInputManager. Owns hot-path key-event reactions; collaborators
// stay un-synchronized on bare composingManager reads (write-side
// synchronization is `TextInputManager.composingLock`, hot path
// deliberately lock-free). See B5 PR-3 round notes.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.content.Context
import android.text.InputType
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.engine.ContinuousCommitOutcome
import com.siansiansu.taigikeyboard.engine.LetterCase
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.doubleSpacePeriod
import com.siansiansu.taigikeyboard.engine.isAttachingPunctuation
import com.siansiansu.taigikeyboard.engine.isJoinerPunctuation
import com.siansiansu.taigikeyboard.engine.isSpacedPunctuation
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind
import com.siansiansu.taigikeyboard.engine.proto.IdleAutoSpaceAction
import com.siansiansu.taigikeyboard.engine.transformInputCase
import com.siansiansu.taigikeyboard.ime.core.TaigiKeyboard
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import com.siansiansu.taigikeyboard.ime.core.logging.tdebug
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.CandidateUpdateCoordinator
import com.siansiansu.taigikeyboard.ime.text.CapsStateManager
import com.siansiansu.taigikeyboard.ime.text.composing.CaretArmMatch
import com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager
import com.siansiansu.taigikeyboard.ime.text.composing.charAfterSuppressesTrailingSpace
import com.siansiansu.taigikeyboard.ime.text.composing.clearHostComposingRegion
import com.siansiansu.taigikeyboard.ime.text.composing.firstCluster
import com.siansiansu.taigikeyboard.ime.text.composing.probeHostCursorContext
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyType
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.smartbar.SmartbarManager
import java.text.BreakIterator
import java.util.Locale

/**
 * Drives per-keystroke handling for the IME text path. Owns
 * [sendKeyPress] dispatch + DELETE / ENTER / SPACE / Taigi handlers.
 * Hot-path bare `composingManagerProvider()` reads stay lock-free
 * (write-side synchronization lives on [com.siansiansu.taigikeyboard.ime.text.TextInputManager]).
 */
internal class TextInputKeyHandler(
    private val taigikeyboard: TaigiKeyboard,
    private val prefs: PrefHelper,
    private val capsStateManager: CapsStateManager,
    private val uiCoordinator: KeyboardUiCoordinator,
    private val composingManagerProvider: () -> ComposingManager?,
    private val candidateCoordinatorProvider: () -> CandidateUpdateCoordinator,
    private val smartbarManagerProvider: () -> SmartbarManager,
) {
    private val logger get() = taigikeyboard.compositionRoot.logger

    private val composingManager: ComposingManager? get() = composingManagerProvider()
    private val candidateCoordinator: CandidateUpdateCoordinator get() = candidateCoordinatorProvider()
    private val smartbarManager: SmartbarManager get() = smartbarManagerProvider()

    private val caps: Boolean get() = capsStateManager.caps
    private val capsLock: Boolean get() = capsStateManager.capsLock

    companion object {
        private const val TAG = "TextInputKeyHandler"

        // UTF-16 look-behind window for last-grapheme deletion. A bounded
        // heuristic: 64 units covers any practical grapheme cluster (ZWJ family
        // emoji, flags, skin-tone modifiers) without scanning the whole field on
        // each backspace. Clusters have no hard length cap; this is pragmatic.
        private const val GRAPHEME_LOOKBEHIND = 64

        // UTF-16 look-behind for the double-space check: a surrogate pair plus the space.
        // CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.doubleSpaceLookbehind` (Characters).
        private const val DOUBLE_SPACE_LOOKBEHIND = 3
    }

    // Clears any residual host composing region without committing its
    // content. Called at session-start + non-composing fallback paths
    // (DELETE / ENTER / NUMERIC-PHONE key) where a stale region could
    // otherwise be silently committed by a bare `finishComposingText()`.
    // A host selection is kept (`clearHostComposingRegion`). Pinned by
    // `INVARIANT_composing_clear_preedit_does_not_commit` (`behavioral-invariants.md` §13).
    fun resetComposingText() {
        clearHostComposingRegion(taigikeyboard.currentInputConnection)
    }

    /**
     * Main logic point for sending a key press.
     */
    fun sendKeyPress(keyData: KeyData) {
        taigikeyboard.compositionRoot.logger.tdebug(TAG) {
            "[SEND] fn=sendKeyPress code=${keyData.code} label='${keyData.label}' type=${keyData.type}"
        }
        // Every key gets exactly one chance at the punctuation swap: the arm
        // is consumed here, before any dispatch or early return, and only the
        // auto-space paths put it back — and the keys that write nothing.
        val pair = taigikeyboard.candidatePair
        taigikeyboard.beginInputEvent()
        if (keepsAutoSpaceArm(keyData.code, keyData.label)) taigikeyboard.retainAutoSpaceArm()
        val wasComposingAtEventStart = composingManager?.isComposing() == true
        val ic = taigikeyboard.currentInputConnection

        try {
            when (keyData.code) {
                KeyCode.DELETE -> {
                    if (ic != null && !wasComposingAtEventStart && pair?.deleteIfUnchanged(ic) == true) {
                        smartbarManager.clearCandidates()
                        return
                    }
                    handleDelete()
                }

                KeyCode.ENTER -> {
                    handleEnter()
                }

                KeyCode.LANGUAGE_SWITCH -> {
                    taigikeyboard.switchToNextInputMethod()
                }

                KeyCode.SETTINGS -> {
                    taigikeyboard.launchSettings()
                }

                KeyCode.SHIFT -> {
                    handleShift()
                }

                KeyCode.SHOW_INPUT_METHOD_PICKER -> {
                    val im =
                        taigikeyboard.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager
                    im.showInputMethodPicker()
                }

                KeyCode.SWITCH_TO_MEDIA_CONTEXT -> {
                    taigikeyboard.setActiveInput(R.id.media_input)
                }

                KeyCode.SWITCH_TO_TEXT_CONTEXT -> {
                    taigikeyboard.setActiveInput(R.id.text_input)
                }

                KeyCode.VIEW_CHARACTERS -> {
                    uiCoordinator.setActiveKeyboardMode(KeyboardMode.CHARACTERS)
                }

                KeyCode.VIEW_NUMERIC -> {
                    uiCoordinator.setActiveKeyboardMode(KeyboardMode.NUMERIC)
                }

                KeyCode.VIEW_NUMERIC_ADVANCED -> {
                    if (prefs.isFullWidthPunctuation && uiCoordinator.activeKeyboardMode == KeyboardMode.SYMBOLS) {
                        ic?.let {
                            it.beginBatchEdit()
                            try {
                                commitComposingThenCharacter(it, "、")
                            } finally {
                                it.endBatchEdit()
                            }
                        }
                    } else {
                        uiCoordinator.setActiveKeyboardMode(KeyboardMode.NUMERIC_ADVANCED)
                        // Out of `keepsAutoSpaceArm`: the branch above writes `、`.
                        taigikeyboard.retainAutoSpaceArm()
                    }
                }

                KeyCode.VIEW_PHONE -> {
                    uiCoordinator.setActiveKeyboardMode(KeyboardMode.PHONE)
                }

                KeyCode.VIEW_PHONE2 -> {
                    uiCoordinator.setActiveKeyboardMode(KeyboardMode.PHONE2)
                }

                KeyCode.VIEW_SYMBOLS -> {
                    uiCoordinator.setActiveKeyboardMode(KeyboardMode.SYMBOLS)
                }

                KeyCode.VIEW_SYMBOLS2 -> {
                    uiCoordinator.setActiveKeyboardMode(KeyboardMode.SYMBOLS2)
                }

                KeyCode.VIEW_CLIPBOARD -> {
                    uiCoordinator.setActiveKeyboardMode(KeyboardMode.CLIPBOARD)
                }

                KeyCode.TRANSLATE -> {
                    smartbarManager.toggleTranslateSwapped()
                }

                else -> {
                    ic?.beginBatchEdit()
                    when (uiCoordinator.activeKeyboardMode) {
                        KeyboardMode.NUMERIC,
                        KeyboardMode.NUMERIC_ADVANCED,
                        KeyboardMode.PHONE,
                        KeyboardMode.PHONE2,
                        -> {
                            if (composingManager?.isComposing() != true) {
                                resetComposingText()
                            }
                            when (keyData.type) {
                                KeyType.CHARACTER,
                                KeyType.NUMERIC,
                                -> {
                                    val text = keyData.code.toChar().toString()
                                    ic?.let { commitComposingThenCharacter(it, text) }
                                }

                                else -> {
                                    when (keyData.code) {
                                        KeyCode.PHONE_PAUSE,
                                        KeyCode.PHONE_WAIT,
                                        -> {
                                            val text = keyData.code.toChar().toString()
                                            ic?.let { commitComposingThenCharacter(it, text) }
                                        }
                                    }
                                }
                            }
                        }

                        else -> {
                            when (keyData.type) {
                                KeyType.CHARACTER -> {
                                    when (keyData.code) {
                                        KeyCode.SPACE -> {
                                            handleSpace()
                                        }

                                        KeyCode.URI_COMPONENT_TLD -> {
                                            if (composingManager?.isComposing() == true) {
                                                composingManager?.commitComposition(ic)
                                                smartbarManager.clearCandidates()
                                            }
                                            val tld =
                                                when (caps) {
                                                    true -> keyData.label.uppercase(Locale.getDefault())
                                                    false -> keyData.label.lowercase(Locale.getDefault())
                                                }
                                            ic?.commitText(tld, 1)
                                            composingManager?.recordExternalCommit(tld)
                                            taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
                                        }

                                        else -> {
                                            handleTaigiInput(keyData)
                                            ic?.endBatchEdit()
                                            return
                                        }
                                    }
                                }

                                else -> {
                                    logger.e(TAG, "sendKeyPress(keyData): Received unknown key: $keyData")
                                }
                            }
                        }
                    }
                    ic?.endBatchEdit()
                }
            }
        } finally {
            taigikeyboard.finalizeInputEvent(composingManager, wasComposingAtEventStart)
        }
    }

    /**
     * Commits any active composition followed by [char] (D14), or writes [char]
     * through [commitNonComposingCharacter] when idle so auto-space swaps apply.
     */
    private fun commitComposingThenCharacter(
        ic: InputConnection,
        char: String,
    ) {
        val manager = composingManager
        if (manager?.isComposing() == true) {
            manager.commitComposition(ic)
            ic.commitText(char, 1)
            manager.recordExternalCommit(char)
            taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
            smartbarManager.clearCandidates()
        } else {
            commitNonComposingCharacter(ic, char)
            if (smartbarManager.isShowingNextWordCandidates()) {
                smartbarManager.clearCandidates()
            }
        }
        // Text going into the document without passing through a
        // composition is still context: a full stop typed here is what
        // ends the sentence the next-word learning would otherwise carry
        // across (§40; mirrors desktop-core `note_character_typed_outside_composition`).
        if (isContextCharacterOutsideComposition(char)) {
            smartbarManager.noteCharacterTypedOutsideComposition(char)
        }
    }

    /**
     * Handles a [KeyCode.DELETE] event.
     */
    private fun handleDelete() {
        val ic = taigikeyboard.currentInputConnection ?: return

        if (composingManager?.deleteBackward(ic) == true) {
            logger.debug(TAG) {
                val rawInput = composingManager?.getRawInput()
                val composingText = composingManager?.getComposingText()
                "[DELETE] deleteBackward=true, rawInput='$rawInput', composingText='$composingText'"
            }
            candidateCoordinator.updateTaigiCandidates()
            return
        }
        logger.debug(TAG) { "[DELETE] deleteBackward=false or composingManager=null" }

        deleteCommittedTextBackward(ic)

        when (textInputRoute(hasComposer = composingManager != null, prefs.inputMode)) {
            TextInputRoute.DIRECT -> Unit
            TextInputRoute.ENGLISH -> candidateCoordinator.updateEnglishCandidates()
            TextInputRoute.COMPOSING -> {
                // NextWord: re-predict from remaining text
                val textBeforeCursor = ic.getTextBeforeCursor(100, 0)?.toString() ?: ""
                smartbarManager.handleBackspaceForNextWord(textBeforeCursor)
            }
        }
    }

    // Deletes one unit of committed text backward, dispatching by editor
    // capability. Android contract: raw key events are intended for TYPE_NULL
    // editors; rich editors delete via InputConnection editing APIs. Rich web
    // editors (e.g. Gmail Google Chat, inputType TYPE_CLASS_TEXT) silently drop
    // a synthetic KEYCODE_DEL, so committed-text deletion must use the semantic
    // path. Mirrors florisboard AbstractEditorInstance. The composing-delete
    // path is separate (ComposingManager).
    //
    // Any stale host composing region is dropped without being committed
    // (INVARIANT_composing_clear_preedit_does_not_commit): the selection branch's
    // commitText clears it atomically, the rich no-selection branch clears it
    // (zero-then-finish) before reading cursor context; TYPE_NULL editors get
    // a raw key event and neither.
    private fun deleteCommittedTextBackward(ic: InputConnection) {
        val inputType = taigikeyboard.currentInputEditorInfo?.inputType ?: InputType.TYPE_NULL
        val isRawEditor = (inputType and InputType.TYPE_MASK_CLASS) == InputType.TYPE_NULL
        val hasSelection = !isRawEditor && !ic.getSelectedText(0).isNullOrEmpty()

        // Only the no-selection rich path reads cursor context + defensively
        // clears a stale composing region; TYPE_NULL and selection need neither.
        val readsContext = !isRawEditor && !hasSelection
        if (readsContext) clearHostComposingRegion(ic, hostHasSelection = false)
        val textBefore =
            if (readsContext) ic.getTextBeforeCursor(GRAPHEME_LOOKBEHIND, 0)?.toString() else null

        when (val deletion = resolveBackspaceDeletion(inputType, hasSelection, textBefore)) {
            BackspaceDeletion.RawKeyEvent -> taigikeyboard.sendDownUpKeyEvents(KeyEvent.KEYCODE_DEL)
            BackspaceDeletion.Selection -> ic.commitText("", 1)
            BackspaceDeletion.NoOp -> Unit
            // Editor refused context (some password / custom editors). Code-point
            // delete keeps surrogate pairs whole; some editors don't implement it
            // (returns false pre-Android-13), so fall back to UTF-16 delete.
            BackspaceDeletion.CodePoint ->
                if (!ic.deleteSurroundingTextInCodePoints(1, 0)) ic.deleteSurroundingText(1, 0)
            is BackspaceDeletion.Grapheme -> ic.deleteSurroundingText(deletion.length, 0)
        }
    }

    /**
     * Handles a [KeyCode.ENTER] event.
     */
    private fun handleEnter() {
        val ic = taigikeyboard.currentInputConnection ?: return
        val editorAction = editorActionForEnter(taigikeyboard.currentInputEditorInfo?.imeOptions ?: 0)

        if (composingManager?.isComposing() == true) {
            val manager = composingManager ?: return
            val tracker = taigikeyboard.autoSpaceTracker
            val preAnchor = tracker.computeMarkedCommitAnchor(ic, manager.composingCaretUtf16)
            smartbarManager.clearCandidates()
            val outcome = manager.commitComposition(ic)

            logger.debug(TAG) { "[ENTER] composing mode, editorAction=$editorAction" }
            if (editorAction != null) {
                if (outcome is ContinuousCommitOutcome.Finalized) {
                    if (outcome.appendsTrailingSpace) {
                        manager.disarmAutoSpace()
                        taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
                    } else {
                        val expectedCaret =
                            preAnchor?.let {
                                (it.offset - (if (manager.lastCommitSwallowedSpace) 1 else 0) + manager.lastCommitWrittenLength).coerceAtLeast(0)
                            }
                        val sentinelIndex = if (manager.lastCommitSwallowedSpace) null else preAnchor?.sentinelIndex
                        taigikeyboard.applyEngineArm(outcome.nextArm, expectedCaret, sentinelIndex)
                    }
                }
                return
            }

            if (outcome is ContinuousCommitOutcome.Finalized) {
                if (outcome.appendsTrailingSpace) {
                    ic.commitText(" ", 1)
                }
                val writtenLen = manager.lastCommitWrittenLength + if (outcome.appendsTrailingSpace) 1 else 0
                val expectedCaret =
                    preAnchor?.let {
                        (it.offset - (if (manager.lastCommitSwallowedSpace) 1 else 0) + writtenLen).coerceAtLeast(0)
                    }
                val sentinelIndex = if (manager.lastCommitSwallowedSpace) null else preAnchor?.sentinelIndex
                taigikeyboard.applyEngineArm(outcome.nextArm, expectedCaret, sentinelIndex)
            }
            return
        }

        resetComposingText()
        logger.debug(TAG) { "[ENTER] non-composing mode, editorAction=$editorAction" }
        if (editorAction != null) {
            ic.performEditorAction(editorAction)
        } else {
            ic.commitText("\n", 1)
        }
    }

    /**
     * Handles a [KeyCode.SHIFT] event.
     */
    private fun handleShift() {
        capsStateManager.handleShift()
    }

    /**
     * Handles a [KeyCode.SPACE] event.
     */
    private fun handleSpace() {
        val ic = taigikeyboard.currentInputConnection ?: return

        val route = textInputRoute(hasComposer = composingManager != null, prefs.inputMode)
        // A space in a password is a space: no double-space period.
        if (route == TextInputRoute.DIRECT) {
            ic.commitText(" ", 1)
            return
        }

        // English mode: commit space, clear candidates
        if (route == TextInputRoute.ENGLISH) {
            commitSpaceOrDoubleSpacePeriod(ic, isFullWidthPunctuation = false)
            smartbarManager.clearCandidates()
            return
        }

        // TPS mode: space as tone 1/4 syllable boundary marker (like Microsoft
        // Zhuyin's space for tone 1). The engine takes it while the syllable has
        // no tone mark and does not already end in a space; otherwise it refuses
        // the key and Space commits below.
        if (prefs.inputMode == "tps" &&
            composingManager?.isComposing() == true &&
            composingManager?.tpsKey(" ", ic) == true
        ) {
            candidateCoordinator.updateTaigiCandidates()
            return
        }

        if (composingManager?.isComposing() == true) {
            composingManager?.commitComposition(ic)
            ic.commitText(" ", 1)
            composingManager?.recordExternalCommit(" ")
            taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
            smartbarManager.clearCandidates()
            return
        }

        val period = commitSpaceOrDoubleSpacePeriod(ic, prefs.isFullWidthPunctuation)
        // The period ends the sentence for next-word learning, as a typed one would (§40).
        if (period != null) smartbarManager.noteCharacterTypedOutsideComposition(period)
    }

    /**
     * Absorbs the first idle Space when an auto-inserted space is armed before
     * a collapsed caret ([shouldSwallowIdleSpace]), marking it with
     * `notePlainSpace()` so a rapid second Space can still trigger
     * double-space-to-period. Otherwise writes a space, or — when the previous
     * event was a plain space, nothing is selected and the engine's
     * `doubleSpacePeriod` earns a period — replaces that space with it. Always
     * on, no setting. Returns the period written, or null for a plain/swallowed
     * space.
     *
     * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.insertSpaceOrDoubleSpacePeriod`.
     */
    private fun commitSpaceOrDoubleSpacePeriod(
        ic: InputConnection,
        isFullWidthPunctuation: Boolean,
    ): String? {
        val tracker = taigikeyboard.autoSpaceTracker
        if (prefs.inputMode == "english") {
            if (tracker.wasEnglishAutoSpaceArmedAtEventStart && prefs.isAutoSpaceEnabled) {
                val hasSelection = !ic.getSelectedText(0).isNullOrEmpty()
                val textBeforeCaret = if (hasSelection) null else ic.getTextBeforeCursor(1, 0)?.toString()
                val armMatch = tracker.checkArmedCaret(ic)
                val normalizedBefore =
                    if (armMatch == CaretArmMatch.VERIFIED && textBeforeCaret == "\u00A0") {
                        " "
                    } else {
                        textBeforeCaret
                    }
                if (armMatch != CaretArmMatch.MISMATCH &&
                    shouldSwallowIdleSpace(
                        isAutoSpaceSwapArmed = true,
                        hasSelection = hasSelection,
                        textBeforeCaret = normalizedBefore,
                    )
                ) {
                    tracker.clearEngineBareHanjiAndAnchor()
                    taigikeyboard.notePlainSpace(wasOwnNbsp = armMatch == CaretArmMatch.VERIFIED && textBeforeCaret == "\u00A0")
                    return null
                }
            }
        } else if (tracker.wasEngineSpaceArmedAtEventStart) {
            val armMatch = tracker.checkArmedCaret(ic)
            val caretMatchesArm = armMatch != CaretArmMatch.MISMATCH
            val rawBefore = if (armMatch == CaretArmMatch.VERIFIED) ic.getTextBeforeCursor(1, 0)?.toString() else null
            val hostCursor =
                probeHostCursorContext(
                    ic,
                    composingDisplay = "",
                    caretMatchesArm = caretMatchesArm,
                    promoteOwnNbsp = armMatch == CaretArmMatch.VERIFIED,
                )
            val res =
                composingManager?.resolveIdleKey(
                    text = " ",
                    isBareSpace = true,
                    isExternalText = false,
                    hostCursor = hostCursor,
                )
            taigikeyboard.applyEngineArm(res?.nextArm ?: AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
            if (res?.action == IdleAutoSpaceAction.IDLE_AUTO_SPACE_SWALLOW_PRECEDING_SPACE_ONLY) {
                taigikeyboard.notePlainSpace(wasOwnNbsp = armMatch == CaretArmMatch.VERIFIED && rawBefore == "\u00A0")
                return null
            }
        }
        // The selection is read last: most second spaces earn no period.
        val replacement =
            taigikeyboard.millisSincePlainSpace
                ?.let { millis ->
                    ic.getTextBeforeCursor(DOUBLE_SPACE_LOOKBEHIND, 0)?.let { text ->
                        val lookbehind = normalizeDoubleSpaceLookbehind(text.toString(), taigikeyboard.wasPlainSpaceOwnNbsp)
                        RustEngineBridge.doubleSpacePeriod(lookbehind, millis, isFullWidthPunctuation)
                    }
                }?.takeIf { ic.getSelectedText(0).isNullOrEmpty() }
        if (tracker.engineBareHanjiArmed) {
            composingManager?.disarmAutoSpace()
            taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
        }
        if (replacement == null) {
            ic.commitText(" ", 1)
            taigikeyboard.notePlainSpace()
            return null
        }
        ic.deleteSurroundingText(1, 0)
        ic.commitText(replacement, 1)
        return replacement.trimEnd()
    }

    /**
     * Spends a one-shot Shift (auto-capitalization or a single manual tap)
     * on the character it just shaped; Caps Lock stays. Synchronous, so a
     * key typed before the host's next cursor-anchor callback is not
     * shaped by a stale Shift (`TÂI` instead of `Tâi`).
     */
    private fun releaseSingleShift() {
        if (caps && !capsLock) capsStateManager.resetSingleShift()
    }

    /**
     * Handle Taigi character input.
     */
    private fun handleTaigiInput(keyData: KeyData) {
        val inputStart = System.currentTimeMillis()
        // Unbound window (app-switch gap): the key is dropped; the reason is
        // logged so a "first key did nothing" report is attributable.
        val ic =
            taigikeyboard.currentInputConnection
                ?: return logger.debug(TAG) { "[TAIGI] fn=handleTaigiInput dropped reason=no-input-connection" }
        taigikeyboard.compositionRoot.logger.tdebug(TAG) {
            "[TAIGI] fn=handleTaigiInput code=${keyData.code} label='${keyData.label}'"
        }

        // The ↻ key of a TPS custom layout types nothing: while composing it turns the glyph before the
        // caret into the next of its key's ring (engine `TpsCycle`); idle it does nothing, and the
        // next-word row stays. iOS `ActionHandler.handleCharacterInput`.
        if (keyData.label == CustomLayout.CYCLE_KEY && prefs.inputMode == "tps") {
            val manager = composingManager ?: return
            val layout = CustomLayout.shown(prefs.activeCustomLayout, prefs.inputMode, prefs.keyboardLayoutType)
            // RefreshCandidates is a no-op on Android: the strip follows the keystroke, as for `tpsKey`.
            if (manager.isComposing() &&
                layout != null &&
                manager.tpsCycle(taigikeyboard.compositionRoot.customLayoutTables.cycleRings(layout), ic)
            ) {
                candidateCoordinator.updateTaigiCandidates()
            }
            return
        }

        val baseText =
            if (keyData.label.isNotEmpty() &&
                keyData.label != keyData.code.toChar().toString()
            ) {
                keyData.label
            } else {
                keyData.code.toChar().toString()
            }

        // Per-keystroke (not per-frame) — no cache needed; direct bridge call.
        val char = RustEngineBridge.transformInputCase(
            text = baseText,
            letterCase = LetterCase.from(caps = caps, capsLock = capsLock),
            isNasalMarkerUppercaseEnabled = prefs.isNasalMarkerUppercaseEnabled,
        )
        // TPS keys go to the engine one key per op (`TpsKey`): it applies the
        // TPS auto-correct against the composition itself. Gated on the input
        // mode, as on iOS, not `isTpsLayout`: the engine composes under the mode
        // (`continuousAppConfig`), and `isTpsLayout` would send `TpsKey` under a
        // TL / POJ config.
        val isTps = prefs.inputMode == "tps"

        // `TextInputRoute.DIRECT`, spelled as the null check so `manager` is smart-cast below.
        val manager = composingManager
        if (manager == null) {
            ic.commitText(char, 1)
            if (consumesSingleShift(char)) releaseSingleShift()
            return
        }

        // English mode: commit directly; punctuation still swaps with an auto space
        // a suggestion pick wrote (`hello ` + `,` → `hello, `).
        if (prefs.inputMode == "english") {
            commitNonComposingCharacter(ic, char)
            releaseSingleShift()
            candidateCoordinator.updateEnglishCandidates()
            return
        }

        // Standalone digit: route through non-composing commit so Han-Lo
        // look-behind can prepend a leading space after Hanji (`我` + `1` → `我 1`).
        // Digits only enter composing as tone markers appended to existing romanization.
        if (!manager.isComposing() && char.length == 1 && char[0].isDigit()) {
            commitNonComposingCharacter(ic, char)
            if (smartbarManager.isShowingNextWordCandidates()) {
                smartbarManager.clearCandidates()
            }
            return
        }

        if (isComposingCharacter(char)) {
            if (manager.isComposing()) {
                if (isTps) {
                    manager.tpsKey(char, ic)
                    if (consumesSingleShift(char)) releaseSingleShift()
                } else if (char == "-") {
                    manager.appendHyphen(ic)
                } else {
                    manager.appendCharacter(char, ic)
                    if (consumesSingleShift(char)) releaseSingleShift()
                }
                if (prefs.isToolbarAutoCollapse) smartbarManager.collapseToolbarIfOpen()
                logger.debug("PERF") {
                    "[1] handleTaigiInput composing: ${System.currentTimeMillis() - inputStart}ms"
                }
                candidateCoordinator.updateTaigiCandidates()
            } else {
                if (smartbarManager.isShowingNextWordCandidates()) {
                    smartbarManager.clearCandidates()
                }
                val armMatch = taigikeyboard.autoSpaceTracker.checkArmedCaret(ic)
                if (isTps) manager.tpsKey(char, ic) else manager.startComposing(char, ic)
                if (manager.isComposing()) {
                    taigikeyboard.promoteAutoSpaceArmToComposition(
                        caretMatchesArm = armMatch != CaretArmMatch.MISMATCH,
                        caretVerified = armMatch == CaretArmMatch.VERIFIED,
                    )
                }
                if (consumesSingleShift(char)) releaseSingleShift()
                if (prefs.isToolbarAutoCollapse) smartbarManager.collapseToolbarIfOpen()
                logger.debug("PERF") {
                    "[1] handleTaigiInput newComposing: ${System.currentTimeMillis() - inputStart}ms"
                }
                candidateCoordinator.updateTaigiCandidates()
            }
        } else if (manager.isComposing() && char.length == 1 && char[0].isDigit()) {
            if (isTps) manager.tpsKey(char, ic) else manager.appendCharacter(char, ic)
            if (prefs.isToolbarAutoCollapse) smartbarManager.collapseToolbarIfOpen()
            logger.debug("PERF") {
                "[1] handleTaigiInput composing digit: ${System.currentTimeMillis() - inputStart}ms"
            }
            candidateCoordinator.updateTaigiCandidates()
        } else {
            // D14: keep existing mid-composition raw commit + plain punctuation insert.
            commitComposingThenCharacter(ic, char)
            smartbarManager.clearCandidates()
            return
        }
    }

    // CROSS-PLATFORM INVARIANT — mirrors iOS
    // ActionHandler.insertNonComposingCharacter. Drift causes silent divergence.

    private fun commitNonComposingCharacter(
        ic: InputConnection,
        char: String,
    ) {
        val tracker = taigikeyboard.autoSpaceTracker
        val isEnglish = prefs.inputMode == "english"
        if (isEnglish) {
            // D13: attaching punctuation swaps against an English pick's auto-space.
            if (tracker.wasEnglishAutoSpaceArmedAtEventStart &&
                prefs.isAutoSpaceEnabled &&
                RustEngineBridge.isAttachingPunctuation(char) &&
                ic.getSelectedText(0).isNullOrEmpty() &&
                tracker.checkArmedCaret(ic).let { armMatch ->
                    armMatch != CaretArmMatch.MISMATCH &&
                        ic.getTextBeforeCursor(1, 0)?.toString().let { before ->
                            before == " " || (armMatch == CaretArmMatch.VERIFIED && before == "\u00A0")
                        }
                }
            ) {
                val charAfter = firstCluster(ic.getTextAfterCursor(8, 0)?.toString().orEmpty())
                val preAnchor = tracker.computeIdleWriteAnchor(ic)
                val isSpaced =
                    RustEngineBridge.isSpacedPunctuation(char) &&
                        !charAfterSuppressesTrailingSpace(charAfter)
                val written = if (isSpaced) "$char " else char
                ic.deleteSurroundingText(1, 0)
                ic.commitText(written, 1)
                if (isSpaced) {
                    val expectedCaret = preAnchor?.let { (it.offset - 1 + written.length).coerceAtLeast(0) }
                    taigikeyboard.armEnglishAutoSpace(expectedCaret)
                } else {
                    tracker.clearEngineBareHanjiAndAnchor()
                }
                return
            }
            // D13: symmetric Han-Lo look-behind for Latin letters, ASCII digits, or Hanji (`我|` + `h` → `我 h`, `我|` + `1` → `我 1`, `100|` + `箍` → `100 箍`).
            if (prefs.isAutoSpaceEnabled &&
                prefs.isHanLoAutoSpaceEnabled &&
                char.isNotEmpty() &&
                (Character.isLetter(char.codePointAt(0)) || isAsciiDigit(char))
            ) {
                val preAnchor = tracker.computeIdleWriteAnchor(ic)
                val hostCursor = probeHostCursorContext(ic, composingDisplay = "", caretMatchesArm = false)
                val res =
                    composingManager?.resolveIdleKey(
                        text = char,
                        isBareSpace = false,
                        isExternalText = true,
                        hostCursor = hostCursor,
                    )
                if (res != null) {
                    tracker.didUpdateEngineAutoSpaceInEvent = true
                    val written =
                        if (res.action == IdleAutoSpaceAction.IDLE_AUTO_SPACE_PREPEND_LEADING_SPACE_TO_TEXT) {
                            res.replacementText
                        } else {
                            char
                        }
                    if (res.nextArm == AutoSpaceArmKind.AUTO_SPACE_ARM_BARE_HANJI) {
                        val expectedCaret = preAnchor?.let { (it.offset + written.length).coerceAtLeast(0) }
                        taigikeyboard.applyEngineArm(res.nextArm, expectedCaret, preAnchor?.sentinelIndex)
                    } else {
                        taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
                    }
                    if (res.action == IdleAutoSpaceAction.IDLE_AUTO_SPACE_PREPEND_LEADING_SPACE_TO_TEXT) {
                        ic.commitText(res.replacementText, 1)
                        return
                    }
                }
            }
            ic.commitText(char, 1)
            return
        }

        // Attaching punctuation and the khinsiann `·` joiner when the engine has
        // an armed space: delegate to `ResolveIdleKey` (op 47).
        if (tracker.wasEngineSpaceArmedAtEventStart &&
            (RustEngineBridge.isAttachingPunctuation(char) || RustEngineBridge.isJoinerPunctuation(char))
        ) {
            val preAnchor = tracker.computeIdleWriteAnchor(ic)
            val armMatch = tracker.checkArmedCaret(ic)
            val hostCursor =
                probeHostCursorContext(
                    ic,
                    composingDisplay = "",
                    caretMatchesArm = armMatch != CaretArmMatch.MISMATCH,
                    promoteOwnNbsp = armMatch == CaretArmMatch.VERIFIED,
                )
            val res =
                composingManager?.resolveIdleKey(
                    text = char,
                    isBareSpace = false,
                    isExternalText = false,
                    hostCursor = hostCursor,
                )
            if (res?.action == IdleAutoSpaceAction.IDLE_AUTO_SPACE_SWAP_PRECEDING_SPACE_WITH_TEXT) {
                ic.deleteSurroundingText(1, 0)
                ic.commitText(res.replacementText, 1)
                val expectedCaret = preAnchor?.let { (it.offset - 1 + res.replacementText.length).coerceAtLeast(0) }
                taigikeyboard.applyEngineArm(res.nextArm, expectedCaret)
                return
            }
            taigikeyboard.applyEngineArm(res?.nextArm ?: AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
            ic.commitText(char, 1)
            return
        }

        // Idle non-composing Latin letters, ASCII digits, or Hanji: symmetric Han-Lo look-behind prepend only.
        if (prefs.isAutoSpaceEnabled &&
            prefs.isHanLoAutoSpaceEnabled &&
            prefs.inputMode != "tps" &&
            char.isNotEmpty() &&
            (Character.isLetter(char.codePointAt(0)) || isAsciiDigit(char))
        ) {
            val hostCursor = probeHostCursorContext(ic, composingDisplay = "", caretMatchesArm = false)
            val res =
                composingManager?.resolveIdleKey(
                    text = char,
                    isBareSpace = false,
                    isExternalText = true,
                    hostCursor = hostCursor,
                )
            if (res != null) {
                taigikeyboard.applyEngineArm(res.nextArm)
                if (res.action == IdleAutoSpaceAction.IDLE_AUTO_SPACE_PREPEND_LEADING_SPACE_TO_TEXT) {
                    ic.commitText(res.replacementText, 1)
                    return
                }
                ic.commitText(char, 1)
                return
            }
        }

        ic.commitText(char, 1)
        if (tracker.wasEngineSpaceArmedAtEventStart || tracker.engineBareHanjiArmed) {
            composingManager?.recordExternalCommit(char)
            taigikeyboard.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
        }
    }
}

/**
 * Normalizes a trailing own-armed `\u00A0` (NBSP) back to ASCII `' '` for
 * `doubleSpacePeriod` only when the prior swallowed idle Space proved it was
 * our auto-inserted space.
 */
internal fun normalizeDoubleSpaceLookbehind(
    text: String,
    wasOwnNbsp: Boolean,
): String = if (wasOwnNbsp && text.endsWith("\u00A0")) text.dropLast(1) + " " else text

/** How a key's text reaches the document; resolved by [textInputRoute]. */
internal enum class TextInputRoute {
    // The key's own text and nothing else: no candidates, no next-word context, no rewriting.
    DIRECT,

    // The key's own text, plus English suggestions.
    ENGLISH,

    // Through the composer.
    COMPOSING,
}

/**
 * An editor without a composer (`TextInputManager.onStartInputView`: password,
 * number and phone fields) takes every key as typed, in every input mode, so its
 * text never reaches the suggestion or next-word paths.
 */
internal fun textInputRoute(
    hasComposer: Boolean,
    inputMode: String,
): TextInputRoute =
    when {
        !hasComposer -> TextInputRoute.DIRECT
        inputMode == "english" -> TextInputRoute.ENGLISH
        else -> TextInputRoute.COMPOSING
    }

/**
 * Whether a character committed outside a composition is reported to the
 * next-word engine as context. Letters are excluded because a letter starts a
 * composition rather than reaching the host on its own; whitespace because it
 * can never be sentence-end punctuation and would cost an engine round-trip
 * per space bar press. Whether the character ends the sentence or is noise is
 * the engine's call (`engine/nextword/src/decide.rs`).
 *
 * CROSS-PLATFORM INVARIANT — mirrors iOS `NextWordController
 * .isContextCharacterOutsideComposition` and desktop-core `ComposingManager
 * ::note_character_typed_outside_composition`. Drift causes silent divergence.
 */
internal fun isContextCharacterOutsideComposition(char: String): Boolean = char.isNotEmpty() && char.none { it.isLetter() || it.isWhitespace() }

/**
 * The editor action Enter runs for [imeOptions], or null when Enter writes a
 * newline (no action, or the field opts out with `IME_FLAG_NO_ENTER_ACTION`).
 */
internal fun editorActionForEnter(imeOptions: Int): Int? {
    if (imeOptions and EditorInfo.IME_FLAG_NO_ENTER_ACTION != 0) return null
    return when (val action = imeOptions and EditorInfo.IME_MASK_ACTION) {
        EditorInfo.IME_ACTION_DONE,
        EditorInfo.IME_ACTION_GO,
        EditorInfo.IME_ACTION_NEXT,
        EditorInfo.IME_ACTION_PREVIOUS,
        EditorInfo.IME_ACTION_SEARCH,
        EditorInfo.IME_ACTION_SEND,
        -> action

        else -> null
    }
}

/**
 * True when [text] starts with an ASCII digit (`0`–`9`), excluding
 * full-width and other Unicode numerals (`５`, `²`, `①`, `٣`).
 *
 * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.isAsciiDigit`.
 */
internal fun isAsciiDigit(text: String): Boolean = text.isNotEmpty() && text[0] in '0'..'9'

/**
 * Whether typing [char] spends a one-shot Shift: only a cased letter does.
 * Tone digits, the hyphen, TPS Bopomofo and TPS tone marks carry no case,
 * so a Shift stays armed across them for the next letter.
 */
internal fun consumesSingleShift(char: String): Boolean {
    if (char.isEmpty()) return false
    // A code point, as iOS reads a Unicode scalar — a supplementary-plane letter counts.
    val first = char.codePointAt(0)
    return Character.isUpperCase(first) || Character.isLowerCase(first)
}

/**
 * Pure-function classifier: returns `true` when [char] enters composing
 * mode (romanization letters, TPS bopomofo, TPS tone marks, hyphen
 * boundary, ˙). Used by [TextInputKeyHandler.handleTaigiInput];
 * exposed at file scope so pure-JVM tests can cover the table.
 */
internal fun isComposingCharacter(char: String): Boolean {
    val first = char.firstOrNull() ?: return false
    // isLetter() covers: a-z, A-Z (Lu/Ll), TPS bopomofo ㄅ-ㆷ (Lo),
    // TPS tone marks ˋ ˊ ˇ ˆ (Lm).
    // Three TPS tone marks are Sk (Symbol, modifier), not caught by isLetter:
    //   ˪ (U+02EA, tone 3), ˫ (U+02EB, tone 7), ˙ (U+02D9, tone 8)
    // and the tone-8 dot after ㆴㆵㆻㆷ is the combining U+0307 (Mn), which
    // the engine's TPS auto-correct stores in place of the typed ˙.
    return first.isLetter() ||
        first == '-' ||
        first == '˪' ||
        first == '˫' ||
        first == '˙' ||
        first == '\u0307'
}

/**
 * Backspace deletion action chosen from editor capability + cursor context.
 * Resolved by [resolveBackspaceDeletion], applied by [TextInputKeyHandler] —
 * split out so the dispatch table is unit-testable without an InputConnection
 * mock.
 */
internal sealed interface BackspaceDeletion {
    // TYPE_NULL editor (terminal / some games): raw DOWN+UP key event.
    object RawKeyEvent : BackspaceDeletion

    // Active selection: replace it with empty text.
    object Selection : BackspaceDeletion

    // Cursor at field start: nothing to delete.
    object NoOp : BackspaceDeletion

    // Editor refused to expose context: degraded single code-point delete.
    object CodePoint : BackspaceDeletion

    // Rich editor: delete the last grapheme cluster ([length] UTF-16 units).
    data class Grapheme(
        val length: Int,
    ) : BackspaceDeletion
}

/**
 * Pure backspace dispatch: maps editor capability + cursor context to a
 * [BackspaceDeletion]. TYPE_NULL wins first (raw key only), then an active
 * selection, then the cursor-context cases. Exposed at file scope so pure-JVM
 * tests lock the table; the InputConnection calls that apply each action stay
 * dogfood-verified.
 */
internal fun resolveBackspaceDeletion(
    inputType: Int,
    hasSelection: Boolean,
    textBefore: String?,
): BackspaceDeletion =
    when {
        (inputType and InputType.TYPE_MASK_CLASS) == InputType.TYPE_NULL -> BackspaceDeletion.RawKeyEvent
        hasSelection -> BackspaceDeletion.Selection
        textBefore == null -> BackspaceDeletion.CodePoint
        textBefore.isEmpty() -> BackspaceDeletion.NoOp
        else -> BackspaceDeletion.Grapheme(lastGraphemeLength(textBefore))
    }

/**
 * UTF-16 length of the last grapheme cluster in [text], for backspace
 * deletion. [BreakIterator] keeps emoji / ZWJ sequences / combining marks /
 * flags as one user-perceived character on-device (ICU-backed); code-point
 * counting would split them. A fresh iterator per call: the type is not
 * thread-safe.
 */
internal fun lastGraphemeLength(text: String): Int {
    if (text.isEmpty()) return 0
    val iterator = BreakIterator.getCharacterInstance()
    iterator.setText(text)
    return iterator.last() - iterator.previous()
}

/**
 * The last user-perceived character of [text], whole — a supplementary-plane
 * Hanji like 𣍐 (a surrogate pair) is never split; "" when [text] is empty.
 * CROSS-PLATFORM INVARIANT — mirrors Swift `String.last` in iOS
 * `ActionHandler+KeyActions.swift` backspace re-predict (`trimmedText.last`).
 * Drift causes silent divergence.
 */
internal fun lastGrapheme(text: String): String = text.takeLast(lastGraphemeLength(text))

/**
 * Whether the key [code] / [label] writes nothing and moves no caret — shift, the
 * layout-page and emoji-page keys, the `文/A` script-swap key, and the TPS ↻ key
 * (it edits only the composition) — so the auto-space arm outlives it.
 * `VIEW_NUMERIC_ADVANCED` is left out: under full width it writes `、`. `VIEW_GOOD_TAIGI` and `VIEW_ENGLISH`
 * never get here: `TextInputManager.sendKeyPress` handles them.
 * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.keepsAutoSpaceArm`.
 */
internal fun keepsAutoSpaceArm(
    code: Int,
    label: String = "",
): Boolean =
    label == CustomLayout.CYCLE_KEY ||
        when (code) {
            KeyCode.SHIFT,
            KeyCode.TRANSLATE,
            KeyCode.VIEW_CHARACTERS,
            KeyCode.VIEW_NUMERIC,
            KeyCode.VIEW_PHONE,
            KeyCode.VIEW_PHONE2,
            KeyCode.VIEW_SYMBOLS,
            KeyCode.VIEW_SYMBOLS2,
            KeyCode.SWITCH_TO_MEDIA_CONTEXT,
            KeyCode.SWITCH_TO_TEXT_CONTEXT,
            -> true
            else -> false
        }

/**
 * Whether an idle Space press should be absorbed by the auto-inserted space
 * already in front of the caret (`INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE`).
 * Requires the provenance arm + live candidate-spacing switch, a collapsed
 * caret, and a space immediately before it.
 *
 * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.shouldSwallowIdleSpace`.
 * Drift causes silent divergence.
 */
internal fun shouldSwallowIdleSpace(
    isAutoSpaceSwapArmed: Boolean,
    hasSelection: Boolean,
    textBeforeCaret: String?,
): Boolean = isAutoSpaceSwapArmed && !hasSelection && textBeforeCaret?.endsWith(" ") == true
