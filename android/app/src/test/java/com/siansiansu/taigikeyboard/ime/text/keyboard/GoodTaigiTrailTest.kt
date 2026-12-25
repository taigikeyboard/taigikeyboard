package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.ui.geometry.Offset
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** The trail thins, fades and goes away behind the finger, with the web version's numbers. Mirrors iOS GoodTaigiTrailTests. */
class GoodTaigiTrailTest {
    private val trail = GoodTaigiTrail(minimumStep = 1.4f)

    private fun add(
        x: Float,
        time: Long,
        startsStroke: Boolean = false,
    ) = trail.add(Offset(x, 0f), time, startsStroke)

    @Test
    fun segments_thinAndFadeWithTheAgeOfTheirOlderEnd() {
        add(0f, 0, startsStroke = true)
        add(10f, 122)
        add(20f, 122)
        val (half, fresh) = trail.segments(122)
        assertEquals(listOf(10f, 20f), listOf(half.to.x, fresh.to.x))
        // Half of 244 ms is gone: 1 + 5 × 0.5 and 0.75 × 0.5².
        assertEquals(3.5f, half.width, .001f)
        assertEquals(.1875f, half.opacity, .001f)
        assertEquals(6f, fresh.width, .001f)
        assertEquals(.75f, fresh.opacity, .001f)
    }

    @Test
    fun segments_doNotJoinANewTouchToTheLast() {
        add(0f, 0, startsStroke = true)
        add(10f, 10)
        add(90f, 20, startsStroke = true)
        add(100f, 30)
        assertEquals(listOf(0f, 90f), trail.segments(30).map { it.from.x })
    }

    @Test
    fun add_dropsStepsTooSmallToSee_butKeepsALanding() {
        add(0f, 0, startsStroke = true)
        add(1f, 10)
        add(1.4f, 20)
        assertEquals(listOf(1.4f), trail.segments(20).map { it.to.x })
        add(1.4f, 30, startsStroke = true)
        add(9f, 40)
        assertEquals(listOf(1.4f, 9f), trail.segments(40).map { it.to.x })
    }

    @Test
    fun expire_removesThePointsPastTheirLifetime() {
        add(0f, 0, startsStroke = true)
        add(10f, 100)
        trail.expire(244)
        assertTrue(trail.segments(244).isEmpty())
        assertFalse(trail.isEmpty)
        trail.expire(344)
        assertTrue(trail.isEmpty)
    }
}
