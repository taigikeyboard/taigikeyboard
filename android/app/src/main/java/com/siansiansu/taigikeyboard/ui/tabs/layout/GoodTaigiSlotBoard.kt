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
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyTextColor
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

// One layer of a flick-slot bank, drawn like the slots of LayoutCalloutStrip for the selected key's bubble: a
// 3 x 3 block with the tap in the middle and each flick where the finger goes. An empty slot is a dashed outline
// with a plus. The editor decides what a tap does. Mirrors iOS GoodTaigiSlotBoard.
@Composable
internal fun GoodTaigiSlotBoard(
    /** Null for a key that only moves ([values] are its labels, there to read) or no key ([values] is empty). */
    bank: GoodTaigiSlotBank?,
    layer: Int,
    values: List<String>,
    selected: Int?,
    /** A second slot drawn selected, marked to swap with [selected]. */
    partner: Int?,
    onTap: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        SLOT_ROWS.forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                row.forEach { direction ->
                    val index = layer * GoodTaigiSlotBank.LAYER_SLOTS + direction
                    Slot(
                        bank = bank,
                        index = index,
                        value = values.getOrElse(index) { "" },
                        isKeyOpen = values.isNotEmpty(),
                        isSelected = index == selected,
                        isPartner = index == partner,
                        onTap = onTap,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}

@Composable
private fun Slot(
    bank: GoodTaigiSlotBank?,
    index: Int,
    value: String,
    isKeyOpen: Boolean,
    isSelected: Boolean,
    isPartner: Boolean,
    onTap: (Int) -> Unit,
    modifier: Modifier,
) {
    val isDark = isSystemInDarkTheme()
    val shape = RoundedCornerShape(SLOT_CORNER)
    val isEditable = bank?.isEditable(index) ?: false
    val isEmpty = value.isEmpty() && (isEditable || !isKeyOpen)
    val label = bank?.label(value) ?: value
    val spokenValue = label.ifEmpty { L10n.settingsSyllableSeparatorNone }
    // Direction, then what the slot types.
    val description = "${SLOT_ARROWS[index % GoodTaigiSlotBank.LAYER_SLOTS]} $spokenValue"
    Box(
        modifier
            .height(44.dp)
            .clip(shape)
            .alpha(if (isEditable) 1f else 0.5f)
            .background(if (isSelected) MaterialTheme.colorScheme.primary else Color.Transparent)
            .dashedOutline(AppStyle.secondaryLabel(isDark), SLOT_CORNER, isVisible = (isEmpty || isPartner) && !isSelected)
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
            text = if (isEmpty) {
                if (isEditable) "＋" else ""
            } else if (isEditable || bank == null) {
                label
            } else {
                SLOT_ARROWS[0]
            },
            style = TextStyle(
                color = if (isSelected) {
                    Color.White
                } else if (isEmpty) {
                    AppStyle.secondaryLabel(isDark)
                } else {
                    layoutKeyTextColor(isDark)
                },
            ),
            maxLines = 1,
            autoSize = TextAutoSize.StepBased(minFontSize = 9.sp, maxFontSize = 18.sp),
        )
    }
}

/** A layer's slots as they lie around the key (0 = tap, then clockwise from east). */
private val SLOT_ROWS = listOf(listOf(6, 7, 8), listOf(5, 0, 1), listOf(4, 3, 2))
private val SLOT_ARROWS = listOf("•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗")
private val SLOT_CORNER = 6.dp
