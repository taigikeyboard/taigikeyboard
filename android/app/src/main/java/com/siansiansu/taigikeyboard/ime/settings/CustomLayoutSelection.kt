// Pure custom-layout list writes — saving, duplicating, importing and deleting one. Selecting one is
// LayoutPicks.

package com.siansiansu.taigikeyboard.ime.settings

import androidx.datastore.preferences.core.Preferences
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout

/** Takes the current state, returns the plan [PrefHelper] commits in one transaction. */
internal object CustomLayoutSelection {
    /** Saves [layout] into [layouts], replacing its saved version; null when a new layout would pass [CustomLayout.MAX_CUSTOM_LAYOUTS]. */
    fun forSave(
        layouts: List<CustomLayout>,
        layout: CustomLayout,
    ): Map<Preferences.Key<*>, Any>? {
        val saved = CustomLayout.upserted(layouts, layout) ?: return null
        return buildMap { put(PreferenceKeys.USER_LAYOUTS, CustomLayout.encodeList(saved)) }
    }

    /**
     * Saves a copy of [layout] under a new id and [name] right after it, leaving the selection
     * alone; null when it would pass [CustomLayout.MAX_CUSTOM_LAYOUTS].
     */
    fun forDuplicate(
        layouts: List<CustomLayout>,
        layout: CustomLayout,
        name: String,
    ): Map<Preferences.Key<*>, Any>? {
        val saved = CustomLayout.upserted(layouts, layout.duplicated(name), anchorId = layout.id) ?: return null
        return buildMap { put(PreferenceKeys.USER_LAYOUTS, CustomLayout.encodeList(saved)) }
    }

    /**
     * Adds [layout] (read from a shared link) at the end, leaving the selection alone; null when it
     * would pass [CustomLayout.MAX_CUSTOM_LAYOUTS]. iOS `SharedSettings.importCustomLayout`.
     */
    fun forImport(
        layouts: List<CustomLayout>,
        layout: CustomLayout,
    ): Map<Preferences.Key<*>, Any>? {
        val saved = CustomLayout.upserted(layouts, layout) ?: return null
        return buildMap { put(PreferenceKeys.USER_LAYOUTS, CustomLayout.encodeList(saved)) }
    }

    /**
     * Deletes the layout with [id]; deleting a selected one ([selectedId], or the TPS slot's [tpsId])
     * clears its slot and leaves its base selected as a built-in layout.
     */
    fun forDelete(
        layouts: List<CustomLayout>,
        id: String,
        selectedId: String,
        tpsId: String,
    ): Map<Preferences.Key<*>, Any> =
        buildMap {
            put(PreferenceKeys.USER_LAYOUTS, CustomLayout.encodeList(layouts.filterNot { it.id == id }))
            if (selectedId == id) put(PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID, "")
            if (tpsId == id) put(PreferenceKeys.TPS_CUSTOM_LAYOUT_ID, "")
        }
}
