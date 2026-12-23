package com.siansiansu.taigikeyboard.ime.text.layout

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

// The stored GoodTaigi custom layout. Mirrors iOS GoodTaigiCustomLayoutTests.
class GoodTaigiCustomLayoutTest {
    private val defaults = List(18) { "$it" }
    private val layout = GoodTaigiCustomLayout("a", "Mine", LayoutUse.POJ)

    @Test
    fun `the record is the one iOS stores`() {
        // The same JSON as GoodTaigiCustomLayoutTests.swift.
        val ring = """["", " ê ", "", "", "", "", "", "", ""]"""
        val json =
            """[{"id":"0B0E7A5C-3B52-4C57-8B0B-0D9B5F0C5A11","name":"Mine","use":"poj","slots":{"ring":$ring}},""" +
                """{"id":"1B0E7A5C-3B52-4C57-8B0B-0D9B5F0C5A11","name":"Short","use":"tl","slots":{"quick":["a"]}}]"""
        val saved = GoodTaigiCustomLayout.decodeList(json)
        assertEquals("an incomplete bank drops its record", listOf("Mine"), saved.map { it.name })
        assertEquals(LayoutUse.POJ, saved.first().use)
        assertEquals(" ê ", saved.first().slots.getValue(GoodTaigiSlotBank.RING)[1])
        assertEquals(saved, GoodTaigiCustomLayout.decodeList(GoodTaigiCustomLayout.encodeList(saved)))
    }

    @Test
    fun `a bank back at the defaults is no longer customized`() {
        val edited = layout.with(GoodTaigiSlotBank.QUICK, defaults.reversed(), defaults)
        assertEquals(defaults.reversed(), edited.slots[GoodTaigiSlotBank.QUICK])
        assertEquals(layout, edited.with(GoodTaigiSlotBank.QUICK, defaults, defaults))
    }

    @Test
    fun `a new layout past the cap is refused, an edit is not`() {
        val full = List(GoodTaigiCustomLayout.MAX_LAYOUTS) { layout.copy(id = "$it") }
        assertNull(GoodTaigiCustomLayout.upserted(full, layout))
        assertEquals("New", GoodTaigiCustomLayout.upserted(full, layout.copy(id = "3", name = "New"))?.get(3)?.name)
    }

    @Test
    fun `a copy goes right after its original`() {
        val saved = listOf(layout, layout.copy(id = "b"))
        assertEquals(listOf("a", "c", "b"), GoodTaigiCustomLayout.upserted(saved, layout.copy(id = "c"), anchorId = "a")?.map { it.id })
    }

    @Test
    fun `a tone slot shows without its one prefix`() {
        assertEquals("a", GoodTaigiSlotBank.OPEN_TONES.label("@a"))
        assertEquals("#a", GoodTaigiSlotBank.OPEN_TONES.label("@#a"))
        assertEquals("@a", GoodTaigiSlotBank.QUICK.label("@a"))
    }
}
