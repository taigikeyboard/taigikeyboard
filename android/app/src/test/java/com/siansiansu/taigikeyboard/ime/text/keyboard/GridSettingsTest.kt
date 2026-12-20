package com.siansiansu.taigikeyboard.ime.text.keyboard

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GridSettingsTest {
    @Test
    fun existingAssignmentsSurviveNewOptionsAndIndependentResets() {
        val original = List(18) { if (it == 0) "n" else "" }
        val legacy = GridSettings("11010" + original.joinToString("\u001f"))
        assertEquals("11010100", legacy.flags)
        assertEquals(original, legacy.quick)
        assertTrue(legacy.marks.isEmpty())

        val symbols = List(18) { if (it == 10) "」" else "" }
        val saved = GridSettings(legacy.encode(flags = "11010011", marks = symbols))
        assertEquals("11010011", saved.flags)
        assertEquals(symbols, saved.marks)
        assertEquals(original, saved.quick)
        assertEquals(symbols, GridSettings(saved.encode(quick = emptyList())).marks)
        assertEquals(original, GridSettings(saved.encode(marks = emptyList())).quick)
    }

    @Test
    fun clearingEveryDirectionDoesNotRestoreDefaults() {
        val blank = List(18) { "" }
        val saved = GridSettings(GridSettings("01010").encode(quick = blank, marks = blank))
        assertEquals(blank, saved.marks)
        assertEquals(blank, saved.quick)
    }
}
