// Compose content for the expanded candidate overlay — a LazyColumn of pixel-packed candidate
// rows + a fixed right-side control panel (collapse / page / translate). Honors the
// user-customizable candidate theme attrs (smartbar_bgColor / candidate fg colors / key_bgColor).
// Migrated from the legacy RecyclerView CandidateOverlayView; mirrors iOS ExpandedCandidateOverlay.

package com.siansiansu.taigikeyboard.ime.text.overlays

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFontFamilyResolver
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.ParagraphIntrinsics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.dictionary.TaigiWord
import com.siansiansu.taigikeyboard.ime.settings.CandidateDisplayMode
import com.siansiansu.taigikeyboard.ime.text.candidates.CandidateRowLayout
import com.siansiansu.taigikeyboard.ime.text.candidates.candidateCellBackground
import com.siansiansu.taigikeyboard.ime.text.candidates.candidateCellText
import com.siansiansu.taigikeyboard.ime.text.candidates.candidateLineStyle
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardAppearance
import com.siansiansu.taigikeyboard.ime.text.keyboard.computeBottomInsetPadding
import com.siansiansu.taigikeyboard.ime.text.smartbar.KeyboardChromeColors
import com.siansiansu.taigikeyboard.ime.text.smartbar.iconRes
import com.siansiansu.taigikeyboard.ime.theme.ThemeSurface
import com.siansiansu.taigikeyboard.ime.theme.getColorFromAttr
import com.siansiansu.taigikeyboard.ime.theme.themeBackground
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.ceil
import androidx.compose.ui.text.font.Typeface as ComposeTypeface

private const val ITEMS_PER_PAGE = 20
private const val PRIMARY_TEXT_SIZE_SP = 21f
private const val SUBTITLE_TEXT_SIZE_SP = 19f
private const val MINIMUM_CELL_WIDTH_DP = 44f
private const val CELL_HORIZONTAL_PADDING_DP = 20f

internal const val ROW_DIVIDER_TEST_TAG = "candidateRowDivider"

// Right reserved width fed to the row packer: 60dp control panel + 8dp gap + 4dp row margins.
private const val RIGHT_RESERVED_DP = 72f

// Click protection window: a show() must briefly swallow cell taps so the expand-button press
// that opened the overlay does not fall through onto a cell underneath it.
private const val CLICK_PROTECTION_MS = 150L

private val CellCornerRadius = 10.dp
private val CellMinHeight = 58.dp
private val CellVerticalPadding = 7.dp
private val CellHorizontalPadding = 8.dp
private val RowHorizontalMargin = 2.dp
private val RowVerticalMargin = 1.dp

private val ControlPanelWidth = 60.dp
private val ControlButtonCorner = 8.dp
private val CollapseButtonHeight = 56.dp
private val PageButtonSize = 45.dp

/**
 * Expanded candidate grid + right control panel.
 *
 * Row breaks are computed by [CandidateRowLayout.arrangeRows] from Compose text measurement in
 * the cells' own title style. Two-line cell widths are measured as max(roman, hanji) so toggling translate swaps text without reflowing
 * the grid; single-line mixed/COMBINED cells measure their rendered title (see [measureCellWidth]).
 *
 * @param resetKey bumped on each overlay show(); re-arms click protection and resets scroll/page.
 */
@Composable
fun CandidateOverlayContent(
    suggestions: List<TaigiWord>,
    typeface: android.graphics.Typeface,
    isTPSLayout: Boolean,
    isHanjiFirst: Boolean,
    /** Lights the 文/A control button — the punctuation width it flips, not the candidate projection above. */
    isFullWidthPunctuation: Boolean,
    candidateDisplayMode: CandidateDisplayMode,
    resetKey: Int,
    surface: ThemeSurface?,
    candidateTextColor: Int?,
    firstCandidateColor: Int,
    pressedColor: Int,
    controlPressedColor: Int?,
    onSuggestionSelected: (TaigiWord, Int) -> Unit,
    onCollapse: () -> Unit,
    onTranslateToggle: () -> Unit,
    modifier: Modifier = Modifier,
    /** Navigation-bar inset the keyboard body pads by; the overlay covers that band too. */
    bottomInset: Dp = computeBottomInsetPadding(),
) {
    val context = LocalContext.current
    val colors = rememberCandidateOverlayColors(resetKey, candidateTextColor, firstCandidateColor, pressedColor, controlPressedColor)
    val fontFamily = remember(typeface) { FontFamily(ComposeTypeface(typeface)) }

    // Click protection re-arms on every show() (resetKey bump); updateSuggestions must NOT re-arm.
    var isClickEnabled by remember(resetKey) { mutableStateOf(false) }
    LaunchedEffect(resetKey) {
        delay(CLICK_PROTECTION_MS)
        isClickEnabled = true
    }

    val displayMetrics = context.resources.displayMetrics
    // Static per session (density / dimen) — remember so show/translate recompositions
    // don't redo the resource lookup + arithmetic.
    val rightReservedPx = remember(context) { (RIGHT_RESERVED_DP * displayMetrics.density + 0.5f).toInt() }
    val spacingPx = remember(context) { context.resources.getDimensionPixelSize(R.dimen.smartbar_button_margin) }
    val minCellWidthPx = remember(context) { (MINIMUM_CELL_WIDTH_DP * displayMetrics.density + 0.5f).toInt() }
    val cellPaddingPx = remember(context) { (CELL_HORIZONTAL_PADDING_DP * displayMetrics.density + 0.5f).toInt() }

    // Cells are measured with the exact title style they render with, so measure and render
    // cannot drift. ParagraphIntrinsics gives the one-line width without laying the text out;
    // widths are kept across suggestion updates (titles repeat keystroke to keystroke).
    val fontFamilyResolver = LocalFontFamilyResolver.current
    val density = LocalDensity.current
    val titleStyle = remember(fontFamily) { candidateLineStyle(PRIMARY_TEXT_SIZE_SP, Color.Unspecified, fontFamily) }
    val titleWidths = remember(titleStyle, density, fontFamilyResolver) { HashMap<String, Int>() }

    val listState = rememberLazyListState()
    val scope = rememberCoroutineScope()
    var currentPage by remember(resetKey) { mutableIntStateOf(0) }

    // Scroll to top whenever the overlay is shown or its suggestions are replaced (matches the
    // legacy resetScrollPosition() called from both show() and updateSuggestions()).
    LaunchedEffect(resetKey, suggestions) {
        currentPage = 0
        listState.scrollToItem(0)
    }

    // Custom theme: paint the theme surface as an opaque backdrop so the overlay stays
    // continuous with the painted keyboard. The overlay is a SIBLING of the painted
    // text_input_content (not a child), so it must paint the surface itself — a
    // transparent overlay would reveal the transparent IME window. The adaptive default
    // falls back to the solid `?smartbar_bgColor` chrome. This overlay spans the full
    // keyboard, so no top inset is needed (the offset panels pass smartbar height). The surface
    // runs under the navigation bar like the keyboard's; the grid and controls stop above it.
    BoxWithConstraints(
        modifier =
            modifier
                .fillMaxSize()
                .themeBackground(surface, colors.background)
                .padding(bottom = bottomInset),
    ) {
        // Rows pack into the overlay's own width (the IME window can be narrower than the
        // screen, e.g. beside a landscape navigation bar), less the control lane.
        val availableWidthPx = constraints.maxWidth - rightReservedPx

        // Rows do NOT depend on isHanjiFirst: two-line cell width is max(roman, hanji), both at
        // the title size, and COMBINED single-line titles are swap-invariant, so a swap never
        // reflows. They DO depend on candidateDisplayMode: a mixed cell — marked split cell or an
        // unmarked (hanji-led) row (§42 second exception) — measures its rendered single-line title.
        val rows =
            remember(suggestions, isTPSLayout, titleStyle, candidateDisplayMode, density, fontFamilyResolver, availableWidthPx) {
                val titleWidth = { text: String ->
                    titleWidths.getOrPut(text) {
                        ceil(ParagraphIntrinsics(text, titleStyle, emptyList(), density, fontFamilyResolver).maxIntrinsicWidth).toInt()
                    }
                }
                CandidateRowLayout.arrangeRows(suggestions, availableWidthPx, spacingPx) { word ->
                    measureCellWidth(word, isTPSLayout, candidateDisplayMode, titleWidth, minCellWidthPx, cellPaddingPx)
                }
            }

        fun rowIndexFor(suggestionIndex: Int): Int {
            if (rows.isEmpty() || suggestions.isEmpty()) return 0
            return minOf((suggestionIndex.toFloat() / suggestions.size * rows.size).toInt(), rows.size - 1)
        }

        LazyColumn(
            state = listState,
            modifier = Modifier.fillMaxSize(),
            // end=68dp reserves the control-panel lane; top/bottom mirror the legacy recycler padding.
            contentPadding = PaddingValues(top = 6.dp, bottom = 8.dp, end = 68.dp),
        ) {
            itemsIndexed(rows) { rowIndex, row ->
                CandidateRow(
                    row = row,
                    isLastRow = rowIndex == rows.lastIndex,
                    availableWidthPx = availableWidthPx,
                    spacingPx = spacingPx,
                    colors = colors,
                    fontFamily = fontFamily,
                    isTPSLayout = isTPSLayout,
                    isHanjiFirst = isHanjiFirst,
                    candidateDisplayMode = candidateDisplayMode,
                    isClickEnabled = isClickEnabled,
                    onCellClick = { word, index ->
                        onSuggestionSelected(word, index)
                        onCollapse()
                    },
                )
            }
        }

        // Faint divider between the grid lane and the control panel. The legacy XML used the framework
        // `?android:attr/dividerVertical` drawable at alpha 0.5; semiTransparentColor (#20…) is a
        // deliberate close approximation (avoids loading a framework drawable into Compose). A theme
        // candidateTextColor overrides it (see [CandidateOverlayColors.divider]).
        Box(
            modifier =
                Modifier
                    .align(Alignment.TopEnd)
                    .padding(top = 6.dp, end = ControlPanelWidth, bottom = 8.dp)
                    .width(1.dp)
                    .fillMaxHeight()
                    .background(colors.divider),
        )

        ControlPanel(
            modifier = Modifier.align(Alignment.TopEnd),
            colors = colors,
            // No 文/A under TPS (always hanji, always full-width) or Romanization Only
            // (always half-width); under Hanji with Romanization it flips punctuation width.
            showTranslate = !isTPSLayout && candidateDisplayMode.allowsSwapToggle,
            isTranslateActivated = isFullWidthPunctuation,
            onCollapse = onCollapse,
            onPageUp = {
                val newStart = maxOf(0, currentPage * ITEMS_PER_PAGE - ITEMS_PER_PAGE)
                if (newStart < suggestions.size) {
                    currentPage = newStart / ITEMS_PER_PAGE
                    scope.launch { listState.scrollToItem(rowIndexFor(newStart)) }
                }
            },
            onPageDown = {
                val newStart = minOf(suggestions.size - 1, (currentPage + 1) * ITEMS_PER_PAGE)
                if (newStart in suggestions.indices) {
                    currentPage = newStart / ITEMS_PER_PAGE
                    scope.launch { listState.scrollToItem(rowIndexFor(newStart)) }
                }
            },
            onTranslateToggle = onTranslateToggle,
        )
    }
}

@Composable
private fun CandidateRow(
    row: List<CandidateRowLayout.RowItem>,
    isLastRow: Boolean,
    availableWidthPx: Int,
    spacingPx: Int,
    colors: CandidateOverlayColors,
    fontFamily: FontFamily,
    isTPSLayout: Boolean,
    isHanjiFirst: Boolean,
    candidateDisplayMode: CandidateDisplayMode,
    isClickEnabled: Boolean,
    onCellClick: (TaigiWord, Int) -> Unit,
) {
    val density = LocalDensity.current

    // Distribute leftover width equally across all cells — replicates the legacy
    // LinearLayout `width = measuredWidth, weight = 1` (base width + equal share of slack).
    val totalMeasured = row.sumOf { it.measuredWidth }
    val totalSpacing = spacingPx * (row.size - 1).coerceAtLeast(0)
    val leftover = (availableWidthPx - totalMeasured - totalSpacing).coerceAtLeast(0)
    val bonus = if (row.isNotEmpty()) leftover / row.size else 0

    Column(modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier =
                Modifier
                    .fillMaxWidth()
                    // One height for every cell in the row (its tallest), so a short cell's text
                    // centres on the same line as its neighbours'.
                    .height(IntrinsicSize.Min)
                    .padding(horizontal = RowHorizontalMargin, vertical = RowVerticalMargin),
        ) {
            row.forEachIndexed { cellIndex, item ->
                if (cellIndex > 0) Spacer(Modifier.width(with(density) { spacingPx.toDp() }))
                // Render at exactly the packer's measuredWidth (+ stretch bonus) — the legacy cell's
                // android:minWidth=64dp never bound because LinearLayout used an exact-width LayoutParams,
                // so coercing to 64dp here would overflow a packed row into the control lane.
                val widthPx = item.measuredWidth + bonus
                CandidateCell(
                    item = item,
                    cellWidth = with(density) { widthPx.toDp() },
                    colors = colors,
                    fontFamily = fontFamily,
                    isTPSLayout = isTPSLayout,
                    isHanjiFirst = isHanjiFirst,
                    candidateDisplayMode = candidateDisplayMode,
                    onClick = { if (isClickEnabled) onCellClick(item.word, item.originalIndex) },
                )
            }
        }
        if (!isLastRow) {
            Box(
                modifier =
                    Modifier
                        .fillMaxWidth()
                        // Spans the row like its cells; the LazyColumn content padding already keeps
                        // it out of the control-panel lane.
                        .padding(horizontal = RowHorizontalMargin)
                        .testTag(ROW_DIVIDER_TEST_TAG)
                        .height(1.dp)
                        .background(colors.divider),
            )
        }
    }
}

/** Same cells as the expand button. Only the grid owns the active pointer. */
@Composable
internal fun HeldCandidatePanel(
    words: List<TaigiWord>,
    focused: Int,
    appearance: KeyboardAppearance,
    isTPSLayout: Boolean,
    isHanjiFirst: Boolean,
    candidateDisplayMode: CandidateDisplayMode,
    modifier: Modifier,
) {
    val context = LocalContext.current
    val settings = appearance.colorSettings
    val tints = settings.candidateTints
    val colors = rememberCandidateOverlayColors(
        settings.hashCode(),
        settings.candidateTextColor,
        tints?.first ?: getColorFromAttr(context, R.attr.key_bgColor),
        tints?.second ?: getColorFromAttr(context, R.attr.semiTransparentColor),
        null,
    )
    val font = remember(appearance.typeface) { FontFamily(ComposeTypeface(appearance.typeface)) }
    val first = focused / 16 * 16
    BoxWithConstraints(modifier.themeBackground(settings.surface, colors.background)) {
        val width = maxWidth / 4
        val height = maxHeight / 4
        Column {
            repeat(4) { row ->
                Row(Modifier.height(height)) {
                    repeat(4) { col ->
                        val index = first + row * 4 + col
                        if (index in words.indices) {
                            CandidateCell(
                                CandidateRowLayout.RowItem(words[index], index, with(LocalDensity.current) { width.roundToPx() }),
                                width,
                                colors,
                                font,
                                isTPSLayout,
                                isHanjiFirst,
                                candidateDisplayMode,
                                onClick = null,
                                focused = index == focused,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun CandidateCell(
    item: CandidateRowLayout.RowItem,
    cellWidth: Dp,
    colors: CandidateOverlayColors,
    fontFamily: FontFamily,
    isTPSLayout: Boolean,
    isHanjiFirst: Boolean,
    candidateDisplayMode: CandidateDisplayMode,
    onClick: (() -> Unit)?,
    focused: Boolean = false,
) {
    val word = item.word
    // First candidate (engine ranker top, index 0) gets the filled keycap-color hint — mirrors
    // the strip + iOS overlay. Keyed on the packer's originalIndex.
    val isFirstCandidate = item.originalIndex == 0 && (onClick != null || focused)
    val interaction = remember { MutableInteractionSource() }
    val isPressed by interaction.collectIsPressedAsState()

    val backgroundColor =
        candidateCellBackground(
            isPressed = isPressed || focused,
            isFirstCandidate = isFirstCandidate,
            firstCandidateColor = colors.firstCandidateBackground,
            pressedColor = colors.pressed,
        )

    Box(
        modifier =
            Modifier
                .width(cellWidth)
                .heightIn(min = CellMinHeight)
                .fillMaxHeight()
                .then(if (onClick == null) Modifier else Modifier.clickable(interactionSource = interaction, indication = null, onClick = onClick)),
        contentAlignment = Alignment.Center,
    ) {
        // The first-candidate cell insets its background vertically (legacy InsetDrawable) so the
        // keycap tint sits as a shorter pill; pressed/normal cells fill the full cell bounds.
        Box(
            modifier =
                Modifier
                    .matchParentSize()
                    .padding(vertical = if (isFirstCandidate && !isPressed) CellVerticalPadding else 0.dp)
                    .clip(RoundedCornerShape(CellCornerRadius))
                    .background(backgroundColor),
        )

        if (focused) {
            Box(
                Modifier
                    .align(Alignment.BottomCenter)
                    .padding(bottom = 1.dp)
                    .size(6.dp)
                    .background(colors.primary, RoundedCornerShape(50)),
            )
        }
        Column(
            modifier = if (onClick == null) Modifier.padding(horizontal = 3.dp) else Modifier.padding(vertical = CellVerticalPadding, horizontal = CellHorizontalPadding),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            val displayRoman = if (isTPSLayout) word.tpsText else word.roman
            val (primary, subtitle) =
                candidateCellText(
                    hanji = word.hanji,
                    displayRoman = displayRoman,
                    isTPSLayout = isTPSLayout,
                    candidateDisplayMode = candidateDisplayMode,
                    isHanjiFirst = isHanjiFirst,
                    cellScript = word.additionalInfo[TaigiWord.MetadataKeys.CELL_SCRIPT],
                )

            // BasicText with a full style: M3 Text would merge LocalTextStyle (bodyLarge's 0.5sp
            // letter spacing), which the row measurement does not see. Ellipsis only when a
            // single candidate is wider than the whole row.
            BasicText(
                text = primary,
                style = candidateLineStyle(PRIMARY_TEXT_SIZE_SP, colors.primary, fontFamily),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (subtitle != null) {
                BasicText(
                    text = subtitle,
                    style = candidateLineStyle(SUBTITLE_TEXT_SIZE_SP, colors.subtitle, fontFamily),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.padding(top = 2.dp),
                )
            }
        }
    }
}

@Composable
private fun ControlPanel(
    colors: CandidateOverlayColors,
    showTranslate: Boolean,
    isTranslateActivated: Boolean,
    onCollapse: () -> Unit,
    onPageUp: () -> Unit,
    onPageDown: () -> Unit,
    onTranslateToggle: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier.width(ControlPanelWidth).fillMaxHeight().padding(top = 6.dp, end = 8.dp, bottom = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        ControlButton(
            iconRes = R.drawable.ic_keyboard_arrow_up,
            contentDescription = stringRes(StringKey.KEYBOARD_EXPAND_CANDIDATES),
            colors = colors,
            modifier = Modifier.fillMaxWidth().height(CollapseButtonHeight),
            iconPadding = 12.dp,
            onClick = onCollapse,
        )
        FlexibleGap(3.dp)
        ControlButton(
            iconRes = R.drawable.ic_arrow_triangle_up,
            contentDescription = stringRes(StringKey.COMMON_PAGE_PREVIOUS),
            colors = colors,
            modifier = Modifier.size(PageButtonSize),
            iconPadding = 10.dp,
            onClick = onPageUp,
        )
        FlexibleGap(16.dp)
        ControlButton(
            iconRes = R.drawable.ic_arrow_triangle_down,
            contentDescription = stringRes(StringKey.COMMON_PAGE_NEXT),
            colors = colors,
            modifier = Modifier.size(PageButtonSize),
            iconPadding = 10.dp,
            onClick = onPageDown,
        )
        if (showTranslate) {
            FlexibleGap(25.dp)
            ControlButton(
                iconRes = R.drawable.ic_translate,
                contentDescription = stringRes(StringKey.COMMON_TOGGLE_TRANSLATE_SWAPPED),
                colors = colors,
                modifier = Modifier.size(PageButtonSize),
                iconPadding = 10.dp,
                isActivated = isTranslateActivated,
                onClick = onTranslateToggle,
            )
        }
    }
}

/**
 * A gap of up to [max] between control buttons. The gaps give way, in proportion, when the
 * overlay is too short for the full column (landscape, short keys), so the buttons keep their size.
 */
@Composable
private fun ColumnScope.FlexibleGap(max: Dp) {
    Spacer(Modifier.weight(max.value).heightIn(max = max))
}

@Composable
private fun ControlButton(
    @DrawableRes iconRes: Int,
    contentDescription: String,
    colors: CandidateOverlayColors,
    modifier: Modifier,
    iconPadding: Dp,
    isActivated: Boolean = false,
    onClick: () -> Unit,
) {
    val interaction = remember { MutableInteractionSource() }
    val isPressed by interaction.collectIsPressedAsState()
    val background = if (isPressed || isActivated) colors.buttonPressed else Color.Transparent

    Box(
        modifier =
            modifier
                .clip(RoundedCornerShape(ControlButtonCorner))
                .background(background)
                .clickable(interactionSource = interaction, indication = null, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            painter = painterResource(iconRes),
            contentDescription = contentDescription,
            tint = colors.controlTint,
            modifier = Modifier.fillMaxSize().padding(iconPadding),
        )
    }
}

// --- Colors ---

/** Candidate-overlay theme colors (NOT [KeyboardChromeColors] — candidate uses smartbar_bgColor). */
private data class CandidateOverlayColors(
    val background: Color,
    val primary: Color,
    val subtitle: Color,
    val firstCandidateBackground: Color,
    val pressed: Color,
    /**
     * Grid divider lines: the theme's candidateTextColor at full opacity (white text → white
     * grid), else the faint [pressed] tint.
     * CROSS-PLATFORM INVARIANT — mirrors iOS `CandidateTheme.gridLineColor`.
     */
    val divider: Color,
    val controlTint: Color,
    val buttonPressed: Color,
)

@Composable
private fun rememberCandidateOverlayColors(
    refreshKey: Int,
    candidateTextColor: Int?,
    firstCandidateColor: Int,
    pressedColor: Int,
    controlPressedColor: Int?,
): CandidateOverlayColors {
    val context = LocalContext.current
    return remember(refreshKey, context, candidateTextColor, firstCandidateColor, pressedColor, controlPressedColor) {
        // Role-first foreground (mirrors the strip): a light-only theme's fixed
        // candidateTextColor keeps text/control glyphs dark on a light gradient in
        // system dark mode; null (adaptive default) falls back to the night attrs.
        val roleFg = candidateTextColor?.let { Color(it) }
        CandidateOverlayColors(
            background = Color(getColorFromAttr(context, R.attr.smartbar_bgColor)),
            primary = roleFg ?: Color(getColorFromAttr(context, R.attr.smartbar_candidate_fgColor)),
            subtitle = roleFg ?: Color(getColorFromAttr(context, R.attr.smartbar_candidate_subtitle_fgColor)),
            // Shared with the strip (SmartbarManager.currentDisplay → candidateTints).
            firstCandidateBackground = Color(firstCandidateColor),
            pressed = Color(pressedColor),
            divider = roleFg ?: Color(pressedColor),
            controlTint = roleFg ?: Color(getColorFromAttr(context, R.attr.smartbar_fgColor)),
            // CROSS-PLATFORM INVARIANT — mirrors iOS ExpandedCandidateControlButton (pressedCandidateColor).
            buttonPressed = Color(controlPressedColor ?: getColorFromAttr(context, R.attr.overlay_button_bgColorPressed)),
        )
    }
}

// --- Measurement ---

/**
 * Cell width for the row packer: the widest line the cell can show, measured at the title
 * size by [titleWidth] (the rendered title style), plus padding.
 */
private fun measureCellWidth(
    word: TaigiWord,
    isTPSLayout: Boolean,
    candidateDisplayMode: CandidateDisplayMode,
    titleWidth: (String) -> Int,
    minCellWidthPx: Int,
    cellPaddingPx: Int,
): Int {
    if (isTPSLayout) {
        val title = if (!word.hanji.isNullOrEmpty()) word.hanji else word.tpsText
        return maxOf(minCellWidthPx, titleWidth(title) + cellPaddingPx)
    }
    // §42 mixed cells — marked split cells AND the unmarked COMBINED row (a NextWord
    // prediction, hanji-led) — render ONE script at the title font. Derive the
    // measured string from the same [candidateCellText] source the render uses
    // so measure and render cannot drift. COMBINED titles are swap-invariant
    // (the marker or the hanji-led rule picks the script — pinned by
    // CandidateCellTextTest), so a literal `false` swap flag is safe here.
    if (candidateDisplayMode == CandidateDisplayMode.COMBINED) {
        val title =
            candidateCellText(
                hanji = word.hanji,
                displayRoman = word.roman,
                isTPSLayout = false,
                candidateDisplayMode = candidateDisplayMode,
                isHanjiFirst = false,
                cellScript = word.additionalInfo[TaigiWord.MetadataKeys.CELL_SCRIPT],
            ).title
        return maxOf(minCellWidthPx, titleWidth(title) + cellPaddingPx)
    }
    // Either script can be the title (the 文/A swap must not reflow), so both are measured at
    // the title size; the subtitle size is smaller.
    val hanjiWidth = if (!word.hanji.isNullOrEmpty()) titleWidth(word.hanji) else 0
    return maxOf(minCellWidthPx, maxOf(titleWidth(word.roman), hanjiWidth) + cellPaddingPx)
}
