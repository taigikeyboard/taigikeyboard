// Which GoodTaigi page shows for a keyboard mode and script, and which key answers where.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiPage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GoodTaigiPageTest {
    private companion object {
        val FLICK_PAGES_ON = GridSettings("1").let { it.encode(flags = it.flags.replaceRange(9, 10, "1")) }
    }

    @Test
    fun page_followsTheKeyboardModeAndTheScript() {
        fun page(
            mode: KeyboardMode,
            inputMode: String,
        ) = goodTaigiPage(FLICK_PAGES_ON, mode, inputMode, isSplit = false)

        for (script in listOf("tl", "poj", "tps")) {
            assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI, page(KeyboardMode.CHARACTERS, script))
            assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_NUMBER, page(KeyboardMode.SYMBOLS, script))
        }
        assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_ENGLISH, page(KeyboardMode.CHARACTERS, "english"))
        assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_NUMBER, page(KeyboardMode.SYMBOLS, "english"))
        assertNull("numeric fields keep their own pad", page(KeyboardMode.NUMERIC, "tl"))
    }

    @Test
    fun page_englishAndNumbersKeepTheOrdinaryRowsWhileTheirSwitchIsOff() {
        assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI, goodTaigiPage("1", KeyboardMode.CHARACTERS, "tl", isSplit = false))
        assertNull(goodTaigiPage("1", KeyboardMode.CHARACTERS, "english", isSplit = false))
        for (inputMode in listOf("tl", "english")) assertNull(goodTaigiPage("1", KeyboardMode.SYMBOLS, inputMode, isSplit = false))
    }

    @Test
    fun page_isNullWithTheGridOffOrSplit() {
        assertNull(goodTaigiPage("0", KeyboardMode.CHARACTERS, "tl", isSplit = false))
        assertNull(goodTaigiPage(FLICK_PAGES_ON, KeyboardMode.SYMBOLS, "tl", isSplit = true))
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
