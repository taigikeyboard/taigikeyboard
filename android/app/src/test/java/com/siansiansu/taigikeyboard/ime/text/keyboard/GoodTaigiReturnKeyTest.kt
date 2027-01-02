package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Test

/** English and the symbol pages have a key back to the GoodTaigi grid while it is on. Mirrors iOS GoodTaigiReturnKeyTests. */
class GoodTaigiReturnKeyTest {
    /** The bottom row [codes] become with the grid on. */
    private fun bottomRow(
        mode: KeyboardMode,
        inputMode: String,
        vararg codes: Int,
    ): List<Int> =
        KeyboardLayoutData(mode, "rows", "ltr", listOf(listOf(KeyData('a'.code)), codes.map { KeyData(it) }))
            .withGoodTaigiKey("1", inputMode, isSplit = false)
            .rows
            .also { assertEquals(listOf('a'.code), it.first().map { key -> key.code }) }
            .last()
            .map { it.code }

    @Test
    fun english_hasAKeyBackToTheGridInTheRoomOfTheEmojiKey() {
        assertEquals(
            listOf(KeyCode.VIEW_GOOD_TAIGI, KeyCode.SPACE, KeyCode.VIEW_SYMBOLS, KeyCode.ENTER),
            bottomRow(
                KeyboardMode.CHARACTERS,
                "english",
                KeyCode.VIEW_SYMBOLS,
                KeyCode.SWITCH_TO_MEDIA_CONTEXT,
                KeyCode.SPACE,
                KeyCode.ENTER,
            ),
        )
    }

    @Test
    fun symbolPages_haveItInPlaceOfTheScriptKeyAndLeadToEnglish() {
        val expected = listOf(KeyCode.VIEW_GOOD_TAIGI, KeyCode.SPACE, KeyCode.VIEW_ENGLISH, KeyCode.ENTER)
        for (mode in listOf(KeyboardMode.SYMBOLS, KeyboardMode.SYMBOLS2)) {
            for (inputMode in listOf("english", "tl")) {
                // Romanization Only and TPS drop the script key before.
                assertEquals(
                    expected,
                    bottomRow(mode, inputMode, KeyCode.VIEW_CHARACTERS, KeyCode.SPACE, KeyCode.TRANSLATE, KeyCode.ENTER),
                )
                assertEquals(expected, bottomRow(mode, inputMode, KeyCode.VIEW_CHARACTERS, KeyCode.SPACE, KeyCode.ENTER))
            }
        }
    }

    @Test
    fun numberPad_leadsToEnglishAndHasNoRoomForTheKey() {
        for (inputMode in listOf("english", "tl")) {
            assertEquals(
                listOf(KeyCode.VIEW_ENGLISH, KeyCode.VIEW_SYMBOLS, KeyCode.ENTER),
                bottomRow(KeyboardMode.NUMERIC_ADVANCED, inputMode, KeyCode.VIEW_CHARACTERS, KeyCode.VIEW_SYMBOLS, KeyCode.ENTER),
            )
        }
    }

    @Test
    fun rows_areUntouchedWithAnotherLayoutAndOnASplitKeyboard() {
        val rows = listOf(listOf(KeyData(KeyCode.VIEW_SYMBOLS), KeyData(KeyCode.VIEW_CHARACTERS), KeyData(KeyCode.VIEW_SYMBOLS2), KeyData(KeyCode.ENTER)))
        // The `1 2 / 3 4` pad never splits itself: there `isSplit` is that of the letters it leads to.
        for (mode in KeyboardMode.entries) {
            val layout = KeyboardLayoutData(mode, "rows", "ltr", rows)
            for (inputMode in listOf("english", "tl")) {
                assertSame("$mode", layout, layout.withGoodTaigiKey("0", inputMode, isSplit = false))
                assertSame("$mode", layout, layout.withGoodTaigiKey("1", inputMode, isSplit = true))
            }
        }
    }
}
