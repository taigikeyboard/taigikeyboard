// Unit tests for LayoutPicks: each script keeps its own layout, and the mode, layout and grid the keyboard
// reads follow it. Mirrors iOS LayoutChoiceTests, SharedSettingsTests and CustomLayoutTests § Per-script memory.

package com.siansiansu.taigikeyboard.ime.settings

import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.mutablePreferencesOf
import com.siansiansu.taigikeyboard.ime.settings.ShownLayout.BuiltIn
import com.siansiansu.taigikeyboard.ime.settings.ShownLayout.Custom
import com.siansiansu.taigikeyboard.ime.settings.ShownLayout.GoodTaigi
import com.siansiansu.taigikeyboard.ime.text.keyboard.SpaceFlick
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LayoutPicksTest {
    private val tlLayout = LayoutTestAssets.unchanged("moe1", LayoutScript.TL, id = "tl")
    private val pojLayout = LayoutTestAssets.unchanged("moe2", LayoutScript.POJ, id = "poj")
    private val universalLayout = LayoutTestAssets.unchanged("phahTaigi", LayoutScript.TL, id = "universal")
    private val tpsLayout = LayoutTestAssets.unchanged("tps", LayoutScript.TL, id = "tps")
    private val layouts = listOf(tlLayout, pojLayout, universalLayout, tpsLayout)

    private var prefs = mutablePreferencesOf()

    private val picks: LayoutPicks
        get() = LayoutPicks(prefs) { layouts }

    /** One call as PrefHelper commits it: only the changed keys, over the stored ones. */
    private fun change(body: LayoutPicks.() -> Unit) {
        for ((key, value) in picks.apply(body).writes) {
            @Suppress("UNCHECKED_CAST")
            prefs[key as Preferences.Key<Any>] = value
        }
    }

    private fun card(
        mode: String,
        layout: String,
    ) = change {
        enterMode(mode)
        pickBuiltIn(layout)
    }

    private fun assertShown(
        tl: ShownLayout,
        poj: ShownLayout,
        tps: ShownLayout,
    ) = assertEquals(listOf(tl, poj, tps), listOf("tl", "poj", "tps").map(picks::shownLayout))

    /** What the keyboard reads: the live mode, layout and grid switch. */
    private fun assertKeyboard(
        mode: String,
        layout: String,
        showsGrid: Boolean,
        customId: String = "",
    ) {
        assertEquals(mode, prefs[PreferenceKeys.INPUT_MODE])
        assertEquals(layout, prefs[PreferenceKeys.KEYBOARD_LAYOUT_TYPE] ?: "phahTaigi")
        assertEquals(showsGrid, GoodTaigiLayoutSelection.isGridOn(prefs[PreferenceKeys.GOOD_TAIGI] ?: GoodTaigiLayoutSelection.DEFAULT_CONFIG))
        val idKey = if (layout == "tps") PreferenceKeys.TPS_CUSTOM_LAYOUT_ID else PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID
        assertEquals(customId, prefs[idKey] ?: "")
    }

    @Test
    fun `each script keeps its own layout`() {
        change { pickGoodTaigi("tl", "") }
        card("poj", "moe1")
        card("tps", "tps")
        assertShown(GoodTaigi(""), BuiltIn("moe1"), BuiltIn("tps"))
        assertKeyboard("tps", "tps", showsGrid = false)

        change { enterMode("tl") }
        assertKeyboard("tl", "phahTaigi", showsGrid = true)
        change { enterMode("poj") }
        assertKeyboard("poj", "moe1", showsGrid = false)

        change { pickGoodTaigi("tps", "") }
        card("tl", "qwerty")
        assertShown(BuiltIn("qwerty"), BuiltIn("moe1"), GoodTaigi(""))
        change { enterMode("tps") }
        assertKeyboard("tps", "tps", showsGrid = true)
    }

    @Test
    fun `the first pick leaves a script never picked for alone`() {
        card("tl", "moe2")
        assertShown(BuiltIn("moe2"), BuiltIn("phahTaigi"), BuiltIn("tps"))
        change { enterMode("poj") }
        assertKeyboard("poj", "phahTaigi", showsGrid = false)
    }

    @Test
    fun `custom layouts are chosen per script`() {
        change { pickCustom(tlLayout) }
        change { pickCustom(pojLayout) }
        change { pickCustom(tpsLayout) }
        assertShown(Custom("tl"), Custom("poj"), Custom("tps"))
        change { enterMode("tl") }
        assertKeyboard("tl", "moe1", showsGrid = false, customId = "tl")
        change { enterMode("poj") }
        assertKeyboard("poj", "moe2", showsGrid = false, customId = "poj")

        change { pickBuiltIn("tps") }
        assertShown(Custom("tl"), Custom("poj"), BuiltIn("tps"))
        change { enterMode("poj") }
        assertKeyboard("poj", "moe2", showsGrid = false, customId = "poj")
    }

    @Test
    fun `a universal layout goes to the romanization script in use only`() {
        change { enterMode("poj") }
        change { pickCustom(universalLayout) }
        assertShown(BuiltIn("phahTaigi"), Custom("universal"), BuiltIn("tps"))
        change { enterMode("tps") }
        change { pickCustom(universalLayout) }
        assertKeyboard("poj", "phahTaigi", showsGrid = false, customId = "universal")
    }

    @Test
    fun `a romanization layout picked in TPS goes to the script TPS was entered from`() {
        card("poj", "moe1")
        change { enterMode("tps") }
        assertEquals("poj", picks.romanizationInputMode)
        change { pickBuiltIn("qwerty") }
        assertKeyboard("poj", "qwerty", showsGrid = false)
        assertShown(BuiltIn("phahTaigi"), BuiltIn("qwerty"), BuiltIn("tps"))
    }

    @Test
    fun `TPS entered again from its English still leaves to the script it was entered from`() {
        change { enterMode("poj") }
        for (mode in listOf("tps", "english", "tps")) change { enterMode(mode) }
        assertEquals(LayoutScript.POJ, picks.romanizationScript)
        change { pickBuiltIn("qwerty") }
        assertKeyboard("poj", "qwerty", showsGrid = false)
    }

    @Test
    fun `the panel offers the script English was entered from`() {
        change { enterMode("poj") }
        change { enterMode("english") }
        assertEquals(LayoutScript.POJ, picks.romanizationScript)
        change { enterMode("tps") }
        assertEquals(LayoutScript.POJ, picks.romanizationScript)
    }

    // Versions before 2026-12 could leave TPS for Tâi-lô with Pe̍h-ōe-jī still stored as the owner.
    @Test
    fun `a pick goes to the live script whatever owner is stored`() {
        prefs = mutablePreferencesOf(PreferenceKeys.INPUT_MODE to "tl", PreferenceKeys.LAYOUT_SCRIPT_OWNER to "poj", LayoutScriptMemory.selectionKey(LayoutScript.POJ) to "moe2")
        change { pickBuiltIn("moe1") }
        assertShown(BuiltIn("moe1"), BuiltIn("moe2"), BuiltIn("tps"))
        change { enterMode("english") }
        assertShown(BuiltIn("moe1"), BuiltIn("moe2"), BuiltIn("tps"))
        change { enterMode("poj") }
        assertKeyboard("poj", "moe2", showsGrid = false)
        assertShown(BuiltIn("moe1"), BuiltIn("moe2"), BuiltIn("tps"))
    }

    @Test
    fun `a deleted remembered layout leaves its base`() {
        change { pickCustom(tlLayout) }
        change { pickCustom(pojLayout) }
        change { enterMode("tl") }
        val withoutPoj = LayoutPicks(prefs) { layouts - pojLayout }
        assertEquals(BuiltIn("moe2"), withoutPoj.shownLayout("poj"))
        withoutPoj.enterMode("poj")
        assertEquals("moe2", withoutPoj.writes[PreferenceKeys.KEYBOARD_LAYOUT_TYPE])
        assertEquals("", withoutPoj.writes[PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID])
    }

    @Test
    fun `English keeps the layout it was entered from`() {
        change { pickGoodTaigi("poj", "") }
        change { enterMode("english") }
        assertKeyboard("english", "phahTaigi", showsGrid = true)
        change { enterMode("tl") }
        change { enterMode("english") }
        assertKeyboard("english", "phahTaigi", showsGrid = false)

        // A layout picked in English, entered from the TPS grid, is the romanization script's.
        change { pickGoodTaigi("tps", "") }
        change { enterMode("english") }
        change { pickBuiltIn("qwerty") }
        assertKeyboard("english", "qwerty", showsGrid = false)
        assertShown(BuiltIn("qwerty"), GoodTaigi(""), GoodTaigi(""))
    }

    @Test
    fun `English remembers the Taigi mode it was entered from`() {
        for (mode in listOf("tl", "poj", "tps")) {
            change { enterMode(mode) }
            change { enterMode("english") }
            change { enterMode("english") }
            assertEquals(mode, prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] ?: "tl")
        }
        // TPS entered from English through its card leaves to English and is what English returns to.
        change { pickBuiltIn("tps") }
        change { pickBuiltIn("qwerty") }
        assertKeyboard("english", "qwerty", showsGrid = false)
        assertEquals("tps", prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE])
    }

    // Before 2026-12 one switch turned the grid on for every script, and the romanizations shared one selection.
    @Test
    fun `a grid on before the update stays on in every script until picked`() {
        val shared = GoodTaigiCustomLayout("g", "Mine", LayoutUse.UNIVERSAL, emptyMap())
        prefs[PreferenceKeys.GOOD_TAIGI] = "11011"
        prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] = GoodTaigiCustomLayout.encodeList(listOf(shared))
        prefs[PreferenceKeys.GOOD_TAIGI_LAYOUT_ID] = "g"
        assertShown(GoodTaigi("g"), GoodTaigi("g"), GoodTaigi(""))
        card("tl", "moe1")
        assertShown(BuiltIn("moe1"), GoodTaigi("g"), GoodTaigi(""))
        assertEquals("the other switches stay", "01011", prefs[PreferenceKeys.GOOD_TAIGI])

        change { enterMode("poj") }
        assertEquals("g", GoodTaigiLayoutSelection.source(prefs).active()?.id)
        change { pickGoodTaigi("tl", "") }
        assertShown(GoodTaigi(""), GoodTaigi("g"), GoodTaigi(""))
    }

    @Test
    fun `a stale TPS layout leaves to the mode saved for it`() {
        prefs = mutablePreferencesOf(PreferenceKeys.KEYBOARD_LAYOUT_TYPE to "tps", PreferenceKeys.INPUT_MODE_BEFORE_TPS to "poj")
        change { pickBuiltIn("moe1") }
        assertKeyboard("poj", "moe1", showsGrid = false)
    }

    @Test
    fun `choosing a layout for a script changes that script only and keeps the mode`() {
        for (mode in listOf("tl", "poj", "tps", "english")) {
            prefs = mutablePreferencesOf()
            change { enterMode(mode) }
            change { choose(BuiltIn("qwerty"), "tl") }
            assertShown(BuiltIn("qwerty"), BuiltIn("phahTaigi"), BuiltIn("tps"))
            change { choose(BuiltIn("moe2"), "poj") }
            change { choose(GoodTaigi(""), "tps") }
            assertShown(BuiltIn("qwerty"), BuiltIn("moe2"), GoodTaigi(""))
            assertEquals(mode, prefs[PreferenceKeys.INPUT_MODE])

            change { enterMode("poj") }
            assertKeyboard("poj", "moe2", showsGrid = false)
            change { enterMode("tl") }
            assertKeyboard("tl", "qwerty", showsGrid = false)
            change { enterMode("tps") }
            assertKeyboard("tps", "tps", showsGrid = true)
        }
    }

    @Test
    fun `choosing the grid shows it now only for the script in use`() {
        change { enterMode("tl") }
        change { choose(GoodTaigi(""), "poj") }
        assertKeyboard("tl", "phahTaigi", showsGrid = false)
        change { choose(GoodTaigi(""), "tl") }
        assertKeyboard("tl", "phahTaigi", showsGrid = true)
        change { choose(BuiltIn("moe1"), "poj") }
        assertKeyboard("tl", "phahTaigi", showsGrid = true)
        // English shows the layout of the script it was entered from.
        change { enterMode("english") }
        change { choose(BuiltIn("moe2"), "tl") }
        assertKeyboard("english", "moe2", showsGrid = false)
    }

    @Test
    fun `a universal layout can be chosen for both romanizations`() {
        change { enterMode("tl") }
        change { choose(Custom("universal"), "poj") }
        assertShown(BuiltIn("phahTaigi"), Custom("universal"), BuiltIn("tps"))
        change { choose(Custom("universal"), "tl") }
        assertShown(Custom("universal"), Custom("universal"), BuiltIn("tps"))
        assertKeyboard("tl", "phahTaigi", showsGrid = false, customId = "universal")
        change { enterMode("poj") }
        assertKeyboard("poj", "phahTaigi", showsGrid = false, customId = "universal")
    }

    @Test
    fun `a layout chosen during TPS waits for its script`() {
        change { enterMode("tl") }
        change { enterMode("tps") }
        change { choose(Custom("tl"), "tl") }
        assertKeyboard("tps", "tps", showsGrid = false)
        change { choose(Custom("tps"), "tps") }
        assertKeyboard("tps", "tps", showsGrid = false, customId = "tps")
        change { enterMode("tl") }
        assertKeyboard("tl", "moe1", showsGrid = false, customId = "tl")
    }

    @Test
    fun `every script with an edited layout follows its new base`() {
        val edited = LayoutTestAssets.unchanged("moe1", LayoutScript.TL, id = "universal").copy(isUniversal = true)
        for (mode in listOf("tl", "poj", "tps", "english")) {
            prefs = mutablePreferencesOf()
            for (script in listOf("tl", "poj")) change { choose(Custom("universal"), script) }
            change { enterMode(mode) }
            change { chooseSaved(edited) }
            assertEquals(mode, prefs[PreferenceKeys.INPUT_MODE])
            val after = LayoutPicks(prefs) { listOf(edited) }
            assertEquals(listOf(Custom("universal"), Custom("universal")), listOf("tl", "poj").map(after::shownLayout))
        }
    }

    @Test
    fun `a saved layout goes to every script it shows in and keeps the mode`() {
        val saved =
            listOf(
                LayoutTestAssets.unchanged("moe1", LayoutScript.TL, id = "new").copy(isUniversal = true) to listOf("tl", "poj"),
                LayoutTestAssets.unchanged("moe1", LayoutScript.POJ, id = "new") to listOf("poj"),
                LayoutTestAssets.unchanged("tps", LayoutScript.TL, id = "new") to listOf("tps"),
            )
        for ((layout, modes) in saved) {
            for (live in listOf("tl", "poj", "tps", "english")) {
                prefs = mutablePreferencesOf()
                change { enterMode(live) }
                change { choose(GoodTaigi(""), "poj") }
                val before = listOf("tl", "poj", "tps").associateWith(picks::shownLayout)
                change { chooseSaved(layout) }
                assertEquals(live, prefs[PreferenceKeys.INPUT_MODE])
                // Only Pe̍h-ōe-jī had the grid, so it stays on just when the layout is not for that mode.
                val showsGrid = GoodTaigiLayoutSelection.isGridOn(prefs[PreferenceKeys.GOOD_TAIGI] ?: GoodTaigiLayoutSelection.DEFAULT_CONFIG)
                assertEquals("$live grid", live == "poj" && "poj" !in modes, showsGrid)
                val after = LayoutPicks(prefs) { listOf(layout) }
                for ((mode, old) in before) assertEquals("$live $mode", if (mode in modes) Custom("new") else old, after.shownLayout(mode))
            }
        }
    }

    @Test
    fun `a script an edited layout leaves keeps the base it had`() {
        // The same edit moves it to another base: Tâi-lô must not follow.
        val edited = LayoutTestAssets.unchanged("moe1", LayoutScript.POJ, id = "universal")
        change { enterMode("tl") }
        for (script in listOf("tl", "poj")) change { choose(Custom("universal"), script) }
        change { chooseSaved(edited) }
        assertKeyboard("tl", "phahTaigi", showsGrid = false)
        val after = LayoutPicks(prefs) { listOf(edited) }
        assertEquals(listOf(BuiltIn("phahTaigi"), Custom("universal")), listOf("tl", "poj").map(after::shownLayout))
    }

    @Test
    fun `entering the mode again writes nothing`() {
        card("poj", "moe1")
        assertTrue(picks.apply { enterMode("poj") }.writes.isEmpty())
    }

    // INVARIANT_space_flick_opt_in_default_off (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `INVARIANT_space_flick_opt_in_default_off resets space flick and last Taigi mode`() {
        prefs[PreferenceKeys.SPACE_FLICK_ENABLED] = true
        prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] = "poj"
        prefs[PreferenceKeys.USER_THEMES] = "[{\"id\":\"t1\"}]"
        prefs[PreferenceKeys.USER_LAYOUTS] = "[{\"id\":\"l1\"}]"
        prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] = "[{\"id\":\"g1\"}]"

        applyDefaultPreferences(prefs)

        assertFalse(prefs[PreferenceKeys.SPACE_FLICK_ENABLED] ?: true)
        assertNull(prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE])
        assertEquals("[{\"id\":\"t1\"}]", prefs[PreferenceKeys.USER_THEMES])
        assertEquals("[{\"id\":\"l1\"}]", prefs[PreferenceKeys.USER_LAYOUTS])
        assertEquals("[{\"id\":\"g1\"}]", prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS])
    }

    @Test
    fun `applyDefaultPreferences preserves display language while resetting other preferences`() {
        prefs[PreferenceKeys.DISPLAY_LANGUAGE] = "tailo"
        prefs[PreferenceKeys.INPUT_MODE] = "poj"
        prefs[PreferenceKeys.AUTO_SPACE_ENABLED] = true

        applyDefaultPreferences(prefs)

        assertEquals("tailo", prefs[PreferenceKeys.DISPLAY_LANGUAGE])
        assertEquals("tl", prefs[PreferenceKeys.INPUT_MODE])
        assertFalse(prefs[PreferenceKeys.AUTO_SPACE_ENABLED] ?: true)

        prefs.remove(PreferenceKeys.DISPLAY_LANGUAGE)
        applyDefaultPreferences(prefs)
        assertNull(prefs[PreferenceKeys.DISPLAY_LANGUAGE])
    }

    // INVARIANT_space_flick_toggled_mode (docs/architecture/behavioral-invariants.md §65)
    @Test
    fun `space-bar flick round-trips each Taigi mode through English`() {
        for (mode in listOf("tl", "poj", "tps")) {
            change { enterMode(mode) }
            val toEnglish = SpaceFlick.toggledMode(prefs[PreferenceKeys.INPUT_MODE] ?: "tl", prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] ?: "tl")
            assertEquals("english", toEnglish)
            change { enterMode(toEnglish) }
            val backToTaigi = SpaceFlick.toggledMode(prefs[PreferenceKeys.INPUT_MODE] ?: "tl", prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] ?: "tl")
            assertEquals(mode, backToTaigi)
            change { enterMode(backToTaigi) }
            assertEquals(mode, prefs[PreferenceKeys.INPUT_MODE])
        }
    }
}
