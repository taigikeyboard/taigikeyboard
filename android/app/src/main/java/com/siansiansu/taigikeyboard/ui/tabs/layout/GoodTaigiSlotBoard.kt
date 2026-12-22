package com.siansiansu.taigikeyboard.ui.tabs.layout

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import com.siansiansu.taigikeyboard.ime.text.layout.dashedOutline
import com.siansiansu.taigikeyboard.ime.text.layout.layoutBoardColor
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyColor
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyTextColor
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

// The slots of one flick-slot bank, drawn on the key board's tones: each layer is a 3 x 3 block with the
// tap in the middle and each flick where the finger goes, first layer left, second right. An empty slot is
// a dashed outline. The editor decides what a tap does. Mirrors iOS GoodTaigiSlotBoard.
@Composable
internal fun GoodTaigiSlotBoard(
    bank: GoodTaigiSlotBank,
    values: List<String>,
    selected: Int?,
    /** A second slot drawn selected, marked to swap with [selected]. */
    partner: Int?,
    onTap: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(10.dp))
            .background(layoutBoardColor(isSystemInDarkTheme()))
            .padding(8.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp, Alignment.CenterHorizontally),
    ) {
        repeat(bank.layers) { layer ->
            Column(
                // One layer keeps the block size two have.
                Modifier.weight(1f, fill = false).widthIn(max = 260.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                SLOT_ROWS.forEach { row ->
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        row.forEach { direction ->
                            val index = layer * GoodTaigiSlotBank.LAYER_SLOTS + direction
                            Slot(
                                bank = bank,
                                index = index,
                                value = values.getOrElse(index) { "" },
                                isSelected = index == selected || index == partner,
                                onTap = onTap,
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Slot(
    bank: GoodTaigiSlotBank,
    index: Int,
    value: String,
    isSelected: Boolean,
    onTap: (Int) -> Unit,
    modifier: Modifier,
) {
    val isDark = isSystemInDarkTheme()
    val shape = RoundedCornerShape(SLOT_CORNER)
    val isEditable = bank.isEditable(index)
    val isEmpty = value.isEmpty() && isEditable
    val label = bank.label(value)
    val spokenValue = label.ifEmpty { L10n.settingsSyllableSeparatorNone }
    // Layer, direction, then what the slot types.
    val description = "${index / GoodTaigiSlotBank.LAYER_SLOTS + 1} ${SLOT_ARROWS[index % GoodTaigiSlotBank.LAYER_SLOTS]} $spokenValue"
    Box(
        modifier
            .height(44.dp)
            .clip(shape)
            .background(
                when {
                    isSelected -> MaterialTheme.colorScheme.primary
                    isEmpty -> Color.Transparent
                    else -> layoutKeyColor(isDark)
                },
            ).dashedOutline(AppStyle.secondaryLabel(isDark), SLOT_CORNER, isVisible = isEmpty && !isSelected)
            .alpha(if (isEditable) 1f else 0.5f)
            .clickable(enabled = isEditable) { onTap(index) }
            .clearAndSetSemantics {
                if (isEditable) {
                    contentDescription = description
                    role = Role.Button
                    this.selected = isSelected
                    onClick {
                        onTap(index)
                        true
                    }
                }
            }.padding(horizontal = 2.dp),
        contentAlignment = Alignment.Center,
    ) {
        BasicText(
            text = if (isEditable) label else SLOT_ARROWS[0],
            style = TextStyle(color = if (isSelected) Color.White else layoutKeyTextColor(isDark)),
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(minFontSize = 9.sp, maxFontSize = 18.sp),
        )
    }
}

/** A layer's slots as they lie around the key (0 = tap, then clockwise from east). */
private val SLOT_ROWS = listOf(listOf(6, 7, 8), listOf(5, 0, 1), listOf(4, 3, 2))
private val SLOT_ARROWS = listOf("•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗")
private val SLOT_CORNER = 6.dp
