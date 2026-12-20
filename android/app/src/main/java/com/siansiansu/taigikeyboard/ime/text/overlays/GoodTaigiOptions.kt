package com.siansiansu.taigikeyboard.ime.text.overlays

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.engine.RustEngineBridge
import com.siansiansu.taigikeyboard.engine.goodTaigi
import com.siansiansu.taigikeyboard.engine.proto.GoodTaigiStroke
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper

@Composable
internal fun GoodTaigiOptions(
    prefs: PrefHelper,
    input: String,
) {
    val config by remember(prefs) { prefs.observeGoodTaigi() }.collectAsState(initial = prefs.goodTaigi)
    var expanded by remember { mutableStateOf(false) }
    var help by remember { mutableStateOf(false) }
    val flags = config.take(5).padEnd(5, '0')
    Column(Modifier.padding(horizontal = 16.dp)) {
        listOf(L10n.layoutGoodTaigi, L10n.layoutGridHints, L10n.layoutGridDialect, "en → ian", L10n.layoutGridLetters)
            .take(if (flags[0] == '1') 5 else 1)
            .forEachIndexed { i, title ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(title, Modifier.weight(1f))
                    Switch(flags[i] == '1', {
                        prefs.goodTaigi = flags.replaceRange(i, i + 1, if (it) "1" else "0") + config.drop(5)
                    })
                }
            }
        if (flags[0] == '1') {
            TextButton(onClick = { help = !help }) { Text(L10n.layoutGridHelp) }
            if (help) {
                Text(L10n.layoutGridGuide)
                Text("TL   p↑ ph · t→ n · i↑↓ iann\nPOJ   p↑ ph · t→ n · i←↓ iaⁿ\nㄅ↑ ㄆ · ㄉ→ ㄋ · ㄚ↓ ㄞ\na · a↑ at   a · a↗ ak   a · a↖ ap\na · a→ an   a · a↘ ang   a · a↙ am")
                Text(L10n.layoutGridCursor)
            }
            TextButton(onClick = { expanded = !expanded }) { Text(L10n.layoutGridQuick) }
            if (expanded) {
                Text(L10n.layoutGridAssign)
                val values = remember(config) {
                    config.drop(5).split('\u001f').takeIf { it.size == 18 }
                        ?: RustEngineBridge.goodTaigi(GoodTaigiStroke.newBuilder().setKey(-1).build())?.defaultsList.orEmpty()
                }
                Text("↻ · $input → ↓")
                if (values.size == 18) {
                    "•→↘↓↙←↖↑↗".forEachIndexed { i, arrow ->
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(arrow.toString())
                            for (j in listOf(i, i + 9)) {
                                TextButton(modifier = Modifier.weight(1f), onClick = {
                                    val next = values.toMutableList()
                                    next[j] = input.take(32)
                                    prefs.goodTaigi = flags + next.joinToString("\u001f")
                                }) { Text(values[j]) }
                            }
                        }
                    }
                }
                TextButton(onClick = { prefs.goodTaigi = flags }) { Text("↺") }
            }
        }
    }
}
