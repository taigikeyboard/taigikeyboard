// GoodTaigi touches: the fingers on the grid as one contact after another. Mirrors iOS GoodTaigiTouchTracker.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.view.MotionEvent
import kotlin.math.abs

/** One sample of a contact, in the grid's pixels; [downTime] is when this finger landed. */
internal data class GoodTaigiTouch(
    val startX: Float,
    val startY: Float,
    val x: Float,
    val y: Float,
    val downTime: Long,
    val time: Long,
) {
    val elapsed: Long get() = time - downTime
}

/**
 * Turns the fingers on the grid into one contact after another: a new finger completes the key
 * under the previous one, as on the other layouts. That finger then has no further effect. While
 * the current one chooses a candidate or drags the caret (`keepsCurrent`), a new finger is ignored
 * instead: a stray touch must not commit it.
 *
 * [minimumStep], in pixels: earlier samples of a batch closer than this say nothing about the path,
 * whose length the decoder caps.
 */
internal class GoodTaigiTouchTracker(
    private val minimumStep: Float,
) {
    enum class Phase { BEGAN, MOVED, ENDED, CANCELLED }

    /** [touches]: the contact's samples since the last event, oldest first; never empty. */
    data class Event(
        val phase: Phase,
        val touches: List<GoodTaigiTouch>,
    )

    data class Finger(
        val id: Int,
        val x: Float,
        val y: Float,
    )

    /** Where every finger was at one moment. */
    data class Moment(
        val fingers: List<Finger>,
        val time: Long,
    )

    /**
     * What the tracker reads of a [MotionEvent]: [actionIndex] is the finger that landed or lifted,
     * [earlier] the older samples a move carries, oldest first. The system batches them, and after
     * a stalled frame they hold the turns made meanwhile.
     */
    data class Frame(
        val action: Int,
        val actionIndex: Int,
        val fingers: List<Finger>,
        val time: Long,
        val earlier: List<Moment> = emptyList(),
    )

    private var id: Int? = null
    private var latest = GoodTaigiTouch(0f, 0f, 0f, 0f, 0L, 0L)

    /** [isOnGrid]: a frame also lists fingers that landed beside the grid, on the one-handed panel. */
    fun track(
        frame: Frame,
        keepsCurrent: Boolean,
        isOnGrid: (Finger) -> Boolean,
    ): List<Event> {
        val finger = frame.fingers[frame.actionIndex]
        return when (frame.action) {
            // The first finger of a gesture: a contact still open here lost its release.
            MotionEvent.ACTION_DOWN -> listOfNotNull(cancel(), begin(finger, frame.time))
            MotionEvent.ACTION_POINTER_DOWN -> {
                // A finger landing under the current id: that contact lost its release or cancel.
                val stale = if (finger.id == id) cancel() else null
                when {
                    !isOnGrid(finger) -> listOfNotNull(stale)
                    id != null && keepsCurrent -> emptyList()
                    else -> listOfNotNull(stale ?: end(frame), begin(finger, frame.time))
                }
            }
            MotionEvent.ACTION_MOVE -> listOfNotNull(samples(frame)?.let { Event(Phase.MOVED, it) })
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> listOfNotNull(if (finger.id == id) end(frame) else null)
            MotionEvent.ACTION_CANCEL -> listOfNotNull(cancel())
            else -> emptyList()
        }
    }

    private fun begin(
        finger: Finger,
        time: Long,
    ): Event {
        id = finger.id
        latest = GoodTaigiTouch(finger.x, finger.y, finger.x, finger.y, downTime = time, time = time)
        return Event(Phase.BEGAN, listOf(latest))
    }

    private fun end(frame: Frame): Event? = samples(frame)?.let { Event(Phase.ENDED, it) }.also { id = null }

    private fun cancel(): Event? = id?.let { Event(Phase.CANCELLED, listOf(latest)) }.also { id = null }

    /**
     * The current finger's samples in [frame]; a finger's index changes as others lift, its id does
     * not. The newest always counts: it carries the time and the landing.
     */
    private fun samples(frame: Frame): List<GoodTaigiTouch>? {
        val newest = current(frame.fingers) ?: return null
        val kept = mutableListOf<GoodTaigiTouch>()
        for (moment in frame.earlier) {
            val finger = current(moment.fingers) ?: continue
            val step = maxOf(abs(finger.x - latest.x), abs(finger.y - latest.y))
            if (step >= minimumStep && moment.time > latest.time) kept += advance(finger, moment.time)
        }
        kept += advance(newest, frame.time)
        return kept
    }

    private fun current(fingers: List<Finger>): Finger? = fingers.firstOrNull { it.id == id }

    private fun advance(
        finger: Finger,
        time: Long,
    ): GoodTaigiTouch = latest.copy(x = finger.x, y = finger.y, time = time).also { latest = it }
}

internal fun MotionEvent.goodTaigiFrame() =
    GoodTaigiTouchTracker.Frame(
        action = actionMasked,
        actionIndex = actionIndex,
        fingers = List(pointerCount) { GoodTaigiTouchTracker.Finger(getPointerId(it), getX(it), getY(it)) },
        time = eventTime,
        earlier =
            List(historySize) { at ->
                GoodTaigiTouchTracker.Moment(
                    fingers = List(pointerCount) { GoodTaigiTouchTracker.Finger(getPointerId(it), getHistoricalX(it, at), getHistoricalY(it, at)) },
                    time = getHistoricalEventTime(at),
                )
            },
    )
