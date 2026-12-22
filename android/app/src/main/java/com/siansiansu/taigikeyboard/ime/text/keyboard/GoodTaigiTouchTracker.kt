// GoodTaigi touches: the fingers on the grid as one contact after another. Mirrors iOS GoodTaigiTouchTracker.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.view.MotionEvent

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
 */
internal class GoodTaigiTouchTracker {
    enum class Phase { BEGAN, MOVED, ENDED, CANCELLED }

    data class Event(
        val phase: Phase,
        val touch: GoodTaigiTouch,
    )

    data class Finger(
        val id: Int,
        val x: Float,
        val y: Float,
    )

    /** What the tracker reads of a [MotionEvent]: [actionIndex] is the finger that landed or lifted. */
    data class Frame(
        val action: Int,
        val actionIndex: Int,
        val fingers: List<Finger>,
        val time: Long,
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
            MotionEvent.ACTION_MOVE -> listOfNotNull(sample(frame)?.let { Event(Phase.MOVED, it) })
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
        return Event(Phase.BEGAN, latest)
    }

    private fun end(frame: Frame): Event? = sample(frame)?.let { Event(Phase.ENDED, it) }.also { id = null }

    private fun cancel(): Event? = id?.let { Event(Phase.CANCELLED, latest) }.also { id = null }

    /** The current finger's position in [frame]; a finger's index changes as others lift, its id does not. */
    private fun sample(frame: Frame): GoodTaigiTouch? {
        val finger = frame.fingers.firstOrNull { it.id == id } ?: return null
        latest = latest.copy(x = finger.x, y = finger.y, time = frame.time)
        return latest
    }
}

internal fun MotionEvent.goodTaigiFrame() =
    GoodTaigiTouchTracker.Frame(
        action = actionMasked,
        actionIndex = actionIndex,
        fingers = List(pointerCount) { GoodTaigiTouchTracker.Finger(getPointerId(it), getX(it), getY(it)) },
        time = eventTime,
    )
