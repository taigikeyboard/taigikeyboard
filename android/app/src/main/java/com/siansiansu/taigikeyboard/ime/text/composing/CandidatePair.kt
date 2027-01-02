package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.InputConnection

/** Single-event undo. Capture only after the host has flushed the candidate batch. */
internal class CandidatePair private constructor(
    private val connection: InputConnection,
    private val before: String,
    private val after: String,
) {
    fun deleteIfUnchanged(ic: InputConnection): Boolean =
        connection === ic &&
            ic.getSelectedText(0).isNullOrEmpty() &&
            ic.getTextBeforeCursor(32, 0)?.toString() == before &&
            ic.getTextAfterCursor(32, 0)?.toString() == after &&
            ic.deleteSurroundingText(1, 1)

    companion object {
        private val marks = setOf("（）", "()", "「」", "『』", "《》", "〈〉", "【】", "[]", "［］", "｛｝", "{}", "〔〕", "〖〗", "⟦⟧", "〘〙", "〚〛", "“”", "‘’", "\"\"", "''", "«»", "‹›", "„“", "︽︾", "︿﹀")

        fun accepts(text: String): Boolean = text in marks

        fun capture(
            ic: InputConnection,
            pair: String,
        ): CandidatePair? {
            if (!accepts(pair) || !ic.getSelectedText(0).isNullOrEmpty()) return null
            val before = ic.getTextBeforeCursor(32, 0)?.toString() ?: return null
            val after = ic.getTextAfterCursor(32, 0)?.toString() ?: return null
            if (!before.endsWith(pair.first()) || !after.startsWith(pair.last())) return null
            return CandidatePair(ic, before, after)
        }
    }
}
