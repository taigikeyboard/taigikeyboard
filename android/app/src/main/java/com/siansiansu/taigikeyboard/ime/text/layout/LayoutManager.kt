// Keyboard layout manager: picks the layout files for a keyboard mode, merges them (LayoutAssets), puts an
// active custom layout's keys in (CustomLayoutTables), injects extended popups, puts the custom
// layout's long-press lists in, and emits
// ComputedLayoutData for KeyboardImeRoot.

package com.siansiansu.taigikeyboard.ime.text.layout

import android.content.Context
import com.siansiansu.taigikeyboard.ime.core.CompositionRoot
import com.siansiansu.taigikeyboard.ime.core.logging.debug
import com.siansiansu.taigikeyboard.ime.settings.PrefHelper
import com.siansiansu.taigikeyboard.ime.text.key.KeyCode
import com.siansiansu.taigikeyboard.ime.text.key.KeyData
import com.siansiansu.taigikeyboard.ime.text.key.KeyType
import com.siansiansu.taigikeyboard.ime.text.keyboard.KeyboardMode
private typealias LTN = Pair<LayoutType, String>

class LayoutManager(
    private val context: Context,
    private val prefs: PrefHelper,
) {
    private val compositionRoot = CompositionRoot.shared(context)
    private val logger = compositionRoot.logger

    private val assets = compositionRoot.layoutAssets

    companion object {
        private const val TAG = "LayoutManager"
        private val DIGIT_ROW = LTN(LayoutType.EXTENSION, "number_row")
    }

    /**
     * Loads the layout for the specified type and name.
     *
     * @returns the [LayoutData] or null.
     */
    private fun loadLayout(ltn: LTN?) = loadLayout(ltn?.first, ltn?.second)

    private fun loadLayout(
        type: LayoutType?,
        name: String?,
    ): LayoutData? {
        if (type == null || name == null) {
            return null
        }
        val layoutData = assets.load(type, name)
        if (logger.isDebugEnabled && layoutData != null && name.contains("phah_taigi")) {
            logger.d(TAG, "[LAYOUT] Loaded phahTaigi layout: ${layoutData.name}, rows=${layoutData.arrangement.size}")
            layoutData.arrangement.forEachIndexed { rowIndex, row ->
                logger.d(TAG, "[LAYOUT]   Row $rowIndex: ${row.size} keys - ${row.map { it.label }.joinToString(" ")}")
            }
        }
        return layoutData
    }

    /**
     * Merges the specified layouts (LTNs) ([LayoutAssets.merge]) and returns the computed layout,
     * with [custom]'s keys in place of the base's before extended popups are added, so the
     * popups follow each key's label; [custom]'s own long-press lists go in last.
     *
     * @param keyboardMode The keyboard mode for the returning [ComputedLayoutData].
     * @param main The main layout type and name.
     * @param modifier The modifier (mod) layout type and name.
     * @param extension The extension layout type and name.
     * @param custom The active custom layout, for the letter keyboard; [main] is its base table.
     * @param isFullWidthPunctuation The punctuation width [main] and [modifier] were picked for.
     * @returns a [ComputedLayoutData] object, regardless of the specified LTNs or errors.
     */
    private fun mergeLayouts(
        keyboardMode: KeyboardMode,
        main: LTN? = null,
        modifier: LTN? = null,
        extension: LTN? = null,
        custom: CustomLayout? = null,
        isFullWidthPunctuation: Boolean = false,
    ): ComputedLayoutData {
        val mainLayout = loadLayout(main)
        val merged = assets.merge(mainLayout, loadLayout(modifier), loadLayout(extension))
        val computedArrangement =
            if (custom == null) merged else compositionRoot.customLayoutTables.substitute(merged, custom, isFullWidthPunctuation)

        if (keyboardMode == KeyboardMode.CHARACTERS) {
            // The engine's tone marks by key label (TL / POJ only; English and TPS get none, a TPS
            // custom layout is never universal): a universal custom layout's are both scripts'. Each
            // key gets fresh entries.
            val tones = compositionRoot.toneVariations()
            val toneMarks =
                if (custom?.isUniversal == true) tones.universal else LayoutScript.fromStorage(prefs.inputMode)?.toneMarks(tones).orEmpty()
            for (keyData in computedArrangement.flatten()) {
                toneMarks[keyData.label]?.let { entries -> keyData.popup.addAll(entries.map(KeyData::ofEntry)) }
            }
            // After the extended popups: a user's list replaces the key's whole built-in list.
            if (custom != null) compositionRoot.customLayoutTables.applyCallouts(computedArrangement, custom, isFullWidthPunctuation)
        }

        return ComputedLayoutData(
            keyboardMode,
            mainLayout?.name ?: "computed",
            mainLayout?.direction ?: "ltr",
            computedArrangement,
            digitRow = if (keyboardMode == KeyboardMode.SYMBOLS) loadLayout(DIGIT_ROW)?.arrangement?.firstOrNull().orEmpty() else emptyList(),
        )
    }

    /**
     * Computes a layout for [keyboardMode] and returns it.
     *
     * @param keyboardMode The keyboard mode for which the layout should be computed.
     * @param overrideIsFullWidthPunctuation Optional override for isFullWidthPunctuation; takes precedence over the prefs value.
     */
    private fun computeLayoutFor(
        keyboardMode: KeyboardMode,
        overrideIsFullWidthPunctuation: Boolean? = null,
        overrideInputMode: String? = null,
    ): ComputedLayoutData {
        var main: LTN? = null
        var modifier: LTN? = null
        var extension: LTN? = null

        // Prefer the passed-in override over prefs: an async DataStore read can otherwise lag the punctuation
        // (halfwidth / fullwidth) layout choice by a frame.
        val isFullWidthPunctuation = overrideIsFullWidthPunctuation ?: prefs.isFullWidthPunctuation
        val inputMode = overrideInputMode ?: prefs.inputMode
        val modSuffix = if (isFullWidthPunctuation) "fullwidth" else "halfwidth"
        val symbolsSuffix = if (isFullWidthPunctuation) "fullwidth" else "default"
        // English keeps its own table; a romanization custom layout replaces a TL / POJ table, a TPS
        // one the TPS table (CustomLayout.shown).
        val custom =
            if (keyboardMode == KeyboardMode.CHARACTERS) CustomLayout.shown(prefs.activeCustomLayout, inputMode, prefs.keyboardLayoutType) else null

        when (keyboardMode) {
            KeyboardMode.CHARACTERS -> {
                val layoutType = prefs.keyboardLayoutType
                // A custom layout keeps the table it was made from (its script) in TL and POJ alike.
                val layoutName = LayoutAssets.characterLayoutName(layoutType, custom?.script?.inputMode ?: inputMode, isFullWidthPunctuation)
                logger.debug(TAG) {
                    "[LAYOUT] Loading layout: $layoutName (inputMode=$inputMode, layoutType=$layoutType, custom=${custom?.id}, isFullWidthPunctuation=$isFullWidthPunctuation)"
                }
                main = LTN(LayoutType.CHARACTERS, layoutName)
                modifier = LTN(LayoutType.CHARACTERS_MOD, LayoutAssets.characterModifierName(layoutType, inputMode, isFullWidthPunctuation))
                if (LayoutAssets.hasDigitRow(layoutType, inputMode)) {
                    extension = DIGIT_ROW
                }
            }

            KeyboardMode.NUMERIC -> {
                main = LTN(LayoutType.NUMERIC, "default")
            }

            KeyboardMode.NUMERIC_ADVANCED -> {
                main = LTN(LayoutType.NUMERIC_ADVANCED, "default")
            }

            KeyboardMode.PHONE -> {
                main = LTN(LayoutType.PHONE, "default")
            }

            KeyboardMode.PHONE2 -> {
                main = LTN(LayoutType.PHONE2, "default")
            }

            KeyboardMode.SYMBOLS -> {
                main = LTN(LayoutType.SYMBOLS, "western_$symbolsSuffix")
                modifier = LTN(LayoutType.SYMBOLS_MOD, "default_$modSuffix")
                // No digit row here; only GoodTaigi shows one (KeyboardLayoutData.withGoodTaigiDigitRow).
            }

            KeyboardMode.SYMBOLS2 -> {
                main = LTN(LayoutType.SYMBOLS2, "western_$symbolsSuffix")
                modifier = LTN(LayoutType.SYMBOLS2_MOD, "default_$modSuffix")
            }

            KeyboardMode.CLIPBOARD -> {
                // CLIPBOARD mode doesn't use layout files, return empty layout
            }
        }

        // TPS types full-width punctuation whatever the override (the Theme-tab preview passes half
        // width), so a symbol key on a TPS custom layout takes its full-width form, as the TPS table's `，`.
        val result = mergeLayouts(keyboardMode, main, modifier, extension, custom, isFullWidthPunctuation || custom?.isTps == true)

        // 文/A is dropped where it could flip nothing — Romanization Only (always half-width)
        // and TPS (always full-width) — from every mode's rows (characters +
        // symbols mods all carry it) and SPACE (flexGrow 1) takes the freed width.
        if (!prefs.isScriptToggleAvailable) {
            result.arrangement.forEach { row -> row.removeAll { it.code == KeyCode.TRANSLATE } }
        }

        // Globe key toggle: skip English and TPS layouts (TPS has more keys, no room for globe)
        if (inputMode != "english" && inputMode != "tps" && keyboardMode == KeyboardMode.CHARACTERS) {
            if (prefs.isGlobeKeyEnabled) {
                // TL / POJ on the TPS layout use the globe-less tps_halfwidth mod — inject one
                // right after the symbols key, where every other mod carries it (iOS: bottom-row index 1)
                val bottomRow = result.arrangement.lastOrNull()
                if (bottomRow != null && bottomRow.none { it.code == KeyCode.LANGUAGE_SWITCH }) {
                    val symbolsIndex = bottomRow.indexOfFirst { it.code == KeyCode.VIEW_SYMBOLS }
                    bottomRow.add(
                        symbolsIndex + 1,
                        KeyData(
                            code = KeyCode.LANGUAGE_SWITCH,
                            label = "language_switch",
                            type = KeyType.SYSTEM_GUI,
                        ),
                    )
                }
            } else {
                // Remove globe key from all non-English character layouts
                for (row in result.arrangement) {
                    row.removeAll { it.code == KeyCode.LANGUAGE_SWITCH }
                }
            }
        }

        return result
    }

    /**
     * Fetches the computed layout for the given [keyboardMode].
     * This function computes the layout synchronously and returns it directly.
     *
     * @param keyboardMode The keyboard mode for which the layout should be computed.
     * @param overrideIsFullWidthPunctuation Optional override for isFullWidthPunctuation; takes precedence over the prefs value.
     * @return The computed layout data.
     */
    fun fetchComputedLayout(
        keyboardMode: KeyboardMode,
        overrideIsFullWidthPunctuation: Boolean? = null,
        overrideInputMode: String? = null,
    ): ComputedLayoutData = computeLayoutFor(keyboardMode, overrideIsFullWidthPunctuation, overrideInputMode)

    /**
     * Fetches a layout for preview mode, always using Taigi mode (never English).
     * This matches iOS KeyboardPreviewPanel behavior.
     */
    fun fetchComputedLayoutForPreview(keyboardMode: KeyboardMode): ComputedLayoutData {
        // Force Taigi mode — if user's inputMode is "english", override to "tl"
        val previewInputMode = if (prefs.inputMode == "english") "tl" else prefs.inputMode
        return computeLayoutFor(
            keyboardMode,
            overrideIsFullWidthPunctuation = false,
            overrideInputMode = previewInputMode,
        )
    }
}
