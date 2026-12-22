package com.siansiansu.taigikeyboard.ime.settings

import androidx.datastore.preferences.core.mutablePreferencesOf
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

// GoodTaigi custom-layout selection and the move of the shared flick slots into one layout. Mirrors iOS
// GoodTaigiCustomLayoutTests.
class GoodTaigiLayoutSelectionTest {
    private val quick = List(18) { if (it == 1) "to-siā" else "" }

    private fun layout(use: LayoutUse) = GoodTaigiCustomLayout("a", "Mine", use, mapOf(GoodTaigiSlotBank.QUICK to quick))

    @Test
    fun `a layout shows only while the grid is on and in a mode it shows in`() {
        val tl = layout(LayoutUse.TL)

        fun active(
            config: String,
            mode: String,
        ) = GoodTaigiLayoutSelection.active(config, listOf(tl), "a", mode)
        assertEquals(tl, active("11010", "tl"))
        assertNull(active("01010", "tl"))
        assertNull(active("11010", "poj"))
        assertNull(active("11010", "tps"))
        assertNull(GoodTaigiLayoutSelection.active("11010", listOf(tl), "", "tl"))
    }

    @Test
    fun `applying enters a mode the layout shows in`() {
        fun mode(
            use: LayoutUse,
            current: String,
            owner: String = "",
        ) = GoodTaigiLayoutSelection.modeToApply(layout(use), current, owner, romanizationMode = "poj")
        assertEquals("poj", mode(LayoutUse.UNIVERSAL, "poj"))
        assertEquals("tl", mode(LayoutUse.TL, "poj"))
        assertEquals("tps", mode(LayoutUse.TPS, "tl"))
        assertEquals("tl", mode(LayoutUse.UNIVERSAL, "english", owner = "tl"))
        assertEquals("poj", mode(LayoutUse.UNIVERSAL, "tps"))
    }

    @Test
    fun `shared slots become one selected layout, once`() {
        val prefs =
            mutablePreferencesOf(
                PreferenceKeys.GOOD_TAIGI to GridSettings("11110").encode(extra = "1011", quick = quick),
                PreferenceKeys.INPUT_MODE to "poj",
            )
        GoodTaigiLayoutSelection.carryOverSlots(prefs, "Kut Tâi-gí", "new")
        GoodTaigiLayoutSelection.carryOverSlots(prefs, "Kut Tâi-gí", "again")

        val saved = GoodTaigiCustomLayout.decodeList(checkNotNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS]))
        assertEquals(
            listOf(GoodTaigiCustomLayout("new", "Kut Tâi-gí", LayoutUse.UNIVERSAL, mapOf(GoodTaigiSlotBank.QUICK to quick))),
            saved,
        )
        assertEquals("new", prefs[PreferenceKeys.GOOD_TAIGI_LAYOUT_ID])
        val switches = GridSettings(checkNotNull(prefs[PreferenceKeys.GOOD_TAIGI]))
        assertEquals("11110100", switches.flags)
        assertEquals("1011", switches.extra)
        assertEquals(emptyMap<GoodTaigiSlotBank, List<String>>(), switches.slots)
    }

    @Test
    fun `slots carried over while the grid is off are saved but not selected`() {
        val prefs = mutablePreferencesOf(PreferenceKeys.GOOD_TAIGI to GridSettings("01010").encode(quick = quick))
        GoodTaigiLayoutSelection.carryOverSlots(prefs, "x", "new")
        assertEquals(1, GoodTaigiCustomLayout.decodeList(checkNotNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])).size)
        assertNull(prefs[PreferenceKeys.GOOD_TAIGI_LAYOUT_ID])
    }

    @Test
    fun `without customized slots nothing is written`() {
        val prefs = mutablePreferencesOf(PreferenceKeys.GOOD_TAIGI to "11010")
        GoodTaigiLayoutSelection.carryOverSlots(prefs, "x", "new")
        assertEquals("11010", prefs[PreferenceKeys.GOOD_TAIGI])
        assertNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])
    }
}
