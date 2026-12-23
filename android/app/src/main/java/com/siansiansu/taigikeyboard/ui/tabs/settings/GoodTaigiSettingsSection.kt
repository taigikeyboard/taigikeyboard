package com.siansiansu.taigikeyboard.ui.tabs.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ui.components.SettingsCard
import com.siansiansu.taigikeyboard.ui.components.SettingsDivider
import com.siansiansu.taigikeyboard.ui.components.SwitchRow
import com.siansiansu.taigikeyboard.ui.theme.SectionHeader

// The GoodTaigi section of the Settings tab: hints, extra flicks on the page keys, how finals are flicked, which
// finals come out, then tones. The flick slots are edited in a custom layout (GoodTaigiEditorScreen, Layout tab).
// Mirrors iOS GoodTaigiSettingsSection.

private data class GridSwitch(
    val label: String,
    val checked: Boolean,
    // Returns the settings string with this switch at the given position.
    val encode: GridSettings.(Char) -> String,
)

@Composable
internal fun GoodTaigiSettingsSection(prefs: PrefHelper) {
    val config by remember(prefs) { prefs.observeGoodTaigi() }.collectAsState(initial = prefs.goodTaigi)
    val settings = remember(config) { GridSettings(config) }

    // Edits start from the stored string, not [settings]: that lags one write behind a quick second tap.
    fun edit(change: GridSettings.() -> String) {
        prefs.goodTaigi = GridSettings(prefs.goodTaigi).change()
    }

    fun flag(
        index: Int,
        label: String,
    ) = GridSwitch(label, settings.flags[index] == '1') { encode(flags = flags.with(index, it)) }

    fun extra(
        index: Int,
        label: String,
    ) = GridSwitch(label, settings.extra[index] == '1') { encode(extra = extra.with(index, it)) }

    val switches =
        listOf(
            flag(1, L10n.layoutGridHints),
            extra(1, L10n.layoutGridWheel),
            flag(4, L10n.layoutGridLetters),
            extra(0, L10n.layoutGridDigits),
            flag(5, "iau · uai / oai  ${L10n.layoutGridTriples}"),
            flag(6, L10n.layoutGridTriangle),
            flag(7, L10n.layoutGridNg),
            flag(3, "en → ian"),
            flag(2, L10n.layoutGridDialect),
            extra(2, L10n.layoutGridToneRing),
            // Shown in every mode, like the POJ section's rows.
            extra(3, L10n.layoutGridDot),
        )

    SectionHeader(L10n.layoutGoodTaigi)
    SettingsCard {
        switches.forEachIndexed { index, item ->
            if (index > 0) SettingsDivider()
            SwitchRow(
                label = item.label,
                checked = item.checked,
                onCheckedChange = { checked -> edit { item.encode(this, if (checked) '1' else '0') } },
            )
        }
    }
}

private fun String.with(
    index: Int,
    digit: Char,
): String = replaceRange(index, index + 1, digit.toString())
