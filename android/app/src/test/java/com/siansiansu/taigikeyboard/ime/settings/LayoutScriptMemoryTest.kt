// Unit tests for the per-script layout memory. Mirrors iOS CustomLayoutTests § Per-script memory.

package com.siansiansu.taigikeyboard.ime.settings

import com.siansiansu.taigikeyboard.ime.text.layout.LayoutScript
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutTestAssets
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class LayoutScriptMemoryTest {
    private val tlLayout = LayoutTestAssets.unchanged("moe1", LayoutScript.TL, id = "tl")
    private val pojLayout = LayoutTestAssets.unchanged("moe2", LayoutScript.POJ, id = "poj")
    private val sharedLayout = LayoutTestAssets.unchanged("phahTaigi", LayoutScript.TL, id = "shared")
    private val universalLayout = LayoutTestAssets.unchanged("moe1", LayoutScript.TL, id = "universal").copy(isUniversal = true)
    private val tlOnSharedBase = LayoutTestAssets.unchanged("phahTaigi", LayoutScript.TL, id = "tlShared").copy(isUniversal = false)
    private val layouts = listOf(tlLayout, pojLayout, sharedLayout, universalLayout, tlOnSharedBase)

    private fun shown(
        script: LayoutScript,
        remembered: LayoutSelection?,
        live: LayoutSelection = LayoutSelection("qwerty", ""),
    ) = LayoutScriptMemory.selection(script, remembered, live, layouts)

    @Test
    fun `a script without memory shows the live base, and its custom layout when it fits`() {
        assertEquals(LayoutSelection("moe1", ""), shown(LayoutScript.POJ, null, LayoutSelection("moe1", "tl")))
        assertEquals(LayoutSelection("phahTaigi", ""), shown(LayoutScript.POJ, null, LayoutSelection("phahTaigi", "tlShared")))
        for (live in listOf(LayoutSelection("phahTaigi", "shared"), LayoutSelection("moe1", "universal"))) {
            assertEquals(live, shown(LayoutScript.POJ, null, live))
        }
    }

    @Test
    fun `a remembered layout deleted or of the other script is dropped to its base`() {
        assertEquals(LayoutSelection("moe2", "poj"), shown(LayoutScript.POJ, LayoutSelection("moe2", "poj")))
        assertEquals(LayoutSelection("moe1", ""), shown(LayoutScript.TL, LayoutSelection("moe1", "gone")))
        assertEquals(LayoutSelection("moe1", ""), shown(LayoutScript.POJ, LayoutSelection("moe1", "tl")))
    }

    @Test
    fun `selection storage round-trips and rejects unknown bases`() {
        assertEquals(LayoutSelection("moe2", ""), LayoutSelection.fromStorage("moe2"))
        assertEquals(LayoutSelection("moe2", "x"), LayoutSelection.fromStorage("moe2|x"))
        assertEquals("qwerty|x", LayoutSelection("qwerty", "x").storage)
        assertNull(LayoutSelection.fromStorage(""))
        assertNull(LayoutSelection.fromStorage("tps"))
        assertNull(LayoutSelection.fromStorage("a|b|c"))
    }
}
