// The twenty keys of the GoodTaigi grid, faced and lettered like the keys of the other layouts.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.graphics.Paint
import android.graphics.Typeface
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyType
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiArrangement
import com.siansiansu.taigikeyboard.ime.theme.getColorFromAttr

internal const val GOOD_TAIGI_COLUMNS = 5

private const val ROWS = 4
internal const val GOOD_TAIGI_KEYS = GOOD_TAIGI_COLUMNS * ROWS

// Engine key numbers with a function of their own.
private const val LETTERS_KEY = 0
internal const val DELETE_KEY = 4
private const val NUMBERS_KEY = 5
internal const val SCRIPT_KEY = 9
internal const val SHIFT_KEY = 10
internal const val EMOJI_KEY = 15
internal const val TONE_KEY = 16
internal const val SHORTCUT_KEY = 17
internal const val RETURN_KEY = 19

/** How much text before the caret ↻ reads for the letters it repeats. */
internal const val COMMITTED_LOOKBEHIND = 32

/**
 * Whether a quick touch of [key], where the last stroke landed, goes on with that stroke ([endpoint], the
 * engine's). A function key does what it always does; it repeats only its own tap.
 */
internal fun continuesStroke(
    key: Int,
    endpoint: String,
): Boolean = GoodTaigiArrangement.isCharacter(key) || endpoint == "@double"

/**
 * Whether a stroke of [key] lands on the grid key nearest its release. One released above or below the grid
 * lands nowhere, or a key of the edge rows would take its own flick for a landing; the shortcut key's downward
 * flicks do land on it.
 */
internal fun hasLanding(
    key: Int,
    isInsideRows: Boolean,
): Boolean = isInsideRows || key == SHORTCUT_KEY

/**
 * Draws the grid's keys with the labels the engine gives for [request].
 *
 * @param gridHeight the height in px of all four rows ([goodTaigiGridHeight]).
 */
@Composable
internal fun GoodTaigiKeys(
    request: GoodTaigiStroke,
    settings: GridSettings,
    appearance: KeyboardAppearance,
    dimensions: KeyDimensions,
    gridHeight: Int,
    isPreview: Boolean = false,
) {
    val labels = remember(request) { RustEngineBridge.goodTaigi(request)?.labelsList.orEmpty() }
    val context = LocalContext.current
    val palette = remember(context) { ThemePalette.from(context) }
    val background = remember(context) { Color(getColorFromAttr(context, R.attr.keyboard_bgColor)) }
    val density = LocalDensity.current
    val pitchX = dimensions.containerWidth / GOOD_TAIGI_COLUMNS.toFloat()
    val pitchY = gridHeight / ROWS.toFloat()
    val keySize =
        with(density) {
            Size(
                (pitchX - 2 * dimensions.keyMarginH).coerceAtLeast(1f).toDp().value,
                (pitchY - 2 * dimensions.keyMarginV).coerceAtLeast(1f).toDp().value,
            )
        }
    Box(
        Modifier
            .fillMaxWidth()
            .height(with(density) { gridHeight.toDp() })
            // A custom background is painted once on the common parent, as in KeyboardLayout.
            .background(if (appearance.colorSettings.background != null) Color.Transparent else background),
    ) {
        if (labels.size != GOOD_TAIGI_KEYS * GoodTaigiKeyLabels.SLOTS) return@Box
        for (i in 0 until GOOD_TAIGI_KEYS) {
            val key = settings.arrangement.keyAt(i, request.left) ?: continue
            // 文/A keeps its place in the grid but shows nothing where it could flip nothing.
            val isBlank = key == SCRIPT_KEY && !appearance.isScriptToggleAvailable
            val all = if (isBlank) List(GoodTaigiKeyLabels.SLOTS) { "" } else labels.subList(key * GoodTaigiKeyLabels.SLOTS, (key + 1) * GoodTaigiKeyLabels.SLOTS)
            val left = with(density) { (i % GOOD_TAIGI_COLUMNS * pitchX + dimensions.keyMarginH).toDp() }
            val top = with(density) { (i / GOOD_TAIGI_COLUMNS * pitchY + dimensions.keyMarginV).toDp() }
            GoodTaigiKey(
                key = key,
                labels = if (settings.showsHints) all else listOf(all[0]) + List(GoodTaigiKeyLabels.SLOTS - 1) { "" },
                size = keySize,
                isBlank = isBlank,
                isSwitchedOn = key == LETTERS_KEY && request.letters || key == (if (request.mode == "tps") SHIFT_KEY else NUMBERS_KEY) && request.digits,
                appearance = appearance,
                palette = palette,
                isPreview = isPreview,
                modifier = Modifier.offset(left, top),
            )
        }
    }
}

@Composable
private fun GoodTaigiKey(
    key: Int,
    labels: List<String>,
    size: Size,
    isBlank: Boolean,
    isSwitchedOn: Boolean,
    appearance: KeyboardAppearance,
    palette: ThemePalette,
    isPreview: Boolean,
    modifier: Modifier,
) {
    val colors = appearance.colorSettings
    val data = remember(key, isBlank) { if (isBlank) KeyData(0) else keyData(key) }
    val isFunction = isFunctionKey(data)
    val customFill = if (isFunction || key == RETURN_KEY) colors.specialKeyFillColor else colors.normalKeyFillColor
    val fill =
        resolveBackgroundColor(
            themeColors = palette,
            data = data,
            isFunctionKey = isFunction,
            pressed = false,
            isFullWidthPunctuation = appearance.isFullWidthPunctuation,
            customFill = customFill,
        )
    val tapVisual =
        when (key) {
            SCRIPT_KEY -> KeyVisual.Icon(R.drawable.ic_translate, palette.keyFg)
            SHIFT_KEY -> if (labels.firstOrNull() != "⇧") null else resolveShiftVisual(appearance.caps, appearance.capsLock, palette)
            RETURN_KEY ->
                // Keeps the editor's action symbol while composing, as on iOS.
                resolveEnterVisual(isPreview, isComposing = false, appearance.confirmKeyLabel, appearance.imeOptions, palette.keyEnterFg)
            else -> null
        }
    val textColor = colors.keyTextColor ?: if (key == RETURN_KEY) palette.keyEnterFg else palette.keyFg
    Box(
        modifier
            .size(size.width.dp, size.height.dp)
            .keyFace(fill, colors, palette, appearance.keyCornerRadius, appearance.keyBorderWidth, appearance.keyShadowIntensity),
    ) {
        if (isSwitchedOn) {
            Box(Modifier.fillMaxSize().background(Color(colors.goodTaigiHighlight.first).copy(alpha = 0.09f), RoundedCornerShape(appearance.keyCornerRadius.dp)))
        }
        GoodTaigiKeyLegend(labels, size, tapVisual, textColor, appearance.typeface, appearance.keyFontSizeScale * if (labels.firstOrNull()?.any { it in 'ㄅ'..'ㆿ' } == true) .92f else 1f)
    }
}

/** A key's tap label (or [tapVisual] in its place) and its eight flick hints, on a face of [size] dp. */
@Composable
internal fun GoodTaigiKeyLegend(
    labels: List<String>,
    size: Size,
    tapVisual: KeyVisual?,
    textColor: Int,
    typeface: Typeface?,
    fontScale: Float = 1f,
) {
    val numbersLabel = stringResource(R.string.key__view_symbols)
    val shown =
        remember(labels, numbersLabel) {
            // The page switch reads as on the other layouts.
            GoodTaigiKeyLabels.stackingSides(labels).map { if (it == "123") numbersLabel else it }
        }

    fun icon(slot: Int): KeyVisual.Icon? = if (slot == 0 && tapVisual != null) tapVisual as? KeyVisual.Icon else glyphDrawable(shown[slot])?.let { KeyVisual.Icon(it, textColor) }

    val paint = remember(typeface) {
        Paint(Paint.ANTI_ALIAS_FLAG).apply {
            this.typeface = typeface
            textAlign = Paint.Align.CENTER
        }
    }
    val placed =
        remember(shown, size, tapVisual, fontScale, paint) {
            GoodTaigiKeyLabels.place(shown, size, fontScale) { slot, fontSize ->
                if (icon(slot) != null) {
                    fontSize * ICON_SIZE
                } else {
                    paint.textSize = fontSize
                    shown[slot].lines().maxOf { line -> paint.withFontFor(line) { measureText(line) } }
                }
            }
        }

    Box(Modifier.fillMaxSize()) {
        Canvas(Modifier.fillMaxSize()) {
            val canvas = drawContext.canvas.nativeCanvas
            for (item in placed) {
                if (icon(item.slot) != null) continue
                paint.color = textColor
                paint.alpha = if (item.slot == 0) 255 else (255 * HINT_ALPHA).toInt()
                paint.textSize = item.fontSize.dp.toPx()
                val lines = shown[item.slot].lines()
                val lineHeight = item.frame.height / lines.size
                lines.forEachIndexed { line, text ->
                    val centerY = (item.frame.top + (line + 0.5f) * lineHeight).dp.toPx()
                    paint.withFontFor(text) {
                        canvas.drawText(
                            text,
                            item.frame.center.x.dp
                                .toPx(),
                            centerY - (ascent() + descent()) / 2,
                            this,
                        )
                    }
                }
            }
        }
        for (item in placed) {
            val visual = icon(item.slot) ?: continue
            // A Material icon keeps an empty margin, so its strokes stay inside the label's frame.
            val side = item.frame.width
            val tint = if (visual.isStateAccent) visual.tintArgb else textColor
            Image(
                painter = painterResource(visual.drawableRes),
                contentDescription = null,
                colorFilter = ColorFilter.tint(Color(tint)),
                alpha = if (item.slot == 0) 1f else HINT_ALPHA,
                modifier = Modifier.offset(item.frame.left.dp, (item.frame.center.y - side / 2).dp).size(side.dp),
            )
        }
    }
}

/**
 * Runs [block] in the font [label] is drawn in. Huninn gives `˙` and `ˆ` no width of their own, as for a
 * mark over a letter, so alone they would land beside their place: the system font draws those.
 */
internal inline fun <T> Paint.withFontFor(
    label: String,
    block: Paint.() -> T,
): T {
    val chosen = typeface
    if (label.isNotEmpty() && measureText(label) == 0f) typeface = Typeface.DEFAULT
    return block().also { typeface = chosen }
}

private const val HINT_ALPHA = 0.63f

/** An icon's side, in font sizes. */
private const val ICON_SIZE = 1.3f

/** The key of the other layouts whose fill a grid key takes. */
private fun keyData(key: Int): KeyData =
    when (key) {
        LETTERS_KEY -> KeyData(KeyCode.VIEW_CHARACTERS, type = KeyType.SYSTEM_GUI)
        DELETE_KEY -> KeyData(KeyCode.DELETE, type = KeyType.ENTER_EDITING)
        NUMBERS_KEY -> KeyData(KeyCode.VIEW_SYMBOLS, type = KeyType.SYSTEM_GUI)
        SCRIPT_KEY -> KeyData(KeyCode.TRANSLATE, type = KeyType.SYSTEM_GUI)
        SHIFT_KEY -> KeyData(KeyCode.SHIFT, type = KeyType.MODIFIER)
        RETURN_KEY -> KeyData(KeyCode.ENTER, type = KeyType.ENTER_EDITING)
        else -> KeyData(0)
    }

/** The engine names its function keys by glyph; the other layouts draw them as icons. */
private fun glyphDrawable(label: String): Int? =
    when (label) {
        "⌫" -> R.drawable.ic_backspace
        "☺" -> R.drawable.ic_sentiment_satisfied
        "⤴" -> R.drawable.ic_arrow_upward
        "␣" -> R.drawable.ic_space_bar
        "⇥" -> R.drawable.ic_keyboard_tab
        "↻" -> R.drawable.ic_refresh
        else -> null
    }
