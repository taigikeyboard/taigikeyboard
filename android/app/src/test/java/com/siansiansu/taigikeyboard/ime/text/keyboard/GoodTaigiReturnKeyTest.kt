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
        config: String,
    ): List<Int> {
        val switchKey = if (mode == KeyboardMode.CHARACTERS) KeyCode.VIEW_SYMBOLS else KeyCode.VIEW_CHARACTERS
        val rows = listOf(listOf(KeyData('a'.code)), listOf(KeyData(switchKey), KeyData(KeyCode.SPACE)))
        return KeyboardLayoutData(mode, "rows", "ltr", rows)
            .withGoodTaigiKey(config, isSplit = false)
            .rows
            .flatten()
            .map { it.code }
    }

    @Test
    fun switchKey_goesBackToTheGridWhileItIsOn() {
        for (mode in listOf(KeyboardMode.CHARACTERS, KeyboardMode.SYMBOLS, KeyboardMode.SYMBOLS2, KeyboardMode.NUMERIC_ADVANCED)) {
            assertEquals("$mode", listOf('a'.code, KeyCode.VIEW_GOOD_TAIGI, KeyCode.SPACE), codes(mode, "1"))
        }
    }

    @Test
    fun rows_areUntouchedWithAnotherLayoutAndOnASplitKeyboard() {
        val rows = listOf(listOf(KeyData(KeyCode.VIEW_SYMBOLS), KeyData(KeyCode.VIEW_CHARACTERS), KeyData(KeyCode.VIEW_SYMBOLS2)))
        for (mode in KeyboardMode.entries) {
            val layout = KeyboardLayoutData(mode, "rows", "ltr", rows)
            assertSame("$mode", layout, layout.withGoodTaigiKey("0", isSplit = false))
            assertSame("$mode", layout, layout.withGoodTaigiKey("1", isSplit = true))
        }
    }
}
