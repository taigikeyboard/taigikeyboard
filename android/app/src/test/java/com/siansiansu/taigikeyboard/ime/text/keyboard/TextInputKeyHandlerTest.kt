package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.text.InputType
import android.view.inputmethod.EditorInfo
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Pure-JVM table tests for the `isComposingCharacter` classifier that
 * gates [TextInputKeyHandler.handleTaigiInput] composing-mode entry.
 *
 * Mocking the full handler reproduces little real behaviour (5 mutable
 * collaborators + InputConnection); composing-character classification
 * is the one pure-function carve-out worth unit-locking.
 */
class TextInputKeyHandlerTest {
    @Test
    fun `isComposingCharacter accepts a-z lowercase`() {
        for (ch in 'a'..'z') {
            assertTrue("lowercase '$ch' must enter composing", isComposingCharacter(ch.toString()))
        }
    }

    @Test
    fun `isComposingCharacter accepts A-Z uppercase`() {
        for (ch in 'A'..'Z') {
            assertTrue("uppercase '$ch' must enter composing", isComposingCharacter(ch.toString()))
        }
    }

    @Test
    fun `isComposingCharacter accepts TPS bopomofo Lo block`() {
        // Spot-check across ㄅ (U+3105) … ㆷ (U+31B7) Lo range.
        val samples = listOf("ㄅ", "ㄆ", "ㄇ", "ㄉ", "ㄊ", "ㄋ", "ㄌ", "ㄍ", "ㆡ", "ㆢ", "ㆷ")
        for (s in samples) {
            assertTrue("bopomofo '$s' must enter composing", isComposingCharacter(s))
        }
    }

    @Test
    fun `isComposingCharacter accepts TPS tone marks via isLetter Lm`() {
        // ˋ (U+02CB), ˊ (U+02CA), ˇ (U+02C7), ˆ (U+02C6) are Lm — covered by isLetter.
        val samples = listOf("ˋ", "ˊ", "ˇ", "ˆ")
        for (s in samples) {
            assertTrue("tone mark '$s' must enter composing", isComposingCharacter(s))
        }
    }

    @Test
    fun `isComposingCharacter accepts TPS Sk tone marks via explicit allowlist`() {
        // ˪ (U+02EA tone 3), ˫ (U+02EB tone 7), ˙ (U+02D9 tone 8) are Sk —
        // NOT covered by isLetter; classifier whitelists them explicitly.
        assertTrue("U+02EA must enter composing", isComposingCharacter("˪"))
        assertTrue("U+02EB must enter composing", isComposingCharacter("˫"))
        assertTrue("U+02D9 must enter composing", isComposingCharacter("˙"))
    }

    @Test
    fun `isComposingCharacter accepts the combining tone-8 dot after a stop coda`() {
        // trace: raw "ㄒㄧㆻ" + "˙" → `tps_adjust::adjust_tone_eight_dot` → "\u0307" (Mn,
        // not isLetter); it must keep composing, not commit "ㄒㄧㆻ̇" as text.
        assertTrue("U+0307 must enter composing", isComposingCharacter("\u0307"))
    }

    @Test
    fun `isComposingCharacter accepts hyphen`() {
        assertTrue("hyphen syllable boundary must enter composing", isComposingCharacter("-"))
    }

    @Test
    fun `isComposingCharacter rejects digits`() {
        for (ch in '0'..'9') {
            assertFalse("digit '$ch' must not enter composing", isComposingCharacter(ch.toString()))
        }
    }

    @Test
    fun `isComposingCharacter rejects whitespace`() {
        assertFalse("space must not enter composing", isComposingCharacter(" "))
        assertFalse("tab must not enter composing", isComposingCharacter("\t"))
        assertFalse("newline must not enter composing", isComposingCharacter("\n"))
    }

    @Test
    fun `isComposingCharacter rejects punctuation and symbols`() {
        val samples = listOf(".", ",", "!", "?", ";", ":", "/", "@", "#", "$", "%", "&", "*", "+", "=", "(", ")")
        for (s in samples) {
            assertFalse("punctuation '$s' must not enter composing", isComposingCharacter(s))
        }
    }

    @Test
    fun `isComposingCharacter rejects empty string`() {
        assertFalse("empty string must not enter composing", isComposingCharacter(""))
    }

    // INVARIANT_NEXTWORD_PUNCTUATION_OUTSIDE_COMPOSITION_REACHES_ENGINE (§40):
    // punctuation and symbols typed outside a composition are reported to the
    // next-word engine (it decides whether they end the sentence); letters and
    // whitespace are not.
    @Test
    fun `INVARIANT punctuation typed outside a composition is context, letters and whitespace are not`() {
        for (s in listOf("。", "！", "？", ".", ",", "，", "、", ")", "」", "5", "@")) {
            assertTrue("'$s' must reach the engine", isContextCharacterOutsideComposition(s))
        }
        for (s in listOf("", " ", "\n", "a", "Z", "ㄅ", "台", "a.")) {
            assertFalse("'$s' must not reach the engine", isContextCharacterOutsideComposition(s))
        }
    }

    @Test
    fun `isComposingCharacter inspects only the first character`() {
        // Only `firstOrNull()` is consulted — multi-char strings classify
        // by their leading code point.
        assertTrue("first letter 'a' wins", isComposingCharacter("a123"))
        assertFalse("first digit '1' wins", isComposingCharacter("1abc"))
        assertTrue("first hyphen wins", isComposingCharacter("-x"))
    }

    // lastGraphemeLength backs the rich-editor backspace (deleteSurroundingText
    // deletes one user-perceived character). JVM java.text.BreakIterator covers
    // ASCII / surrogate pairs / combining marks reliably; full ZWJ-sequence
    // grapheme behaviour is ICU-backed on-device and dogfood-verified.

    @Test
    fun `lastGraphemeLength empty string is zero`() {
        assertEquals(0, lastGraphemeLength(""))
    }

    @Test
    fun `lastGraphemeLength single character is one unit`() {
        assertEquals(1, lastGraphemeLength("a"))
        assertEquals(1, lastGraphemeLength("台"))
    }

    @Test
    fun `lastGraphemeLength returns only the trailing cluster`() {
        assertEquals(1, lastGraphemeLength("abc"))
    }

    @Test
    fun `lastGraphemeLength keeps a surrogate-pair emoji whole`() {
        // 😀 U+1F600 = 2 UTF-16 code units; backspace must remove both.
        assertEquals(2, lastGraphemeLength("😀"))
        assertEquals(2, lastGraphemeLength("hi😀"))
    }

    @Test
    fun `lastGraphemeLength keeps a base-plus-combining sequence whole`() {
        // "e" + U+0301 combining acute = one grapheme (é), 2 UTF-16 units.
        assertEquals(2, lastGraphemeLength("é"))
    }

    // INVARIANT_NEXTWORD_LOOKUP_KEY_LAST_GRAPHEME — the next-word bundled
    // lookup key and the backspace re-predict key. 𣍐 (U+2334D) is a UTF-16
    // surrogate pair; `String.last()` used to return its low half alone.
    @Test
    fun `INVARIANT nextword lookup key keeps a supplementary Hanji whole`() {
        assertEquals("𣍐", lastGrapheme("𣍐"))
        assertEquals("𣍐", lastGrapheme("袂𣍐"))
        assertEquals("安", lastGrapheme("早安"))
        assertEquals("", lastGrapheme(""))
    }

    // resolveBackspaceDeletion is the editor-capability dispatch table. InputType
    // constants inline as primitives, so this runs on plain JVM without an
    // InputConnection mock; the IC calls that apply each action are
    // dogfood-verified.

    @Test
    fun `resolveBackspaceDeletion picks raw key event for a TYPE_NULL editor`() {
        // TYPE_NULL wins ahead of selection / context.
        assertEquals(
            BackspaceDeletion.RawKeyEvent,
            resolveBackspaceDeletion(InputType.TYPE_NULL, hasSelection = false, textBefore = null),
        )
        assertEquals(
            BackspaceDeletion.RawKeyEvent,
            resolveBackspaceDeletion(InputType.TYPE_NULL, hasSelection = true, textBefore = "abc"),
        )
    }

    @Test
    fun `resolveBackspaceDeletion deletes the selection in a rich editor`() {
        assertEquals(
            BackspaceDeletion.Selection,
            resolveBackspaceDeletion(InputType.TYPE_CLASS_TEXT, hasSelection = true, textBefore = null),
        )
    }

    @Test
    fun `resolveBackspaceDeletion falls back to code point when context is null`() {
        assertEquals(
            BackspaceDeletion.CodePoint,
            resolveBackspaceDeletion(InputType.TYPE_CLASS_TEXT, hasSelection = false, textBefore = null),
        )
    }

    @Test
    fun `resolveBackspaceDeletion is a no-op at the field start`() {
        assertEquals(
            BackspaceDeletion.NoOp,
            resolveBackspaceDeletion(InputType.TYPE_CLASS_TEXT, hasSelection = false, textBefore = ""),
        )
    }

    @Test
    fun `resolveBackspaceDeletion deletes one grapheme of context`() {
        assertEquals(
            BackspaceDeletion.Grapheme(1),
            resolveBackspaceDeletion(InputType.TYPE_CLASS_TEXT, hasSelection = false, textBefore = "abc"),
        )
        // Trailing surrogate-pair emoji = one grapheme = 2 UTF-16 units.
        assertEquals(
            BackspaceDeletion.Grapheme(2),
            resolveBackspaceDeletion(InputType.TYPE_CLASS_TEXT, hasSelection = false, textBefore = "hi😀"),
        )
    }

    @Test
    fun `consumesSingleShift is true for cased letters only`() {
        // A one-shot Shift is spent by the letter it shaped (`Tâi`, not
        // `TÂI` when the next key beats the host's cursor-anchor callback).
        for (ch in ('a'..'z') + ('A'..'Z')) {
            assertTrue("'$ch' spends the Shift", consumesSingleShift(ch.toString()))
        }
        // U+10400 DESERET CAPITAL LONG I — read as a code point, as iOS reads a scalar.
        assertTrue("supplementary-plane letter", consumesSingleShift("𐐀"))
        assertTrue("POJ o͘ key label", consumesSingleShift("o\u0358"))
    }

    @Test
    fun `consumesSingleShift keeps the Shift across caseless composing keys`() {
        // Tone digits, the hyphen, TPS Bopomofo and TPS tone marks carry no
        // case: the Shift stays armed for the next letter.
        val caseless = listOf("1", "5", "9", "-", "ㄅ", "ㄉ", "ㆡ", "ˊ", "ˋ", "˪", "˫", "˙", "")
        for (s in caseless) {
            assertFalse("'$s' keeps the Shift", consumesSingleShift(s))
        }
    }

    @Test
    fun `editorActionForEnter returns the action of an action field`() {
        val actions =
            listOf(
                EditorInfo.IME_ACTION_DONE,
                EditorInfo.IME_ACTION_GO,
                EditorInfo.IME_ACTION_NEXT,
                EditorInfo.IME_ACTION_PREVIOUS,
                EditorInfo.IME_ACTION_SEARCH,
                EditorInfo.IME_ACTION_SEND,
            )
        for (action in actions) {
            assertEquals(action, editorActionForEnter(action))
        }
    }

    @Test
    fun `editorActionForEnter writes a newline without an action or with NO_ENTER_ACTION`() {
        assertNull(editorActionForEnter(EditorInfo.IME_ACTION_NONE))
        assertNull(editorActionForEnter(EditorInfo.IME_ACTION_UNSPECIFIED))
        assertNull(editorActionForEnter(EditorInfo.IME_ACTION_SEND or EditorInfo.IME_FLAG_NO_ENTER_ACTION))
    }

    @Test
    fun `keepsAutoSpaceArm is true for shift the page keys and the cycle key only`() {
        // trace: `keepsAutoSpaceArm` — shift, the six VIEW_* page switches, the
        // emoji-page switches and the TPS ↻ key write nothing; VIEW_NUMERIC_ADVANCED can write
        // `、`, and delete / enter / a character write the document.
        val keeps =
            listOf(
                KeyCode.SHIFT,
                KeyCode.VIEW_CHARACTERS,
                KeyCode.VIEW_NUMERIC,
                KeyCode.VIEW_PHONE,
                KeyCode.VIEW_PHONE2,
                KeyCode.VIEW_SYMBOLS,
                KeyCode.VIEW_SYMBOLS2,
                KeyCode.SWITCH_TO_MEDIA_CONTEXT,
                KeyCode.SWITCH_TO_TEXT_CONTEXT,
            )
        for (code in keeps) assertTrue("$code", keepsAutoSpaceArm(code))
        // The TPS ↻ key (code 0, as every TPS glyph) edits only the composition.
        assertTrue(keepsAutoSpaceArm(0, CustomLayout.CYCLE_KEY))
        assertFalse(keepsAutoSpaceArm(0, "ㄅ"))
        val writes = listOf(KeyCode.VIEW_NUMERIC_ADVANCED, KeyCode.DELETE, KeyCode.ENTER, KeyCode.VIEW_CLIPBOARD, '?'.code)
        for (code in writes) assertFalse("$code", keepsAutoSpaceArm(code))
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE (behavioral-invariants.md §23)
    @Test
    fun `INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE requires arm, collapsed caret, and space before caret`() {
        assertTrue(shouldSwallowIdleSpace(isAutoSpaceSwapArmed = true, hasSelection = false, textBeforeCaret = "guá "))
        assertTrue(shouldSwallowIdleSpace(isAutoSpaceSwapArmed = true, hasSelection = false, textBeforeCaret = " "))

        assertFalse(shouldSwallowIdleSpace(isAutoSpaceSwapArmed = false, hasSelection = false, textBeforeCaret = "guá "))
        assertFalse(shouldSwallowIdleSpace(isAutoSpaceSwapArmed = true, hasSelection = true, textBeforeCaret = "guá "))
        assertFalse(shouldSwallowIdleSpace(isAutoSpaceSwapArmed = true, hasSelection = false, textBeforeCaret = null))
        assertFalse(shouldSwallowIdleSpace(isAutoSpaceSwapArmed = true, hasSelection = false, textBeforeCaret = ""))
        assertFalse(shouldSwallowIdleSpace(isAutoSpaceSwapArmed = true, hasSelection = false, textBeforeCaret = "guá"))
        // getTextBeforeCursor(1, 0) returns one UTF-16 code unit; a trailing combining mark is not a space.
        assertFalse(shouldSwallowIdleSpace(isAutoSpaceSwapArmed = true, hasSelection = false, textBeforeCaret = "\u0301"))
    }

    @Test
    fun `doubleSpaceTrailingSpaces counts the ASCII spaces the text ends in`() {
        // trace: `doubleSpaceTrailingSpaces` — "a " one (the first press),
        // "a  " two (a space already after the word, then the first press),
        // and every one of a longer run; U+3000 and a newline are not ASCII
        // spaces.
        assertEquals(1, doubleSpaceTrailingSpaces("a "))
        assertEquals(2, doubleSpaceTrailingSpaces("a  "))
        assertEquals(5, doubleSpaceTrailingSpaces("word     "))
        assertEquals(200, doubleSpaceTrailingSpaces("a" + " ".repeat(200)))
        assertEquals(2, doubleSpaceTrailingSpaces("\uD842\uDC95  "))
        assertEquals(0, doubleSpaceTrailingSpaces("ab"))
        assertEquals(0, doubleSpaceTrailingSpaces(""))
        assertEquals(0, doubleSpaceTrailingSpaces("a \u3000"))
        assertEquals(1, doubleSpaceTrailingSpaces("a\n "))
    }

    @Test
    fun `doubleSpaceTail holds every trailing space and the code point before them`() {
        // trace: `doubleSpaceTail` — the spaces plus two UTF-16 units; a
        // surrogate pair (𠢕) stays whole and a split pair's low half goes.
        assertEquals("d ", doubleSpaceTail("d "))
        assertEquals("rd     ", doubleSpaceTail("word     "))
        assertEquals("\uD842\uDC95   ", doubleSpaceTail("a\uD842\uDC95   "))
        assertEquals("a  ", doubleSpaceTail("\uD842\uDC95a  "))
        assertEquals("d.   ", doubleSpaceTail("word.   "))
        assertEquals("   ", doubleSpaceTail("   "))
        assertEquals("rd", doubleSpaceTail("word"))
        assertEquals("", doubleSpaceTail(""))
    }

    @Test
    fun `doubleSpaceContext reads back until it holds the code point before the spaces`() {
        // trace: `doubleSpaceContext` — reads 64 units, then twice as far
        // while spaces fill the read: 300 spaces after `word` take 64, 128,
        // 256 and 512.
        val reads = mutableListOf<Int>()
        val field = "word" + " ".repeat(300)
        val text =
            doubleSpaceContext { length ->
                reads += length
                field.takeLast(length)
            }
        assertEquals(field, text.toString())
        assertEquals(listOf(64, 128, 256, 512), reads)
        assertEquals(300, doubleSpaceTrailingSpaces(text!!))
        assertEquals("rd" + " ".repeat(300), doubleSpaceTail(text))
    }

    @Test
    fun `doubleSpaceContext reads once when the word is near and stops at the start of the text`() {
        // trace: `doubleSpaceContext` — `word     ` fits the first read; a
        // field of spaces only ends at its start; a surrogate pair split by
        // the read (63 spaces) is read again, whole; no text gives null.
        val reads = mutableListOf<Int>()
        val read = { field: String -> { length: Int -> field.takeLast(length).also { reads += length } } }
        assertEquals("word     ", doubleSpaceContext(read("word     ")).toString())
        assertEquals("     ", doubleSpaceContext(read("     ")).toString())
        assertEquals(listOf(64, 64), reads)
        reads.clear()
        val pair = "\uD842\uDC95" + " ".repeat(63)
        assertEquals(pair, doubleSpaceContext(read(pair)).toString())
        assertEquals(listOf(64, 128), reads)
        assertNull(doubleSpaceContext { null })
    }
}
