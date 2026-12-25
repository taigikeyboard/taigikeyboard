// region Shared-Core Candidate
// Pure logic, Kotlin stdlib only. Eligible for cross-platform extraction.
// endregion

package com.siansiansu.taigikeyboard.ime.text.keyboard

import kotlin.math.abs

// Space-bar flick: a quick left or right flick on the space bar switches between English and the
// Taigi input mode used last. Pure value logic with no Android framework dependencies.
// CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Actions/SpaceFlick.swift:SpaceFlick.
// Drift causes silent divergence.
internal object SpaceFlick {
    /** Horizontal travel a flick needs, in dp: about one letter key on a phone. */
    const val MINIMUM_TRAVEL_DP: Float = 40f

    /** A finger still down after this long is no flick (matches iOS `maximumDuration = 0.3`). */
    const val MAXIMUM_DURATION_MS: Long = 300L

    /** The horizontal travel must be at least this many times the vertical one. */
    const val HORIZONTAL_DOMINANCE: Float = 2f

    const val ENGLISH_MODE: String = "english"
    const val DEFAULT_TAIGI_MODE: String = "tl"

    private val TAIGI_MODES: Set<String> = setOf("tl", "poj", "tps")

    /**
     * Whether a touch that went down at ([startX], [startY]) and is at ([endX], [endY])
     * [durationMs] later is a flick; false for a tap, a slow drag, or a mostly vertical move.
     * Only the two ends count, so a finger that comes back to where it started made none.
     */
    fun isFlick(
        startX: Float,
        startY: Float,
        endX: Float,
        endY: Float,
        durationMs: Long,
        minimumTravelPx: Float,
    ): Boolean {
        if (durationMs < 0L || durationMs > MAXIMUM_DURATION_MS || minimumTravelPx <= 0f) return false
        val horizontal = abs(endX - startX)
        val vertical = abs(endY - startY)
        return horizontal >= minimumTravelPx && horizontal >= vertical * HORIZONTAL_DOMINANCE
    }

    /**
     * The mode a flick switches to: English from any Taigi mode, and from English the Taigi mode
     * used last (`PrefHelper.lastTaigiInputMode`), falling back to Tâi-lô when invalid or English.
     */
    fun toggledMode(
        current: String,
        lastTaigi: String,
    ): String {
        if (current != ENGLISH_MODE) return ENGLISH_MODE
        return if (lastTaigi in TAIGI_MODES) lastTaigi else DEFAULT_TAIGI_MODE
    }
}

/**
 * State machine of one touch on the space bar when space-bar flick is enabled.
 *
 * Encodes mutual exclusion in [TouchOutcome]: every touch ends as [TouchOutcome.SPACE],
 * [TouchOutcome.FLICK], or [TouchOutcome.NONE] — never both a space and a switch.
 */
internal class SpaceFlickTracker(
    private val minimumTravelPx: Float,
) {
    enum class Phase {
        IDLE,
        PENDING,
        ARMED,
    }

    enum class TouchOutcome {
        SPACE,
        FLICK,
        NONE,
    }

    var phase: Phase = Phase.IDLE
        private set

    var hasDriftedOffKey: Boolean = false
        private set

    private var startX: Float = 0f
    private var startY: Float = 0f
    private var startTimeMs: Long = 0L

    /** Starts tracking when the touch goes down on the space bar with flicks allowed. */
    fun begin(
        isOnSpaceBar: Boolean,
        isAllowed: Boolean,
        x: Float,
        y: Float,
        timeMs: Long,
    ): Boolean {
        hasDriftedOffKey = false
        if (!isOnSpaceBar || !isAllowed) {
            phase = Phase.IDLE
            return false
        }
        phase = Phase.PENDING
        startX = x
        startY = y
        startTimeMs = timeMs
        return true
    }

    /** Records a pointer move; returns true only on the move that transitions to [Phase.ARMED]. */
    fun move(
        x: Float,
        y: Float,
        timeMs: Long,
        driftedOffKey: Boolean = false,
    ): Boolean {
        if (phase == Phase.IDLE) return false
        if (driftedOffKey) hasDriftedOffKey = true
        if (phase == Phase.PENDING &&
            SpaceFlick.isFlick(startX, startY, x, y, timeMs - startTimeMs, minimumTravelPx)
        ) {
            phase = Phase.ARMED
            return true
        }
        return false
    }

    /** Abandons the current touch (long-press claimed it or the touch was cancelled). */
    fun cancel() {
        phase = Phase.IDLE
    }

    /** Whether a multi-touch handoff at [timeMs] may commit a space for this touch. */
    fun shouldCommitSpaceOnInterrupt(timeMs: Long): Boolean = !hasDriftedOffKey && !(phase == Phase.ARMED && timeMs - startTimeMs > SpaceFlick.MAXIMUM_DURATION_MS)

    /** True once [timeMs] has passed the 300 ms flick window while this touch is still tracked. */
    fun isPastFlickWindow(timeMs: Long): Boolean = phase != Phase.IDLE && timeMs - startTimeMs > SpaceFlick.MAXIMUM_DURATION_MS

    /** True when the touch has moved more horizontally than vertically from its start point. */
    fun isHorizontalFromStart(
        x: Float,
        y: Float,
    ): Boolean = abs(x - startX) > abs(y - startY)

    /** Resolves the touch outcome on pointer up. */
    fun end(
        x: Float,
        y: Float,
        timeMs: Long,
        isAllowed: Boolean = true,
        isBlockedByLongPress: Boolean = false,
    ): TouchOutcome {
        val tracked = phase != Phase.IDLE
        val wasArmed = phase == Phase.ARMED
        val drifted = hasDriftedOffKey
        phase = Phase.IDLE
        hasDriftedOffKey = false
        if (isBlockedByLongPress) return TouchOutcome.NONE
        val durationMs = timeMs - startTimeMs
        if (tracked &&
            isAllowed &&
            SpaceFlick.isFlick(startX, startY, x, y, durationMs, minimumTravelPx)
        ) {
            return TouchOutcome.FLICK
        }
        if (drifted || (wasArmed && durationMs > SpaceFlick.MAXIMUM_DURATION_MS)) {
            return TouchOutcome.NONE
        }
        return TouchOutcome.SPACE
    }
}

/**
 * Performs a space-bar flick mode switch: blocked when an overlay panel is open; when composing,
 * commits the composition as it stands (no space, no TPS syllable boundary) and clears candidates
 * before switching modes.
 */
internal fun performSpaceFlickSwitch(
    isOverlayOpen: Boolean,
    isComposing: Boolean,
    commitCompositionWithoutSpace: () -> Unit,
    clearCandidates: () -> Unit,
    currentInputMode: String,
    lastTaigiInputMode: String,
    setInputMode: (String) -> Unit,
): Boolean {
    if (isOverlayOpen) return false
    if (isComposing) {
        commitCompositionWithoutSpace()
        clearCandidates()
    }
    setInputMode(SpaceFlick.toggledMode(currentInputMode, lastTaigiInputMode))
    return true
}
