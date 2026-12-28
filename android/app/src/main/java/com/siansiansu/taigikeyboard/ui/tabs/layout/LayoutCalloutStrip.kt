package com.siansiansu.taigikeyboard.ui.tabs.layout

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.dashedOutline
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyColor
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

// The selected key's long-press list, drawn as the keyboard's callout bubble in a fixed slot below the
// board, its tail under the key. Mirrors iOS App/Tabs/Layout/LayoutCalloutStrip.swift.

/**
 * Always [CustomLayout.MAX_CALLOUTS] slots: [entries], then empty dashed slots with a plus (all dashed and dim
 * while [entries] is null — no character key selected). [isLocked]: the selected key takes no list, and a lock says so. Slots are edited like board keys, by tapping: the
 * editor decides what a tap does. [tailX] is the selected key's centre in window coordinates.
 */
@Composable
fun LayoutCalloutStrip(
    entries: List<String>?,
    isLocked: Boolean,
    selectedSlot: Int?,
    partnerSlot: Int?,
    tailX: Float?,
    isDark: Boolean,
    onTapSlot: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val color = layoutKeyColor(isDark)
    var bubbleX by remember { mutableFloatStateOf(0f) }
    val title = L10n.layoutCalloutsTitle
    Box(
        modifier
            .onGloballyPositioned { bubbleX = it.positionInWindow().x }
            .calloutBubble(color) { tailX?.takeIf { entries != null || isLocked }?.minus(bubbleX) }
            .semantics { contentDescription = title },
        contentAlignment = Alignment.Center,
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            repeat(CustomLayout.MAX_CALLOUTS) { index ->
                Slot(
                    entry = entries?.getOrNull(index),
                    isSelected = index == selectedSlot,
                    isPartner = index == partnerSlot,
                    enabled = entries != null,
                    dashColor = AppStyle.secondaryLabel(isDark),
                    onTap = { onTapSlot(index) },
                    modifier = Modifier.weight(1f),
                )
            }
        }
        if (isLocked) {
            Icon(Icons.Filled.Lock, contentDescription = null, tint = AppStyle.secondaryLabel(isDark))
        }
    }
}

/**
 * The bubble of a layout editor's selected key. [tailX] is where its tail points, in the bubble's own width;
 * null draws no tail.
 */
internal fun Modifier.calloutBubble(
    color: Color,
    tailX: DrawScope.() -> Float?,
): Modifier =
    // A triangle on the top edge, pointing up at the selected key.
    drawBehind {
        val target = tailX() ?: return@drawBehind
        val half = 8.dp.toPx()
        val x = target.coerceIn(2 * half, size.width - 2 * half)
        val tail =
            Path().apply {
                moveTo(x - half, 0f)
                lineTo(x, -half)
                lineTo(x + half, 0f)
                close()
            }
        drawPath(tail, color)
    }.shadow(4.dp, RoundedCornerShape(12.dp), clip = false)
        .background(color, RoundedCornerShape(12.dp))
        .padding(6.dp)

/** An entry, or an empty dashed slot past the list's end; drawn selected in the board's colour. */
@Composable
private fun Slot(
    entry: String?,
    isSelected: Boolean,
    isPartner: Boolean,
    enabled: Boolean,
    dashColor: Color,
    onTap: () -> Unit,
    modifier: Modifier,
) {
    val shape = RoundedCornerShape(8.dp)
    val emptyLabel = L10n.settingsSyllableSeparatorNone
    Box(
        modifier
            .height(44.dp)
            .background(if (isSelected) MaterialTheme.colorScheme.primary else Color.Transparent, shape)
            .alpha(if (enabled) 1f else 0.5f)
            .dashedOutline(dashColor, 8.dp, isVisible = (entry == null || isPartner) && !isSelected)
            .clickable(enabled = enabled, onClick = onTap)
            .semantics {
                contentDescription = entry ?: emptyLabel
                role = Role.Button
                selected = isSelected
                // The clickable alone leaves the node reported enabled; iOS greys these out for VoiceOver.
                if (!enabled) disabled()
            },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            entry ?: if (enabled) "＋" else "",
            fontSize = if (entry == null) 18.sp else 22.sp,
            fontFamily = FontFamily.Default,
            maxLines = 1,
            color =
                when {
                    isSelected -> Color.White
                    entry == null -> dashColor
                    else -> MaterialTheme.colorScheme.onSurface
                },
        )
    }
}
