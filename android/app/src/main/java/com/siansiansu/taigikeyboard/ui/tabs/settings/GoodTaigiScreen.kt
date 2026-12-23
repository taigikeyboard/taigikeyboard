package com.siansiansu.taigikeyboard.ui.tabs.settings

// GoodTaigi settings: display and typing switches, then one page per editable set of flick slots.
// Mirrors iOS GoodTaigiOptions.

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.i18n.stringRes
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ui.components.ActionRow
import com.siansiansu.taigikeyboard.ui.components.LabelSelectionListScreen
import com.siansiansu.taigikeyboard.ui.components.SettingNavigationRow
import com.siansiansu.taigikeyboard.ui.components.SettingsCard
import com.siansiansu.taigikeyboard.ui.components.SettingsDivider
import com.siansiansu.taigikeyboard.ui.components.SwitchRow
import com.siansiansu.taigikeyboard.ui.theme.AppStyle
import com.siansiansu.taigikeyboard.ui.theme.SectionHeader

/** The editable flick slots, in the order [GridSettings.bank] numbers them. */
private enum class SlotBank(
    val titleKey: StringKey,
) {
    QUICK(StringKey.LAYOUT_GRID_QUICK),
    MARKS(StringKey.LAYOUT_GRID_MARKS),
    OPEN_TONES(StringKey.LAYOUT_GRID_OPEN),
    STOPPED_TONES(StringKey.LAYOUT_GRID_STOPPED),
    RING(StringKey.LAYOUT_GRID_RING),
    ;

    val isTone get() = this == OPEN_TONES || this == STOPPED_TONES
}

private data class GridSwitch(
    val label: String,
    val checked: Boolean,
    // Returns the settings string with this switch at the given position.
    val encode: GridSettings.(Char) -> String,
)

@Composable
internal fun GoodTaigiScreen(
    prefs: PrefHelper,
    onBack: () -> Unit,
) {
    val config by remember(prefs) { prefs.observeGoodTaigi() }.collectAsState(initial = prefs.goodTaigi)
    val settings = remember(config) { GridSettings(config) }
    var editedBank by remember { mutableStateOf<SlotBank?>(null) }

    // Edits start from the stored string, not [settings]: that lags one write behind a quick second tap.
    fun edit(change: GridSettings.() -> String) {
        prefs.goodTaigi = GridSettings(prefs.goodTaigi).change()
    }

    editedBank?.let { bank ->
        SlotBankScreen(
            bank = bank,
            stored = settings.bank(bank.ordinal),
            onSave = { values -> edit { save(bank.ordinal, values) } },
            onBack = { editedBank = null },
        )
        return
    }

    fun flag(
        index: Int,
        label: String,
    ) = GridSwitch(label, settings.flags[index] == '1') { encode(flags = flags.with(index, it)) }

    fun extra(
        index: Int,
        label: String,
    ) = GridSwitch(label, settings.extra[index] == '1') { encode(extra = extra.with(index, it)) }

    val keyboardSwitches =
        listOf(
            flag(1, L10n.layoutGridHints),
            extra(1, L10n.layoutGridWheel),
            extra(0, L10n.layoutGridDigits),
            flag(4, L10n.layoutGridLetters),
            extra(2, L10n.layoutGridToneRing),
        )
    val typingSwitches =
        listOf(
            flag(2, L10n.layoutGridDialect),
            flag(3, "en → ian"),
            flag(5, "iau · uai / oai  ${L10n.layoutGridTriples}"),
            flag(6, L10n.layoutGridTriangle),
            flag(7, L10n.layoutGridNg),
        ) + if (prefs.inputMode == "poj") listOf(extra(3, L10n.layoutGridDot)) else emptyList()

    SettingsPage(title = L10n.layoutGoodTaigi, onBack = onBack) {
        SectionHeader(L10n.settingsKeyboardSectionTitle)
        SwitchCard(keyboardSwitches, ::edit)

        Spacer(Modifier.height(AppStyle.sectionSpacing))

        SectionHeader(L10n.settingsTypingSectionTitle)
        SwitchCard(typingSwitches, ::edit)

        Spacer(Modifier.height(AppStyle.sectionSpacing))

        SectionHeader(L10n.layoutGridCustom)
        SettingsCard {
            // The tone wheel takes the place of the shortcut wheel.
            SlotBank.entries.filter { it != SlotBank.RING || !settings.hasToneRing }.forEachIndexed { index, bank ->
                if (index > 0) SettingsDivider()
                ActionRow(
                    label = stringRes(bank.titleKey),
                    trailingIcon = Icons.AutoMirrored.Filled.KeyboardArrowRight,
                    onClick = { editedBank = bank },
                )
            }
        }
    }
}

private fun String.with(
    index: Int,
    digit: Char,
): String = replaceRange(index, index + 1, digit.toString())

@Composable
private fun SwitchCard(
    switches: List<GridSwitch>,
    onEdit: (GridSettings.() -> String) -> Unit,
) {
    SettingsCard {
        switches.forEachIndexed { index, item ->
            if (index > 0) SettingsDivider()
            SwitchRow(
                label = item.label,
                checked = item.checked,
                onCheckedChange = { checked -> onEdit { item.encode(this, if (checked) '1' else '0') } },
            )
        }
    }
}

private val directions = listOf("•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗")
private val punctuationMarks = "-!?,.、：；…—「」『』（）《》〈〉～".map { it.toString() } + ""
private val toneCodes = listOf("1", "2", "3", "4", "5", "6", "7", "8", "9", "--", "␣", "")
private const val EMPTY_SLOT = "⌫"
private const val MARK_COLUMNS = 6
private const val MAX_CUSTOM_LENGTH = 32
private const val MAX_CUSTOM_LABEL_LENGTH = 6

// Selections that take the typed text: a tone slot stores it behind this prefix.
private const val CUSTOM_TEXT = "@"
private const val CUSTOM_SHORTCUT = "#"

/** Edits one bank: choose what to assign at the top, then tap the slot that takes it. */
@Composable
private fun SlotBankScreen(
    bank: SlotBank,
    // Empty while the bank uses the engine's defaults.
    stored: List<String>,
    onSave: (List<String>) -> Unit,
    onBack: () -> Unit,
) {
    var input by remember { mutableStateOf("") }
    var quickChoice by remember { mutableStateOf("") }
    var toneChoice by remember { mutableStateOf("") }
    var mark by remember { mutableStateOf(punctuationMarks.first()) }
    var showChoices by remember { mutableStateOf(false) }
    val custom = input.filter { it >= ' ' }
    // Shortened in the choice row, whose label a long value would squeeze.
    val customLabel = if (custom.length > MAX_CUSTOM_LABEL_LENGTH) custom.take(MAX_CUSTOM_LABEL_LENGTH) + "…" else custom
    val original = remember(bank) { GridSettings.defaultBank(bank.ordinal) }
    val values = stored.ifEmpty { original }

    val choices =
        when {
            bank == SlotBank.QUICK -> listOf("" to "${L10n.layoutGridCustom} $customLabel", "斷候選" to "斷候選", "↻" to "↻")
            bank.isTone ->
                toneCodes.map { it to it.ifEmpty { EMPTY_SLOT } } +
                    listOf(
                        CUSTOM_TEXT to "${L10n.layoutGridCustom} $customLabel",
                        CUSTOM_SHORTCUT to "${L10n.layoutGridQuick} $customLabel",
                        "#斷候選" to "斷候選",
                        "#↻" to "↻",
                    )
            else -> emptyList()
        }
    val choice = if (bank.isTone) toneChoice else quickChoice
    // What a tap on a slot stores.
    val assignment =
        when {
            bank == SlotBank.MARKS -> mark
            bank.isTone -> if (toneChoice == CUSTOM_TEXT || toneChoice == CUSTOM_SHORTCUT) toneChoice + custom else toneChoice
            bank == SlotBank.QUICK -> quickChoice.ifEmpty { custom }
            else -> custom
        }

    if (showChoices) {
        LabelSelectionListScreen(
            title = stringRes(bank.titleKey),
            options = choices,
            selected = choice,
            onSelected = {
                if (bank.isTone) toneChoice = it else quickChoice = it
                showChoices = false
            },
            onBack = { showChoices = false },
        )
        return
    }

    SettingsPage(title = stringRes(bank.titleKey), onBack = onBack) {
        SettingsCard {
            if (bank == SlotBank.MARKS) {
                MarkPicker(selected = mark, onSelected = { mark = it })
            } else {
                OutlinedTextField(
                    value = input,
                    onValueChange = { input = it.take(MAX_CUSTOM_LENGTH) },
                    label = { Text(L10n.layoutGridCustom) },
                    singleLine = true,
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 12.dp),
                )
            }
            if (choices.isNotEmpty()) {
                SettingsDivider()
                SettingNavigationRow(
                    label = stringRes(if (bank.isTone) bank.titleKey else StringKey.LAYOUT_GRID_QUICK),
                    value = choices.first { it.first == choice }.second,
                    onClick = { showChoices = true },
                )
            }
        }
        Footnote(if (bank == SlotBank.MARKS) L10n.layoutGridPickMark else L10n.layoutGridAssign)

        Spacer(Modifier.height(AppStyle.sectionSpacing))

        SettingsCard {
            Column(
                modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                directions.forEachIndexed { direction, arrow ->
                    Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = arrow,
                            modifier = Modifier.width(24.dp),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            style = MaterialTheme.typography.bodyLarge,
                        )
                        for (slot in listOf(direction, direction + directions.size).filter { it in values.indices }) {
                            val value = values[slot]
                            ValueButton(
                                label = if (bank.isTone) value.removePrefix(CUSTOM_TEXT).removePrefix(CUSTOM_SHORTCUT) else value,
                                // The shortcut wheel's centre is the key itself.
                                modifier =
                                    Modifier.weight(1f).clickable(enabled = bank != SlotBank.RING || slot != 0, role = Role.Button) {
                                        onSave(values.toMutableList().also { it[slot] = assignment })
                                    },
                            )
                        }
                    }
                }
            }
        }
        if (bank != SlotBank.RING) Footnote(L10n.layoutGridBank)

        Spacer(Modifier.height(AppStyle.sectionSpacing))

        // One button per layer, then the whole bank.
        SettingsCard {
            Row(
                modifier = Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = L10n.layoutGridReset,
                    modifier = Modifier.weight(1f),
                    color = MaterialTheme.colorScheme.onSurface,
                    style = MaterialTheme.typography.bodyLarge,
                )
                if (values.size == GridSettings.BANK_SLOTS && original.size == values.size) {
                    repeat(values.size / directions.size) { layer ->
                        ResetButton("↺ ${layer + 1}") {
                            onSave(values.mapIndexed { slot, value -> if (slot / directions.size == layer) original[slot] else value })
                        }
                    }
                }
                ResetButton("↺") { onSave(emptyList()) }
            }
        }
    }
}

@Composable
private fun MarkPicker(
    selected: String,
    onSelected: (String) -> Unit,
) {
    Column(
        modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        punctuationMarks.chunked(MARK_COLUMNS).forEach { line ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                line.forEach { mark ->
                    ValueButton(
                        label = mark.ifEmpty { EMPTY_SLOT },
                        isSelected = mark == selected,
                        modifier = Modifier.weight(1f).selectable(selected = mark == selected, role = Role.RadioButton) { onSelected(mark) },
                    )
                }
                repeat(MARK_COLUMNS - line.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}

/** A filled cell holding one slot value; [modifier] carries its action. */
@Composable
private fun ValueButton(
    label: String,
    modifier: Modifier,
    isSelected: Boolean = false,
) {
    Box(
        modifier =
            Modifier
                .clip(RoundedCornerShape(8.dp))
                .background(if (isSelected) MaterialTheme.colorScheme.primary else AppStyle.neutralFill())
                .then(modifier)
                .heightIn(min = 48.dp)
                .padding(horizontal = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = label,
            color = if (isSelected) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurface,
            style = MaterialTheme.typography.bodyLarge,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ResetButton(
    label: String,
    onClick: () -> Unit,
) {
    TextButton(onClick = onClick) { Text(label, style = MaterialTheme.typography.bodyLarge) }
}

@Composable
private fun Footnote(text: String) {
    Text(
        text = text,
        modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp),
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        style = MaterialTheme.typography.labelLarge,
    )
}

/** A scrolling sub-page of the Settings tab, with the title bar the font picker has. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SettingsPage(
    title: String,
    onBack: () -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    // Hosted inside the Settings tab (not its own Activity), so system back returns to the page before.
    BackHandler(onBack = onBack)

    Scaffold(
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
        topBar = {
            TopAppBar(
                title = { Text(text = title, color = MaterialTheme.colorScheme.onSurface) },
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(imageVector = Icons.AutoMirrored.Filled.ArrowBack, contentDescription = L10n.commonBack)
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.surfaceContainer),
            )
        },
    ) { innerPadding ->
        Column(
            modifier =
                Modifier
                    .fillMaxSize()
                    .padding(innerPadding)
                    .verticalScroll(rememberScrollState())
                    // Inside the scroll: the tab bar below already takes part of the keyboard's height.
                    .imePadding()
                    .padding(horizontal = 20.dp)
                    .padding(top = 16.dp, bottom = AppStyle.scrollContentBottomPadding),
            content = content,
        )
    }
}
