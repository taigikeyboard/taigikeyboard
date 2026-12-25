// The line a finger leaves on the GoodTaigi grid, which thins and fades out behind it, as on the web version.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.animation.ValueAnimator
import android.os.SystemClock
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameMillis
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.graphicsLayer

/**
 * [minimumStep] is in pixels; times are in milliseconds.
 *
 * CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/KeyboardExtension/GoodTaigiTrail.swift.
 */
internal class GoodTaigiTrail(
    private val minimumStep: Float,
) {
    /** [width] is in dp. */
    data class Segment(
        val from: Offset,
        val to: Offset,
        val width: Float,
        val opacity: Float,
    )

    private class Point(
        val location: Offset,
        val time: Long,
        val startsStroke: Boolean,
    )

    private val points = ArrayDeque<Point>()

    val isEmpty get() = points.isEmpty()

    /** [startsStroke]: the finger landed here, so nothing joins this point to the one before. */
    fun add(
        location: Offset,
        time: Long,
        startsStroke: Boolean,
    ) {
        val last = points.lastOrNull()
        if (!startsStroke && last != null && (location - last.location).getDistance() < minimumStep) return
        points += Point(location, time, startsStroke)
    }

    fun expire(time: Long) {
        points.removeAll { time - it.time >= LIFETIME_MS }
    }

    fun clear() = points.clear()

    /** The pieces to draw, oldest first. A piece is as old as the end the finger left first. */
    fun segments(time: Long): List<Segment> =
        points.zipWithNext().filterNot { (_, to) -> to.startsStroke }.map { (from, to) ->
            val left = (1 - (time - from.time) / LIFETIME_MS.toFloat()).coerceIn(0f, 1f)
            Segment(from.location, to.location, width = 1 + 5 * left, opacity = .75f * left * left)
        }

    companion object {
        /** How long a piece stays. */
        const val LIFETIME_MS = 244L

        /** In dp. */
        const val MINIMUM_STEP = 1.4f
        val ON_LIGHT_KEYS = Color(0xFF1674DF)
        val ON_DARK_KEYS = Color(0xFF89DCFF)
    }
}

/** The trail of the touches on a grid, as [GoodTaigiTrailOverlay] draws it. */
internal class GoodTaigiTrailState(
    minimumStep: Float,
) {
    private val trail = GoodTaigiTrail(minimumStep)

    /** Whether there is something to draw: the overlay asks for frames only then. */
    var isActive by mutableStateOf(false)
        private set
    private var now by mutableLongStateOf(0L)

    fun show(event: GoodTaigiTouchTracker.Event) {
        // The system's Remove animations.
        if (!ValueAnimator.areAnimatorsEnabled()) return
        if (event.phase == GoodTaigiTouchTracker.Phase.CANCELLED) {
            trail.clear()
            isActive = false
            return
        }
        val time = SystemClock.uptimeMillis()
        for (touch in event.touches) trail.add(Offset(touch.x, touch.y), time, startsStroke = event.phase == GoodTaigiTouchTracker.Phase.BEGAN)
        isActive = !trail.isEmpty
    }

    fun advance() {
        now = SystemClock.uptimeMillis()
        trail.expire(now)
        isActive = !trail.isEmpty
    }

    fun segments() = trail.segments(now)
}

/** Draws the trail over the grid, and over the candidate bar above it (`text_input_layout.xml` does not clip it). */
@Composable
internal fun GoodTaigiTrailOverlay(
    state: GoodTaigiTrailState,
    color: Color,
    modifier: Modifier,
) {
    LaunchedEffect(state, state.isActive) {
        while (state.isActive) withFrameMillis { state.advance() }
    }
    if (!state.isActive) return
    // A layer of its own, or every frame would draw the keys again.
    Canvas(modifier.graphicsLayer()) {
        for (segment in state.segments()) {
            drawLine(color, segment.from, segment.to, segment.width * density, StrokeCap.Round, alpha = segment.opacity)
        }
    }
}
