package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

/** English has a key back to the GoodTaigi grid while it is on; the symbol pages keep theirs. Mirrors iOS GoodTaigiReturnKeyTests. */
class GoodTaigiReturnKeyTest {
    @Test
    fun english_hasAKeyBackToTheGridInTheRoomOfTheEmojiKey() {
        val rows = listOf(
            listOf(KeyData('a'.code)),
            listOf(KeyData(KeyCode.VIEW_SYMBOLS), KeyData(KeyCode.SWITCH_TO_MEDIA_CONTEXT), KeyData(KeyCode.SPACE), KeyData(KeyCode.ENTER)),
        )
        val codes = KeyboardLayoutData(KeyboardMode.CHARACTERS, "rows", "ltr", rows)
            .withGoodTaigiKey("1", "english", isSplit = false)
            .rows
            .map { row -> row.map { it.code } }
        assertEquals(
            listOf(listOf('a'.code), listOf(KeyCode.VIEW_SYMBOLS, KeyCode.SPACE, KeyCode.VIEW_GOOD_TAIGI, KeyCode.ENTER)),
            codes,
        )
    }

    @Test
    fun symbolPages_areTheOrdinaryOnes() {
        val rows = listOf(listOf(KeyData(KeyCode.VIEW_CHARACTERS), KeyData(KeyCode.SWITCH_TO_MEDIA_CONTEXT), KeyData(KeyCode.ENTER)))
        for (mode in listOf(KeyboardMode.SYMBOLS, KeyboardMode.SYMBOLS2, KeyboardMode.NUMERIC_ADVANCED)) {
            val layout = KeyboardLayoutData(mode, "rows", "ltr", rows)
            for (inputMode in listOf("english", "tl")) {
                assertSame("$mode $inputMode", layout, layout.withGoodTaigiKey("1", inputMode, isSplit = false))
            }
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
