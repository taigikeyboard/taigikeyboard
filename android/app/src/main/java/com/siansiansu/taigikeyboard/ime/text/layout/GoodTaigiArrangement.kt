package com.siansiansu.taigikeyboard.ime.text.layout

import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiPage
import com.siansiansu.taigikeyboard.ime.text.keyboard.EMOJI_KEY
import com.siansiansu.taigikeyboard.ime.text.keyboard.GOOD_TAIGI_COLUMNS
import com.siansiansu.taigikeyboard.ime.text.keyboard.GOOD_TAIGI_KEYS
import com.siansiansu.taigikeyboard.ime.text.keyboard.SCRIPT_KEY
import com.siansiansu.taigikeyboard.ime.text.keyboard.SPACE_KEY
import org.json.JSONArray
import org.json.JSONObject
import java.util.Collections

/**
 * Where each key of the GoodTaigi grid sits, and whether it has the emoji key. Keys move as in a regular
 * custom layout ([CustomLayout.canSwap]): character keys anywhere, function keys within their row, which
 * holds one in each outer column. iOS `GoodTaigiArrangement` stores the same record.
 */
data class GoodTaigiArrangement(
    /** The engine key at each place, both numbered row by row. */
    val keys: List<Int> = List(GOOD_TAIGI_KEYS) { it },
    val hasEmojiKey: Boolean = true,
) {
    /** Whether a decoded record can be shown: every key once, each where it can be moved to. */
    val isValid: Boolean
        get() =
            keys.sorted() == STANDARD_KEYS &&
                keys.withIndex().all { (place, key) -> isCharacter(place) == isCharacter(key) && (isCharacter(key) || row(place) == row(key)) }

    fun swapped(
        first: Int,
        second: Int,
    ): GoodTaigiArrangement {
        if (!canSwap(first, second)) return this
        return copy(keys = keys.toMutableList().also { Collections.swap(it, placeOf(first), placeOf(second)) })
    }

    fun placeOf(key: Int): Int = keys.indexOf(key)

    /**
     * The key that answers at grid position [i] of [page], null for the removed emoji key. The outer columns
     * trade places when docked [left]. The English and number pages have their own characters, which stay put.
     * 文/A means nothing in English, so the space key takes its place there.
     */
    fun keyAt(
        i: Int,
        left: Boolean,
        page: GoodTaigiPage,
    ): Int? {
        val place = if (left && !isCharacter(i)) row(i) * GOOD_TAIGI_COLUMNS + GOOD_TAIGI_COLUMNS - 1 - i % GOOD_TAIGI_COLUMNS else i
        val key = if (isCharacter(i) && page != GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI) place else keys[place]
        return when {
            key == EMOJI_KEY && !hasEmojiKey -> null
            key == SCRIPT_KEY && page == GoodTaigiPage.GOOD_TAIGI_PAGE_ENGLISH -> SPACE_KEY
            else -> key
        }
    }

    /** Whether the two places of the space key on the English page touch, and so show one tall key. */
    val joinsEnglishSpace: Boolean
        get() = placeOf(SCRIPT_KEY) + GOOD_TAIGI_COLUMNS == placeOf(SPACE_KEY)

    fun toJson(): JSONObject = JSONObject().put("keys", JSONArray(keys)).put("hasEmojiKey", hasEmojiKey)

    companion object {
        private val STANDARD_KEYS = List(GOOD_TAIGI_KEYS) { it }
        val STANDARD = GoodTaigiArrangement()

        fun canSwap(
            first: Int,
            second: Int,
        ): Boolean = first != second && isCharacter(first) == isCharacter(second) && (isCharacter(first) || row(first) == row(second))

        /** Throws when the record is incomplete or places a key where it cannot go. */
        fun fromJson(json: JSONObject): GoodTaigiArrangement {
            val keys = json.getJSONArray("keys")
            val arrangement = GoodTaigiArrangement(List(keys.length()) { keys.get(it) as Int }, json.get("hasEmojiKey") as Boolean)
            require(arrangement.isValid) { "keys out of place: ${arrangement.keys}" }
            return arrangement
        }

        /** The keys that type: those between the outer columns, which hold the function keys. */
        fun isCharacter(key: Int) = key % GOOD_TAIGI_COLUMNS in 1..GOOD_TAIGI_COLUMNS - 2

        fun row(key: Int) = key / GOOD_TAIGI_COLUMNS
    }
}
