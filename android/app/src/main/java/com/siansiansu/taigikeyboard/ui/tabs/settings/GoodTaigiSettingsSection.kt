package com.siansiansu.taigikeyboard.ui.tabs.settings

import androidx.compose.runtime.Composable
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.keyboard.goodTaigiSwitches
import com.siansiansu.taigikeyboard.ui.components.SettingsCard
import com.siansiansu.taigikeyboard.ui.components.SettingsDivider
import com.siansiansu.taigikeyboard.ui.components.SwitchRow
import com.siansiansu.taigikeyboard.ui.theme.SectionHeader

// The GoodTaigi section of the Settings tab ([goodTaigiSwitches]). The flick slots are edited in a custom
// layout (GoodTaigiEditorScreen, Layout tab). Mirrors iOS GoodTaigiSettingsSection.
@Composable
internal fun GoodTaigiSettingsSection(prefs: PrefHelper) {
    SectionHeader(L10n.layoutGoodTaigi)
    SettingsCard {
        goodTaigiSwitches(prefs).forEachIndexed { index, item ->
            if (index > 0) SettingsDivider()
            SwitchRow(
                label = item.label,
                checked = item.checked,
                onCheckedChange = item.onCheckedChange,
            )
        }
    }
}
