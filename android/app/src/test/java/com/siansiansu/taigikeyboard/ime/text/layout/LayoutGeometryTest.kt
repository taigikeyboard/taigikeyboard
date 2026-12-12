// Pins tools/layouts/geometry/ — base-geometry.json and preview-fixture.json, the custom-layout
// geometry the website draws previews from (custom-layouts-roadmap.md § Layout store) — to the Android
// tables. Both files are generated here; iOS LayoutGeometryTests checks the iOS tables agree.

package com.siansiansu.taigikeyboard.ime.text.layout

import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets.function
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets.key
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets.tables
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets.unchanged
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.File

class LayoutGeometryTest {
    /** Every base table by its file key: `<base>/<script>` for the romanization bases, `tps` for the one TPS table. */
    private val baseTables: List<Triple<String, String, LayoutScript>> =
        KeyboardLayoutOptions.romanization.flatMap { option ->
            LayoutScript.entries.map { script -> Triple("${option.key}/${script.inputMode}", option.key, script) }
        } + Triple(CustomLayout.TPS_BASE, CustomLayout.TPS_BASE, LayoutScript.TL)

    /** One preview case: a record built by editing a fresh layout, as a user would. */
    private class Case(
        val name: String,
        val layout: CustomLayout,
        /** An old record, saved before function keys could move, has no `functionKeys` field. */
        val omitsFunctionKeys: Boolean = false,
    )

    private val cases: List<Case> by lazy {
        val qwertyTable = tables.baseTable("qwerty", LayoutScript.TL)!!
        val tpsTable = tables.baseTable(CustomLayout.TPS_BASE, LayoutScript.TL)!!
        val qwerty = unchanged("qwerty", LayoutScript.TL)
        val moe1 = unchanged("moe1", LayoutScript.TL)
        listOf(
            Case(
                "qwerty/tl: keys 0 and 1 swapped, key 2 removed, shift and backspace swapped",
                qwerty.swapped(key(0), key(1), qwertyTable).removed(key(2)).swapped(function(0), function(1), qwertyTable),
            ),
            // trace: keys 10–18 are the whole a…l row (CustomLayoutEditTest), so the row leaves the board.
            Case("qwerty/tl: the a-l row removed, emoji key removed", (10..18).fold(qwerty.removed(function(3))) { layout, index -> layout.removed(key(index)) }),
            Case("qwerty/poj: tsh replaces q", unchanged("qwerty", LayoutScript.POJ).replaced(key(0), "tsh")),
            Case("moe2/poj: old record without functionKeys", unchanged("moe2", LayoutScript.POJ), omitsFunctionKeys = true),
            Case("phahTaigi/tl: unchanged", unchanged("phahTaigi", LayoutScript.TL)),
            Case("moe1/tl: last key removed, emoji key removed", moe1.removed(key(moe1.keys.lastIndex)).removed(function(3))),
            Case(
                "tps: keys 0 and 1 swapped, ↻ replaces key 2, record says script poj",
                unchanged(CustomLayout.TPS_BASE, LayoutScript.TL).swapped(key(0), key(1), tpsTable).replaced(key(2), CustomLayout.CYCLE_KEY).copy(script = LayoutScript.POJ),
            ),
        )
    }

    @Test
    fun `base geometry matches the Android tables`() {
        val entries =
            baseTables.joinToString(",\n", "{\n", "\n}\n") { (fileKey, base, script) ->
                val table = tables.baseTable(base, script)!!
                val rows =
                    table.placeRows.map { row ->
                        row.map { place ->
                            when (place) {
                                is LayoutPlace.Key -> table.labels[place.index]
                                is LayoutPlace.Function -> functionCell(table.functionKeys[place.index])
                            }
                        }
                    }
                "  ${JSONObject.quote(fileKey)}: ${writeEntry(mapOf("digits" to table.digits, "rows" to rows))}"
            }
        assertCommitted("base-geometry.json", entries)
    }

    @Test
    fun `preview fixture matches the Android preview rows`() {
        val entries =
            cases.joinToString(",\n", "[\n", "\n]\n") { case ->
                val record = record(case.layout, case.omitsFunctionKeys)
                // The record goes through the share-code reader (CustomLayoutLink.layout): decode, then clean.
                val layout = tables.imported(CustomLayout.fromJson(JSONObject(writeValue(record)).put("id", "fixture"), tables)!!)
                assertTrue(case.name, tables.isValid(layout))
                val rows =
                    tables.previewRows(layout).map { row ->
                        row.map { key ->
                            when (val face = key.face) {
                                is GridKey.Face.Character -> face.label
                                is GridKey.Face.Function -> functionCell(face.key)
                            }
                        }
                    }
                "  ${writeEntry(mapOf("case" to case.name, "record" to record, "rows" to rows))}"
            }
        assertCommitted("preview-fixture.json", entries)
    }

    private fun functionCell(key: FunctionKey) = mapOf("function" to key.storageValue)

    /**
     * The share payload's record: [CustomLayout.toJson] without `id`, fields in [RECORD_FIELDS] order, named
     * after its base. Fails when `toJson` gains or loses a field, so the fixture keeps up with the record.
     */
    private fun record(
        layout: CustomLayout,
        omitsFunctionKeys: Boolean,
    ): Map<String, Any?> {
        val json = layout.toJson().apply { remove("id") }
        val fields = json.keys().asSequence().associateWith { plain(json.get(it)) }
        assertEquals(RECORD_FIELDS.toSet(), fields.keys)
        return RECORD_FIELDS
            .filterNot { omitsFunctionKeys && it == "functionKeys" }
            .associateWith { field -> if (field == "name") layout.base else fields[field] }
    }

    /** [value] from org.json as Kotlin lists, maps and null (the compile classpath's org.json has no `toMap`). */
    private fun plain(value: Any?): Any? =
        when (value) {
            JSONObject.NULL -> null
            is JSONArray -> (0 until value.length()).map { plain(value.get(it)) }
            is JSONObject -> value.keys().asSequence().associateWith { plain(value.get(it)) }
            else -> value
        }

    /**
     * Fails when tools/layouts/geometry/[name] differs from [generated], after writing [generated] under
     * build/layout-geometry/ for the maintainer to copy in when the table change is intended.
     */
    private fun assertCommitted(
        name: String,
        generated: String,
    ) {
        val committed = File("../../tools/layouts/geometry/$name")
        if (committed.takeIf { it.exists() }?.readText() == generated) return
        val written = File("build/layout-geometry/$name").apply { parentFile.mkdirs() }
        written.writeText(generated)
        fail(
            "tools/layouts/geometry/$name differs from the Android tables. If the table change is intended, run " +
                "`cp android/app/${written.path} tools/layouts/geometry/$name`, then run iOS LayoutGeometryTests.",
        )
    }

    // A small writer instead of JSONObject.toString(): fixed key order and one row per line keep the
    // committed files stable and readable in a diff.

    /** One file entry, a field per line; a list of lists (rows) gets a line per row. */
    private fun writeEntry(entry: Map<String, Any?>): String =
        entry.entries.joinToString(",\n", "{\n", "\n  }") { (key, value) ->
            val text =
                if (value is List<*> && value.firstOrNull() is List<*>) {
                    value.joinToString(",\n", "[\n", "\n    ]") { "      ${writeValue(it)}" }
                } else {
                    writeValue(value)
                }
            "    ${JSONObject.quote(key)}: $text"
        }

    private fun writeValue(value: Any?): String =
        when (value) {
            null -> "null"
            is String -> JSONObject.quote(value)
            is Boolean -> value.toString()
            is Map<*, *> -> value.entries.joinToString(", ", "{", "}") { (key, item) -> "${JSONObject.quote(key as String)}: ${writeValue(item)}" }
            is List<*> -> value.joinToString(", ", "[", "]") { writeValue(it) }
            else -> error("unexpected JSON value $value")
        }

    private companion object {
        /** The record's fields in the order the fixture writes them. */
        val RECORD_FIELDS = listOf("base", "script", "name", "keys", "functionKeys", "hasEmojiKey", "isUniversal", "callouts")
    }
}
