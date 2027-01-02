package com.siansiansu.taigikeyboard.ime.text.keyboard

import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper

/** One GoodTaigi switch as a settings row. */
internal class GoodTaigiSwitch(
    val label: String,
    val checked: Boolean,
    val onCheckedChange: (Boolean) -> Unit,
)

/**
 * The rows of the Settings tab's GoodTaigi section and the keyboard's settings panel, in order: what shows,
 * extra flicks on the page keys, how finals are flicked, which finals come out, then tones. Mirrors iOS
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
    ) = GoodTaigiSwitch(label, settings.flags[index] == '1') { checked -> edit { encode(flags = flags.with(index, checked), extra = if (index == 2 && checked) extensions.with(6, false) else extra) } }

    fun extra(
        index: Int,
        label: String,
    ) = GoodTaigiSwitch(label, settings.extensions[index] == '1') { checked -> edit { encode(extra = extensions.with(index, checked), flags = if (index == 6 && checked) flags.with(2, false) else flags) } }

    val mode = if (prefs.inputMode == "english") prefs.lastTaigiInputMode else prefs.inputMode
    var pending by remember(mode, config) { mutableStateOf<Pair<String, String>?>(null) }
    pending?.let { (bits, label) ->
        androidx.compose.ui.window.Popup(onDismissRequest = { pending = null }, alignment = androidx.compose.ui.Alignment.Center) {
            androidx.compose.material3.Surface(
                shape = androidx.compose.foundation.shape
                    .RoundedCornerShape(
                        androidx.compose.ui.unit
                            .Dp(12f),
                    ),
                shadowElevation = androidx.compose.ui.unit
                    .Dp(4f),
            ) {
                androidx.compose.foundation.layout.Column {
                    Text("$label 仝位。欲換做這項無？別項照舊。")
                    androidx.compose.foundation.layout.Row {
                        TextButton(onClick = { pending = null }) { Text("照舊") }
                        TextButton(onClick = {
                            edit { saveProfile(mode, bits) }
                            pending = null
                        }) { Text("換") }
                    }
                }
            }
        }
    }

    fun option(
        i: Int,
        label: String,
    ): GoodTaigiSwitch {
        val bits = settings.profile(mode)
        return GoodTaigiSwitch(mode.uppercase() + " · " + label, bits[i] == '1') { checked ->
            val before = GridSettings(prefs.goodTaigi).profile(mode)
            var next = before.with(i, checked)
            val conflicts = if (mode == "tps")listOf(2) else listOf(1, 2)
            val blocked = conflicts.filter { checked && next[3] == '1' && next[it] == '1' && (i == 3 || i == it) }
            if (checked && i == 3) {
                next = next.with(4, false)
                for (j in blocked)next = next.with(j, false)
            } else if (checked && (i == 4 || blocked.isNotEmpty())) {
                next = next.with(3, false)
            }
            if (blocked.isEmpty()) {
                edit { saveProfile(mode, next) }
            } else {
                pending = next to blocked.joinToString("、") {
                    if (it == 1) {
                        "nn / ir, er, or"
                    } else {
                        when (mode) {
                            "tps" -> "ㆬ ↖ ㄧㆦ"
                            "poj" -> "m ↗ ior"
                            else -> "m ↖ ioo"
                        }
                    }
                }
            }
        }
    }
    return listOfNotNull(
        flag(1, L10n.layoutGridHints),
        extra(1, L10n.layoutGridWheel),
        flag(8, L10n.layoutGridTrail),
        if (mode != "tps")flag(4, L10n.layoutGridLetters) else null,
        extra(0, L10n.layoutGridDigits),
        flag(5, "iau · uai / oai  ${L10n.layoutGridTriples}"),
        flag(6, L10n.layoutGridTriangle),
        option(0, L10n.layoutGridNg),
        if (mode != "tps")option(1, "nn / ⁿ 直掰")else null,
        option(2, "m 直掰"),
        if (mode != "tps")option(4, "其他韻母用手勢")else null,
        option(3, "其他韻母用掰的"),
        flag(3, "en → ian  ·  TL e↗↓ enn"),
        extra(2, L10n.layoutGridToneRing),
        // Shown in every mode, like the POJ section's rows.
        extra(3, L10n.layoutGridDot),
    )
}

private fun String.with(
    index: Int,
    checked: Boolean,
): String = replaceRange(index, index + 1, if (checked) "1" else "0")
