// Pins the publish guard for worker-side candidate fetches: a result is dropped when the
// manager instance or its state token (raw buffer + input-context generation) moved underneath it.

package com.siansiansu.taigikeyboard.ime.text

import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.ComposingTransition
import com.siansiansu.taigikeyboard.ime.text.composing.composingManagerForTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Proxy

class FetchContextTest {
    private fun manager() = composingManagerForTest()

    private fun stubIc(): InputConnection =
        Proxy.newProxyInstance(
            InputConnection::class.java.classLoader,
            arrayOf(InputConnection::class.java),
        ) { _, method, _ ->
            when (method.returnType) {
                Boolean::class.javaPrimitiveType -> true
                Int::class.javaPrimitiveType -> 0
                else -> null
            }
        } as InputConnection

    @Test
    fun stateToken_isStableWhileNothingChanges() {
        val manager = manager()
        // trace: not composing → rawInput null; generation is the process-wide counter.
        assertEquals(manager.stateToken(), manager.stateToken())
    }

    @Test
    fun stateToken_changesAfterGenerationBump() {
        val manager = manager()
        val before = manager.stateToken()
        manager.bumpGeneration()
        assertNotEquals(before, manager.stateToken())
    }

    @Test
    fun isCurrent_sameManagerSameToken_isTrue() {
        val manager = manager()
        assertTrue(FetchContext(manager, manager.stateToken()).isCurrent(manager))
    }

    @Test
    fun isCurrent_afterGenerationBump_isFalse() {
        val manager = manager()
        val context = FetchContext(manager, manager.stateToken())
        // Field switch while the fetch was in flight: same buffer text, new input context.
        manager.bumpGeneration()
        assertFalse(context.isCurrent(manager))
    }

    @Test
    fun isCurrent_differentManagerInstance_isFalse() {
        val manager = manager()
        val context = FetchContext(manager, manager.stateToken())
        // Keyboard-mode swap replaced the manager between capture and publish.
        assertFalse(context.isCurrent(manager()))
    }

    @Test
    fun isCurrent_managerGone_isFalse() {
        val manager = manager()
        assertFalse(FetchContext(manager, manager.stateToken()).isCurrent(null))
    }

    @Test
    fun stateToken_distinguishesDisplayCaretChanges() {
        val manager = manager()
        val ic = stubIc()
        manager.applyTransition(
            ComposingTransition(
                rawInput = "guabeh",
                displayText = "guabeh",
                effects = emptyList(),
                isComposing = true,
                caretUtf16 = 6,
                rawCaretBytes = 6,
            ),
            ic,
        )
        val atEnd = manager.stateToken()
        manager.applyTransition(
            ComposingTransition(
                rawInput = "guabeh",
                displayText = "guabeh",
                effects = emptyList(),
                isComposing = true,
                caretUtf16 = 3,
                rawCaretBytes = 3,
            ),
            ic,
        )
        assertNotEquals(atEnd, manager.stateToken())
    }

    @Test
    fun stateToken_distinguishesRawCaretWhenDisplayCaretAliases() {
        // Hidden tone digit: `ka2|` and `ka|2` both render `"ká"` with caretUtf16 == 2.
        val manager = manager()
        val ic = stubIc()
        manager.applyTransition(
            ComposingTransition(
                rawInput = "ka2",
                displayText = "ká",
                effects = emptyList(),
                isComposing = true,
                caretUtf16 = 2,
                rawCaretBytes = 3,
            ),
            ic,
        )
        val afterTone = manager.stateToken()
        manager.applyTransition(
            ComposingTransition(
                rawInput = "ka2",
                displayText = "ká",
                effects = emptyList(),
                isComposing = true,
                caretUtf16 = 2,
                rawCaretBytes = 2,
            ),
            ic,
        )
        assertNotEquals(afterTone, manager.stateToken())
    }

    @Test
    fun stateToken_distinguishesDisplayTextForAllNailedEmptyRaw() {
        val manager = manager()
        val ic = stubIc()
        manager.applyTransition(
            ComposingTransition(
                rawInput = "",
                displayText = "我",
                effects = emptyList(),
                isComposing = true,
                caretUtf16 = 1,
                rawCaretBytes = 0,
            ),
            ic,
        )
        val first = manager.stateToken()
        assertEquals("", FetchContext(manager, first).rawInput)

        manager.applyTransition(
            ComposingTransition(
                rawInput = "",
                displayText = "外",
                effects = emptyList(),
                isComposing = true,
                caretUtf16 = 1,
                rawCaretBytes = 0,
            ),
            ic,
        )
        assertNotEquals(first, manager.stateToken())
    }

    @Test
    fun fetchContext_rawInputIsNullWhenIdleAndEmptyStringWhenAllNailed() {
        val manager = manager()
        assertNull(FetchContext(manager, manager.stateToken()).rawInput)

        manager.applyTransition(
            ComposingTransition(
                rawInput = "",
                displayText = "我",
                effects = emptyList(),
                isComposing = true,
                caretUtf16 = 1,
                rawCaretBytes = 0,
            ),
            stubIc(),
        )
        assertEquals("", FetchContext(manager, manager.stateToken()).rawInput)
    }
}
