package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind

/**
 * OS-native caret anchor and arm-mirror helper for Android auto-space
 * (auto-space revamp D9–D10, D13). Keeps the logical provenance FSM in
 * `engine/composing`; tracks only whether an idle engine arm is live, whether
 * an English-mode pick wrote a trailing space (D13), and the expected UTF-16
 * caret offset so `onUpdateSelection` disarms on genuine touch-caret moves
 * without false-disarming on stale pre-commit callbacks.
 */
internal class AutoSpaceHostTracker {
    var engineSpaceArmed: Boolean = false
        private set
    var engineRomanSpaceArmed: Boolean = false
        private set
    var engineBareHanjiArmed: Boolean = false
        private set
    var englishAutoSpaceArmed: Boolean = false
        private set
    var isCompositionCaretArmed: Boolean = false
        private set

    var wasEngineSpaceArmedAtEventStart: Boolean = false
        private set
    var wasEngineRomanSpaceArmedAtEventStart: Boolean = false
        private set
    var wasEnglishAutoSpaceArmedAtEventStart: Boolean = false
        private set
    var didUpdateEngineAutoSpaceInEvent: Boolean = false

    var armedCaretOffset: Int? = null
        private set
    private var lastSelectionStart: Int = -1
    private var lastSelectionEnd: Int = -1
    private var lastCandidatesStart: Int = -1

    val hasAnyAutoSpaceArm: Boolean
        get() = engineSpaceArmed || engineBareHanjiArmed || englishAutoSpaceArmed

    fun beginInputEvent() {
        wasEngineSpaceArmedAtEventStart = engineSpaceArmed
        engineSpaceArmed = false
        wasEngineRomanSpaceArmedAtEventStart = engineRomanSpaceArmed
        engineRomanSpaceArmed = false
        wasEnglishAutoSpaceArmedAtEventStart = englishAutoSpaceArmed
        englishAutoSpaceArmed = false
        didUpdateEngineAutoSpaceInEvent = false
    }

    fun retainAutoSpaceArm() {
        engineSpaceArmed = wasEngineSpaceArmedAtEventStart
        engineRomanSpaceArmed = wasEngineRomanSpaceArmedAtEventStart
        englishAutoSpaceArmed = wasEnglishAutoSpaceArmedAtEventStart
        didUpdateEngineAutoSpaceInEvent = true
    }

    fun applyEngineArm(
        nextArm: AutoSpaceArmKind,
        armedCaretOffset: Int?,
    ) {
        didUpdateEngineAutoSpaceInEvent = true
        lastCandidatesStart = -1
        when (nextArm) {
            AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE -> {
                engineSpaceArmed = true
                engineRomanSpaceArmed = true
                engineBareHanjiArmed = false
                this.armedCaretOffset = armedCaretOffset
            }

            AutoSpaceArmKind.AUTO_SPACE_ARM_BRACKET_SPACE -> {
                engineSpaceArmed = true
                engineRomanSpaceArmed = false
                engineBareHanjiArmed = false
                this.armedCaretOffset = armedCaretOffset
            }

            AutoSpaceArmKind.AUTO_SPACE_ARM_BARE_HANJI -> {
                engineSpaceArmed = false
                engineRomanSpaceArmed = false
                engineBareHanjiArmed = true
                this.armedCaretOffset = armedCaretOffset
            }

            else -> {
                engineSpaceArmed = false
                engineRomanSpaceArmed = false
                engineBareHanjiArmed = false
                this.armedCaretOffset = null
            }
        }
    }

    fun armEnglishAutoSpace(armedCaretOffset: Int?) {
        englishAutoSpaceArmed = true
        lastCandidatesStart = -1
        this.armedCaretOffset = armedCaretOffset
    }

    fun promoteToComposition(caretMatchesArm: Boolean = true) {
        isCompositionCaretArmed = wasEngineSpaceArmedAtEventStart && caretMatchesArm
    }

    fun clearCompositionArm() {
        isCompositionCaretArmed = false
    }

    fun clearEngineBareHanjiAndAnchor() {
        engineBareHanjiArmed = false
        armedCaretOffset = null
    }

    fun clearAll() {
        engineSpaceArmed = false
        engineRomanSpaceArmed = false
        engineBareHanjiArmed = false
        englishAutoSpaceArmed = false
        isCompositionCaretArmed = false
        armedCaretOffset = null
        lastCandidatesStart = -1
    }

    /**
     * Live caret-anchor check mirroring iOS `HostTextWriter.matchesArmedCaretAnchor()`.
     * Returns `false` if `ic` reports a non-collapsed selection or a live caret offset
     * disagreeing with `armedCaretOffset`. Returns `true` when `armedCaretOffset == null`
     * or `getExtractedText` is unavailable.
     */
    fun matchesArmedCaret(ic: InputConnection?): Boolean {
        val expected = armedCaretOffset ?: return true
        val extracted = ic?.getExtractedText(ExtractedTextRequest(), 0) ?: return true
        if (extracted.selectionStart != extracted.selectionEnd) return false
        return (extracted.startOffset + extracted.selectionEnd) == expected
    }

    fun seedSelection(
        selStart: Int,
        selEnd: Int,
    ) {
        lastSelectionStart = selStart
        lastSelectionEnd = selEnd
        lastCandidatesStart = -1
    }

    fun recordHostSelection(
        newSelStart: Int,
        newSelEnd: Int,
        candidatesStart: Int,
    ) {
        lastSelectionStart = newSelStart
        lastSelectionEnd = newSelEnd
        lastCandidatesStart = candidatesStart
    }

    /** Absolute UTF-16 offset where the current composing region begins (read pre-mutation). */
    fun computeMarkedCommitBase(
        ic: InputConnection,
        previousCaretUtf16: Int,
    ): Int? {
        val extracted = ic.getExtractedText(ExtractedTextRequest(), 0)
        if (extracted != null && extracted.selectionStart == extracted.selectionEnd) {
            val base = extracted.startOffset + extracted.selectionEnd - previousCaretUtf16
            if (base >= 0) return base
        }
        return lastCandidatesStart.takeIf { it >= 0 }
    }

    /** Absolute UTF-16 caret offset before an idle write (read pre-mutation). */
    fun computeIdleWriteBase(ic: InputConnection): Int? {
        val extracted = ic.getExtractedText(ExtractedTextRequest(), 0)
        if (extracted != null && extracted.selectionStart == extracted.selectionEnd) {
            return (extracted.startOffset + extracted.selectionEnd).takeIf { it >= 0 }
        }
        return if (lastSelectionStart >= 0 && lastSelectionStart == lastSelectionEnd) {
            lastSelectionStart
        } else {
            null
        }
    }

    /**
     * Whether an idle `onUpdateSelection` report reflects a real caret move or
     * selection change that must disarm auto-space. Reconciles mismatches
     * against live `getExtractedText` so stale pre-commit callbacks never wipe
     * a freshly armed space.
     */
    fun shouldDisarmOnSelectionUpdate(
        oldSelStart: Int,
        newSelStart: Int,
        newSelEnd: Int,
        candidatesStart: Int,
        candidatesEnd: Int,
        ic: InputConnection?,
    ): Boolean {
        if (!hasAnyAutoSpaceArm) return false
        val expected = armedCaretOffset
        if (newSelStart != newSelEnd) {
            val liveMatches = liveCaretMatchesExpected(ic, expected)
            return liveMatches != true
        }
        if (expected != null && newSelStart != expected) {
            return when (liveCaretMatchesExpected(ic, expected)) {
                true -> false
                false -> true
                null -> candidatesStart == -1 && candidatesEnd == -1
            }
        }
        if (expected == null &&
            newSelStart != -1 &&
            oldSelStart != -1 &&
            newSelStart != oldSelStart &&
            candidatesStart == -1 &&
            candidatesEnd == -1
        ) {
            return true
        }
        return false
    }

    private fun liveCaretMatchesExpected(
        ic: InputConnection?,
        expected: Int?,
    ): Boolean? {
        if (expected == null || ic == null) return null
        val extracted = ic.getExtractedText(ExtractedTextRequest(), 0) ?: return null
        val liveStart = extracted.startOffset + extracted.selectionStart
        val liveEnd = extracted.startOffset + extracted.selectionEnd
        return liveStart == expected && liveEnd == expected
    }
}
