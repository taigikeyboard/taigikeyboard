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
        if (points.size >= 100) points.removeFirst()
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
    private val scale = minimumStep / GoodTaigiTrail.MINIMUM_STEP

    data class Burst(
        val p: Offset,
        val born: Long,
        val angle: Float,
        val hue: Int,
    )

    val bursts = ArrayDeque<Burst>()
    var effect = 0
    private var previous: Offset? = null
    private var until = 9f
    private var count = 0
    val lifetime get() = when (effect) {
        1 -> 410L
        2 -> 460L
        else -> 380L
    }

    fun age(b: Burst) = ((now - b.born).toFloat() / lifetime).coerceIn(0f, 1f)

    private fun record(
        point: Offset,
        time: Long,
        start: Boolean,
    ) {
        val last = previous
        previous = point
        if (start || last == null) {
            until = 9f
            return
        }
        if (effect == 0)return
        val d = point - last
        val length = d.getDistance() / scale
        if (length <= 0)return
        var budget = 12
        while (until <= length && budget-- > 0) {
            if (bursts.size >= 12)bursts.removeFirst()
            bursts.addLast(Burst(last + d * (until / length), time, kotlin.math.atan2(d.y, d.x), count++ % 3))
            until += when (effect) {
                1 -> 58f
                2 -> 42f
                else -> 23f
            }
        }
        until = (until - length).coerceAtLeast(0f)
    }

    /** Whether there is something to draw: the overlay asks for frames only then. */
    var isActive by mutableStateOf(false)
        private set
    private var now by mutableLongStateOf(0L)

    fun show(event: GoodTaigiTouchTracker.Event) {
        // The system's Remove animations.

        if (!ValueAnimator.areAnimatorsEnabled() || event.phase == GoodTaigiTouchTracker.Phase.CANCELLED) {
            bursts.clear()
            previous = null
            trail.clear()
            isActive = false
            return
        }
        val time = SystemClock.uptimeMillis()
        event.touches.forEachIndexed { index, touch ->
            val p = Offset(touch.x, touch.y)
            val start = index == 0 && event.phase == GoodTaigiTouchTracker.Phase.BEGAN
            trail.add(p, time, start)
            record(p, time, start)
        }
        isActive = !trail.isEmpty || bursts.isNotEmpty()
    }

    fun advance() {
        now = SystemClock.uptimeMillis()
        trail.expire(now)
        bursts.removeAll { now - it.born >= lifetime }
        isActive = !trail.isEmpty || bursts.isNotEmpty()
    }

    fun segments() = trail.segments(now)
}

/** Draws the trail over the grid, and over the candidate bar above it (`text_input_layout.xml` does not clip it). */
@Composable
internal fun GoodTaigiTrailOverlay(
    state: GoodTaigiTrailState,
    color: Color,
    modifier: Modifier,
    effect: Int = 0,
) {
    androidx.compose.runtime.SideEffect { state.effect = effect }
    LaunchedEffect(state, state.isActive) {
        while (state.isActive) withFrameMillis { state.advance() }
    }
    if (!state.isActive) return
    // A layer of its own, or every frame would draw the keys again.
    Canvas(modifier.graphicsLayer()) {
        for (segment in state.segments()) {
            drawLine(if (effect == 3) Color(0xff9654ed) else color, segment.from, segment.to, segment.width * density, StrokeCap.Round, alpha = segment.opacity)
            if (effect == 3) drawLine(Color.White, segment.from, segment.to, density, alpha = segment.opacity)
        }
        for (b in state.bursts) {
            val t = state.age(b)
            val ink = when (b.hue) {
                0 -> Color(0xffff5476)
                1 -> Color(0xffffae35)
                else -> Color(0xff45d699)
            }
            val center = b.p + Offset(0f, (if (effect == 3)-16f * t else 22f * t * t) * density)
            if (effect == 1) {
                for (sign in listOf(-1, 1)) {
                    val delta = Offset(-kotlin.math.sin(b.angle), kotlin.math.cos(b.angle)) * sign.toFloat() * (1 + 12 * t) * density
                    val r = 10 * density
                    drawArc(
                        ink,
                        b.angle * 57.296f + if (sign < 0)180 else 0,
                        180f,
                        true,
                        center + delta - Offset(r, r),
                        androidx.compose.ui.geometry
                            .Size(2 * r, 2 * r),
                        alpha = 1 - t,
                    )
                }
            }
            val rays = if (effect == 3)4 else 12
            repeat(rays) { j ->
                val a = j * 6.283185f / rays
                val ray = Offset(kotlin.math.cos(a), kotlin.math.sin(a)) * density
                val end = if (effect == 3)7f * (1 - t) else 5 + 20 * t
                drawLine(if (effect == 3) Color(0xffffcb47) else ink, center + ray * (if (effect == 3)0f else end - if (effect == 1)2f else 6f), center + ray * end, 1.8f * density, StrokeCap.Round, alpha = 1 - t)
            }
        }
    }
}
