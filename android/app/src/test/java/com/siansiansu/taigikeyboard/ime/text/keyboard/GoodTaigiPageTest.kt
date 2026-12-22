// Which GoodTaigi page shows for a keyboard mode and script, and which key answers where.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiPage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GoodTaigiPageTest {
    @Test
    fun page_followsTheKeyboardModeAndTheScript() {
        fun page(
            mode: KeyboardMode,
            inputMode: String,
        ) = goodTaigiPage("1", mode, inputMode, isSplit = false)

        for (script in listOf("tl", "poj", "tps")) {
            assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI, page(KeyboardMode.CHARACTERS, script))
            assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_NUMBER, page(KeyboardMode.SYMBOLS, script))
        }
        assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_ENGLISH, page(KeyboardMode.CHARACTERS, "english"))
        assertEquals(GoodTaigiPage.GOOD_TAIGI_PAGE_NUMBER, page(KeyboardMode.SYMBOLS, "english"))
        assertNull("numeric fields keep their own pad", page(KeyboardMode.NUMERIC, "tl"))
    }

    @Test
    fun page_isNullWithTheGridOffOrSplit() {
        assertNull(goodTaigiPage("0", KeyboardMode.CHARACTERS, "tl", isSplit = false))
        assertNull(goodTaigiPage("1", KeyboardMode.SYMBOLS, "tl", isSplit = true))
    }

    @Test
    fun stackingSides_splitsTwoLettersButKeepsALoneSlash() {
        val labels = listOf("1", "ㆡ/ㆢ", "", "", "", "/", "", "", "")
        assertEquals(listOf("1", "ㆡ\nㆢ", "", "", "", "/", "", "", ""), GoodTaigiKeyLabels.stackingSides(labels))
    }

    @Test
    fun theSpaceKeyCoversTheScriptKeyOnTheEnglishPageOnly() {
        for (left in listOf(false, true)) {
            val script = (0 until 20).single { goodTaigiKeyAt(it, left) == SCRIPT_KEY }
            assertEquals(SPACE_KEY, goodTaigiKeyOn(GoodTaigiPage.GOOD_TAIGI_PAGE_ENGLISH, goodTaigiKeyAt(script, left)))
            assertEquals(SCRIPT_KEY, goodTaigiKeyOn(GoodTaigiPage.GOOD_TAIGI_PAGE_NUMBER, goodTaigiKeyAt(script, left)))
        }
        assertEquals(2, goodTaigiKeyOn(GoodTaigiPage.GOOD_TAIGI_PAGE_ENGLISH, 2))
    }
}
