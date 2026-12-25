// What the English and number pages of the GoodTaigi grid show of a touch, as on azooKey. Mirrors iOS GoodTaigiFlickBubble.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size

/**
 * The touch in progress on an English or number page: the key held, a pentagon out of it towards the
 * flick, and a cross of all its characters once it is held.
 */
internal data class GoodTaigiFlick(
    val key: Int,
    /** The direction flicked, in the engine's slot order; 0 while the finger is on the key. */
    val slot: Int,
    /** The key's characters by slot. */
    val labels: List<String>,
    /** Whether the held key shows all of its characters. */
    val isExpanded: Boolean = false,
)

/** Where the Taigi page's flick wheel goes: above the finger, following it. */
internal object GoodTaigiWheel {
    /** The space between the finger and the wheel, in key heights. */
    private const val GAP = .55f

    fun radius(cell: Size): Float = minOf(cell.height * 1.3f, cell.width * 1.18f)

    /** The center of a wheel of [radius] for a finger at [touch], inside the sides of the grid. */
    fun center(
        touch: Offset,
        radius: Float,
        cell: Size,
    ) = Offset(touch.x.coerceIn(radius, 5 * cell.width - radius), touch.y - cell.height * GAP - radius)
}

/** Where the pentagon and the cross go. */
internal object GoodTaigiFlickBubble {
    /** How long a key rests before its cross opens. */
    const val EXPAND_MS = 400L

    /** How long the last state stays after the release, so that a quick flick is seen. */
    const val LINGER_MS = 70L

    private const val RIGHT = 1
    private const val DOWN = 3
    private const val LEFT = 5
    private const val UP = 7

    /**
     * The pentagon of a flick from [key]: one and a half keys long, its tip near the middle of the key. Kept
     * inside [bounds], or the bottom row's downward flick would open below the keyboard.
     */
    fun pentagon(
        slot: Int,
        key: Rect,
        gap: Size,
        bounds: Rect,
    ): Rect? {
        val long = Size(key.width * 1.5f, key.height * 1.2f)
        val tall = Size(key.width * 1.2f, key.height * 1.5f)
        val center = key.center
        val rect =
            when (slot) {
                RIGHT -> Rect(Offset(center.x + gap.width, center.y - long.height / 2), long)
                DOWN -> Rect(Offset(center.x - tall.width / 2, center.y + gap.height), tall)
                LEFT -> Rect(Offset(center.x - gap.width - long.width, center.y - long.height / 2), long)
                UP -> Rect(Offset(center.x - tall.width / 2, center.y - gap.height - tall.height), tall)
                else -> return null
            }
        return rect.translate(shiftInto(rect, bounds))
    }

    /** The corners of the pentagon in [rect], its tip first. */
    fun corners(
        slot: Int,
        rect: Rect,
    ): List<Offset> {
        val x = rect.width / 3
        val y = rect.height / 3
        return when (slot) {
            RIGHT -> listOf(rect.centerLeft, rect.topLeft + Offset(x, 0f), rect.topRight, rect.bottomRight, rect.bottomLeft + Offset(x, 0f))
            DOWN -> listOf(rect.topCenter, rect.topRight + Offset(0f, y), rect.bottomRight, rect.bottomLeft, rect.topLeft + Offset(0f, y))
            LEFT -> listOf(rect.centerRight, rect.bottomRight - Offset(x, 0f), rect.bottomLeft, rect.topLeft, rect.topRight - Offset(x, 0f))
            UP -> listOf(rect.bottomCenter, rect.bottomLeft - Offset(0f, y), rect.topLeft, rect.topRight, rect.bottomRight - Offset(0f, y))
            else -> emptyList()
        }
    }

    /** The center of the pentagon's character: towards the end away from the tip. */
    fun labelCenter(
        slot: Int,
        rect: Rect,
    ): Offset =
        when (slot) {
            RIGHT -> Offset(rect.right - rect.width * .4f, rect.center.y)
            DOWN -> Offset(rect.center.x, rect.bottom - rect.height * .4f)
            LEFT -> Offset(rect.left + rect.width * .4f, rect.center.y)
            UP -> Offset(rect.center.x, rect.top + rect.height * .4f)
            else -> rect.center
        }

    /**
     * The cells of a held key's cross by slot: the key's own [cell], and one next to it for each direction
     * with a character. The cross moves as a whole to stay inside [bounds].
     */
    fun cross(
        labels: List<String>,
        cell: Rect,
        bounds: Rect,
    ): Map<Int, Rect> {
        if (labels.size != GoodTaigiKeyLabels.SLOTS) return emptyMap()
        val steps = mapOf(0 to Offset.Zero, RIGHT to Offset(1f, 0f), DOWN to Offset(0f, 1f), LEFT to Offset(-1f, 0f), UP to Offset(0f, -1f))
        val cells =
            steps
                .filterKeys { it == 0 || labels[it].isNotEmpty() }
                .mapValues { (_, step) -> cell.translate(step.x * cell.width, step.y * cell.height) }
        val all = cells.values.reduce { a, b -> Rect(minOf(a.left, b.left), minOf(a.top, b.top), maxOf(a.right, b.right), maxOf(a.bottom, b.bottom)) }
        val shift = shiftInto(all, bounds)
        return cells.mapValues { it.value.translate(shift) }
    }

    private fun shiftInto(
        rect: Rect,
        bounds: Rect,
    ) = Offset(shift(rect.left, rect.right, bounds.left, bounds.right), shift(rect.top, rect.bottom, bounds.top, bounds.bottom))

    /** How far to move [low]..[high] to lie inside the limits. */
    private fun shift(
        low: Float,
        high: Float,
        lowest: Float,
        highest: Float,
    ): Float = if (low < lowest) lowest - low else minOf(0f, highest - high)
}
