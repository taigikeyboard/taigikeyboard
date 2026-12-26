package com.siansiansu.taigikeyboard.ime.text.layout

import com.siansiansu.taigikeyboard.ime.settings.GoodTaigiLayoutSelection
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

// Where the GoodTaigi keys sit. Mirrors iOS GoodTaigiArrangementTests.
class GoodTaigiArrangementTest {
    private fun GoodTaigiArrangement.shown(left: Boolean = false) = (0 until 20).map { keyAt(it, left) }

    @Test
    fun `the standard keys sit in order and the outer columns trade places when docked left`() {
        assertEquals((0 until 20).toList(), GoodTaigiArrangement.STANDARD.shown())
        assertEquals(listOf(4, 1, 2, 3, 0, 9, 6, 7, 8, 5), GoodTaigiArrangement.STANDARD.shown(left = true).take(10))
    }

    @Test
    fun `character keys swap among themselves, function keys among themselves`() {
        assertTrue(GoodTaigiArrangement.canSwap(1, 18))
        assertTrue(GoodTaigiArrangement.canSwap(10, 14))
        assertTrue("another row", GoodTaigiArrangement.canSwap(4, 19))
        assertTrue(GoodTaigiArrangement.STANDARD.swapped(4, 19).isValid)
        assertFalse("a character and a function key", GoodTaigiArrangement.canSwap(0, 1))
        assertFalse(GoodTaigiArrangement.canSwap(1, 1))
        assertEquals(GoodTaigiArrangement.STANDARD, GoodTaigiArrangement.STANDARD.swapped(0, 1))
    }

    @Test
    fun `moved keys answer at their new places`() {
        val moved = GoodTaigiArrangement.STANDARD.swapped(1, 17).swapped(15, 19)
        assertTrue(moved.isValid)
        assertEquals(17, moved.keyAt(1, left = false))
        assertEquals(1, moved.keyAt(17, left = false))
        assertEquals(19, moved.keyAt(15, left = false))
        assertEquals(15, moved.keyAt(15, left = true))
    }

    @Test
    fun `a removed emoji key leaves no key`() {
        assertNull(GoodTaigiArrangement.STANDARD.copy(hasEmojiKey = false).keyAt(15, left = false))
    }

    @Test
    fun `the record is the one iOS stores`() {
        // The same JSON as GoodTaigiArrangementTests.swift.
        fun record(keys: String) = """[{"id":"0B0E7A5C-3B52-4C57-8B0B-0D9B5F0C5A11","name":"Mine","use":"tl","slots":{},"arrangement":{"keys":$keys,"hasEmojiKey":false}}]"""
        val saved = GoodTaigiCustomLayout.decodeList(record("[4,2,1,3,0,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19]"))
        assertEquals(
            GoodTaigiArrangement.STANDARD
                .swapped(0, 4)
                .swapped(1, 2)
                .copy(hasEmojiKey = false),
            saved.single().arrangement,
        )
        assertEquals(saved, GoodTaigiCustomLayout.decodeList(GoodTaigiCustomLayout.encodeList(saved)))
        for (misplaced in listOf("[1,0,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19]", "[0,1,1,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19]", "[0,1]")) {
            assertTrue(misplaced, GoodTaigiCustomLayout.decodeList(record(misplaced)).isEmpty())
        }
    }

    @Test
    fun `the grid gets the arrangement, in English that of the layout it was entered from`() {
        val moved = GoodTaigiArrangement.STANDARD.swapped(0, 4)
        val layout = GoodTaigiCustomLayout("a", "Mine", LayoutUse.TL, arrangement = moved)
        val source = GoodTaigiLayoutSelection.Source("11010", GoodTaigiCustomLayout.encodeList(listOf(layout)), mapOf("tl" to "a", "poj" to "a", "tps" to ""), "tl", lastTaigiInputMode = "tl")

        fun shown(source: GoodTaigiLayoutSelection.Source) = GridSettings(source.gridConfig()).arrangement
        assertEquals(moved, shown(source))
        assertEquals(moved, shown(source.copy(inputMode = "english")))
        assertEquals(GoodTaigiArrangement.STANDARD, shown(source.copy(inputMode = "english", lastTaigiInputMode = "poj")))
        assertEquals(GoodTaigiArrangement.STANDARD, shown(source.copy(inputMode = "poj")))
    }
}
