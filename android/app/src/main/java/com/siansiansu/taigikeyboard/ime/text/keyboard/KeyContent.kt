// Single-key Composable — draws label / icon / background and applies the theme color.
// Position is laid out by KeyboardLayout's custom Layout block; this file only draws one cell.

package com.siansiansu.taigikeyboard.ime.text.keyboard

import android.content.Context
import android.content.res.Resources
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.view.inputmethod.EditorInfo
import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.dropShadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyLabelCaseCache
import com.siansiansu.taigikeyboard.ime.text.key.KeyType
import com.siansiansu.taigikeyboard.ime.text.key.isTpsGlyphWithPopup
import com.siansiansu.taigikeyboard.ime.theme.KeyboardColorSettings
import com.siansiansu.taigikeyboard.ime.theme.getColorFromAttr
import com.siansiansu.taigikeyboard.ime.theme.pressedKeyFillArgb
import java.util.Locale
import kotlin.math.min

/**
 * Per-key Compose renderer. Pure function of state — no side effects, no
 * MotionEvent handling (that lives in [KeyTouchCoordinator]). Direct port of
 * the legacy `KeyView.onDraw` + `updateKeyContent` + `applyAppearance`
 * rendering paths.
 *
 * Background uses Compose primitives (`Modifier.background` + `Modifier.border`
 * with `RoundedCornerShape`) instead of the legacy `StateListDrawable` so the
 * pressed state can swap colors per recomposition without invalidating a
 * Drawable across the View tree.
 *
 * Label and hint glyphs are drawn through `Canvas { drawIntoCanvas {
 * nativeCanvas.drawText(...) } }` so the legacy Paint typeface, alpha,
 * baseline math, and per-key text-size scaling carry over byte-for-byte.
 */
@Suppress("LongParameterList")
@Composable
internal fun KeyContent(
    data: KeyData,
    mode: KeyboardMode,
    keyboardLayoutType: String,
    inputMode: String,
    caps: Boolean,
    capsLock: Boolean,
    isNasalMarkerUppercaseEnabled: Boolean,
    isComposing: Boolean,
    isFullWidthPunctuation: Boolean,
    imeOptions: Int,
    confirmKeyLabel: String,
    colors: KeyboardColorSettings,
    typeface: Typeface,
    fontSizeScale: Float,
    cornerRadiusDp: Float,
    borderWidthDp: Float,
    shadowIntensity: Float,
    isPreview: Boolean,
    pressed: Boolean,
    themeColors: ThemePalette,
    /** The active custom layout gives this key its own long-press list, so no built-in hint advertises one. */
    hasCustomCallouts: Boolean = false,
) {
    val isFunctionKey = isFunctionKey(data)
    val isSpecial = isFunctionKey || data.code == KeyCode.ENTER

    val customFill = if (isSpecial) colors.specialKeyFillColor else colors.normalKeyFillColor

    // Background tint resolution mirrors `applyAppearance` +
    // `updateKeyPressedBackground` + `setBackgroundTintList`. A custom fill
    // replaces the theme fill; pressed derives from it (`pressedKeyFillArgb`).
    val backgroundArgb = resolveBackgroundColor(
        themeColors = themeColors,
        data = data,
        isFunctionKey = isFunctionKey,
        pressed = pressed,
        isFullWidthPunctuation = isFullWidthPunctuation,
        customFill = customFill,
    )

    Box(modifier = Modifier.fillMaxSize().keyFace(backgroundArgb, colors, themeColors, cornerRadiusDp, borderWidthDp, shadowIntensity)) {
        val resources = LocalResources.current
        val visual = remember(
            data.code,
            data.type,
            data.label,
            data.popup.size,
            mode,
            keyboardLayoutType,
            inputMode,
            caps,
            capsLock,
            isNasalMarkerUppercaseEnabled,
            isComposing,
            isFullWidthPunctuation,
            imeOptions,
            confirmKeyLabel,
            isPreview,
            themeColors,
        ) {
            resolveKeyVisual(
                data = data,
                mode = mode,
                inputMode = inputMode,
                caps = caps,
                capsLock = capsLock,
                isNasalMarkerUppercaseEnabled = isNasalMarkerUppercaseEnabled,
                isComposing = isComposing,
                isFullWidthPunctuation = isFullWidthPunctuation,
                imeOptions = imeOptions,
                confirmKeyLabel = confirmKeyLabel,
                isPreview = isPreview,
                themeColors = themeColors,
                resources = resources,
            )
        }

        when (visual) {
            is KeyVisual.Icon -> IconContent(visual, colors)
            is KeyVisual.Label -> LabelContent(
                label = visual.label,
                data = data,
                mode = mode,
                keyboardLayoutType = keyboardLayoutType,
                inputMode = inputMode,
                colors = colors,
                typeface = typeface,
                fontSizeScale = fontSizeScale,
                themeColors = themeColors,
                hasCustomCallouts = hasCustomCallouts,
            )
            KeyVisual.Empty -> Unit
        }
    }
}

/** A key's shadow, fill and border, shared by the key rows and the GoodTaigi grid. */
@Composable
internal fun Modifier.keyFace(
    fillArgb: Int,
    colors: KeyboardColorSettings,
    themeColors: ThemePalette,
    cornerRadiusDp: Float,
    borderWidthDp: Float,
    shadowIntensity: Float,
): Modifier {
    val shape = remember(cornerRadiusDp) { RoundedCornerShape(cornerRadiusDp.dp) }
    // Drop shadow is drawn BEFORE the background fill so the key face renders on
    // top of its shadow (per Compose `dropShadow` ordering). Flat/legacy themes
    // pass intensity 0 -> no shadow node added, keeping the default path identical.
    val shadowSpec = remember(shadowIntensity) { keyShadowSpec(shadowIntensity) }
    val shadowed =
        if (shadowSpec == null) {
            this
        } else {
            dropShadow(shape) {
                radius = shadowSpec.radiusDp.dp.toPx()
                offset = Offset(0f, shadowSpec.offsetYDp.dp.toPx())
                alpha = shadowSpec.alpha
                color = Color.Black
            }
        }
    val filled = shadowed.background(Color(fillArgb), shape)
    if (borderWidthDp <= 0f) return filled
    // Border follows the theme keyTextColor role first (falling back to the
    // adaptive keyFg), so the Outlined outline stays visible on a light-only gradient in
    // dark mode — same role-first rule the key glyph/label uses (mirrors iOS).
    return filled.border(borderWidthDp.dp, Color(colors.keyTextColor ?: themeColors.keyFg), shape)
}

@Composable
private fun IconContent(
    visual: KeyVisual.Icon,
    colors: KeyboardColorSettings,
) {
    // Legacy `KeyView.onDraw` icon sizing: aspect-ratio center crop to a
    // square of side = min(w,h), then inset 0.15 × height padding on all
    // four sides. Result: icon side length = min(w,h) - 2 × 0.15h.
    // Theme keyTextColor role wins for ALL icons (incl. enter). A light-only theme
    // sets it to a fixed dark color so the glyph stays readable in system dark mode;
    // the adaptive default theme leaves it null and falls back to the night-aware
    // `visual.tintArgb` (keyEnterFg for enter, keyFg otherwise).
    val effectiveTint =
        if (visual.isStateAccent) Color(visual.tintArgb) else colors.keyTextColor?.let { Color(it) } ?: Color(visual.tintArgb)
    BoxWithConstraints(
        modifier = Modifier.fillMaxSize(),
        contentAlignment = Alignment.Center,
    ) {
        val density = LocalDensity.current
        val widthPx = with(density) { maxWidth.roundToPx() }
        val heightPx = with(density) { maxHeight.roundToPx() }
        val drawablePaddingPx = (heightPx * 0.15f).toInt()
        val sidePx = (min(widthPx, heightPx) - 2 * drawablePaddingPx).coerceAtLeast(0)
        val sideDp = with(density) { sidePx.toDp() }
        Image(
            painter = painterResource(id = visual.drawableRes),
            contentDescription = null,
            colorFilter = ColorFilter.tint(effectiveTint),
            modifier = Modifier.size(sideDp),
        )
    }
}

@Suppress("LongParameterList")
@Composable
private fun LabelContent(
    label: String,
    data: KeyData,
    mode: KeyboardMode,
    keyboardLayoutType: String,
    inputMode: String,
    colors: KeyboardColorSettings,
    typeface: Typeface,
    fontSizeScale: Float,
    themeColors: ThemePalette,
    hasCustomCallouts: Boolean,
) {
    // keyTextColor role wins for all labels (incl. the enter confirm-text); null
    // (adaptive default theme) falls back to the night-aware enter/normal attr.
    val labelColorArgb = colors.keyTextColor ?: if (data.code == KeyCode.ENTER) {
        themeColors.keyEnterFg
    } else {
        themeColors.keyFg
    }
    val labelPaint = remember {
        Paint().apply {
            isAntiAlias = true
            textAlign = Paint.Align.CENTER
        }
    }
    val hintPaint = remember {
        Paint().apply {
            isAntiAlias = true
            textAlign = Paint.Align.CENTER
        }
    }
    val inkRect = remember { Rect() }

    Canvas(modifier = Modifier.fillMaxSize()) {
        val w = size.width
        val h = size.height
        if (w <= 0f || h <= 0f) return@Canvas

        val baseTextSize = h * 0.58f * fontSizeScale
        labelPaint.typeface = typeface
        labelPaint.textSize = scaleTextSizeForKey(data, label, baseTextSize)
        // A one-line label keeps its side margins (`……` is two full-width cells, `?123` on a
        // narrow key), shrinking to fit as iOS `minimumScaleFactor` does.
        if (!label.contains('\n')) fitLabelToKey(labelPaint, label, w, h)
        labelPaint.color = labelColorArgb
        labelPaint.alpha = if (mode == KeyboardMode.CHARACTERS && data.code == KeyCode.SPACE) 120 else 255

        val centerX = w / 2.0f
        val centerY = h / 2.0f + (labelPaint.textSize - labelPaint.descent()) / 2.0f

        // A key with its own custom long-press list shows no built-in hint (iOS ButtonTextProvider).
        val isTpsWithPopup = keyboardLayoutType == "tps" && data.isTpsGlyphWithPopup() && !hasCustomCallouts

        drawIntoCanvas { compose ->
            val nativeCanvas = compose.nativeCanvas
            if (isTpsWithPopup) {
                // Main glyph at bottom (smaller); popup callouts on top.
                labelPaint.textSize = baseTextSize * 0.78f
                fitLabelToKey(labelPaint, label, w, h)
                val bottomY = h * 0.80f
                hintPaint.color = labelPaint.color
                hintPaint.alpha = 130
                hintPaint.typeface = labelPaint.typeface
                val labelInkTop = bottomY + inkBounds(labelPaint, label, inkRect).top
                if (data.popup.size >= 2) {
                    hintPaint.textSize = baseTextSize * 0.48f
                    val left = data.popup[0].label
                    val right = data.popup[1].label
                    // The pair must also fit between the side insets: shrink before placing.
                    shrinkToWidth(hintPaint, left + right, KeyLabelGeometry.maxLabelWidth(w, h) - h * KeyLabelGeometry.HINT_PAIR_GAP)
                    val topY = fitHintAboveLabel(hintPaint, listOf(left, right), h, labelInkTop, inkRect)
                    val (leftX, rightX) =
                        KeyLabelGeometry.hintPairCentres(centerX, h, hintPaint.measureText(left), hintPaint.measureText(right))
                    hintPaint.textAlign = Paint.Align.CENTER
                    nativeCanvas.drawText(left, leftX, topY, hintPaint)
                    nativeCanvas.drawText(right, rightX, topY, hintPaint)
                } else {
                    hintPaint.textSize = baseTextSize * 0.52f
                    val topY = fitHintAboveLabel(hintPaint, listOf(data.popup[0].label), h, labelInkTop, inkRect)
                    hintPaint.textAlign = Paint.Align.CENTER
                    nativeCanvas.drawText(data.popup[0].label, centerX, topY, hintPaint)
                }
                nativeCanvas.drawText(label, centerX, bottomY, labelPaint)
            } else if (label.contains('\n')) {
                // Two-line split: only the first 2 lines are honored.
                val lines = label.split('\n')
                nativeCanvas.drawText(lines[0], centerX, centerY * 0.70f, labelPaint)
                nativeCanvas.drawText(lines[1], centerX, centerY * 1.30f, labelPaint)
            } else {
                drawCentred(nativeCanvas, label, centerX, centerY, labelPaint, inkRect)
            }

            // TPS punctuation hint: "。" above the TPS table's own "，" only (iOS punctuationActions), so a
            // symbol key moved onto a TPS custom layout draws none.
            if (keyboardLayoutType == "tps" &&
                mode == KeyboardMode.CHARACTERS &&
                data.type == KeyType.CHARACTER &&
                data.label == "，" &&
                data.popup.isNotEmpty() &&
                !hasCustomCallouts
            ) {
                hintPaint.textSize = baseTextSize * 0.52f
                hintPaint.color = labelPaint.color
                hintPaint.alpha = 130
                hintPaint.typeface = labelPaint.typeface
                hintPaint.textAlign = Paint.Align.CENTER
                val labelInkTop = centerY + inkBounds(labelPaint, label, inkRect).top
                val hintY = fitHintAboveLabel(hintPaint, listOf(data.popup[0].label), h, labelInkTop, inkRect)
                drawCentred(nativeCanvas, data.popup[0].label, centerX, hintY, hintPaint, inkRect)
            }

            // Tone diacritics + MOE1/MOE2 punctuation hints. Skipped for TPS.
            if (data.type == KeyType.CHARACTER && keyboardLayoutType != "tps") {
                val toneHint = toneHintForCode(data.code, inputMode)
                val moeHint = if ((keyboardLayoutType == "moe1" || keyboardLayoutType == "moe2") && !hasCustomCallouts) {
                    moe1HintForCode(data.code)
                } else {
                    null
                }
                val hint = toneHint ?: moeHint
                if (hint != null && hint != " ") {
                    val isMoe1TextHint = moeHint != null
                    hintPaint.textSize = baseTextSize * if (isMoe1TextHint) 0.60f else 1.30f
                    hintPaint.color = labelPaint.color
                    hintPaint.alpha = if (isMoe1TextHint) 150 else 100
                    hintPaint.typeface = Typeface.DEFAULT
                    hintPaint.textAlign = Paint.Align.CENTER
                    val hintY =
                        if (isMoe1TextHint) {
                            h * if (data.code == 45) 0.35f else 0.40f
                        } else {
                            // The tone mark's ink, not a fixed baseline, sits right above the digit's ink.
                            // Fitted from every mark, so the row shares one scale and one baseline.
                            val labelInkTop = centerY + inkBounds(labelPaint, label, inkRect).top
                            fitHintAboveLabel(hintPaint, TONE_HINT_GLYPHS, h, labelInkTop, inkRect, hugLabel = true)
                        }
                    nativeCanvas.drawText(hint, centerX, hintY, hintPaint)
                }
            }
        }
    }
}

/**
 * Caps [paint] so [label] keeps its side margins: one glyph by the key width alone
 * ([KeyLabelGeometry.maxGlyphTextSize], the same for every glyph), several by their advance.
 */
private fun fitLabelToKey(
    paint: Paint,
    label: String,
    keyWidth: Float,
    keyHeight: Float,
) {
    if (label.codePointCount(0, label.length) == 1) {
        paint.textSize = minOf(paint.textSize, KeyLabelGeometry.maxGlyphTextSize(keyWidth, keyHeight))
    } else {
        shrinkToWidth(paint, label, KeyLabelGeometry.maxLabelWidth(keyWidth, keyHeight))
    }
}

/** Draws [text] centred on [centerX]: by its ink for full-width punctuation, else by its advance. */
private fun drawCentred(
    canvas: android.graphics.Canvas,
    text: String,
    centerX: Float,
    baseline: Float,
    paint: Paint,
    scratch: Rect,
) {
    if (!KeyLabelGeometry.centresByInk(text)) {
        canvas.drawText(text, centerX, baseline, paint)
        return
    }
    inkBounds(paint, text, scratch)
    val align = paint.textAlign
    paint.textAlign = Paint.Align.LEFT
    canvas.drawText(text, KeyLabelGeometry.inkCentredX(centerX, scratch.left.toFloat(), scratch.right.toFloat()), baseline, paint)
    paint.textAlign = align
}

/** Shrinks [paint] so [text]'s advance is at most [maxWidth]; never enlarges. */
private fun shrinkToWidth(
    paint: Paint,
    text: String,
    maxWidth: Float,
) {
    val width = paint.measureText(text)
    if (width > maxWidth) paint.textSize *= maxWidth / width
}

/** [text]'s ink bounds at [paint]'s current size, relative to its baseline (written into [out]). */
private fun inkBounds(
    paint: Paint,
    text: String,
    out: Rect,
): Rect = out.also { paint.getTextBounds(text, 0, text.length, it) }

/**
 * Shrinks [paint] (when needed) so the hints' shared ink fits above the label
 * ([KeyLabelGeometry.hintAboveLabel]) and returns their common baseline.
 */
private fun fitHintAboveLabel(
    paint: Paint,
    hints: List<String>,
    keyHeight: Float,
    labelInkTop: Float,
    scratch: Rect,
    hugLabel: Boolean = false,
): Float {
    // Seeded from the glyphs, not the baseline: a tone mark's ink floats well above it.
    var inkTop = Int.MAX_VALUE
    var inkBottom = Int.MIN_VALUE
    for (hint in hints) {
        inkBounds(paint, hint, scratch)
        inkTop = minOf(inkTop, scratch.top)
        inkBottom = maxOf(inkBottom, scratch.bottom)
    }
    val fit = KeyLabelGeometry.hintAboveLabel(keyHeight, labelInkTop, inkTop.toFloat(), inkBottom.toFloat(), hugLabel)
    paint.textSize *= fit.scale
    return fit.baseline
}

/** Keys that switch between the letter and symbol keyboards ("123", "ABC", "#+=", "九宮", "台"). */
private val KEYBOARD_SWITCH_CODES = setOf(KeyCode.VIEW_SYMBOLS, KeyCode.VIEW_CHARACTERS, KeyCode.VIEW_SYMBOLS2, KeyCode.VIEW_GOOD_TAIGI)

/**
 * Per-key text-size scaling rule — direct port of `KeyView.onDraw` switch.
 * Separated so the Canvas body stays focused on draw ordering.
 */
private fun scaleTextSizeForKey(
    data: KeyData,
    label: String,
    baseTextSize: Float,
): Float =
    when {
        // One approximation of iOS KeyboardKit's "123" 16pt / "ABC" 15pt / "#+=" 14pt: ≈16dp on
        // the default 38dp portrait key; scales with key height like every other label.
        data.code in KEYBOARD_SWITCH_CODES -> baseTextSize * 0.72f
        data.code == KeyCode.ENTER && label.isNotEmpty() -> baseTextSize * 0.85f
        data.code == KeyCode.VIEW_NUMERIC_ADVANCED ->
            if (label == "、") baseTextSize else baseTextSize * 0.55f
        data.code == KeyCode.VIEW_NUMERIC || data.code == KeyCode.SPACE -> baseTextSize * 0.55f
        // 3-char keys (MOE2 tsh / chh, wherever a custom layout puts them) shrink to fit; no other
        // built-in key has three characters.
        data.type == KeyType.CHARACTER && label.length >= 3 ->
            baseTextSize * 0.75f
        else -> baseTextSize
    }

/** Sealed visual content — exactly one of icon, label, or empty per key. */
internal sealed interface KeyVisual {
    data object Empty : KeyVisual

    data class Label(
        val label: String,
    ) : KeyVisual

    data class Icon(
        @DrawableRes val drawableRes: Int,
        /** Fallback tint when the theme leaves `keyTextColor` null — `keyEnterFg`
         *  for the enter key, `keyFg` otherwise. `keyTextColor` overrides both. */
        val tintArgb: Int,
        /** A fixed state color (the caps-lock accent) that `keyTextColor` must not override. */
        val isStateAccent: Boolean = false,
    ) : KeyVisual
}

/** Theme attribute snapshot — resolved once per [LocalContext] change so the
 *  per-key remember keys don't all carry separate Int color params. */
internal data class ThemePalette(
    val keyFg: Int,
    val keyEnterFg: Int,
    val accent: Int,
    val keyBg: Int,
    val keyBgPressed: Int,
    val keyBgActive: Int,
    val keyFunctionBg: Int,
    val keyFunctionBgPressed: Int,
    val keyEnterBg: Int,
    val keyEnterBgPressed: Int,
) {
    companion object {
        fun from(context: Context): ThemePalette =
            ThemePalette(
                keyFg = getColorFromAttr(context, R.attr.key_fgColor),
                keyEnterFg = getColorFromAttr(context, R.attr.key_enter_fgColor),
                accent = getColorFromAttr(context, R.attr.colorAccent),
                keyBg = getColorFromAttr(context, R.attr.key_bgColor),
                keyBgPressed = getColorFromAttr(context, R.attr.key_bgColorPressed),
                keyBgActive = getColorFromAttr(context, R.attr.key_bgColorActive),
                keyFunctionBg = getColorFromAttr(context, R.attr.key_function_bgColor),
                keyFunctionBgPressed = getColorFromAttr(context, R.attr.key_function_bgColorPressed),
                keyEnterBg = getColorFromAttr(context, R.attr.key_enter_bgColor),
                keyEnterBgPressed = getColorFromAttr(context, R.attr.key_enter_bgColorPressed),
            )
    }
}

/**
 * Direct port of `KeyView.updateKeyContent`. Pure non-composable function so
 * it can be called from inside `remember { ... }` without composition-scope
 * gymnastics. All Context lookups (theme attrs, drawable / string resources)
 * are pre-resolved into [themeColors] and [resources].
 */
@Suppress("LongParameterList")
private fun resolveKeyVisual(
    data: KeyData,
    mode: KeyboardMode,
    inputMode: String,
    caps: Boolean,
    capsLock: Boolean,
    isNasalMarkerUppercaseEnabled: Boolean,
    isComposing: Boolean,
    isFullWidthPunctuation: Boolean,
    imeOptions: Int,
    confirmKeyLabel: String,
    isPreview: Boolean,
    themeColors: ThemePalette,
    resources: Resources,
): KeyVisual {
    if ((data.type == KeyType.CHARACTER && data.code != KeyCode.SPACE) ||
        data.type == KeyType.NUMERIC
    ) {
        return KeyVisual.Label(computeKeyLetter(data, inputMode, caps, capsLock, isNasalMarkerUppercaseEnabled))
    }

    return when (data.code) {
        KeyCode.TRANSLATE -> KeyVisual.Icon(R.drawable.ic_translate, themeColors.keyFg)
        KeyCode.DELETE -> KeyVisual.Icon(R.drawable.ic_backspace, themeColors.keyFg)
        KeyCode.ENTER -> resolveEnterVisual(
            isPreview = isPreview,
            isComposing = isComposing,
            confirmKeyLabel = confirmKeyLabel,
            imeOptions = imeOptions,
            enterFg = themeColors.keyEnterFg,
        )
        KeyCode.LANGUAGE_SWITCH -> KeyVisual.Icon(R.drawable.ic_language, themeColors.keyFg)
        KeyCode.PHONE_PAUSE -> KeyVisual.Label(resources.getString(R.string.key__phone_pause))
        KeyCode.PHONE_WAIT -> KeyVisual.Label(resources.getString(R.string.key__phone_wait))
        KeyCode.SHIFT -> resolveShiftVisual(caps, capsLock, themeColors)
        KeyCode.SPACE -> resolveSpaceVisual(mode, inputMode, themeColors.keyFg)
        KeyCode.SWITCH_TO_MEDIA_CONTEXT ->
            KeyVisual.Icon(R.drawable.ic_sentiment_satisfied, themeColors.keyFg)
        KeyCode.SWITCH_TO_TEXT_CONTEXT,
        KeyCode.VIEW_CHARACTERS,
        -> KeyVisual.Label(resources.getString(R.string.key__view_characters))
        // The key of its own in English is named for the language, the one in place of `ABC` for the grid.
        KeyCode.VIEW_GOOD_TAIGI -> KeyVisual.Label(
            resources.getString(if (mode == KeyboardMode.CHARACTERS) R.string.key__view_taigi else R.string.key__view_good_taigi),
        )
        KeyCode.VIEW_NUMERIC -> KeyVisual.Label(resources.getString(R.string.key__view_numeric))
        KeyCode.VIEW_NUMERIC_ADVANCED -> {
            // In SYMBOLS mode with full-width punctuation, this slot becomes "、".
            val label = if (isFullWidthPunctuation && mode == KeyboardMode.SYMBOLS) {
                "、"
            } else {
                resources.getString(R.string.key__view_numeric)
            }
            KeyVisual.Label(label)
        }
        KeyCode.VIEW_PHONE -> KeyVisual.Label(resources.getString(R.string.key__view_phone))
        KeyCode.VIEW_PHONE2 -> KeyVisual.Label(resources.getString(R.string.key__view_phone2))
        KeyCode.VIEW_SYMBOLS -> KeyVisual.Label(resources.getString(R.string.key__view_symbols))
        KeyCode.VIEW_SYMBOLS2 -> KeyVisual.Label(resources.getString(R.string.key__view_symbols2))
        else -> KeyVisual.Empty
    }
}

internal fun resolveEnterVisual(
    isPreview: Boolean,
    isComposing: Boolean,
    confirmKeyLabel: String,
    imeOptions: Int,
    enterFg: Int,
): KeyVisual {
    if (isPreview) {
        return KeyVisual.Icon(R.drawable.ic_keyboard_return, enterFg)
    }
    if (isComposing) {
        return KeyVisual.Label(confirmKeyLabel)
    }
    val drawableRes = if (imeOptions and EditorInfo.IME_FLAG_NO_ENTER_ACTION > 0) {
        R.drawable.ic_keyboard_return
    } else {
        when (imeOptions and EditorInfo.IME_MASK_ACTION) {
            EditorInfo.IME_ACTION_DONE -> R.drawable.ic_done
            EditorInfo.IME_ACTION_GO,
            EditorInfo.IME_ACTION_NEXT,
            EditorInfo.IME_ACTION_PREVIOUS,
            -> R.drawable.ic_arrow_right_alt
            EditorInfo.IME_ACTION_NONE -> R.drawable.ic_keyboard_return
            EditorInfo.IME_ACTION_SEARCH -> R.drawable.ic_search
            EditorInfo.IME_ACTION_SEND -> R.drawable.ic_send
            else -> R.drawable.ic_arrow_right_alt
        }
    }
    return KeyVisual.Icon(drawableRes, enterFg)
}

internal fun resolveShiftVisual(
    caps: Boolean,
    capsLock: Boolean,
    themeColors: ThemePalette,
): KeyVisual {
    val (drawable, tint) = when {
        caps && capsLock -> R.drawable.ic_keyboard_capslock to themeColors.accent
        caps -> R.drawable.ic_keyboard_capslock to themeColors.keyFg
        else -> R.drawable.ic_keyboard_arrow_up to themeColors.keyFg
    }
    // Caps lock and one-shot caps share the glyph; only the accent tells them apart, so it
    // survives a theme key text color (fixed tier, docs/ui/theme.md § Custom Theme Color Roles).
    return KeyVisual.Icon(drawable, tint, isStateAccent = caps && capsLock)
}

private fun resolveSpaceVisual(
    mode: KeyboardMode,
    inputMode: String,
    keyFg: Int,
): KeyVisual =
    when (mode) {
        KeyboardMode.NUMERIC,
        KeyboardMode.NUMERIC_ADVANCED,
        KeyboardMode.PHONE,
        KeyboardMode.PHONE2,
        -> KeyVisual.Icon(R.drawable.ic_space_bar, keyFg)
        KeyboardMode.CHARACTERS -> {
            val label = when (inputMode) {
                "poj" -> "POJ"
                "tl" -> "TL"
                "tps" -> "TPS"
                "english" -> "EN"
                else -> null
            }
            if (label != null) KeyVisual.Label(label) else KeyVisual.Empty
        }
        else -> KeyVisual.Empty
    }

/**
 * Direct port of `KeyView.getComputedLetter`. Exposed as `internal` so the
 * popup-cell builder can resolve labels for popup KeyData without re-doing
 * the case + nasal + composing-letter rules.
 */
internal fun computeKeyLetter(
    data: KeyData,
    inputMode: String,
    caps: Boolean,
    capsLock: Boolean,
    isNasalMarkerUppercaseEnabled: Boolean,
): String {
    if (data.code == KeyCode.URI_COMPONENT_TLD) {
        return if (caps) {
            data.label.uppercase(Locale.getDefault())
        } else {
            data.label.lowercase(Locale.getDefault())
        }
    }
    val baseLabel = if (data.label.isNotEmpty() && data.label != data.code.toChar().toString()) {
        data.label
    } else {
        data.code.toChar().toString()
    }
    if (baseLabel == "˙") return "·"
    // The POJ `nn` key shows the marker it composes; its case (`ᴺ` under caps
    // only while Nasal mark in POJ capitals is ᴺ, §53) is the engine's rule, applied below like
    // the literal `ⁿ` long-press cell's.
    val label = if (baseLabel == "nn" && inputMode == "poj") "ⁿ" else baseLabel
    return KeyLabelCaseCache.getOrCompute(
        label,
        caps,
        capsLock,
        isNasalMarkerUppercaseEnabled,
    )
}

/** Resolved drop-shadow geometry for a key. */
internal data class KeyShadowSpec(
    val radiusDp: Float,
    val offsetYDp: Float,
    val alpha: Float,
)

/**
 * Maps a key-shadow intensity to drop-shadow geometry, or null for no shadow.
 * `0 = none`; `1..4` -> radius = intensity dp, offsetY = intensity/2 dp, fixed
 * alpha. Pure so the mapping is JVM-unit-testable. Mirrors iOS
 * `ButtonShadowStyle(size: keyShadowIntensity)`.
 */
internal fun keyShadowSpec(intensity: Float): KeyShadowSpec? =
    if (intensity > 0f) {
        KeyShadowSpec(radiusDp = intensity, offsetYDp = intensity / 2f, alpha = KEY_SHADOW_ALPHA)
    } else {
        null
    }

private const val KEY_SHADOW_ALPHA = 0.30f

/** Direct port of `KeyView.applyAppearance` "is this a function key?" check. */
internal fun isFunctionKey(data: KeyData): Boolean =
    data.type == KeyType.MODIFIER ||
        data.type == KeyType.ENTER_EDITING ||
        data.code == KeyCode.DELETE ||
        data.code == KeyCode.SHIFT ||
        data.code == KeyCode.VIEW_NUMERIC ||
        data.code == KeyCode.VIEW_NUMERIC_ADVANCED ||
        data.code == KeyCode.VIEW_SYMBOLS ||
        data.code == KeyCode.VIEW_SYMBOLS2 ||
        data.code == KeyCode.VIEW_CHARACTERS ||
        data.code == KeyCode.VIEW_GOOD_TAIGI

internal fun resolveBackgroundColor(
    themeColors: ThemePalette,
    data: KeyData,
    isFunctionKey: Boolean,
    pressed: Boolean,
    isFullWidthPunctuation: Boolean,
    customFill: Int?,
): Int {
    // Translate key taken OFF the shipped state — half-width marks, a commit
    // leading with the romanization — always wins (legacy:
    // `setBackgroundTintColor(this, R.attr.key_bgColorActive)` fires after
    // `applyAppearance` finishes, overriding any custom fill). Lit for the
    // non-default since hanji-first became the default (USER 2026-09-18): a
    // key lit on a fresh install reads as a mode the user never chose.
    // A custom fill lights the key with its derived pressed fill instead of the fixed grey.
    if (data.code == KeyCode.TRANSLATE && !isFullWidthPunctuation) {
        return customFill?.let(::pressedKeyFillArgb) ?: themeColors.keyBgActive
    }
    // A pressed key takes the derived pressed fill; a translucent fill stays as-is.
    if (customFill != null) return (if (pressed) pressedKeyFillArgb(customFill) else null) ?: customFill

    return when {
        data.code == KeyCode.ENTER ->
            if (pressed) themeColors.keyEnterBgPressed else themeColors.keyEnterBg
        isFunctionKey ->
            if (pressed) themeColors.keyFunctionBgPressed else themeColors.keyFunctionBg
        else ->
            if (pressed) themeColors.keyBgPressed else themeColors.keyBg
    }
}

// Tone hint diacritics for number keys — direct port of legacy
// `KeyView.toneHints`. POJ + TL share all but tone 9.
// Tone 9: POJ uses breve (˘ U+02D8); TL uses double prime (ʺ U+02BA).
private const val TONE_9_POJ = "˘"
private const val TONE_9_TL = "ʺ"

private val toneHints = mapOf(
    49 to "ˊ", // 1 (no mark, drawn as space placeholder downstream)
    50 to "ˊ", // 2  ˊ MODIFIER LETTER ACUTE ACCENT
    51 to "ˋ", // 3  ˋ MODIFIER LETTER GRAVE ACCENT
    53 to "ˆ", // 5  ˆ MODIFIER LETTER CIRCUMFLEX ACCENT
    54 to "ˇ", // 6  ˇ CARON
    55 to "ˉ", // 7  ˉ MODIFIER LETTER MACRON
    56 to "ˈ", // 8  ˈ MODIFIER LETTER VERTICAL LINE
)

/** Every tone mark a number key can show; the row is fitted from all of them together. */
private val TONE_HINT_GLYPHS = toneHints.values.distinct() + listOf(TONE_9_POJ, TONE_9_TL)

/** No tone marks for "0", "1", "4" — render space for layout consistency. */
private val noToneHintCodes = setOf(48, 49, 52)

internal fun toneHintForCode(
    code: Int,
    inputMode: String?,
): String? {
    if (inputMode == "english") return null
    if (code == 57) {
        // Tone 9: POJ uses breve (˘ U+02D8); TL uses double prime (ʺ U+02BA).
        return if (inputMode == "poj") TONE_9_POJ else TONE_9_TL
    }
    if (noToneHintCodes.contains(code)) return " "
    return toneHints[code]
}

private val moe1Hints = mapOf(
    45 to "@",
    44 to ":;",
    46 to "!?",
)

internal fun moe1HintForCode(code: Int): String? = moe1Hints[code]
