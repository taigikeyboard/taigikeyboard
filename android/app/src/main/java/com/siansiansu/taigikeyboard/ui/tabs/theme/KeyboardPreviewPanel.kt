package com.siansiansu.taigikeyboard.ui.tabs.theme

import android.content.Context
import android.view.ContextThemeWrapper
import android.view.inputmethod.EditorInfo
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.ime.dictionary.TaigiWord
import com.siansiansu.taigikeyboard.ime.popup.KeyAnchor
import com.siansiansu.taigikeyboard.ime.popup.NoOpPopupHost
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateDisplayParams
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateMode
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateStripState
import com.siansiansu.taigikeyboard.ime.text.candidates.TaigiCandidateStrip
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyVariation
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiPreviewGrid
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyBounds
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyDimensions
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyDimensionsInput
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyEventDispatcher
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyTouchCoordinator
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardAppearance
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardLayout
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardLayoutData
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardLayoutSolver
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardMode
import com.siansiansu.taigikeyboard.ime.text.keyboard.SplitKeyboardPolicy
import com.siansiansu.taigikeyboard.ime.text.keyboard.isLandscape
import com.siansiansu.taigikeyboard.ime.text.keyboard.showsGoodTaigiGrid
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutManager
import com.siansiansu.taigikeyboard.ime.theme.GoodTaigiWheelStyle
import com.siansiansu.taigikeyboard.ime.theme.KeyboardColorSettings
import com.siansiansu.taigikeyboard.ime.theme.ThemeAppearance
import com.siansiansu.taigikeyboard.ime.theme.getColorFromAttr
import com.siansiansu.taigikeyboard.ime.theme.themeBackground
import com.siansiansu.taigikeyboard.ime.theme.withNightMode
import com.siansiansu.taigikeyboard.typeface.TypefaceLoader

// Live keyboard preview panel with candidate bar. The user-theme editor renders it light (the default):
// a user theme ignores system night mode, as on the keyboard (TaigiKeyboard.syncForcedLight). The
// preview-asset generator (PreviewAssetGeneratorTest) passes [isNightMode] for the night screenshots of
// adaptive themes. Mirrors iOS KeyboardPreviewPanel `colorScheme`.

@Composable
fun KeyboardPreviewPanel(
    prefs: PrefHelper,
    layoutType: String,
    colorSettings: KeyboardColorSettings,
    candidateTextSizeScale: Float,
    keyHeightScale: Float,
    keyFontSizeScale: Float,
    keyCornerRadius: Float,
    keyBorderWidth: Float,
    fontType: String,
    // The theme editor passes the draft theme's shadow so the preview matches the
    // saved key look. The Layout-tab appearance editor omits it (it has no shadow
    // control) and stays flat.
    keyShadowIntensity: Float = ThemeAppearance.DEFAULT_KEY_SHADOW_INTENSITY,
    goodTaigiWheelStyle: GoodTaigiWheelStyle = GoodTaigiWheelStyle.CIRCLE,
    isNightMode: Boolean = false,
    // The theme editor's preview switch: the GoodTaigi grid or the key rows; null shows the keyboard in use.
    showsGoodTaigi: Boolean? = null,
    // Room under the keys that the theme surface also covers, as the keyboard leaves over the navigation bar.
    bottomInset: Dp = 0.dp,
    // False leaves the expand chevron's place empty, without the divider before it, for the theme editor's own button (PREVIEW_EXPAND_SLOT_WIDTH).
    showsExpandButton: Boolean = true,
) = PreviewConfiguration(isNightMode) {
    // The theme surface (solid / gradient / photo) is painted once behind candidate row + keys, as
    // the IME paints it on `text_input_content`; both children stay transparent over it.
    val isDarkTheme = isSystemInDarkTheme()
    val context = LocalContext.current
    val adaptiveBackground = remember(isDarkTheme) { resolveKeyboardThemeColor(context, R.attr.keyboard_bgColor) }
    Column(modifier = Modifier.fillMaxWidth().themeBackground(colorSettings.surface, fallback = adaptiveBackground)) {
        val resources = LocalResources.current
        // Force Taigi mode preview when user is in English mode — mirrors
        // `LayoutManager.fetchComputedLayoutForPreview`.
        val previewInputMode = if (prefs.inputMode == "english") "tl" else prefs.inputMode

        // Settings activity runs under SettingsTheme; the IME runtime runs under
        // KeyboardTheme. `KeyboardLayout` / `KeyContent` resolve key colors via
        // `LocalContext.current` + `getColorFromAttr(R.attr.key_*)` — under
        // SettingsTheme those attrs miss and resolve to 0 (transparent), which
        // hides the entire keyboard body. Provide a themed context to the
        // preview subtree so attr lookups land on KeyboardTheme.
        val themedContext = remember(context) {
            ContextThemeWrapper(context, R.style.KeyboardTheme)
        }

        // A custom layout's keys are baked into the layout: a switch or an edit of the active one
        // recomputes it, as a layout-type change does.
        val activeCustomLayout by remember(prefs) { prefs.observeActiveCustomLayout() }
            .collectAsState(initial = remember(prefs) { prefs.activeCustomLayout })

        // Candidate Display decides whether the 文/A key is in the bottom row, and with the swap the punctuation width.
        val layoutData = remember(layoutType, activeCustomLayout, previewInputMode, prefs.candidateDisplayMode, prefs.isFullWidthPunctuation, themedContext) {
            val layoutManager = LayoutManager(themedContext, prefs)
            KeyboardLayoutData.from(
                layoutManager.fetchComputedLayoutForPreview(KeyboardMode.CHARACTERS),
            )
        }

        val typeface = remember(fontType, context) {
            TypefaceLoader.getTypefaceByType(fontType, context)
        }

        val appearance = KeyboardAppearance(
            keyboardLayoutType = layoutType,
            inputMode = previewInputMode,
            caps = false,
            capsLock = false,
            isNasalMarkerUppercaseEnabled = prefs.isNasalMarkerUppercaseEnabled,
            isComposing = false,
            isFullWidthPunctuation = prefs.isFullWidthPunctuation,
            isScriptToggleAvailable = prefs.candidateDisplayMode.allowsSwapToggle && previewInputMode != "tps",
            imeOptions = EditorInfo.IME_ACTION_NONE,
            confirmKeyLabel = KeyboardAppearance.confirmKeyLabel(previewInputMode, prefs.isHanjiFirst),
            colorSettings = colorSettings,
            typeface = typeface,
            keyFontSizeScale = keyFontSizeScale,
            keyCornerRadius = keyCornerRadius,
            keyBorderWidth = keyBorderWidth,
            keyShadowIntensity = keyShadowIntensity,
            keyHeightScale = keyHeightScale,
            candidateTextSizeScale = candidateTextSizeScale,
            goodTaigiWheelStyle = goodTaigiWheelStyle,
            customCalloutLabels = remember(activeCustomLayout, previewInputMode) { prefs.customCalloutLabels(previewInputMode) },
        )

        // Solve dimensions inline so `KeyboardLayout` can be invoked with
        // a non-null `keyDimensions` argument. `BoxWithConstraints` would
        // also work but the explicit solve keeps the preview composable
        // identical in shape to its production-side counterpart.
        androidx.compose.foundation.layout.BoxWithConstraints(modifier = Modifier.fillMaxWidth()) {
            val containerWidthPx = constraints.maxWidth
            if (containerWidthPx == 0) return@BoxWithConstraints
            val keyDimensions = previewKeyDimensions(containerWidthPx, keyHeightScale, candidateTextSizeScale)
            val coordinator = remember { KeyTouchCoordinator(NoOpPopupHost, NoOpKeyEventDispatcher) }
            val storedGrid by remember(prefs) { prefs.observeGoodTaigiGridConfig() }.collectAsState(initial = remember(prefs) { prefs.goodTaigiGridConfig })
            // The config's first flag is the switch (showsGoodTaigiGrid).
            val grid = if (showsGoodTaigi == null) storedGrid else (if (showsGoodTaigi) "1" else "0") + storedGrid.drop(1)
            Column {
                CandidatePreviewRow(
                    prefs = prefs,
                    layoutType = layoutType,
                    colorSettings = colorSettings,
                    candidateTextSizeScale = candidateTextSizeScale,
                    fontType = fontType,
                    heightPx = previewBarHeightPx(keyDimensions),
                    showsExpandButton = showsExpandButton,
                )
                CompositionLocalProvider(LocalContext provides themedContext) {
                    if (showsGoodTaigiGrid(grid, KeyboardMode.CHARACTERS, previewInputMode, isSplit = false)) {
                        GoodTaigiPreviewGrid(grid, appearance, keyDimensions, rowCount = layoutData.rows.size)
                    } else {
                        KeyboardLayout(
                            layoutData = layoutData,
                            keyDimensions = keyDimensions,
                            appearance = appearance,
                            keyVariation = KeyVariation.NORMAL,
                            coordinator = coordinator,
                            popupHost = NoOpPopupHost,
                            isPreview = true,
                        )
                    }
                }
            }
        }
        Spacer(Modifier.height(bottomInset))
    }
}

// The place of the candidate bar's expand chevron at the bar's end: a 48dp button and its 4dp margin (`smartbar.xml`).
internal val PREVIEW_EXPAND_SLOT_WIDTH = 52.dp

/** The preview's candidate bar height, for what the theme editor lays over the bar. */
@Composable
internal fun previewCandidateBarHeight(
    keyHeightScale: Float,
    candidateTextSizeScale: Float,
): Dp {
    // The bar's height does not depend on the width.
    val heightPx = previewBarHeightPx(previewKeyDimensions(containerWidthPx = 0, keyHeightScale, candidateTextSizeScale))
    return with(LocalDensity.current) { heightPx.toDp() }
}

// The bar grows with the keys and the candidate text (SmartbarView.setHeightFactor).
@Composable
private fun previewBarHeightPx(keyDimensions: KeyDimensions): Int = (LocalResources.current.getDimension(R.dimen.smartbar_height) * keyDimensions.smartbarHeightFactor).toInt()

@Composable
private fun previewKeyDimensions(
    containerWidthPx: Int,
    keyHeightScale: Float,
    candidateTextSizeScale: Float,
): KeyDimensions {
    val resources = LocalResources.current
    val isLandscape = isLandscape()
    return KeyboardLayoutSolver.solveKeyDimensions(
        KeyDimensionsInput(
            containerWidth = containerWidthPx,
            keyMarginH = resources.getDimensionPixelSize(R.dimen.key_marginH),
            keyMarginV = resources.getDimensionPixelSize(R.dimen.key_marginV),
            baseKeyHeight = resources.getDimension(R.dimen.key_height),
            isLandscape = isLandscape,
            keyHeightScale = keyHeightScale,
            candidateTextSizeScale = candidateTextSizeScale,
            // As KeyboardImeRoot decides it; the preview never splits.
            compactLandscapeHeight =
                SplitKeyboardPolicy.useCompactLandscapeHeight(
                    isLandscape = isLandscape,
                    isSplit = false,
                    screenHeightDp = LocalConfiguration.current.screenHeightDp,
                ),
        ),
    )
}

// Preview mode never fires pointer events into the coordinator — the
// `Modifier.pointerInteropFilter` branch in [KeyboardLayout] short-circuits
// to `coordinator.previewHitTest` and never calls back into the dispatcher.
// The stub satisfies the type contract; the methods are unreachable.
private object NoOpKeyEventDispatcher : KeyEventDispatcher {
    override fun dispatchKeyPress(data: KeyData) = Unit

    override fun showInputMethodPicker() = Unit

    override fun keyPressVibrate() = Unit

    override fun keyPressSound(data: KeyData) = Unit

    override val longPressDelayMs: Long = 0L

    override val cursorSwipeUnitPx: Int = 1

    override fun tryBeginCursorSwipe(): Boolean = false

    override fun moveCursor(steps: Int) = Unit

    override val isSpaceFlickEnabled: Boolean = false

    override val isSpaceFlickAllowed: Boolean = false

    override val spaceFlickMinTravelPx: Float = 1f

    override fun onSpaceFlick() = Unit

    override fun resolveAnchor(
        bounds: KeyBounds,
        keyboardWidth: Int,
        desiredKeyWidth: Int,
        desiredKeyHeight: Int,
    ): KeyAnchor =
        KeyAnchor(
            data = bounds.data,
            measuredWidth = bounds.visible.width,
            measuredHeight = bounds.visible.height,
            xInKeyboard = bounds.visible.left,
            keyboardWidth = keyboardWidth,
            xInWindow = 0,
            yInWindow = 0,
            computedLabel = "",
            popupCells = lazyOf(emptyList()),
            isLandscape = false,
            desiredKeyWidth = desiredKeyWidth,
            desiredKeyHeight = desiredKeyHeight,
        )
}

private val sampleCandidates =
    listOf(
        TaigiWord(id = 1, roman = "mī-tê", hanji = "麵茶"),
        TaigiWord(id = 2, roman = "kú-nî", hanji = "久年"),
        TaigiWord(id = 3, roman = "gîm-á", hanji = "砛仔"),
    )

// Renders [content] under a configuration pinned to [isNightMode] so theme attrs and
// isSystemInDarkTheme() resolve that way (LocalResources derives from LocalContext).
@Composable
private fun PreviewConfiguration(
    isNightMode: Boolean,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val configuration = LocalConfiguration.current
    val pinnedConfiguration =
        remember(configuration, isNightMode) { configuration.withNightMode(isNightMode) }
    val pinnedContext = remember(context, pinnedConfiguration) { context.createConfigurationContext(pinnedConfiguration) }
    CompositionLocalProvider(
        LocalContext provides pinnedContext,
        LocalConfiguration provides pinnedConfiguration,
        content = content,
    )
}

private fun resolveKeyboardThemeColor(
    context: Context,
    attrId: Int,
): Color {
    val themed = ContextThemeWrapper(context, R.style.KeyboardTheme)
    return Color(getColorFromAttr(themed, attrId))
}

// The candidate bar: the keyboard's own strip between the buttons of `smartbar.xml`, which are Views there.
@Composable
private fun CandidatePreviewRow(
    prefs: PrefHelper,
    layoutType: String,
    colorSettings: KeyboardColorSettings,
    candidateTextSizeScale: Float,
    fontType: String,
    heightPx: Int,
    showsExpandButton: Boolean,
) {
    val context = LocalContext.current
    val isDarkTheme = isSystemInDarkTheme()

    @Composable
    fun attr(id: Int): Color = remember(context, isDarkTheme, id) { resolveKeyboardThemeColor(context, id) }

    val iconTint = attr(R.attr.smartbar_fgColor)
    // Same chrome tint the live strip paints (SmartbarView.applyChromeForeground).
    val candidateText = colorSettings.candidateTextColor?.let { Color(it) }
    val chromeTint = candidateText ?: iconTint
    val dividerColor = candidateText ?: iconTint.copy(alpha = 0.3f)
    val tints = colorSettings.candidateTints
    // Same params the live strip gets (SmartbarManager.currentDisplay).
    val display =
        CandidateDisplayParams(
            isHanjiFirst = prefs.isHanjiFirst,
            candidateDisplayMode = prefs.candidateDisplayMode,
            fontType = fontType,
            layoutType = layoutType,
            textSizeScale = candidateTextSizeScale,
            candidateTextColor = colorSettings.candidateTextColor,
            themeTitleColor = attr(R.attr.smartbar_candidate_fgColor).toArgb(),
            themeSubtitleColor = attr(R.attr.smartbar_candidate_subtitle_fgColor).toArgb(),
            themeKeyBgColor = tints?.first ?: attr(R.attr.key_bgColor).toArgb(),
            themePressedHighlightColor = tints?.second ?: attr(R.attr.semiTransparentColor).toArgb(),
            smartbarHeightPx = heightPx,
        )

    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .height(with(LocalDensity.current) { heightPx.toDp() })
                // A custom background is painted by the panel behind this row; the adaptive default keeps the attr.
                .background(if (colorSettings.background != null) Color.Transparent else attr(R.attr.smartbar_bgColor)),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            painter = painterResource(R.drawable.ic_add),
            contentDescription = null,
            modifier = Modifier.padding(start = 2.dp).size(36.dp).padding(6.dp),
            tint = chromeTint,
        )
        TaigiCandidateStrip(
            state = CandidateStripState(CandidateMode.Taigi(sampleCandidates), display, updateSeq = 0L),
            onCandidateClick = { _, _ -> },
            modifier = Modifier.weight(1f),
        )
        if (showsExpandButton) {
            Box(
                modifier =
                    Modifier
                        .width(1.dp)
                        .height(32.dp)
                        .background(dividerColor),
            )
            Icon(
                painter = painterResource(R.drawable.ic_keyboard_arrow_down),
                contentDescription = null,
                modifier = Modifier.padding(end = 4.dp).size(48.dp).padding(2.dp),
                tint = chromeTint,
            )
        } else {
            Spacer(Modifier.width(PREVIEW_EXPAND_SLOT_WIDTH))
        }
    }
}
