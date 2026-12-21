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
    fun independentToneAndWheelBanksKeepLiteralSpaces() {
        val base = GridSettings("11010")
        assertEquals("0100000", base.extra)
        val custom = List(18) { if (it == 9) "@2" else "" }
        val ring = List(9) { if (it == 1) " ê " else "" }
        val saved = GridSettings(base.encode(extra = "1111212", open = custom, stopped = custom, ring = ring))
        val edited = GridSettings(saved.save(2, emptyList()))
        assertEquals("1111212", edited.extra)
        assertTrue(edited.open.isEmpty())
        assertEquals(custom, edited.stopped)
        assertEquals(ring, edited.ring)
    }

    @Test
    fun clearingEveryDirectionDoesNotRestoreDefaults() {
        val blank = List(18) { "" }
        val saved = GridSettings(GridSettings("01010").encode(quick = blank, marks = blank))
        assertEquals(blank, saved.marks)
        assertEquals(blank, saved.quick)
    }
}
