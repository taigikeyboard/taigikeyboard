// The GoodTaigi settings string: switches, then the flick slots and key arrangement of the custom layout the grid shows.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.engine.LetterCase
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke
import com.siansiansu.taigikeyboard.ime.settings.GoodTaigiLayoutSelection
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiArrangement
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import org.json.JSONObject

// Preserve the legacy five flags and first shortcut bank verbatim.
internal class GridSettings(
    config: String,
) {
    private val parts = config.split('\u001e')

    // grid on, hints, dialect, en → ian, letters; then triples, triangle, direct ng, finger trail. A
    // string from 2026-12 can carry one more digit (flick pages, removed): it is dropped on the next save.
    val flags = parts.first().take(5).padEnd(5, '0') + (parts.getOrNull(1) ?: "1000").take(4).padEnd(4, '0')
    val quick = entries(parts.first().drop(5))
    val marks = entries(parts.getOrNull(2).orEmpty())

    // digits, wheel, tone ring, POJ dot. Older strings carry three more digits (wheel style and
    // tints, removed 2026-12): they are read over and dropped on the next save.
    val extra = (parts.getOrNull(3) ?: "0100").let { if (it.length >= 9) it.take(25) else it.take(4).padEnd(4, '0') }
    val extensions get() = if (extra.length >= 10) extra else extra + "000" + flags[2] + flags[7] + "0"
    val open = entries(parts.getOrNull(4).orEmpty())
    val stopped = entries(parts.getOrNull(5).orEmpty())
    val ring = entries(parts.getOrNull(6).orEmpty(), RING_SLOTS)

    /** Only in a string made for the grid ([encodeWith]); the stored one never holds it. */
    val arrangement: GoodTaigiArrangement =
        parts.getOrNull(7)?.let { runCatching { GoodTaigiArrangement.fromJson(JSONObject(it)) }.getOrNull() } ?: GoodTaigiArrangement.STANDARD

    private fun offset(mode: String) =
        when (mode) {
            "poj" -> 5
            "tps" -> 10
            else -> 0
        }

    private fun defaultProfiles(): String {
        val roman = flags[7].toString() + (if (flags[2] == '1')"00" else extensions.substring(4, 6)) + flags[2] + extensions[6]
        return roman + roman + extensions[8] + "00" + extensions[7] + "0"
    }

    private val profiles by lazy { if (extensions.length == 25)extensions.drop(10) else defaultProfiles() }

    fun profile(mode: String) = profiles.substring(offset(mode), offset(mode) + 5)

    fun saveProfile(
        mode: String,
        bits: String,
    ) = encode(extra = extensions.take(10) + profiles.replaceRange(offset(mode), offset(mode) + 5, bits))

    val showsHints get() = flags[1] == '1'
    val hasLetters get() = flags[4] == '1'
    val showsTrail get() = flags[8] == '1'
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

    /**
     * The customized banks. Only a string from before the slots moved to custom layouts (2026-12) stores
     * any ([GoodTaigiLayoutSelection.carryOverSlots]).
     */
    val slots: Map<GoodTaigiSlotBank, List<String>>
        get() = GoodTaigiSlotBank.entries
            .zip(listOf(quick, marks, open, stopped, ring))
            .filter { it.second.isNotEmpty() }
            .toMap()

    /** These settings with [slots] and [arrangement] in place of their own. */
    fun encodeWith(
        slots: Map<GoodTaigiSlotBank, List<String>>,
        arrangement: GoodTaigiArrangement = GoodTaigiArrangement.STANDARD,
    ): String =
        encode(
            quick = slots[GoodTaigiSlotBank.QUICK].orEmpty(),
            marks = slots[GoodTaigiSlotBank.MARKS].orEmpty(),
            open = slots[GoodTaigiSlotBank.OPEN_TONES].orEmpty(),
            stopped = slots[GoodTaigiSlotBank.STOPPED_TONES].orEmpty(),
            ring = slots[GoodTaigiSlotBank.RING].orEmpty(),
        ) + if (arrangement == GoodTaigiArrangement.STANDARD) "" else "\u001e${arrangement.toJson()}"

    /** The engine request these settings make, asking for the grid's legends until a key is set. */
    fun request(
        mode: String,
        raw: String,
        isFullWidth: Boolean,
        left: Boolean,
        letterCase: LetterCase = LetterCase.LOWERCASED,
        isNasalMarkerUppercaseEnabled: Boolean = true,
    ): GoodTaigiStroke =
        GoodTaigiStroke
            .newBuilder()
            .setKey(-1)
            .setRaw(raw)
            .setMode(mode)
            .setDialect(profile(mode)[3] == '1')
            .setDirectNn(mode != "tps" && profile(mode)[1] == '1')
            .setDirectM(profile(mode)[2] == '1')
            .setRimeGestures(mode != "tps" && profile(mode)[4] == '1')
            .setKeepEn(flags[3] == '0')
            .setLetters(hasLetters && mode != "tps")
            .setLeft(left)
            .setLetterCase(letterCase.toProto())
            .setForceLowercaseNasalMarker(!isNasalMarkerUppercaseEnabled)
            .setHanji(isFullWidth)
            .setHideTriples(flags[5] == '0')
            .setTriangle(flags[6] == '1')
            .setDirectNg(profile(mode)[0] == '1')
            .setDigits(hasDigits)
            .setPojDot(extra[3] == '1' && mode == "poj")
            .setToneRing(hasToneRing)
            .addAllRing(ring)
            .addAllTones(open.ifEmpty { defaultSlots(GoodTaigiSlotBank.OPEN_TONES) })
            .addAllTones(stopped.ifEmpty { defaultSlots(GoodTaigiSlotBank.STOPPED_TONES) })
            .addAllShortcuts(quick)
            .addAllMarks(marks)
            .build()

    companion object {
        private const val BANK_SLOTS = 18
        private const val RING_SLOTS = 9

        private val defaults by lazy {
            RustEngineBridge.goodTaigi(GoodTaigiStroke.newBuilder().setKey(-1).build())?.defaultsList.orEmpty()
        }

        /** What the engine types from [bank] while nothing is customized. */
        fun defaultSlots(bank: GoodTaigiSlotBank): List<String> = defaults.drop(bank.ordinal * BANK_SLOTS).take(bank.slotCount)
    }
}
