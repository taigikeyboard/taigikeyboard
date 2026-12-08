package com.siansiansu.taigikeyboard.ime.text.keyboard

import com.siansiansu.taigikeyboard.ime.settings.OneHandedMode
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import kotlin.math.roundToInt

/**
 * Horizontal span of a vertical display hinge / fold in keyboard-window px.
 * A zero-width flexible fold has `leftPx == rightPx` (`widthPx == 0`).
 */
data class VerticalFoldBounds(
    val leftPx: Int,
    val rightPx: Int,
) {
    val widthPx: Int get() = (rightPx - leftPx).coerceAtLeast(0)
}

/**
 * Resolved geometry for a split keyboard: flush-left key half, empty center
 * gap over the fold / reach zone, and flush-right key half.
 */
data class SplitLayoutSpec(
    val leftHalfWidth: Int,
    val gapWidth: Int,
    val rightHalfWidth: Int,
) {
    /** Combined width fed into [KeyboardLayoutSolver.solveKeyDimensions] so
     *  both halves share equal letter-slot widths (2 × the narrower half).
     *  For symmetric halves this equals `leftHalfWidth + rightHalfWidth`; for
     *  an off-center hinge the wider half keeps inner slack instead of showing
     *  two different key widths across the same row. */
    val effectiveKeyAreaWidth: Int get() = 2 * minOf(leftHalfWidth, rightHalfWidth)

    /** X origin of the right half inside the keyboard container. */
    val rightHalfOffsetX: Int get() = leftHalfWidth + gapWidth
}

/** One row partitioned into left and right halves for split rendering. */
data class SplitRow(
    val left: List<KeyData>,
    val right: List<KeyData>,
)

/** Next `(oneHandedMode, isSplitEnabled)` pair after tapping the Split callout button. */
data class SplitToggleState(
    val oneHandedMode: OneHandedMode,
    val isSplitEnabled: Boolean,
)

/**
 * Pure policy and geometry math for foldable / wide-screen split keyboards.
 * No Android framework imports so every rule stays JVM-unit-testable.
 */
object SplitKeyboardPolicy {
    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Layout/SplitKeyboardTrigger.swift
    // minimumKeyboardWidth and minimumScreenSmallestSide. Drift causes silent divergence.
    const val MIN_SPLIT_CONTAINER_WIDTH_DP = 600f
    const val LARGE_SCREEN_SW_DP = 600

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Layout/SplitKeyboardLayout.swift
    // minimumGapFraction, minimumGapWidth, maximumHalfWidth and minimumHalfWidth. Drift causes silent divergence.
    const val MIN_SPLIT_GAP_FRACTION = 0.18f
    const val MIN_SPLIT_GAP_DP = 96f
    const val MAX_SPLIT_HALF_WIDTH_DP = 300f
    const val MIN_SPLIT_HALF_WIDTH_DP = 180f

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Layout/SplitKeyboardLayout.swift
    // minimumSpaceRepeatIndex. Drift causes silent divergence.
    const val MIN_SPACE_REPEAT_INDEX = 4

    // Android-only: hinge clearance padding and height breakpoint (iOS covers its current foldable via size).
    const val HINGE_PADDING_DP = 12f
    const val COMPACT_LANDSCAPE_HEIGHT_DP = 500

    /** Split applies only to character and symbol keyboards; numeric/phone pads stay compact. */
    fun isSplittableMode(mode: KeyboardMode): Boolean =
        when (mode) {
            KeyboardMode.CHARACTERS,
            KeyboardMode.SYMBOLS,
            KeyboardMode.SYMBOLS2,
            -> true
            KeyboardMode.NUMERIC,
            KeyboardMode.NUMERIC_ADVANCED,
            KeyboardMode.PHONE,
            KeyboardMode.PHONE2,
            KeyboardMode.CLIPBOARD,
            -> false
        }

    /**
     * True when the current window is wide enough for thumb splitting (`>= 600dp`)
     * AND either a vertical fold is present (unfolded book-style foldable / wide
     * clamshell) or the screen itself is a large screen (`sw >= 600dp`, covering
     * unfolded foldables rotated 90° and tablets). Phone landscape stays false.
     */
    fun isSplitEligible(
        containerWidthPx: Int,
        density: Float,
        smallestScreenWidthDp: Int,
        verticalFold: VerticalFoldBounds?,
    ): Boolean {
        if (containerWidthPx <= 0 || density <= 0f) return false
        val containerWidthDp = containerWidthPx / density
        return containerWidthDp >= MIN_SPLIT_CONTAINER_WIDTH_DP &&
            (verticalFold != null || smallestScreenWidthDp >= LARGE_SCREEN_SW_DP)
    }

    /**
     * Resolves [SplitLayoutSpec] for the current window and user preferences, or
     * `null` when unified full-width layout applies. One-handed mode takes
     * precedence over split while active without clearing the split preference.
     *
     * [verticalFold] comes from WindowManager in window coordinates; [containerWindowLeftPx]
     * translates it into key-area-local coordinates so an inset container stays aligned
     * with the hinge. Returns `null` rather than drawing keys over the hinge if clearing
     * it would shrink either half below [MIN_SPLIT_HALF_WIDTH_DP].
     */
    fun resolveSplitSpec(
        containerWidthPx: Int,
        density: Float,
        smallestScreenWidthDp: Int,
        verticalFold: VerticalFoldBounds?,
        isSplitEnabled: Boolean,
        oneHandedMode: OneHandedMode,
        mode: KeyboardMode,
        containerWindowLeftPx: Int = 0,
    ): SplitLayoutSpec? {
        if (!isSplitEnabled) return null
        if (oneHandedMode != OneHandedMode.OFF) return null
        if (!isSplittableMode(mode)) return null

        val localFold =
            verticalFold
                ?.let {
                    VerticalFoldBounds(
                        leftPx = it.leftPx - containerWindowLeftPx,
                        rightPx = it.rightPx - containerWindowLeftPx,
                    )
                }?.takeIf { it.rightPx > 0 && it.leftPx < containerWidthPx }

        if (!isSplitEligible(containerWidthPx, density, smallestScreenWidthDp, localFold)) return null

        val minHalfPx = (MIN_SPLIT_HALF_WIDTH_DP * density).roundToInt()
        val maxHalfPx = (MAX_SPLIT_HALF_WIDTH_DP * density).roundToInt()
        val minGapPx = maxOf(
            (containerWidthPx * MIN_SPLIT_GAP_FRACTION).roundToInt(),
            (MIN_SPLIT_GAP_DP * density).roundToInt(),
        )
        val capGapPx = (containerWidthPx - 2 * maxHalfPx).coerceAtLeast(0)
        val padPx = (HINGE_PADDING_DP * density).roundToInt()
        val hingeClearancePx =
            if (localFold != null && localFold.widthPx > 0) {
                localFold.widthPx + 2 * padPx
            } else {
                0
            }
        val maxAllowedGapPx = (containerWidthPx - 2 * minHalfPx).coerceAtLeast(0)
        if (maxAllowedGapPx <= 0) return null

        if (localFold != null) {
            val foldLeft = (localFold.leftPx - padPx).coerceAtLeast(0)
            val foldRight = (localFold.rightPx + padPx).coerceAtMost(containerWidthPx)
            if (foldLeft < minHalfPx || containerWidthPx - foldRight < minHalfPx) {
                return null
            }

            val gapPx = maxOf(minGapPx, capGapPx, hingeClearancePx).coerceAtMost(maxAllowedGapPx)
            var leftHalf = (containerWidthPx - gapPx) / 2
            var rightHalf = containerWidthPx - leftHalf - gapPx
            if (leftHalf > foldLeft || containerWidthPx - rightHalf < foldRight) {
                leftHalf = minOf(leftHalf, foldLeft)
                rightHalf = minOf(rightHalf, containerWidthPx - foldRight)
            }
            return SplitLayoutSpec(
                leftHalfWidth = leftHalf,
                gapWidth = containerWidthPx - leftHalf - rightHalf,
                rightHalfWidth = rightHalf,
            )
        }

        val gapPx = maxOf(minGapPx, capGapPx).coerceAtMost(maxAllowedGapPx)
        val leftHalf = (containerWidthPx - gapPx) / 2
        val rightHalf = containerWidthPx - leftHalf - gapPx
        return SplitLayoutSpec(
            leftHalfWidth = leftHalf,
            gapWidth = gapPx,
            rightHalfWidth = rightHalf,
        )
    }

    /**
     * Splits a visible row into left and right halves.
     *
     * - Bottom rows whose spacebar sits within `spaceIndex <= max(ceil(size/2), 4)`
     *   duplicate `KeyCode.SPACE` at the inner edge of both halves so either thumb can reach it.
     *   Every non-TPS bottom row has at most 4 keys before `SPACE` (including 6-key URL/email
     *   rows on PhahTaigi / MOE1 with Globe enabled and `KeyCode.TRANSLATE` removed under
     *   Romanization Only).
     * - Odd-length non-`SPACE` rows of at least 3 keys (such as the 9-key Shift–Delete row with
     *   `v`/its positional equivalent at the center, 9-key QWERTY home rows with `g`, and 9-key
     *   symbol bottom rows) repeat the center key on both halves, matching Gboard's foldable layout.
     * - Even rows and late-`SPACE` rows (TPS's 9-key or 10-key bottom row where `SPACE` sits at
     *   index `6` without Globe or `7` with Globe) split cleanly at `ceil(size / 2)` without
     *   duplication.
     */
    fun splitRow(row: List<KeyData>): SplitRow {
        if (row.isEmpty()) return SplitRow(emptyList(), emptyList())
        val midSplit = (row.size + 1) / 2
        val spaceIndex = row.indexOfFirst { it.code == KeyCode.SPACE }
        if (spaceIndex in 0..maxOf(midSplit, MIN_SPACE_REPEAT_INDEX)) {
            return SplitRow(
                left = row.subList(0, spaceIndex + 1),
                right = row.subList(spaceIndex, row.size),
            )
        }
        if (spaceIndex < 0 && row.size >= 3 && row.size % 2 == 1) {
            return SplitRow(
                left = row.subList(0, midSplit),
                right = row.subList(midSplit - 1, row.size),
            )
        }
        return SplitRow(
            left = row.subList(0, midSplit),
            right = row.subList(midSplit, row.size),
        )
    }

    /**
     * Landscape shrinks key height (`0.85×`) only on short screens (`< 500dp`) or when
     * unsplit, so tall unfolded foldables (e.g. ~864×864dp) keep full portrait key height
     * in split mode.
     */
    fun useCompactLandscapeHeight(
        isLandscape: Boolean,
        isSplit: Boolean,
        screenHeightDp: Int,
    ): Boolean = isLandscape && (!isSplit || screenHeightDp < COMPACT_LANDSCAPE_HEIGHT_DP)

    /**
     * Computes the next preference state after tapping the toolbar Split callout cell.
     * Turns split off when currently split; otherwise clears one-handed mode and enables split.
     */
    fun nextSplitToggleState(
        oneHandedMode: OneHandedMode,
        isSplitEnabled: Boolean,
    ): SplitToggleState =
        if (oneHandedMode == OneHandedMode.OFF && isSplitEnabled) {
            SplitToggleState(OneHandedMode.OFF, isSplitEnabled = false)
        } else {
            SplitToggleState(OneHandedMode.OFF, isSplitEnabled = true)
        }
}
