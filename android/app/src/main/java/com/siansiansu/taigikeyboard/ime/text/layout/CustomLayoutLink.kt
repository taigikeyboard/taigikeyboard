// The share link of a custom layout. Mirrors iOS Layout/CustomLayoutLink.swift.

package com.siansiansu.taigikeyboard.ime.text.layout

import org.json.JSONObject
import java.nio.ByteBuffer
import java.util.Base64
import java.util.UUID

/**
 * `https://taigikeyboard.tw/layout/#v1.<payload>`, where the payload is the base64url (unpadded)
 * record JSON the store keeps ([CustomLayout.toJson]), without its `id`. The fragment never reaches a
 * server, so the link alone carries the layout. iOS reads and writes the same link
 * (`docs/architecture/custom-layouts-roadmap.md` § Sharing).
 */
object CustomLayoutLink {
    const val BASE = "https://taigikeyboard.tw/layout/"

    /** Names the payload format; a link with another version is refused, not guessed at. */
    const val VERSION_MARKER = "#v1."

    /** Longest text read for a link, in UTF-8 bytes; a real layout's link is far shorter. */
    const val MAX_LENGTH = 16384

    /** The link that carries [layout]. */
    fun url(layout: CustomLayout): String {
        val record = layout.toJson().apply { remove("id") }
        return BASE + VERSION_MARKER + Base64.getUrlEncoder().withoutPadding().encodeToString(record.toString().toByteArray(Charsets.UTF_8))
    }

    /**
     * The layout a pasted text's link carries, under a new id and cleaned ([CustomLayoutTables.imported]),
     * or null when the text holds no `v1` link to [BASE] or [tables] cannot show the record. The link
     * may sit inside other text (a chat message); its payload runs to the first character outside the
     * base64url alphabet, so a `-` or `_` right after the link spoils it.
     */
    fun layout(
        text: String,
        tables: CustomLayoutTables,
    ): CustomLayout? {
        // A UTF-16 length never exceeds the UTF-8 size, so the first check spares encoding a huge clipboard.
        if (text.length > MAX_LENGTH || text.toByteArray(Charsets.UTF_8).size > MAX_LENGTH) return null
        val marker = text.indexOf(BASE + VERSION_MARKER).takeIf { it >= 0 } ?: return null
        val payload = text.substring(marker + BASE.length + VERSION_MARKER.length).takeWhile(::isBase64UrlCharacter)
        // Decoded straight from the payload bytes, never re-serialised (iOS: a `-1e999` field would raise).
        return runCatching {
            val bytes = Base64.getUrlDecoder().decode(payload)
            // A strict UTF-8 decoder: malformed bytes throw instead of turning into U+FFFD.
            val json = Charsets.UTF_8
                .newDecoder()
                .decode(ByteBuffer.wrap(bytes))
                .toString()
            // The link's record has no id: the import gets a new one.
            CustomLayout.fromJson(JSONObject(json).put("id", UUID.randomUUID().toString()), tables)
        }.getOrNull()?.let(tables::imported)?.takeIf(tables::isValid)
    }

    private fun isBase64UrlCharacter(character: Char): Boolean = character in 'A'..'Z' || character in 'a'..'z' || character in '0'..'9' || character == '-' || character == '_'
}
