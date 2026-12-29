package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

/** English and the symbol pages lead back to the GoodTaigi grid while it is on. Mirrors iOS GoodTaigiReturnKeyTests. */
class GoodTaigiReturnKeyTest {
    private fun codes(
        mode: KeyboardMode,
        inputMode: String,
    ): List<Int> {
        val switchKey = if (mode == KeyboardMode.CHARACTERS) KeyCode.VIEW_SYMBOLS else KeyCode.VIEW_CHARACTERS
        val rows = listOf(listOf(KeyData('a'.code)), listOf(KeyData(switchKey), KeyData(KeyCode.SPACE), KeyData(KeyCode.ENTER)))
        return KeyboardLayoutData(mode, "rows", "ltr", rows)
            .withGoodTaigiKey("1", inputMode, isSplit = false)
            .rows
            .flatten()
            .map { it.code }
    }

    @Test
    fun english_hasItsOwnKeyBackToTheGrid() {
        assertEquals(
            listOf('a'.code, KeyCode.VIEW_SYMBOLS, KeyCode.SPACE, KeyCode.VIEW_GOOD_TAIGI, KeyCode.ENTER),
            codes(KeyboardMode.CHARACTERS, "english"),
        )
    }

    @Test
    fun symbols_turnBackToTheLettersTheyWereOpenedFrom() {
        for (mode in listOf(KeyboardMode.SYMBOLS, KeyboardMode.SYMBOLS2, KeyboardMode.NUMERIC_ADVANCED)) {
            assertEquals("$mode", listOf('a'.code, KeyCode.VIEW_GOOD_TAIGI, KeyCode.SPACE, KeyCode.ENTER), codes(mode, "tl"))
            assertEquals("$mode", listOf('a'.code, KeyCode.VIEW_CHARACTERS, KeyCode.SPACE, KeyCode.ENTER), codes(mode, "english"))
        }
    }

    @Test
    fun rows_areUntouchedWithAnotherLayoutAndOnASplitKeyboard() {
        val rows = listOf(listOf(KeyData(KeyCode.VIEW_SYMBOLS), KeyData(KeyCode.VIEW_CHARACTERS), KeyData(KeyCode.VIEW_SYMBOLS2), KeyData(KeyCode.ENTER)))
        for (mode in KeyboardMode.entries) {
            val layout = KeyboardLayoutData(mode, "rows", "ltr", rows)
            for (inputMode in listOf("english", "tl")) {
                assertSame("$mode", layout, layout.withGoodTaigiKey("0", inputMode, isSplit = false))
                assertSame("$mode", layout, layout.withGoodTaigiKey("1", inputMode, isSplit = true))
            }
        }
    }
}
