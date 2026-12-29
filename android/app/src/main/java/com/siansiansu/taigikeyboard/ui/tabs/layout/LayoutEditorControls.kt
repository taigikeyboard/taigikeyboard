package com.siansiansu.taigikeyboard.ui.tabs.layout

import androidx.annotation.DrawableRes
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

// The controls both layout editors share (LayoutEditorScreen, GoodTaigiEditorScreen): the chips, the
// button row below the board, and the tray. Mirrors iOS LayoutEditorControls.swift.

/** A row of capsule chips (item to label), one of them lit. Same capsule as the iOS editors' chips. */
@Composable
internal fun <T> LayoutEditorChips(
    items: List<Pair<T, StringKey>>,
    selected: T,
    onSelect: (T) -> Unit,
    unselectedColor: Color = MaterialTheme.colorScheme.surface,
    edgePadding: Dp = LAYOUT_EDITOR_PADDING,
) {
    Row(
        modifier =
            Modifier
                .horizontalScroll(rememberScrollState())
                .padding(horizontal = edgePadding),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items.forEach { (item, labelKey) ->
            val isSelected = item == selected
            Surface(
                shape = CircleShape,
                color = if (isSelected) MaterialTheme.colorScheme.primary else unselectedColor,
                contentColor = if (isSelected) Color.White else MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.clip(CircleShape).selectable(selected = isSelected, onClick = { onSelect(item) }),
            ) {
                Text(
                    stringRes(labelKey),
                    style = MaterialTheme.typography.labelLarge,
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                )
            }
        }
    }
}

/** Swap, undo and trash. */
@Composable
internal fun LayoutEditorActions(
    onSwap: () -> Unit,
    canSwap: Boolean,
    onUndo: () -> Unit,
    canUndo: Boolean,
    onRemove: () -> Unit,
    canRemove: Boolean,
    modifier: Modifier = Modifier,
) {
    Row(modifier, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        ActionPill(
            icon = R.drawable.ic_swap,
            description = L10n.themePhotoHintMove,
            onClick = onSwap,
            enabled = canSwap,
            containerColor = MaterialTheme.colorScheme.primary,
            contentColor = Color.White,
            modifier = Modifier.weight(1f),
        )
        ActionPill(
            icon = R.drawable.ic_undo,
            description = L10n.desktopMenuUndo,
            onClick = onUndo,
            enabled = canUndo,
            containerColor = AppStyle.neutralFill(),
            contentColor = MaterialTheme.colorScheme.primary,
            modifier = Modifier.weight(1f),
        )
        ActionPill(
            icon = R.drawable.ic_trash,
            description = L10n.commonDelete,
            onClick = onRemove,
            enabled = canRemove,
            containerColor = AppStyle.destructiveFill(),
            contentColor = MaterialTheme.colorScheme.error,
            modifier = Modifier.weight(1f),
        )
    }
}

// Icon-only pill matching the iOS `.bordered` / `.borderedProminent` capsule, gray when disabled.
@Composable
private fun ActionPill(
    @DrawableRes icon: Int,
    description: String,
    onClick: () -> Unit,
    enabled: Boolean,
    containerColor: Color,
    contentColor: Color,
    modifier: Modifier = Modifier,
) {
    Button(
        onClick = onClick,
        enabled = enabled,
        colors =
            ButtonDefaults.buttonColors(
                containerColor = containerColor,
                contentColor = contentColor,
                disabledContainerColor = AppStyle.neutralFill(),
                disabledContentColor = AppStyle.disabledContent(),
            ),
        modifier = modifier.height(50.dp),
    ) {
        Icon(painterResource(icon), contentDescription = description)
    }
}

@Composable
internal fun LayoutTraySection(
    title: String,
    content: @Composable () -> Unit,
) {
    Column {
        Text(
            title,
            modifier = Modifier.padding(bottom = AppStyle.sectionHeaderBottomPadding),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            style = MaterialTheme.typography.titleMedium,
        )
        content()
    }
}

/**
 * Equal-width tray chips, [leading] first, then one chip per spare (tap = mark it for the selected key
 * or long-press slot), as many columns as fit (the iOS adaptive grid); [isDimmed] chips are inert,
 * the [marked] one lit.
 */
@Composable
internal fun LayoutSpareGrid(
    spares: List<String>,
    onTap: (String) -> Unit,
    isDimmed: (String) -> Boolean,
    marked: String?,
    minChipWidth: Dp = TRAY_CHIP_MIN_WIDTH,
    labels: Map<String, String> = emptyMap(),
    leading: (@Composable (Modifier) -> Unit)? = null,
) {
    val cells: List<@Composable (Modifier) -> Unit> =
        listOfNotNull(leading) +
            spares.map { spare -> { modifier -> LayoutSpareChip(spare, onTap, isDimmed(spare), spare == marked, modifier, labels[spare] ?: spare) } }
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val columns = ((maxWidth + TRAY_SPACING) / (minChipWidth + TRAY_SPACING)).toInt().coerceAtLeast(1)
        Column(verticalArrangement = Arrangement.spacedBy(TRAY_SPACING)) {
            cells.chunked(columns).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(TRAY_SPACING)) {
                    row.forEach { cell -> cell(Modifier.weight(1f)) }
                    repeat(columns - row.size) { Spacer(Modifier.weight(1f)) }
                }
            }
        }
    }
}

@Composable
internal fun LayoutSpareChip(
    spare: String,
    onTap: (String) -> Unit,
    isDimmed: Boolean,
    isMarked: Boolean,
    modifier: Modifier,
    label: String = spare,
) {
    LayoutTrayChip(
        onClick = { onTap(spare) },
        description = label,
        enabled = !isDimmed,
        isSelected = isMarked,
        modifier = modifier,
    ) {
        Text(label, style = MaterialTheme.typography.bodyLarge, maxLines = 1)
    }
}

@Composable
internal fun LayoutTrayChip(
    onClick: () -> Unit,
    description: String,
    enabled: Boolean = true,
    isSelected: Boolean = false,
    modifier: Modifier,
    content: @Composable () -> Unit,
) {
    Surface(
        shape = RoundedCornerShape(8.dp),
        color = if (isSelected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surface,
        contentColor = if (isSelected) Color.White else MaterialTheme.colorScheme.onSurface,
        modifier =
            modifier
                .height(44.dp)
                .alpha(if (enabled) 1f else 0.3f)
                .clickable(enabled = enabled, onClick = onClick)
                .semantics {
                    contentDescription = description
                    selected = isSelected
                },
    ) {
        Box(contentAlignment = Alignment.Center) { content() }
    }
}

internal val LAYOUT_EDITOR_PADDING = 16.dp
private val TRAY_SPACING = 8.dp
private val TRAY_CHIP_MIN_WIDTH = 44.dp
