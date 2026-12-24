// Main keyboard body Composable. A custom Layout block places keys row by row (solver widths,
// flex-shrink, flex-grow); touch dispatch goes through pointerInteropFilter ->
// KeyTouchCoordinator to match legacy KeyboardView.onTouchEvent 1:1.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.content.res.Configuration
import android.view.MotionEvent
import androidx.compose.foundation.background
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.Constraints
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.ime.popup.PopupHost
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyType
import com.siansiansu.taigikeyboard.ime.text.key.KeyVariation
import com.siansiansu.taigikeyboard.ime.theme.GoodTaigiWheelStyle
import com.siansiansu.taigikeyboard.ime.theme.KeyboardColorSettings
import com.siansiansu.taigikeyboard.ime.theme.getColorFromAttr

/**
 * Top-level keyboard body Composable. Consumes [KeyboardLayoutData] (P2) +
 * [KeyDimensions] (P2 solver output) and lays out one [KeyContent] per key
 * via a custom [Layout] block: per-key widths from [KeyboardLayoutSolver.keyWidth],
 * flex-shrink (fit overflowing rows), flex-grow (SPACE / number-pad keys absorb slack).
 * Rows have no side padding: like iOS, the outermost keys keep only their own margin.
 *
 * Touch dispatch is wired through `Modifier.pointerInteropFilter` into a
 * caller-supplied [KeyTouchCoordinator] so multi-pointer + popup hand-off
 * semantics match `KeyboardView.onTouchEvent` / `KeyView.onFlorisTouchEvent`
 * 1:1.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun KeyboardLayout(
    layoutData: KeyboardLayoutData,
    keyDimensions: KeyDimensions,
    appearance: KeyboardAppearance,
    keyVariation: KeyVariation,
    coordinator: KeyTouchCoordinator,
    popupHost: PopupHost,
    modifier: Modifier = Modifier,
    isPreview: Boolean = false,
    splitSpec: SplitLayoutSpec? = null,
) {
    var pressedKeyId by remember { mutableStateOf<Long?>(null) }
    val isSplit = splitSpec != null
    if (!isPreview) {
        LaunchedEffect(coordinator) {
            coordinator.onPressedKeyChanged = { pressedKeyId = it }
        }
        // Cancel any in-flight touch/popup when switching between split and unified layout
        // (harmless on initial composition; within-split hinge/width updates republish bounds in measure).
        LaunchedEffect(isSplit) {
            coordinator.cancelActiveKey()
        }
    }

    val context = LocalContext.current
    val themeColors = remember(context) { ThemePalette.from(context) }
    val themeBgColor = remember(context) { Color(getColorFromAttr(context, R.attr.keyboard_bgColor)) }
    // A custom background (solid or gradient) is painted once on the common parent —
    // `text_input_content` via KeyboardThemeSurfaceController in the IME, the preview
    // panel's column in the app — so the Compose body stays transparent and the surface
    // runs continuously candidate-bar -> keys. The adaptive default keeps the theme attr.
    val bgColor = if (appearance.colorSettings.background != null) Color.Transparent else themeBgColor

    val touchModifier = Modifier.pointerInteropFilter { event ->
        if (!isPreview) return@pointerInteropFilter coordinator.onMotionEvent(event)
        // Preview mode: visual pressed state only — no key dispatch.
        // Mirrors legacy KeyboardView.onPreviewTouchEvent.
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE -> {
                val hit = coordinator.previewHitTest(event.x.toInt(), event.y.toInt())
                if (hit != pressedKeyId) pressedKeyId = hit
                true
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                pressedKeyId = null
                true
            }
            else -> false
        }
    }

    val visibleRows = remember(layoutData, keyVariation) {
        layoutData.rows.map { row ->
            row.filter { keyVisible(it, keyVariation) }
        }
    }
    val rowSplits = remember(visibleRows, isSplit) {
        if (isSplit) visibleRows.map(SplitKeyboardPolicy::splitRow) else null
    }
    val renderedRows = remember(visibleRows, rowSplits) {
        rowSplits?.map { it.left + it.right } ?: visibleRows
    }

    Layout(
        modifier = modifier
            .background(bgColor)
            .then(touchModifier),
        content = {
            for ((rowIndex, row) in renderedRows.withIndex()) {
                for ((indexInRow, key) in row.withIndex()) {
                    KeyContent(
                        data = key,
                        mode = layoutData.mode,
                        keyboardLayoutType = appearance.keyboardLayoutType,
                        inputMode = appearance.inputMode,
                        caps = appearance.caps,
                        capsLock = appearance.capsLock,
                        isNasalMarkerUppercaseEnabled = appearance.isNasalMarkerUppercaseEnabled,
                        isComposing = appearance.isComposing,
                        isFullWidthPunctuation = appearance.isFullWidthPunctuation,
                        imeOptions = appearance.imeOptions,
                        confirmKeyLabel = appearance.confirmKeyLabel,
                        colors = appearance.colorSettings,
                        typeface = appearance.typeface,
                        fontSizeScale = appearance.keyFontSizeScale,
                        cornerRadiusDp = appearance.keyCornerRadius,
                        borderWidthDp = appearance.keyBorderWidth,
                        shadowIntensity = appearance.keyShadowIntensity,
                        isPreview = isPreview,
                        pressed = pressedKeyId == idFor(rowIndex, indexInRow),
                        themeColors = themeColors,
                        hasCustomCallouts = layoutData.mode == KeyboardMode.CHARACTERS && key.label in appearance.customCalloutLabels,
                    )
                }
            }
        },
    ) { measurables, constraints ->
        val containerWidth = constraints.maxWidth
        val rowHeight = keyDimensions.desiredKeyHeight
        val cellSlotHeight = rowHeight + 2 * keyDimensions.keyMarginV
        val totalHeight = cellSlotHeight * renderedRows.size

        // Walk measurables in row-major order, slicing per row (and per left/right half when split).
        val placements = ArrayList<Placement>(measurables.size)
        val resolvedBounds = ArrayList<KeyBounds>(measurables.size)
        var measurableCursor = 0
        if (splitSpec == null || rowSplits == null) {
            for ((rowIndex, row) in renderedRows.withIndex()) {
                val rowMeasurables = measurables.subList(measurableCursor, measurableCursor + row.size)
                measurableCursor += row.size
                val rowResult = placeRowSegment(
                    row = row,
                    rowIndex = rowIndex,
                    keyIdOffset = 0,
                    rowMeasurables = rowMeasurables,
                    keyDimensions = keyDimensions,
                    rowTop = rowIndex * cellSlotHeight,
                    keyboardLayoutType = appearance.keyboardLayoutType,
                    mode = layoutData.mode,
                    segmentWidth = containerWidth,
                    segmentOffsetX = 0,
                    rootWidth = containerWidth,
                    align = RowSegmentAlign.CENTER,
                    stretchFirstToEdge = true,
                    stretchLastToEdge = true,
                )
                placements.addAll(rowResult.placements)
                resolvedBounds.addAll(rowResult.bounds)
            }
        } else {
            for ((rowIndex, split) in rowSplits.withIndex()) {
                val rowTop = rowIndex * cellSlotHeight
                val leftSize = split.left.size
                val rightSize = split.right.size
                val leftMeasurables = measurables.subList(measurableCursor, measurableCursor + leftSize)
                val rightMeasurables = measurables.subList(measurableCursor + leftSize, measurableCursor + leftSize + rightSize)
                measurableCursor += leftSize + rightSize

                val leftResult = placeRowSegment(
                    row = split.left,
                    rowIndex = rowIndex,
                    keyIdOffset = 0,
                    rowMeasurables = leftMeasurables,
                    keyDimensions = keyDimensions,
                    rowTop = rowTop,
                    keyboardLayoutType = appearance.keyboardLayoutType,
                    mode = layoutData.mode,
                    segmentWidth = splitSpec.leftHalfWidth,
                    segmentOffsetX = 0,
                    rootWidth = containerWidth,
                    align = RowSegmentAlign.START,
                    stretchFirstToEdge = true,
                    stretchLastToEdge = false,
                )
                val rightResult = placeRowSegment(
                    row = split.right,
                    rowIndex = rowIndex,
                    keyIdOffset = leftSize,
                    rowMeasurables = rightMeasurables,
                    keyDimensions = keyDimensions,
                    rowTop = rowTop,
                    keyboardLayoutType = appearance.keyboardLayoutType,
                    mode = layoutData.mode,
                    segmentWidth = splitSpec.rightHalfWidth,
                    segmentOffsetX = splitSpec.rightHalfOffsetX,
                    rootWidth = containerWidth,
                    align = RowSegmentAlign.END,
                    stretchFirstToEdge = false,
                    stretchLastToEdge = true,
                )
                placements.addAll(leftResult.placements)
                placements.addAll(rightResult.placements)
                resolvedBounds.addAll(leftResult.bounds)
                resolvedBounds.addAll(rightResult.bounds)
            }
        }

        coordinator.updateBounds(
            newBounds = resolvedBounds,
            keyboardWidth = containerWidth,
            desiredKeyWidth = keyDimensions.desiredKeyWidth,
            desiredKeyHeight = keyDimensions.desiredKeyHeight,
            isSplit = isSplit,
        )

        layout(containerWidth, totalHeight) {
            for (p in placements) {
                p.placeable.placeRelative(p.x, p.y)
            }
        }
    }
}

/** Resolved placement of a single key composable. */
private data class Placement(
    val placeable: androidx.compose.ui.layout.Placeable,
    val x: Int,
    val y: Int,
)

private data class RowLayoutResult(
    val placements: List<Placement>,
    val bounds: List<KeyBounds>,
)

internal enum class RowSegmentAlign { START, CENTER, END }

internal data class KeyPlacementSpec(
    val keyLeft: Int,
    val width: Int,
    val hitLeft: Int,
    val hitRight: Int,
    val isFirstInRow: Boolean,
    val isLastInRow: Boolean,
)

/**
 * Pure per-segment flex solver (FlexboxLayout-style):
 *
 * - sum solver widths ([KeyboardLayoutSolver.keyWidth]) plus margins
 * - if overflow: shrink keys with `flexShrink == 1` proportionally
 * - if underflow: distribute slack evenly across keys with `flexGrow == 1`
 *   (SPACE in letter / symbol modes, every key on a number pad); with nothing to
 *   grow, align the segment within [segmentWidth] according to [align].
 *
 * Hit-box extends outward to `0` / [rootWidth] only for keys that actually sit on
 * the outer window edges ([stretchFirstToEdge] / [stretchLastToEdge]); inner keys
 * adjacent to a split center gap keep only their `keyMarginH` band so the gap
 * remains dead.
 */
@Suppress("LongParameterList")
internal fun solveRowSegment(
    row: List<KeyData>,
    segmentWidth: Int,
    segmentOffsetX: Int,
    rootWidth: Int,
    align: RowSegmentAlign,
    stretchFirstToEdge: Boolean,
    stretchLastToEdge: Boolean,
    keyDimensions: KeyDimensions,
    keyboardLayoutType: String,
    mode: KeyboardMode,
): List<KeyPlacementSpec> {
    val n = row.size
    if (n == 0) return emptyList()

    val keyMarginH = keyDimensions.keyMarginH
    val rawWidths = IntArray(n) {
        KeyboardLayoutSolver.keyWidth(row[it].code, mode, keyboardLayoutType, keyDimensions)
    }
    val cellWidthsWithMargins = IntArray(n) { rawWidths[it] + 2 * keyMarginH }
    var totalWidth = cellWidthsWithMargins.sum()

    if (totalWidth > segmentWidth) {
        val shrinkable = ArrayList<Int>(n)
        var shrinkableSum = 0
        for (i in 0 until n) {
            if (flexShrinkFor(row[i], mode, keyboardLayoutType, keyDimensions.isLandscape, keyDimensions.isSplit) == 1f) {
                shrinkable.add(i)
                shrinkableSum += rawWidths[i]
            }
        }
        if (shrinkable.isNotEmpty() && shrinkableSum > 0) {
            val overflow = totalWidth - segmentWidth
            val ratio = overflow.toFloat() / shrinkableSum
            for (i in shrinkable) {
                val shrink = (rawWidths[i] * ratio).toInt()
                rawWidths[i] = (rawWidths[i] - shrink).coerceAtLeast(1)
                cellWidthsWithMargins[i] = rawWidths[i] + 2 * keyMarginH
            }
            totalWidth = cellWidthsWithMargins.sum()
        }
    } else if (totalWidth < segmentWidth) {
        val growable = ArrayList<Int>(n)
        for (i in 0 until n) {
            if (flexGrowFor(row[i], mode) == 1f) growable.add(i)
        }
        if (growable.isNotEmpty()) {
            val slack = segmentWidth - totalWidth
            val perKey = slack / growable.size
            val remainder = slack - perKey * growable.size
            for ((idx, i) in growable.withIndex()) {
                val extra = perKey + if (idx == growable.size - 1) remainder else 0
                rawWidths[i] += extra
                cellWidthsWithMargins[i] += extra
            }
            totalWidth = cellWidthsWithMargins.sum()
        }
    }

    val slack = (segmentWidth - totalWidth).coerceAtLeast(0)
    var xCursor = segmentOffsetX + when (align) {
        RowSegmentAlign.START -> 0
        RowSegmentAlign.CENTER -> slack / 2
        RowSegmentAlign.END -> slack
    }

    val specs = ArrayList<KeyPlacementSpec>(n)
    for (i in 0 until n) {
        val width = rawWidths[i]
        val keyLeft = xCursor + keyMarginH
        val isFirst = stretchFirstToEdge && i == 0
        val isLast = stretchLastToEdge && i == n - 1
        val hitLeft = if (isFirst) 0 else keyLeft - keyMarginH
        val hitRight = if (isLast) rootWidth else keyLeft + width + keyMarginH
        specs.add(
            KeyPlacementSpec(
                keyLeft = keyLeft,
                width = width,
                hitLeft = hitLeft,
                hitRight = hitRight,
                isFirstInRow = isFirst,
                isLastInRow = isLast,
            ),
        )
        xCursor += width + 2 * keyMarginH
    }
    return specs
}

@Suppress("LongParameterList")
private fun androidx.compose.ui.layout.MeasureScope.placeRowSegment(
    row: List<KeyData>,
    rowIndex: Int,
    keyIdOffset: Int,
    rowMeasurables: List<Measurable>,
    keyDimensions: KeyDimensions,
    rowTop: Int,
    keyboardLayoutType: String,
    mode: KeyboardMode,
    segmentWidth: Int,
    segmentOffsetX: Int,
    rootWidth: Int,
    align: RowSegmentAlign,
    stretchFirstToEdge: Boolean,
    stretchLastToEdge: Boolean,
): RowLayoutResult {
    val specs = solveRowSegment(
        row = row,
        segmentWidth = segmentWidth,
        segmentOffsetX = segmentOffsetX,
        rootWidth = rootWidth,
        align = align,
        stretchFirstToEdge = stretchFirstToEdge,
        stretchLastToEdge = stretchLastToEdge,
        keyDimensions = keyDimensions,
        keyboardLayoutType = keyboardLayoutType,
        mode = mode,
    )
    if (specs.isEmpty()) return RowLayoutResult(emptyList(), emptyList())

    val keyMarginV = keyDimensions.keyMarginV
    val height = keyDimensions.desiredKeyHeight
    val keyTop = rowTop + keyMarginV
    val hitTop = keyTop - keyMarginV
    val hitBottom = keyTop + height + keyMarginV
    val placements = ArrayList<Placement>(specs.size)
    val bounds = ArrayList<KeyBounds>(specs.size)
    for (i in specs.indices) {
        val spec = specs[i]
        val placeable = rowMeasurables[i].measure(
            Constraints.fixed(spec.width, height),
        )
        placements.add(Placement(placeable, spec.keyLeft, keyTop))
        bounds.add(
            KeyBounds(
                keyId = idFor(rowIndex, keyIdOffset + i),
                data = row[i],
                visible = Bounds(spec.keyLeft, keyTop, spec.keyLeft + spec.width, keyTop + height),
                hit = Bounds(spec.hitLeft, hitTop, spec.hitRight, hitBottom),
                rowIndex = rowIndex,
                isFirstInRow = spec.isFirstInRow,
                isLastInRow = spec.isLastInRow,
            ),
        )
    }
    return RowLayoutResult(placements, bounds)
}

private fun flexShrinkFor(
    key: KeyData,
    mode: KeyboardMode,
    keyboardLayoutType: String,
    isLandscape: Boolean,
    isSplit: Boolean,
): Float =
    when (mode) {
        KeyboardMode.NUMERIC, KeyboardMode.NUMERIC_ADVANCED,
        KeyboardMode.PHONE, KeyboardMode.PHONE2,
        -> 1f
        else -> if (KeyboardLayoutSolver.isFixedWidth(key.code, keyboardLayoutType, isLandscape, isSplit)) 0f else 1f
    }

private fun flexGrowFor(
    key: KeyData,
    mode: KeyboardMode,
): Float =
    when (mode) {
        // Number pads have no SPACE: every key grows so each row still spans the full width.
        KeyboardMode.NUMERIC, KeyboardMode.PHONE, KeyboardMode.PHONE2 -> 1f
        KeyboardMode.NUMERIC_ADVANCED -> when (key.type) {
            KeyType.NUMERIC -> 1f
            else -> 0f
        }
        else -> when (key.code) {
            KeyCode.SPACE -> 1f
            else -> 0f
        }
    }

/**
 * Visibility predicate — direct port of `KeyView.updateVisibility`. ALL is
 * always visible; NORMAL is visible for NORMAL/PASSWORD variation; otherwise
 * exact match required.
 */
internal fun keyVisible(
    key: KeyData,
    keyVariation: KeyVariation,
): Boolean {
    if (key.variation == KeyVariation.ALL) return true
    if (key.variation == KeyVariation.NORMAL &&
        (keyVariation == KeyVariation.NORMAL || keyVariation == KeyVariation.PASSWORD)
    ) {
        return true
    }
    return key.variation == keyVariation
}

/** Stable per-key identity within a single layout. (rowIndex, indexInRow)
 *  is unique by construction — keying on `KeyData.code` would collide for
 *  TPS / MOE2 layouts that contain multiple `code == 0` placeholder keys
 *  in the same row (each carries distinct popup variants). */
internal fun idFor(
    rowIndex: Int,
    indexInRow: Int,
): Long = (rowIndex.toLong() shl 32) or (indexInRow.toLong() and 0xFFFFFFFFL)

/**
 * Aggregates the runtime appearance + caps + composing state the keyboard
 * needs at render time. Resolved on the IME side once per push so per-key
 * Composables stay pure renderers of state. Mirrors the Phase B
 * `CandidateDisplayParams` snapshot pattern.
 */
data class KeyboardAppearance(
    val keyboardLayoutType: String,
    val inputMode: String,
    val caps: Boolean,
    val capsLock: Boolean,
    /** Nasal mark in POJ capitals (§53): the `nn` key shows ᴺ under caps only while it is ᴺ. */
    val isNasalMarkerUppercaseEnabled: Boolean,
    val isComposing: Boolean,
    /** Layout-facing punctuation width (`PrefHelper.isFullWidthPunctuation`); lights 文/A and the `、` slot. */
    val isFullWidthPunctuation: Boolean,
    /** GoodTaigi's fixed grid blanks the 文/A key where the other layouts drop it. */
    val isScriptToggleAvailable: Boolean,
    val imeOptions: Int,
    val confirmKeyLabel: String,
    val colorSettings: KeyboardColorSettings,
    val typeface: android.graphics.Typeface,
    val keyFontSizeScale: Float,
    val keyCornerRadius: Float,
    val keyBorderWidth: Float,
    /** Per-key drop-shadow intensity (0 = none, 1..4 grow). Resolved from the
     *  active theme; flat for the legacy/default theme. Mirrors iOS
     *  ThemeAppearance.keyShadowIntensity. */
    val keyShadowIntensity: Float,
    /** Drives [KeyboardLayoutSolver.solveKeyDimensions] inside
     *  [KeyboardImeRoot]. Surfaced through appearance because per-key
     *  dimensions only need to change when the theme's height flips — not on
     *  per-keystroke recomposition. */
    val keyHeightScale: Float,
    /** Scales the candidate bar with its text ([KeyDimensions.smartbarHeightFactor]). */
    val candidateTextSizeScale: Float,
    val goodTaigiWheelStyle: GoodTaigiWheelStyle,
    /**
     * Board labels of the letter keys the shown custom layout gives their own long-press list
     * ([com.siansiansu.taigikeyboard.ime.settings.PrefHelper.customCalloutLabels]); their MOE / TPS hint hides.
     */
    val customCalloutLabels: Set<String> = emptySet(),
) {
    companion object {
        /** Confirm-key label per input mode (used by KeyView). Keycap content, not app chrome — not i18n. */
        fun confirmKeyLabel(
            inputMode: String,
            isHanjiFirst: Boolean,
        ): String =
            when {
                inputMode == "tps" || isHanjiFirst -> "選"
                inputMode == "poj" -> "soán"
                else -> "suán"
            }
    }
}

/** Detect landscape orientation — used inside [KeyboardImeRoot] when solving
 *  [KeyDimensionsInput.isLandscape] and inside the settings preview panel. */
@Composable
fun isLandscape(): Boolean = LocalConfiguration.current.orientation == Configuration.ORIENTATION_LANDSCAPE
