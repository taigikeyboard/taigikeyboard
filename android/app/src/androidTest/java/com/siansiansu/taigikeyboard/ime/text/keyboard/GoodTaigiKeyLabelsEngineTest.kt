package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.graphics.Paint
import androidx.compose.ui.geometry.Size
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiPage
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke
import com.siansiansu.taigikeyboard.typeface.TypefaceLoader
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** The engine's real labels, measured in each key font, never touch or leave the key. Mirrors iOS GoodTaigiKeyLabelsTests. */
@RunWith(AndroidJUnit4::class)
class GoodTaigiKeyLabelsEngineTest {
    // Phone portrait, narrow one-handed, landscape and tablet keys, in dp.
    private val sizes = listOf(Size(66f, 49f), Size(51f, 49f), Size(120f, 41f), Size(170f, 49f))

    // Flags (hints, dialect, convert en, letters; triples, triangle, ng) and digits, all off and all on.
    private val configs = listOf("11010", "11111\u001e111\u001e\u001e1100")

    @Test
    fun labels_allScriptsOptionsAndFonts_stayApartInsideTheKey() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        for (font in TypefaceLoader.FontType.entries) {
            val paint = Paint().apply { typeface = TypefaceLoader.getTypefaceByType(font.value, context) }
            for (mode in listOf("tl", "poj", "tps")) {
                for (config in configs) assertApart(GridSettings(config).request(GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI, mode, raw = "", isFullWidth = true, left = false), paint, "$font $mode $config")
            }
            for (page in listOf(GoodTaigiPage.GOOD_TAIGI_PAGE_ENGLISH, GoodTaigiPage.GOOD_TAIGI_PAGE_NUMBER)) {
                for (isFullWidth in listOf(false, true)) {
                    assertApart(GridSettings("1").request(page, "tl", raw = "", isFullWidth = isFullWidth, left = false), paint, "$font $page isFullWidth=$isFullWidth")
                }
            }
        }
    }

    private fun assertApart(
        request: GoodTaigiStroke,
        paint: Paint,
        context: String,
    ) {
        val labels = checkNotNull(RustEngineBridge.goodTaigi(request)).labelsList
        assertEquals(180, labels.size)
        labels.chunked(GoodTaigiKeyLabels.SLOTS).forEachIndexed { key, slots ->
            for (size in sizes) assertApart(GoodTaigiKeyLabels.stackingSides(slots), size, paint, "$context key=$key")
        }
    }

    private fun assertApart(
        labels: List<String>,
        size: Size,
        paint: Paint,
        context: String,
    ) {
        val placed =
            GoodTaigiKeyLabels.place(labels, size) { slot, fontSize ->
                paint.textSize = fontSize
                labels[slot].lines().maxOf { line -> paint.withFontFor(line) { measureText(line) } }
            }
        assertEquals(context, labels.count { it.isNotEmpty() }, placed.size)
        placed.forEach { assertTrue("$context: ${labels[it.slot]} has no width", it.frame.width > 0) }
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
