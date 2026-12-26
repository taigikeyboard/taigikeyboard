package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size

/** Where the flick wheel goes: above the finger, following it. */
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
