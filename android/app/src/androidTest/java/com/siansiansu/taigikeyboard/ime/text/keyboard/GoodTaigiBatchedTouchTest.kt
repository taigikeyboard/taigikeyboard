package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.view.MotionEvent
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiTouchTracker.Finger
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiTouchTracker.Moment
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** A real [MotionEvent], which JVM tests cannot build, hands over every sample the system batched into it. */
@RunWith(AndroidJUnit4::class)
class GoodTaigiBatchedTouchTest {
    @Test
    fun goodTaigiFrame_batchedMove_readsEverySampleOldestFirst() {
        val event = MotionEvent.obtain(1000, 1060, MotionEvent.ACTION_MOVE, 10f, -90f, 0)
        event.addBatch(1100, 110f, 10f, 1f, 1f, 0)
        event.addBatch(1140, 10f, 10f, 1f, 1f, 0)
        val frame = event.goodTaigiFrame()
        event.recycle()

        assertEquals(listOf(Moment(listOf(Finger(0, 10f, -90f)), 1060), Moment(listOf(Finger(0, 110f, 10f)), 1100)), frame.earlier)
        assertEquals(listOf(Finger(0, 10f, 10f)), frame.fingers)
        assertEquals(1140L, frame.time)
    }
}
