//! The settings the composing key path reads — `SettingsDocument::
//! engine_settings`, `ComposingKeyBindings::from_document`, the intent
//! executor and the auto-space policy — and nothing else. Windows and Linux
//! read the whole `settings.json`; a shell that pushes a snapshot instead
//! (macOS, `macos/crates/taigi-macos-ffi`) pushes exactly these, so a new
//! key-path read adds its key here.

use super::choices::SettingChoice;
use super::dictionary_sources::{KAUTIAN_SUBCOLLECTIONS, MOE_OTHERS, OTHERS, SUPPLEMENTS};
use super::{keys, SettingsKey};
use crate::keys::ComposingAction;

/// One key-path setting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyPathSetting {
    Switch(SettingsKey<bool>),
    Integer(SettingsKey<i64>),
    /// A string: a choice, stored as its persisted spelling, or a composing
    /// chord field, which has no stored default — absent is what the field
    /// ships with, `""` a cleared field.
    Text {
        name: String,
        default: Option<&'static str>,
    },
}

impl KeyPathSetting {
    fn choice<T: SettingChoice>(key: SettingsKey<T>) -> Self {
        Self::Text {
            name: key.name.to_owned(),
            default: Some(key.default.raw()),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Switch(key) => key.name,
            Self::Integer(key) => key.name,
            Self::Text { name, .. } => name,
        }
    }
}

/// Every key-path setting: the four choices, the switches (the General
/// pane's, the custom dictionary's, every dictionary source), one chord
/// per field of every composing action.
pub fn key_path_settings() -> Vec<KeyPathSetting> {
    let switches = [
        keys::IS_HANJI_FIRST,
        keys::OUTPUT_BOTH_SCRIPTS,
        keys::IS_AUTO_SPACE_ENABLED,
        keys::IS_HAN_LO_AUTO_SPACE_ENABLED,
        keys::IS_HAN_LO_IN_WORD_HYPHEN_ENABLED,
        keys::IS_CANDIDATE_WINDOW_ENABLED,
        keys::IS_LITERAL_ROMAN_CANDIDATE_ENABLED,
        keys::IS_NASAL_MARKER_UPPERCASE_ENABLED,
        keys::IS_KHINSIANN_IN_HANJI_ENABLED,
        keys::IS_HAN_LO_MIXED_ENABLED,
        keys::IS_C_AFFRICATE_ENABLED,
        keys::IS_F_HYPHEN_ENABLED,
        keys::IS_TPS_AUTO_CORRECT_ENABLED,
        keys::IS_TPS_AC_PALATALIZATION_ENABLED,
        keys::IS_TPS_AC_STOP_P_ENABLED,
        keys::IS_TPS_AC_STOP_T_ENABLED,
        keys::IS_TPS_AC_STOP_K_ENABLED,
        keys::IS_TPS_AC_STOP_H_ENABLED,
        keys::IS_TPS_AC_NASAL_M_ENABLED,
        keys::IS_TPS_AC_NASAL_N_ENABLED,
        keys::IS_TPS_AC_NASAL_NG_ENABLED,
        keys::IS_TPS_AC_NASAL_SYLLABIC_NG_ENABLED,
        keys::IS_TPS_AC_SYLLABIC_M_AFTER_INITIAL_ENABLED,
        keys::IS_TPS_AC_SYLLABIC_N_AFTER_INITIAL_ENABLED,
        keys::IS_TPS_AC_SYLLABIC_NG_AFTER_INITIAL_ENABLED,
        keys::IS_TPS_AC_SYLLABIC_M_BEFORE_TONE_ENABLED,
        keys::IS_TPS_AC_SYLLABIC_NG_BEFORE_TONE_ENABLED,
        keys::IS_TPS_AC_NASALIZED_DIPHTHONG_ENABLED,
        keys::IS_TPS_AC_TONE_EIGHT_DOT_ENABLED,
        keys::IS_TPS_MANUAL_CONVERSION_ENABLED,
        keys::IS_TPS_MANUAL_CONVERSION_INN_VARIANT_ENABLED,
        keys::IS_TPS_DIRECT_CANDIDATE_WINDOW_ENABLED,
        keys::IS_CUSTOM_DICT_ENABLED,
        keys::IS_KAUTIAN_ENABLED,
        // Whether a typed romanization key flashes its cap.
        keys::TPS_KEYBOARD_SHOWN,
        keys::LEARNING_PAUSED,
    ]
    .into_iter()
    .chain(
        KAUTIAN_SUBCOLLECTIONS
            .iter()
            .chain(&MOE_OTHERS)
            .chain(&OTHERS)
            .chain(&SUPPLEMENTS)
            .map(|(key, _)| *key),
    )
    .map(KeyPathSetting::Switch);
    let chords = ComposingAction::all_fields().map(|(action, field)| KeyPathSetting::Text {
        name: action.settings_key_name(field),
        default: None,
    });
    [
        KeyPathSetting::choice(keys::INPUT_MODE),
        KeyPathSetting::choice(keys::TONE_INPUT_SCHEME),
        KeyPathSetting::choice(keys::CANDIDATE_DISPLAY_MODE),
        KeyPathSetting::choice(keys::SYLLABLE_SEPARATOR),
        KeyPathSetting::choice(keys::NASAL_MARKER_CASE_MODE),
        KeyPathSetting::Integer(keys::LEARNING_PAUSED_UNTIL_MS),
    ]
    .into_iter()
    .chain(switches)
    .chain(chords)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The General pane's keys, the dictionary sources, the display mode,
    /// the custom dictionary switch, one row per composing action — each
    /// once. Not the romanization TPS returns to: only a mode switch reads
    /// it, never a key. Nor the mini keyboard's placement or the Telex guide,
    /// which no key reads. Nor the keyboard layout: the Windows key translation reads it
    /// before a key reaches the shared path, and macOS sets it on IMK, not in
    /// a snapshot. Nor `tpsSwapBopomofoKeysEnabled` and its per-rule toggles:
    /// only Web exposes them, and Web hands the core its whole settings
    /// document, not this snapshot.
    #[test]
    fn the_key_path_settings_are_the_ones_the_key_path_reads() {
        let mut expected: Vec<String> = keys::GENERAL_KEYS
            .iter()
            .filter(|name| {
                **name != keys::LAST_ROMANIZATION_MODE.name
                    && **name != keys::MINI_KEYBOARD_X.name
                    && **name != keys::MINI_KEYBOARD_Y.name
                    && **name != keys::MINI_KEYBOARD_SCALE.name
                    && **name != keys::TELEX_GUIDE_SHOWN.name
                    && **name != keys::KEYBOARD_LAYOUT.name
                    && **name != keys::IS_TPS_SWAP_BOPOMOFO_KEYS_ENABLED.name
                    && **name != keys::IS_TPS_SWAP_BOPOMOFO_B_ENABLED.name
                    && **name != keys::IS_TPS_SWAP_BOPOMOFO_G_ENABLED.name
                    && **name != keys::IS_TPS_SWAP_BOPOMOFO_DZ_ENABLED.name
                    && **name != keys::IS_TPS_SWAP_BOPOMOFO_J_ENABLED.name
                    && **name != keys::IS_TPS_SWAP_BOPOMOFO_AM_ENABLED.name
                    && **name != keys::IS_TPS_SWAP_BOPOMOFO_OM_ENABLED.name
                    && **name != keys::IS_TPS_SWAP_BOPOMOFO_NG_ENABLED.name
            })
            .chain(&keys::DICTIONARY_SOURCE_KEYS)
            .chain(&[
                keys::CANDIDATE_DISPLAY_MODE.name,
                keys::IS_CUSTOM_DICT_ENABLED.name,
                // Temporary runtime state read by the key path; not in GENERAL_KEYS.
                keys::LEARNING_PAUSED.name,
                keys::LEARNING_PAUSED_UNTIL_MS.name,
            ])
            .map(|name| (*name).to_owned())
            .chain(
                ComposingAction::all_fields()
                    .map(|(action, field)| action.settings_key_name(field)),
            )
            .collect();
        let mut names: Vec<String> = key_path_settings()
            .iter()
            .map(|setting| setting.name().to_owned())
            .collect();
        expected.sort();
        names.sort();
        assert_eq!(names, expected);
    }
}
