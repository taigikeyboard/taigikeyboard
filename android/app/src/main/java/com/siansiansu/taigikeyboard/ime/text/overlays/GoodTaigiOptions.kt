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
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings

@Composable
internal fun GoodTaigiOptions(
    prefs: PrefHelper,
    input: String,
) {
    val config by remember(prefs) { prefs.observeGoodTaigi() }.collectAsState(initial = prefs.goodTaigi)
    var expanded by remember { mutableStateOf(-1) }
    var symbol by remember { mutableStateOf("-") }
    var help by remember { mutableStateOf(false) }
    val settings = remember(config) { GridSettings(config) }
    val flags = settings.flags
    val triples = "iau · uai / oai"
    Column(Modifier.padding(horizontal = 16.dp)) {
        listOf(
            L10n.layoutGoodTaigi, L10n.layoutGridHints, L10n.layoutGridDialect, "en → ian", L10n.layoutGridLetters,
            "$triples  ${L10n.layoutGridTriples}", L10n.layoutGridTriangle, L10n.layoutGridNg,
        )
            .take(if (flags[0] == '1') 8 else 1)
            .forEachIndexed { i, title ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(title, Modifier.weight(1f))
                    Switch(flags[i] == '1', {
                        prefs.goodTaigi = settings.encode(flags = flags.replaceRange(i, i + 1, if (it) "1" else "0"))
                    })
                }
            }
        if (flags[0] == '1') {
            TextButton(onClick = { help = !help }) { Text(L10n.layoutGridHelp) }
            if (help) {
                Text(L10n.layoutGridGuide)
                Text("TL   p↑ ph · t→ n · i↑↓ iann\nPOJ   p↑ ph · t→ n · i←↓ iaⁿ\nㄅ↑ ㄆ · ㄉ→ ㄋ · ㄚ↓ ㄞ\na · a↑ at   a · a↗ ak   a · a↖ ap\na · a→ an   a · a↘ ang   a · a↙ am")
                Text("TL   i↑↘← iau · u↖↓→ uai\nPOJ   i←↘↑ iau · o↑→↙ oai\nTL   a↙ ang · i↙ ing · o↙ ong\nPOJ   a↙ ang · e↙ eng · o↙ ong\n← -á → ê → --ê   ·   → n")
                Text(L10n.layoutGridCursor)
            }
            listOf(L10n.layoutGridQuick, L10n.layoutGridMarks).forEachIndexed { bank, title ->
                TextButton(onClick = { expanded = if (expanded == bank) -1 else bank }) { Text(title) }
                if (expanded == bank) {
                    val values = remember(config, bank) {
                        (if (bank == 0) settings.quick else settings.marks).ifEmpty {
                            RustEngineBridge.goodTaigi(GoodTaigiStroke.newBuilder().setKey(-1).build())
                                ?.defaultsList.orEmpty().drop(bank * 18).take(18)
                        }
                    }

                    fun save(updated: List<String>) {
                        prefs.goodTaigi = if (bank == 0) settings.encode(quick = updated) else settings.encode(marks = updated)
                    }

                    Text(L10n.layoutGridBank)
                    if (bank == 0) {
                        Text(L10n.layoutGridAssign)
                        Text("↻ · $input → ↓")
                    } else {
                        Text(L10n.layoutGridPickMark)
                        "-!?,.、：；…—「」『』（）《》〈〉～".map { it.toString() }.plus("").chunked(6).forEach { line ->
                            Row(Modifier.fillMaxWidth()) {
                                line.forEach { mark ->
                                    TextButton(modifier = Modifier.weight(1f), onClick = { symbol = mark }) {
                                        Text(mark.ifEmpty { "⌫" })
                                    }
                                }
                            }
                        }
                        Text("↓ ${symbol.ifEmpty { "⌫" }}")
                    }
                    if (values.size == 18) {
                        "•→↘↓↙←↖↑↗".forEachIndexed { i, arrow ->
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(arrow.toString())
                                for (j in listOf(i, i + 9)) {
                                    TextButton(modifier = Modifier.weight(1f), onClick = {
                                        val next = values.toMutableList()
                                        next[j] = if (bank == 0) input.filter { it >= ' ' }.take(32) else symbol
                                        save(next)
                                    }) { Text(values[j]) }
                                }
                            }
                        }
                    }
                    TextButton(onClick = { save(emptyList()) }) { Text("↺") }
                }
            }
        }
    }
}
