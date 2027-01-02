package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.ComposingTransition
import com.siansiansu.taigikeyboard.engine.ComposingTransition.Effect
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Proxy

/**
 * Pins Android leading-hyphen auto-space swallow (§23) at the [ComposingDelegate] and
 * [ComposingManager] boundary across both immediate-apply (EditText) and deferred-batch
 * (Jetpack Compose `RecordingInputConnection`-style) hosts.
 */
class ComposingDelegateSwallowTest {
    @Test
    fun candidatePair_centersAndDeletesOnlyTheEmptyPair() {
        for (mode in BatchMode.entries) {
            for (pair in listOf("（）", "「」", "[]", "“”", "()")) {
                val fake = FakeEditableIc("甲kuatho乙", 1, 7, 7, batchMode = mode)
                val ic = fake.ic
                val manager = composingManagerForTest()
                assertTrue(CandidatePair.accepts(pair))
                ic.beginBatchEdit()
                manager.applyTransition(
                    ComposingTransition("", "", listOf(Effect.CommitTextReplacingPreedit("前$pair")), false),
                    ic,
                    candidatePair = pair,
                )
                ic.endBatchEdit()
                assertEquals("甲前${pair}乙", fake.documentText)
                val undo = requireNotNull(CandidatePair.capture(ic, requireNotNull(manager.centeredPair)))
                assertTrue(undo.deleteIfUnchanged(ic))
                assertEquals("甲前乙", fake.documentText)
                assertFalse(undo.deleteIfUnchanged(ic))
            }
        }
    }

    @Test
    fun candidatePair_leavesTypedTextAndUnrelatedHostsAlone() {
        assertEquals(null, CandidatePair.capture(FakeEditableIc("（）", -1, -1, 1, 2).ic, "（）"))
        val fake = FakeEditableIc("（）", -1, -1, 1, 1)
        val undo = requireNotNull(CandidatePair.capture(fake.ic, "（）"))
        assertFalse(undo.deleteIfUnchanged(FakeEditableIc("（）", -1, -1, 1, 1).ic))
        fake.ic.commitText("字", 1)
        assertFalse(undo.deleteIfUnchanged(fake.ic))
        assertEquals("（字）", fake.documentText)
        assertFalse(CandidatePair.accepts("--"))
        assertFalse(CandidatePair.accepts("……"))
        assertFalse(CandidatePair.accepts("↗︎"))
    }

    private enum class BatchMode {
        IMMEDIATE,
        DEFERRED_UNTIL_END_BATCH,
    }

    /**
     * Stateful fake `InputConnection` modeling a text buffer with a composing span `[compStart, compEnd)`
     * and selection `[selStart, selEnd)`.
     *
     * In [BatchMode.DEFERRED_UNTIL_END_BATCH], mutating operations queue while `batchDepth > 0`
     * (mirroring Compose's `RecordingInputConnection`) and reads observe pre-batch state until the
     * outer `endBatchEdit()` replays queued edits in order.
     */
    private class FakeEditableIc(
        initialText: String,
        initialCompStart: Int,
        initialCompEnd: Int,
        initialSelStart: Int = initialText.length,
        initialSelEnd: Int = initialText.length,
        private val batchMode: BatchMode = BatchMode.IMMEDIATE,
    ) {
        private val buffer = StringBuilder(initialText)
        private var compStart = initialCompStart
        private var compEnd = initialCompEnd
        private var selStart = initialSelStart
        private var selEnd = initialSelEnd
        private var batchDepth = 0
        private val queuedOps = mutableListOf<() -> Unit>()
        val ops = mutableListOf<String>()

        val documentText: String
            get() = buffer.toString()

        val hasComposingRegion: Boolean
            get() = compStart != -1 && compEnd != -1

        private fun runMutation(
            name: String,
            op: () -> Unit,
        ) {
            ops += name
            if (batchMode == BatchMode.DEFERRED_UNTIL_END_BATCH && batchDepth > 0) {
                queuedOps += op
            } else {
                op()
            }
        }

        val ic: InputConnection =
            Proxy.newProxyInstance(
                InputConnection::class.java.classLoader,
                arrayOf(InputConnection::class.java),
            ) { _, method, args ->
                when (method.name) {
                    "beginBatchEdit" -> {
                        batchDepth++
                        true
                    }
                    "endBatchEdit" -> {
                        if (batchDepth > 0) batchDepth--
                        if (batchDepth == 0) {
                            val pending = queuedOps.toList()
                            queuedOps.clear()
                            pending.forEach { it() }
                        }
                        batchDepth > 0
                    }
                    "getSelectedText" -> {
                        if (selStart == selEnd) {
                            null
                        } else {
                            buffer.substring(minOf(selStart, selEnd), maxOf(selStart, selEnd))
                        }
                    }
                    "getTextAfterCursor" -> {
                        val cursor = maxOf(selStart, selEnd)
                        buffer.substring(cursor, minOf(buffer.length, cursor + (args!![0] as Int)))
                    }
                    "getTextBeforeCursor" -> {
                        val n = args!![0] as Int
                        val cursor = minOf(selStart, selEnd)
                        val start = maxOf(0, cursor - n)
                        buffer.substring(start, cursor)
                    }
                    "setComposingText" -> {
                        val text = (args!![0] as CharSequence).toString()
                        runMutation("setComposingText:$text") {
                            if (compStart >= 0 && compEnd >= compStart) {
                                buffer.replace(compStart, compEnd, text)
                                selStart = compStart + text.length
                                selEnd = selStart
                                compEnd = compStart + text.length
                            } else {
                                buffer.insert(selStart, text)
                                compStart = selStart
                                compEnd = compStart + text.length
                                selStart = compEnd
                                selEnd = compEnd
                            }
                        }
                        true
                    }
                    "finishComposingText" -> {
                        runMutation("finishComposingText") {
                            compStart = -1
                            compEnd = -1
                        }
                        true
                    }
                    "deleteSurroundingText" -> {
                        val beforeLen = args!![0] as Int
                        val afterLen = args[1] as Int
                        runMutation("deleteSurroundingText:$beforeLen:$afterLen") {
                            val start = maxOf(0, selStart - beforeLen)
                            val removedBefore = selStart - start
                            buffer.delete(start, selStart)
                            selStart -= removedBefore
                            selEnd -= removedBefore
                            val afterEnd = minOf(buffer.length, selEnd + afterLen)
                            buffer.delete(selEnd, afterEnd)
                            compStart = -1
                            compEnd = -1
                        }
                        true
                    }
                    "commitText" -> {
                        val text = (args!![0] as CharSequence).toString()
                        runMutation("commitText:$text") {
                            if (compStart >= 0 && compEnd >= compStart) {
                                buffer.replace(compStart, compEnd, text)
                                selStart = compStart + text.length
                                selEnd = selStart
                                compStart = -1
                                compEnd = -1
                            } else {
                                val lo = minOf(selStart, selEnd)
                                val hi = maxOf(selStart, selEnd)
                                buffer.replace(lo, hi, text)
                                selStart = if (args[1] == 0) lo else lo + text.length
                                selEnd = selStart
                            }
                        }
                        true
                    }
                    else -> null
                }
            } as InputConnection
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    @Test
    fun defaultDelegate_swallowsPrecedingSpace_onBothImmediateAndDeferredComposeHosts() {
        for (mode in BatchMode.entries) {
            // Document: "hó " + composing "--ah" (composing span [3, 7)).
            val fake =
                FakeEditableIc(
                    initialText = "hó --ah",
                    initialCompStart = 3,
                    initialCompEnd = 7,
                    batchMode = mode,
                )
            DefaultComposingDelegate.commitSwallowingPrecedingSpace(
                text = "--ah",
                composingDisplay = "--ah",
                ic = fake.ic,
            )
            assertEquals("mode=$mode", "hó--ah", fake.documentText)
            assertFalse("mode=$mode", fake.hasComposingRegion)
            assertEquals(
                listOf("setComposingText:", "finishComposingText", "deleteSurroundingText:1:0", "commitText:--ah"),
                fake.ops,
            )
        }
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    @Test
    fun defaultDelegate_swallowsPrecedingSpace_whenPreeditHasNoLeadingHyphen() {
        for (mode in BatchMode.entries) {
            // Document: "hó " + composing "ah" (composing span [3, 5)) picking "--ah".
            val fake =
                FakeEditableIc(
                    initialText = "hó ah",
                    initialCompStart = 3,
                    initialCompEnd = 5,
                    batchMode = mode,
                )
            DefaultComposingDelegate.commitSwallowingPrecedingSpace(
                text = "--ah",
                composingDisplay = "ah",
                ic = fake.ic,
            )
            assertEquals("mode=$mode", "hó--ah", fake.documentText)
            assertFalse("mode=$mode", fake.hasComposingRegion)
            assertEquals(
                listOf("setComposingText:", "finishComposingText", "deleteSurroundingText:1:0", "commitText:--ah"),
                fake.ops,
            )
        }
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    @Test
    fun defaultDelegate_swallowsPrecedingSpace_withMidPreeditCaret() {
        for (mode in BatchMode.entries) {
            val fake =
                FakeEditableIc(
                    initialText = "hó --ah",
                    initialCompStart = 3,
                    initialCompEnd = 7,
                    initialSelStart = 5,
                    initialSelEnd = 5,
                    batchMode = mode,
                )
            DefaultComposingDelegate.commitSwallowingPrecedingSpace(
                text = "--ah",
                composingDisplay = "--ah",
                ic = fake.ic,
                composingCaretUtf16 = 2,
            )
            assertEquals("mode=$mode", "hó--ah", fake.documentText)
            assertFalse("mode=$mode", fake.hasComposingRegion)
        }
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    @Test
    fun defaultDelegate_skipsDeleteWhenNoPrecedingSpaceSelectionPresentOrEmptyDisplay() {
        // Without a preceding space, commits directly without deleting characters before preedit.
        val noSpace = FakeEditableIc(initialText = "hó--ah", initialCompStart = 2, initialCompEnd = 6)
        DefaultComposingDelegate.commitSwallowingPrecedingSpace(
            text = "--ah",
            composingDisplay = "--ah",
            ic = noSpace.ic,
        )
        assertEquals("hó--ah", noSpace.documentText)
        assertEquals(listOf("commitText:--ah"), noSpace.ops)

        // Selection active → do not delete before composing region.
        val withSelection =
            FakeEditableIc(
                initialText = "hó --ah",
                initialCompStart = 3,
                initialCompEnd = 7,
                initialSelStart = 4,
                initialSelEnd = 7,
            )
        DefaultComposingDelegate.commitSwallowingPrecedingSpace(
            text = "--ah",
            composingDisplay = "--ah",
            ic = withSelection.ic,
        )
        assertEquals(listOf("commitText:--ah"), withSelection.ops)

        // Empty composingDisplay → skip delete guard and commit directly.
        val emptyDisplay = FakeEditableIc(initialText = "hó ", initialCompStart = -1, initialCompEnd = -1)
        DefaultComposingDelegate.commitSwallowingPrecedingSpace(
            text = "--ah",
            composingDisplay = "",
            ic = emptyDisplay.ic,
        )
        assertEquals("hó --ah", emptyDisplay.documentText)
        assertEquals(listOf("commitText:--ah"), emptyDisplay.ops)
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    @Test
    fun composingManager_routesSwallowUsingPreviousDisplayAndClearsArmWhenCompositionEnds() {
        var endedCount = 0
        val delegateCalls = mutableListOf<String>()
        val recordingDelegate =
            object : ComposingDelegate {
                override fun execute(
                    effect: Effect,
                    ic: InputConnection,
                ) {
                    delegateCalls += "exec:$effect"
                }

                override fun commitSwallowingPrecedingSpace(
                    text: String,
                    composingDisplay: String,
                    ic: InputConnection,
                    composingCaretUtf16: Int,
                ) {
                    delegateCalls += "swallow:$text:$composingDisplay"
                }
            }
        val manager =
            ComposingManager(
                settingsProvider = UnusedSettingsProvider,
                delegate = recordingDelegate,
                onCompositionEnded = { endedCount++ },
            )
        val dummyIc = FakeEditableIc("", -1, -1).ic

        // Enter composing with "--ah".
        manager.applyTransition(
            ComposingTransition(
                rawInput = "--ah",
                displayText = "--ah",
                effects = listOf(Effect.UpdatePreedit("--ah")),
                isComposing = true,
            ),
            dummyIc,
        )
        assertEquals(0, endedCount)

        // Finalizing with swallow=true routes to commitSwallowingPrecedingSpace
        // with the previous displayText ("--ah") and notifies onCompositionEnded().
        manager.applyTransition(
            ComposingTransition(
                rawInput = "",
                displayText = "",
                effects = listOf(Effect.CommitTextReplacingPreedit("·ah")),
                isComposing = false,
            ),
            dummyIc,
            swallowPrecedingAutoSpace = true,
        )
        assertEquals(listOf("exec:${Effect.UpdatePreedit("--ah")}", "swallow:·ah:--ah"), delegateCalls)
        assertEquals("·ah".length, manager.lastCommitWrittenLength)
        assertTrue(manager.lastCommitSwallowedSpace)
        assertEquals(1, endedCount)

        // Finalizing with prependLeadingSpace=true prepends a single ASCII space.
        delegateCalls.clear()
        manager.applyTransition(
            ComposingTransition(
                rawInput = "gua",
                displayText = "gua",
                effects = listOf(Effect.UpdatePreedit("gua")),
                isComposing = true,
            ),
            dummyIc,
        )
        manager.applyTransition(
            ComposingTransition(
                rawInput = "",
                displayText = "",
                effects = listOf(Effect.CommitTextReplacingPreedit("guá")),
                isComposing = false,
            ),
            dummyIc,
            prependLeadingSpace = true,
        )
        assertEquals(
            listOf("exec:${Effect.UpdatePreedit("gua")}", "exec:${Effect.CommitTextReplacingPreedit(" guá")}"),
            delegateCalls,
        )
        assertEquals(" guá".length, manager.lastCommitWrittenLength)
        assertFalse(manager.lastCommitSwallowedSpace)
        assertEquals(2, endedCount)

        // Cancel / ClearPreeditWithoutCommit clears the composition arm via onCompositionEnded().
        manager.applyTransition(
            ComposingTransition(rawInput = "-", displayText = "-", effects = emptyList(), isComposing = true),
            dummyIc,
        )
        manager.bumpGeneration()
        assertEquals(3, endedCount)
        assertTrue(!manager.isComposing())
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    @Test
    fun composingManager_snapshotsMidPreeditCaret_andTracksHostAppliedCaretWhenSetSelectionSkipped() {
        var capturedCaret: Int? = null
        val recordingDelegate =
            object : ComposingDelegate {
                override fun execute(
                    effect: Effect,
                    ic: InputConnection,
                ) = Unit

                override fun commitSwallowingPrecedingSpace(
                    text: String,
                    composingDisplay: String,
                    ic: InputConnection,
                    composingCaretUtf16: Int,
                ) {
                    capturedCaret = composingCaretUtf16
                }
            }
        val manager = ComposingManager(settingsProvider = UnusedSettingsProvider, delegate = recordingDelegate)
        val dummyIc = FakeEditableIc("", -1, -1).ic

        manager.applyTransition(
            ComposingTransition(
                rawInput = "--ah",
                displayText = "--ah",
                effects = listOf(Effect.UpdatePreedit("--ah", caret = 2)),
                isComposing = true,
            ),
            dummyIc,
        )
        assertEquals(2, manager.composingCaretUtf16)

        manager.applyTransition(
            ComposingTransition(
                rawInput = "",
                displayText = "",
                effects = listOf(Effect.CommitTextReplacingPreedit("--ah")),
                isComposing = false,
            ),
            dummyIc,
            swallowPrecedingAutoSpace = true,
        )
        assertEquals(2, capturedCaret)
        assertEquals(0, manager.composingCaretUtf16)

        // DefaultComposingDelegate with a host returning null getExtractedText skips setSelection:
        // composingCaretUtf16 must stay at display.length so the swallow still matches the full preedit.
        val hostIc = FakeEditableIc(initialText = "hó ", initialCompStart = -1, initialCompEnd = -1)
        val defaultManager = ComposingManager(settingsProvider = UnusedSettingsProvider, delegate = DefaultComposingDelegate)
        defaultManager.applyTransition(
            ComposingTransition(
                rawInput = "--ah",
                displayText = "--ah",
                effects = listOf(Effect.UpdatePreedit("--ah", caret = 2)),
                isComposing = true,
            ),
            hostIc.ic,
        )
        assertEquals("--ah".length, defaultManager.composingCaretUtf16)

        defaultManager.applyTransition(
            ComposingTransition(
                rawInput = "",
                displayText = "",
                effects = listOf(Effect.CommitTextReplacingPreedit("--ah")),
                isComposing = false,
            ),
            hostIc.ic,
            swallowPrecedingAutoSpace = true,
        )
        assertEquals("hó--ah", hostIc.documentText)
        assertEquals(0, defaultManager.composingCaretUtf16)
    }

    @Test
    fun defaultDelegate_swallowsPrecedingOwnNbsp_onBothImmediateAndDeferredComposeHosts() {
        for (mode in BatchMode.entries) {
            val fake =
                FakeEditableIc(
                    initialText = "guá\u00A0--ah",
                    initialCompStart = 4,
                    initialCompEnd = 8,
                    batchMode = mode,
                )
            DefaultComposingDelegate.commitSwallowingPrecedingSpace(
                text = "--ah",
                composingDisplay = "--ah",
                ic = fake.ic,
            )
            assertEquals("mode=$mode", "guá--ah", fake.documentText)
            assertFalse("mode=$mode", fake.hasComposingRegion)
        }
    }
}
