package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GridSettingsTest {
    @Test
    fun existingAssignmentsSurviveNewOptionsAndIndependentResets() {
        val original = List(18) { if (it == 0) "n" else "" }
        val legacy = GridSettings("11010" + original.joinToString("\u001f"))
        assertEquals("1101010000", legacy.flags)
        assertEquals(original, legacy.quick)
        assertTrue(legacy.marks.isEmpty())

        val symbols = List(18) { if (it == 10) "」" else "" }
        val saved = GridSettings(legacy.encode(flags = "11010011", marks = symbols))
        assertEquals("1101001100", saved.flags)
        assertEquals(symbols, saved.marks)
        assertEquals(original, saved.quick)
        assertEquals(symbols, GridSettings(saved.encode(quick = emptyList())).marks)
        assertEquals(original, GridSettings(saved.encode(marks = emptyList())).quick)
    }

    @Test
    fun independentToneAndWheelBanksKeepLiteralSpaces() {
        val base = GridSettings("11010")
        assertEquals("0100", base.extra)
        val custom = List(18) { if (it == 9) "@2" else "" }
        val ring = List(9) { if (it == 1) " ê " else "" }
        val saved = GridSettings(base.encode(extra = "1111", open = custom, stopped = custom, ring = ring))
        val edited = GridSettings(saved.encodeWith(saved.slots - GoodTaigiSlotBank.OPEN_TONES))
        assertEquals("1111", edited.extra)
        assertTrue(edited.open.isEmpty())
        assertEquals(custom, edited.stopped)
        assertEquals(ring, edited.ring)
    }

    @Test
    fun fingerTrail_isOffUntilSwitchedOn_andSurvivesOtherEdits() {
        val base = GridSettings("11010")
        assertFalse(base.showsTrail)
        val on = GridSettings(base.encode(flags = base.flags.replaceRange(8, 9, "1")))
        assertTrue(on.showsTrail)
        assertTrue(GridSettings(on.encode(extra = "1111")).showsTrail)
        assertEquals("1101010010", on.flags)
    }

    @Test
    fun flickPages_areOffUntilSwitchedOn_andSurviveOtherEdits() {
        val base = GridSettings("11010")
        assertFalse(base.hasFlickPages)
        assertFalse("a string saved before the switch", GridSettings("11010\u001e1001").hasFlickPages)
        val on = GridSettings(base.encode(flags = base.flags.replaceRange(9, 10, "1")))
        assertTrue(on.hasFlickPages)
        assertTrue(GridSettings(on.encode(extra = "1111")).hasFlickPages)
        assertTrue("the grid's own string", GridSettings(on.encodeWith(emptyMap())).hasFlickPages)
    }

    @Test
    fun clearingEveryDirectionDoesNotRestoreDefaults() {
        val blank = List(18) { "" }
        val saved = GridSettings(GridSettings("01010").encode(quick = blank, marks = blank))
        assertEquals(blank, saved.marks)
        assertEquals(blank, saved.quick)
    }

    // A string saved while the wheel still had a style and two tints (three more digits after the switches).
    @Test
    fun removedWheelStyleDigitsLeaveTheOtherSettingsAlone() {
        val quick = List(18) { if (it == 0) "n" else "" }
        val open = List(18) { if (it == 9) "@2" else "" }
        val ring = List(9) { if (it == 1) " ê " else "" }

        fun bank(values: List<String>) = values.joinToString("\u001f")
        val stored = listOf("11110" + bank(quick), "011", "", "1011234", bank(open), "", bank(ring)).joinToString("\u001e")
        val read = GridSettings(stored)
        assertEquals("1111001100", read.flags)
        assertFalse(read.showsTrail)
        assertEquals("1011", read.extra)
        assertEquals(quick, read.quick)
        assertEquals(open, read.open)
        assertEquals(ring, read.ring)

        val saved = GridSettings(read.encode())
        assertEquals(read.flags, saved.flags)
        assertEquals(read.extra, saved.extra)
        assertEquals(read.slots, saved.slots)
    }
}
