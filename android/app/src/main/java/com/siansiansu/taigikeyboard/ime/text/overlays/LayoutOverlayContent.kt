// Compose content for the keyboard layout selection overlay — M3 Surface preview cards in
// horizontally-scrolling sections. Honors the user-customizable keyboard overlay appearance
// (gradient backdrop + role-first foreground + chrome accent).

package com.siansiansu.taigikeyboard.ime.text.overlays

import androidx.annotation.DrawableRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Check
import androidx.compose.material3.Icon
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.text.keyboard.computeBottomInsetPadding
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayoutTables
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOption
import com.siansiansu.taigikeyboard.ime.text.layout.KeyboardLayoutOptions
import com.siansiansu.taigikeyboard.ime.text.layout.LayoutKeyGrid
import com.siansiansu.taigikeyboard.ime.theme.themeBackground
import com.siansiansu.taigikeyboard.ui.components.GALLERY_PREVIEW_ASPECT

private val CardWidth = 120.dp
private val CardSpacing = 12.dp
private val CardCornerRadius = 10.dp
private val CheckmarkSize = 36.dp
private val CheckmarkIconSize = 16.dp
private val SelectedBorderWidth = 2.5.dp
private val SectionHorizontalPadding = 12.dp
private const val SelectedScrimAlpha = 0.25f

/**
 * Layout picker: horizontally-scrolling sections of preview cards — the user's custom layouts (when
 * there are any), romanization, phonetic, the last two ending with a GoodTaigi card. The selected card shows an accent border + checkmark;
 * tapping a card reports its layout key, or the custom layout.
 *
 * @param appearance user keyboard overlay colors — gradient backdrop + role-first foreground +
 *   chrome accent (cards honor these, not the M3 brand palette).
 * @param selectedKey the currently stored layout key (re-read from prefs on each overlay show()).
 * @param selectedCustomLayoutId the active custom layout's id, null while a built-in layout shows;
 *   no built-in card is checked while one is (iOS LayoutSelectionOverlay).
 * @param customLayouts the saved custom layouts, drawn from [tables] in the keyboard's [isDark] tones.
 * @param previewInputMode the mode the romanization cards render in once picked (a snapshot per
 *   show() — the toolbar's mode switch closes this overlay), so a POJ user sees the POJ keys.
 * @param resetKey bumped on each overlay show() — re-seeds the local selection.
 * @param onLayoutSelected invoked with the tapped built-in layout key.
 * @param onCustomLayoutSelected invoked with the tapped custom layout.
 * @param goodTaigiMode the input mode of the GoodTaigi grid while it shows, else null; no other card is
 *   checked then.
 * @param onGoodTaigiSelected invoked with the tapped GoodTaigi card's input mode.
 * @param goodTaigiLayouts the saved custom GoodTaigi layouts, after [customLayouts] in their section.
 * @param selectedGoodTaigiLayoutId the one the grid shows; null while it is the built-in grid or off.
 * @param onGoodTaigiLayoutSelected invoked with the tapped custom GoodTaigi layout.
 */
@Composable
fun LayoutOverlayContent(
    appearance: KeyboardOverlayAppearance,
    selectedKey: String,
    selectedCustomLayoutId: String?,
    customLayouts: List<CustomLayout>,
    tables: CustomLayoutTables,
    isDark: Boolean,
    previewInputMode: String,
    resetKey: Int,
    onLayoutSelected: (String) -> Unit,
    onCustomLayoutSelected: (CustomLayout) -> Unit,
    goodTaigiMode: String?,
    onGoodTaigiSelected: (String) -> Unit,
    goodTaigiLayouts: List<GoodTaigiCustomLayout>,
    selectedGoodTaigiLayoutId: String?,
    onGoodTaigiLayoutSelected: (GoodTaigiCustomLayout) -> Unit,
    modifier: Modifier = Modifier,
    /** Navigation-bar inset the keyboard body pads by; the overlay covers that band too. */
    bottomInset: Dp = computeBottomInsetPadding(),
) {
    // Key on resetKey (monotonic per show()), NOT the selection: the composition survives hide/show,
    // and selectedKey can return to a PRIOR value (e.g. TPS cascade restoring the pre-TPS layout),
    // so value-keying would skip the re-seed and leave a stale checkmark. resetKey forces re-seed
    // on every reopen without a DataStore round-trip. Mirrors SymbolOverlayContent.
    var activeKey by remember(resetKey) { mutableStateOf(selectedKey) }
    var activeCustomLayoutId by remember(resetKey) { mutableStateOf(selectedCustomLayoutId) }

    var activeGoodTaigiMode by remember(resetKey) { mutableStateOf(goodTaigiMode) }
    var activeGoodTaigiLayoutId by remember(resetKey) { mutableStateOf(selectedGoodTaigiLayoutId) }

    val onSelect: (String) -> Unit = { key ->
        activeGoodTaigiMode = null
        activeGoodTaigiLayoutId = null
        activeKey = key
        activeCustomLayoutId = null
        onLayoutSelected(key)
    }

    val onSelectGoodTaigi: (String) -> Unit = { mode ->
        activeGoodTaigiMode = mode
        activeGoodTaigiLayoutId = null
        onGoodTaigiSelected(mode)
    }

    // Panel sits below the smartbar; offset the gradient by it so the slice stays continuous.
    val topInsetPx = rememberSmartbarInsetPx()

    Column(
        modifier =
            modifier
                .fillMaxSize()
                .themeBackground(appearance.surface, appearance.solidBackground, topInsetPx)
                // The surface runs under the navigation bar like the keyboard's; the rows stop above it.
                .padding(bottom = bottomInset)
                .verticalScroll(rememberScrollState())
                .padding(top = 10.dp, bottom = 4.dp),
    ) {
        val hasCustomLayouts = customLayouts.isNotEmpty() || goodTaigiLayouts.isNotEmpty()
        if (hasCustomLayouts) {
            SectionHeader(L10n.layoutCustomLayoutsSection, appearance.foreground, topPadding = 0.dp)
            CardRow {
                customLayouts.forEach { layout ->
                    LayoutCard(
                        label = layout.name,
                        isSelected = activeGoodTaigiMode == null && layout.id == activeCustomLayoutId,
                        appearance = appearance,
                        onClick = {
                            activeGoodTaigiMode = null
                            activeGoodTaigiLayoutId = null
                            activeCustomLayoutId = layout.id
                            onCustomLayoutSelected(layout)
                        },
                    ) {
                        LayoutKeyGrid(
                            rows = tables.previewRows(layout),
                            base = layout.base,
                            isDark = isDark,
                            modifier = Modifier.fillMaxWidth().aspectRatio(GALLERY_PREVIEW_ASPECT),
                        )
                    }
                }
                goodTaigiLayouts.forEach { layout ->
                    val cardMode = layout.use.cardMode(previewInputMode)
                    LayoutCard(
                        label = layout.name,
                        isSelected = layout.id == activeGoodTaigiLayoutId,
                        appearance = appearance,
                        onClick = {
                            activeGoodTaigiMode = cardMode
                            activeGoodTaigiLayoutId = layout.id
                            onGoodTaigiLayoutSelected(layout)
                        },
                    ) { CardScreenshot(KeyboardLayoutOptions.goodTaigiPreviews.getValue(cardMode), layout.name) }
                }
            }
        }

        // No built-in card is checked while a custom layout or the GoodTaigi grid is, and no built-in GoodTaigi
        // card while a custom one is.
        val builtInGoodTaigiMode = activeGoodTaigiMode.takeIf { activeGoodTaigiLayoutId == null }
        val builtInKey = activeKey.takeIf { activeCustomLayoutId == null && activeGoodTaigiMode == null }
        SectionHeader(L10n.layoutRomanizationKeyboard, appearance.foreground, topPadding = if (hasCustomLayouts) 12.dp else 0.dp)
        LayoutCardRow(KeyboardLayoutOptions.romanization, builtInKey, previewInputMode, appearance, onSelect) {
            GoodTaigiCard(KeyboardLayoutOptions.goodTaigiRomanization(previewInputMode), builtInGoodTaigiMode, appearance, onSelectGoodTaigi)
        }

        SectionHeader(L10n.settingsTpsMode, appearance.foreground, topPadding = 12.dp)
        LayoutCardRow(KeyboardLayoutOptions.phonetic, builtInKey, previewInputMode, appearance, onSelect) {
            GoodTaigiCard("tps", builtInGoodTaigiMode, appearance, onSelectGoodTaigi)
        }
    }
}

@Composable
private fun CardRow(content: @Composable RowScope.() -> Unit) {
    Row(
        modifier =
            Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = SectionHorizontalPadding),
        horizontalArrangement = Arrangement.spacedBy(CardSpacing),
        content = content,
    )
}

@Composable
private fun SectionHeader(
    text: String,
    color: Color,
    topPadding: Dp,
) {
    KeyboardOverlaySectionHeader(
        text = text,
        color = color,
        modifier =
            Modifier.padding(
                start = SectionHorizontalPadding,
                top = topPadding,
                bottom = 6.dp,
            ),
    )
}

@Composable
private fun LayoutCardRow(
    options: List<KeyboardLayoutOption>,
    activeKey: String?,
    previewInputMode: String,
    appearance: KeyboardOverlayAppearance,
    onSelect: (String) -> Unit,
    lastCard: @Composable () -> Unit,
) {
    CardRow {
        options.forEach { option ->
            val label = stringRes(option.labelKey)
            LayoutCard(
                label = label,
                isSelected = option.key == activeKey,
                appearance = appearance,
                onClick = { onSelect(option.key) },
            ) { CardScreenshot(option.previewRes(previewInputMode), label) }
        }
        lastCard()
    }
}

/** The GoodTaigi grid in [mode]'s script. */
@Composable
private fun GoodTaigiCard(
    mode: String,
    activeMode: String?,
    appearance: KeyboardOverlayAppearance,
    onSelect: (String) -> Unit,
) {
    val label = L10n.layoutGoodTaigi
    LayoutCard(
        label = label,
        isSelected = activeMode == mode,
        appearance = appearance,
        onClick = { onSelect(mode) },
    ) { CardScreenshot(KeyboardLayoutOptions.goodTaigiPreviews.getValue(mode), label) }
}

@Composable
private fun CardScreenshot(
    @DrawableRes previewRes: Int,
    label: String,
) {
    Image(
        painter = painterResource(previewRes),
        contentDescription = label,
        // FillWidth mirrors the legacy ImageView FIT_CENTER + adjustViewBounds: pin
        // width to the card, let height follow the preview's aspect ratio.
        modifier = Modifier.fillMaxWidth(),
        contentScale = ContentScale.FillWidth,
    )
}

@Composable
private fun LayoutCard(
    label: String,
    isSelected: Boolean,
    appearance: KeyboardOverlayAppearance,
    onClick: () -> Unit,
    preview: @Composable () -> Unit,
) {
    Column(
        modifier =
            Modifier
                .width(CardWidth)
                .clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        // Surface clips children to its shape, so the scrim/checkmark inherit the rounded corners.
        Surface(
            shape = RoundedCornerShape(CardCornerRadius),
            color = Color.Transparent,
            border = if (isSelected) BorderStroke(SelectedBorderWidth, appearance.accent) else null,
        ) {
            Box {
                preview()
                if (isSelected) {
                    Box(
                        modifier =
                            Modifier
                                .matchParentSize()
                                .background(Color.Black.copy(alpha = SelectedScrimAlpha)),
                    )
                    Box(
                        modifier =
                            Modifier
                                .align(Alignment.Center)
                                .size(CheckmarkSize)
                                .clip(CircleShape)
                                .background(appearance.accent),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Default.Check,
                            contentDescription = null,
                            tint = Color.White,
                            modifier = Modifier.size(CheckmarkIconSize),
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(6.dp))

        Text(
            text = label,
            color = appearance.foreground,
            fontSize = 12.sp,
            fontWeight = FontWeight.Bold,
            maxLines = 1,
            textAlign = TextAlign.Center,
        )
    }
}
