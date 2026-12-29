package com.siansiansu.taigikeyboard.ui.tabs.layout

import android.graphics.Typeface
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import com.siansiansu.taigikeyboard.R
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.text.keyboard.EMOJI_KEY
import com.siansiansu.taigikeyboard.ime.text.keyboard.GOOD_TAIGI_COLUMNS
import com.siansiansu.taigikeyboard.ime.text.keyboard.GOOD_TAIGI_KEYS
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiKeyLegend
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyVisual
import com.siansiansu.taigikeyboard.ime.text.keyboard.RETURN_KEY
import com.siansiansu.taigikeyboard.ime.text.keyboard.SCRIPT_KEY
import com.siansiansu.taigikeyboard.ime.text.keyboard.SHIFT_KEY
import com.siansiansu.taigikeyboard.ime.text.layout.FunctionKey
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiArrangement
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import com.siansiansu.taigikeyboard.ime.text.layout.GridKey
import com.siansiansu.taigikeyboard.ime.text.layout.accessibilityName
import com.siansiansu.taigikeyboard.ime.text.layout.dashedOutline
import com.siansiansu.taigikeyboard.ime.text.layout.layoutBoardColor
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyColor
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyTextColor
import com.siansiansu.taigikeyboard.ui.theme.AppStyle

/**
 * The GoodTaigi grid as the draft makes it, on the board of LayoutKeyGrid. Every key takes taps; the open one
 * ([selected], null while none is or one of its slots is selected) and the one marked to swap with it ([partner]) use a fill and an outline respectively. [labels] holds each engine
 * key's labels; [bank] is the open key's, which names it. Mirrors iOS GoodTaigiEditorBoard.
 */
@Composable
internal fun GoodTaigiEditorBoard(
    arrangement: GoodTaigiArrangement,
    labels: List<List<String>>,
    bank: GoodTaigiSlotBank?,
    selected: Int?,
    partner: Int?,
    isScriptToggleAvailable: Boolean,
    onTap: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val isDark = isSystemInDarkTheme()
    BoxWithConstraints(modifier.background(layoutBoardColor(isDark)).padding(2.dp)) {
        val pitchX = maxWidth / GOOD_TAIGI_COLUMNS
        val pitchY = maxHeight / (GOOD_TAIGI_KEYS / GOOD_TAIGI_COLUMNS)
        val gap = min(pitchX, pitchY) * 0.1f
        val corner = gap * 1.5f
        if (labels.size != GOOD_TAIGI_KEYS) return@BoxWithConstraints
        arrangement.keys.forEachIndexed { place, key ->
            val isSelected = key == selected
            val isRemoved = key == EMOJI_KEY && !arrangement.hasEmojiKey
            val isBlank = isRemoved || key == SCRIPT_KEY && !isScriptToggleAvailable
            val textColor = (if (isSelected) Color.White else layoutKeyTextColor(isDark)).toArgb()
            val fill =
                when {
                    isSelected -> MaterialTheme.colorScheme.primary
                    isRemoved -> Color.Transparent
                    else -> layoutKeyColor(isDark)
                }
            val name = if (isRemoved) L10n.settingsSyllableSeparatorNone else keyName(key, bank, labels[key][0])
            Box(
                Modifier
                    .offset(pitchX * (place % GOOD_TAIGI_COLUMNS) + gap / 2, pitchY * GoodTaigiArrangement.row(place) + gap / 2)
                    .size(pitchX - gap, pitchY - gap)
                    .clip(RoundedCornerShape(corner))
                    .background(fill)
                    // A removed key's place, as LayoutKeyGrid draws it.
                    .dashedOutline(AppStyle.secondaryLabel(isDark), corner, isVisible = (isRemoved || key == partner) && !isSelected)
                    .editable(name, isSelected) { onTap(key) },
            ) {
                GoodTaigiKeyLegend(
                    labels = if (isBlank) labels[key].map { "" } else labels[key],
                    size = Size((pitchX - gap).value, (pitchY - gap).value),
                    tapVisual = if (isBlank) null else icon(key)?.let { KeyVisual.Icon(it, textColor) },
                    textColor = textColor,
                    typeface = Typeface.DEFAULT,
                )
            }
        }
    }
}

/** The name of a key's slots, else what it does or types on a tap. */
@Composable
private fun keyName(
    key: Int,
    bank: GoodTaigiSlotBank?,
    tap: String,
): String {
    val named = if (key == bank?.key) bank else GoodTaigiSlotBank.entries.firstOrNull { it.key == key }
    return when {
        named != null -> stringRes(named.titleKey)
        key == SCRIPT_KEY -> accessibilityName(GridKey.Face.Function(FunctionKey.TRANSLATE))
        key == EMOJI_KEY -> accessibilityName(GridKey.Face.Function(FunctionKey.EMOJI))
        else -> tap
    }
}

private fun Modifier.editable(
    title: String,
    isSelected: Boolean,
    onTap: () -> Unit,
): Modifier =
    clickable(onClick = onTap).clearAndSetSemantics {
        contentDescription = title
        role = Role.Button
        selected = isSelected
        onClick {
            onTap()
            true
        }
    }

/** The icons LayoutKeyGrid draws on the same keys; the engine names the others by glyph. */
private fun icon(key: Int): Int? =
    when (key) {
        SCRIPT_KEY -> R.drawable.ic_translate
        SHIFT_KEY -> R.drawable.ic_keyboard_arrow_up
        RETURN_KEY -> R.drawable.ic_keyboard_return
        else -> null
    }
