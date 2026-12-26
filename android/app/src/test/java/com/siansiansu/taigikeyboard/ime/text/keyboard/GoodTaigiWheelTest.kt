package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GoodTaigiWheelTest {
    @Test
    fun wheel_followsTheFingerClearOfItInEveryRow() {
        val size = Size(75f, 54f)
        val radius = GoodTaigiWheel.radius(size)
        for (key in 0 until GOOD_TAIGI_KEYS) {
            val touch = Offset((key % 5 + .5f) * 75f, (key / 5 + .5f) * 54f)
            val center = GoodTaigiWheel.center(touch, radius, size)
            assertEquals("key $key", touch.y - 54 * .55f, center.y + radius, 0.01f)
            assertTrue("key $key", center.x - radius >= 0 && center.x + radius <= 375)
        }
    }
}
