package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.ExtractedText
import android.view.inputmethod.ExtractedTextRequest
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
    composingCaretUtf16: Int = composingDisplay.length,
    promoteOwnNbsp: Boolean = false,
): HostCursorContext {
    if (!ic.getSelectedText(0).isNullOrEmpty()) {
        return HostCursorContext.SELECTION
    }
    val prefixBefore: String
    val suffixAfter: String
    if (composingDisplay.isNotEmpty()) {
        val clampedCaret = composingCaretUtf16.coerceIn(0, composingDisplay.length)
        val markedPrefix = composingDisplay.substring(0, clampedCaret)
        val markedSuffix = composingDisplay.substring(clampedCaret)
        val rawBefore =
            ic.getTextBeforeCursor(markedPrefix.length + CLUSTER_PROBE_UTF16, 0)?.toString()
                ?: return HostCursorContext.UNAVAILABLE
        if (!rawBefore.endsWith(markedPrefix)) {
            return HostCursorContext.UNAVAILABLE
        }
        prefixBefore = rawBefore.dropLast(markedPrefix.length)
        val rawAfter = ic.getTextAfterCursor(markedSuffix.length + CLUSTER_PROBE_UTF16, 0)?.toString()
        suffixAfter =
            if (markedSuffix.isNotEmpty()) {
                if (rawAfter == null || !rawAfter.startsWith(markedSuffix)) {
                    return HostCursorContext.UNAVAILABLE
                }
                rawAfter.drop(markedSuffix.length)
            } else {
                rawAfter.orEmpty()
            }
    } else {
        prefixBefore =
            ic.getTextBeforeCursor(CLUSTER_PROBE_UTF16, 0)?.toString()
                ?: return HostCursorContext.UNAVAILABLE
        suffixAfter = ic.getTextAfterCursor(CLUSTER_PROBE_UTF16, 0)?.toString().orEmpty()
    }
    val rawCharBefore = lastCluster(prefixBefore)
    val charBefore =
        if (promoteOwnNbsp && caretMatchesArm && rawCharBefore == "\u00A0") {
            " "
        } else {
            rawCharBefore
        }
    return HostCursorContext.available(
        caretMatchesArm = caretMatchesArm,
        charBefore = charBefore,
        charAfter = firstCluster(suffixAfter),
        canDeleteSurrounding = true,
    )
}

/**
 * Absolute `[start, end)` of [display] on the host when its collapsed cursor sits [caretUtf16]
 * into that text; `null` when the read fails, the selection is not collapsed, or the text around
 * the cursor differs.
 */
internal fun hostPreeditRegion(
    ic: InputConnection?,
    display: String,
    caretUtf16: Int,
): Pair<Int, Int>? {
    val snapshot = collapsedSnapshot(ic) ?: return null
    val start = snapshot.selectionEnd - caretUtf16
    if (start < 0 || !snapshot.text.startsWith(display, start)) return null
    return (snapshot.startOffset + start) to (snapshot.startOffset + start + display.length)
}

/**
 * Absolute start of [display] on the host, to place a caret inside it. As [hostPreeditRegion], but
 * a tap inside the preedit may have moved the cursor off [caretUtf16]: then the only occurrence
 * around the cursor counts, and `null` when there are several.
 */
internal fun hostPreeditStart(
    ic: InputConnection,
    display: String,
    caretUtf16: Int,
): Int? {
    val snapshot = collapsedSnapshot(ic) ?: return null
    val cursor = snapshot.selectionEnd
    val starts = (maxOf(0, cursor - display.length)..cursor).filter { snapshot.text.startsWith(display, it) }
    val start = starts.find { it == cursor - caretUtf16 } ?: starts.singleOrNull() ?: return null
    return snapshot.startOffset + start
}

/** One [InputConnection.getExtractedText] read, or `null` without text or with a selection. */
private fun collapsedSnapshot(ic: InputConnection?): ExtractedText? = ic?.getExtractedText(ExtractedTextRequest(), 0)?.takeIf { it.text != null && it.selectionStart == it.selectionEnd }

/** Last grapheme cluster in [text], or `""` when empty. */
internal fun lastCluster(text: String): String {
    if (text.isEmpty()) return ""
    val iterator = BreakIterator.getCharacterInstance()
    iterator.setText(text)
    val end = iterator.last()
    val start = iterator.previous()
    return if (start == BreakIterator.DONE) "" else text.substring(start, end)
}

/** The grapheme clusters of [text] in order: a letter and its combining marks (`o\u0358`) are one. */
internal fun clusters(text: String): List<String> =
    generateSequence(text) { it.substring(firstCluster(it).length) }
        .takeWhile { it.isNotEmpty() }
        .map(::firstCluster)
        .toList()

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
 * `\u3000` ideographic space, excluding line/paragraph breaks), attaching
 * punctuation or a closing mark (D10 best-effort 1-char look-ahead). Mirrors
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
    return charAfter in setOf("〉", "》", "’", "”", "\"") || isAttachingPunctuation(charAfter)
}
