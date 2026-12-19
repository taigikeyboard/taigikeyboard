package com.siansiansu.taigikeyboard.ime.text.candidates

import com.siansiansu.taigikeyboard.ime.settings.SyllableSeparator
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Pins the platform auto-space predicate the commits the engine does not
 * resolve read (an English word); Enter, a Continuous or a prediction tap
 * takes the engine's `earns_auto_space`. Mirrors iOS
 * `ActionHandlerCommitRulesTests`.
 */
class AutoSpaceVerdictTest {
    /**
     * The English-word predicate: setting ON + the word not ending in a
     * hyphen continuation.
     */
    @Test
    fun shouldAppendAutoSpace_requiresSettingAndNoHyphenTail() {
        assertTrue(shouldAppendAutoSpace(isAutoSpaceEnabled = true, committedText = "tâi-gí"))
        assertFalse(
            "setting off",
            shouldAppendAutoSpace(isAutoSpaceEnabled = false, committedText = "tâi-gí"),
        )
        assertFalse(
            "trailing hyphen = 連字 continuation, keep composing",
            shouldAppendAutoSpace(isAutoSpaceEnabled = true, committedText = "tâi-"),
        )
    }

    /** Either setting spaces a candidate commit. Mirrors iOS `testINVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS_eitherSettingSpaces`. */
    @Test
    fun INVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS_eitherSettingSpaces() {
        assertTrue(spacesCandidateCommits(isAutoSpaceEnabled = true, isOutputBothScripts = false))
        assertTrue(
            "brackets on, Auto-Space off",
            spacesCandidateCommits(isAutoSpaceEnabled = false, isOutputBothScripts = true),
        )
        assertTrue(spacesCandidateCommits(isAutoSpaceEnabled = true, isOutputBothScripts = true))
        assertFalse(
            "neither setting",
            spacesCandidateCommits(isAutoSpaceEnabled = false, isOutputBothScripts = false),
        )
    }

    /** A joiner takes the auto space's place outside English, unless the Space separator wants that space (`hōo ·guá`). */
    @Test
    fun joinerReplacesAutoSpace_exceptInEnglishAndUnderTheSpaceSeparator() {
        for (separator in listOf(SyllableSeparator.HYPHEN, SyllableSeparator.NONE)) {
            assertTrue(joinerReplacesAutoSpace(isEnglishMode = false, syllableSeparator = separator))
            assertFalse(joinerReplacesAutoSpace(isEnglishMode = true, syllableSeparator = separator))
        }
        assertFalse(joinerReplacesAutoSpace(isEnglishMode = false, syllableSeparator = SyllableSeparator.SPACE))
    }

    // INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN (behavioral-invariants.md §23)
    @Test
    fun INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN_predictionSwallowRequiresVerdictArmNoComposingNoSelectionAndSpace() {
        assertTrue(
            shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace = true,
                isAutoSpaceSwapArmed = true,
                isComposing = false,
                hasSelection = false,
                textBeforeCaret = "tsia̍h ",
            ),
        )
        assertFalse(
            "engine verdict must be true",
            shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace = false,
                isAutoSpaceSwapArmed = true,
                isComposing = false,
                hasSelection = false,
                textBeforeCaret = "tsia̍h ",
            ),
        )
        assertFalse(
            "auto-space arm and spacing setting must be active",
            shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace = true,
                isAutoSpaceSwapArmed = false,
                isComposing = false,
                hasSelection = false,
                textBeforeCaret = "tsia̍h ",
            ),
        )
        assertFalse(
            "must not swallow when composing is active",
            shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace = true,
                isAutoSpaceSwapArmed = true,
                isComposing = true,
                hasSelection = false,
                textBeforeCaret = "tsia̍h ",
            ),
        )
        assertFalse(
            "must not swallow when text is selected",
            shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace = true,
                isAutoSpaceSwapArmed = true,
                isComposing = false,
                hasSelection = true,
                textBeforeCaret = "tsia̍h ",
            ),
        )
        for (before in listOf(null, "", "tsia̍h")) {
            assertFalse(
                "must require space before caret: $before",
                shouldSwallowPredictionSpace(
                    swallowsPrecedingAutoSpace = true,
                    isAutoSpaceSwapArmed = true,
                    isComposing = false,
                    hasSelection = false,
                    textBeforeCaret = before,
                ),
            )
        }
    }
}
