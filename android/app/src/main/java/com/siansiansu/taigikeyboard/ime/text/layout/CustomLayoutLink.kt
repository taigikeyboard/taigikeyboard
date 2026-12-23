// The share text of a custom layout. Mirrors iOS Layout/CustomLayoutLink.swift.

package com.siansiansu.taigikeyboard.ime.text.layout

import org.json.JSONObject
import java.nio.ByteBuffer
import java.util.Base64
import java.util.UUID

/**
 * `taigi-layout:v1.<payload>`, or `taigi-goodtaigi:v1.<payload>` for a GoodTaigi layout, where the payload
 * is the base64url (unpadded) record JSON the store keeps ([CustomLayout.toJson],
 * [GoodTaigiCustomLayout.toJson]), without its `id`. Not a web address: the text
 * alone carries the layout and is pasted into the app. iOS reads and writes the same text
 * (`docs/architecture/custom-layouts-roadmap.md` § Sharing).
 */
object CustomLayoutLink {
    const val PREFIX = "taigi-layout:"

    /** Never one that contains [PREFIX]: the submission page and older apps would take the link for a regular layout's. */
    const val GOOD_TAIGI_PREFIX = "taigi-goodtaigi:"

    /** Names the payload format; a text with another version is refused, not guessed at. */
    const val VERSION_MARKER = "v1."

    /** Longest text read for a link, in UTF-8 bytes; a real layout's link is far shorter. */
    const val MAX_LENGTH = 16384

    /** The share text that carries [layout]. */
    fun text(layout: CustomLayout): String = text(layout.toJson(), PREFIX)

    fun text(layout: GoodTaigiCustomLayout): String = text(layout.toJson(), GOOD_TAIGI_PREFIX)

    private fun text(
        record: JSONObject,
        prefix: String,
    ): String {
        record.remove("id")
        return prefix + VERSION_MARKER + Base64.getUrlEncoder().withoutPadding().encodeToString(record.toString().toByteArray(Charsets.UTF_8))
    }

    /**
     * The layout a pasted text's link carries, under a new id and cleaned ([CustomLayoutTables.imported]),
     * or null when the text holds no [PREFIX] + `v1.` link or [tables] cannot show the record.
     */
    fun layout(
        text: String,
        tables: CustomLayoutTables,
    ): CustomLayout? = record(text, PREFIX) { CustomLayout.fromJson(it, tables) }?.let(tables::imported)?.takeIf(tables::isValid)

    /**
     * [layout] for a [GOOD_TAIGI_PREFIX] link ([GoodTaigiCustomLayout.imported]). Also null while the engine
     * names no [defaults], since nothing can check the link's slots then.
     */
    fun goodTaigiLayout(
        text: String,
        defaults: (GoodTaigiSlotBank) -> List<String>,
    ): GoodTaigiCustomLayout? =
        record(text, GOOD_TAIGI_PREFIX, GoodTaigiCustomLayout::fromJson)
            ?.takeIf { GoodTaigiSlotBank.hasDefaults(defaults) }
            ?.imported(defaults)

    /**
     * The record behind [prefix] + `v1.` in [text], read by [decode]; null when there is none or it does not
     * decode. The link may sit inside other text (a chat message); its payload runs to the first character
     * outside the base64url alphabet, so a `-` or `_` right after the link spoils it.
     */
    private fun <T> record(
        text: String,
        prefix: String,
        decode: (JSONObject) -> T,
    ): T? {
        // A UTF-16 length never exceeds the UTF-8 size, so the first check spares encoding a huge paste.
        if (text.length > MAX_LENGTH || text.toByteArray(Charsets.UTF_8).size > MAX_LENGTH) return null
        val marker = text.indexOf(prefix + VERSION_MARKER).takeIf { it >= 0 } ?: return null
        val payload = text.substring(marker + prefix.length + VERSION_MARKER.length).takeWhile(::isBase64UrlCharacter)
        // Decoded straight from the payload bytes, never re-serialised (iOS: a `-1e999` field would raise).
        return runCatching {
            val bytes = Base64.getUrlDecoder().decode(payload)
            // A strict UTF-8 decoder: malformed bytes throw instead of turning into U+FFFD.
            val json = Charsets.UTF_8
                .newDecoder()
                .decode(ByteBuffer.wrap(bytes))
                .toString()
            // The link's record has no id: the import gets a new one.
            decode(JSONObject(json).put("id", UUID.randomUUID().toString()))
        }.getOrNull()
    }

    private fun isBase64UrlCharacter(character: Char): Boolean = character in 'A'..'Z' || character in 'a'..'z' || character in '0'..'9' || character == '-' || character == '_'
}
