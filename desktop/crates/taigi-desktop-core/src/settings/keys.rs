//! Every persisted settings key in one place, with the value a fresh install
//! reads when the key is absent. macOS keeps a Swift twin: `SettingsStore.Keys`
//! (`macos/Sources/TaigiInputMethodCore/Settings/SettingsStore.swift`).
//!
//! Key spellings are macOS's (which are iOS's) so `settings.json` speaks the
//! same vocabulary — with three NAMED divergences, all intentional:
//!
//! - `updateNextCheckMs` replaces macOS's `updateNextCheckDate`: JSON has no
//!   date type, so the desktop key says its unit (Unix milliseconds).
//! - `hasOfferedUpdateNotifications` is absent: a Windows toast needs no
//!   permission, so there is no one-time offer to remember.
//! - `toneInputScheme` and the `composingShortcut.<action>` rows arrive
//!   with the key contract (`crate::keys`), whose types they are keyed on.
//!
//! Defaults for engine-facing keys are NOT literals here: they are read from
//! `EngineSettings::DEFAULT`, the domain model's own statement of what a
//! fresh install types with, so the cross-platform alignment has one home.

use super::choices::{
    AppearanceMode, CandidateColorTheme, CandidateColors, CandidateFontChoice, CandidateLayout,
    CandidateSizeChoice, CandidateSwatch, KeyboardLayout, SettingChoice, SettingsPane,
};
use super::document::{SettingsDocument, SettingsKey};
use super::engine_settings::{
    CandidateDisplayMode, DictionarySourceToggles, EngineSettings, InputMode, NasalMarkerCaseMode,
    Romanization, SyllableSeparator,
};
use crate::engine::user_data::{LearningRecordKind, LearningRecordOrder};
use crate::strings::DisplayLanguage;

const ENGINE_DEFAULTS: EngineSettings = EngineSettings::DEFAULT;

pub const INPUT_MODE: SettingsKey<InputMode> =
    SettingsKey::new("inputMode", ENGINE_DEFAULTS.input_mode);
/// The romanization TPS was entered from — where Switch TPS returns and
/// what Switch Romanization leaves TPS away from (desktop TPS roadmap D5).
/// Written by `SettingsDocument::switch_input_mode` when a romanization is
/// left for TPS, and by `SettingsDocument::set_romanization` while in TPS.
/// Desktop-only: mobile has no TPS chord.
pub const LAST_ROMANIZATION_MODE: SettingsKey<Romanization> =
    SettingsKey::new("lastRomanizationMode", Romanization::Tl);
/// Whether the on-screen mini keyboard is up (desktop TPS roadmap D6),
/// whatever the input mode: flipped by Show Mini Keyboard. Read across host
/// processes; macOS keeps a Swift twin (`SettingsStore.swift`). The spelling
/// dates from when the panel was TPS's alone.
pub const TPS_KEYBOARD_SHOWN: SettingsKey<bool> = SettingsKey::new("tpsKeyboardShown", false);
/// Where the user dragged the mini keyboard and how large they made it
/// (`keys::MiniKeyboardPlacement`): shares of the free room in
/// ten-thousandths, negative until it is moved, and the scale in percent.
pub const MINI_KEYBOARD_X: SettingsKey<i64> = SettingsKey::new("miniKeyboardX", -1);
pub const MINI_KEYBOARD_Y: SettingsKey<i64> = SettingsKey::new("miniKeyboardY", -1);
pub const MINI_KEYBOARD_SCALE: SettingsKey<i64> = SettingsKey::new("miniKeyboardScale", 100);
/// Whether the Telex guide is up while a romanization is typed (#684):
/// flipped by the guide's shortcut, kept across mode switches so the guide
/// comes back when TPS is left. macOS keeps a Swift twin
/// (`SettingsStore.swift`).
pub const TELEX_GUIDE_SHOWN: SettingsKey<bool> = SettingsKey::new("telexGuideShown", false);
pub const IS_HANJI_FIRST: SettingsKey<bool> =
    SettingsKey::new("isTranslateSwapped", ENGINE_DEFAULTS.is_hanji_first);
/// Annotate in Brackets: a candidate commit writes `Hanji (romanization)` or
/// `romanization (Hanji)`. Same spelling and default (off) as mobile; the
/// derived value lives in `SettingsDocument::engine_settings`. Returned
/// 2026-11-21 (bracket-annotation roadmap Phase 3) after a 2026-09-30
/// retirement, so a hand-edited `true` left in `settings.json` takes effect.
pub const OUTPUT_BOTH_SCRIPTS: SettingsKey<bool> = SettingsKey::new("outputBothScripts", false);
/// What a candidate cell shows. Same key and raw strings on every platform
/// (`SharedSettings.swift` `candidateDisplayMode`). The swap toggle above
/// keeps its own storage while this is `romanOnly`; the derived value lives
/// in `SettingsDocument::engine_settings`.
pub const CANDIDATE_DISPLAY_MODE: SettingsKey<CandidateDisplayMode> = SettingsKey::new(
    "candidateDisplayMode",
    ENGINE_DEFAULTS.candidate_display_mode,
);
pub const IS_LITERAL_ROMAN_CANDIDATE_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "literalRomanCandidateEnabled",
    ENGINE_DEFAULTS.is_literal_roman_candidate_enabled,
);
pub const SYLLABLE_SEPARATOR: SettingsKey<SyllableSeparator> =
    SettingsKey::new("syllableSeparator", ENGINE_DEFAULTS.syllable_separator);
/// RETIRED 2026-10-06: the No Hyphens switch, replaced by `SYLLABLE_SEPARATOR`.
/// `SettingsDocument::from_json` carries a stored `true` over as `none`, then
/// drops the key. macOS twin: `RetiredSettingsCleanup.swift`.
pub(crate) const RETIRED_HYPHENLESS_ROMAN_ENABLED: &str = "hyphenlessRomanEnabled";
/// Legacy two-state POJ nasal-marker switch. Kept for backward compatibility
/// with Windows/Linux UIs and upgrading pre-three-state documents; read by
/// `SettingsDocument::engine_settings` when `NASAL_MARKER_CASE_MODE` is absent.
pub const IS_NASAL_MARKER_UPPERCASE_ENABLED: SettingsKey<bool> =
    SettingsKey::new("nasalMarkerUppercaseEnabled", true);
/// Three-state POJ nasal-marker casing mode (`behavioral-invariants.md` §53).
/// macOS keeps a Swift twin: `SettingsStore.swift` `nasalMarkerCaseMode`.
pub const NASAL_MARKER_CASE_MODE: SettingsKey<NasalMarkerCaseMode> = SettingsKey::new(
    "nasalMarkerCaseMode",
    ENGINE_DEFAULTS.nasal_marker_case_mode,
);
pub const IS_KHINSIANN_IN_HANJI_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "khinsiannInHanjiEnabled",
    ENGINE_DEFAULTS.is_khinsiann_in_hanji_enabled,
);
/// Hàn-Lô lām (`EngineSettings::is_han_lo_mixed_enabled`). macOS keeps a
/// Swift twin: `SettingsStore.swift` `isHanLoMixedEnabled`.
pub const IS_HAN_LO_MIXED_ENABLED: SettingsKey<bool> =
    SettingsKey::new("hanLoMixedEnabled", ENGINE_DEFAULTS.is_han_lo_mixed_enabled);
/// Type ts / ch with c (`EngineSettings::is_c_affricate_enabled`). Desktop-only
/// like `toneInputScheme`, and independent of it. macOS keeps a Swift twin:
/// `SettingsStore.swift` `isCAffricateEnabled`.
pub const IS_C_AFFRICATE_ENABLED: SettingsKey<bool> =
    SettingsKey::new("cAffricateEnabled", ENGINE_DEFAULTS.is_c_affricate_enabled);
/// Type - with f (`EngineSettings::is_f_hyphen_enabled`). Desktop-only like
/// `toneInputScheme`, and independent of it. macOS keeps a Swift twin:
/// `SettingsStore.swift` `isFHyphenEnabled`.
pub const IS_F_HYPHEN_ENABLED: SettingsKey<bool> =
    SettingsKey::new("fHyphenEnabled", ENGINE_DEFAULTS.is_f_hyphen_enabled);
/// TPS keystroke auto-correct (`EngineSettings::is_tps_auto_correct_enabled`).
/// Defaults ON. macOS keeps a Swift twin: `SettingsStore.swift`
/// `isTpsAutoCorrectEnabled`.
pub const IS_TPS_AUTO_CORRECT_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectEnabled",
    ENGINE_DEFAULTS.is_tps_auto_correct_enabled,
);
/// Per-rule TPS keystroke auto-correct toggles (`EngineSettings::tps_auto_correct_rules`).
/// All default ON. macOS keeps Swift twins in `SettingsStore.Keys`.
const TPS_RULES: super::engine_settings::TpsAutoCorrectRules =
    ENGINE_DEFAULTS.tps_auto_correct_rules;
pub const IS_TPS_AC_PALATALIZATION_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectPalatalizationEnabled",
    TPS_RULES.palatalization,
);
pub const IS_TPS_AC_STOP_P_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsAutoCorrectStopPEnabled", TPS_RULES.stop_p);
pub const IS_TPS_AC_STOP_T_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsAutoCorrectStopTEnabled", TPS_RULES.stop_t);
pub const IS_TPS_AC_STOP_K_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsAutoCorrectStopKEnabled", TPS_RULES.stop_k);
pub const IS_TPS_AC_STOP_H_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsAutoCorrectStopHEnabled", TPS_RULES.stop_h);
pub const IS_TPS_AC_NASAL_M_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsAutoCorrectNasalMEnabled", TPS_RULES.nasal_m);
pub const IS_TPS_AC_NASAL_N_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsAutoCorrectNasalNEnabled", TPS_RULES.nasal_n);
pub const IS_TPS_AC_NASAL_NG_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsAutoCorrectNasalNgEnabled", TPS_RULES.nasal_ng);
pub const IS_TPS_AC_NASAL_SYLLABIC_NG_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectNasalSyllabicNgEnabled",
    TPS_RULES.nasal_syllabic_ng,
);
pub const IS_TPS_AC_SYLLABIC_M_AFTER_INITIAL_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectSyllabicMAfterInitialEnabled",
    TPS_RULES.syllabic_m_after_initial,
);
pub const IS_TPS_AC_SYLLABIC_N_AFTER_INITIAL_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectSyllabicNAfterInitialEnabled",
    TPS_RULES.syllabic_n_after_initial,
);
pub const IS_TPS_AC_SYLLABIC_NG_AFTER_INITIAL_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectSyllabicNgAfterInitialEnabled",
    TPS_RULES.syllabic_ng_after_initial,
);
pub const IS_TPS_AC_SYLLABIC_M_BEFORE_TONE_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectSyllabicMBeforeToneEnabled",
    TPS_RULES.syllabic_m_before_tone,
);
pub const IS_TPS_AC_SYLLABIC_NG_BEFORE_TONE_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectSyllabicNgBeforeToneEnabled",
    TPS_RULES.syllabic_ng_before_tone,
);
pub const IS_TPS_AC_NASALIZED_DIPHTHONG_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectNasalizedDiphthongEnabled",
    TPS_RULES.nasalized_diphthong,
);
pub const IS_TPS_AC_TONE_EIGHT_DOT_ENABLED: SettingsKey<bool> = SettingsKey::new(
    "tpsAutoCorrectToneEightDotEnabled",
    TPS_RULES.tone_eight_dot,
);
/// Manual TPS glyph conversion via Shift tap while composing in the TPS buffer.
/// Defaults ON (`true`) on Web.
pub const IS_TPS_MANUAL_CONVERSION_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsManualConversionEnabled", true);
// Pinned at compile time so a silent flip to OFF is loud.
const _: () = assert!(IS_TPS_MANUAL_CONVERSION_ENABLED.default);
/// Whether manual TPS conversion cycles `ㄧ` through `ㆳ` (`ㄧ → ㆪ → ㆳ → ㄧ`)
/// instead of `ㄧ ↔ ㆪ`. Child of `IS_TPS_MANUAL_CONVERSION_ENABLED`; defaults
/// OFF (`false`).
pub const IS_TPS_MANUAL_CONVERSION_INN_VARIANT_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsManualConversionInnVariantEnabled", false);
// Pinned at compile time so a silent flip to ON is loud.
const _: () = assert!(!IS_TPS_MANUAL_CONVERSION_INN_VARIANT_ENABLED.default);
/// TPS direct candidate window mode: shows the candidate window immediately
/// while typing TPS glyphs, picks candidates with Shift+ASZXCQWFV (and Numpad
/// 1–9), and moves the caret with the platform caret chord (Option/Ctrl+Arrows).
/// Defaults OFF (`false`); requires `IS_CANDIDATE_WINDOW_ENABLED` to be ON.
pub const IS_TPS_DIRECT_CANDIDATE_WINDOW_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsDirectCandidateWindowEnabled", false);
// Pinned at compile time so a silent flip to ON is loud.
const _: () = assert!(!IS_TPS_DIRECT_CANDIDATE_WINDOW_ENABLED.default);
/// Standalone `ㆠㆣㆡㆢㆰㆱ` keys and unified `ㄫㆭㄥ` under TPS.
/// Defaults OFF (`false`); Web only for now.
pub const IS_TPS_SWAP_BOPOMOFO_KEYS_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsSwapBopomofoKeysEnabled", false);
// Pinned at compile time so a silent flip to ON is loud.
const _: () = assert!(!IS_TPS_SWAP_BOPOMOFO_KEYS_ENABLED.default);
/// Per-key toggles under `IS_TPS_SWAP_BOPOMOFO_KEYS_ENABLED` (all default ON).
pub const IS_TPS_SWAP_BOPOMOFO_B_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsSwapBopomofoBEnabled", true);
pub const IS_TPS_SWAP_BOPOMOFO_G_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsSwapBopomofoGEnabled", true);
pub const IS_TPS_SWAP_BOPOMOFO_DZ_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsSwapBopomofoDzEnabled", true);
pub const IS_TPS_SWAP_BOPOMOFO_J_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsSwapBopomofoJEnabled", true);
pub const IS_TPS_SWAP_BOPOMOFO_AM_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsSwapBopomofoAmEnabled", true);
pub const IS_TPS_SWAP_BOPOMOFO_OM_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsSwapBopomofoOmEnabled", true);
pub const IS_TPS_SWAP_BOPOMOFO_NG_ENABLED: SettingsKey<bool> =
    SettingsKey::new("tpsSwapBopomofoNgEnabled", true);
// RETIRED 2026-09-30: `frequencyRecordingEnabled`. No platform has a UI for it
// and the engine counts every pick now. A hand-edited `false` in an existing
// `settings.json` is inert; spelling reserved.
//
// RETIRED 2026-09-25: `associationRecordingEnabled`. The engine dropped
// `AppConfig.is_association_recording_enabled` — association recording is
// always on. No desktop UI ever wrote the key, but a hand-edited `false` may
// still sit in an existing `settings.json` (kept as an unknown key, now
// inert), so the spelling is permanently reserved: a future feature must use a
// NEW key rather than inherit that value.
pub const IS_CUSTOM_DICT_ENABLED: SettingsKey<bool> =
    SettingsKey::new("customDictEnabled", ENGINE_DEFAULTS.is_custom_dict_enabled);

/// Auto-insert a trailing space after committing a word. Platform-side on
/// every platform — the engine never reads it. The key spelling is iOS's, and
/// so is the default: OFF on every platform (USER 2026-09-02; the desktop ran
/// ON from 2026-08-23), so a settings transfer must carry only explicitly
/// stored values.
pub const IS_AUTO_SPACE_ENABLED: SettingsKey<bool> = SettingsKey::new("autoSpaceEnabled", false);
// Pinned at compile time so a silent flip back to ON is loud.
const _: () = assert!(!IS_AUTO_SPACE_ENABLED.default);

/// Han-Lo Auto-Space (child of `IS_AUTO_SPACE_ENABLED`, roadmap D1/D4):
/// automatically inserts a space at Hanji–romanization boundaries. Ships OFF;
/// masked off under TPS or when Romanization Auto-Space is off.
pub const IS_HAN_LO_AUTO_SPACE_ENABLED: SettingsKey<bool> =
    SettingsKey::new("hanLoAutoSpaceEnabled", false);
const _: () = assert!(!IS_HAN_LO_AUTO_SPACE_ENABLED.default);

/// Han-Lo In-Word Hyphen (child of `IS_HAN_LO_AUTO_SPACE_ENABLED`, roadmap
/// D1/D4/D7): joins in-word Hanji–romanization boundaries using Syllable
/// Separator. Ships OFF; masked off under TPS or when either parent is off.
pub const IS_HAN_LO_IN_WORD_HYPHEN_ENABLED: SettingsKey<bool> =
    SettingsKey::new("hanLoInWordHyphenEnabled", false);
const _: () = assert!(!IS_HAN_LO_IN_WORD_HYPHEN_ENABLED.default);

// RETIRED 2026-09-05 (USER): `shiftTogglesEnglishEnabled`. The Shift tap now
// switches Chinese/English unconditionally — the General pane is a 1:1 mirror of the Mac's,
// which has no such row, and the tray icon plus the mode flash already say
// which mode is on. The spelling is permanently reserved: a stored `false`
// still sits in existing `settings.json` files (Windows has no retired-key
// sweep), so a future configurable feature must use a NEW key rather than
// inherit those values.

// Dictionary sources. Spellings are iOS's verbatim (`SharedSettings.swift`'s source keys)
// — including `khiin`, the one key with no `Enabled` suffix. The constant name
// is the engine's vocabulary, the string the settings vocabulary.
const SOURCES: DictionarySourceToggles = ENGINE_DEFAULTS.dictionary_sources;
pub const IS_KAUTIAN_ENABLED: SettingsKey<bool> =
    SettingsKey::new("moeDictEnabled", SOURCES.kautian);
pub const IS_TAIGITV_ENABLED: SettingsKey<bool> =
    SettingsKey::new("newwordDictEnabled", SOURCES.taigitv);
pub const IS_ITAIGI_ENABLED: SettingsKey<bool> =
    SettingsKey::new("iTaigiDictEnabled", SOURCES.itaigi);
pub(crate) const IS_SITBUT_ENABLED: SettingsKey<bool> =
    SettingsKey::new("taiwanPlantDictEnabled", SOURCES.sitbut);
pub(crate) const IS_TAIHOA_ENABLED: SettingsKey<bool> =
    SettingsKey::new("taiHuaDictEnabled", SOURCES.taihoa);
pub(crate) const IS_TAIJIT_ENABLED: SettingsKey<bool> =
    SettingsKey::new("taiwanJapanDictEnabled", SOURCES.taijit);
pub(crate) const IS_KUNGGE_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kunggeDictEnabled", SOURCES.kungge);
pub(crate) const IS_STTI_ENABLED: SettingsKey<bool> =
    SettingsKey::new("sttiDictEnabled", SOURCES.stti);
pub(crate) const IS_KHPOO_ENABLED: SettingsKey<bool> =
    SettingsKey::new("khpooDictEnabled", SOURCES.khpoo);
pub(crate) const IS_VARIANT_ENABLED: SettingsKey<bool> =
    SettingsKey::new("variantEnabled", SOURCES.variant);
pub const IS_KHIIN_ENABLED: SettingsKey<bool> = SettingsKey::new("khiin", SOURCES.khiin);
pub const IS_LKK_ENABLED: SettingsKey<bool> = SettingsKey::new("lkkDictEnabled", SOURCES.lkk);
pub(crate) const IS_DEV_ENABLED: SettingsKey<bool> =
    SettingsKey::new("devDictEnabled", SOURCES.dev);

/// Kautian subcollections (`SharedSettings.swift`'s `kautian*Enabled` keys), all default on.
const SUBCOLL: super::engine_settings::KautianSubcollections = SOURCES.kautian_subcollections;
pub(crate) const IS_KAUTIAN_ACCENT_LUKANG_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentLukangEnabled", SUBCOLL.accent_lukang);
pub(crate) const IS_KAUTIAN_ACCENT_SANSIA_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentSansiaEnabled", SUBCOLL.accent_sansia);
pub(crate) const IS_KAUTIAN_ACCENT_TAIPAK_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentTaipakEnabled", SUBCOLL.accent_taipak);
pub(crate) const IS_KAUTIAN_ACCENT_GILAN_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentGilanEnabled", SUBCOLL.accent_gilan);
pub(crate) const IS_KAUTIAN_ACCENT_TAINAN_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentTainanEnabled", SUBCOLL.accent_tainan);
pub(crate) const IS_KAUTIAN_ACCENT_KAOHSIUNG_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentKaohsiungEnabled", SUBCOLL.accent_kaohsiung);
pub(crate) const IS_KAUTIAN_ACCENT_KINMEN_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentKinmenEnabled", SUBCOLL.accent_kinmen);
pub(crate) const IS_KAUTIAN_ACCENT_MAKUNG_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentMakungEnabled", SUBCOLL.accent_makung);
pub(crate) const IS_KAUTIAN_ACCENT_SINTIK_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentSintikEnabled", SUBCOLL.accent_sintik);
pub(crate) const IS_KAUTIAN_ACCENT_TAICHUNG_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAccentTaichungEnabled", SUBCOLL.accent_taichung);
pub(crate) const IS_KAUTIAN_NAME_APPENDIX_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianNameAppendixEnabled", SUBCOLL.name_appendix);
pub(crate) const IS_KAUTIAN_ALT_READING_ENABLED: SettingsKey<bool> =
    SettingsKey::new("kautianAltReadingEnabled", SUBCOLL.alt_reading);

/// The app UI display language, as a `DisplayLanguage` tag. The roster owns
/// the default: the composing engine never reads which language the UI is in.
pub const DISPLAY_LANGUAGE: SettingsKey<&'static str> =
    SettingsKey::new("displayLanguage", DisplayLanguage::DEFAULT_TAG);

/// Update-check bookkeeping. NAMED DIVERGENCE from macOS's
/// `updateNextCheckDate` (`SettingsStore.swift`): Unix milliseconds, because
/// JSON has no date type and the key should say its unit. Absent = distant
/// past = check now.
pub const UPDATE_NEXT_CHECK_MS: SettingsKey<i64> = SettingsKey::new("updateNextCheckMs", 0);
/// Which version was already announced — announced once, never repeated.
pub const UPDATE_LAST_NOTIFIED_VERSION: SettingsKey<&'static str> =
    SettingsKey::new("updateLastNotifiedVersion", "");
/// The pending update, stored as the manifest's own wire JSON: version and
/// download page are one fact, and two keys could be read torn.
pub const UPDATE_PENDING_MANIFEST: SettingsKey<&'static str> =
    SettingsKey::new("updatePendingManifest", "");

/// The symbol picker's last picks, most recent first (`symbols::RecentSymbols`).
/// Bookkeeping the picker writes on every pick, like the update keys above:
/// not a choice, so no reset touches it. macOS stores it in `UserDefaults`
/// and asks the core to read and note it (`taigi-macos-ffi` `key_rules.rs`).
pub const RECENT_SYMBOLS: SettingsKey<&'static [&'static str]> =
    SettingsKey::new("recentSymbols", &[]);

/// The settings-window pane the sidebar reopens on.
pub const SELECTED_SETTINGS_PANE: SettingsKey<SettingsPane> =
    SettingsKey::new("selectedSettingsPane", SettingsPane::General);

/// The Learning Records page's kind and order pickers, kept like the pane
/// above so the page reopens on the last pick (#773). Not reset by any
/// pane's reset. macOS keeps Swift twins: `SettingsStore.swift`
/// `learningRecordsKind` / `learningRecordsOrder`.
pub const LEARNING_RECORDS_KIND: SettingsKey<LearningRecordKind> =
    SettingsKey::new("learningRecordsKind", LearningRecordKind::DEFAULT);
pub const LEARNING_RECORDS_ORDER: SettingsKey<LearningRecordOrder> =
    SettingsKey::new("learningRecordsOrder", LearningRecordOrder::DEFAULT);

/// Pause adaptive learning until this Unix epoch timestamp in milliseconds
/// (#1357). Absent, `<= now_ms`, or farther ahead than 30 minutes means no
/// timed pause is active (learning may still be paused manually via
/// `LEARNING_PAUSED`). Temporary runtime
/// state — not in `GENERAL_KEYS` (same as `UPDATE_NEXT_CHECK_MS` and
/// `RECENT_SYMBOLS`). Do not reuse retired `associationRecordingEnabled` or
/// `frequencyRecordingEnabled`.
/// macOS keeps a Swift twin: `SettingsStore.swift` `learningPausedUntilMs`.
pub const LEARNING_PAUSED_UNTIL_MS: SettingsKey<i64> = SettingsKey::new("learningPausedUntilMs", 0);

/// Manual indefinite adaptive-learning pause (#1357). When `true`,
/// learning writes stay paused until the user switches back to Off.
/// Not in `GENERAL_KEYS`. Do not reuse retired
/// `associationRecordingEnabled` or `frequencyRecordingEnabled`.
/// macOS keeps a Swift twin: `SettingsStore.swift` `isLearningPaused`.
pub const LEARNING_PAUSED: SettingsKey<bool> = SettingsKey::new("learningPaused", false);

/// Presentation choices the candidate window and settings window read.
/// Spellings are iOS's where a matching iOS setting exists (`fontType`), the
/// desktop's own otherwise — the same as the macOS Swift twin's
/// (`SettingsStore.Keys`, `SettingsStore.swift`).
pub const CANDIDATE_LAYOUT: SettingsKey<CandidateLayout> =
    SettingsKey::new("candidateLayout", CandidateLayout::Vertical);
pub const APPEARANCE_MODE: SettingsKey<AppearanceMode> =
    SettingsKey::new("candidateAppearanceMode", AppearanceMode::Auto);
/// The candidate window's one size knob. The stored name keeps the spelling
/// from when it sized the text alone, so a size chosen then carries over
/// (`CandidateSizeChoice::from_raw`).
pub const CANDIDATE_SIZE: SettingsKey<CandidateSizeChoice> =
    SettingsKey::new("candidateTextSize", CandidateSizeChoice::Standard);
/// The Linux candidate window's primary size, in px. That is the leading
/// line of a paired cell, and a one-script cell whose script is the mode's
/// leading script (Hanji mode or romanization mode). The stored name stays
/// `hanjiFontSize`, so a size chosen when the row was the Hanji size remains
/// the primary size. Windows sizes both scripts from `candidateTextSize`.
/// macOS reads this key and `romanFontSize` (in points, with its own default
/// and range — `SettingsStore.Keys.primaryFontSize`) and carries a stored
/// `candidateTextSize` over to those two at launch (`RetiredSettingsCleanup`).
/// Clamped to `CANDIDATE_FONT_PX_RANGE`.
pub const HANJI_FONT_SIZE: SettingsKey<i64> = SettingsKey::new("hanjiFontSize", 16);
/// The Linux candidate window's secondary size, in px: the other line of a
/// paired cell, and a one-script cell in the mode's other script. The stored
/// name stays `romanFontSize`. Same range and reset as the primary size.
pub const ROMAN_FONT_SIZE: SettingsKey<i64> = SettingsKey::new("romanFontSize", 16);
/// What a Hanji or romanization size is allowed to be. The settings row
/// stops at the ends; a hand-edited value is clamped to the same range.
pub const CANDIDATE_FONT_PX_RANGE: std::ops::RangeInclusive<i64> = 12..=48;
/// The Linux candidate window's Hanji typeface, a fontconfig family name.
/// Empty is the system sans — the same default as `fontType` = system on
/// macOS and Windows. Neither reads this key: Windows keeps one `fontType`,
/// and macOS keeps `fontType` for Hanji and `romanFontType` (with its three
/// companion keys) for the romanization — a typeface table selection, not a
/// family name (`SettingsStore.Keys.romanFontType`).
pub const HANJI_FONT_FAMILY: SettingsKey<&'static str> = SettingsKey::new("hanjiFontFamily", "");
/// The Linux candidate window's romanization typeface. Empty is the system sans,
/// the same default as the Hanji row.
pub const ROMAN_FONT_FAMILY: SettingsKey<&'static str> = SettingsKey::new("romanFontFamily", "");
/// Corner radius of the Linux candidate window, in px. `0` is square. macOS
/// reads it too; absent there is the native radius.
pub const CANDIDATE_CORNER_RADIUS: SettingsKey<i64> = SettingsKey::new("candidateCornerRadius", 8);
/// The air around the Linux candidate window's text, in px (macOS: a cell's
/// side padding in points, absent following the text size). It is the window
/// pad; the cell pad, the gap, the line gap and the stacked-script gap stay
/// in the same ratio (`taigikeyboard-popup` `pads`). A new spelling:
/// `candidateWindowSize` is retired and must not be reused.
pub const CANDIDATE_WINDOW_PADDING: SettingsKey<i64> =
    SettingsKey::new("candidateWindowPadding", 4);
/// How full the Linux candidate window's highlight is, 0–100 (macOS reads it
/// too; absent there is the native highlight). `0` is the
/// cell. `100` meets the window's outer edge, so no pad shows around the
/// highlighted candidate. A new spelling: `candidateWindowSize` stays retired.
pub const CANDIDATE_HIGHLIGHT_FILL: SettingsKey<i64> =
    SettingsKey::new("candidateHighlightFill", 25);
/// What `candidateHighlightFill` is allowed to be.
pub const CANDIDATE_HIGHLIGHT_FILL_RANGE: std::ops::RangeInclusive<i64> = 0..=100;
/// Which color set the Linux and macOS candidate windows use. `Custom` reads the
/// four color keys. On Linux every other value paints its swatch; on macOS
/// `Default` is the native window in the system accent, and any other value
/// reads as `Default` (`CandidateColorTheme`). A new spelling.
pub const CANDIDATE_COLOR_THEME: SettingsKey<CandidateColorTheme> =
    SettingsKey::new("candidateColorTheme", CandidateColorTheme::Default);
/// `#RRGGBB` for the Linux and macOS candidate windows, read while the color
/// theme is custom. A hand-edited value that is not six hex digits reads as the default.
pub const CANDIDATE_TEXT_COLOR: SettingsKey<&'static str> =
    SettingsKey::new("candidateTextColor", "#1A1A1A");
/// The highlighted cell's text.
pub const CANDIDATE_SELECTED_TEXT_COLOR: SettingsKey<&'static str> =
    SettingsKey::new("candidateSelectedTextColor", "#FFFFFF");
/// The window background.
pub const CANDIDATE_BACKGROUND_COLOR: SettingsKey<&'static str> =
    SettingsKey::new("candidateBackgroundColor", "#F6F5F4");
/// The highlighted cell's background.
pub const CANDIDATE_SELECTED_BACKGROUND_COLOR: SettingsKey<&'static str> =
    SettingsKey::new("candidateSelectedBackgroundColor", "#1A5FB4");
/// What the corner radius and the window padding are allowed to be.
pub const CANDIDATE_CHROME_PX_RANGE: std::ops::RangeInclusive<i64> = 0..=32;
/// Linux only: Fcitx5 or IBus draws the candidate list (classic UI, the IBus
/// panel) instead of `taigikeyboard-popup`. The popup is an X11 window placed
/// at the caret's screen position; a Wayland app reports its caret relative
/// to its own window, which no X11 window can be placed against. Fcitx5 hands
/// the list over by itself for such an app (`hasScreenCaret` in its shell);
/// IBus never tells the engine, so this switch is the IBus user's way out.
/// macOS and Windows draw their own windows and do not read it.
pub const IS_SYSTEM_CANDIDATE_WINDOW_ENABLED: SettingsKey<bool> =
    SettingsKey::new("systemCandidateWindow", false);

/// `#RRGGBB` (or `RRGGBB`) as `0xRRGGBB`. Anything else is `fallback`.
/// CROSS-PLATFORM INVARIANT — macOS keeps a Swift twin:
/// `CandidateAppearance.swift` `CandidateColors.rgb(fromStored:)`.
pub fn rgb_from_stored(text: &str, fallback: u32) -> u32 {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        u32::from_str_radix(hex, 16).unwrap_or(fallback) & 0x00FF_FFFF
    } else {
        fallback & 0x00FF_FFFF
    }
}

/// `0xRRGGBB` as `#RRGGBB`.
pub fn rgb_to_stored(rgb: u32) -> String {
    format!("#{:06X}", rgb & 0x00FF_FFFF)
}

fn stored_rgb(document: &SettingsDocument, key: &SettingsKey<&'static str>) -> u32 {
    rgb_from_stored(&document.string(key), rgb_from_stored(key.default, 0))
}

fn swatch_colors(swatch: CandidateSwatch) -> CandidateColors {
    CandidateColors {
        text: rgb_from_stored(swatch.text, 0),
        selected_text: rgb_from_stored(swatch.selected_text, 0),
        background: rgb_from_stored(swatch.background, 0),
        selected_background: rgb_from_stored(swatch.selected_background, 0),
    }
}

/// The theme the Appearance picker shows. A stored theme wins. Before that
/// key existed, the four color keys are the choice: an exact swatch match
/// selects that theme, and anything else is custom.
pub fn shown_candidate_color_theme(document: &SettingsDocument) -> CandidateColorTheme {
    if document.contains(CANDIDATE_COLOR_THEME.name) {
        return document.choice(&CANDIDATE_COLOR_THEME);
    }
    let stored = CandidateColors {
        text: stored_rgb(document, &CANDIDATE_TEXT_COLOR),
        selected_text: stored_rgb(document, &CANDIDATE_SELECTED_TEXT_COLOR),
        background: stored_rgb(document, &CANDIDATE_BACKGROUND_COLOR),
        selected_background: stored_rgb(document, &CANDIDATE_SELECTED_BACKGROUND_COLOR),
    };
    CandidateColorTheme::ALL
        .iter()
        .copied()
        .find(|theme| {
            theme
                .swatch()
                .is_some_and(|swatch| swatch_colors(swatch) == stored)
        })
        .unwrap_or(CandidateColorTheme::Custom)
}

/// The four colors the candidate window paints for `document`.
pub fn candidate_colors(document: &SettingsDocument) -> CandidateColors {
    match shown_candidate_color_theme(document).swatch() {
        Some(swatch) => swatch_colors(swatch),
        None => CandidateColors {
            text: stored_rgb(document, &CANDIDATE_TEXT_COLOR),
            selected_text: stored_rgb(document, &CANDIDATE_SELECTED_TEXT_COLOR),
            background: stored_rgb(document, &CANDIDATE_BACKGROUND_COLOR),
            selected_background: stored_rgb(document, &CANDIDATE_SELECTED_BACKGROUND_COLOR),
        },
    }
}

/// Stores `theme` and the four colors it paints, so switching to custom
/// starts from the colors that were on screen.
pub fn apply_candidate_color_theme(document: &mut SettingsDocument, theme: CandidateColorTheme) {
    let painted = theme
        .swatch()
        .map(swatch_colors)
        .unwrap_or_else(|| candidate_colors(document));
    document.set_choice(&CANDIDATE_COLOR_THEME, theme);
    document.set_string(&CANDIDATE_TEXT_COLOR, &rgb_to_stored(painted.text));
    document.set_string(
        &CANDIDATE_SELECTED_TEXT_COLOR,
        &rgb_to_stored(painted.selected_text),
    );
    document.set_string(
        &CANDIDATE_BACKGROUND_COLOR,
        &rgb_to_stored(painted.background),
    );
    document.set_string(
        &CANDIDATE_SELECTED_BACKGROUND_COLOR,
        &rgb_to_stored(painted.selected_background),
    );
}
// RETIRED 2026-09-23 (USER): `candidateWindowSize` (`small` / `medium` /
// `large`), the separate knob for the air around the text. The air now scales
// with the text at one fixed ratio (`CandidateMetrics::resolve`). The spelling
// is permanently reserved: a stored value still sits in existing
// `settings.json` files (Windows has no retired-key sweep), so a future
// padding knob must use a NEW key rather than inherit those values.
pub(crate) const FONT_TYPE: SettingsKey<CandidateFontChoice> =
    SettingsKey::new("fontType", CandidateFontChoice::System);

/// Which typeface the user added the candidate window is set in, by the file
/// name the font library stores it as. Read only while `fontType` holds
/// `CandidateFontSelection::CUSTOM_RAW`; the two are written separately, so
/// every reader tolerates one without the other.
///
/// Desktop-only, and NOT part of the iOS schema alignment the keys above keep:
/// a phone keyboard has no font library to name. A file name is local by
/// nature — a settings transfer carries the preference, never the typeface.
/// macOS keeps a Swift twin: `SettingsStore.swift`'s `customFontFile`.
pub(crate) const CUSTOM_FONT_FILE: SettingsKey<&'static str> =
    SettingsKey::new("customFontFile", "");

/// Which OS-installed family the candidate window is set in, by the name the
/// OS reports. Read only while `fontType` holds
/// `CandidateFontSelection::INSTALLED_RAW`; the same two-key shape as
/// `customFontFile`, and its own key rather than that one because a family
/// name is not a file name — `customFontFile` is treated as a path component.
/// Desktop-only and local like a file name. macOS keeps a Swift twin:
/// `SettingsStore.swift`'s `installedFontFamily`.
pub(crate) const INSTALLED_FONT_FAMILY: SettingsKey<&'static str> =
    SettingsKey::new("installedFontFamily", "");

/// Which weight of `installedFontFamily` the candidate window is set in, by
/// the face name the OS reports for it ("Light", "Bold", "W3"). Read only
/// beside an installed family; "" is the family's default face — what every
/// installed selection drew before this key existed. Desktop-only and local
/// like the family. macOS keeps a Swift twin: `SettingsStore.swift`'s
/// `installedFontFace`.
pub(crate) const INSTALLED_FONT_FACE: SettingsKey<&'static str> =
    SettingsKey::new("installedFontFace", "");

/// Which keys type a tone, and so which keys pick a candidate
/// (`ToneInputScheme`). Desktop-only: the phone keyboards have a tone row of
/// their own and no slot keys, so the default is owned by the key contract
/// rather than by `EngineSettings`. macOS keeps a Swift twin:
/// `SettingsStore.swift` `toneInputScheme`.
pub const TONE_INPUT_SCHEME: SettingsKey<crate::keys::ToneInputScheme> =
    SettingsKey::new("toneInputScheme", crate::keys::ToneInputScheme::Standard);

/// The layout TL / POJ keys are read in (`KeyboardLayout`). Windows reads it
/// (the macOS twin is `SettingsStore.swift` `keyboardLayout`); TPS ignores it.
pub const KEYBOARD_LAYOUT: SettingsKey<KeyboardLayout> =
    SettingsKey::new("keyboardLayout", KeyboardLayout::DEFAULT);

/// Whether the candidate window is shown at all. Off means no fetch and no
/// window — the user types romanization and Space / Enter write it as typed
/// (USER 2026-09-08: "for users who just want to type", S33). Desktop-only like
/// `toneInputScheme`: a phone keyboard's candidate bar is the keyboard.
/// macOS keeps a Swift twin: `SettingsStore.swift` `isCandidateWindowEnabled`.
pub const IS_CANDIDATE_WINDOW_ENABLED: SettingsKey<bool> =
    SettingsKey::new("candidateWindowEnabled", true);
// Pinned at compile time so a silent flip to OFF is loud.
const _: () = assert!(IS_CANDIDATE_WINDOW_ENABLED.default);

// RETIRED 2026-09-08 (USER): `candidateSlotModifier` (`bareKeys` / `shift` /
// `control` / `option`). The slot key set is now DERIVED from
// `toneInputScheme` — the letters and the digits are the same keys under
// both schemes with the two jobs swapped — and the ⇧ / ⌃ / ⌥ digit sets went
// with the picker that chose them. The spelling is permanently reserved: a
// stored `control` still sits in existing `settings.json` files (Windows has
// no retired-key sweep), so a future choice of slot keys must use a NEW key
// rather than inherit those values.

/// What a user-cleared composing chord row stores. An absent key means "never
/// touched" and reads as the action's default; the empty string means the
/// user cleared the row, which is why the two cannot be collapsed.
pub(crate) const CLEARED_COMPOSING_CHORD: &str = "";

/// The keys the General pane's reset removes — every input setting the pane
/// draws, same shape as `DICTIONARY_SOURCE_KEYS`. Not the display language
/// (USER 2026-09-20: the reset must not switch the UI language under the
/// user), not the update bookkeeping, not the remembered pane. macOS keeps a
/// Swift twin: `SettingsStore.swift` `resetGeneralSettings`. The input mode
/// takes the romanization TPS returns to and the mini keyboard with it; the
/// Telex guide's wish resets beside them.
pub(crate) const GENERAL_KEYS: [&str; 51] = [
    INPUT_MODE.name,
    KEYBOARD_LAYOUT.name,
    LAST_ROMANIZATION_MODE.name,
    TPS_KEYBOARD_SHOWN.name,
    MINI_KEYBOARD_X.name,
    MINI_KEYBOARD_Y.name,
    MINI_KEYBOARD_SCALE.name,
    TELEX_GUIDE_SHOWN.name,
    TONE_INPUT_SCHEME.name,
    IS_HAN_LO_MIXED_ENABLED.name,
    IS_C_AFFRICATE_ENABLED.name,
    IS_F_HYPHEN_ENABLED.name,
    IS_TPS_AUTO_CORRECT_ENABLED.name,
    IS_TPS_AC_PALATALIZATION_ENABLED.name,
    IS_TPS_AC_STOP_P_ENABLED.name,
    IS_TPS_AC_STOP_T_ENABLED.name,
    IS_TPS_AC_STOP_K_ENABLED.name,
    IS_TPS_AC_STOP_H_ENABLED.name,
    IS_TPS_AC_NASAL_M_ENABLED.name,
    IS_TPS_AC_NASAL_N_ENABLED.name,
    IS_TPS_AC_NASAL_NG_ENABLED.name,
    IS_TPS_AC_NASAL_SYLLABIC_NG_ENABLED.name,
    IS_TPS_AC_SYLLABIC_M_AFTER_INITIAL_ENABLED.name,
    IS_TPS_AC_SYLLABIC_N_AFTER_INITIAL_ENABLED.name,
    IS_TPS_AC_SYLLABIC_NG_AFTER_INITIAL_ENABLED.name,
    IS_TPS_AC_SYLLABIC_M_BEFORE_TONE_ENABLED.name,
    IS_TPS_AC_SYLLABIC_NG_BEFORE_TONE_ENABLED.name,
    IS_TPS_AC_NASALIZED_DIPHTHONG_ENABLED.name,
    IS_TPS_AC_TONE_EIGHT_DOT_ENABLED.name,
    IS_TPS_MANUAL_CONVERSION_ENABLED.name,
    IS_TPS_MANUAL_CONVERSION_INN_VARIANT_ENABLED.name,
    IS_TPS_DIRECT_CANDIDATE_WINDOW_ENABLED.name,
    IS_TPS_SWAP_BOPOMOFO_KEYS_ENABLED.name,
    IS_TPS_SWAP_BOPOMOFO_B_ENABLED.name,
    IS_TPS_SWAP_BOPOMOFO_G_ENABLED.name,
    IS_TPS_SWAP_BOPOMOFO_DZ_ENABLED.name,
    IS_TPS_SWAP_BOPOMOFO_J_ENABLED.name,
    IS_TPS_SWAP_BOPOMOFO_AM_ENABLED.name,
    IS_TPS_SWAP_BOPOMOFO_OM_ENABLED.name,
    IS_TPS_SWAP_BOPOMOFO_NG_ENABLED.name,
    IS_HANJI_FIRST.name,
    OUTPUT_BOTH_SCRIPTS.name,
    IS_AUTO_SPACE_ENABLED.name,
    IS_HAN_LO_AUTO_SPACE_ENABLED.name,
    IS_HAN_LO_IN_WORD_HYPHEN_ENABLED.name,
    IS_CANDIDATE_WINDOW_ENABLED.name,
    IS_LITERAL_ROMAN_CANDIDATE_ENABLED.name,
    SYLLABLE_SEPARATOR.name,
    IS_NASAL_MARKER_UPPERCASE_ENABLED.name,
    NASAL_MARKER_CASE_MODE.name,
    IS_KHINSIANN_IN_HANJI_ENABLED.name,
];

/// The keys the Appearance pane's reset removes (`SettingsStore.swift`
/// `resetAppearanceSettings` is the macOS twin).
pub(crate) const APPEARANCE_KEYS: [&str; 17] = [
    APPEARANCE_MODE.name,
    CANDIDATE_LAYOUT.name,
    CANDIDATE_DISPLAY_MODE.name,
    CANDIDATE_SIZE.name,
    HANJI_FONT_SIZE.name,
    ROMAN_FONT_SIZE.name,
    HANJI_FONT_FAMILY.name,
    ROMAN_FONT_FAMILY.name,
    CANDIDATE_CORNER_RADIUS.name,
    CANDIDATE_WINDOW_PADDING.name,
    CANDIDATE_HIGHLIGHT_FILL.name,
    CANDIDATE_COLOR_THEME.name,
    CANDIDATE_TEXT_COLOR.name,
    CANDIDATE_SELECTED_TEXT_COLOR.name,
    CANDIDATE_BACKGROUND_COLOR.name,
    CANDIDATE_SELECTED_BACKGROUND_COLOR.name,
    IS_SYSTEM_CANDIDATE_WINDOW_ENABLED.name,
];

/// The 13 source toggles + 12 subcollection toggles the Dictionary Sources pane's reset
/// removes (`SettingsStore.swift` `resetDictionarySources` is the macOS twin).
pub(crate) const DICTIONARY_SOURCE_KEYS: [&str; 25] = [
    IS_KAUTIAN_ENABLED.name,
    IS_TAIGITV_ENABLED.name,
    IS_ITAIGI_ENABLED.name,
    IS_SITBUT_ENABLED.name,
    IS_TAIHOA_ENABLED.name,
    IS_TAIJIT_ENABLED.name,
    IS_KUNGGE_ENABLED.name,
    IS_STTI_ENABLED.name,
    IS_KHPOO_ENABLED.name,
    IS_VARIANT_ENABLED.name,
    IS_KHIIN_ENABLED.name,
    IS_LKK_ENABLED.name,
    IS_DEV_ENABLED.name,
    IS_KAUTIAN_ACCENT_LUKANG_ENABLED.name,
    IS_KAUTIAN_ACCENT_SANSIA_ENABLED.name,
    IS_KAUTIAN_ACCENT_TAIPAK_ENABLED.name,
    IS_KAUTIAN_ACCENT_GILAN_ENABLED.name,
    IS_KAUTIAN_ACCENT_TAINAN_ENABLED.name,
    IS_KAUTIAN_ACCENT_KAOHSIUNG_ENABLED.name,
    IS_KAUTIAN_ACCENT_KINMEN_ENABLED.name,
    IS_KAUTIAN_ACCENT_MAKUNG_ENABLED.name,
    IS_KAUTIAN_ACCENT_SINTIK_ENABLED.name,
    IS_KAUTIAN_ACCENT_TAICHUNG_ENABLED.name,
    IS_KAUTIAN_NAME_APPENDIX_ENABLED.name,
    IS_KAUTIAN_ALT_READING_ENABLED.name,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_are_the_ios_spellings() {
        // trace: iOS `SharedSettings.swift` keys — `khiin` has no `Enabled`
        // suffix, `moeDictEnabled` is the kautian toggle.
        assert_eq!(IS_KHIIN_ENABLED.name, "khiin");
        assert_eq!(IS_KAUTIAN_ENABLED.name, "moeDictEnabled");
        assert_eq!(IS_HANJI_FIRST.name, "isTranslateSwapped");
        assert_eq!(CANDIDATE_DISPLAY_MODE.name, "candidateDisplayMode");
        assert_eq!(HANJI_FONT_SIZE.name, "hanjiFontSize");
        assert_eq!(HANJI_FONT_SIZE.default, 16);
        assert_eq!(ROMAN_FONT_SIZE.name, "romanFontSize");
        assert_eq!(ROMAN_FONT_SIZE.default, 16);
        assert_eq!(CANDIDATE_FONT_PX_RANGE, 12..=48);
        assert_eq!(HANJI_FONT_FAMILY.name, "hanjiFontFamily");
        assert_eq!(HANJI_FONT_FAMILY.default, "");
        assert_eq!(ROMAN_FONT_FAMILY.default, "");
        assert_eq!(CANDIDATE_CORNER_RADIUS.name, "candidateCornerRadius");
        assert_eq!(CANDIDATE_CORNER_RADIUS.default, 8);
        assert_eq!(CANDIDATE_WINDOW_PADDING.name, "candidateWindowPadding");
        assert_eq!(CANDIDATE_WINDOW_PADDING.default, 4);
        assert_eq!(CANDIDATE_HIGHLIGHT_FILL.name, "candidateHighlightFill");
        assert_eq!(CANDIDATE_HIGHLIGHT_FILL.default, 25);
        assert_eq!(CANDIDATE_HIGHLIGHT_FILL_RANGE, 0..=100);
        assert_eq!(CANDIDATE_CHROME_PX_RANGE, 0..=32);
        assert_eq!(CANDIDATE_COLOR_THEME.name, "candidateColorTheme");
        assert_eq!(CANDIDATE_COLOR_THEME.default, CandidateColorTheme::Default);
        assert_eq!(CANDIDATE_TEXT_COLOR.default, "#1A1A1A");
        assert_eq!(CANDIDATE_SELECTED_TEXT_COLOR.default, "#FFFFFF");
        assert_eq!(CANDIDATE_BACKGROUND_COLOR.default, "#F6F5F4");
        assert_eq!(CANDIDATE_SELECTED_BACKGROUND_COLOR.default, "#1A5FB4");
        assert_eq!(rgb_from_stored("#d6e4ff", 0), 0x00D6_E4FF);
        assert_eq!(rgb_from_stored("nope", 0x11), 0x11);
        assert_eq!(rgb_to_stored(0x1A1A1A), "#1A1A1A");
        assert_eq!(
            CANDIDATE_DISPLAY_MODE.default,
            CandidateDisplayMode::SideBySide
        );
        // The macOS twin's spellings (`SettingsStore.swift` `Keys`).
        assert_eq!(LEARNING_RECORDS_KIND.name, "learningRecordsKind");
        assert_eq!(LEARNING_RECORDS_ORDER.name, "learningRecordsOrder");
    }

    #[test]
    fn reset_rosters_have_no_duplicates() {
        fn assert_no_duplicates(roster: &[&str]) {
            let mut sorted = roster.to_vec();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(sorted.len(), roster.len());
        }
        assert_no_duplicates(&GENERAL_KEYS);
        assert_no_duplicates(&APPEARANCE_KEYS);
        assert_no_duplicates(&DICTIONARY_SOURCE_KEYS);
    }

    #[test]
    fn a_color_theme_paints_its_swatch_until_custom() {
        let fresh = SettingsDocument::default();
        assert_eq!(
            shown_candidate_color_theme(&fresh),
            CandidateColorTheme::Default
        );
        assert_eq!(candidate_colors(&fresh).text, 0x1A_1A_1A);
        assert_eq!(candidate_colors(&fresh).selected_background, 0x1A_5FB4);

        let mut document = SettingsDocument::default();
        apply_candidate_color_theme(&mut document, CandidateColorTheme::Sakura);
        assert_eq!(candidate_colors(&document).background, 0xE6_E5E3);
        assert_eq!(candidate_colors(&document).selected_background, 0xA5_3945);
        apply_candidate_color_theme(&mut document, CandidateColorTheme::Gold);
        assert_eq!(candidate_colors(&document).selected_background, 0xD3_9D19);
        apply_candidate_color_theme(&mut document, CandidateColorTheme::SeaBreeze);
        assert_eq!(candidate_colors(&document).text, 0xFF_FFFF);
        assert_eq!(candidate_colors(&document).background, 0x60_7A99);
        assert_eq!(candidate_colors(&document).selected_background, 0x2B_4A70);
        apply_candidate_color_theme(&mut document, CandidateColorTheme::Jade);
        assert_eq!(candidate_colors(&document).selected_background, 0x5C_8273);
        apply_candidate_color_theme(&mut document, CandidateColorTheme::Wisteria);
        assert_eq!(candidate_colors(&document).text, 0xFF_FFFF);
        assert_eq!(candidate_colors(&document).background, 0x7E_6785);
        assert_eq!(candidate_colors(&document).selected_background, 0x56_3F68);
        apply_candidate_color_theme(&mut document, CandidateColorTheme::Catppuccin);
        assert_eq!(candidate_colors(&document).text, 0xEB_EBEB);
        assert_eq!(candidate_colors(&document).background, 0x1A_1A1A);
        assert_eq!(candidate_colors(&document).selected_background, 0x31_4968);

        apply_candidate_color_theme(&mut document, CandidateColorTheme::Custom);
        assert_eq!(
            shown_candidate_color_theme(&document),
            CandidateColorTheme::Custom
        );
        assert_eq!(candidate_colors(&document).selected_background, 0x31_4968);
        document.set_string(&CANDIDATE_TEXT_COLOR, "#010203");
        assert_eq!(candidate_colors(&document).text, 0x01_0203);
    }

    #[test]
    fn colors_chosen_before_the_theme_key_still_select_a_swatch() {
        let mut document = SettingsDocument::default();
        document.set_string(&CANDIDATE_BACKGROUND_COLOR, "#E6E5E3");
        document.set_string(&CANDIDATE_SELECTED_BACKGROUND_COLOR, "#A53945");
        assert_eq!(
            shown_candidate_color_theme(&document),
            CandidateColorTheme::Sakura
        );
        document.set_string(&CANDIDATE_TEXT_COLOR, "#112233");
        assert_eq!(
            shown_candidate_color_theme(&document),
            CandidateColorTheme::Custom
        );
    }
}
