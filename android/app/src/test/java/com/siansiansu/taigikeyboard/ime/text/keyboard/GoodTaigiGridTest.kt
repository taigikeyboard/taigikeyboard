// When the GoodTaigi grid shows for a keyboard mode and script, and which key answers where.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GoodTaigiGridTest {
    @Test
    fun grid_showsForTheTaigiLettersOnly() {
        for (script in listOf("tl", "poj", "tps")) {
            assertTrue(script, showsGoodTaigiGrid("1", KeyboardMode.CHARACTERS, script, isSplit = false))
            assertFalse(script, showsGoodTaigiGrid("1", KeyboardMode.SYMBOLS, script, isSplit = false))
        }
        for (mode in KeyboardMode.entries) assertFalse("$mode", showsGoodTaigiGrid("1", mode, "english", isSplit = false))
        assertFalse("numeric fields keep their own pad", showsGoodTaigiGrid("1", KeyboardMode.NUMERIC, "tl", isSplit = false))
    }

    @Test
    fun grid_givesWayWithItsSwitchOffOrSplit() {
        assertFalse(showsGoodTaigiGrid("0", KeyboardMode.CHARACTERS, "tl", isSplit = false))
        assertFalse(showsGoodTaigiGrid("1", KeyboardMode.CHARACTERS, "tl", isSplit = true))
    }

    @Test
    fun stackingSides_splitsTwoLettersButKeepsALoneSlash() {
        val labels = listOf("1", "ㆡ/ㆢ", "", "", "", "/", "", "", "")
        assertEquals(listOf("1", "ㆡ\nㆢ", "", "", "", "/", "", "", ""), GoodTaigiKeyLabels.stackingSides(labels))
    }

    @Test
    fun continuesStroke_aFunctionKeyRepeatsOnlyItsOwnTap() {
        for (key in listOf(0, 4, 9, 10, 14, 19)) assertEquals("$key", false, continuesStroke(key, "@swipe:iu"))
        assertEquals(true, continuesStroke(13, "@swipe:iu"))
        assertEquals(true, continuesStroke(0, "@double"))
    }

    @Test
    fun hasLanding_aReleaseOutsideTheRowsLandsOnlyForTheShortcutKey() {
        assertEquals(false, hasLanding(12, isInsideRows = false))
        assertEquals(true, hasLanding(12, isInsideRows = true))
        assertEquals(true, hasLanding(SHORTCUT_KEY, isInsideRows = false))
    }
}
