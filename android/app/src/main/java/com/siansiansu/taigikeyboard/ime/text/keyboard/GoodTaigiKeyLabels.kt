// Pure placement of a GoodTaigi key's tap label and its eight flick hints. Mirrors iOS GoodTaigiKeyLabels.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size

/**
 * Where a grid key draws its labels, in dp.
 *
 * Each of the three rows (top, middle, bottom) shares one scale, taken from the measured widths, so
 * labels shrink together instead of running into each other.
 */
internal object GoodTaigiKeyLabels {
    /** [slot]: 0 = tap, then clockwise from east (the engine's slot order). */
    data class Placement(
        val slot: Int,
        val frame: Rect,
        val fontSize: Float,
    )

    /** Labels per key: the tap label and eight flicks. */
    const val SLOTS = 9
    private const val PADDING = 4f
    private const val GAP = 5f
    private const val CAPTION_GAP = 2f
    private val rows = listOf(listOf(6, 7, 8), listOf(5, 0, 1), listOf(4, 3, 2))
    private val corners = listOf(2, 4, 6, 8)

    /**
     * Splits a side hint that names two letters (`ㆡ/ㆢ`) over two lines when no corner needs the
     * room, so it does not shrink the tap label between the sides. A `/` alone is a key of its own.
     */
    fun stackingSides(labels: List<String>): List<String> {
        if (labels.size != SLOTS || corners.any { labels[it].isNotEmpty() }) return labels
        return labels.mapIndexed { slot, label -> if ((slot == 1 || slot == 5) && label.length > 1) label.replace("/", "\n") else label }
    }

    /**
     * @param width the drawn width of a slot's label at a font size, both in dp.
     * @param fontScale the theme's key font size; a label still never outgrows its key.
     */
    fun place(
        labels: List<String>,
        size: Size,
        fontScale: Float = 1f,
        width: (slot: Int, fontSize: Float) -> Float,
    ): List<Placement> {
        if (labels.size != SLOTS) return emptyList()
        val innerWidth = maxOf(1f, size.width - 2 * PADDING)
        val innerHeight = maxOf(1f, size.height - 2 * PADDING)
        val hasHints = labels.drop(1).any { it.isNotEmpty() }
        // A line below the tap label and nothing around it: the two are centred as a pair.
        val isCaptioned = labels[3].isNotEmpty() && labels.withIndex().all { (slot, label) -> slot == 0 || slot == 3 || label.isEmpty() }
        // A key without hints reads like the other layouts' keys.
        val tap = fontScale * (
            when (labels[0]) {
                "ABC", "123", "?123" -> .72f
                "⇥" -> .83f
                else -> 1f
            }
        ) * if (hasHints && !isCaptioned) minOf(30f, size.height * 0.38f) else minOf(34f, size.height * 0.46f)
        val hint = tap * 0.58f
        val fit = minOf(1f, innerHeight / if (hasHints) tap + (if (isCaptioned) 1 else 2) * hint + CAPTION_GAP else tap)
        val pairTop = (size.height - (tap + hint) * fit - CAPTION_GAP) / 2
        return rows.flatMapIndexed { row, slots ->
            val sizes = slots.map {
                (
                    if (it != 0) {
                        if (labels[it] in listOf("ㆴ", "ㆵ", "ㆻ", "ㆷ")) hint * .82f else hint
                    } else if (labels[it] == "斷") {
                        tap * .78f
                    } else {
                        tap
                    }
                ) * fit
            }
            val widths = slots.mapIndexed { column, slot -> if (labels[slot].isEmpty()) 0f else width(slot, sizes[column]) }
            // The middle label stays centred, so both sides reserve the wider one.
            val side = maxOf(widths[0], widths[2])
            val hasNeighbours = side > 0 && widths[1] > 0 || widths[0] > 0 && widths[2] > 0
            val gaps = if (hasNeighbours) 2 * GAP else 0f
            val scale = minOf(1f, (innerWidth - gaps) / maxOf(1f, widths[1] + 2 * side))
            slots.mapIndexedNotNull { column, slot ->
                if (labels[slot].isEmpty()) return@mapIndexedNotNull null
                val fontSize = sizes[column] * scale
                val label = Size(widths[column] * scale, if ('\n' in labels[slot]) fontSize * STACKED_HEIGHT else fontSize)
                val x = aligned(column, size.width, label.width)
                val y =
                    when {
                        !isCaptioned -> aligned(row, size.height, label.height)
                        row == 1 -> pairTop + (sizes[column] - label.height) / 2
                        else -> size.height - pairTop - (sizes[column] + label.height) / 2
                    }
                Placement(slot, Rect(Offset(x, y), label), fontSize)
            }
        }
    }

    /** Height of a two-line label, in font sizes. */
    private const val STACKED_HEIGHT = 2.4f

    /** Start of an item in the first, middle or last third ([position]) of a padded extent. */
    private fun aligned(
        position: Int,
        extent: Float,
        length: Float,
    ): Float =
        when (position) {
            0 -> PADDING
            1 -> (extent - length) / 2
            else -> extent - PADDING - length
        }
}
