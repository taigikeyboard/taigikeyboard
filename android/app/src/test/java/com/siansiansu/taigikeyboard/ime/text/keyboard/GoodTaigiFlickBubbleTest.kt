// The pentagon and the cross open on the side of the flick and never leave the keyboard. Mirrors iOS GoodTaigiFlickBubbleTests.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiArrangement
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GoodTaigiFlickBubbleTest {
    private val bounds = Rect(0f, -56f, 375f, 216f)
    private val gap = Size(6f, 10f)
    private val directions = listOf(1, 3, 5, 7)

    private fun cell(key: Int) = Rect(Offset(key % 5 * 75f, key / 5 * 54f), Size(75f, 54f))

    private fun pentagon(
        slot: Int,
        key: Int,
    ): Rect {
        val cell = cell(key)
        return GoodTaigiFlickBubble.pentagon(slot, Rect(cell.left + 3, cell.top + 5, cell.right - 3, cell.bottom - 5), gap, bounds)!!
    }

    private fun isOnKeyboard(rect: Rect) = rect.left >= bounds.left && rect.top >= bounds.top && rect.right <= bounds.right && rect.bottom <= bounds.bottom

    @Test
    fun wheel_followsTheFingerClearOfItInEveryRow() {
        val size = Size(75f, 54f)
        val radius = GoodTaigiWheel.radius(size)
        for (key in 0 until 20) {
            val touch = cell(key).center
            val center = GoodTaigiWheel.center(touch, radius, size)
            assertEquals("key $key", touch.y - 54 * .55f, center.y + radius, 0.01f)
            assertTrue("key $key", center.x - radius >= 0 && center.x + radius <= 375)
        }
    }

    @Test
    fun pentagon_opensTowardsTheFlickWithItsTipOnTheKey() {
        val center = cell(7).center
        assertEquals(center.x + gap.width, pentagon(1, 7).left, 0.01f)
        assertEquals(center.y + gap.height, pentagon(3, 7).top, 0.01f)
        assertEquals(center.x - gap.width, pentagon(5, 7).right, 0.01f)
        assertEquals(center.y - gap.height, pentagon(7, 7).bottom, 0.01f)
        for (slot in directions) {
            val rect = pentagon(slot, 7)
            assertTrue("slot $slot", cell(7).contains(GoodTaigiFlickBubble.corners(slot, rect).first()))
            assertFalse("slot $slot: the character is clear of the finger's key", cell(7).contains(GoodTaigiFlickBubble.labelCenter(slot, rect)))
        }
        assertNull(GoodTaigiFlickBubble.pentagon(0, cell(7), gap, bounds))
    }

    @Test
    fun everyKeyAndDirection_staysOnTheKeyboard() {
        for (key in 0 until GOOD_TAIGI_KEYS) {
            for (slot in directions) assertTrue("key $key slot $slot", isOnKeyboard(pentagon(slot, key)))
        }
        for (key in (0 until GOOD_TAIGI_KEYS).filter(GoodTaigiArrangement::isCharacter)) {
            val cells = GoodTaigiFlickBubble.cross(listOf("a", "b", "", "c", "", "d", "", "e", ""), cell(key), bounds)
            assertEquals(5, cells.size)
            assertTrue("key $key", cells.values.all(::isOnKeyboard))
        }
    }

    @Test
    fun cross_leavesOutEmptyDirections() {
        val cells = GoodTaigiFlickBubble.cross(listOf("a", "", "", "", "", "b", "", "c", ""), cell(7), bounds)
        assertEquals(mapOf(0 to cell(7), 5 to cell(6), 7 to cell(2)), cells)
    }
}
