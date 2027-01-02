package com.siansiansu.taigikeyboard.ui.tabs.settings

// Main Settings tab screen — input mode, output, auto-space, keyboard, POJ / TPS, GoodTaigi sub-screen, feedback, display language, diagnostics, reset.

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import com.siansiansu.taigikeyboard.content.FeatureContentLoader
import com.siansiansu.taigikeyboard.i18n.LocalDisplayLanguage
import com.siansiansu.taigikeyboard.i18n.LocalSelectedDisplayLanguage
import com.siansiansu.taigikeyboard.i18n.LocalStringResolver
import com.siansiansu.taigikeyboard.i18n.generated.L10n
import com.siansiansu.taigikeyboard.i18n.generated.StringKey
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ui.components.ActionRow
import com.siansiansu.taigikeyboard.ui.components.ContentCopy
import com.siansiansu.taigikeyboard.ui.components.OpenInNew
import com.siansiansu.taigikeyboard.ui.components.SettingNavigationRow
import com.siansiansu.taigikeyboard.ui.components.SettingsCard
import com.siansiansu.taigikeyboard.ui.components.SettingsDivider
import com.siansiansu.taigikeyboard.ui.components.SwitchRow
import com.siansiansu.taigikeyboard.ui.theme.AppStyle
import com.siansiansu.taigikeyboard.ui.theme.SectionHeader

private const val FEATURE_ID_CASE_SWITCH = "caseSwitch"
private const val DIAGNOSTIC_CLIP_LABEL = "TaigiKeyboard Diagnostic"
private const val DIAGNOSTIC_MIME_TYPE = "text/plain"
private const val DIAGNOSTIC_EMAIL = "info@taigikeyboard.tw"

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun InputSettingsScreen(
    prefs: PrefHelper,
    diagnosticViewModel: DiagnosticViewModel,
    onResetSettings: () -> Unit,
    resetCounter: Int,
) {
    val context = LocalContext.current
    var showDisplayLanguagePicker by remember { mutableStateOf(false) }
    var showInputModePicker by remember { mutableStateOf(false) }
    var showCandidateDisplayModePicker by remember { mutableStateOf(false) }
    var showNasalMarkerStylePicker by remember { mutableStateOf(false) }
    var showSyllableSeparatorPicker by remember { mutableStateOf(false) }
    var showFontPicker by remember { mutableStateOf(false) }
    var showGoodTaigiSettings by remember { mutableStateOf(false) }
    // Authoritative SELECTED display language (may be SYSTEM) — driven by the Activity-root
    // ProvideDisplayLanguage(prefs) Flow, so it stays correct across reset/live-switch without a local
    // snapshot. The picker checkmark + settings-row label must reflect the persisted selection, so this
    // reads LocalSelectedDisplayLanguage (the as-picked value), not LocalDisplayLanguage (the effective one).
    val displayLanguage = LocalSelectedDisplayLanguage.current
    // Each state re-reads from prefs when resetCounter changes (after settings reset)
    var inputMode by remember(resetCounter) { mutableStateOf(prefs.inputMode) }
    var fontType by remember(resetCounter) { mutableStateOf(prefs.fontType) }
    var candidateDisplayMode by remember(resetCounter) { mutableStateOf(prefs.candidateDisplayMode) }
    // Annotate in Brackets binds the STORED flag; it is only disabled (not cleared) while roman-only.
    var outputBoth by remember(resetCounter) { mutableStateOf(prefs.storedOutputBothScripts) }
    var khinsiannInHanji by remember(resetCounter) { mutableStateOf(prefs.isKhinsiannInHanjiEnabled) }
    var hanLoMixed by remember(resetCounter) { mutableStateOf(prefs.isHanLoMixedEnabled) }
    var literalRomanCandidate by remember(resetCounter) { mutableStateOf(prefs.literalRomanCandidateEnabled) }
    var syllableSeparator by remember(resetCounter) { mutableStateOf(prefs.syllableSeparator) }
    var autoCap by remember(resetCounter) { mutableStateOf(prefs.autoCapitalizationEnabled) }
    var autoSpace by remember(resetCounter) { mutableStateOf(prefs.isAutoSpaceEnabled) }
    var hanLoAutoSpace by remember(resetCounter) { mutableStateOf(prefs.isHanLoAutoSpaceEnabled) }
    var hanLoInWordHyphen by remember(resetCounter) { mutableStateOf(prefs.isHanLoInWordHyphenEnabled) }
    var doubleOO by remember(resetCounter) { mutableStateOf(prefs.enableDoubleTapOO) }
    var doubleNN by remember(resetCounter) { mutableStateOf(prefs.enableDoubleTapNN) }
    var nasalMarkerUppercase by remember(resetCounter) { mutableStateOf(prefs.isNasalMarkerUppercaseEnabled) }
    var toolbarAutoCollapse by remember(resetCounter) { mutableStateOf(prefs.isToolbarAutoCollapse) }
    var isSplitKeyboardEnabled by remember(resetCounter) { mutableStateOf(prefs.isSplitKeyboardEnabled) }
    var isGlobeKeyEnabled by remember(resetCounter) { mutableStateOf(prefs.isGlobeKeyEnabled) }
    var isSpaceFlickEnabled by remember(resetCounter) { mutableStateOf(prefs.isSpaceFlickEnabled) }
    var soundFeedback by remember(resetCounter) { mutableStateOf(prefs.isSoundFeedbackEnabled) }
    var vibrationFeedback by remember(resetCounter) { mutableStateOf(prefs.isVibrationFeedbackEnabled) }
    var tpsOrMapsToER by remember(resetCounter) { mutableStateOf(prefs.tpsOrMapsToER) }

    val features = remember { FeatureContentLoader.loadFeatures(context) }
    val displayLanguageForSummary = LocalDisplayLanguage.current

    fun featureSummary(featureId: String): String? = features.firstOrNull { it.id == featureId }?.summary?.resolve(displayLanguageForSummary)

    if (showDisplayLanguagePicker) {
        DisplayLanguageScreen(
            selectedLanguage = displayLanguage,
            onLanguageSelected = { prefs.displayLanguageTag = it.tag },
            onBack = { showDisplayLanguagePicker = false },
        )
    } else if (showInputModePicker) {
        InputModeScreen(
            selectedMode = inputMode,
            onModeSelected = {
                inputMode = it
                prefs.inputMode = it
            },
            onBack = { showInputModePicker = false },
        )
    } else if (showCandidateDisplayModePicker) {
        CandidateDisplayModeScreen(
            selectedMode = candidateDisplayMode,
            onModeSelected = {
                candidateDisplayMode = it
                prefs.candidateDisplayMode = it
            },
            onBack = { showCandidateDisplayModePicker = false },
        )
    } else if (showSyllableSeparatorPicker) {
        SyllableSeparatorScreen(
            selected = syllableSeparator,
            onSelected = {
                syllableSeparator = it
                prefs.syllableSeparator = it
            },
            onBack = { showSyllableSeparatorPicker = false },
        )
    } else if (showNasalMarkerStylePicker) {
        NasalMarkerStyleScreen(
            isUppercase = nasalMarkerUppercase,
            onSelected = {
                nasalMarkerUppercase = it
                prefs.isNasalMarkerUppercaseEnabled = it
            },
            onBack = { showNasalMarkerStylePicker = false },
        )
    } else if (showFontPicker) {
        FontPickerContent(
            fontType = fontType,
            onFontSelected = { selected ->
                fontType = selected
                prefs.fontType = selected
            },
            onNavigateBack = { showFontPicker = false },
        )
    } else if (showGoodTaigiSettings) {
        GoodTaigiSettingsScreen(
            prefs = prefs,
            onBack = { showGoodTaigiSettings = false },
        )
    } else {
        val scrollBehavior = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()

        Scaffold(
            modifier = Modifier.nestedScroll(scrollBehavior.nestedScrollConnection),
            containerColor = MaterialTheme.colorScheme.surfaceContainer,
            topBar = {
                LargeTopAppBar(
                    title = {
                        Text(
                            text = L10n.commonSettings,
                            style = MaterialTheme.typography.headlineLarge,
                        )
                    },
                    expandedHeight = AppStyle.largeTopAppBarExpandedHeight,
                    colors =
                        TopAppBarDefaults.topAppBarColors(
                            containerColor = MaterialTheme.colorScheme.surfaceContainer,
                            scrolledContainerColor = MaterialTheme.colorScheme.surfaceContainer,
                        ),
                    scrollBehavior = scrollBehavior,
                )
            },
        ) { innerPadding ->
            Column(
                modifier =
                    Modifier
                        .fillMaxSize()
                        .padding(innerPadding)
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 20.dp)
                        .padding(bottom = AppStyle.scrollContentBottomPadding),
            ) {
                SettingsCard {
                    SettingNavigationRow(
                        label = L10n.settingsInputMode,
                        value = inputModeDisplayName(inputMode),
                        onClick = { showInputModePicker = true },
                    )
                }

                Spacer(Modifier.height(24.dp))

                // Output options (grouped per Android "Organize your settings"; mirrors desktop/web #1647 order).
                SectionHeader(L10n.desktopShortcutSectionOutput)
                SettingsCard {
                    SettingNavigationRow(
                        label = L10n.settingsCandidateDisplayMode,
                        value = candidateDisplayModeDisplayName(candidateDisplayMode),
                        onClick = { showCandidateDisplayModePicker = true },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsLiteralRomanCandidate,
                        checked = literalRomanCandidate,
                        infoText = L10n.settingsLiteralRomanCandidateInfo,
                        onCheckedChange = {
                            literalRomanCandidate = it
                            prefs.literalRomanCandidateEnabled = it
                        },
                    )
                    SettingsDivider()
                    // Romanization candidates: the engine ignores it under Romanization Only, side by
                    // side led by the romanization and on TPS, so it greys there, as on the desktops
                    // (`SettingsDocument::allows_han_lo_mixed`).
                    SwitchRow(
                        label = L10n.settingsHanLoMixed,
                        checked = hanLoMixed,
                        infoText = L10n.settingsHanLoMixedInfo,
                        enabled =
                            candidateDisplayMode.allowsHanLoMixed(prefs.storedIsHanjiFirst) &&
                                inputMode != "tps",
                        onCheckedChange = {
                            hanLoMixed = it
                            prefs.isHanLoMixedEnabled = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsKhinsiannInHanji,
                        checked = khinsiannInHanji,
                        infoText = L10n.settingsKhinsiannInHanjiInfo,
                        enabled = candidateDisplayMode.showsHanji,
                        onCheckedChange = {
                            khinsiannInHanji = it
                            prefs.isKhinsiannInHanjiEnabled = it
                        },
                    )
                    SettingsDivider()
                    SettingNavigationRow(
                        label = L10n.settingsSyllableSeparator,
                        value = syllableSeparatorDisplayName(syllableSeparator),
                        infoText = L10n.settingsSyllableSeparatorInfo,
                        onClick = { showSyllableSeparatorPicker = true },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsOutputBothScripts,
                        checked = outputBoth,
                        infoText = L10n.settingsOutputBothScriptsHelp,
                        enabled = candidateDisplayMode.showsHanji,
                        onCheckedChange = {
                            outputBoth = it
                            prefs.storedOutputBothScripts = it
                        },
                    )
                }

                Spacer(Modifier.height(24.dp))

                // 3-switch auto-space cascade (auto-space-revamp-roadmap.md D1, D4, D5).
                // Material 3 Switch / Compose Switch docs do not specify disabling vs hiding
                // dependent child toggles; matches SwitchRow(enabled = ...) convention.
                // Stored child values stay untouched when a parent is OFF or under TPS.
                SectionHeader(L10n.settingsAutoSpaceSectionTitle)
                SettingsCard {
                    SwitchRow(
                        label = L10n.settingsAutoSpace,
                        checked = autoSpace,
                        infoText = L10n.settingsAutoSpaceHelp,
                        enabled = inputMode != "tps",
                        onCheckedChange = {
                            autoSpace = it
                            prefs.isAutoSpaceEnabled = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsHanLoAutoSpace,
                        checked = hanLoAutoSpace,
                        infoText = L10n.settingsHanLoAutoSpaceInfo,
                        enabled = inputMode != "tps" && autoSpace,
                        onCheckedChange = {
                            hanLoAutoSpace = it
                            prefs.isHanLoAutoSpaceEnabled = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsHanLoInWordHyphen,
                        checked = hanLoInWordHyphen,
                        infoText = L10n.settingsHanLoInWordHyphenInfo,
                        enabled = inputMode != "tps" && autoSpace && hanLoAutoSpace,
                        onCheckedChange = {
                            hanLoInWordHyphen = it
                            prefs.isHanLoInWordHyphenEnabled = it
                        },
                    )
                }

                Spacer(Modifier.height(24.dp))

                // Font is a global keyboard setting (not per-theme), so it leads the Keyboard card.
                SectionHeader(L10n.settingsKeyboardSectionTitle)
                SettingsCard {
                    SettingNavigationRow(
                        label = L10n.themeCustomFont,
                        value = fontDisplayName(fontType),
                        onClick = { showFontPicker = true },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsAutoCapitalization,
                        checked = autoCap,
                        infoText = featureSummary(FEATURE_ID_CASE_SWITCH),
                        onCheckedChange = {
                            autoCap = it
                            prefs.autoCapitalizationEnabled = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsSplitKeyboard,
                        checked = isSplitKeyboardEnabled,
                        infoText = L10n.settingsSplitKeyboardInfo,
                        onCheckedChange = {
                            isSplitKeyboardEnabled = it
                            prefs.isSplitKeyboardEnabled = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsToolbarAutoCollapse,
                        checked = toolbarAutoCollapse,
                        infoText = L10n.settingsToolbarAutoCollapseInfo,
                        onCheckedChange = {
                            toolbarAutoCollapse = it
                            prefs.isToolbarAutoCollapse = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsGlobeKey,
                        checked = isGlobeKeyEnabled,
                        infoText = L10n.settingsGlobeKeyInfo,
                        onCheckedChange = {
                            isGlobeKeyEnabled = it
                            prefs.isGlobeKeyEnabled = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsSpaceFlick,
                        checked = isSpaceFlickEnabled,
                        infoText = L10n.settingsSpaceFlickInfoAndroid,
                        onCheckedChange = {
                            isSpaceFlickEnabled = it
                            prefs.isSpaceFlickEnabled = it
                        },
                    )
                }

                Spacer(Modifier.height(24.dp))

                // Mode-specific settings follow Typing / Keyboard (default mode is TL): POJ, then TPS. Feedback closes the settings. Mirrors iOS SettingsTab.
                SectionHeader(L10n.settingsPojMode)
                SettingsCard {
                    SwitchRow(
                        label = L10n.settingsDoubleTapOO,
                        checked = doubleOO,
                        onCheckedChange = {
                            doubleOO = it
                            prefs.enableDoubleTapOO = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsDoubleTapNN,
                        checked = doubleNN,
                        onCheckedChange = {
                            doubleNN = it
                            prefs.enableDoubleTapNN = it
                        },
                    )
                    SettingsDivider()
                    // Nasal mark in POJ capitals (§53) — the case rule of the marker the row above
                    // composes: ᴺ or ⁿ on a sub-screen, the Candidate Display row's shape.
                    SettingNavigationRow(
                        label = L10n.settingsNasalMarkerUppercase,
                        value = nasalMarkerStyleDisplayName(nasalMarkerUppercase),
                        onClick = { showNasalMarkerStylePicker = true },
                    )
                }

                Spacer(Modifier.height(24.dp))

                SectionHeader(L10n.settingsTpsMode)
                SettingsCard {
                    SwitchRow(
                        label = L10n.settingsTpsOrMapsToER,
                        checked = tpsOrMapsToER,
                        infoText = L10n.settingsTpsOrMapsToERInfo,
                        onCheckedChange = {
                            tpsOrMapsToER = it
                            prefs.tpsOrMapsToER = it
                        },
                    )
                }

                Spacer(Modifier.height(24.dp))

                // GoodTaigi, collapsed to a sub-screen per Android "Organize your settings" subscreens.
                SettingsCard {
                    ActionRow(
                        label = L10n.layoutGoodTaigi,
                        onClick = { showGoodTaigiSettings = true },
                        trailingIcon = Icons.AutoMirrored.Filled.KeyboardArrowRight,
                    )
                }

                Spacer(Modifier.height(24.dp))

                SectionHeader(L10n.settingsFeedbackSectionTitle)
                SettingsCard {
                    SwitchRow(
                        label = L10n.settingsSoundFeedback,
                        checked = soundFeedback,
                        onCheckedChange = {
                            soundFeedback = it
                            prefs.isSoundFeedbackEnabled = it
                        },
                    )
                    SettingsDivider()
                    SwitchRow(
                        label = L10n.settingsVibrationFeedback,
                        checked = vibrationFeedback,
                        onCheckedChange = {
                            vibrationFeedback = it
                            prefs.isVibrationFeedbackEnabled = it
                        },
                    )
                }

                Spacer(Modifier.height(24.dp))

                // App UI display language — kept above Device Info and excluded from Reset to Defaults
                // (aligned with desktop/web #1647 so reset never switches the UI language under the user).
                SettingsCard {
                    SettingNavigationRow(
                        label = L10n.settingsDisplayLanguage,
                        value = displayLanguageLabel(displayLanguage),
                        onClick = { showDisplayLanguagePicker = true },
                    )
                }

                Spacer(Modifier.height(24.dp))

                DiagnosticSection(viewModel = diagnosticViewModel)

                Spacer(Modifier.height(24.dp))

                // Runs on the tap, no confirmation (USER 2026-10-16).
                SettingsCard {
                    ActionRow(
                        label = L10n.settingsResetSettings,
                        onClick = onResetSettings,
                        textColor = MaterialTheme.colorScheme.error,
                    )
                }
            }
        }
    }
}

@Composable
private fun DiagnosticSection(viewModel: DiagnosticViewModel) {
    val context = LocalContext.current
    // Toast strings fire from onClick (outside Composition) — capture the live resolver here
    // (same seam as the R2a-2 dictionary screens).
    val stringResolver by rememberUpdatedState(LocalStringResolver.current)
    SectionHeader(L10n.settingsDiagnosticSectionTitle)
    SettingsCard {
        ActionRow(
            label = L10n.settingsDiagnosticCopy,
            icon = Icons.Outlined.ContentCopy,
            onClick = {
                val info = viewModel.gather()
                val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                clipboard.setPrimaryClip(
                    ClipData.newPlainText(DIAGNOSTIC_CLIP_LABEL, info.formatted()),
                )
                Toast.makeText(context, stringResolver.resolve(StringKey.SETTINGS_DIAGNOSTIC_COPIED), Toast.LENGTH_SHORT).show()
            },
        )
        SettingsDivider()
        ActionRow(
            label = L10n.settingsDiagnosticShare,
            icon = Icons.AutoMirrored.Outlined.OpenInNew,
            textColor = MaterialTheme.colorScheme.primary,
            onClick = {
                val info = viewModel.gather()
                val sendIntent =
                    Intent().apply {
                        action = Intent.ACTION_SEND
                        putExtra(Intent.EXTRA_TEXT, info.formatted())
                        type = DIAGNOSTIC_MIME_TYPE
                    }
                context.startActivity(Intent.createChooser(sendIntent, null))
            },
        )
        SettingsDivider()
        ActionRow(
            label = L10n.settingsDiagnosticEmail,
            icon = Icons.AutoMirrored.Outlined.OpenInNew,
            textColor = MaterialTheme.colorScheme.primary,
            onClick = {
                val info = viewModel.gather()
                val subject = Uri.encode("TaigiKeyboard Bug Report (v${info.appVersion})")
                val body = Uri.encode(info.formatted())
                val uri = "mailto:$DIAGNOSTIC_EMAIL?subject=$subject&body=$body".toUri()
                try {
                    context.startActivity(Intent(Intent.ACTION_SENDTO, uri))
                } catch (_: Exception) {
                    Toast.makeText(context, stringResolver.resolve(StringKey.SETTINGS_NO_EMAIL_APP), Toast.LENGTH_SHORT).show()
                }
            },
        )
    }
}
