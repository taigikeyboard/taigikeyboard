package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.ExtractedText
import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Proxy

/**
 * Pins [AutoSpaceHostTracker.shouldDisarmOnSelectionUpdate] for touch-caret
 * moves, non-collapsed selections, and stale pre-commit callbacks.
 */
class AutoSpaceSelectionDisarmTest {
    private fun icWithExtracted(
        startOffset: Int,
        selStart: Int,
        selEnd: Int,
    ): InputConnection =
        Proxy.newProxyInstance(
            InputConnection::class.java.classLoader,
            arrayOf(InputConnection::class.java),
        ) { _, method, _ ->
            when (method.name) {
                "getExtractedText" ->
                    ExtractedText().apply {
                        this.text = "abcdefghij"
                        this.startOffset = startOffset
                        this.selectionStart = selStart
                        this.selectionEnd = selEnd
                    }
                else -> null
            }
        } as InputConnection

    @Test
    fun exactEchoAtArmedCaret_keepsArm() {
        val tracker = AutoSpaceHostTracker()
        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE, armedCaretOffset = 4)
        assertFalse(
            tracker.shouldDisarmOnSelectionUpdate(
                oldSelStart = 3,
                newSelStart = 4,
                newSelEnd = 4,
                candidatesStart = -1,
                candidatesEnd = -1,
                ic = icWithExtracted(startOffset = 0, selStart = 4, selEnd = 4),
            ),
        )
    }

    @Test
    fun touchCaretMoveOrSelection_disarms() {
        val tracker = AutoSpaceHostTracker()
        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE, armedCaretOffset = 4)
        assertTrue(
            tracker.shouldDisarmOnSelectionUpdate(
                oldSelStart = 4,
                newSelStart = 1,
                newSelEnd = 1,
                candidatesStart = -1,
                candidatesEnd = -1,
                ic = icWithExtracted(startOffset = 0, selStart = 1, selEnd = 1),
            ),
        )
        assertTrue(
            tracker.shouldDisarmOnSelectionUpdate(
                oldSelStart = 4,
                newSelStart = 2,
                newSelEnd = 4,
                candidatesStart = -1,
                candidatesEnd = -1,
                ic = icWithExtracted(startOffset = 0, selStart = 2, selEnd = 4),
            ),
        )
    }

    @Test
    fun stalePreCommitSelectionUpdate_whenLiveCaretMatchesArmedOffset_keepsArm() {
        val tracker = AutoSpaceHostTracker()
        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE, armedCaretOffset = 5)
        assertFalse(
            tracker.shouldDisarmOnSelectionUpdate(
                oldSelStart = 0,
                newSelStart = 2,
                newSelEnd = 2,
                candidatesStart = 0,
                candidatesEnd = 2,
                ic = icWithExtracted(startOffset = 0, selStart = 5, selEnd = 5),
            ),
        )
    }

    @Test
    fun bareHanjiArm_keepsOwnCommitEcho_andDisarmsOnCaretMove() {
        val tracker = AutoSpaceHostTracker()
        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_BARE_HANJI, armedCaretOffset = 1)
        assertFalse(
            tracker.shouldDisarmOnSelectionUpdate(
                oldSelStart = 0,
                newSelStart = 1,
                newSelEnd = 1,
                candidatesStart = -1,
                candidatesEnd = -1,
                ic = icWithExtracted(startOffset = 0, selStart = 1, selEnd = 1),
            ),
        )
        assertTrue(
            tracker.shouldDisarmOnSelectionUpdate(
                oldSelStart = 1,
                newSelStart = 0,
                newSelEnd = 0,
                candidatesStart = -1,
                candidatesEnd = -1,
                ic = icWithExtracted(startOffset = 0, selStart = 0, selEnd = 0),
            ),
        )
    }

    @Test
    fun computeMarkedCommitBase_prefersLiveExtractedTextOverStaleCandidatesStart() {
        val tracker = AutoSpaceHostTracker()
        tracker.recordHostSelection(newSelStart = 3, newSelEnd = 3, candidatesStart = 0)
        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE, armedCaretOffset = 4)
        tracker.recordHostSelection(newSelStart = 3, newSelEnd = 3, candidatesStart = 0)

        val base = tracker.computeMarkedCommitBase(
            ic = icWithExtracted(startOffset = 0, selStart = 7, selEnd = 7),
            previousCaretUtf16 = 3,
        )
        org.junit.Assert.assertEquals(4, base)
    }

    @Test
    fun matchesArmedCaret_checksLiveOffsetAndSelection() {
        val tracker = AutoSpaceHostTracker()
        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE, armedCaretOffset = 4)

        assertTrue(tracker.matchesArmedCaret(icWithExtracted(startOffset = 0, selStart = 4, selEnd = 4)))
        assertTrue(tracker.matchesArmedCaret(null))
        assertFalse(tracker.matchesArmedCaret(icWithExtracted(startOffset = 0, selStart = 1, selEnd = 1)))
        assertFalse(tracker.matchesArmedCaret(icWithExtracted(startOffset = 0, selStart = 2, selEnd = 4)))

        tracker.beginInputEvent()
        tracker.promoteToComposition(caretMatchesArm = false)
        assertFalse(tracker.isCompositionCaretArmed)

        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE, armedCaretOffset = 4)
        tracker.beginInputEvent()
        tracker.promoteToComposition(caretMatchesArm = true)
        assertTrue(tracker.isCompositionCaretArmed)
    }

    @Test
    fun engineRomanSpaceArmed_distinguishesRomanSpaceFromBracketSpace() {
        val tracker = AutoSpaceHostTracker()
        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_ROMAN_SPACE, armedCaretOffset = 4)
        assertTrue(tracker.engineSpaceArmed)
        assertTrue(tracker.engineRomanSpaceArmed)

        tracker.beginInputEvent()
        tracker.retainAutoSpaceArm()
        assertTrue(tracker.engineSpaceArmed)
        assertTrue(tracker.engineRomanSpaceArmed)

        tracker.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_BRACKET_SPACE, armedCaretOffset = 6)
        assertTrue(tracker.engineSpaceArmed)
        assertFalse(tracker.engineRomanSpaceArmed)

        tracker.beginInputEvent()
        tracker.retainAutoSpaceArm()
        assertTrue(tracker.engineSpaceArmed)
        assertFalse(tracker.engineRomanSpaceArmed)
    }
}
