package com.siansiansu.taigikeyboard.ime.settings

import android.content.Context
import androidx.datastore.core.DataStore
import androidx.datastore.preferences.core.Preferences
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.floatPreferencesKey
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore

/**
 * DataStore instance for TaigiKeyboard preferences.
 * Singleton pattern using extension property.
 */
val Context.preferencesDataStore: DataStore<Preferences> by preferencesDataStore(
    name = "taigi_keyboard_prefs",
)

/**
 * Preference keys for DataStore.
 * Centralized key definitions to avoid string duplication.
 */
object PreferenceKeys {
    /**
     * Keys retired 2026-09-30. No settings UI in this repo ever wrote them —
     * only the SharedPreferences migration (pre-repo values), the layout-type
     * cascade (the paired phah flag) and the subtype manager — so
     * [PrefHelper.migrateFromSharedPreferences] removes them on every start:
     * a stale value must not shadow today's default. Spellings stay reserved.
     *
     * The two `internal__version_*` keys were retired 2026-12-02: written on
     * every start, never read.
     */
    val RETIRED: List<Preferences.Key<*>> =
        listOf(
            stringPreferencesKey("advanced__settings_theme"),
            booleanPreferencesKey("advanced__show_app_icon"),
            booleanPreferencesKey("correction__double_space_period"),
            intPreferencesKey("keyboard__active_subtype_id"),
            stringPreferencesKey("keyboard__subtypes"),
            booleanPreferencesKey("keyboard__phah_taigi_layout_enabled"),
            stringPreferencesKey("looknfeel__height_factor"),
            intPreferencesKey("looknfeel__long_press_delay"),
            stringPreferencesKey("internal__version_on_install"),
            stringPreferencesKey("internal__version_last_use"),
        )

    /** Set once the launcher alias has been restored to its manifest default (see `TaigiKeyboardApplication`). */
    val LAUNCHER_ALIAS_RESTORED = booleanPreferencesKey("internal__launcher_alias_restored")

    // App UI display language (i18n). Tag of DisplayLanguage; default "system" (Automatic) = follow device OS locale.
    val DISPLAY_LANGUAGE = stringPreferencesKey("app__display_language")

    // Keyboard settings
    val INPUT_MODE = stringPreferencesKey("keyboard__input_mode")
    val LAST_TAIGI_INPUT_MODE = stringPreferencesKey("keyboard__last_taigi_input_mode")
    val IS_HANJI_FIRST = booleanPreferencesKey("keyboard__is_translate_swapped")
    val OUTPUT_BOTH_SCRIPTS = booleanPreferencesKey("keyboard__output_both_scripts")

    // Raw value = CandidateDisplayMode.storageValue ("sideBySide" / "romanOnly" / "combined").
    val CANDIDATE_DISPLAY_MODE = stringPreferencesKey("keyboard__candidate_display_mode")
    val LITERAL_ROMAN_CANDIDATE = booleanPreferencesKey("keyboard__literal_roman_candidate")

    // Raw value = SyllableSeparator.storageValue ("hyphen" / "space" / "none").
    val SYLLABLE_SEPARATOR = stringPreferencesKey("keyboard__syllable_separator")
    val KHINSIANN_IN_HANJI = booleanPreferencesKey("keyboard__khinsiann_in_hanji")
    val HAN_LO_MIXED = booleanPreferencesKey("keyboard__han_lo_mixed")

    // Retired 2026-10-06: the No Hyphens switch, carried over by [carryOverHyphenlessRoman].
    val RETIRED_HYPHENLESS_ROMAN = booleanPreferencesKey("keyboard__hyphenless_roman")
    val KEYBOARD_LAYOUT_TYPE = stringPreferencesKey("keyboard__layout_type")
    val INPUT_MODE_BEFORE_TPS = stringPreferencesKey("keyboard__input_mode_before_tps")
    val LAYOUT_BEFORE_TPS = stringPreferencesKey("keyboard__layout_before_tps")

    // Custom layouts: the JSON list ([com.siansiansu.taigikeyboard.ime.text.layout.CustomLayout]) and
    // the selected romanization one's id ("" while a built-in layout is selected), and the selected
    // TPS one's (its own slot, so entering and leaving TPS keeps both; iOS `tpsCustomLayoutId`).
    val USER_LAYOUTS = stringPreferencesKey("keyboard__user_layouts")
    val SELECTED_CUSTOM_LAYOUT_ID = stringPreferencesKey("keyboard__selected_custom_layout_id")
    val TPS_CUSTOM_LAYOUT_ID = stringPreferencesKey("keyboard__tps_custom_layout_id")

    // Per-script layout memory ([LayoutScriptMemory]): the script the live selection belongs to
    // ("tl" / "poj"), and each script's selection while the other one is live.
    val LAYOUT_SCRIPT_OWNER = stringPreferencesKey("keyboard__layout_script_owner")
    val TL_LAYOUT_SELECTION = stringPreferencesKey("keyboard__tl_layout_selection")
    val POJ_LAYOUT_SELECTION = stringPreferencesKey("keyboard__poj_layout_selection")
    val TOOLBAR_AUTO_COLLAPSE = booleanPreferencesKey("keyboard__toolbar_auto_collapse")

    // Raw values = OneHandedMode / KeyboardToolbarAction storageValue (shared with iOS).
    val ONE_HANDED_MODE = stringPreferencesKey("keyboard__one_handed_mode")
    val KEYBOARD_TOOLBAR_ACTION = stringPreferencesKey("keyboard__toolbar_keyboard_action")

    // CROSS-PLATFORM INVARIANT — mirrors iOS SharedSettings.isSplitKeyboardEnabledKey (same key
    // string). The default differs on purpose: on here, off in iOS
    // (docs/contributing/cross-platform-alignment.md §3).
    val SPLIT_KEYBOARD_ENABLED = booleanPreferencesKey("keyboard__split_keyboard_enabled")

    // CROSS-PLATFORM INVARIANT — mirrors iOS SharedSettings.isSpaceFlickEnabledKey (OFF).
    val SPACE_FLICK_ENABLED = booleanPreferencesKey("keyboard__space_flick_enabled")
    val GOOD_TAIGI = stringPreferencesKey("keyboard__good_taigi")

    // GoodTaigi custom layouts: the JSON list ([com.siansiansu.taigikeyboard.ime.text.layout.GoodTaigiCustomLayout])
    // and the selected ones' ids, "" while the built-in grid is selected: one for Tâi-lô, one for Pe̍h-ōe-jī
    // (once GOOD_TAIGI_SCRIPTS is stored; until then both read the first) and one for TPS (iOS
    // `goodTaigiLayoutId`, `pojGoodTaigiLayoutId`, `tpsGoodTaigiLayoutId`).
    val USER_GOOD_TAIGI_LAYOUTS = stringPreferencesKey("keyboard__user_good_taigi_layouts")
    val GOOD_TAIGI_LAYOUT_ID = stringPreferencesKey("keyboard__good_taigi_layout_id")
    val POJ_GOOD_TAIGI_LAYOUT_ID = stringPreferencesKey("keyboard__poj_good_taigi_layout_id")
    val TPS_GOOD_TAIGI_LAYOUT_ID = stringPreferencesKey("keyboard__tps_good_taigi_layout_id")

    // The scripts whose layout is the GoodTaigi grid, comma-separated input modes. Absent until the first layout
    // pick after the update that split the selection (2026-12): the flag in GOOD_TAIGI then stands for all three
    // (iOS `goodTaigiScripts`).
    val GOOD_TAIGI_SCRIPTS = stringPreferencesKey("keyboard__good_taigi_scripts")

    // Set once the text typed into GoodTaigi slots has been cleared (GoodTaigiLayoutSelection.clearTypedText).
    val GOOD_TAIGI_TYPED_TEXT_CLEARED = booleanPreferencesKey("keyboard__good_taigi_typed_text_cleared")
    val GLOBE_KEY_ENABLED = booleanPreferencesKey("keyboard__globe_key_enabled")
    val SOUND_FEEDBACK_ENABLED = booleanPreferencesKey("keyboard__sound_feedback_enabled")
    val VIBRATION_FEEDBACK_ENABLED = booleanPreferencesKey("keyboard__vibration_feedback_enabled")

    // Taigi-specific keys
    val ENABLE_DOUBLE_TAP_OO = booleanPreferencesKey("taigi__enable_double_tap_oo")
    val ENABLE_DOUBLE_TAP_NN = booleanPreferencesKey("taigi__enable_double_tap_nn")
    val NASAL_MARKER_UPPERCASE = booleanPreferencesKey("taigi__nasal_marker_uppercase")
    val AUTO_CAPITALIZATION_ENABLED = booleanPreferencesKey("taigi__auto_capitalization_enabled")
    val AUTO_SPACE_ENABLED = booleanPreferencesKey("taigi__auto_space_enabled")
    val HAN_LO_AUTO_SPACE_ENABLED = booleanPreferencesKey("taigi__han_lo_auto_space_enabled")
    val HAN_LO_IN_WORD_HYPHEN_ENABLED = booleanPreferencesKey("taigi__han_lo_in_word_hyphen_enabled")
    val FONT_TYPE = stringPreferencesKey("taigi__font_type")

    // Dictionary toggles. VARIANT = Variant Characters, KHIIN = Conventional Characters,
    // LKK = LKK漢羅合用建議用字, DEV = 開發者補充辭典.
    val CUSTOM_DICT_ENABLED = booleanPreferencesKey("dictionary__custom_dict_enabled")
    val MOE_DICT_ENABLED = booleanPreferencesKey("dictionary__moe_dict_enabled")
    val NEWWORD_DICT_ENABLED = booleanPreferencesKey("dictionary__newword_dict_enabled")
    val ITAIGI_DICT_ENABLED = booleanPreferencesKey("dictionary__itaigi_dict_enabled")
    val SITBUT_DICT_ENABLED = booleanPreferencesKey("dictionary__sitbut_dict_enabled")
    val TAIHOA_DICT_ENABLED = booleanPreferencesKey("dictionary__taihoa_dict_enabled")
    val TAIJIT_DICT_ENABLED = booleanPreferencesKey("dictionary__taijit_dict_enabled")
    val KUNGGE_DICT_ENABLED = booleanPreferencesKey("dictionary__kungge_dict_enabled")
    val STTI_DICT_ENABLED = booleanPreferencesKey("dictionary__stti_dict_enabled")
    val KHPOO_DICT_ENABLED = booleanPreferencesKey("dictionary__khpoo_dict_enabled")
    val VARIANT_DICT_ENABLED = booleanPreferencesKey("dictionary__variant_enabled")
    val KHIIN_ENABLED = booleanPreferencesKey("dictionary__khiin_enabled")
    val LKK_DICT_ENABLED = booleanPreferencesKey("dictionary__lkk_dict_enabled")
    val DEV_DICT_ENABLED = booleanPreferencesKey("dictionary__dev_dict_enabled")

    // MOE subsets (accents + name appendix), nested under the MOE master; both default ON (opt-out).
    // Accent order matches config.yaml dialect_columns (= subtag bit - 1); bit layout lives in Rust dictionary_filter_bitmask.
    val KAUTIAN_ACCENT_LUKANG_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_lukang_enabled")
    val KAUTIAN_ACCENT_SANSIA_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_sansia_enabled")
    val KAUTIAN_ACCENT_TAIPAK_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_taipak_enabled")
    val KAUTIAN_ACCENT_GILAN_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_gilan_enabled")
    val KAUTIAN_ACCENT_TAINAN_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_tainan_enabled")
    val KAUTIAN_ACCENT_KAOHSIUNG_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_kaohsiung_enabled")
    val KAUTIAN_ACCENT_KINMEN_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_kinmen_enabled")
    val KAUTIAN_ACCENT_MAKUNG_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_makung_enabled")
    val KAUTIAN_ACCENT_SINTIK_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_sintik_enabled")
    val KAUTIAN_ACCENT_TAICHUNG_ENABLED = booleanPreferencesKey("dictionary__kautian_accent_taichung_enabled")
    val KAUTIAN_NAME_APPENDIX_ENABLED = booleanPreferencesKey("dictionary__kautian_name_appendix_enabled")
    val KAUTIAN_ALT_READING_ENABLED = booleanPreferencesKey("dictionary__kautian_alt_reading_enabled")

    // TPS settings
    val TPS_OR_MAPS_TO_ER = booleanPreferencesKey("tps__or_maps_to_er")

    // Retired: the pre-theme global appearance, written by the appearance screen the theme editor
    // replaced. [LegacyAppearance.retire] carries a customized one into a user theme, then removes them.
    val KEY_HEIGHT_SCALE = floatPreferencesKey("appearance__key_height_scale")
    val KEY_FONT_SIZE_SCALE = floatPreferencesKey("appearance__key_font_size_scale")
    val CANDIDATE_TEXT_SIZE_SCALE = floatPreferencesKey("appearance__candidate_text_size_scale")
    val KEY_CORNER_RADIUS = floatPreferencesKey("appearance__key_corner_radius")
    val KEY_BORDER_WIDTH = floatPreferencesKey("appearance__key_border_width")
    val COLOR_SETTINGS = stringPreferencesKey("appearance__color_settings")

    // Theme settings (v3.6.2)
    val SELECTED_THEME_ID = stringPreferencesKey("appearance__selected_theme_id")
    val USER_THEMES = stringPreferencesKey("appearance__user_themes")
}
