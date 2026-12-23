// Unit tests for the share link of a GoodTaigi custom layout (CustomLayoutLink, GoodTaigiCustomLayout.imported):
// the text both platforms write, and what an untrusted link may not carry. CustomLayoutLinkTest covers what
// the two kinds of link share. Mirrors iOS GoodTaigiLayoutLinkTests.

package com.siansiansu.taigikeyboard.ime.text.layout

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.Base64

class GoodTaigiLayoutLinkTest {
    private companion object {
        /**
         * The record GoodTaigiLayoutLinkTests.swift reads and writes too: two wheel slots and the first two
         * middle keys swapped, the emoji key removed.
         */
        const val RECORD =
            """{"name":"Mine","use":"poj","slots":{"ring":["-á","--ah"," ê","--á"," kā","--ê"," m̄ sī"," teh"," sī"]},""" +
                """"arrangement":{"keys":[0,2,1,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19],"hasEmojiKey":false}}"""

        val ring = listOf("-á", " ê", "--ah", "--á", " kā", "--ê", " m̄ sī", " teh", " sī")

        /** The engine's wheel (the engine does not load in a JVM test); each other bank's slots only differ. */
        fun defaults(bank: GoodTaigiSlotBank): List<String> = if (bank == GoodTaigiSlotBank.RING) ring else List(bank.slotCount) { "d$it" }

        val layout =
            GoodTaigiCustomLayout(
                "a",
                "Mine",
                LayoutUse.POJ,
                slots = mapOf(GoodTaigiSlotBank.RING to listOf(ring[0], ring[2], ring[1]) + ring.drop(3)),
                arrangement = GoodTaigiArrangement(listOf(0, 2, 1) + (3..19), hasEmojiKey = false),
            )

        /** A link built here, not by CustomLayoutLink, so the reader is checked against the format. */
        fun link(
            json: String,
            prefix: String = "taigi-goodtaigi:v1.",
        ): String = prefix + Base64.getUrlEncoder().withoutPadding().encodeToString(json.toByteArray())

        fun read(text: String): GoodTaigiCustomLayout? = CustomLayoutLink.goodTaigiLayout(text, ::defaults)
    }

    private fun assertSameButId(
        layout: GoodTaigiCustomLayout,
        imported: GoodTaigiCustomLayout?,
    ) {
        assertNotEquals(layout.id, imported!!.id)
        assertEquals(layout.copy(id = imported.id), imported)
    }

    @Test
    fun `the link writes the record iOS reads`() {
        val text = CustomLayoutLink.text(layout)
        assertTrue(text.startsWith("taigi-goodtaigi:v1."))
        val written = JSONObject(String(Base64.getUrlDecoder().decode(text.removePrefix("taigi-goodtaigi:v1."))))
        assertEquals(JSONObject(RECORD).toString(), written.toString())
    }

    @Test
    fun `the record iOS writes reads, inside other text too`() {
        assertSameButId(layout, read("看這个 ${link(RECORD)}\n多謝"))
    }

    @Test
    fun `an unchanged layout and every bank round-trip`() {
        val plain = GoodTaigiCustomLayout("a", "Plain", LayoutUse.UNIVERSAL)
        val slots = GoodTaigiSlotBank.entries.associateWith { bank -> defaults(bank).let { listOf(it[0], it[3], "", it[1]) + it.drop(4) } }
        for (original in listOf(plain, GoodTaigiCustomLayout("b", "Full", LayoutUse.TPS, slots))) {
            assertSameButId(original, read(CustomLayoutLink.text(original)))
        }
    }

    @Test
    fun `a link is read only as its own kind`() {
        val goodTaigi = CustomLayoutLink.text(layout)
        val regular = CustomLayoutLink.text(LayoutTestAssets.unchanged("qwerty", LayoutScript.TL))
        assertNull(CustomLayoutLink.layout(goodTaigi, LayoutTestAssets.tables))
        assertNull(read(regular))
        // The submission page and tools/layouts/apply_submission.py look for the regular prefix.
        assertFalse(CustomLayoutLink.PREFIX in goodTaigi)
    }

    @Test
    fun `an import keeps only what the editor could make`() {
        val json =
            RECORD
                .replace("""["-á","--ah"," ê"""", """["↻","https://x.example","↻"""")
                .replace(""""slots":{""", """"slots":{"unknown":["x"],""")
                .replace(""""name":"Mine"""", """"name":"A\u202Eb\nc ${"名".repeat(100)}"""")
        val imported = read(link(json))!!
        // trace: the centre and the typed text go back to the engine's " ê"; ↻ is on the editor's tray.
        assertEquals(listOf("-á", " ê", "↻") + ring.drop(3), imported.slots[GoodTaigiSlotBank.RING])
        assertEquals("Abc " + "名".repeat(CustomLayout.MAX_IMPORTED_NAME_LENGTH - 4), imported.name)
    }

    @Test
    fun `what cannot be shown is refused`() {
        val refused =
            listOf(
                link(RECORD, prefix = "taigi-goodtaigi:v2."),
                link(RECORD, prefix = "taigi-layout:v1."),
                link("[]"),
                // An incomplete bank.
                link(RECORD.replace(""","--ah"""", "")),
                // A key twice, then a function key in the middle.
                link(RECORD.replace("[0,2,1,", "[0,1,1,")),
                link(RECORD.replace("[0,2,1,", "[1,2,0,")),
                link(RECORD.replace("[0,2,1,", "[0,2,1e99,")),
                link(RECORD.replace(""""poj"""", """"english"""")),
                link(RECORD.replace(""""slots":""", """"old":""")),
                "a".repeat(CustomLayoutLink.MAX_LENGTH) + link(RECORD),
            )
        for (text in refused) assertNull(text, read(text))
    }

    @Test
    fun `nothing is imported while the engine names no defaults`() {
        assertNull(CustomLayoutLink.goodTaigiLayout(link(RECORD)) { emptyList() })
    }
}
