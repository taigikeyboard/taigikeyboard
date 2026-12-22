package com.siansiansu.taigikeyboard.ui.tabs.settings

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.keyboard.GridSettings
import com.siansiansu.taigikeyboard.ui.components.SettingsCard
import com.siansiansu.taigikeyboard.ui.components.SettingsDivider
import com.siansiansu.taigikeyboard.ui.components.SwitchRow
import com.siansiansu.taigikeyboard.ui.theme.AppStyle
import com.siansiansu.taigikeyboard.ui.theme.SectionHeader

// GoodTaigi settings: display and typing switches. The flick slots are edited in a custom layout
// (GoodTaigiEditorScreen, Layout tab).
// Mirrors iOS GoodTaigiOptions.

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
