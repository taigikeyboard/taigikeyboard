// Unit tests for the Layout tab's shelves. Mirrors iOS LayoutChoiceTests.

package com.siansiansu.taigikeyboard.ui.tabs.layout

import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOptions
import org.junit.Assert.assertEquals
import org.junit.Test

class LayoutChoiceTest {
    @Test
    fun layoutShelves_offerEveryLayoutOfTheirScript() {
        assertEquals(
            listOf(
                "tl" to listOf("phahTaigi", "qwerty", "moe1", "moe2"),
                "poj" to listOf("phahTaigi", "qwerty", "moe1", "moe2"),
                "tps" to listOf("tps"),
            ),
            layoutShelves.map { shelf -> shelf.inputMode to shelf.options.map { it.key } },
        )
        assertEquals(layoutShelves.map { it.inputMode }.toSet(), KeyboardLayoutOptions.goodTaigiPreviews.keys)
    }

    @Test
    fun previewRes_pojCardShowsPojTable() {
        val moe2 = KeyboardLayoutOptions.romanization.single { it.key == "moe2" }
        assertEquals(R.drawable.layout_moe2_poj_preview, moe2.previewRes("poj"))
        assertEquals(R.drawable.layout_moe2_preview, moe2.previewRes("tl"))
    }
}
