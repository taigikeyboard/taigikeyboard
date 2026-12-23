package com.siansiansu.taigikeyboard.ui.tabs.layout

import android.graphics.Typeface
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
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
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiPage
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.text.keyboard.GoodTaigiKeyLegend
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyVisual
import com.siansiansu.taigikeyboard.ime.text.keyboard.RETURN_KEY
import com.siansiansu.taigikeyboard.ime.text.keyboard.SCRIPT_KEY
import com.siansiansu.taigikeyboard.ime.text.keyboard.SHIFT_KEY
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout
import com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiSlotBank
import com.siansiansu.taigikeyboard.ime.text.layout.layoutBoardColor
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyColor
import com.siansiansu.taigikeyboard.ime.text.layout.layoutKeyTextColor

/**
 * The GoodTaigi grid as [draft] makes it, on the board of LayoutKeyGrid: the keys that hold slots take taps,
 * the one whose [bank] is open drawn selected; the others are there to show where those sit. [mode] is the
 * script it pictures. Mirrors iOS GoodTaigiEditorBoard.
 */
@Composable
internal fun GoodTaigiEditorBoard(
    draft: GoodTaigiCustomLayout,
    bank: GoodTaigiSlotBank,
    grid: GridSettings,
    mode: String,
    isScriptToggleAvailable: Boolean,
    onTap: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    val isDark = isSystemInDarkTheme()
    val labels =
        remember(draft, bank, grid, mode) {
            // The tone key shows the bank being edited.
            val tones = if (bank.isTone) bank else GoodTaigiSlotBank.OPEN_TONES
            val slots = draft.slots + (GoodTaigiSlotBank.OPEN_TONES to (draft.slots[tones] ?: GridSettings.defaultSlots(tones)))
            val request = GridSettings(grid.encodeWith(slots)).request(GoodTaigiPage.GOOD_TAIGI_PAGE_TAIGI, mode, raw = "", isFullWidth = true, left = false)
            RustEngineBridge
                .goodTaigi(request)
                ?.labelsList
                .orEmpty()
                .chunked(GoodTaigiSlotBank.LAYER_SLOTS)
        }
    BoxWithConstraints(modifier.background(layoutBoardColor(isDark)).padding(2.dp)) {
        val pitchX = maxWidth / GOOD_TAIGI_COLUMNS
        val pitchY = maxHeight / ROWS
        val gap = min(pitchX, pitchY) * 0.1f
        labels.forEachIndexed { key, keyLabels ->
            val title = (if (key == bank.key) bank else GoodTaigiSlotBank.entries.firstOrNull { it.key == key })?.let { stringRes(it.titleKey) }
            val isSelected = key == bank.key
            val isBlank = key == SCRIPT_KEY && !isScriptToggleAvailable
            val textColor = (if (isSelected) Color.White else layoutKeyTextColor(isDark)).toArgb()
            val shape = RoundedCornerShape(gap * 1.5f)
            Box(
                Modifier
                    .offset(pitchX * (key % GOOD_TAIGI_COLUMNS) + gap / 2, pitchY * (key / GOOD_TAIGI_COLUMNS) + gap / 2)
                    .size(pitchX - gap, pitchY - gap)
                    .clip(shape)
                    .background(if (isSelected) MaterialTheme.colorScheme.primary else layoutKeyColor(isDark))
                    .then(if (title == null) Modifier.clearAndSetSemantics {} else Modifier.editable(title, isSelected) { onTap(key) }),
            ) {
                Box(Modifier.fillMaxSize().alpha(if (title == null) INERT_ALPHA else 1f)) {
                    GoodTaigiKeyLegend(
                        labels = if (isBlank) keyLabels.map { "" } else keyLabels,
                        size = Size((pitchX - gap).value, (pitchY - gap).value),
                        tapVisual = if (isBlank) null else icon(key)?.let { KeyVisual.Icon(it, textColor) },
                        textColor = textColor,
                        typeface = Typeface.DEFAULT,
                    )
                }
            }
        }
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

internal const val GOOD_TAIGI_COLUMNS = 5
private const val ROWS = 4
private const val INERT_ALPHA = 0.35f
