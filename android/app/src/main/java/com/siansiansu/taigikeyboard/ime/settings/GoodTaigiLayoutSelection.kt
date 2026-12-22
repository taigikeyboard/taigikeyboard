// GoodTaigi custom-layout selection — which layout the grid shows, the mode one enters, and the
// one-time move of the flick slots every GoodTaigi card used to share.

package com.siansiansu.taigikeyboard.ime.settings

import androidx.datastore.preferences.core.MutablePreferences
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse

/** Mirrors iOS `SharedSettings` § GoodTaigi custom layouts. */
internal object GoodTaigiLayoutSelection {
    const val DEFAULT_CONFIG = "01010"
    const val DEFAULT_LAYOUTS = "[]"

    fun isGridOn(config: String): Boolean = config.startsWith("1")

    /** The custom layout the grid shows in [inputMode]; null while it is the built-in one or the grid is off. */
    fun active(
        config: String,
        layouts: List<GoodTaigiCustomLayout>,
        selectedId: String,
        inputMode: String,
    ): GoodTaigiCustomLayout? = if (isGridOn(config)) GoodTaigiCustomLayout.active(layouts, selectedId, inputMode) else null

    /**
     * The mode applying [layout] enters: [current] when it shows there, else its script — for a universal
     * layout the romanization script used last ([scriptOwner], or [romanizationMode]'s before one is stored).
     */
    fun modeToApply(
        layout: GoodTaigiCustomLayout,
        current: String,
        scriptOwner: String,
        romanizationMode: String,
    ): String =
        when {
            layout.use.showsIn(current) -> current
            layout.use != LayoutUse.UNIVERSAL -> layout.use.storageValue
            else -> (LayoutScript.fromStorage(scriptOwner) ?: LayoutScript.fromStorage(romanizationMode) ?: LayoutScript.TL).inputMode
        }

    /**
     * The flick slots stored in the settings string, which every GoodTaigi card shared, become one custom
     * layout named [name] (2026-12), selected when the grid is on. Runs inside
     * [PrefHelper.migrateFromSharedPreferences]'s transaction every start; once the string holds no slots it
     * does nothing.
     */
    fun carryOverSlots(
        prefs: MutablePreferences,
        name: String,
        newId: String,
    ) {
        val config = prefs[PreferenceKeys.GOOD_TAIGI] ?: return
        val settings = GridSettings(config)
        val slots = settings.slots
        if (slots.isEmpty()) return
        val use = if (prefs[PreferenceKeys.INPUT_MODE] == LayoutUse.TPS.storageValue) LayoutUse.TPS else LayoutUse.UNIVERSAL
        val saved =
            GoodTaigiCustomLayout.upserted(
                GoodTaigiCustomLayout.decodeList(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] ?: DEFAULT_LAYOUTS),
                GoodTaigiCustomLayout(newId, name, use, slots),
            ) ?: return
        prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] = GoodTaigiCustomLayout.encodeList(saved)
        if (isGridOn(config)) prefs[PreferenceKeys.GOOD_TAIGI_LAYOUT_ID] = newId
        prefs[PreferenceKeys.GOOD_TAIGI] = settings.encodeWith(emptyMap())
    }
}
