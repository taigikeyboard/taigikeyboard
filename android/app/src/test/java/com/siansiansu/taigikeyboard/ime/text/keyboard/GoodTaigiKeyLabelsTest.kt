// The grid's labels never touch each other or leave the key. Mirrors iOS GoodTaigiKeyLabelsTests; the
// engine's own 180 labels per script are checked on a device in GoodTaigiKeyLabelsEngineTest.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.ui.geometry.Size
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke
import com.siansiansu.taigikeyboard.ime.dictionary.TaigiWord
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class GoodTaigiKeyLabelsTest {
    @Test
    fun restoreQuickStroke_preservesPreFirstTapComposingState() {
        val current = GoodTaigiStroke
            .newBuilder()
            .setKey(17)
            .setPrevious("@quick")
            .setRaw("lai5")
            .setComposing(true)
        val fromIdle = restoreQuickStroke(current, GoodTaigiHistoryEntry(before = "", after = "lai5", wasComposing = false))
        assertEquals("", fromIdle.raw)
        assertFalse(fromIdle.composing)
        assertTrue(current.composing)

        val fromComposing = restoreQuickStroke(current, GoodTaigiHistoryEntry(before = "gua", after = "gualai5", wasComposing = true))
        assertEquals("gua", fromComposing.raw)
        assertTrue(fromComposing.composing)
    }

    @Test
    fun punctuationPicksAnEqualSpanHanjiButRespectsExplicitAndRomanChoices() {
        val span = TaigiWord.MetadataKeys.CONSUMED_BYTES
        val echo = TaigiWord(1, "likamtsai", null, mapOf(span to "9"))
        val phrase = TaigiWord(2, "lí kám tsai", "你敢知", mapOf(span to "9"))
        val part = TaigiWord(3, "li̍k", "綠", mapOf(span to "3"))
        val roman = TaigiWord(4, "lí kám tsai", null, mapOf(span to "9", TaigiWord.MetadataKeys.CELL_SCRIPT to TaigiWord.MetadataKeys.CELL_SCRIPT_ROMAN))
        assertEquals(0, punctuationChoice(listOf(roman, phrase), 0, true))
        val words = listOf(echo, phrase, part)
        assertEquals(1, punctuationChoice(words, 0, true))
        assertEquals(0, punctuationChoice(words, 0, false))
        assertEquals(2, punctuationChoice(words, 2, true))
        assertEquals(0, punctuationChoice(listOf(echo, part), 0, true))
    }

    // Phone portrait, narrow one-handed, landscape and tablet keys, in dp.
    private val sizes = listOf(Size(66f, 49f), Size(51f, 49f), Size(120f, 41f), Size(170f, 49f), Size(51f, 28f))

    // The engine's fullest keys per script (tap, then clockwise from east).
    private val keys =
        mapOf(
            "tl i" to listOf("i", "iu", "ior", "ir", "", "io", "ioo", "ia", "in"),
            "tl e" to listOf("e", "ee", "", "iau", "uai", "", "ere", "er", "ian"),
            "tl ts with ng" to listOf("ts", "j", "ng", "s", "-á", "tshng", "tsh", "tsh", "nng"),
            "poj ch" to listOf("ch", "j", "ng", "s", "ⁿ", "chhng", "chh", "chh", "nng"),
            "poj e" to listOf("e", "iau", "", "er", "ere", "ee", "ian", "", "oai"),
            "tps two letters a side" to listOf("ㄗ/ㄐ", "ㆡ/ㆢ", "", "ㄙ/ㄒ", "", "ㄗ/ㄐ", "", "ㄘ/ㄑ", ""),
            "tps full" to listOf("ㄗ/ㄐ", "ㆡ/ㆢ", "ㄥ", "ㄙ/ㄒ", "ㄫ", "ㄗ/ㄐ", "ㆬ", "ㄘ/ㄑ", "ㆭ"),
            "phrases" to listOf("斷", "斷候選", "--bē", "--ah", " kā", "m̄ sī", " teh", " sī", " ê "),
            "digit over its flicks" to listOf("8", "", "", "《》〈〉", "", "", "", "", ""),
            "punctuation in one line" to listOf("。，？！-", "", "", "", "", "", "", "", ""),
            "tap only" to listOf("123", "", "", "", "", "", "", "", ""),
        )

    // Wider than any key font draws them: CJK and Bopomofo a full em, the rest three quarters.
    private fun width(
        label: String,
        fontSize: Float,
    ): Float = label.lines().maxOf { line -> line.sumOf { if (it.code >= 0x2E80) 1.0 else 0.75 } }.toFloat() * fontSize

    @Test
    fun labels_stayApartInsideTheKey() {
        for ((name, raw) in keys) {
            for (size in sizes) {
                for (fontScale in listOf(0.8f, 1f, 1.4f)) {
                    val labels = GoodTaigiKeyLabels.stackingSides(raw)
                    val placed = GoodTaigiKeyLabels.place(labels, size, fontScale) { slot, fontSize -> width(labels[slot], fontSize) }
                    assertLabelsApart(placed, labels, size, "$name x$fontScale")
                    placed.firstOrNull { it.slot == 0 }?.let {
                        assertTrue("$name $size: tap label is off centre", abs(it.frame.center.x - size.width / 2) < 0.01f)
                    }
                }
            }
        }
    }

    @Test
    fun crowdedRow_shrinksTogether() {
        val labels = listOf("ㄗ", "ㄘㄘㄘ", "", "", "", "ㄙ", "", "", "")
        val placed = GoodTaigiKeyLabels.place(labels, Size(50f, 49f)) { slot, fontSize -> width(labels[slot], fontSize) }
        val sizesBySlot = placed.associate { it.slot to it.fontSize }
        assertEquals(sizesBySlot.getValue(1), sizesBySlot.getValue(5), 0.001f)
        assertEquals(0.58f, sizesBySlot.getValue(1) / sizesBySlot.getValue(0), 0.001f)
        assertTrue(sizesBySlot.getValue(0) < 49f * 0.38f)
    }

    @Test
    fun stackingSides_splitsTwoLetterSidesOnlyWithoutCorners() {
        val stacked = GoodTaigiKeyLabels.stackingSides(keys.getValue("tps two letters a side"))
        assertEquals("ㄗ/ㄐ", stacked[0])
        assertEquals("ㆡ\nㆢ", stacked[1])
        assertEquals("ㄗ\nㄐ", stacked[5])
        assertEquals("ㄙ/ㄒ", stacked[3])
        assertEquals(keys.getValue("tps full"), GoodTaigiKeyLabels.stackingSides(keys.getValue("tps full")))
    }

    private fun assertLabelsApart(
        placed: List<GoodTaigiKeyLabels.Placement>,
        labels: List<String>,
        size: Size,
        context: String,
    ) {
        assertEquals(context, labels.count { it.isNotEmpty() }, placed.size)
        placed.forEachIndexed { index, item ->
            val frame = item.frame.inflate(-0.01f)
            val isInside = frame.left >= 0 && frame.top >= 0 && frame.right <= size.width && frame.bottom <= size.height
            assertTrue("$context $size: ${labels[item.slot]} leaves the key", isInside)
            placed.drop(index + 1).forEach { other ->
                assertTrue("$context $size: ${labels[item.slot]} overlaps ${labels[other.slot]}", !frame.overlaps(other.frame))
            }
        }
    }
}
