// Pins INVARIANT_COMPOSING_CARET_SCOPED_CANDIDATES on Android:
// engine-synced caret mirroring (including hidden tone-digit disambiguation),
// un-nail NextWordDecided routing, reset on end/bumpGeneration, and batched
// caret-drag refresh.

package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.ComposingTransition
import com.siansiansu.taigikeyboard.engine.ComposingTransition.Effect
import com.siansiansu.taigikeyboard.engine.NextWordDecideResult
import com.siansiansu.taigikeyboard.ime.text.candidates.isStaleCandidateTap
import com.siansiansu.taigikeyboard.ime.text.keyboard.applyCaretDragSteps
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Proxy

class ComposingManagerCaretTest {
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

    private fun testManager(nextWordRouter: (NextWordDecideResult) -> Unit = {}): ComposingManager =
        ComposingManager(
            settingsProvider = UnusedSettingsProvider,
            delegate = DefaultComposingDelegate,
            nextWordRouter = nextWordRouter,
        )

    @Test
    fun invariant_composing_caret_scoped_candidates_mirrorsCaretAndHiddenToneDigit() {
        val manager = testManager()
        val ic = stubIc()

        // `ka2|` -> display `"ká"`, display caret 2, raw caret 3 (at end).
        manager.applyTransition(
            ComposingTransition(
                rawInput = "ka2",
                displayText = "ká",
                effects = listOf(Effect.UpdatePreedit(display = "ká", caret = 2), Effect.RefreshCandidates),
                isComposing = true,
                caretUtf16 = 2,
                rawCaretBytes = 3,
            ),
            ic,
        )
        assertEquals(2, manager.composingCaretUtf16)
        assertEquals(3, manager.rawCaretBytes)
        assertTrue(manager.isCaretAtEnd)

        // `ka|2` -> display `"ká"`, display caret STILL 2, raw caret 2 (not at end).
        manager.applyTransition(
            ComposingTransition(
                rawInput = "ka2",
                displayText = "ká",
                effects = listOf(Effect.UpdatePreedit(display = "ká", caret = 2), Effect.RefreshCandidates),
                isComposing = true,
                caretUtf16 = 2,
                rawCaretBytes = 2,
            ),
            ic,
        )
        assertEquals(2, manager.composingCaretUtf16)
        assertEquals(2, manager.rawCaretBytes)
        assertFalse(manager.isCaretAtEnd)

        // Ending composition clears both caret offsets.
        manager.applyTransition(ComposingTransition.NOOP, ic)
        assertEquals(0, manager.composingCaretUtf16)
        assertEquals(0, manager.rawCaretBytes)
    }

    @Test
    fun invariant_composing_caret_scoped_candidates_routesNextWordDecidedOnUnnailAndResetsOnBump() {
        val routed = mutableListOf<NextWordDecideResult>()
        val manager = testManager(nextWordRouter = { routed.add(it) })
        val ic = stubIc()
        val decision = NextWordDecideResult(effects = emptyList(), predictionsVisible = false)

        manager.applyTransition(
            ComposingTransition(
                rawInput = "guabeh",
                displayText = "guabeh",
                effects = listOf(
                    Effect.NextWordDecided(decision),
                    Effect.UpdatePreedit(display = "guabeh", caret = 3),
                    Effect.RefreshCandidates,
                ),
                isComposing = true,
                caretUtf16 = 3,
                rawCaretBytes = 3,
            ),
            ic,
        )
        assertEquals(listOf(decision), routed)
        assertEquals(3, manager.rawCaretBytes)
        assertFalse(manager.isCaretAtEnd)

        manager.bumpGeneration()
        assertEquals(0, manager.composingCaretUtf16)
        assertEquals(0, manager.rawCaretBytes)
    }

    @Test
    fun invariant_composing_caret_scoped_candidates_dragBatchesRefreshOncePerFrame() {
        val steps = mutableListOf<Boolean>()
        var refreshes = 0
        applyCaretDragSteps(
            delta = -3,
            moveStep = { right ->
                steps.add(right)
                steps.size <= 2
            },
            requestRefresh = { refreshes += 1 },
        )
        assertEquals(listOf(false, false, false), steps)
        assertEquals(1, refreshes)

        var noopRefreshes = 0
        applyCaretDragSteps(
            delta = 2,
            moveStep = { false },
            requestRefresh = { noopRefreshes += 1 },
        )
        assertEquals(0, noopRefreshes)

        var zeroDeltaRefreshes = 0
        applyCaretDragSteps(
            delta = 0,
            moveStep = { error("must not step on zero delta") },
            requestRefresh = { zeroDeltaRefreshes += 1 },
        )
        assertEquals(0, zeroDeltaRefreshes)
    }

    @Test
    fun invariant_composing_caret_scoped_candidates_preservesHostCaretOnEffectFreeTransition() {
        val delegate =
            object : ComposingDelegate {
                override fun updatePreedit(
                    effect: Effect.UpdatePreedit,
                    ic: InputConnection,
                    previousDisplay: String,
                    previousCaretUtf16: Int,
                ): Int = effect.display.length // Simulates host without extracted text leaving caret at display end.

                override fun execute(
                    effect: Effect,
                    ic: InputConnection,
                ) = Unit
            }
        val manager = ComposingManager(settingsProvider = UnusedSettingsProvider, delegate = delegate)
        val ic = stubIc()

        manager.applyTransition(
            ComposingTransition(
                rawInput = "tai",
                displayText = "tai",
                effects = listOf(Effect.UpdatePreedit(display = "tai", caret = 0), Effect.RefreshCandidates),
                isComposing = true,
                caretUtf16 = 0,
                rawCaretBytes = 0,
            ),
            ic,
        )
        assertEquals(3, manager.composingCaretUtf16)
        assertEquals(0, manager.engineCaretUtf16)

        // Effect-free edge no-op must preserve the host-applied caret (3), not overwrite with engine offset (0).
        manager.applyTransition(
            ComposingTransition(
                rawInput = "tai",
                displayText = "tai",
                effects = emptyList(),
                isComposing = true,
                caretUtf16 = 0,
                rawCaretBytes = 0,
            ),
            ic,
        )
        assertEquals(3, manager.composingCaretUtf16)
        assertEquals(0, manager.engineCaretUtf16)
        assertEquals(0, manager.rawCaretBytes)
    }

    @Test
    fun invariant_composing_caret_scoped_candidates_rejectsStaleTapAfterCaretMove() {
        val atEnd =
            ComposingManager.StateToken(
                rawInput = "beh",
                displayText = "我beh",
                engineCaretUtf16 = 4,
                rawCaretBytes = 3,
                generation = 1L,
            )
        val atZero =
            ComposingManager.StateToken(
                rawInput = "beh",
                displayText = "我beh",
                engineCaretUtf16 = 1,
                rawCaretBytes = 0,
                generation = 1L,
            )
        assertTrue(isStaleCandidateTap(publishedToken = atEnd, liveToken = atZero))
        assertFalse(isStaleCandidateTap(publishedToken = atZero, liveToken = atZero))
        assertFalse(isStaleCandidateTap(publishedToken = null, liveToken = atZero))
    }
}
