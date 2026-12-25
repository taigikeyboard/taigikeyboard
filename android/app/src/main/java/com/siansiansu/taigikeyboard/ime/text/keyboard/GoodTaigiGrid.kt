// The GoodTaigi flick grid on the keyboard: its keys, the touch in progress and what a stroke does.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.graphics.CornerPathEffect
import android.graphics.Paint
import android.graphics.Path
import android.os.Handler
import android.os.Looper
import android.view.MotionEvent
import android.view.WindowManager
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.dimensionResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.round
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.engine.ContinuousCommitOutcome
import com.siansiansu.taigikeyboard.engine.LetterCase
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.AutoSpaceArmKind
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiPage
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiResult
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke
import com.siansiansu.taigikeyboard.ime.text.composing.ComposingManager
import com.siansiansu.taigikeyboard.ime.text.composing.clusters
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiTouchTracker.Phase
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiArrangement
import com.siansiansu.taigikeyboard.ime.theme.GoodTaigiWheelStyle
import com.siansiansu.taigikeyboard.ime.theme.getColorFromAttr
import com.siansiansu.taigikeyboard.ime.theme.isDarkArgb
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin

/**
 * The GoodTaigi page that takes the place of the key rows, null while they stay; [config] is the stored preference.
 * English and numbers keep the ordinary rows unless their flick pages are switched on.
 */
internal fun goodTaigiPage(
    config: String,
    mode: KeyboardMode,
    inputMode: String,
    isSplit: Boolean,
): GoodTaigiPage? =
    when {
        !config.startsWith("1") || isSplit -> null
        mode == KeyboardMode.CHARACTERS && inputMode != "english" -> GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI
        !GridSettings(config).hasFlickPages -> null
        mode == KeyboardMode.SYMBOLS -> GoodTaigiPage.GOOD_TAIGI_PAGE_NUMBER
        mode == KeyboardMode.CHARACTERS -> GoodTaigiPage.GOOD_TAIGI_PAGE_ENGLISH
        else -> null
    }

/**
 * The key rows shown in the grid's place. GoodTaigi's letters have no digits, so its symbol page opens with them;
 * a split keyboard shows the ordinary letters instead of the grid, so its symbol page is the ordinary one too.
 * CROSS-PLATFORM INVARIANT — mirrors iOS CustomLayoutService.keyboardLayout.
 */
internal fun KeyboardLayoutData.withGoodTaigiDigitRow(
    config: String,
    isSplit: Boolean,
): KeyboardLayoutData = if (digitRow.isEmpty() || isSplit || !config.startsWith("1")) this else copy(rows = listOf(digitRow) + rows)

/**
 * These dimensions with [rowCount] rows in the height of [originalCount], so that turning the page keeps the
 * keyboard's size, and the pixels the division leaves over.
 */
internal fun KeyDimensions.fittingRows(
    rowCount: Int,
    originalCount: Int,
): Pair<KeyDimensions, Int> {
    if (rowCount == originalCount) return this to 0
    val height = goodTaigiGridHeight(originalCount, this)
    return copy(desiredKeyHeight = height / rowCount - 2 * keyMarginV) to height % rowCount
}

/** The grid's height: that of the key rows it replaces, so switching layouts keeps the keyboard's size. */
internal fun goodTaigiGridHeight(
    rowCount: Int,
    dimensions: KeyDimensions,
): Int = rowCount * (dimensions.desiredKeyHeight + 2 * dimensions.keyMarginV)

// Unit steps of the eight directions (tap, then clockwise from east).
private val dx = listOf(0, 1, 1, 0, -1, -1, -1, 0, 1)
private val dy = listOf(0, 0, 1, 1, 1, 0, -1, -1, -1)

// Mirrors iOS GoodTaigiTouchTracker.minimumStep.
private val MINIMUM_STEP = 2.dp

@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun GoodTaigiGrid(
    ime: ImeKeyEventDispatcher,
    composer: ComposingManager,
    config: String,
    page: GoodTaigiPage,
    appearance: KeyboardAppearance,
    dimensions: KeyDimensions,
    rowCount: Int,
    left: Boolean,
) {
    val service = ime.taigikeyboard
    val raw by composer.rawInput.collectAsState()
    val mode = appearance.inputMode
    val minimumStep = with(LocalDensity.current) { MINIMUM_STEP.toPx() }
    val trail = rememberTrail(config)
    val session = remember(ime, config, page, mode, left, composer, minimumStep, trail) {
        GridSession(ime, showsCross = GridSettings(config).showsWheel, minimumStep, trail)
    }
    DisposableEffect(session) { onDispose { session.dispose() } }
    // The width of the other layouts' punctuation, not the lead script: 文/A flips only the width
    // where each candidate carries both scripts, and TPS is always full-width.
    val isFullWidth = service.prefs.isFullWidthPunctuation
    val settings = remember(config) { GridSettings(config) }
    val letterCase = LetterCase.from(appearance.caps, appearance.capsLock)
    val isNasalMarkerUppercase = appearance.isNasalMarkerUppercaseEnabled
    val request = remember(settings, raw, page, mode, left, isFullWidth, letterCase, isNasalMarkerUppercase) {
        settings.request(page, mode, raw, isFullWidth, left, letterCase, isNasalMarkerUppercase)
    }
    val gridHeight = goodTaigiGridHeight(rowCount, dimensions)

    fun key(i: Int) = settings.arrangement.keyAt(i, left, page) ?: -1
    Box(
        Modifier.pointerInteropFilter {
            session.touch(it, dimensions.containerWidth / 5f, gridHeight / 4f, request, ::key)
        },
    ) {
        GoodTaigiKeys(request, settings, appearance, dimensions, gridHeight, pressedKey = session.flick?.key)
        GestureOverlay(session, settings.showsWheel, appearance, Size(dimensions.containerWidth / 5f, gridHeight / 4f), Modifier.matchParentSize())
        session.flick?.let { flick ->
            val place = (0 until GOOD_TAIGI_KEYS).firstOrNull { key(it) == flick.key } ?: return@let
            FlickOverlay(flick, place, appearance, dimensions, Modifier.matchParentSize())
        }
        TrailOverlay(trail, appearance, Modifier.matchParentSize())
    }
}

/**
 * The grid of the theme editor's preview: a held key shows its wheel or bubble as on the keyboard,
 * and types nothing.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun GoodTaigiPreviewGrid(
    config: String,
    page: GoodTaigiPage,
    appearance: KeyboardAppearance,
    dimensions: KeyDimensions,
    rowCount: Int,
) {
    val settings = remember(config) { GridSettings(config) }
    val mode = appearance.inputMode
    val isFullWidth = appearance.isFullWidthPunctuation
    val request = remember(settings, page, mode, isFullWidth) { settings.request(page, mode, raw = "", isFullWidth, left = false) }
    val gridHeight = goodTaigiGridHeight(rowCount, dimensions)
    val minimumStep = with(LocalDensity.current) { MINIMUM_STEP.toPx() }
    val trail = rememberTrail(config)
    val gesture = remember(request, minimumStep, trail) { PreviewGesture(minimumStep, trail) }
    DisposableEffect(gesture) { onDispose { gesture.reset() } }
    Box(
        Modifier.pointerInteropFilter { event ->
            gesture.touch(event, dimensions.containerWidth / 5f, gridHeight / 4f, request) { i ->
                settings.arrangement.keyAt(i, false, page)?.takeUnless { it == SCRIPT_KEY && !appearance.isScriptToggleAvailable } ?: -1
            }
        },
    ) {
        GoodTaigiKeys(request, settings, appearance, dimensions, gridHeight, isPreview = true)
        GestureOverlay(gesture, settings.showsWheel, appearance, Size(dimensions.containerWidth / 5f, gridHeight / 4f), Modifier.matchParentSize())
        TrailOverlay(trail, appearance, Modifier.matchParentSize())
    }
}

/** The finger trail of a grid with [config]; null when it is off. */
@Composable
private fun rememberTrail(config: String): GoodTaigiTrailState? {
    val minimumStep = with(LocalDensity.current) { GoodTaigiTrail.MINIMUM_STEP.dp.toPx() }
    return remember(config, minimumStep) { if (GridSettings(config).showsTrail) GoodTaigiTrailState(minimumStep) else null }
}

@Composable
private fun TrailOverlay(
    trail: GoodTaigiTrailState?,
    appearance: KeyboardAppearance,
    modifier: Modifier,
) {
    if (trail == null) return
    val context = LocalContext.current
    // By the key text, not night mode: a custom theme looks the same in both.
    val keyText = appearance.colorSettings.keyTextColor ?: remember(context) { getColorFromAttr(context, R.attr.key_fgColor) }
    GoodTaigiTrailOverlay(trail, if (isDarkArgb(keyText)) GoodTaigiTrail.ON_LIGHT_KEYS else GoodTaigiTrail.ON_DARK_KEYS, modifier)
}

/** What [GestureOverlay] draws of the touch in progress. */
private interface GridGesture {
    val tracking: Boolean
    val choosing: Boolean
    val focused: Int
    val options: List<String>
    val labels: List<String>
    val picked: Int
    val preview: String

    /** Whether the wheel or the bubble shows the touch; the English and number pages have [FlickOverlay]. */
    val showsPreview: Boolean get() = true
    val x: Float
    val y: Float
}

/** The candidate panel, caret ruler, flick wheel or bubble of the touch in progress. */
@Composable
private fun GestureOverlay(
    session: GridGesture,
    showsWheel: Boolean,
    appearance: KeyboardAppearance,
    cell: Size,
    modifier: Modifier,
) {
    val context = LocalContext.current
    val paint = remember(appearance.typeface) {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            textAlign = Paint.Align.CENTER
            typeface = appearance.typeface
        }
    }
    // The key popup's colors: the theme's, else the attrs that follow light and dark mode.
    val palette = appearance.colorSettings.calloutPalette
    val panelColor = palette?.first ?: remember(context) { getColorFromAttr(context, R.attr.key_popup_bgColor) }
    val textColor = palette?.second ?: remember(context) { getColorFromAttr(context, R.attr.key_popup_fgColor) }
    val (highlightColor, highlightTextColor) = appearance.colorSettings.goodTaigiHighlight
    // The key popup's 1dp ring, so the wheel and the ruler stand out from keys of the same fill.
    val ringColor = remember(context) { getColorFromAttr(context, R.attr.key_popup_extended_shadowColor) }
    Canvas(modifier) {
        val canvas = drawContext.canvas.nativeCanvas
        val w = size.width / 5
        val h = size.height / 4

        if (session.choosing) {
            val column = size.width / 4
            paint.color = panelColor
            canvas.drawRect(0f, 0f, size.width, size.height, paint)
            session.options.forEachIndexed { i, label ->
                val x = (i % 4 + .5f) * column
                val y = (i / 4 + .5f) * h
                paint.drawLabel(canvas, label, Offset(x, y), h * .34f, column * .86f, textColor)
                if (i == session.focused % 16) {
                    paint.color = highlightColor
                    canvas.drawCircle(x, y + h * .36f, h * .06f, paint)
                }
            }
        } else if (session.tracking) {
            val y = (session.y - h).coerceIn(h / 2, size.height - h / 2)
            if (palette != null) {
                paint.color = ringColor
                canvas.drawRoundRect(w * .16f - density, y - h * .32f - density, size.width - w * .16f + density, y + h * .32f + density, 13 * density, 13 * density, paint)
            }
            paint.color = panelColor
            canvas.drawRoundRect(w * .16f, y - h * .32f, size.width - w * .16f, y + h * .32f, 12 * density, 12 * density, paint)
            for (j in 1..29) {
                val half = if (j % 5 == 0) h * .19f else h * .10f
                val x = w * .2f + (size.width - w * .4f) * j / 30
                paint.color = textColor
                paint.alpha = 150
                canvas.drawRect(x - density * .5f, y - half, x + density * .5f, y + half, paint)
            }
            paint.color = highlightColor
            val px = session.x.coerceIn(w * .2f, size.width - w * .2f)
            canvas.drawRect(px - 2 * density, y - h * .26f, px + 2 * density, y + h * .26f, paint)
        }
    }
    if (!session.choosing && !session.tracking && session.showsPreview && session.preview.isNotEmpty()) {
        FlickWheel(session, showsWheel, appearance.goodTaigiWheelStyle, cell, paint, panelColor, textColor, ringColor.takeIf { palette != null }, highlightColor, highlightTextColor)
    }
}

/**
 * The flick wheel, or the bubble of a key without one, above the finger. In a window of its own, as the
 * key popups are: over the top rows it reaches past the keyboard. It takes no touch.
 */
@Composable
private fun FlickWheel(
    session: GridGesture,
    showsWheel: Boolean,
    style: GoodTaigiWheelStyle,
    cell: Size,
    paint: Paint,
    panelColor: Int,
    textColor: Int,
    ringColor: Int?,
    highlightColor: Int,
    highlightTextColor: Int,
) {
    val isWheel = showsWheel && session.labels.size == 9 && session.labels.drop(1).any(String::isNotBlank)
    val radius = if (isWheel) GoodTaigiWheel.radius(cell) else cell.height * .48f
    val ring = with(LocalDensity.current) { 1.dp.toPx() }
    val half = radius + ring
    val position = remember(session, cell, half) {
        object : PopupPositionProvider {
            override fun calculatePosition(
                anchorBounds: IntRect,
                windowSize: IntSize,
                layoutDirection: LayoutDirection,
                popupContentSize: IntSize,
            ): IntOffset {
                val center = GoodTaigiWheel.center(Offset(session.x, session.y), half, cell)
                return anchorBounds.topLeft + (center - Offset(half, half)).round()
            }
        }
    }
    Popup(position, properties = wheelWindow) {
        Canvas(Modifier.size(with(LocalDensity.current) { (2 * half).toDp() })) {
            val canvas = drawContext.canvas.nativeCanvas

            fun text(
                label: String,
                x: Float,
                y: Float,
                fontSize: Float,
                maxWidth: Float,
                color: Int,
            ) = paint.drawLabel(canvas, label, Offset(x, y), fontSize, maxWidth, color)

            if (isWheel) {
                fun disc(
                    x: Float,
                    y: Float,
                    discRadius: Float,
                ) {
                    if (ringColor != null) {
                        paint.color = ringColor
                        canvas.drawCircle(x, y, discRadius + ring, paint)
                    }
                    paint.color = panelColor
                    canvas.drawCircle(x, y, discRadius, paint)
                }

                if (style != GoodTaigiWheelStyle.BEADS) disc(half, half, radius)
                if (style == GoodTaigiWheelStyle.SECTOR) {
                    if (session.picked in 1..8) {
                        paint.color = highlightColor
                        canvas.drawArc(half - radius, half - radius, half + radius, half + radius, (session.picked - 1) * 45 - 22.5f, 45f, true, paint)
                    }
                    paint.color = textColor
                    paint.alpha = 38
                    paint.strokeWidth = ring
                    for (j in 0..7) {
                        val angle = (j + .5f) * PI.toFloat() / 4
                        canvas.drawLine(half, half, half + radius * cos(angle), half + radius * sin(angle), paint)
                    }
                }
                for (j in 1..8) {
                    val label = session.labels.getOrElse(j) { "" }.trim()
                    val distance = if (j % 2 == 0) .52f else .74f
                    val cx = half + radius * dx[j] * distance
                    val cy = half + radius * dy[j] * distance
                    val isPicked = j == session.picked
                    if (style == GoodTaigiWheelStyle.BEADS && label.isNotEmpty()) disc(cx, cy, radius * .23f)
                    if (isPicked && style != GoodTaigiWheelStyle.SECTOR) {
                        paint.color = highlightColor
                        canvas.drawCircle(cx, cy, radius * .23f, paint)
                    }
                    if (label.isNotEmpty()) text(label, cx, cy, radius * .2f, radius * .42f, if (isPicked) highlightTextColor else textColor)
                }
            }
            val core = if (isWheel) radius * .42f else radius
            paint.color = highlightColor
            canvas.drawCircle(half, half, core, paint)
            text(session.preview, half, half, if (isWheel) radius * .32f else cell.height * .34f, core * 1.7f, highlightTextColor)
        }
    }
}

private val wheelWindow =
    PopupProperties(
        flags =
            WindowManager.LayoutParams.FLAG_NOT_TOUCHABLE or
                WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE or
                WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS,
        excludeFromSystemGesture = false,
    )

/** Draws [label] centered on [center], shrunk to [maxWidth]. */
private fun Paint.drawLabel(
    canvas: android.graphics.Canvas,
    label: String,
    center: Offset,
    fontSize: Float,
    maxWidth: Float,
    textColor: Int,
) {
    color = textColor
    textSize = fontSize
    withFontFor(label) {
        textSize *= minOf(1f, maxWidth / measureText(label).coerceAtLeast(1f))
        canvas.drawText(label, center.x, center.y - (ascent() + descent()) / 2, this)
    }
}

/** The pentagon or the cross of [flick], whose key is at the grid position [place]. */
@Composable
private fun FlickOverlay(
    flick: GoodTaigiFlick,
    place: Int,
    appearance: KeyboardAppearance,
    dimensions: KeyDimensions,
    modifier: Modifier,
) {
    val context = LocalContext.current
    val palette = appearance.colorSettings.calloutPalette
    val panelColor = palette?.first ?: remember(context) { getColorFromAttr(context, R.attr.key_popup_bgColor) }
    val textColor = palette?.second ?: remember(context) { getColorFromAttr(context, R.attr.key_popup_fgColor) }
    val ringColor = remember(context) { getColorFromAttr(context, R.attr.key_popup_extended_shadowColor) }
    val (highlightColor, highlightTextColor) = appearance.colorSettings.goodTaigiHighlight
    val barHeight = dimensionResource(R.dimen.smartbar_height) * dimensions.smartbarHeightFactor
    val textPaint = remember(appearance.typeface) {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            textAlign = Paint.Align.CENTER
            typeface = appearance.typeface
        }
    }
    val shapePaint = remember { Paint(Paint.ANTI_ALIAS_FLAG) }
    Canvas(modifier) {
        val canvas = drawContext.canvas.nativeCanvas
        val cellSize = Size(size.width / GOOD_TAIGI_COLUMNS, size.height / 4)
        val cell = Rect(Offset(place % GOOD_TAIGI_COLUMNS * cellSize.width, place / GOOD_TAIGI_COLUMNS * cellSize.height), cellSize)
        val marginH = dimensions.keyMarginH.toFloat()
        val marginV = dimensions.keyMarginV.toFloat()
        val key = Rect(cell.left + marginH, cell.top + marginV, cell.right - marginH, cell.bottom - marginV)
        // The top row's upward flick opens over the candidate bar (`text_input_layout.xml` does not clip it).
        val bounds = Rect(0f, -barHeight.toPx(), size.width, size.height)
        val radius = 5 * density

        fun label(
            slot: Int,
            center: Offset,
            color: Int,
        ) {
            val text = flick.labels[slot]
            textPaint.color = color
            textPaint.textSize = minOf(34 * density, key.height * .56f)
            textPaint.textSize *= minOf(1f, key.width / textPaint.measureText(text).coerceAtLeast(1f))
            canvas.drawText(text, center.x, center.y - (textPaint.ascent() + textPaint.descent()) / 2, textPaint)
        }

        // The key popup's 1dp ring, then the face.
        fun panel(
            color: Int,
            draw: () -> Unit,
        ) {
            shapePaint.style = Paint.Style.STROKE
            shapePaint.strokeWidth = 2 * density
            shapePaint.color = ringColor
            draw()
            shapePaint.style = Paint.Style.FILL
            shapePaint.color = color
            draw()
        }

        if (flick.isExpanded) {
            shapePaint.pathEffect = null
            for ((slot, rect) in GoodTaigiFlickBubble.cross(flick.labels, cell, bounds)) {
                panel(if (slot == 0) highlightColor else panelColor) {
                    canvas.drawRoundRect(rect.left, rect.top, rect.right, rect.bottom, radius, radius, shapePaint)
                }
                label(slot, rect.center, if (slot == 0) highlightTextColor else textColor)
            }
        } else if (!flick.labels.getOrNull(flick.slot).isNullOrEmpty()) {
            val rect = GoodTaigiFlickBubble.pentagon(flick.slot, key, Size(2 * marginH, 2 * marginV), bounds) ?: return@Canvas
            val path = Path()
            GoodTaigiFlickBubble.corners(flick.slot, rect).forEachIndexed { i, corner ->
                if (i == 0) path.moveTo(corner.x, corner.y) else path.lineTo(corner.x, corner.y)
            }
            path.close()
            shapePaint.pathEffect = CornerPathEffect(radius)
            panel(panelColor) { canvas.drawPath(path, shapePaint) }
            label(flick.slot, GoodTaigiFlickBubble.labelCenter(flick.slot, rect), textColor)
        }
    }
}

/** A stroke that starts a syllable: its wheel opens sooner than other holds. */
private fun GoodTaigiStroke.Builder.isOnset(): Boolean = page == GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI && (key in 1..3 || key == 6) && previous.isEmpty()

/** When the engine opens the hold of a key (`good_taigi.rs` `hold_ms`), in milliseconds. */
private fun holdMs(key: Int): Long =
    when (key) {
        7, 8, in 11..13 -> 190L
        in 16..18 -> 260L
        else -> 300L
    }

/** A frame's margin: a sample from before the hold, delivered after it, would close the layer again. */
private fun GoodTaigiStroke.Builder.holdDelayMs(): Long =
    when {
        // The engine's `NG_PAUSE_CENTER_MS` and `NG_PAUSE_FLICKED_MS`.
        isOnset() -> if (isAtCenter()) 205L else 140L
        expands() -> GoodTaigiFlickBubble.EXPAND_MS
        else -> holdMs(key) + 20L
    }

/** Whether holding the key shows all of its characters: a character key of the English or number page. */
private fun GoodTaigiStroke.Builder.expands(): Boolean = page != GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI && GoodTaigiArrangement.isCharacter(key)

/** Whether the path sample [back] places from the last lies on the center of its key, where a finger holds. */
private fun GoodTaigiStroke.Builder.isAtCenter(back: Int = 0): Boolean {
    val at = pathCount - 3 * (back + 1)
    return maxOf(kotlin.math.abs(getPath(at)), kotlin.math.abs(getPath(at + 1))) < 18
}

/** Adds a contact's new samples to the path, in hundredths of a key pitch and elapsed milliseconds. */
private fun GoodTaigiStroke.Builder.addSamples(
    touches: List<GoodTaigiTouch>,
    w: Float,
    h: Float,
) {
    for (touch in touches) {
        addPath(((touch.x - touch.startX) * 100 / w).toInt())
        addPath(((touch.y - touch.startY) * 100 / h).toInt())
        addPath(touch.elapsed.toInt())
    }
}

/**
 * Whether the [newSamples] just added start a hold: the first of the contact, a return to the center
 * (which one batch can hold whole), or any of an onset.
 */
private fun GoodTaigiStroke.Builder.startsHold(newSamples: Int): Boolean = pathCount == 3 || isOnset() || isAtCenter() && (1..newSamples).any { !isAtCenter(back = it) }

/** What the stroke shows once its finger has rested for [holdDelayMs]; null when it moved too far to be a hold. */
private fun GoodTaigiStroke.Builder.held(): GoodTaigiResult? {
    val px = getPath(pathCount - 3)
    val py = getPath(pathCount - 2)
    if (!isOnset() && !isAtCenter()) return null
    val sample = clone().addPath(px).addPath(py).addPath(getPath(pathCount - 1) + holdDelayMs().toInt())
    return RustEngineBridge.goodTaigi(sample.build())
}

/** The touch on [GoodTaigiPreviewGrid]: one finger, drawn and dropped. */
private class PreviewGesture(
    minimumStep: Float,
    private val trail: GoodTaigiTrailState?,
) : GridGesture {
    private val tracker = GoodTaigiTouchTracker(minimumStep)
    private val handler = Handler(Looper.getMainLooper())
    private var stroke: GoodTaigiStroke.Builder? = null
    private var hold: Runnable? = null

    override var tracking by mutableStateOf(false)
    override val choosing = false
    override val focused = 0
    override val options = emptyList<String>()
    override var labels by mutableStateOf<List<String>>(emptyList())
    override var picked by mutableStateOf(0)
    override var preview by mutableStateOf("")
    override var x by mutableStateOf(0f)
    override var y by mutableStateOf(0f)

    fun reset() {
        cancelHold()
        stroke = null
        preview = ""
        tracking = false
    }

    private fun cancelHold() {
        hold?.let { handler.removeCallbacks(it) }
        hold = null
    }

    fun touch(
        event: MotionEvent,
        w: Float,
        h: Float,
        request: GoodTaigiStroke,
        key: (Int) -> Int,
    ): Boolean {
        val events = tracker.track(event.goodTaigiFrame(), keepsCurrent = tracking) { it.x in 0f..5 * w && it.y in 0f..4 * h }
        for (contact in events) {
            trail?.show(contact)
            val (phase, touches) = contact
            val touch = touches.last()
            x = touch.x
            y = touch.y
            if (phase == Phase.ENDED || phase == Phase.CANCELLED) {
                reset()
                continue
            }
            if (phase == Phase.BEGAN) {
                val i = key((y / h).toInt().coerceIn(0, 3) * 5 + (x / w).toInt().coerceIn(0, 4))
                stroke = if (i < 0) null else request.toBuilder().setKey(i)
            }
            val s = stroke ?: continue
            s.addSamples(touches, w, h)
            show(RustEngineBridge.goodTaigi(s.build()))
            if (s.startsHold(touches.size)) {
                cancelHold()
                hold = Runnable { if (stroke === s) s.held()?.let(::show) }.also { handler.postDelayed(it, s.holdDelayMs()) }
            }
        }
        return true
    }

    private fun show(result: GoodTaigiResult?) {
        labels = result?.labelsList.orEmpty()
        picked = result?.picked ?: 0
        preview = result?.preview.orEmpty()
        tracking = result?.action == "cursor"
    }
}

private class GridSession(
    val ime: ImeKeyEventDispatcher,
    /** Whether a held key of the English or number page opens its cross. */
    private val showsCross: Boolean,
    minimumStep: Float,
    private val trail: GoodTaigiTrailState?,
) : GridGesture {
    private val service = ime.taigikeyboard
    private val manager get() = service.textInputManager
    private val raw get() = manager.getComposingManager()?.getRawInput().orEmpty()
    private val history = mutableListOf<Pair<String, String>>()
    private val tracker = GoodTaigiTouchTracker(minimumStep)
    private var stroke: GoodTaigiStroke.Builder? = null
    private val handler = Handler(Looper.getMainLooper())
    private var pendingKey = -1
    private var pending: Runnable? = null

    override var tracking by mutableStateOf(false)
    private var hold: Runnable? = null
    private var deleteRepeat: Runnable? = null

    // The held Delete has already deleted, so its release deletes nothing more.
    private var hasRepeatedDelete = false
    private var pageTurn: Runnable? = null
    private var edge = 0
    private var caretMoved = false
    override var choosing by mutableStateOf(false)
    override var focused by mutableStateOf(0)
    override val options get() = service.smartbarManager
        .gridSuggestions()
        .drop(focused / 16 * 16)
        .take(16)
        .map { it.displayText }

    private fun aim(
        w: Float,
        h: Float,
    ) {
        val words = manager.settledSuggestions()
        if (words.isEmpty()) return
        if (!choosing) focused = service.smartbarManager.gridChoice.coerceIn(words.indices)
        choosing = true
        if (kotlin.math.abs(x - startX) + kotlin.math.abs(y - startY) < h * .15f) return
        val col = (x / (w * 1.25f)).toInt().coerceIn(0, 3)
        val row = (y / h).toInt().coerceIn(0, 3)
        val page = focused / 16 * 16
        focused = (page + row * 4 + col).coerceIn(words.indices)
        val direction = when {
            y < h * .16f -> -1
            y > h * 3.84f -> 1
            else -> 0
        }
        if (edge == direction) return
        pageTurn?.let { handler.removeCallbacks(it) }
        edge = direction
        if (edge != 0) {
            pageTurn = Runnable {
                val next = page + 16 * direction
                if (choosing && next in words.indices) focused = (next + col).coerceIn(words.indices)
            }.also { handler.postDelayed(it, 380L) }
        }
    }

    /** The touch as the English and number pages show it; it outlives the release by a moment. */
    var flick by mutableStateOf<GoodTaigiFlick?>(null)
        private set
    private val dismissFlick = Runnable { flick = null }

    /** Shows the touch on an English or number page. A cross stays open while the finger rests on its key. */
    private fun showFlick(
        stroke: GoodTaigiStroke.Builder,
        result: GoodTaigiResult,
    ) {
        if (stroke.page == GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI) return
        handler.removeCallbacks(dismissFlick)
        flick = GoodTaigiFlick(stroke.key, result.picked, result.labelsList, isExpanded = result.picked == 0 && flick?.isExpanded == true)
    }

    fun dispose() {
        cancelMark()
        resetContact()
        handler.removeCallbacks(dismissFlick)
    }

    private fun resetContact() {
        hold?.let { handler.removeCallbacks(it) }
        hold = null
        deleteRepeat?.let { handler.removeCallbacks(it) }
        deleteRepeat = null
        choosing = false
        pageTurn?.let { handler.removeCallbacks(it) }
        pageTurn = null
        edge = 0
        stroke = null
        preview = ""
        tracking = false
        if (flick != null) {
            handler.removeCallbacks(dismissFlick)
            handler.postDelayed(dismissFlick, GoodTaigiFlickBubble.LINGER_MS)
        }
    }

    /** Deletes again and again while Delete is held, at the pace of the other layouts ([KeyTouchCoordinator]). */
    private fun startDeleteRepeat() {
        val connection = service.currentInputConnection
        val delete = GoodTaigiResult.newBuilder().setAction("delete").build()
        val tick =
            object : Runnable {
                override fun run() {
                    // A hold never deletes in the next field.
                    if (connection !== service.currentInputConnection) return
                    hasRepeatedDelete = true
                    handler.postDelayed(this, KeyTouchCoordinator.DELETE_REPEAT_INTERVAL_MS)
                    apply(delete)
                }
            }
        deleteRepeat = tick
        handler.postDelayed(tick, KeyTouchCoordinator.DELETE_REPEAT_INITIAL_DELAY_MS)
    }

    private fun cancelMark() {
        pending?.let { handler.removeCallbacks(it) }
        pending = null
    }

    private var endpoint = ""
    private var repeatRaw = ""

    /** The text before the caret when a key that can hold ↻ was last released with nothing composed. */
    private var committed = ""
    private var landing = -1
    private var last = 0L
    private var startX = 0f
    private var startY = 0f
    private var moved = 0
    override var labels by mutableStateOf<List<String>>(emptyList())
    override var picked by mutableStateOf(0)
    override var preview by mutableStateOf("")
    override val showsPreview get() = flick == null
    override var x by mutableStateOf(0f)
    override var y by mutableStateOf(0f)

    fun touch(
        event: MotionEvent,
        w: Float,
        h: Float,
        request: GoodTaigiStroke,
        key: (Int) -> Int,
    ): Boolean {
        val events = tracker.track(event.goodTaigiFrame(), keepsCurrent = choosing || tracking) { finger ->
            finger.x in 0f..5 * w && finger.y in 0f..4 * h
        }
        events.forEach {
            trail?.show(it)
            contact(it.phase, it.touches, w, h, request, key)
        }
        return true
    }

    private fun contact(
        phase: Phase,
        touches: List<GoodTaigiTouch>,
        w: Float,
        h: Float,
        request: GoodTaigiStroke,
        key: (Int) -> Int,
    ) {
        val touch = touches.last()
        x = touch.x
        y = touch.y
        val i = key((y / h).toInt().coerceIn(0, 3) * 5 + (x / w).toInt().coerceIn(0, 4))
        when (phase) {
            Phase.BEGAN -> {
                flick = null
                val secondMark = pending != null && i == pendingKey
                if (!secondMark) pending?.run()
                cancelMark()
                // A blank 文/A key and the place of a removed emoji key take no touch.
                if (i < 0) return
                if (i == SCRIPT_KEY && (!service.prefs.isScriptToggleAvailable || request.mode == "english")) return
                moved = 0
                startX = touch.startX
                startY = touch.startY
                stroke = request.toBuilder().setKey(i).setRaw(raw)
                if (secondMark) {
                    stroke?.setPrevious(if (i == 5)"@double" else "@mark")
                } else if (i == landing && continuesStroke(i, endpoint) && touch.time - last < 380 && (history.lastOrNull()?.second == raw || endpoint == "@again" && repeatRaw == raw)) {
                    stroke?.setPrevious(endpoint)
                }
                hasRepeatedDelete = false
                if (i == DELETE_KEY) startDeleteRepeat()
                ime.keyPressVibrate()
                ime.keyPressSound(
                    KeyData(
                        when (i) {
                            4 -> KeyCode.DELETE
                            14 -> KeyCode.SPACE
                            19 -> KeyCode.ENTER
                            else -> 0
                        },
                    ),
                )
            }
            Phase.CANCELLED -> {
                resetContact()
                return
            }
            Phase.MOVED, Phase.ENDED -> Unit
        }
        val s = stroke ?: return
        s.addSamples(touches, w, h)
        val input = if (s.previous == "@quick") s.clone().setRaw(history.lastOrNull()?.first.orEmpty()) else s
        if (phase == Phase.ENDED && (s.key == TONE_KEY || s.key == SHORTCUT_KEY)) {
            // The second of two taps still means the text before the first, which may be composed by now.
            if (raw.isEmpty()) {
                committed = service.currentInputConnection
                    ?.getTextBeforeCursor(COMMITTED_LOOKBEHIND, 0)
                    ?.toString()
                    .orEmpty()
            }
            if (input.raw.isEmpty()) input.setCommitted(committed)
        }
        val result = RustEngineBridge.goodTaigi(input.build())
        if (result == null) {
            resetContact()
            return
        }
        val isTaigiPage = s.page == GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI
        if (phase != Phase.ENDED && !choosing && s.startsHold(touches.size)) {
            hold?.let { handler.removeCallbacks(it) }
            hold = Runnable {
                if (stroke === s) {
                    s.held()?.let { held ->
                        labels = held.labelsList
                        picked = held.picked
                        preview = held.preview
                        tracking = held.action == "cursor"
                        showFlick(s, held)
                        // The engine's center is a circle inside the hold's square: a finger in a corner has flicked.
                        if (showsCross && s.expands()) flick = flick?.copy(isExpanded = held.picked == 0)
                        if (held.action == "choose" && raw == s.raw) aim(w, h)
                    }
                }
            }.also { handler.postDelayed(it, s.holdDelayMs()) }
        }
        if (result.action == "choose" || choosing) {
            if (s.raw == raw) aim(w, h)
            if (phase == Phase.ENDED) {
                val bar = service.smartbarManager
                val words = bar.gridSuggestions()
                val commit = choosing && focused in words.indices && raw == s.raw
                resetContact()
                if (commit) {
                    history.clear()
                    endpoint = ""
                    bar.onTaigiCandidateClicked(words[focused], focused)
                }
            }
            return
        }
        tracking = result.action == "cursor"
        labels = result.labelsList
        picked = result.picked
        preview = result.preview
        showFlick(s, result)
        if (result.action == "cursor") {
            val steps = ((x - startX) / ime.cursorSwipeUnitPx).toInt()
            val delta = steps - moved
            if (delta != 0) {
                history.clear()
                caretMoved = true
                endpoint = ""
                val ic = service.currentInputConnection
                if (manager.getComposingManager()?.isComposing() == true && ic != null) {
                    repeat(kotlin.math.abs(delta)) { manager.getComposingManager()?.moveCaret(ic, delta > 0) }
                } else if (ime.tryBeginCursorSwipe()) {
                    ime.moveCursor(delta)
                }
                moved = steps
            }
        }
        if (phase == Phase.ENDED) {
            resetContact()
            landing = if (hasLanding(s.key, isInsideRows = y >= 0 && y < 4 * h)) i else -1
            last = touch.time
            if (s.raw != raw || s.key == DELETE_KEY && hasRepeatedDelete) return
            // Delay only a center tap whose next tap can replace it.
            val pendingDigit = s.key == 5 && s.digits && result.endpoint == "@double"
            val pendingMark = isTaigiPage && s.key == 18 && s.previous != "@mark" && s.marksList.drop(9).any { it.isNotEmpty() }
            if ((pendingMark || pendingDigit) &&
                touch.elapsed < holdMs(s.key) &&
                kotlin.math.abs(x - startX) < w * 0.18f &&
                kotlin.math.abs(y - startY) < h * 0.18f
            ) {
                val connection = service.currentInputConnection
                pendingKey = s.key
                pending = Runnable {
                    cancelMark()
                    if (connection === service.currentInputConnection && s.raw == raw) apply(result)
                }.also { handler.postDelayed(it, 300) }
            } else {
                apply(result)
            }
        }
    }

    // Edit only the pending tail. Restarting composition would discard prior picks.
    private fun editBoundary(
        suffix: String,
        remove: Boolean,
    ) {
        val ic = service.currentInputConnection ?: return
        val composer = manager.getComposingManager() ?: return
        if (caretMoved) repeat(raw.codePointCount(0, raw.length)) { composer.moveCaret(ic, true) }
        caretMoved = false
        val steps = suffix.codePointCount(0, suffix.length)
        repeat(steps) { composer.moveCaret(ic, false) }
        if (remove) composer.deleteBackward(ic) else composer.appendHyphen(ic)
        repeat(steps) { composer.moveCaret(ic, true) }
        manager.requestTaigiCandidateRefresh()
    }

    private fun undo() {
        val (before, after) = history.removeLastOrNull() ?: return
        if (after != raw) return
        if (!after.startsWith(before)) {
            val index = before.commonPrefixWith(after).length
            if (after.getOrNull(index) == '-' && after.removeRange(index, index + 1) == before) {
                editBoundary(after.substring(index + 1), true)
            }
            return
        }
        val ic = service.currentInputConnection ?: return
        while (raw.length > before.length && raw.startsWith(before)) {
            val old = raw
            manager.getComposingManager()?.deleteBackward(ic)
            if (old == raw) break
        }
        manager.requestTaigiCandidateRefresh()
    }

    /**
     * Switches the script and shows its letters. The composition is the old script's: it is
     * committed first, or the mode change would drop it.
     */
    private fun showLetters(inputMode: String) {
        if (inputMode != service.prefs.inputMode) {
            val cm = manager.getComposingManager()
            service.currentInputConnection?.let { cm?.commitComposition(it) }
            cm?.disarmAutoSpace()
            service.clearSpaceMarks()
            service.prefs.inputMode = inputMode
            // The ordinary rows come with the layout reload the mode change starts, as from the toolbar. A push
            // before it would take the grid away and show the old script's rows; those letters need no page turn.
            if (goodTaigiPage(service.prefs.goodTaigi, KeyboardMode.CHARACTERS, inputMode, isSplit = false) == null) return
            // The keys learn the mode with this push; without it the page turns to the old script first.
            manager.invalidateAllKeys()
        }
        ime.dispatchKeyPress(KeyData(KeyCode.VIEW_CHARACTERS))
    }

    private fun apply(result: GoodTaigiResult) {
        endpoint = ""
        if (history.lastOrNull()?.let { it.second != raw } == true) {
            history.clear()
        }
        if (result.replace) undo()
        if (result.action != "split" &&
            result.action != "delete" &&
            history.lastOrNull()?.let { !it.second.startsWith(it.first) } == true
        ) {
            history.clear()
        }
        val before = raw

        fun press(code: Int) = ime.dispatchKeyPress(KeyData(code))
        val bar = service.smartbarManager
        if (before.isEmpty()) caretMoved = false
        when (result.action) {
            "abc" -> showLetters("english")
            "taigi" -> showLetters(if (service.prefs.inputMode == "english") service.prefs.lastTaigiInputMode else service.prefs.inputMode)
            "numbers" -> press(KeyCode.VIEW_SYMBOLS)
            "shift" -> press(KeyCode.SHIFT)
            "emoji" -> press(KeyCode.SWITCH_TO_MEDIA_CONTEXT)
            "split" -> {
                val suffix = result.tokensList.firstOrNull()
                if (!suffix.isNullOrEmpty() && before.endsWith(suffix)) {
                    editBoundary(suffix, false)
                    if (raw != before) history.add(before to raw)
                }
                endpoint = result.endpoint
                repeatRaw = if (endpoint == "@again") raw else ""
                bar.highlightGridChoice(0)
            }
            "delete" -> {
                if (history.isEmpty()) press(KeyCode.DELETE) else undo()
            }
            "space" -> press(KeyCode.SPACE)
            "translate" -> bar.toggleTranslateSwapped()
            "direct" -> service.currentInputConnection?.let {
                val cm = manager.getComposingManager() ?: return@let
                val wasComposing = cm.isComposing()
                service.beginInputEvent()
                try {
                    val preBase = service.autoSpaceTracker.computeMarkedCommitBase(it, cm.composingCaretUtf16)
                    val outcome = cm.commitComposition(it)
                    if (outcome is ContinuousCommitOutcome.Finalized) {
                        if (outcome.appendsTrailingSpace) {
                            cm.disarmAutoSpace()
                            service.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
                        } else {
                            val expectedCaret = preBase?.let { base -> (base - (if (cm.lastCommitSwallowedSpace) 1 else 0) + cm.lastCommitWrittenLength).coerceAtLeast(0) }
                            service.applyEngineArm(outcome.nextArm, expectedCaret)
                        }
                    }
                } finally {
                    service.finalizeInputEvent(cm, wasComposing)
                }
            }
            "cursor" -> Unit
            // Next and Enter pick by position; the list on screen may still be the previous key's.
            "next" -> {
                val words = manager.settledSuggestions()
                if (words.isNotEmpty()) {
                    history.clear()
                    bar.highlightGridChoice((bar.gridChoice + 1) % words.size)
                } else {
                    press(KeyCode.SPACE)
                }
            }
            "enter" -> {
                val words = manager.settledSuggestions()
                val choice = bar.gridChoice
                if (raw.isNotEmpty() && choice in words.indices) bar.onTaigiCandidateClicked(words[choice], choice) else press(KeyCode.ENTER)
            }
            "punctuation", "character" -> ime.dispatchKeyPress(KeyData.ofEntry(result.preview))
            else -> {
                result.tokensList.forEach { token ->
                    // POJ o\u0358 is one key press, as on a key of its own: its dot alone would end the composition.
                    clusters(token).forEach { ime.dispatchKeyPress(KeyData.ofEntry(it)) }
                }
                if (result.literal.isNotEmpty()) {
                    service.currentInputConnection?.let {
                        val cm = manager.getComposingManager()
                        val wasComposing = cm?.isComposing() == true
                        service.beginInputEvent()
                        try {
                            it.beginBatchEdit()
                            try {
                                cm?.commitComposition(it)
                                it.commitText(result.literal, 1)
                            } finally {
                                it.endBatchEdit()
                            }
                            cm?.disarmAutoSpace()
                            service.applyEngineArm(AutoSpaceArmKind.AUTO_SPACE_ARM_NONE)
                        } finally {
                            service.finalizeInputEvent(cm, wasComposing)
                        }
                    }
                    // As after Space: the word is learned, but no next-word row follows.
                    bar.clearCandidates()
                    history.clear()
                } else if (!caretMoved && raw != before && raw.startsWith(before)) {
                    if (history.size >= 64) history.removeAt(0)
                    history.add(before to raw)
                    endpoint = result.endpoint
                }
            }
        }
    }
}
