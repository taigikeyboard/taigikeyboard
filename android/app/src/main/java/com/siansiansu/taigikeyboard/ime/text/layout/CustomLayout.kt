// A user-made layout: a built-in romanization or TPS key table with its keys rearranged, and the JSON list
// it is stored in (PrefHelper, DataStore). The record matches iOS `CustomLayout` field for field;
// the tables it is checked against live in CustomLayoutTables. Mirrors iOS Layout/CustomLayout.swift.

package com.siansiansu.taigikeyboard.ime.text.layout

import com.siansiansu.taigikeyboard.engine.ToneVariations
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import org.json.JSONArray
import org.json.JSONObject
import java.text.BreakIterator
import java.util.Collections
import java.util.UUID

/**
 * The script of a key table: Lohankha and the MOE layouts have different TL and POJ tables. The
 * stored value is its input mode. Mirrors iOS `LayoutScript`.
 */
enum class LayoutScript(
    val inputMode: String,
) {
    TL("tl"),
    POJ("poj"),
    ;

    /** This script's half of the engine's tone-mark long-press entries, by key label. */
    fun toneMarks(tones: ToneVariations): Map<String, List<String>> =
        when (this) {
            TL -> tones.tl
            POJ -> tones.poj
        }

    companion object {
        fun fromStorage(value: String): LayoutScript? = entries.firstOrNull { it.inputMode == value }
    }
}

/**
 * Where a custom layout shows: in both Tâi-lô and Pe̍h-ōe-jī, in one of them, or in Phonetic Symbols
 * (a TPS layout). Chosen when the layout is created; editing a romanization layout can change it among
 * the romanization uses on save. A TPS layout stays TPS. Mirrors iOS `LayoutUse`.
 */
enum class LayoutUse(
    /** iOS `LayoutUse` raw value. */
    val storageValue: String,
    val labelKey: StringKey,
) {
    TL("tl", StringKey.LAYOUT_TL_LAYOUTS_SECTION),
    POJ("poj", StringKey.LAYOUT_POJ_LAYOUTS_SECTION),
    TPS("tps", StringKey.SETTINGS_TPS_MODE),
    UNIVERSAL("universal", StringKey.LAYOUT_COMMON_LAYOUTS_SECTION),
    ;

    /** Whether a GoodTaigi layout with this use shows in [inputMode]; English shows no grid. */
    fun showsIn(inputMode: String): Boolean =
        when (this) {
            UNIVERSAL -> inputMode == "tl" || inputMode == "poj"
            else -> inputMode == storageValue
        }

    /** The Taigi modes a layout with this use shows in. */
    val inputModes: List<String>
        get() = listOf("tl", "poj", "tps").filter(::showsIn)

    /** The input mode a GoodTaigi card with this use pictures: its own, or the script of [current]. */
    fun cardMode(current: String): String =
        when {
            this != UNIVERSAL -> storageValue
            showsIn(current) -> current
            else -> LayoutScript.TL.inputMode
        }

    /**
     * The use a GoodTaigi layout takes from this one: itself, or for [UNIVERSAL] the script of [current],
     * the romanization mode used last. Mirrors iOS `goodTaigiUse(current:)`.
     */
    fun goodTaigiUse(current: String): LayoutUse = goodTaigi.first { it.storageValue == cardMode(current) }

    /**
     * The script this use lays the keys out in; null for universal, which keeps the layout's, and for
     * TPS, whose one table serves no romanization script.
     */
    val script: LayoutScript?
        get() =
            when (this) {
                UNIVERSAL, TPS -> null
                TL -> LayoutScript.TL
                POJ -> LayoutScript.POJ
            }

    companion object {
        /** The uses a romanization layout can take. */
        val romanization = listOf(TL, POJ, UNIVERSAL)

        /**
         * The uses a GoodTaigi layout can take. Its keys are a fixed set that differs between the scripts, so
         * none is universal; one saved as universal before 2026-12-27 still shows in both romanizations.
         */
        val goodTaigi = listOf(TL, POJ, TPS)
    }
}

/** A function key as stored in a record (iOS `CustomLayout.FunctionKey` raw values), and the key code it stands for. */
enum class FunctionKey(
    val storageValue: String,
    val code: Int,
) {
    SHIFT("shift", KeyCode.SHIFT),
    BACKSPACE("backspace", KeyCode.DELETE),
    NUMERIC("numeric", KeyCode.VIEW_SYMBOLS),
    EMOJI("emoji", KeyCode.SWITCH_TO_MEDIA_CONTEXT),
    SPACE("space", KeyCode.SPACE),
    TRANSLATE("translate", KeyCode.TRANSLATE),
    RETURN("return", KeyCode.ENTER),
    ;

    companion object {
        fun ofCode(code: Int): FunctionKey? = entries.firstOrNull { it.code == code }

        fun fromStorage(value: String): FunctionKey? = entries.firstOrNull { it.storageValue == value }
    }
}

/** A key the editor can select: a slot of [CustomLayout.keys], or of [CustomLayout.functionKeys]. Mirrors iOS `CustomLayout.Place`. */
sealed interface LayoutPlace {
    data class Key(
        val index: Int,
    ) : LayoutPlace

    data class Function(
        val index: Int,
    ) : LayoutPlace
}

/**
 * A custom layout over the [base] × [script] table, below its digit row (TPS has none, so every row of
 * its table is editable; its [script] is TL and unused):
 * - [keys] fills the character keys in reading order; null marks a removed key.
 * - [functionKeys] fills the function keys in reading order; each stays in its own row.
 * - [hasEmojiKey] false hides the emoji key, the one function key that can be removed.
 * - [callouts] holds the long-press lists the user set, by half-width key label; a key without one
 *   keeps the built-in list ([CustomLayoutTables.defaultCallouts]).
 * - [isUniversal] shows it in both scripts; otherwise only in [script]. A record saved before it could
 *   be chosen shows where its base's table does. Always false for TPS.
 * The globe key and the email / URL key are not part of it: the keyboard places them.
 * The editing operations only swap, trade a key for a spare or remove one, so a key never appears
 * twice; each returns the edited copy.
 */
data class CustomLayout(
    val id: String,
    val name: String,
    val base: String,
    val script: LayoutScript,
    val keys: List<String?>,
    val functionKeys: List<FunctionKey>,
    val hasEmojiKey: Boolean,
    val callouts: Map<String, List<String>> = emptyMap(),
    val isUniversal: Boolean = KeyboardLayoutOptions.sharesTableAcrossScripts(base),
) {
    /** The emoji key's place. */
    val emojiPlace: LayoutPlace.Function?
        get() = functionKeys.indexOf(FunctionKey.EMOJI).takeIf { it >= 0 }?.let(LayoutPlace::Function)

    /** Where the layout shows; [CustomLayoutTables.withUse] changes it. */
    val use: LayoutUse
        get() =
            if (isTps) {
                LayoutUse.TPS
            } else if (isUniversal) {
                LayoutUse.UNIVERSAL
            } else {
                when (script) {
                    LayoutScript.TL -> LayoutUse.TL
                    LayoutScript.POJ -> LayoutUse.POJ
                }
            }

    /** Whether this is a TPS layout, over the Phonetic Symbols table. */
    val isTps: Boolean
        get() = base == TPS_BASE

    /** The bases the editor offers: the romanization ones, or a TPS layout's own (it restarts the board). */
    val editorBases: List<KeyboardLayoutOption>
        get() = if (isTps) KeyboardLayoutOptions.phonetic else KeyboardLayoutOptions.romanization

    /** The uses an edit's save offers: a romanization layout's three, or TPS alone. */
    val editorUses: List<LayoutUse>
        get() = if (isTps) listOf(LayoutUse.TPS) else LayoutUse.romanization

    /** The engine's tone marks this layout's keys offer: both scripts' (both tone-9 marks) when universal, none on TPS, else [script]'s. */
    fun toneMarks(tones: ToneVariations): Map<String, List<String>> =
        when {
            // TPS types tones as glyphs (ˋ ˊ …), never as marked letters.
            isTps -> emptyMap()
            isUniversal -> tones.universal
            else -> script.toneMarks(tones)
        }

    /** This layout under a new id and [name] — what the Duplicate card action saves. Mirrors iOS `CustomLayout.duplicated(named:)`. */
    fun duplicated(name: String): CustomLayout = copy(id = UUID.randomUUID().toString(), name = name)

    /** Places drawn as a removed key in the editor: removed character keys, and the hidden emoji key. */
    val removedPlaces: Set<LayoutPlace>
        get() =
            buildSet {
                keys.forEachIndexed { index, key -> if (key == null) add(LayoutPlace.Key(index)) }
                if (!hasEmojiKey) emojiPlace?.let(::add)
            }

    /** Character keys swap anywhere; function keys only within their row of [table]. */
    fun canSwap(
        first: LayoutPlace,
        second: LayoutPlace,
        table: CustomLayoutTables.BaseTable,
    ): Boolean =
        when {
            first is LayoutPlace.Key && second is LayoutPlace.Key -> first.index != second.index
            first is LayoutPlace.Function && second is LayoutPlace.Function ->
                first.index != second.index && table.functionRows[first.index] == table.functionRows[second.index]
            else -> false
        }

    fun swapped(
        first: LayoutPlace,
        second: LayoutPlace,
        table: CustomLayoutTables.BaseTable,
    ): CustomLayout {
        if (!canSwap(first, second, table)) return this
        // canSwap pairs a place only with one of its own kind.
        return when (first) {
            is LayoutPlace.Key -> copy(keys = keys.swappedAt(first.index, (second as LayoutPlace.Key).index))
            is LayoutPlace.Function -> copy(functionKeys = functionKeys.swappedAt(first.index, (second as LayoutPlace.Function).index))
        }
    }

    /** The key at [place] as the editor draws it; a removed character key has an empty label. */
    fun face(place: LayoutPlace): GridKey.Face =
        when (place) {
            is LayoutPlace.Key -> GridKey.Face.Character(keys[place.index].orEmpty())
            is LayoutPlace.Function -> GridKey.Face.Function(functionKeys[place.index])
        }

    /**
     * [spare] on a character place (a removed one too); the key it replaces returns to the tray, without
     * its long-press list. A key on the board is refused.
     */
    fun replaced(
        place: LayoutPlace,
        spare: String,
    ): CustomLayout {
        if (place !is LayoutPlace.Key || spare in keys) return this
        return copy(keys = keys.toMutableList().also { it[place.index] = spare }, callouts = calloutsWithout(place.index))
    }

    /** Whether the key at [place] can go to the tray: a character key, or the emoji key. */
    fun canRemove(place: LayoutPlace): Boolean =
        when (place) {
            is LayoutPlace.Key -> keys[place.index] != null
            is LayoutPlace.Function -> place == emojiPlace && hasEmojiKey
        }

    /** The layout with the key at [place] off the board; it returns to the spare tray, without its long-press list. */
    fun removed(place: LayoutPlace): CustomLayout {
        if (!canRemove(place)) return this
        return when (place) {
            is LayoutPlace.Key -> copy(keys = keys.toMutableList().also { it[place.index] = null }, callouts = calloutsWithout(place.index))
            is LayoutPlace.Function -> copy(hasEmojiKey = false)
        }
    }

    /** The emoji key back in its place. */
    fun restoreEmojiKey(): CustomLayout = copy(hasEmojiKey = true)

    /**
     * The key labelled [label] with [entries] as its long-press list: entries are trimmed, blanks and
     * repeats dropped, the rest capped at [MAX_CALLOUTS]. A list equal to [defaults] (the built-in one)
     * is not stored, so the key follows the built-in list again. An empty list leaves the key without
     * a long-press. The ↻ key never holds a list, nor is it an entry.
     */
    fun withCallouts(
        label: String,
        entries: List<String>,
        defaults: List<String>,
    ): CustomLayout {
        if (!takesCallouts(label)) return copy(callouts = callouts - label)
        val list =
            entries
                .map(String::trim)
                .filter { it.isNotEmpty() && it != CYCLE_KEY }
                .distinct()
                .take(MAX_CALLOUTS)
        return copy(callouts = if (list == defaults) callouts - label else callouts + (label to list))
    }

    private fun calloutsWithout(index: Int): Map<String, List<String>> = keys[index]?.let { callouts - it } ?: callouts

    /** The labels of [pool] not on the board. */
    fun spares(pool: List<String>): List<String> {
        val onBoard = keys.filterNotNullTo(HashSet())
        return pool.filterNot { it in onBoard }
    }

    fun toJson(): JSONObject =
        JSONObject().apply {
            put("id", id)
            put("name", name)
            put("base", base)
            put("script", script.inputMode)
            put("keys", JSONArray().apply { keys.forEach { put(it ?: JSONObject.NULL) } })
            put("functionKeys", JSONArray().apply { functionKeys.forEach { put(it.storageValue) } })
            put("hasEmojiKey", hasEmojiKey)
            put("callouts", JSONObject().apply { callouts.forEach { (label, entries) -> put(label, JSONArray(entries)) } })
            put("isUniversal", isUniversal)
        }

    companion object {
        /** The base of a TPS layout: the Phonetic Symbols table. */
        const val TPS_BASE = "tps"

        /** The most custom layouts a user can keep. iOS `UserLayoutStore.maxLayouts`. */
        const val MAX_CUSTOM_LAYOUTS = 10

        /** The most entries one key's long-press list holds: a universal `n` holds seven tones, both tone-9 marks and ⁿ. iOS `CustomLayout.maxCallouts`. */
        const val MAX_CALLOUTS = 9

        /**
         * The ↻ key a TPS layout can place: it turns the glyph before the caret into the next of its key's
         * ring ([CustomLayoutTables.cycleRings], engine `TpsCycle`). Never in a long-press list, kept out of
         * the TPS glyphs so the tray's long-press group never offers it. iOS `CustomLayout.cycleKey`.
         */
        const val CYCLE_KEY = "↻"

        /** Whether the key labelled [label] has a long-press list to edit: every key but ↻. iOS `CustomLayout.takesCallouts`. */
        fun takesCallouts(label: String): Boolean = label != CYCLE_KEY

        /**
         * Longest long-press entry a shared link may carry, in code points: the editor's longest
         * (`tsh`, `iau`, a tone-marked `o͘`) are three. iOS `CustomLayout.maxImportedCalloutScalars`.
         */
        const val MAX_IMPORTED_CALLOUT_CODE_POINTS = 3

        /** Longest name a shared link's layout keeps, in characters (grapheme clusters, as iOS counts). */
        const val MAX_IMPORTED_NAME_LENGTH = 40

        /**
         * Whether a shared link's long-press entry could have come from the editor: short, and with no
         * whitespace, control, format (bidi overrides, zero-width), private-use or unassigned code
         * points (a link is untrusted text). Mirrors iOS `CustomLayout.isImportableCallout`.
         */
        fun isImportableCallout(entry: String): Boolean = entry.codePointCount(0, entry.length) <= MAX_IMPORTED_CALLOUT_CODE_POINTS && entry.codePoints().noneMatch(::isHiddenOrUnassigned)

        /** A shared link's layout name without hidden characters (plain spaces stay), cut to [MAX_IMPORTED_NAME_LENGTH] characters. */
        fun importedName(name: String): String {
            val visible = buildString { name.codePoints().filter { it == ' '.code || !isHiddenOrUnassigned(it) }.forEach(::appendCodePoint) }
            val characters = BreakIterator.getCharacterInstance().apply { setText(visible) }
            val end = generateSequence { characters.next().takeIf { it != BreakIterator.DONE } }.take(MAX_IMPORTED_NAME_LENGTH).lastOrNull() ?: 0
            return visible.substring(0, end)
        }

        // Unicode White_Space is Java's whitespace plus the no-break spaces `isSpaceChar` adds.
        private fun isHiddenOrUnassigned(codePoint: Int): Boolean =
            when (Character.getType(codePoint).toByte()) {
                Character.CONTROL, Character.FORMAT, Character.PRIVATE_USE, Character.UNASSIGNED, Character.SURROGATE -> true
                else -> Character.isWhitespace(codePoint) || Character.isSpaceChar(codePoint)
            }

        /**
         * Decodes the stored list, dropping each record that fails to decode or that [tables] cannot
         * show ([CustomLayoutTables.isValid]); the others stay. A record saved before function keys
         * could move takes the base's order; one saved before the emoji key could go keeps it; one
         * saved before long-press lists could change has none of its own.
         */
        fun decodeList(
            json: String,
            tables: CustomLayoutTables,
        ): List<CustomLayout> {
            val array = runCatching { JSONArray(json) }.getOrNull() ?: return emptyList()
            return (0 until array.length()).mapNotNull { index ->
                runCatching { fromJson(array.getJSONObject(index), tables) }.getOrNull()?.takeIf(tables::isValid)
            }
        }

        fun encodeList(layouts: List<CustomLayout>): String = JSONArray().apply { layouts.forEach { put(it.toJson()) } }.toString()

        /**
         * The selected layout in [layouts] while its base is the stored layout: TPS entered through
         * the input mode suspends a romanization one until leaving TPS restores the base, and a TPS
         * one shows only while the layout is TPS.
         */
        fun active(
            layouts: List<CustomLayout>,
            selectedId: String,
            layoutType: String,
        ): CustomLayout? = layouts.firstOrNull { it.id == selectedId && it.base == layoutType }

        /** The active layout given both selection slots: the TPS one's while the layout is TPS, else the romanization one's. */
        fun active(
            layouts: List<CustomLayout>,
            romanizationId: String,
            tpsId: String,
            layoutType: String,
        ): CustomLayout? = active(layouts, if (layoutType == TPS_BASE) tpsId else romanizationId, layoutType)

        /**
         * [layout] when the letter keyboard of [inputMode] on [layoutType] shows it: never in English,
         * and a TPS layout exactly while TPS is live (the two prefs can briefly disagree, `PrefHelper.isTpsLayout`).
         * The one gate for the keyboard, its long-press lists and its hints. iOS `CustomLayoutService` TPS guard.
         */
        fun shown(
            layout: CustomLayout?,
            inputMode: String,
            layoutType: String,
        ): CustomLayout? = layout?.takeIf { inputMode != "english" && it.isTps == (inputMode == TPS_BASE || layoutType == TPS_BASE) }

        /**
         * [layouts] with [layout] in place of its saved version, or added right after the layout
         * with id [anchorId] (appended when null or absent); null when adding passes the cap.
         */
        fun upserted(
            layouts: List<CustomLayout>,
            layout: CustomLayout,
            anchorId: String? = null,
        ): List<CustomLayout>? {
            val index = layouts.indexOfFirst { it.id == layout.id }
            return when {
                index >= 0 -> layouts.toMutableList().also { it[index] = layout }
                layouts.size >= MAX_CUSTOM_LAYOUTS -> null
                else -> {
                    val anchor = layouts.indexOfFirst { it.id == anchorId }
                    layouts.toMutableList().also { it.add(if (anchor >= 0) anchor + 1 else it.size, layout) }
                }
            }
        }

        private fun <T> List<T>.swappedAt(
            first: Int,
            second: Int,
        ): List<T> = toMutableList().also { Collections.swap(it, first, second) }

        /**
         * One stored or shared record; null (or a thrown `JSONException` / `ClassCastException`) when a
         * field is missing or of the wrong type, as iOS `init(from:)` throws — except `isUniversal`,
         * which reads a malformed flag as the default like iOS. Fields are read with `get … as`, not
         * `getString` / `optJSONArray`, which on Android coerce or skip a wrong type.
         */
        internal fun fromJson(
            json: JSONObject,
            tables: CustomLayoutTables,
        ): CustomLayout? {
            val base = json.get("base") as String
            val script = LayoutScript.fromStorage(json.get("script") as String) ?: return null
            val keys = json.get("keys") as JSONArray
            val functionKeys = json.valueOrNull("functionKeys") as JSONArray?
            val callouts = json.valueOrNull("callouts") as JSONObject?
            return CustomLayout(
                id = json.get("id") as String,
                name = json.get("name") as String,
                base = base,
                script = script,
                keys = (0 until keys.length()).map { if (keys.isNull(it)) null else keys.get(it) as String },
                functionKeys =
                    if (functionKeys == null) {
                        tables.baseTable(base, script)?.functionKeys ?: return null
                    } else {
                        (0 until functionKeys.length()).map { FunctionKey.fromStorage(functionKeys.get(it) as String) ?: return null }
                    },
                hasEmojiKey = json.valueOrNull("hasEmojiKey") as Boolean? ?: true,
                callouts =
                    callouts?.keys()?.asSequence()?.associateWith { label ->
                        val entries = callouts.get(label) as JSONArray
                        (0 until entries.length()).map { entries.get(it) as String }
                    } ?: emptyMap(),
                // A TPS record is never universal, whatever it holds.
                isUniversal = base != TPS_BASE && (json.valueOrNull("isUniversal") as? Boolean ?: KeyboardLayoutOptions.sharesTableAcrossScripts(base)),
            )
        }

        // An absent or null field reads as null (the record's default), anything else as stored.
        private fun JSONObject.valueOrNull(name: String): Any? = if (isNull(name)) null else get(name)
    }
}
