package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.InputConnection
import org.junit.Assert.assertEquals
import org.junit.Test
import java.lang.reflect.Proxy

/**
 * Pins [clearHostComposingRegion] against a fake editor that follows the
 * `InputConnection.setComposingText` contract: with no composing span active,
 * the text replaces the selection.
 */
class ClearHostComposingRegionTest {
    private class FakeEditor(
        text: String,
        var selStart: Int,
        var selEnd: Int,
        var compStart: Int = -1,
        var compEnd: Int = -1,
    ) {
        val buffer = StringBuilder(text)

        val ic: InputConnection =
            Proxy.newProxyInstance(
                InputConnection::class.java.classLoader,
                arrayOf(InputConnection::class.java),
            ) { _, method, args ->
                when (method.name) {
                    "getSelectedText" -> if (selStart == selEnd) null else buffer.substring(selStart, selEnd)
                    "setComposingText" -> {
                        val newText = args[0].toString()
                        val (start, end) = if (compStart != -1) compStart to compEnd else selStart to selEnd
                        buffer.replace(start, end, newText)
                        compStart = start
                        compEnd = start + newText.length
                        selStart = compEnd
                        selEnd = compEnd
                        true
                    }
                    "finishComposingText" -> {
                        compStart = -1
                        compEnd = -1
                        true
                    }
                    else -> error("unexpected InputConnection.${method.name}")
                }
            } as InputConnection
    }

    @Test
    fun initialSelectionSurvivesSessionStartClear() {
        // File-rename dialog: "renametest.docx" with the basename [0, 10) selected.
        val editor = FakeEditor("renametest.docx", selStart = 0, selEnd = 10)

        clearHostComposingRegion(editor.ic)

        assertEquals("renametest.docx", editor.buffer.toString())
        assertEquals(0 to 10, editor.selStart to editor.selEnd)
    }

    @Test
    fun regionBesideSelectionIsKeptAndSelectionSurvives() {
        // Preedit "tsu" left at [0, 3) while the user selected "ok" at [4, 6).
        // Selected text wins: the region is only finished, kept as plain text.
        val editor = FakeEditor("tsu ok", selStart = 4, selEnd = 6, compStart = 0, compEnd = 3)

        clearHostComposingRegion(editor.ic)

        assertEquals("tsu ok", editor.buffer.toString())
        assertEquals(4 to 6, editor.selStart to editor.selEnd)
        assertEquals(-1 to -1, editor.compStart to editor.compEnd)
    }

    @Test
    fun staleComposingRegionIsDroppedWithoutCommit() {
        // Cursor after a stale preedit "tsu" left by an earlier session.
        val editor = FakeEditor("ok tsu", selStart = 6, selEnd = 6, compStart = 3, compEnd = 6)

        clearHostComposingRegion(editor.ic)

        assertEquals("ok ", editor.buffer.toString())
        assertEquals(-1 to -1, editor.compStart to editor.compEnd)
    }
}
