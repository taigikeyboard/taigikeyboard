// The GoodTaigi preference string: switches and the editable flick slots.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiPage
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke

// Preserve the legacy five flags and first shortcut bank verbatim.
internal class GridSettings(
    config: String,
) {
    private val parts = config.split('\u001e')
    val flags = parts.first().take(5).padEnd(5, '0') + (parts.getOrNull(1) ?: "100").take(3).padEnd(3, '0')
    val quick = entries(parts.first().drop(5))
    val marks = entries(parts.getOrNull(2).orEmpty())

    // digits, wheel, tone ring, POJ dot. Older strings carry three more digits (wheel style and
    // tints, removed 2026-12): they are read over and dropped on the next save.
    val extra = (parts.getOrNull(3) ?: "0100").take(4).padEnd(4, '0')
    val open = entries(parts.getOrNull(4).orEmpty())
    val stopped = entries(parts.getOrNull(5).orEmpty())
    val ring = entries(parts.getOrNull(6).orEmpty(), RING_SLOTS)

    val showsHints get() = flags[1] == '1'
    val hasLetters get() = flags[4] == '1'
    val hasDigits get() = extra[0] == '1'
    val showsWheel get() = extra[1] == '1'
    val hasToneRing get() = extra[2] == '1'

    private fun entries(
        value: String,
        count: Int = BANK_SLOTS,
    ) = value.split('\u001f').takeIf { it.size == count }.orEmpty()

    fun encode(
        flags: String = this.flags,
        quick: List<String> = this.quick,
        marks: List<String> = this.marks,
        extra: String = this.extra,
        open: List<String> = this.open,
        stopped: List<String> = this.stopped,
        ring: List<String> = this.ring,
    ) = listOf(
        flags.take(5) + quick.joinToString("\u001f"),
        flags.drop(5),
        marks.joinToString("\u001f"),
        extra,
        open.joinToString("\u001f"),
        stopped.joinToString("\u001f"),
        ring.joinToString("\u001f"),
    ).joinToString("\u001e")

    fun bank(i: Int) = listOf(quick, marks, open, stopped, ring)[i]

    fun save(
        i: Int,
        values: List<String>,
    ) = when (i) {
        0 -> encode(quick = values)
        1 -> encode(marks = values)
        2 -> encode(open = values)
        3 -> encode(stopped = values)
        else -> encode(ring = values)
    }

    /** The engine request these settings make, asking for the grid's legends until a key is set. */
    fun request(
        page: GoodTaigiPage,
        mode: String,
        raw: String,
        isFullWidth: Boolean,
        left: Boolean,
    ): GoodTaigiStroke =
        GoodTaigiStroke
            .newBuilder()
            .setKey(-1)
            .setPage(page)
            .setRaw(raw)
            .setMode(mode)
            .setDialect(flags[2] == '1')
            .setKeepEn(flags[3] == '0')
            .setLetters(hasLetters)
            .setLeft(left)
            .setHanji(isFullWidth)
            .setHideTriples(flags[5] == '0')
            .setTriangle(flags[6] == '1')
            .setDirectNg(flags[7] == '1')
            .setDigits(hasDigits)
            .setPojDot(extra[3] == '1' && mode == "poj")
            .setToneRing(hasToneRing)
            .addAllRing(ring)
            .addAllTones(open.ifEmpty { defaultBank(2) })
            .addAllTones(stopped.ifEmpty { defaultBank(3) })
            .addAllShortcuts(quick)
            .addAllMarks(marks)
            .build()

    companion object {
        /** A full bank: two layers of nine (tap, then clockwise from east). */
        const val BANK_SLOTS = 18

        /** The shortcut wheel has one layer. */
        const val RING_SLOTS = 9

        private val defaults by lazy {
            RustEngineBridge.goodTaigi(GoodTaigiStroke.newBuilder().setKey(-1).build())?.defaultsList.orEmpty()
        }

        /** The engine's slots for bank [i], as [bank] numbers them. */
        fun defaultBank(i: Int): List<String> = defaults.drop(i * BANK_SLOTS).take(if (i == 4) RING_SLOTS else BANK_SLOTS)
    }
}
