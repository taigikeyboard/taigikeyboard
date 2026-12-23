// A user-made GoodTaigi layout: where the grid's keys sit and what each flick direction of its editable keys types.

package com.siansiansu.taigikeyboard.ime.text.layout

import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

/**
 * The editable flick slots of the GoodTaigi grid, in the engine's order. [storageValue] names the bank in
 * a stored record (iOS `GoodTaigiSlotBank`).
 */
enum class GoodTaigiSlotBank(
    val storageValue: String,
    val titleKey: StringKey,
    /** When the bank applies, or what it is for. */
    val noteKey: StringKey,
    /** The grid key the slots belong to. The shortcut wheel opens from the shortcut key. */
    val key: Int,
    /** The shortcut wheel has one layer; every other bank a second one, for a held key. */
    val layers: Int = 2,
) {
    QUICK("quick", StringKey.LAYOUT_GRID_QUICK, StringKey.LAYOUT_GRID_QUICK_NOTE, key = 17),
    MARKS("marks", StringKey.LAYOUT_GRID_MARKS, StringKey.LAYOUT_GRID_MARKS_NOTE, key = 18),
    OPEN_TONES("openTones", StringKey.LAYOUT_GRID_OPEN, StringKey.LAYOUT_GRID_OPEN_NOTE, key = 16),
    STOPPED_TONES("stoppedTones", StringKey.LAYOUT_GRID_STOPPED, StringKey.LAYOUT_GRID_STOPPED_NOTE, key = 16),
    RING("ring", StringKey.LAYOUT_GRID_RING, StringKey.LAYOUT_GRID_RING_NOTE, key = 17, layers = 1),
    ;

    val isTone get() = this == OPEN_TONES || this == STOPPED_TONES

    val slotCount get() = layers * LAYER_SLOTS

    /** The shortcut wheel's centre is the key itself. */
    fun isEditable(slot: Int) = this != RING || slot != 0

    /** A slot's value as shown, without a tone bank's prefix. */
    fun label(value: String) = if (isTone && (value.startsWith(TEXT_PREFIX) || value.startsWith(SHORTCUT_PREFIX))) value.drop(1) else value

    companion object {
        /** Slots of one layer: the tap, then the eight flicks clockwise from east. */
        const val LAYER_SLOTS = 9

        // A tone slot holds a tone code, or text behind one of these: typed as it is, or as a shortcut.
        const val TEXT_PREFIX = "@"
        const val SHORTCUT_PREFIX = "#"
    }
}

/**
 * The GoodTaigi grid with its keys moved and its editable slots assigned by the user. [slots] holds the customized banks; one
 * that types what the engine does by default is absent, so it follows the engine. iOS
 * `GoodTaigiCustomLayout` stores the same record.
 */
data class GoodTaigiCustomLayout(
    val id: String,
    val name: String,
    /** The input modes it shows in. */
    val use: LayoutUse,
    val slots: Map<GoodTaigiSlotBank, List<String>> = emptyMap(),
    val arrangement: GoodTaigiArrangement = GoodTaigiArrangement.STANDARD,
) {
    /** This layout with [bank] typing [values], left to the engine when they are its [defaults]. */
    fun with(
        bank: GoodTaigiSlotBank,
        values: List<String>,
        defaults: List<String>,
    ) = copy(slots = if (values == defaults) slots - bank else slots + (bank to values))

    fun duplicated(name: String) = copy(id = UUID.randomUUID().toString(), name = name)

    private fun toJson() =
        JSONObject()
            .put("id", id)
            .put("name", name)
            .put("use", use.storageValue)
            .put("slots", JSONObject().also { json -> slots.forEach { (bank, values) -> json.put(bank.storageValue, JSONArray(values)) } })
            // Absent while the keys are where the built-in grid has them.
            .also { if (arrangement != GoodTaigiArrangement.STANDARD) it.put("arrangement", arrangement.toJson()) }

    companion object {
        /** The most layouts of this kind a user can save (iOS `UserLayoutStore.maxLayouts`). */
        const val MAX_LAYOUTS = 10

        fun encodeList(layouts: List<GoodTaigiCustomLayout>): String = JSONArray().apply { layouts.forEach { put(it.toJson()) } }.toString()

        /** Decodes the stored list, dropping each record that fails to decode, holds an incomplete bank or misplaces a key. */
        fun decodeList(json: String): List<GoodTaigiCustomLayout> {
            val array = runCatching { JSONArray(json) }.getOrNull() ?: return emptyList()
            return (0 until array.length()).mapNotNull { index -> runCatching { fromJson(array.getJSONObject(index)) }.getOrNull() }
        }

        private fun fromJson(json: JSONObject): GoodTaigiCustomLayout {
            val stored = json.getJSONObject("slots")
            val slots =
                GoodTaigiSlotBank.entries.filter { stored.has(it.storageValue) }.associateWith { bank ->
                    val values = stored.getJSONArray(bank.storageValue)
                    require(values.length() == bank.slotCount) { "${bank.storageValue} holds ${values.length()} slots" }
                    List(bank.slotCount) { values.get(it) as String }
                }
            return GoodTaigiCustomLayout(
                id = json.get("id") as String,
                name = json.get("name") as String,
                use = LayoutUse.entries.first { it.storageValue == json.get("use") },
                slots = slots,
                arrangement = if (json.has("arrangement")) GoodTaigiArrangement.fromJson(json.getJSONObject("arrangement")) else GoodTaigiArrangement.STANDARD,
            )
        }

        /**
         * [layouts] with [layout] in place of its saved version, or added right after the layout with id
         * [anchorId] (appended when null or absent); null when adding passes the cap.
         */
        fun upserted(
            layouts: List<GoodTaigiCustomLayout>,
            layout: GoodTaigiCustomLayout,
            anchorId: String? = null,
        ): List<GoodTaigiCustomLayout>? {
            val index = layouts.indexOfFirst { it.id == layout.id }
            if (index >= 0) return layouts.toMutableList().also { it[index] = layout }
            if (layouts.size >= MAX_LAYOUTS) return null
            val anchor = layouts.indexOfFirst { it.id == anchorId }
            return layouts.toMutableList().also { it.add(if (anchor >= 0) anchor + 1 else it.size, layout) }
        }

        /**
         * The layout in [layouts] selected for [inputMode] (TPS has its own selection), while that is a mode it
         * shows in; elsewhere the built-in grid shows and the selection waits.
         */
        fun active(
            layouts: List<GoodTaigiCustomLayout>,
            romanizationId: String,
            tpsId: String,
            inputMode: String,
        ): GoodTaigiCustomLayout? {
            val selectedId = if (inputMode == LayoutUse.TPS.storageValue) tpsId else romanizationId
            return layouts.firstOrNull { it.id == selectedId && it.use.showsIn(inputMode) }
        }
    }
}
