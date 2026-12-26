package com.siansiansu.taigikeyboard.ime.settings

import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.mutablePreferencesOf
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

// GoodTaigi custom-layout selection and the move of the shared flick slots into one layout. Mirrors iOS
// GoodTaigiCustomLayoutTests.
class GoodTaigiLayoutSelectionTest {
    private val defaults = List(18) { "d$it" }

    private val quick = defaults.reversed()

    private fun carryOver(
        prefs: MutablePreferences,
        name: String,
    ) {
        var count = 0
        GoodTaigiLayoutSelection.carryOverSlots(prefs, name, newId = { "new${++count}" }, defaults = { defaults.take(it.slotCount) })
    }

    private fun layout(use: LayoutUse) = GoodTaigiCustomLayout("a", "Mine", use, mapOf(GoodTaigiSlotBank.QUICK to quick))

    @Test
    fun `a layout shows only while the grid is on and in a mode it shows in`() {
        val tl = layout(LayoutUse.TL)
        val source = GoodTaigiLayoutSelection.Source("11010", GoodTaigiCustomLayout.encodeList(listOf(tl)), mapOf("tl" to "a", "poj" to "a"), "tl", lastTaigiInputMode = "tl")
        assertEquals(tl, source.active())
        assertNull(source.copy(config = "01010").active())
        assertNull(source.copy(inputMode = "poj").active())
        assertNull(source.copy(layoutIds = emptyMap()).active())
    }

    @Test
    fun `each script has its own selection`() {
        val romanization = layout(LayoutUse.UNIVERSAL)
        val tps = layout(LayoutUse.TPS).copy(id = "b")
        val source = GoodTaigiLayoutSelection.Source("11010", GoodTaigiCustomLayout.encodeList(listOf(romanization, tps)), mapOf("poj" to "a", "tps" to "b"), "poj", lastTaigiInputMode = "poj")
        assertEquals(romanization, source.active())
        assertEquals(tps, source.copy(inputMode = "tps").active())
        assertNull(source.copy(inputMode = "tl").active())
        assertNull(source.copy(inputMode = "english").active())
        assertEquals("English draws the layout it was entered from", source.gridConfig(), source.copy(inputMode = "english").gridConfig())
    }

    @Test
    fun `applying enters a mode the layout shows in`() {
        fun mode(
            use: LayoutUse,
            current: String,
            owner: LayoutScript = LayoutScript.POJ,
        ) = GoodTaigiLayoutSelection.modeToApply(layout(use), current, owner)
        assertEquals("poj", mode(LayoutUse.UNIVERSAL, "poj"))
        assertEquals("tl", mode(LayoutUse.TL, "poj"))
        assertEquals("tps", mode(LayoutUse.TPS, "tl"))
        assertEquals("tl", mode(LayoutUse.UNIVERSAL, "english", owner = LayoutScript.TL))
        assertEquals("poj", mode(LayoutUse.UNIVERSAL, "tps"))
    }

    @Test
    fun `the use of a GoodTaigi layout is never universal`() {
        assertEquals(LayoutUse.TL, LayoutUse.UNIVERSAL.goodTaigiUse("tl"))
        assertEquals(LayoutUse.POJ, LayoutUse.UNIVERSAL.goodTaigiUse("poj"))
        assertEquals(LayoutUse.TL, LayoutUse.UNIVERSAL.goodTaigiUse("english"))
        for (use in LayoutUse.goodTaigi) assertEquals(use, use.goodTaigiUse("poj"))
    }

    @Test
    fun `shared slots become one selected layout per script, once`() {
        val prefs =
            mutablePreferencesOf(
                PreferenceKeys.GOOD_TAIGI to GridSettings("11110").encode(extra = "1011", quick = quick),
                PreferenceKeys.INPUT_MODE to "poj",
            )
        carryOver(prefs, "Kut Tâi-gí")
        carryOver(prefs, "Kut Tâi-gí")

        val saved = GoodTaigiCustomLayout.decodeList(checkNotNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS]))
        assertEquals(
            listOf(
                GoodTaigiCustomLayout("new1", "Kut Tâi-gí", LayoutUse.TL, mapOf(GoodTaigiSlotBank.QUICK to quick)),
                GoodTaigiCustomLayout("new2", "Kut Tâi-gí", LayoutUse.POJ, mapOf(GoodTaigiSlotBank.QUICK to quick)),
                GoodTaigiCustomLayout("new3", "Kut Tâi-gí", LayoutUse.TPS, mapOf(GoodTaigiSlotBank.QUICK to quick)),
            ),
            saved,
        )
        assertEquals(mapOf("tl" to "new1", "poj" to "new2", "tps" to "new3"), GoodTaigiLayoutSelection.source(prefs).layoutIds)
        val switches = GridSettings(checkNotNull(prefs[PreferenceKeys.GOOD_TAIGI]))
        assertEquals("111101000", switches.flags)
        assertEquals("1011", switches.extra)
        assertEquals(emptyMap<GoodTaigiSlotBank, List<String>>(), switches.slots)
    }

    @Test
    fun `slots carried over after a pick are selected in every script`() {
        val prefs =
            mutablePreferencesOf(
                PreferenceKeys.GOOD_TAIGI to GridSettings("01010").encode(quick = quick),
                PreferenceKeys.GOOD_TAIGI_SCRIPTS to "poj,tps",
            )
        carryOver(prefs, "x")
        assertEquals(mapOf("tl" to "new1", "poj" to "new2", "tps" to "new3"), GoodTaigiLayoutSelection.source(prefs).layoutIds)
    }

    @Test
    fun `slots carried over while the grid is off are saved but not selected`() {
        val prefs = mutablePreferencesOf(PreferenceKeys.GOOD_TAIGI to GridSettings("01010").encode(quick = quick))
        carryOver(prefs, "x")
        assertEquals(3, GoodTaigiCustomLayout.decodeList(checkNotNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])).size)
        assertNull(prefs[PreferenceKeys.GOOD_TAIGI_LAYOUT_ID])
    }

    @Test
    fun `slots equal to the defaults make no layout`() {
        val prefs = mutablePreferencesOf(PreferenceKeys.GOOD_TAIGI to GridSettings("11010").encode(quick = defaults))
        carryOver(prefs, "x")
        assertNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])
        assertEquals(emptyMap<GoodTaigiSlotBank, List<String>>(), GridSettings(checkNotNull(prefs[PreferenceKeys.GOOD_TAIGI])).slots)
    }

    @Test
    fun `without customized slots nothing is written`() {
        val prefs = mutablePreferencesOf(PreferenceKeys.GOOD_TAIGI to "11010")
        carryOver(prefs, "x")
        assertEquals("11010", prefs[PreferenceKeys.GOOD_TAIGI])
        assertNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])
    }

    @Test
    fun `typed text goes back to the built-in contents, moved and emptied slots stay`() {
        val typed = listOf("to-siā", "", "d0", "↻") + defaults.drop(4)
        val tones = listOf("@a", "#a", "9", "#↻") + defaults.drop(4)
        val layout = layout(LayoutUse.TL).copy(slots = mapOf(GoodTaigiSlotBank.QUICK to typed, GoodTaigiSlotBank.OPEN_TONES to tones))
        val prefs = mutablePreferencesOf(PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS to GoodTaigiCustomLayout.encodeList(listOf(layout)))
        GoodTaigiLayoutSelection.clearTypedText(prefs) { emptyList() }
        assertEquals("without the defaults nothing changes", listOf(layout), GoodTaigiCustomLayout.decodeList(checkNotNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])))
        GoodTaigiLayoutSelection.clearTypedText(prefs) { defaults.take(it.slotCount) }
        val cleared = GoodTaigiCustomLayout.decodeList(checkNotNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])).single()
        assertEquals(listOf("d0", "", "d0", "↻") + defaults.drop(4), cleared.slots[GoodTaigiSlotBank.QUICK])
        assertEquals(listOf("d0", "d1", "9", "#↻") + defaults.drop(4), cleared.slots[GoodTaigiSlotBank.OPEN_TONES])

        // A later release with other defaults leaves the moved ones alone.
        GoodTaigiLayoutSelection.clearTypedText(prefs) { bank -> List(bank.slotCount) { "new$it" } }
        assertEquals(cleared, GoodTaigiCustomLayout.decodeList(checkNotNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])).single())
    }

    @Test
    fun `shared slots wait while the engine names no defaults`() {
        val config = GridSettings("11010").encode(quick = quick)
        val prefs = mutablePreferencesOf(PreferenceKeys.GOOD_TAIGI to config)
        GoodTaigiLayoutSelection.carryOverSlots(prefs, "x", defaults = { emptyList() })
        assertEquals(config, prefs[PreferenceKeys.GOOD_TAIGI])
    }

    @Test
    fun `typed text in the shared slots is not carried over`() {
        val typed = listOf("to-siā") + defaults.drop(1)
        val prefs = mutablePreferencesOf(PreferenceKeys.GOOD_TAIGI to GridSettings("11010").encode(quick = typed))
        carryOver(prefs, "x")
        assertNull(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])
    }
}
