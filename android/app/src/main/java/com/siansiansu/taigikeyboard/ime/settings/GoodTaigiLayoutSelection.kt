// GoodTaigi custom-layout selection — which layout the grid shows, the mode one enters, and the
// one-time move of the flick slots every GoodTaigi card used to share.

package com.siansiansu.taigikeyboard.ime.settings

import androidx.datastore.preferences.core.MutablePreferences
import androidx.datastore.preferences.core.Preferences
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiArrangement
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutUse
import java.util.UUID

/** Mirrors iOS `SharedSettings` § GoodTaigi custom layouts. */
internal object GoodTaigiLayoutSelection {
    const val DEFAULT_CONFIG = "01001\u001e1111\u001e\u001e0100111101"
    const val DEFAULT_LAYOUTS = "[]"

    /** The input modes with a layout of their own. */
    val SCRIPT_MODES = setOf("tl", "poj", "tps")

    fun isGridOn(config: String): Boolean = config.startsWith("1")

    /** The stored values that decide which layout the grid shows, compared as one before any is decoded. */
    data class Source(
        val config: String,
        val layoutsJson: String,
        /** The selected layout's id in each script ([layoutIds]). */
        val layoutIds: Map<String, String>,
        val inputMode: String,
        /** The mode English was entered from. */
        val lastTaigiInputMode: String,
    ) {
        /** The custom layout the grid shows; null while it is the built-in one or the grid is off. */
        fun active(): GoodTaigiCustomLayout? =
            if (isGridOn(config)) {
                GoodTaigiCustomLayout.active(GoodTaigiCustomLayout.decodeList(layoutsJson), layoutIds[inputMode].orEmpty(), inputMode)
            } else {
                null
            }

        /**
         * What the grid is drawn and typed with ([GridSettings]): the switches and the active layout. English
         * keeps the layout it was entered from, so the grid comes back as it was.
         */
        fun gridConfig(): String {
            val layout = (if (inputMode == "english") copy(inputMode = lastTaigiInputMode) else this).active()
            return GridSettings(config).encodeWith(layout?.slots.orEmpty(), layout?.arrangement ?: GoodTaigiArrangement.STANDARD)
        }
    }

    /** The scripts, as input modes, whose layout is the grid ([PreferenceKeys.GOOD_TAIGI_SCRIPTS]). */
    fun gridModes(prefs: Preferences): Set<String> {
        val stored = prefs[PreferenceKeys.GOOD_TAIGI_SCRIPTS] ?: return if (isGridOn(prefs[PreferenceKeys.GOOD_TAIGI] ?: DEFAULT_CONFIG)) SCRIPT_MODES else emptySet()
        return stored.split(",").filterTo(mutableSetOf()) { it in SCRIPT_MODES }
    }

    /** Where the selection of a layout for [inputMode] is stored. */
    fun idKey(
        prefs: Preferences,
        inputMode: String,
    ): Preferences.Key<String> =
        when {
            inputMode == LayoutUse.TPS.storageValue -> PreferenceKeys.TPS_GOOD_TAIGI_LAYOUT_ID
            inputMode == LayoutUse.POJ.storageValue && PreferenceKeys.GOOD_TAIGI_SCRIPTS in prefs -> PreferenceKeys.POJ_GOOD_TAIGI_LAYOUT_ID
            else -> PreferenceKeys.GOOD_TAIGI_LAYOUT_ID
        }

    fun source(prefs: Preferences): Source =
        Source(
            config = prefs[PreferenceKeys.GOOD_TAIGI] ?: DEFAULT_CONFIG,
            layoutsJson = prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] ?: DEFAULT_LAYOUTS,
            layoutIds = SCRIPT_MODES.associateWith { prefs[idKey(prefs, it)] ?: "" },
            inputMode = prefs[PreferenceKeys.INPUT_MODE] ?: "tl",
            lastTaigiInputMode = prefs[PreferenceKeys.LAST_TAIGI_INPUT_MODE] ?: "tl",
        )

    /**
     * The mode applying [layout] enters: [current] when it shows there, else its script — for a universal
     * layout the romanization script used last ([scriptOwner]).
     */
    fun modeToApply(
        layout: GoodTaigiCustomLayout,
        current: String,
        scriptOwner: LayoutScript,
    ): String =
        when {
            layout.use.showsIn(current) -> current
            layout.use != LayoutUse.UNIVERSAL -> layout.use.storageValue
            else -> scriptOwner.inputMode
        }

    /**
     * The flick slots stored in the settings string, which every GoodTaigi card shared, become three custom
     * layouts named [name] (2026-12), one for each script because the slots typed in all of them, selected
     * when the grid is on. Runs inside [PrefHelper.migrateFromSharedPreferences]'s transaction every start;
     * once the string holds no slots it does nothing.
     */
    fun carryOverSlots(
        prefs: MutablePreferences,
        name: String,
        newId: () -> String = { UUID.randomUUID().toString() },
        defaults: (GoodTaigiSlotBank) -> List<String> = GridSettings::defaultSlots,
    ) {
        val config = prefs[PreferenceKeys.GOOD_TAIGI] ?: return
        val settings = GridSettings(config)
        if (settings.slots.isEmpty() || !GoodTaigiSlotBank.hasDefaults(defaults)) return
        val slots = settings.slots.mapValues { (bank, values) -> bank.withoutTypedText(values, defaults(bank)) }.filter { (bank, values) -> values != defaults(bank) }
        if (slots.isNotEmpty()) {
            val carried = LayoutUse.goodTaigi.map { GoodTaigiCustomLayout(newId(), name, it, slots) }
            val stored = GoodTaigiCustomLayout.decodeList(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] ?: DEFAULT_LAYOUTS)
            val saved = carried.fold(stored) { layouts, layout -> GoodTaigiCustomLayout.upserted(layouts, layout) ?: return }
            prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] = GoodTaigiCustomLayout.encodeList(saved)
            if (gridModes(prefs).isNotEmpty()) {
                // Until the scripts are stored, Pe̍h-ōe-jī reads the Tâi-lô id ([idKey]).
                if (PreferenceKeys.GOOD_TAIGI_SCRIPTS !in prefs) prefs[PreferenceKeys.GOOD_TAIGI_SCRIPTS] = SCRIPT_MODES.sorted().joinToString(",")
                carried.forEach { prefs[idKey(prefs, it.use.storageValue)] = it.id }
            }
        }
        prefs[PreferenceKeys.GOOD_TAIGI] = settings.encodeWith(emptyMap())
    }

    /**
     * Clears the text typed into the slots of saved layouts, which the editor no longer offers (2026-12). Runs
     * beside [carryOverSlots], once: a later change of the built-in contents must not make a moved one look typed.
     */
    fun clearTypedText(
        prefs: MutablePreferences,
        defaults: (GoodTaigiSlotBank) -> List<String> = GridSettings::defaultSlots,
    ) {
        if (prefs[PreferenceKeys.GOOD_TAIGI_TYPED_TEXT_CLEARED] == true || !GoodTaigiSlotBank.hasDefaults(defaults)) return
        val saved = GoodTaigiCustomLayout.decodeList(prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] ?: DEFAULT_LAYOUTS)
        val cleared = saved.map { it.withoutTypedText(defaults) }
        if (cleared != saved) prefs[PreferenceKeys.USER_GOOD_TAIGI_LAYOUTS] = GoodTaigiCustomLayout.encodeList(cleared)
        prefs[PreferenceKeys.GOOD_TAIGI_TYPED_TEXT_CLEARED] = true
    }
}
