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
import com.siansiansu.taigikeyboard.engine.transformInputCase
import com.siansiansu.taigikeyboard.ime.core.TaigiKeyboard
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import com.siansiansu.taigikeyboard.ime.core.logging.tdebug
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.CandidateUpdateCoordinator
import com.siansiansu.taigikeyboard.ime.text.CapsStateManager
import com.siansiansu.taigikeyboard.ime.text.candidates.appendAutoSpace
import com.siansiansu.taigikeyboard.ime.text.candidates.joinerReplacesAutoSpace
import com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager
import com.siansiansu.taigikeyboard.ime.text.composing.clearHostComposingRegion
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
    }

    // Clears any residual host composing region without committing its
    // content. Called at session-start + non-composing fallback paths
    // (DELETE / ENTER / NUMERIC-PHONE key) where a stale region could
    // otherwise be silently committed by a bare `finishComposingText()`.
    // Pinned by `INVARIANT_composing_clear_preedit_does_not_commit`
    // (`behavioral-invariants.md` §13).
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
        taigikeyboard.beginInputEvent()
        if (keepsAutoSpaceArm(keyData.code, keyData.label)) taigikeyboard.retainAutoSpaceArm()
        val ic = taigikeyboard.currentInputConnection

        when (keyData.code) {
            KeyCode.DELETE -> {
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
                        commitNonComposingCharacter(it, "、")
                        it.endBatchEdit()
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
                        resetComposingText()
                        when (keyData.type) {
                            KeyType.CHARACTER,
                            KeyType.NUMERIC,
                            -> {
                                val text = keyData.code.toChar().toString()
                                ic?.commitText(text, 1)
                            }

                            else -> {
                                when (keyData.code) {
                                    KeyCode.PHONE_PAUSE,
                                    KeyCode.PHONE_WAIT,
                                    -> {
                                        val text = keyData.code.toChar().toString()
                                        ic?.commitText(text, 1)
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

        // English mode: update candidates after backspace
        if (prefs.inputMode == "english") {
            candidateCoordinator.updateEnglishCandidates()
            return
        }

        // NextWord: re-predict from remaining text
        val textBeforeCursor = ic.getTextBeforeCursor(100, 0)?.toString() ?: ""
        smartbarManager.handleBackspaceForNextWord(textBeforeCursor)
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
    // commitText clears it atomically, the no-selection branch calls
    // resetComposingText (zero-then-finish) first. The clear is deliberately
    // skipped when a selection is present — there setComposingText("") would
    // itself delete the selection and the following delete would double-delete.
    private fun deleteCommittedTextBackward(ic: InputConnection) {
        val inputType = taigikeyboard.currentInputEditorInfo?.inputType ?: InputType.TYPE_NULL
        val isRawEditor = (inputType and InputType.TYPE_MASK_CLASS) == InputType.TYPE_NULL
        val hasSelection = !isRawEditor && !ic.getSelectedText(0).isNullOrEmpty()

        // Only the no-selection rich path reads cursor context + defensively
        // clears a stale composing region; TYPE_NULL and selection need neither.
        val readsContext = !isRawEditor && !hasSelection
        if (readsContext) resetComposingText()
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
            // Model B §10.3: clear the candidate strip + NextWord state
            // BEFORE the commit so the engine's terminal next-word decision
            // (carried by commitComposition→CommitRaw) SURVIVES. clearCandidates()
            // bumps the NextWord generation; running it AFTER the commit (the
            // old order) stale-drops the engine's in-flight prediction query
            // (= Enter regression). The engine effect is the SOLE
            // association/prediction source — the old manual
            // handleNextWordPrediction double-recorded the association and
            // wasted the engine's prediction. Enter KEEPS the engine
            // prediction (nothing clears between this commit and the async
            // render). clearCandidates() only touches the smartbar strip +
            // NextWord state, never the IC composing region (owned by
            // ComposingManager), so running it pre-commit is safe.
            smartbarManager.clearCandidates()
            val outcome = composingManager?.commitComposition(ic)

            // The first Enter in an action field (Send / Search / Go …) only
            // confirms the composition, with no auto space; the next Enter runs
            // the action (CROSS-PLATFORM INVARIANT — mirrors iOS
            // ActionHandler.handleReturnAction).
            logger.debug(TAG) { "[ENTER] composing mode, editorAction=$editorAction" }
            if (editorAction != null) return

            // Auto-space follows what the commit WROTE, as the engine judged it
            // (`CommitResolution.earns_auto_space`: romanization off the TPS
            // input mode, no trailing hyphen); the gate is Auto-Space alone,
            // as a raw commit is no bracket unit. A commit that wrote nothing
            // earns nothing (CROSS-PLATFORM INVARIANT — mirrors iOS
            // ActionHandler.handleReturnAction and the desktops).
            val earnsAutoSpace = (outcome as? ContinuousCommitOutcome.Finalized)?.earnsAutoSpace == true
            appendAutoSpace(taigikeyboard, ic, earnsAutoSpace && prefs.isAutoSpaceEnabled)
            // Model B §10.3: NO manual handleNextWordPrediction. The engine's
            // terminal next-word decision (from commitComposition→CommitRaw
            // above, run via dispatchComposingNextWordDecision) is the
            // SOLE association/prediction source; clearCandidates() was moved
            // before the commit so that engine prediction survives → Enter
            // keeps showing next-word predictions.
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

        // English mode: commit space, clear candidates
        if (prefs.inputMode == "english") {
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
            // Model B §10.3: the engine commit (commitComposition→CommitRaw)
            // carries the terminal next-word decision → records the
            // association (the SOLE source; the old manual
            // handleNextWordPrediction double-recorded it AND re-showed the
            // prediction — the Model-B Space regression). Space SUPPRESSES the
            // next-word *display*: clearCandidates() runs AFTER the commit
            // (kept order) → bumps the NextWord generation so the engine's
            // in-flight prediction query is dropped stale.
            composingManager?.commitComposition(ic)
            ic.commitText(" ", 1)
            // A space press that wrote a space: the first half of a double
            // space, as after a word typed without composing.
            // CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.handleSpaceAction`.
            taigikeyboard.notePlainSpace()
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
     * event was a space press that wrote or swallowed a space, nothing is
     * selected and the engine's `doubleSpacePeriod` earns a period — replaces
     * the spaces before the caret with it, so the period sits on the word:
     * `word ` → `word. `, and the same however many spaces already stood after
     * the word before the first press (the auto space after a pick, or spaces
     * typed earlier): `word     ` → `word. `. Always on, no setting. Returns
     * the period written, or null for a plain/swallowed space.
     *
     * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.insertSpaceOrDoubleSpacePeriod`.
     */
    private fun commitSpaceOrDoubleSpacePeriod(
        ic: InputConnection,
        isFullWidthPunctuation: Boolean,
    ): String? {
        if (taigikeyboard.isAutoSpaceSwapArmed) {
            val hasSelection = !ic.getSelectedText(0).isNullOrEmpty()
            val textBeforeCaret = if (hasSelection) null else ic.getTextBeforeCursor(1, 0)?.toString()
            val shouldSwallow =
                shouldSwallowIdleSpace(
                    isAutoSpaceSwapArmed = true,
                    hasSelection = hasSelection,
                    textBeforeCaret = textBeforeCaret,
                )
            if (shouldSwallow) {
                taigikeyboard.notePlainSpace()
                return null
            }
        }
        var trailingSpaces = 0
        // The selection is read last: most second spaces earn no period.
        val replacement =
            taigikeyboard.millisSincePlainSpace
                ?.let { millis ->
                    doubleSpaceContext { length -> ic.getTextBeforeCursor(length, 0) }?.let { text ->
                        trailingSpaces = doubleSpaceTrailingSpaces(text)
                        RustEngineBridge.doubleSpacePeriod(doubleSpaceTail(text), millis, isFullWidthPunctuation)
                    }
                }?.takeIf { ic.getSelectedText(0).isNullOrEmpty() }
        if (replacement == null) {
            ic.commitText(" ", 1)
            taigikeyboard.notePlainSpace()
            return null
        }
        ic.deleteSurroundingText(trailingSpaces, 0)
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
        // Unbound window (app-switch gap) or non-composing editor: the key is
        // dropped; the reason is logged so a "first key did nothing" report is
        // attributable.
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

        // English mode: commit directly; punctuation still swaps with an auto space
        // a suggestion pick wrote (`hello ` + `,` → `hello, `).
        if (prefs.inputMode == "english") {
            commitNonComposingCharacter(ic, char)
            releaseSingleShift()
            candidateCoordinator.updateEnglishCandidates()
            return
        }

        val manager =
            composingManager
                ?: return logger.debug(TAG) { "[TAIGI] fn=handleTaigiInput dropped reason=no-composing-manager" }

        // Standalone digit: commit directly without entering composing mode.
        // Digits only enter composing as tone markers appended to existing romanization.
        if (!manager.isComposing() && char.length == 1 && char[0].isDigit()) {
            ic.commitText(char, 1)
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
                if (isTps) manager.tpsKey(char, ic) else manager.startComposing(char, ic)
                if (manager.isComposing()) taigikeyboard.promoteAutoSpaceArmToComposition()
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
            if (manager.isComposing()) {
                manager.commitComposition(ic)
            }
            commitNonComposingCharacter(ic, char)
            smartbarManager.clearCandidates()
            // Text going into the document without passing through a
            // composition is still context: a full stop typed here is what
            // ends the sentence the next-word learning would otherwise carry
            // across (§40; mirrors desktop-core `note_character_typed_outside_composition`).
            if (isContextCharacterOutsideComposition(char)) {
                smartbarManager.noteCharacterTypedOutsideComposition(char)
            }
            return
        }
    }

    // CROSS-PLATFORM INVARIANT — mirrors iOS
    // ActionHandler.insertNonComposingCharacter. Drift causes silent divergence.

    /**
     * Commit a non-composing character (punctuation / symbol), applying the
     * auto-space "smart punctuation" swap: when auto-space is active and the
     * char before the cursor is the auto-inserted trailing space, attaching
     * punctuation deletes that space and re-inserts it AFTER the punctuation
     * (`guá ` + `?` → `guá? `, never `guá ?`). A full-width attaching mark
     * and a joiner take the space's place instead (`taigi ` + `，` →
     * `taigi，`; `hōo ` + `·` → `hōo·`).
     */
    private fun commitNonComposingCharacter(
        ic: InputConnection,
        char: String,
    ) {
        val isArmed = taigikeyboard.isAutoSpaceSwapArmed
        val attaches = isArmed && RustEngineBridge.isAttachingPunctuation(char)
        val joins =
            isArmed &&
                joinerReplacesAutoSpace(prefs.inputMode == "english", prefs.syllableSeparator) &&
                RustEngineBridge.isJoinerPunctuation(char)
        // No-selection guard: with an active selection the preceding space is
        // text before the selection, not an auto-space; the punctuation must
        // replace the selection normally (Codex P2).
        if ((attaches || joins) &&
            ic.getSelectedText(0).isNullOrEmpty() &&
            ic.getTextBeforeCursor(1, 0)?.toString() == " "
        ) {
            val isSpaced = attaches && RustEngineBridge.isSpacedPunctuation(char)
            ic.deleteSurroundingText(1, 0)
            ic.commitText(if (isSpaced) "$char " else char, 1)
            // Re-armed on the space the swap just wrote, so `?!` chains keep
            // swapping (`guá? ` + `!` → `guá?! `). A full-width mark or a
            // joiner wrote no space.
            if (isSpaced) taigikeyboard.armAutoSpaceSwap()
            return
        }
        ic.commitText(char, 1)
    }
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
 * The spaces a double-space period replaces: every ASCII space the text
 * before the caret ends in, so the period lands right after the word.
 * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.doubleSpaceTrailingSpaces`.
 */
internal fun doubleSpaceTrailingSpaces(textBeforeCaret: CharSequence): Int = textBeforeCaret.length - textBeforeCaret.trimEnd(' ').length

/** UTF-16 units the double-space rule reads before the caret at first. */
private const val DOUBLE_SPACE_FIRST_READ = 64

/** The most the double-space rule reads; a longer run of spaces earns no period. */
private const val DOUBLE_SPACE_LONGEST_READ = 16_384

/**
 * The text before the caret the double-space rule needs, from [read] (the
 * last so many UTF-16 units, as `InputConnection.getTextBeforeCursor`): every
 * trailing ASCII space and the code point before them. It reads twice as far
 * back while the spaces, or the spaces and half a surrogate pair, fill what
 * it read. Null when the host gives no text.
 */
internal fun doubleSpaceContext(read: (Int) -> CharSequence?): CharSequence? {
    var length = DOUBLE_SPACE_FIRST_READ
    while (true) {
        val text = read(length) ?: return null
        val reachesThePrecedingCodePoint = text.length - doubleSpaceTrailingSpaces(text) >= 2
        if (reachesThePrecedingCodePoint || text.length < length || length >= DOUBLE_SPACE_LONGEST_READ) return text
        length *= 2
    }
}

/**
 * The end of [textBeforeCaret] the double-space rule reads: every trailing
 * ASCII space and the code point before them (two UTF-16 units, less a split
 * surrogate pair's low half), however many spaces.
 * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.doubleSpaceTail` (Characters).
 */
internal fun doubleSpaceTail(textBeforeCaret: CharSequence): String {
    val tail = textBeforeCaret.toString().takeLast(doubleSpaceTrailingSpaces(textBeforeCaret) + 2)
    return if (tail.firstOrNull()?.isLowSurrogate() == true) tail.drop(1) else tail
}

/**
 * Whether the key [code] / [label] writes nothing and moves no caret — shift, the
 * layout-page and emoji-page keys, and the TPS ↻ key (it edits only the
 * composition) — so the auto-space arm outlives it.
 * `VIEW_NUMERIC_ADVANCED` is left out: under full width it writes `、`.
 * CROSS-PLATFORM INVARIANT — mirrors iOS `ActionHandler.keepsAutoSpaceArm`.
 */
internal fun keepsAutoSpaceArm(
    code: Int,
    label: String = "",
): Boolean =
    label == CustomLayout.CYCLE_KEY ||
        when (code) {
            KeyCode.SHIFT,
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
