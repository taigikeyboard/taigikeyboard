package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper

/** One GoodTaigi switch as a settings row. */
internal class GoodTaigiSwitch(
    val label: String,
    val checked: Boolean,
    val onCheckedChange: (Boolean) -> Unit,
)

/**
 * The rows of the Settings tab's GoodTaigi section and the keyboard's settings panel, in order: what shows, which
 * pages flick, extra flicks on the page keys, how finals are flicked, which finals come out, then tones. Mirrors iOS
 * `GoodTaigiSwitches.rows`.
 */
@Composable
internal fun goodTaigiSwitches(prefs: PrefHelper): List<GoodTaigiSwitch> {
    val config by remember(prefs) { prefs.observeGoodTaigi() }.collectAsState(initial = prefs.goodTaigi)
    val settings = remember(config) { GridSettings(config) }

    // Edits start from the stored string, not [settings]: that lags one write behind a quick second tap.
    fun edit(change: GridSettings.() -> String) {
        prefs.goodTaigi = GridSettings(prefs.goodTaigi).change()
    }

    fun flag(
        index: Int,
        label: String,
    ) = GoodTaigiSwitch(label, settings.flags[index] == '1') { checked -> edit { encode(flags = flags.with(index, checked)) } }

    fun extra(
        index: Int,
        label: String,
    ) = GoodTaigiSwitch(label, settings.extra[index] == '1') { checked -> edit { encode(extra = extra.with(index, checked)) } }

    return listOf(
        flag(1, L10n.layoutGridHints),
        extra(1, L10n.layoutGridWheel),
        flag(8, L10n.layoutGridTrail),
        flag(9, L10n.layoutGridPages),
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
}

private fun String.with(
    index: Int,
    checked: Boolean,
): String = replaceRange(index, index + 1, if (checked) "1" else "0")
