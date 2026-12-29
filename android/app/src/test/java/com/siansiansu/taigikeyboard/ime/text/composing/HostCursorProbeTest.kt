package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.HostCursorContext
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Proxy

/**
 * Pure-JVM tests for [probeHostCursorContext] (including Compose pre-mutation
 * composing-display reads, supplementary-plane Hanji, and decomposed POJ marks)
 * and [charAfterSuppressesTrailingSpace].
 */
class HostCursorProbeTest {
    private fun fakeIc(
        before: String?,
        after: String? = "",
        selected: String? = null,
    ): Pair<InputConnection, MutableList<Pair<String, Int>>> {
        val calls = mutableListOf<Pair<String, Int>>()
        val ic =
            Proxy.newProxyInstance(
                InputConnection::class.java.classLoader,
                arrayOf(InputConnection::class.java),
            ) { _, method, args ->
                when (method.name) {
                    "getSelectedText" -> selected
                    "getTextBeforeCursor" -> {
                        val n = args!![0] as Int
                        calls += "before" to n
                        before?.takeLast(n)
                    }
                    "getTextAfterCursor" -> {
                        val n = args!![0] as Int
                        calls += "after" to n
                        after?.take(n)
                    }
                    else -> null
                }
            } as InputConnection
        return ic to calls
    }

    @Test
    fun probe_handlesEmptySpaceNbspSupplementaryHanjiAndCombiningMarks() {
        assertEquals(
            HostCursorContext.available(caretMatchesArm = false, charBefore = "", charAfter = ""),
            probeHostCursorContext(fakeIc(before = "", after = "").first, "", caretMatchesArm = false),
        )
        assertEquals(
            HostCursorContext.available(caretMatchesArm = true, charBefore = " ", charAfter = "\u00A0"),
            probeHostCursorContext(fakeIc(before = "guá ", after = "\u00A0x").first, "", caretMatchesArm = true),
        )
        assertEquals(
            HostCursorContext.available(caretMatchesArm = true, charBefore = "\u00A0", charAfter = ""),
            probeHostCursorContext(fakeIc(before = "guá\u00A0", after = "").first, "", caretMatchesArm = true),
        )
        // Supplementary-plane Hanji U+2334D ("𣍐") is 2 UTF-16 code units.
        assertEquals(
            HostCursorContext.available(caretMatchesArm = false, charBefore = "𣍐", charAfter = "𣍐"),
            probeHostCursorContext(fakeIc(before = "我𣍐", after = "𣍐你").first, "", caretMatchesArm = false),
        )
        // Decomposed POJ letter + combining dot right above (U+0358).
        assertEquals(
            HostCursorContext.available(caretMatchesArm = false, charBefore = "o\u0358", charAfter = "。"),
            probeHostCursorContext(fakeIc(before = "to\u0358", after = "。rest").first, "", caretMatchesArm = false),
        )
    }

    @Test
    fun probe_returnsUnavailableOnSelectionNullContextOrDriftedPreedit() {
        assertEquals(
            HostCursorContext.SELECTION,
            probeHostCursorContext(fakeIc(before = "guá ", selected = "x").first, "", caretMatchesArm = true),
        )
        assertEquals(
            HostCursorContext.UNAVAILABLE,
            probeHostCursorContext(fakeIc(before = null).first, "", caretMatchesArm = true),
        )
        assertEquals(
            HostCursorContext.UNAVAILABLE,
            probeHostCursorContext(fakeIc(before = "我 g").first, composingDisplay = "gua", caretMatchesArm = true),
        )
    }

    @Test
    fun probe_composingReadRequestsDisplayLengthPlusWindowAndStripsDisplay() {
        val (ic, calls) = fakeIc(before = "我𣍐gua", after = ", next")
        val ctx = probeHostCursorContext(ic, composingDisplay = "gua", caretMatchesArm = true)
        assertEquals(
            HostCursorContext.available(caretMatchesArm = true, charBefore = "𣍐", charAfter = ","),
            ctx,
        )
        assertEquals("before" to ("gua".length + 8), calls.first())
    }

    @Test
    fun probe_withMidPreeditCaret_stripsPrefixAndSuffixAndFailsOnDrift() {
        assertEquals(
            HostCursorContext.available(caretMatchesArm = true, charBefore = " ", charAfter = ","),
            probeHostCursorContext(
                fakeIc(before = "我 g", after = "ua, next").first,
                composingDisplay = "gua",
                caretMatchesArm = true,
                composingCaretUtf16 = 1,
            ),
        )
        assertEquals(
            HostCursorContext.available(caretMatchesArm = false, charBefore = "我", charAfter = " "),
            probeHostCursorContext(
                fakeIc(before = "我g", after = "ua next").first,
                composingDisplay = "gua",
                caretMatchesArm = false,
                composingCaretUtf16 = 1,
            ),
        )
        assertEquals(
            HostCursorContext.UNAVAILABLE,
            probeHostCursorContext(
                fakeIc(before = "我 g", after = "xx").first,
                composingDisplay = "gua",
                caretMatchesArm = true,
                composingCaretUtf16 = 1,
            ),
        )
    }

    @Test
    fun charAfterSuppressesTrailingSpace_matchesEngineWhitespaceAndLineBreakRules() {
        val attaching = setOf(",", "，", "。", "？")
        val stubPunct: (String) -> Boolean = { it in attaching }
        for (after in listOf(" ", "\u00A0", "\t", "\u3000", ",", "，", "。", "？", "〉", "》", "’", "”", "\"")) {
            assertTrue("expected suppress for '$after'", charAfterSuppressesTrailingSpace(after, stubPunct))
        }
        for (after in listOf("", "(", "《", "“", "a", "\n", "\r", "\u000B", "\u000C", "\u0085", "\u2028", "\u2029")) {
            assertFalse("expected no suppress for '$after'", charAfterSuppressesTrailingSpace(after, stubPunct))
        }
    }

    @Test
    fun probe_promotesOwnNbspOnlyWhenArmedAndRequested() {
        assertEquals(
            HostCursorContext.available(caretMatchesArm = true, charBefore = "\u00A0", charAfter = ""),
            probeHostCursorContext(fakeIc(before = "guá\u00A0").first, "", caretMatchesArm = true),
        )
        assertEquals(
            HostCursorContext.available(caretMatchesArm = true, charBefore = " ", charAfter = ""),
            probeHostCursorContext(
                fakeIc(before = "guá\u00A0").first,
                "",
                caretMatchesArm = true,
                promoteOwnNbsp = true,
            ),
        )
        assertEquals(
            HostCursorContext.available(caretMatchesArm = false, charBefore = "\u00A0", charAfter = ""),
            probeHostCursorContext(
                fakeIc(before = "guá\u00A0").first,
                "",
                caretMatchesArm = false,
                promoteOwnNbsp = true,
            ),
        )
        assertEquals(
            HostCursorContext.available(caretMatchesArm = true, charBefore = " ", charAfter = ""),
            probeHostCursorContext(
                fakeIc(before = "guá\u00A0--ah").first,
                composingDisplay = "--ah",
                caretMatchesArm = true,
                promoteOwnNbsp = true,
            ),
        )
    }
}
