// Unit tests for the CustomLayoutSelection write plans. Picking a layout: LayoutPicksTest.

package com.siansiansu.taigikeyboard.ime.settings

import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CustomLayoutSelectionTest {
    private val layoutA = LayoutTestAssets.unchanged("moe1", LayoutScript.TL, id = "a")
    private val layoutB = LayoutTestAssets.unchanged("moe1", LayoutScript.POJ, id = "b")

    @Test
    fun `saving writes the list, refusing past the cap`() {
        val edited = layoutA.copy(name = "Edited")
        val writes = CustomLayoutSelection.forSave(listOf(layoutA, layoutB), edited)!!
        assertEquals(CustomLayout.encodeList(listOf(edited, layoutB)), writes[PreferenceKeys.USER_LAYOUTS])

        val full = (1..CustomLayout.MAX_CUSTOM_LAYOUTS).map { layoutA.copy(id = "$it") }
        assertNull(CustomLayoutSelection.forSave(full, layoutB))
    }

    @Test
    fun `deleting the selected layout clears the selection and keeps the base`() {
        val writes = CustomLayoutSelection.forDelete(listOf(layoutA, layoutB), id = "a", selectedId = "a", tpsId = "")
        assertEquals(CustomLayout.encodeList(listOf(layoutB)), writes[PreferenceKeys.USER_LAYOUTS])
        assertEquals("", writes[PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID])
        assertFalse(writes.containsKey(PreferenceKeys.KEYBOARD_LAYOUT_TYPE))

        assertFalse(CustomLayoutSelection.forDelete(listOf(layoutA, layoutB), id = "b", selectedId = "a", tpsId = "").containsKey(PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID))
    }

    @Test
    fun `duplicating adds a renamed copy right after the original and leaves the selection alone`() {
        val writes = CustomLayoutSelection.forDuplicate(listOf(layoutA, layoutB), layoutA, name = "Copy")!!
        val saved = CustomLayout.decodeList(writes[PreferenceKeys.USER_LAYOUTS] as String, LayoutTestAssets.tables)
        assertEquals(listOf("a", saved[1].id, "b"), saved.map { it.id })
        assertNotEquals("a", saved[1].id)
        assertEquals(layoutA.copy(id = saved[1].id, name = "Copy"), saved[1])
        assertEquals(setOf(PreferenceKeys.USER_LAYOUTS), writes.keys)

        val full = (1..CustomLayout.MAX_CUSTOM_LAYOUTS).map { layoutA.copy(id = "$it") }
        assertNull(CustomLayoutSelection.forDuplicate(full, full.first(), name = "Copy"))
    }

    @Test
    fun `importing adds the layout at the end and leaves the selection alone`() {
        val imported = LayoutTestAssets.unchanged("qwerty", LayoutScript.TL, id = "new")
        val writes = CustomLayoutSelection.forImport(listOf(layoutA, layoutB), imported)!!
        val saved = CustomLayout.decodeList(writes[PreferenceKeys.USER_LAYOUTS] as String, LayoutTestAssets.tables)
        assertEquals(listOf(layoutA, layoutB, imported), saved)
        assertEquals(setOf(PreferenceKeys.USER_LAYOUTS), writes.keys)

        val full = (1..CustomLayout.MAX_CUSTOM_LAYOUTS).map { layoutA.copy(id = "$it") }
        assertNull(CustomLayoutSelection.forImport(full, imported))
    }

    private val tpsLayout = LayoutTestAssets.unchanged("tps", LayoutScript.TL, id = "t")

    @Test
    fun `deleting the selected TPS layout clears only its slot`() {
        val writes = CustomLayoutSelection.forDelete(listOf(layoutA, tpsLayout), id = "t", selectedId = "a", tpsId = "t")
        assertEquals("", writes[PreferenceKeys.TPS_CUSTOM_LAYOUT_ID])
        assertFalse(writes.containsKey(PreferenceKeys.SELECTED_CUSTOM_LAYOUT_ID))
    }
}
