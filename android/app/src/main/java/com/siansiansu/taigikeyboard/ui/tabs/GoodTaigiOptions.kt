package com.siansiansu.taigikeyboard.ui.tabs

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
    theme: Boolean = false,
) {
    val config by remember(prefs) { prefs.observeGoodTaigi() }.collectAsState(initial = prefs.goodTaigi)
    var expanded by remember { mutableStateOf(-1) }
    var symbol by remember { mutableStateOf("-") }
    var input by remember { mutableStateOf("") }
    var open by remember { mutableStateOf(false) }
    val settings = remember(config) { GridSettings(config) }
    val flags = settings.flags
    val extra = settings.extra

    fun change(
        i: Int,
        code: Int,
    ) {
        prefs.goodTaigi = settings.encode(extra = extra.replaceRange(i, i + 1, code.toString()))
    }
    val triples = "iau · uai / oai"
    Column(Modifier.padding(horizontal = 16.dp)) {
        TextButton(onClick = { open = !open }) {
            Text(L10n.layoutGoodTaigi + (if (open) "  ⌃" else "  ⌄"))
        }
        if (!open) return@Column
        if (theme) {
            Column {
                Row {
                    listOf(L10n.layoutGridGlass, L10n.layoutGridMint, L10n.layoutGridPearl).forEachIndexed { j, label ->
                        TextButton(onClick = { change(4, j) }) { Text((if (extra[4].digitToIntOrNull() == j)"✓ " else "") + label) }
                    }
                }
                if (extra[4] != '0') {
                    val pos = if (extra[4] == '1')5 else 6
                    Text(L10n.layoutGridTint)
                    Row(Modifier.fillMaxWidth()) {
                        com.siansiansu.taigikeyboard.ime.text.keyboard.gridColors.forEachIndexed { j, color ->
                            TextButton(modifier = Modifier.weight(1f), onClick = { change(pos, j) }) {
                                Text(
                                    if (extra[pos].digitToIntOrNull() == j)"◉" else "●",
                                    color = androidx.compose.ui.graphics
                                        .Color(color),
                                )
                            }
                        }
                    }
                }
            }
            return@Column
        }
        val defaults = remember { RustEngineBridge.goodTaigi(GoodTaigiStroke.newBuilder().setKey(-1).build())?.defaultsList.orEmpty() }
        listOf(
            L10n.layoutGoodTaigi,
            L10n.layoutGridHints,
            L10n.layoutGridDialect,
            "en → ian",
            L10n.layoutGridLetters,
            "$triples  ${L10n.layoutGridTriples}",
            L10n.layoutGridTriangle,
            L10n.layoutGridNg,
        )
            .forEachIndexed { i, title ->
                if (i == 0) return@forEachIndexed
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text(title, Modifier.weight(1f))
                    Switch(flags[i] == '1', {
                        prefs.goodTaigi = settings.encode(flags = flags.replaceRange(i, i + 1, if (it) "1" else "0"))
                    })
                }
            }
        Column {
            listOf(L10n.layoutGridDigits, L10n.layoutGridWheel, L10n.layoutGridToneRing, L10n.layoutGridDot).forEachIndexed { i, title ->
                if (i != 3 || prefs.inputMode == "poj") {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(title, Modifier.weight(1f))
                        Switch(extra[i] == '1', { change(i, if (it) 1 else 0) })
                    }
                }
            }
            listOf(L10n.layoutGridQuick, L10n.layoutGridMarks, L10n.layoutGridOpen, L10n.layoutGridStopped, L10n.layoutGridRing).forEachIndexed { bank, title ->
                TextButton(onClick = { expanded = if (expanded == bank) -1 else bank }) { Text(title) }
                if (expanded == bank) {
                    val count = if (bank == 4)9 else 18
                    val original = defaults.drop(bank * 18).take(count)
                    val values = settings.bank(bank).ifEmpty { original }

                    fun save(updated: List<String>) {
                        prefs.goodTaigi = settings.save(bank, updated)
                    }
                    if (bank != 4) Text(L10n.layoutGridBank)
                    if (bank != 1) {
                        androidx.compose.material3.OutlinedTextField(
                            value = input,
                            onValueChange = { input = it.take(32) },
                            label = { Text(L10n.layoutGridCustom) },
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    val custom = input.filter { it >= ' ' }.take(32)
                    var selected by remember(bank, custom) { mutableStateOf("") }
                    if (bank == 2 || bank == 3) {
                        (listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "--", "␣", "")).chunked(6).forEach { line ->
                            Row(Modifier.fillMaxWidth()) {
                                line.forEach { v -> TextButton(modifier = Modifier.weight(1f), onClick = { selected = v }) { Text(v.ifEmpty { "⌫" }) } }
                            }
                        }
                        TextButton(onClick = { selected = "@" + custom }) { Text(L10n.layoutGridCustom + " " + custom) }
                        TextButton(onClick = { selected = "#" + custom }) { Text(L10n.layoutGridQuick + " " + custom) }
                        Text("↓ " + selected.removePrefix("@").removePrefix("#").ifEmpty { "⌫" })
                    } else if (bank == 0 || bank == 4) {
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
                    if (bank in listOf(0, 2, 3)) {
                        val prefix = if (bank == 0) "" else "#"
                        Row {
                            listOf("斷候選", "↻").forEach { name ->
                                TextButton(onClick = { selected = prefix + name }) { Text(name) }
                            }
                            if (bank == 0) TextButton(onClick = { selected = "" }) { Text("↓ " + selected.ifEmpty { custom }) }
                        }
                    }
                    if (values.size == count && original.size == count) {
                        "•→↘↓↙←↖↑↗".forEachIndexed { i, arrow ->
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(arrow.toString())
                                for (j in listOf(i, i + 9).filter { it < count }) {
                                    TextButton(modifier = Modifier.weight(1f), onClick = {
                                        val next = values.toMutableList()
                                        next[j] = when (bank) {
                                            0 -> selected.ifEmpty { custom }
                                            1 -> symbol
                                            2, 3 -> selected
                                            else -> custom
                                        }
                                        save(next)
                                    }, enabled = bank != 4 || j != 0) { Text(if (bank in 2..3)values[j].removePrefix("@").removePrefix("#") else values[j]) }
                                }
                            }
                        }
                    }
                    Text(L10n.layoutGridReset)
                    if (bank in listOf(0, 2, 3)) {
                        val prefix = if (bank == 0) "" else "#"
                        Row {
                            listOf("斷候選", "↻").forEach { name ->
                                TextButton(onClick = { selected = prefix + name }) { Text(name) }
                            }
                            if (bank == 0) TextButton(onClick = { selected = "" }) { Text("↓ " + selected.ifEmpty { custom }) }
                        }
                    }
                    if (values.size == count && original.size == count) {
                        Row {
                            repeat(count / 9) { layer ->
                                TextButton(onClick = { save(values.mapIndexed { j, v -> if (j / 9 == layer)original[j] else v }) }) { Text("↺ " + (layer + 1)) }
                            }
                            TextButton(onClick = { save(emptyList()) }) { Text("↺") }
                        }
                    }
                }
            }
        }
    }
}

@Composable
internal fun GoodTaigiHelp() {
    var help by remember { mutableStateOf(false) }
    Column(Modifier.padding(horizontal = 16.dp)) {
            TextButton(onClick = { help = !help }) { Text(L10n.layoutGoodTaigi + " · " + L10n.layoutGridHelp) }
            if (help) {
                Text(L10n.layoutGridGuide)
                Text("TL   p↑ ph · t→ n · i↑↓ iann\nPOJ   p↑ ph · t→ n · i←↓ iaⁿ\nㄅ↑ ㄆ · ㄉ→ ㄋ · ㄚ↓ ㄞ\na · a↑ at   a · a↗ ak   a · a↖ ap\na · a→ an   a · a↘ ang   a · a↙ am")
                Text("TL   i↑↘← iau · u↖↓→ uai\nPOJ   i←↘↑ iau · o↑→↙ oai\nTL   a↙ ang · i↙ ing · o↙ ong\nPOJ   a↙ ang · e↙ eng · o↙ ong\n← -á · ←→ ê · ←↓ --á · ←← --ê · → n\n↑↘ tshng · 1→↙ --bē")
                Text("TL   a↗↓ ann · a↗↙ am · a↗↘ ang\nPOJ   a↖↓ aⁿ · a↖↙ am · a↖↘ ang")
                Text(L10n.layoutGridCursor)
            }
    }
}
