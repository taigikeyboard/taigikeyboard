package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.ExtractedTextRequest
import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind

internal enum class CaretArmMatch {
    VERIFIED,
    ASSUMED_UNAVAILABLE,
    MISMATCH,
}

internal data class WriteBaseAnchor(
    val offset: Int,
    val sentinelIndex: Int? = null,
)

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
    var engineBareHanjiArmed: Boolean = false
        private set
    var englishAutoSpaceArmed: Boolean = false
        private set
    var isCompositionCaretArmed: Boolean = false
        private set
    var isCompositionCaretVerified: Boolean = false
        private set

    var wasEngineSpaceArmedAtEventStart: Boolean = false
        private set
    var wasEnglishAutoSpaceArmedAtEventStart: Boolean = false
        private set
    var didUpdateEngineAutoSpaceInEvent: Boolean = false

    var armedCaretOffset: Int? = null
        private set
    var sentinelCharIndex: Int? = null
        private set
    private var lastSelectionStart: Int = -1
    private var lastSelectionEnd: Int = -1
    private var lastCandidatesStart: Int = -1

    val sentinelShiftedCaretOffset: Int?
        get() {
            val expected = armedCaretOffset ?: return null
            return if (sentinelCharIndex != null && expected > 1) expected - 1 else null
        }

    val hasAnyAutoSpaceArm: Boolean
        get() = engineSpaceArmed || engineBareHanjiArmed || englishAutoSpaceArmed

    fun beginInputEvent() {
        wasEngineSpaceArmedAtEventStart = engineSpaceArmed
        engineSpaceArmed = false
        wasEnglishAutoSpaceArmedAtEventStart = englishAutoSpaceArmed
        englishAutoSpaceArmed = false
        didUpdateEngineAutoSpaceInEvent = false
    }

    fun retainAutoSpaceArm() {
        engineSpaceArmed = wasEngineSpaceArmedAtEventStart
        englishAutoSpaceArmed = wasEnglishAutoSpaceArmedAtEventStart
        didUpdateEngineAutoSpaceInEvent = true
    }

    fun applyEngineArm(
        nextArm: AutoSpaceArmKind,
        armedCaretOffset: Int?,
        sentinelIndex: Int? = null,
    ) {
        didUpdateEngineAutoSpaceInEvent = true
        lastCandidatesStart = -1
        when (nextArm) {
            AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE -> {
                engineSpaceArmed = true
                engineBareHanjiArmed = false
                this.armedCaretOffset = armedCaretOffset
                sentinelCharIndex = sentinelIndex
            }

            AutoSpaceArmKind.AUTO_SPACE_ARM_BRACKET_SPACE -> {
                engineSpaceArmed = true
                engineBareHanjiArmed = false
                this.armedCaretOffset = armedCaretOffset
                sentinelCharIndex = sentinelIndex
            }

            AutoSpaceArmKind.AUTO_SPACE_ARM_BARE_HANJI -> {
                engineSpaceArmed = false
                engineBareHanjiArmed = true
                this.armedCaretOffset = armedCaretOffset
                sentinelCharIndex = sentinelIndex
            }

            else -> {
                engineSpaceArmed = false
                engineBareHanjiArmed = false
                this.armedCaretOffset = null
                sentinelCharIndex = null
            }
        }
    }

    fun armEnglishAutoSpace(
        armedCaretOffset: Int?,
        sentinelIndex: Int? = null,
    ) {
        englishAutoSpaceArmed = true
        lastCandidatesStart = -1
        this.armedCaretOffset = armedCaretOffset
        sentinelCharIndex = sentinelIndex
    }

    fun promoteToComposition(
        caretMatchesArm: Boolean = true,
        caretVerified: Boolean = false,
    ) {
        isCompositionCaretArmed = wasEngineSpaceArmedAtEventStart && caretMatchesArm
        isCompositionCaretVerified = wasEngineSpaceArmedAtEventStart && caretVerified
    }

    fun clearCompositionArm() {
        isCompositionCaretArmed = false
        isCompositionCaretVerified = false
    }

    fun clearEngineBareHanjiAndAnchor() {
        engineBareHanjiArmed = false
        armedCaretOffset = null
        sentinelCharIndex = null
    }

    fun clearAll() {
        engineSpaceArmed = false
        engineBareHanjiArmed = false
        englishAutoSpaceArmed = false
        isCompositionCaretArmed = false
        isCompositionCaretVerified = false
        armedCaretOffset = null
        sentinelCharIndex = null
        lastCandidatesStart = -1
    }

    /**
     * Live caret-anchor check mirroring iOS `HostTextWriter.matchesArmedCaretAnchor()`.
     * Distinguishes [CaretArmMatch.VERIFIED] (required for own-NBSP promotion) from
     * [CaretArmMatch.ASSUMED_UNAVAILABLE] when `armedCaretOffset` or `getExtractedText`
     * is absent, and [CaretArmMatch.MISMATCH] on non-collapsed selection, moved caret,
     * or a non-Slate `\uFEFF` BOM still in place.
     */
    fun checkArmedCaret(ic: InputConnection?): CaretArmMatch {
        val expected = armedCaretOffset ?: return CaretArmMatch.ASSUMED_UNAVAILABLE
        val extracted = ic?.getExtractedText(ExtractedTextRequest(), 0) ?: return CaretArmMatch.ASSUMED_UNAVAILABLE
        if (extracted.selectionStart != extracted.selectionEnd) return CaretArmMatch.MISMATCH
        val liveCaret = extracted.startOffset + extracted.selectionEnd
        return if (matchesLiveCaret(extracted, liveCaret, expected)) {
            CaretArmMatch.VERIFIED
        } else {
            CaretArmMatch.MISMATCH
        }
    }

    fun matchesArmedCaret(ic: InputConnection?): Boolean = checkArmedCaret(ic) != CaretArmMatch.MISMATCH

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

    /** Absolute UTF-16 offset and optional preceding `\uFEFF` sentinel index for a composing commit. */
    fun computeMarkedCommitAnchor(
        ic: InputConnection,
        previousCaretUtf16: Int,
    ): WriteBaseAnchor? {
        val extracted = ic.getExtractedText(ExtractedTextRequest(), 0)
        if (extracted != null && extracted.selectionStart == extracted.selectionEnd) {
            val base = extracted.startOffset + extracted.selectionEnd - previousCaretUtf16
            if (base >= 0) {
                return WriteBaseAnchor(
                    offset = base,
                    sentinelIndex = sentinelIndexBefore(extracted, base),
                )
            }
        }
        return lastCandidatesStart.takeIf { it >= 0 }?.let { WriteBaseAnchor(offset = it) }
    }

    /** Absolute UTF-16 caret offset and optional preceding `\uFEFF` sentinel index before an idle write. */
    fun computeIdleWriteAnchor(ic: InputConnection): WriteBaseAnchor? {
        val extracted = ic.getExtractedText(ExtractedTextRequest(), 0)
        if (extracted != null && extracted.selectionStart == extracted.selectionEnd) {
            val base = extracted.startOffset + extracted.selectionEnd
            if (base >= 0) {
                return WriteBaseAnchor(
                    offset = base,
                    sentinelIndex = sentinelIndexBefore(extracted, base),
                )
            }
        }
        return if (lastSelectionStart >= 0 && lastSelectionStart == lastSelectionEnd) {
            WriteBaseAnchor(offset = lastSelectionStart)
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

    private fun sentinelIndexBefore(
        extracted: android.view.inputmethod.ExtractedText,
        base: Int,
    ): Int? {
        val text = extracted.text ?: return null
        if (base <= 0) return null
        val localPrev = base - 1 - extracted.startOffset
        if (localPrev < 0 || localPrev >= text.length) return null
        return if (text[localPrev] == '\uFEFF') base - 1 else null
    }

    private fun sentinelRemovedIn(extracted: android.view.inputmethod.ExtractedText): Boolean {
        val idx = sentinelCharIndex ?: return false
        val text = extracted.text ?: return false
        val localIdx = idx - extracted.startOffset
        if (localIdx < 0 || localIdx >= text.length) return false
        return text[localIdx] != '\uFEFF'
    }

    private fun matchesLiveCaret(
        extracted: android.view.inputmethod.ExtractedText,
        liveCaret: Int,
        expected: Int,
    ): Boolean {
        if (liveCaret == expected) return true
        if (sentinelShiftedCaretOffset == liveCaret && sentinelRemovedIn(extracted)) {
            // Lock in the post-removal offset so subsequent probes stay exact.
            armedCaretOffset = liveCaret
            sentinelCharIndex = null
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
        if (extracted.selectionStart != extracted.selectionEnd) return false
        val liveCaret = extracted.startOffset + extracted.selectionEnd
        return matchesLiveCaret(extracted, liveCaret, expected)
    }
}
