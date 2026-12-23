package com.siansiansu.taigikeyboard.ime.text.composing

import android.view.inputmethod.InputConnection
import com.siansiansu.taigikeyboard.engine.ComposingTransition

/**
 * Platform adapter that executes a [ComposingTransition.Effect]
 * against the host [InputConnection]. Mirrors iOS
 * `Input/Composing/ComposingDelegate.swift`.
 *
 * Binding contract: `composing-state-boundary.md` §2.2 (cross-platform table)
 * + §11.2 (Android-specific rules: zero-then-finish for clear-preedit;
 * atomic `commitText` for replace-preedit).
 *
 * Engine-side effects (`ClearCandidates` / `RefreshCandidates` /
 * `ResetCandidateContext`) are no-ops at this layer — the existing
 * [com.siansiansu.taigikeyboard.ime.text.CandidateUpdateCoordinator] flow
 * handles candidate / autocomplete updates triggered from the wrapper's
 * caller.
 */
fun interface ComposingDelegate {
    fun execute(
        effect: ComposingTransition.Effect,
        ic: InputConnection,
    )

    /**
     * Executes [ComposingTransition.Effect.CommitTextReplacingPreedit] while
     * deleting an armed single `' '` immediately before the composing region
     * when one is still present (§23 leading-hyphen commit).
     */
    fun commitSwallowingPrecedingSpace(
        text: String,
        composingDisplay: String,
        ic: InputConnection,
        composingCaretUtf16: Int = composingDisplay.length,
    ) {
        execute(ComposingTransition.Effect.CommitTextReplacingPreedit(text), ic)
    }
}

object DefaultComposingDelegate : ComposingDelegate {
    override fun commitSwallowingPrecedingSpace(
        text: String,
        composingDisplay: String,
        ic: InputConnection,
        composingCaretUtf16: Int,
    ) {
        ic.beginBatchEdit()
        try {
            // Read selection and surrounding text BEFORE any mutating call:
            // Jetpack Compose's RecordingInputConnection defers writes until
            // `endBatchEdit()` and would otherwise report pre-clear text/state
            // inconsistently across host implementations.
            val hasSelection = !ic.getSelectedText(0).isNullOrEmpty()
            val clampedCaret = composingCaretUtf16.coerceIn(0, composingDisplay.length)
            val markedPrefix = composingDisplay.substring(0, clampedCaret)
            val before =
                if (composingDisplay.isNotEmpty() && !hasSelection) {
                    ic.getTextBeforeCursor(markedPrefix.length + 1, 0)?.toString()
                } else {
                    null
                }
            if (before != null && before.endsWith(" $markedPrefix")) {
                ic.setComposingText("", 1)
                ic.finishComposingText()
                ic.deleteSurroundingText(1, 0)
            }
            ic.commitText(text, 1)
        } finally {
            ic.endBatchEdit()
        }
    }

    override fun execute(
        effect: ComposingTransition.Effect,
        ic: InputConnection,
    ) {
        when (effect) {
            is ComposingTransition.Effect.UpdatePreedit -> {
                ic.setComposingText(effect.display, 1)
                if (effect.caret in 0 until effect.display.length) {
                    // Do not move a different selection on a host returning a stale snapshot.
                    val snapshot = ic.getExtractedText(android.view.inputmethod.ExtractedTextRequest(), 0) ?: return
                    val end = snapshot.selectionEnd
                    val start = end - effect.display.length
                    val text = snapshot.text ?: return
                    if (snapshot.selectionStart == end &&
                        start >= 0 &&
                        end <= text.length &&
                        text.subSequence(start, end).toString() == effect.display
                    ) {
                        val position = snapshot.startOffset + start + effect.caret
                        ic.setSelection(position, position)
                    }
                }
            }

            ComposingTransition.Effect.ClearPreeditWithoutCommit -> {
                // INVARIANT_composing_clear_preedit_does_not_commit:
                // finishComposingText alone commits the active region; zero first.
                ic.setComposingText("", 1)
                ic.finishComposingText()
            }

            is ComposingTransition.Effect.CommitTextReplacingPreedit -> {
                // Atomic — `commitText` replaces the composing region in one call.
                ic.commitText(effect.text, 1)
            }

            ComposingTransition.Effect.ClearCandidates,
            ComposingTransition.Effect.RefreshCandidates,
            ComposingTransition.Effect.ResetCandidateContext,
            -> {
                Unit
            }

            is ComposingTransition.Effect.NextWordDecided -> {
                // The next-word decision flows through the sibling
                // `nextWordRouter` injected into ComposingManager, not
                // the InputConnection-bound delegate. Listed exhaustively so
                // a future Effect variant fails compile here.
                Unit
            }
        }
    }
}
