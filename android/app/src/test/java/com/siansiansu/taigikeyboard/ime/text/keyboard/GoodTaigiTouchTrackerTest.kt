package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.view.MotionEvent
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiTouchTracker.Finger
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiTouchTracker.Frame
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiTouchTracker.Moment
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiTouchTracker.Phase
import org.junit.Assert.assertEquals
import org.junit.Test

/** Fingers that overlap each become a contact of their own, in the order they landed. */
class GoodTaigiTouchTrackerTest {
    private val tracker = GoodTaigiTouchTracker(minimumStep = 2f)
    private val first = Finger(0, 10f, 10f)
    private val second = Finger(1, 90f, 10f)
    private val third = Finger(2, 170f, 10f)

    /** Feeds one frame; [index] is the finger that landed or lifted. Returns `phase@startX` per event. */
    private fun send(
        action: Int,
        time: Long,
        vararg fingers: Finger,
        index: Int = 0,
        keepsCurrent: Boolean = false,
    ) = tracker.track(Frame(action, index, fingers.toList(), time), keepsCurrent) { it.x >= 0 }

    private fun List<GoodTaigiTouchTracker.Event>.summary() = map { it.phase to it.touches.last().startX }

    @Test
    fun secondFinger_whileFirstIsDown_completesTheFirstThenBegins() {
        assertEquals(listOf(Phase.BEGAN to 10f), send(MotionEvent.ACTION_DOWN, 1000, first).summary())
        assertEquals(
            listOf(Phase.ENDED to 10f, Phase.BEGAN to 90f),
            send(MotionEvent.ACTION_POINTER_DOWN, 1060, first, second, index = 1).summary(),
        )
        // The replaced finger lifts first: the second one moves from index 1 to index 0.
        assertEquals(emptyList<Any>(), send(MotionEvent.ACTION_POINTER_UP, 1080, first, second, index = 0))
        val moved = send(MotionEvent.ACTION_MOVE, 1100, second.copy(x = 60f)).single()
        assertEquals(Phase.MOVED, moved.phase)
        // Position by id, time from the second finger's own landing (1100 - 1060).
        assertEquals(GoodTaigiTouch(90f, 10f, 60f, 10f, downTime = 1060, time = 1100), moved.touches.single())
        assertEquals(40L, moved.touches.single().elapsed)
        assertEquals(listOf(Phase.ENDED to 90f), send(MotionEvent.ACTION_UP, 1120, second).summary())
    }

    @Test
    fun secondFinger_liftingBeforeTheFirst_endsOnceAndTheFirstStaysSpent() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        send(MotionEvent.ACTION_POINTER_DOWN, 60, first, second, index = 1)
        assertEquals(listOf(Phase.ENDED to 90f), send(MotionEvent.ACTION_POINTER_UP, 90, first, second, index = 1).summary())
        assertEquals(emptyList<Any>(), send(MotionEvent.ACTION_MOVE, 100, first.copy(y = 40f)))
        assertEquals(emptyList<Any>(), send(MotionEvent.ACTION_UP, 110, first))
    }

    @Test
    fun secondFinger_duringFlick_keepsTheFlick() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        val flicked = first.copy(y = -40f)
        send(MotionEvent.ACTION_MOVE, 40, flicked)
        val ended = send(MotionEvent.ACTION_POINTER_DOWN, 60, flicked, second, index = 1).first()
        assertEquals(GoodTaigiTouch(10f, 10f, 10f, -40f, downTime = 0, time = 60), ended.touches.single())
    }

    @Test
    fun batchedMove_keepsTheCornersPassedDuringAStall() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        // One move after a stalled frame: up, right, then back to the start.
        val earlier = listOf(Moment(listOf(first.copy(y = -90f)), 60), Moment(listOf(first.copy(x = 110f)), 100))
        val moved = tracker.track(Frame(MotionEvent.ACTION_MOVE, 0, listOf(first), 140, earlier), keepsCurrent = false) { true }.single()
        assertEquals(Phase.MOVED, moved.phase)
        assertEquals(
            listOf(Triple(10f, -90f, 60L), Triple(110f, 10f, 100L), Triple(10f, 10f, 140L)),
            moved.touches.map { Triple(it.x, it.y, it.elapsed) },
        )
    }

    @Test
    fun batchedMove_dropsSamplesThatSayNothing_butNeverTheNewest() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        val earlier = listOf(Moment(listOf(first.copy(x = 11f)), 10), Moment(listOf(first.copy(x = 50f)), 0))
        val moved = tracker.track(Frame(MotionEvent.ACTION_MOVE, 0, listOf(first.copy(x = 11f)), 20, earlier), keepsCurrent = false) { true }
        assertEquals(listOf(20L), moved.single().touches.map { it.time })
    }

    @Test
    fun batchedMove_followsTheCurrentFingerAlone() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        send(MotionEvent.ACTION_POINTER_DOWN, 50, first, second, index = 1)
        val earlier = listOf(Moment(listOf(first.copy(y = 200f), second.copy(y = -30f)), 60))
        val moved = tracker.track(Frame(MotionEvent.ACTION_MOVE, 0, listOf(first, second.copy(y = -80f)), 70, earlier), keepsCurrent = false) { true }
        assertEquals(listOf(90f to -30f, 90f to -80f), moved.single().touches.map { it.x to it.y })
    }

    @Test
    fun threeOverlappingFingers_eachEndOnceInOrder() {
        val events =
            send(MotionEvent.ACTION_DOWN, 0, first) +
                send(MotionEvent.ACTION_POINTER_DOWN, 50, first, second, index = 1) +
                send(MotionEvent.ACTION_POINTER_DOWN, 100, first, second, third, index = 2) +
                send(MotionEvent.ACTION_POINTER_UP, 120, first, second, third, index = 0) +
                send(MotionEvent.ACTION_POINTER_UP, 140, second, third, index = 0) +
                send(MotionEvent.ACTION_UP, 160, third)
        assertEquals(
            listOf(
                Phase.BEGAN to 10f,
                Phase.ENDED to 10f,
                Phase.BEGAN to 90f,
                Phase.ENDED to 90f,
                Phase.BEGAN to 170f,
                Phase.ENDED to 170f,
            ),
            events.summary(),
        )
    }

    @Test
    fun rollingFingers_reusingAPointerId_eachTypeTheirKey() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        send(MotionEvent.ACTION_POINTER_DOWN, 50, first, second, index = 1)
        send(MotionEvent.ACTION_POINTER_UP, 70, first, second, index = 0)
        // Android hands the lowest free id to the next finger and lists fingers by id.
        val reused = third.copy(id = 0)
        assertEquals(
            listOf(Phase.ENDED to 90f, Phase.BEGAN to 170f),
            send(MotionEvent.ACTION_POINTER_DOWN, 90, reused, second, index = 0).summary(),
        )
        assertEquals(emptyList<Any>(), send(MotionEvent.ACTION_POINTER_UP, 110, reused, second, index = 1))
        assertEquals(listOf(Phase.ENDED to 170f), send(MotionEvent.ACTION_UP, 130, reused).summary())
    }

    @Test
    fun secondFinger_whileChoosing_isIgnored() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        assertEquals(emptyList<Any>(), send(MotionEvent.ACTION_POINTER_DOWN, 400, first, second, index = 1, keepsCurrent = true))
        assertEquals(emptyList<Any>(), send(MotionEvent.ACTION_POINTER_UP, 450, first, second, index = 1))
        val ended = send(MotionEvent.ACTION_UP, 500, first.copy(x = 30f)).single()
        assertEquals(Phase.ENDED, ended.phase)
        assertEquals(GoodTaigiTouch(10f, 10f, 30f, 10f, downTime = 0, time = 500), ended.touches.single())
    }

    @Test
    fun secondFinger_besideTheGrid_isIgnored() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        assertEquals(emptyList<Any>(), send(MotionEvent.ACTION_POINTER_DOWN, 50, first, second.copy(x = -20f), index = 1))
        assertEquals(listOf(Phase.ENDED to 10f), send(MotionEvent.ACTION_UP, 90, first).summary())
    }

    @Test
    fun reusedId_afterALostCancel_cancelsTheStaleContactEvenWhileChoosing() {
        val panel = Finger(0, -20f, 10f)
        send(MotionEvent.ACTION_POINTER_DOWN, 0, panel, second, index = 1)
        assertEquals(
            listOf(Phase.CANCELLED to 90f, Phase.BEGAN to 170f),
            send(MotionEvent.ACTION_POINTER_DOWN, 900, panel, third.copy(id = 1), index = 1, keepsCurrent = true).summary(),
        )
    }

    @Test
    fun cancel_endsNothingAndFreesTheGrid() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        send(MotionEvent.ACTION_POINTER_DOWN, 50, first, second, index = 1)
        // The framework does not promise that a cancel's index names the current finger.
        assertEquals(listOf(Phase.CANCELLED to 90f), send(MotionEvent.ACTION_CANCEL, 60, first, second, index = 0).summary())
        assertEquals(emptyList<Any>(), send(MotionEvent.ACTION_UP, 70, second))
        assertEquals(listOf(Phase.BEGAN to 10f), send(MotionEvent.ACTION_DOWN, 100, first).summary())
    }

    @Test
    fun newGesture_afterALostRelease_cancelsTheStaleContact() {
        send(MotionEvent.ACTION_DOWN, 0, first)
        assertEquals(
            listOf(Phase.CANCELLED to 10f, Phase.BEGAN to 90f),
            send(MotionEvent.ACTION_DOWN, 900, second.copy(id = 0)).summary(),
        )
    }
}
