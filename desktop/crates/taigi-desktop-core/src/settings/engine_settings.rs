//! The snapshot one engine operation reads. Every default matches iOS /
//! Android. macOS keeps a Swift twin of the default table
//! (`macos/Sources/TaigiInputMethodCore/Settings/EngineSettings.swift`,
//! `DictionarySourceToggles.swift`).

use super::choices::SettingChoice;

/// What the user types: one of the two romanizations, or TPS (方音符號).
/// Sok-phah (速拍) is an orthogonal toggle (`keys::IS_SOKPHAH_ENABLED`) over
/// Tâi-lô / Pe̍h-ōe-jī (`docs/architecture/shorthand-input-roadmap.md` D12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputMode {
    Tl,
    Poj,
    Tps,
}

impl InputMode {
    /// The romanization this mode is, or `None` for TPS.
    pub fn romanization(self) -> Option<Romanization> {
        match self {
            Self::Tl => Some(Romanization::Tl),
            Self::Poj => Some(Romanization::Poj),
            Self::Tps => None,
        }
    }

    /// The `AppConfig.input_mode` wire spelling for non-Sok-phah requests.
    pub fn wire(self) -> &'static str {
        self.raw()
    }

    /// The picker row's i18n key, as every other choice type carries one
    /// (the input-script picker in `GeneralSettingsView.swift` is the macOS twin).
    pub fn label_key(self) -> crate::strings::StringKey {
        use crate::strings::StringKey;
        match self {
            Self::Tl => StringKey::SettingsTlMode,
            Self::Poj => StringKey::SettingsPojMode,
            Self::Tps => StringKey::SettingsTpsMode,
        }
    }
}

impl SettingChoice for InputMode {
    const ALL: &'static [Self] = &[Self::Tl, Self::Poj, Self::Tps];
    const DEFAULT: Self = Self::Tl;
    fn raw(self) -> &'static str {
        match self {
            Self::Tl => "tl",
            Self::Poj => "poj",
            Self::Tps => "tps",
        }
    }
}

/// Top-level input method picker projected onto `INPUT_MODE` and
/// `LAST_ROMANIZATION_MODE` (`settings.inputMethod`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputMethod {
    Romanization,
    Tps,
}

impl InputMethod {
    pub const ALL: &'static [Self] = &[Self::Romanization, Self::Tps];

    pub fn label_key(self) -> crate::strings::StringKey {
        use crate::strings::StringKey;
        match self {
            Self::Romanization => StringKey::SettingsOutputScriptRoman,
            Self::Tps => StringKey::SettingsTpsMode,
        }
    }
}

/// One of the two romanizations — the value Switch TPS returns to
/// (`keys::LAST_ROMANIZATION_MODE`). Its own type so that TPS cannot be
/// stored there: a stored `"tps"` is a value this type does not name and
/// reads as the default.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Romanization {
    Tl,
    Poj,
}

impl Romanization {
    pub fn input_mode(self) -> InputMode {
        match self {
            Self::Tl => InputMode::Tl,
            Self::Poj => InputMode::Poj,
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Tl => Self::Poj,
            Self::Poj => Self::Tl,
        }
    }

    pub fn label_key(self) -> crate::strings::StringKey {
        use crate::strings::StringKey;
        match self {
            Self::Tl => StringKey::SettingsTlMode,
            Self::Poj => StringKey::SettingsPojMode,
        }
    }
}

impl SettingChoice for Romanization {
    const ALL: &'static [Self] = &[Self::Tl, Self::Poj];
    const DEFAULT: Self = Self::Tl;
    fn raw(self) -> &'static str {
        self.input_mode().raw()
    }
}

/// What asked for an input-mode change (desktop TPS roadmap D5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputModeRequest {
    /// The settings picker chose this mode.
    Pick(InputMode),
    /// Switch Romanization: TL ↔ POJ. TPS is not a romanization (U2), so it
    /// never enters TPS; from TPS it leaves for the romanization NOT last
    /// used — the other chord already returns to that one.
    ToggleRomanization,
    /// Switch TPS: into TPS, or back to the romanization last used.
    ToggleTps,
}

/// The mode `request` moves `current` to. `last_romanization` is the one
/// TPS was entered from (`keys::LAST_ROMANIZATION_MODE`).
pub fn next_input_mode(
    current: InputMode,
    last_romanization: Romanization,
    request: InputModeRequest,
) -> InputMode {
    match (request, current.romanization()) {
        (InputModeRequest::Pick(mode), _) => mode,
        (InputModeRequest::ToggleRomanization, romanization) => romanization
            .unwrap_or(last_romanization)
            .other()
            .input_mode(),
        (InputModeRequest::ToggleTps, _) if current == InputMode::Tps => {
            last_romanization.input_mode()
        }
        (InputModeRequest::ToggleTps, _) => InputMode::Tps,
    }
}

/// What a candidate cell shows: both scripts (the swap decides which leads),
/// the romanization alone, or both in ONE label led by the hanji (Hanji with Romanization,
/// `Combined`). Stored spellings and the per-mode rules are the same on every
/// platform (`SettingsModels.swift` `CandidateDisplayMode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CandidateDisplayMode {
    SideBySide,
    RomanOnly,
    Combined,
}

impl CandidateDisplayMode {
    /// Whether the cell shows any hanji — `false` only for `RomanOnly`.
    pub const fn shows_hanji(self) -> bool {
        !matches!(self, Self::RomanOnly)
    }

    /// Whether the swap shortcut writes the stored swap — exactly where hanji
    /// is on screen. Under `Combined` the cells are split per script, so the
    /// shortcut only picks the punctuation width (USER 2026-09-13: "Hanji with Romanization needs an
    /// isTranslateSwapped button"); `RomanOnly` leaves it inert and the stored
    /// swap waits for the way back.
    pub fn allows_swap_toggle(self) -> bool {
        self.shows_hanji()
    }

    /// Effective swap for a stored flag. `Combined` leads with — and commits —
    /// the hanji: forcing the swap on is a compatibility projection of that,
    /// so every reader of the swap (auto-space, the nextword gates) behaves
    /// as today's hanji-first mode (invariants §42); full-width punctuation
    /// reads `effective_full_width_punctuation` instead.
    /// `RomanOnly` has no hanji to lead with.
    /// CROSS-PLATFORM INVARIANT — mirrors iOS `SettingsModels.swift`
    /// `CandidateDisplayMode.effectiveHanjiFirst`, Android
    /// `CandidateDisplayMode.kt`.
    pub(crate) const fn effective_hanji_first(self, stored: bool) -> bool {
        matches!(self, Self::Combined) || (stored && self.shows_hanji())
    }

    /// Whether a typed punctuation key becomes full-width (`，` for `,`) for a
    /// stored swap flag — the stored flag masked by the display mode, NOT the
    /// candidate projection above, which `Combined` forces on while the swap
    /// shortcut still picks the width. Mirrored on macOS / iOS / Android.
    pub(crate) const fn effective_full_width_punctuation(self, stored: bool) -> bool {
        stored && self.shows_hanji()
    }

    /// The `AppConfig.candidate_display_mode` wire value. The engine reads
    /// it through `AppConfig::is_roman_only_display`, so only `RomanOnly`
    /// has to be exact; `SideBySide` is spelled out rather than left
    /// `Unspecified` so a build that sets the field is telling apart from
    /// one that never did. `Combined` has no engine reader either: a combined
    /// cell is distinct by its `(Hanji, romanization)` pair, so nothing collapses.
    pub fn wire(self) -> protos::engine::CandidateDisplayMode {
        match self {
            Self::SideBySide => protos::engine::CandidateDisplayMode::SideBySide,
            Self::RomanOnly => protos::engine::CandidateDisplayMode::RomanOnly,
            Self::Combined => protos::engine::CandidateDisplayMode::Combined,
        }
    }

    /// The picker row's i18n key.
    pub fn label_key(self) -> crate::strings::StringKey {
        use crate::strings::StringKey;
        match self {
            Self::SideBySide => StringKey::SettingsCandidateDisplayModeSideBySide,
            Self::RomanOnly => StringKey::SettingsCandidateDisplayModeRomanOnly,
            Self::Combined => StringKey::SettingsCandidateDisplayModeCombined,
        }
    }

    /// The mode after this one in picker order — what the
    /// `CycleCandidateDisplayMode` shortcut steps to: Pairing → Combined → Romanization Only →
    /// Pairing. CROSS-PLATFORM INVARIANT — macOS keeps a Swift twin: `CandidateDisplayMode.next`.
    pub fn next(self) -> Self {
        match self {
            Self::SideBySide => Self::Combined,
            Self::Combined => Self::RomanOnly,
            Self::RomanOnly => Self::SideBySide,
        }
    }
}

impl SettingChoice for CandidateDisplayMode {
    const ALL: &'static [Self] = &[Self::SideBySide, Self::Combined, Self::RomanOnly];
    /// Today's behaviour, byte for byte.
    const DEFAULT: Self = Self::SideBySide;
    fn raw(self) -> &'static str {
        match self {
            Self::SideBySide => "sideBySide",
            Self::RomanOnly => "romanOnly",
            Self::Combined => "combined",
        }
    }
}

/// How the rendered romanization separates syllables (Syllable Separator,
/// `behavioral-invariants.md` §49): the dictionary hyphen (`tâi-uân`), a space
/// (`tâi uân`), or nothing (`tâiuân`). Stored spellings are the same on every
/// platform (`SettingsModels.swift` `SyllableSeparator`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SyllableSeparator {
    Hyphen,
    Space,
    None,
}

impl SyllableSeparator {
    /// The `AppConfig.syllable_separator` wire value, sent as stored: the
    /// engine never rewrites TPS (`AppConfig::rendered_syllable_joiner`).
    pub fn wire(self) -> protos::engine::SyllableSeparator {
        match self {
            Self::Hyphen => protos::engine::SyllableSeparator::Hyphen,
            Self::Space => protos::engine::SyllableSeparator::Space,
            Self::None => protos::engine::SyllableSeparator::None,
        }
    }

    /// The picker row's i18n key.
    pub fn label_key(self) -> crate::strings::StringKey {
        use crate::strings::StringKey;
        match self {
            Self::Hyphen => StringKey::DesktopTelexGuideHyphen,
            Self::Space => StringKey::SettingsSyllableSeparatorSpace,
            Self::None => StringKey::SettingsSyllableSeparatorNone,
        }
    }
}

impl SettingChoice for SyllableSeparator {
    const ALL: &'static [Self] = &[Self::Hyphen, Self::Space, Self::None];
    /// The dictionary form.
    const DEFAULT: Self = Self::Hyphen;
    fn raw(self) -> &'static str {
        match self {
            Self::Hyphen => "hyphen",
            Self::Space => "space",
            Self::None => "none",
        }
    }
}

/// How the POJ nasal marker (`ⁿ` / `ᴺ`) is cased (`behavioral-invariants.md` §53):
/// follows the preceding letter's case (`SIÂᴺ`, default), always lowercase `ⁿ`
/// (`SIÂⁿ`), or follows the first `n`/`N` of a typed `nn` pair (`nn`/`nN` → `ⁿ`,
/// `Nn`/`NN` → `ᴺ`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NasalMarkerCaseMode {
    FollowPreviousLetter,
    AlwaysLowercase,
    FollowFirstN,
}

impl NasalMarkerCaseMode {
    /// The `AppConfig.nasal_marker_case_mode` wire value.
    pub fn wire(self) -> protos::engine::NasalMarkerCaseMode {
        match self {
            Self::FollowPreviousLetter => protos::engine::NasalMarkerCaseMode::FollowPreviousLetter,
            Self::AlwaysLowercase => protos::engine::NasalMarkerCaseMode::AlwaysLowercase,
            Self::FollowFirstN => protos::engine::NasalMarkerCaseMode::FollowFirstN,
        }
    }

    /// The picker row's i18n key.
    pub fn label_key(self) -> crate::strings::StringKey {
        use crate::strings::StringKey;
        match self {
            Self::FollowPreviousLetter => StringKey::SettingsNasalMarkerUppercaseCapital,
            Self::AlwaysLowercase => StringKey::SettingsNasalMarkerUppercaseSmall,
            Self::FollowFirstN => StringKey::SettingsNasalMarkerUppercaseFirstN,
        }
    }
}

impl SettingChoice for NasalMarkerCaseMode {
    const ALL: &'static [Self] = &[
        Self::FollowPreviousLetter,
        Self::AlwaysLowercase,
        Self::FollowFirstN,
    ];
    /// Legacy default: marker follows the preceding letter's case (`SIÂᴺ`).
    const DEFAULT: Self = Self::FollowPreviousLetter;
    fn raw(self) -> &'static str {
        match self {
            Self::FollowPreviousLetter => "capital",
            Self::AlwaysLowercase => "small",
            Self::FollowFirstN => "firstN",
        }
    }
}

/// Immutable snapshot of everything the engine needs to render a composition.
///
/// A snapshot rather than a set of getters because a single user intent can
/// issue several engine calls (a commit, then forgetting the next-word context), and
/// those calls must agree: reading the settings twice could straddle a change
/// and render the two halves of one intent under different rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineSettings {
    pub input_mode: InputMode,
    /// Lead-script selector for candidate display, commit resolution, and
    /// NextWord shaping (`docs/engine/continuous-commit-and-display.md` §10.2–§10.3;
    /// internal word boundaries read the rendered edges via
    /// `has_word_space_boundary`). The EFFECTIVE value: the stored toggle
    /// AND-ed with `candidate_display_mode != RomanOnly`, and forced true under
    /// `Combined` (`SettingsDocument::engine_settings`), never the raw document
    /// bool — the raw one stays untouched so leaving either mode restores it.
    pub is_hanji_first: bool,
    /// `CandidateDisplayMode::effective_full_width_punctuation(stored)` —
    /// read by the composing intent executor's `document_punctuation`.
    pub is_full_width_punctuation: bool,
    /// What a candidate cell shows; `AppConfig.candidate_display_mode`.
    /// CROSS-PLATFORM INVARIANT — every platform defaults to side-by-side.
    /// macOS keeps a Swift twin:
    /// `macos/Sources/TaigiInputMethodCore/Settings/EngineSettings.swift`
    /// `candidateDisplayMode`.
    pub candidate_display_mode: CandidateDisplayMode,
    /// §34/S22 — inverted onto `FetchAtPos.literal_roman_candidate_disabled`.
    /// CROSS-PLATFORM INVARIANT — mirrors `isLiteralRomanCandidateEnabled`
    /// (`ios/.../SharedSettings.swift`) and `literalRomanCandidateEnabled`
    /// (`android/.../PrefHelper.kt`), both default OFF (USER 2026-10-02).
    pub is_literal_roman_candidate_enabled: bool,
    /// Syllable Separator (`behavioral-invariants.md` §49) —
    /// `AppConfig.syllable_separator` on the base config, sent as stored.
    /// CROSS-PLATFORM INVARIANT — default Hyphen on every platform; mirrored by
    /// `syllableSeparator` (`ios/.../SharedSettings.swift`) and
    /// `syllableSeparator` (`android/.../PrefHelper.kt`). macOS keeps a Swift
    /// twin: `macos/.../EngineSettings.swift` `syllableSeparator`.
    pub syllable_separator: SyllableSeparator,
    /// Nasal mark in POJ capitals (`behavioral-invariants.md` §53) — three-state
    /// mode sent as `AppConfig.nasal_marker_case_mode` (with legacy
    /// `force_lowercase_nasal_marker` kept in sync). Default is
    /// `FollowPreviousLetter` (`SIÂᴺ`) on every platform. macOS keeps a Swift
    /// twin: `macos/.../EngineSettings.swift` `nasalMarkerCaseMode`.
    pub nasal_marker_case_mode: NasalMarkerCaseMode,
    /// Gates the custom-dictionary lookup itself: off means the engine reads
    /// no custom rows (`AppConfig.custom_dictionary_disabled`). CROSS-PLATFORM INVARIANT —
    /// `SharedSettings.swift` `isCustomDictEnabledKey` (ON).
    pub is_custom_dict_enabled: bool,
    pub dictionary_sources: DictionarySourceToggles,
    /// Whether the preedit converts TPS readings to Hanji
    /// (`desktop-tps-hanji-conversion-roadmap.md` H2) — `AppConfig.hanji_conversion`.
    /// TPS with Show Candidate Window on only: with the window off there is
    /// no list to correct a conversion from, so the preedit keeps the glyphs
    /// and Enter writes them, as TL / POJ write the romanization (S33).
    pub is_hanji_conversion_enabled: bool,
    /// Type ts / ch with c (opt-in, 2026-11-09): a typed `c` writes the
    /// unaspirated affricate initial, `ts` under TL and `ch` under POJ, under
    /// either tone scheme — `AppConfig.c_types_affricate`. Desktop-only: the
    /// phone keyboards have no such setting. Off under TPS. macOS keeps a
    /// Swift twin of the default: `EngineSettings.swift` `isCAffricateEnabled`.
    pub is_c_affricate_enabled: bool,
    /// Type - with f (opt-in, 2026-11-10): a typed `f` writes the syllable
    /// hyphen, as the `-` key does, under either tone scheme —
    /// `AppConfig.f_types_hyphen`. Under Standard it also takes `f` off the
    /// slot row (`ComposingKeyBindings::slot_key_set`). Desktop-only, off
    /// under TPS. macOS keeps a Swift twin of the default:
    /// `EngineSettings.swift` `isFHyphenEnabled`.
    pub is_f_hyphen_enabled: bool,
    /// TPS keystroke auto-correct master switch — inverted onto
    /// `AppConfig.tps_auto_correct_disabled`. Defaults ON. macOS keeps a
    /// Swift twin of the default: `EngineSettings.swift`
    /// `isTpsAutoCorrectEnabled`.
    pub is_tps_auto_correct_enabled: bool,
    /// Per-rule enable flags for the 16 TPS keystroke auto-correct rules —
    /// forwarded onto `AppConfig.tps_auto_correct_rules`. All default ON.
    /// macOS keeps a Swift twin: `EngineSettings.swift` `tpsAutoCorrectRules`.
    pub tps_auto_correct_rules: TpsAutoCorrectRules,
    /// Opt-in neutral-tone (khinsiann) markers (-- / -) in Hanji output
    /// (`AppConfig.khinsiann_in_hanji`). Off by default. macOS keeps a
    /// Swift twin of the default: `EngineSettings.swift`
    /// `isKhinsiannInHanjiEnabled`.
    pub is_khinsiann_in_hanji_enabled: bool,
    /// Hàn-Lô lām: every dictionary word also offers its romanization as a
    /// word of its own (`AppConfig.han_lo_mixed`). Off by default. macOS
    /// keeps a Swift twin of the default: `EngineSettings.swift`
    /// `isHanLoMixedEnabled`.
    pub is_han_lo_mixed_enabled: bool,
    /// Annotate in Brackets — `AppConfig.output_both_scripts`. The EFFECTIVE
    /// value (`SettingsDocument::effective_output_both_scripts`, the twin of mobile
    /// `effectiveOutputBothScripts` plus the TPS mask); the stored key stays untouched. Off by
    /// default on every platform. macOS keeps a Swift twin of the default:
    /// `EngineSettings.swift` `isOutputBothScripts`.
    pub is_output_both_scripts: bool,
    /// Romanization Auto-Space — `AppConfig.auto_space_enabled`. Effective value
    /// (masked off under TPS). Off by default. macOS keeps a Swift twin:
    /// `EngineSettings.swift` `isAutoSpaceEnabled`.
    pub is_auto_space_enabled: bool,
    /// Han-Lo Auto-Space — `AppConfig.han_lo_auto_space_enabled`. Effective
    /// value (masked off under TPS or when Romanization Auto-Space is off).
    /// Off by default. macOS keeps a Swift twin: `EngineSettings.swift`
    /// `isHanLoAutoSpaceEnabled`.
    pub is_han_lo_auto_space_enabled: bool,
    /// Han-Lo In-Word Hyphen — `AppConfig.han_lo_in_word_hyphen_enabled`.
    /// Effective value (masked off under TPS or when either parent is off).
    /// Off by default. macOS keeps a Swift twin: `EngineSettings.swift`
    /// `isHanLoInWordHyphenEnabled`.
    pub is_han_lo_in_word_hyphen_enabled: bool,
    /// Effective adaptive-learning pause state (`AppConfig.learning_paused`,
    /// #1357): covers both manual indefinite pause (read by
    /// `SettingsDocument::engine_settings`) and the timed 30-minute pause
    /// (resolved against the request clock via
    /// `SettingsDocument::engine_settings_at`). False by default.
    pub is_learning_paused: bool,
    /// Effective Sok-phah (速拍) shorthand toggle: active only when
    /// `input_mode != InputMode::Tps` (`SettingsDocument::is_typing_sokphah`,
    /// roadmap D12). `engine/bridge.rs` translates `(input_mode,
    /// is_sokphah_enabled)` to wire `input_mode = "sh"` + `prefer_poj_output`.
    pub is_sokphah_enabled: bool,
    /// Host-capability opt-in (`RuntimeParts::sh_preedit_syllable_spaces`):
    /// inserts ASCII syllable spaces in Sok-phah preedit display for native
    /// single-string marked-text hosts (#1607). Defaults `false` (Web uses CSS
    /// zero-character `.preedit-gap`).
    pub sh_preedit_syllable_spaces: bool,
}

impl EngineSettings {
    /// What a fresh install types with. Every value matches the iOS and Android
    /// default for the same setting. macOS keeps a Swift twin:
    /// `EngineSettings.swift` `EngineSettings.defaults`.
    /// A `const` so the settings keys (`keys.rs`) can read their defaults
    /// from it rather than restate them.
    ///
    /// Hanji-first (USER 2026-09-18): the stored swap is on, and the two
    /// effective fields are DERIVED from it under side-by-side the way
    /// `SettingsDocument::engine_settings` derives them, so the snapshot
    /// cannot say one thing about the swap and another about the width.
    pub const DEFAULT: Self = {
        const STORED_SWAP: bool = true;
        const MODE: CandidateDisplayMode = CandidateDisplayMode::SideBySide;
        Self {
            input_mode: InputMode::Tl,
            is_hanji_first: MODE.effective_hanji_first(STORED_SWAP),
            is_full_width_punctuation: MODE.effective_full_width_punctuation(STORED_SWAP),
            candidate_display_mode: MODE,
            is_literal_roman_candidate_enabled: false,
            syllable_separator: SyllableSeparator::Hyphen,
            nasal_marker_case_mode: NasalMarkerCaseMode::FollowPreviousLetter,
            is_custom_dict_enabled: true,
            dictionary_sources: DictionarySourceToggles::DEFAULT,
            is_hanji_conversion_enabled: false,
            is_c_affricate_enabled: false,
            is_f_hyphen_enabled: false,
            is_tps_auto_correct_enabled: true,
            tps_auto_correct_rules: TpsAutoCorrectRules::DEFAULT,
            is_khinsiann_in_hanji_enabled: false,
            is_han_lo_mixed_enabled: false,
            is_output_both_scripts: false,
            is_auto_space_enabled: false,
            is_han_lo_auto_space_enabled: false,
            is_han_lo_in_word_hyphen_enabled: false,
            is_learning_paused: false,
            is_sokphah_enabled: false,
            sh_preedit_syllable_spaces: false,
        }
    };
}

impl Default for EngineSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Per-rule enable flags for the 16 TPS keystroke auto-correct rules.
/// Field order mirrors `engine/protos/proto/envelope.proto::TpsAutoCorrectRules`.
/// macOS keeps a Swift twin: `EngineSettings.swift` `TpsAutoCorrectRules`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TpsAutoCorrectRules {
    pub palatalization: bool,
    pub stop_p: bool,
    pub stop_t: bool,
    pub stop_k: bool,
    pub stop_h: bool,
    pub nasal_m: bool,
    pub nasal_n: bool,
    pub nasal_ng: bool,
    pub nasal_syllabic_ng: bool,
    pub syllabic_m_after_initial: bool,
    pub syllabic_n_after_initial: bool,
    pub syllabic_ng_after_initial: bool,
    pub syllabic_m_before_tone: bool,
    pub syllabic_ng_before_tone: bool,
    pub nasalized_diphthong: bool,
    pub tone_eight_dot: bool,
}

impl TpsAutoCorrectRules {
    /// Every TPS auto-correct sub-rule defaults ON.
    pub const DEFAULT: Self = Self {
        palatalization: true,
        stop_p: true,
        stop_t: true,
        stop_k: true,
        stop_h: true,
        nasal_m: true,
        nasal_n: true,
        nasal_ng: true,
        nasal_syllabic_ng: true,
        syllabic_m_after_initial: true,
        syllabic_n_after_initial: true,
        syllabic_ng_after_initial: true,
        syllabic_m_before_tone: true,
        syllabic_ng_before_tone: true,
        nasalized_diphthong: true,
        tone_eight_dot: true,
    };
}

impl Default for TpsAutoCorrectRules {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Which bundled dictionaries the user has switched on, in the shape the
/// engine's `DictionarySourceToggles` carries them. Field order mirrors
/// `engine/protos/proto/lexicon.proto::DictionarySourceToggles`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DictionarySourceToggles {
    /// 教育部臺灣台語常用詞辭典 (settings key `moeDictEnabled`).
    pub kautian: bool,
    /// 台語新詞辭庫.
    pub taigitv: bool,
    /// iTaigi 華台對照典.
    pub itaigi: bool,
    /// 台灣植物名彙.
    pub sitbut: bool,
    /// 台華線頂對照典.
    pub taihoa: bool,
    /// 台日大辭典.
    pub taijit: bool,
    /// 台語工藝詞庫.
    pub kungge: bool,
    /// 學科術語辭典.
    pub stti: bool,
    /// 腔口補充資料.
    pub khpoo: bool,
    /// Variant Characters (異用字).
    pub variant: bool,
    /// Conventional Characters (在來字).
    pub khiin: bool,
    /// LKK Han-Lo Recommended Characters.
    pub lkk: bool,
    /// Supplementary Word List (詞庫增補檔案).
    pub dev: bool,
    /// Always sent; contract in `lexicon.proto` `DictionarySourceToggles`.
    pub kautian_subcollections: KautianSubcollections,
}

impl DictionarySourceToggles {
    /// CROSS-PLATFORM INVARIANT — mirrors the source-toggle keys in `ios/.../SharedSettings.swift`.
    /// macOS keeps a Swift twin: `macos/.../DictionarySourceToggles.swift`
    /// `DictionarySourceToggles.defaults`.
    pub const DEFAULT: Self = Self {
        kautian: true,
        taigitv: true,
        itaigi: false,
        sitbut: false,
        taihoa: false,
        taijit: false,
        kungge: true,
        stti: true,
        khpoo: true,
        variant: false,
        khiin: false,
        lkk: true,
        dev: true,
        kautian_subcollections: KautianSubcollections::DEFAULT,
    };
}

impl Default for DictionarySourceToggles {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The per-subcollection state of the kautian source. Order mirrors
/// `KautianSubcollectionToggles` (`lexicon.proto`), the `config.yaml`
/// `dialect_columns` order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KautianSubcollections {
    pub accent_lukang: bool,
    pub accent_sansia: bool,
    pub accent_taipak: bool,
    pub accent_gilan: bool,
    pub accent_tainan: bool,
    pub accent_kaohsiung: bool,
    pub accent_kinmen: bool,
    pub accent_makung: bool,
    pub accent_sintik: bool,
    pub accent_taichung: bool,
    pub name_appendix: bool,
    pub alt_reading: bool,
}

impl KautianSubcollections {
    /// CROSS-PLATFORM INVARIANT — every subcollection defaults ON
    /// (`ios/.../SharedSettings.swift`, the `kautianAccent*` / `kautianNameAppendix` /
    /// `kautianAltReading` keys).
    pub const DEFAULT: Self = Self {
        accent_lukang: true,
        accent_sansia: true,
        accent_taipak: true,
        accent_gilan: true,
        accent_tainan: true,
        accent_kaohsiung: true,
        accent_kinmen: true,
        accent_makung: true,
        accent_sintik: true,
        accent_taichung: true,
        name_appendix: true,
        alt_reading: true,
    };
}

impl Default for KautianSubcollections {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_mode_cycle_follows_the_picker_and_returns_in_three_steps() {
        // trace: `SettingChoice::ALL` = [SideBySide, Combined, RomanOnly];
        // `next` walks that ring, so the third step is back at the start.
        let start = CandidateDisplayMode::SideBySide;
        let one = start.next();
        let two = one.next();
        assert_eq!(one, CandidateDisplayMode::Combined);
        assert_eq!(two, CandidateDisplayMode::RomanOnly);
        assert_eq!(two.next(), start);
        for (index, mode) in CandidateDisplayMode::ALL.iter().enumerate() {
            let successor =
                CandidateDisplayMode::ALL[(index + 1) % CandidateDisplayMode::ALL.len()];
            assert_eq!(
                mode.next(),
                successor,
                "{mode:?} steps off the picker order"
            );
        }
    }

    #[test]
    fn every_mode_request_from_every_mode_and_last_romanization() {
        // trace: roadmap D5 — Pick is the pick; Switch Romanization flips
        // TL ↔ POJ and leaves TPS for the romanization NOT last used; Switch
        // TPS enters TPS from either romanization and leaves it for the one
        // last used. `last` is read only under TPS.
        use InputMode::{Poj, Tl, Tps};
        use InputModeRequest::{Pick, ToggleRomanization, ToggleTps};
        let cases = [
            (Tl, Romanization::Tl, ToggleRomanization, Poj),
            (Poj, Romanization::Tl, ToggleRomanization, Tl),
            (Tps, Romanization::Tl, ToggleRomanization, Poj),
            (Tps, Romanization::Poj, ToggleRomanization, Tl),
            (Tl, Romanization::Poj, ToggleTps, Tps),
            (Poj, Romanization::Tl, ToggleTps, Tps),
            (Tps, Romanization::Tl, ToggleTps, Tl),
            (Tps, Romanization::Poj, ToggleTps, Poj),
            (Tl, Romanization::Tl, Pick(Tps), Tps),
            (Tps, Romanization::Tl, Pick(Tps), Tps),
            (Tps, Romanization::Tl, Pick(Poj), Poj),
            (Poj, Romanization::Tl, Pick(Tl), Tl),
        ];
        for (current, last, request, expected) in cases {
            assert_eq!(
                next_input_mode(current, last, request),
                expected,
                "{current:?} last={last:?} {request:?}"
            );
        }
    }

    #[test]
    fn input_mode_rejects_retired_sh_raw_spelling() {
        assert_eq!(InputMode::from_raw("sh"), None);
    }
}
