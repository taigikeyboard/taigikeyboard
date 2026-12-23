package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.HostCursorContext
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.isAttachingPunctuation
import java.text.BreakIterator

// UTF-16 probe window on each side of the caret: enough to capture a
// supplementary-plane Hanji (2 UTF-16 units) plus combining marks without
// splitting surrogate pairs or decomposed POJ syllables (e.g. `o\u0358`, `𣍐`).
private const val CLUSTER_PROBE_UTF16 = 8

/**
 * Probes a 1-grapheme [HostCursorContext] from [ic] before any mutation
 * (auto-space revamp D6, D10). Under Jetpack Compose's
 * `RecordingInputConnection`, callers MUST invoke this before calling
 * `setComposingText`, `deleteSurroundingText`, or `commitText` inside a batch.
 */
internal fun probeHostCursorContext(
    ic: InputConnection,
    composingDisplay: String,
    caretMatchesArm: Boolean,
): HostCursorContext {
    if (!ic.getSelectedText(0).isNullOrEmpty()) {
        return HostCursorContext.UNAVAILABLE
    }
    val prefixBefore =
        if (composingDisplay.isNotEmpty()) {
            val rawBefore =
                ic.getTextBeforeCursor(composingDisplay.length + CLUSTER_PROBE_UTF16, 0)?.toString()
                    ?: return HostCursorContext.UNAVAILABLE
            if (!rawBefore.endsWith(composingDisplay)) {
                return HostCursorContext.UNAVAILABLE
            }
            rawBefore.dropLast(composingDisplay.length)
        } else {
            ic.getTextBeforeCursor(CLUSTER_PROBE_UTF16, 0)?.toString()
                ?: return HostCursorContext.UNAVAILABLE
        }
    val rawAfter = ic.getTextAfterCursor(CLUSTER_PROBE_UTF16, 0)?.toString().orEmpty()
    return HostCursorContext.available(
        caretMatchesArm = caretMatchesArm,
        charBefore = lastCluster(prefixBefore),
        charAfter = firstCluster(rawAfter),
        canDeleteSurrounding = true,
    )
}

/** Last grapheme cluster in [text], or `""` when empty. */
internal fun lastCluster(text: String): String {
    if (text.isEmpty()) return ""
    val iterator = BreakIterator.getCharacterInstance()
    iterator.setText(text)
    val end = iterator.last()
    val start = iterator.previous()
    return if (start == BreakIterator.DONE) "" else text.substring(start, end)
}

/** First grapheme cluster in [text], or `""` when empty. */
internal fun firstCluster(text: String): String {
    if (text.isEmpty()) return ""
    val iterator = BreakIterator.getCharacterInstance()
    iterator.setText(text)
    val start = iterator.first()
    val end = iterator.next()
    return if (end == BreakIterator.DONE) "" else text.substring(start, end)
}

/**
 * True when [charAfter] is horizontal whitespace (including `\u00A0` NBSP and
 * `\u3000` ideographic space, excluding line/paragraph breaks) or attaching
 * punctuation (D10 best-effort 1-char look-ahead). Mirrors
 * `engine/composing/src/auto_space.rs::char_after_suppresses_trailing` for
 * mobile English mode (D13).
 *
 * CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Actions/ActionHandler+Suggestions.swift charAfterSuppressesTrailingSpace.
 */
internal fun charAfterSuppressesTrailingSpace(
    charAfter: String,
    isAttachingPunctuation: (String) -> Boolean = RustEngineBridge::isAttachingPunctuation,
): Boolean {
    if (charAfter.isEmpty()) return false
    val first = charAfter.codePointAt(0)
    val isLineBreak =
        first == '\n'.code ||
            first == '\r'.code ||
            first == 0x000B ||
            first == 0x000C ||
            first == 0x0085 ||
            first == 0x2028 ||
            first == 0x2029
    val isUnicodeWhitespace =
        Character.isWhitespace(first) ||
            first == 0x00A0 ||
            first == 0x2007 ||
            first == 0x202F ||
            first == 0x3000
    if (isUnicodeWhitespace && !isLineBreak) return true
    return isAttachingPunctuation(charAfter)
}
