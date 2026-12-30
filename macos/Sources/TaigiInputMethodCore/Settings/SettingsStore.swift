// Where the user settings are persisted, and where every reader of them —
// the engine, the settings form, the input-source menu — agrees on the keys.

import Foundation
import os

/// The `UserDefaults` key of one setting, paired with the value used when the
/// user has never touched it.
///
/// The default is not written here: it is read from `EngineSettings.defaults`,
/// which is the domain model's own statement of what a fresh install types
/// with and is kept aligned with iOS and Android on purpose. A literal repeated
/// here would be a second place for that alignment to drift.
struct SettingsKey<Value: Sendable>: Sendable {
    let name: String
    let defaultValue: Value
}

/// The 3-state adaptive-learning pause picker in Developer Options (#1357).
enum LearningPauseMode: String, CaseIterable, Identifiable, Sendable {
    case off
    case thirtyMinutes
    case untilTurnedOff

    var id: String {
        rawValue
    }
}

/// Reads and writes the settings the composing engine is driven by.
///
/// Live-read by construction: every getter goes to `UserDefaults` on every access
/// and caches nothing, so a mode switched from the input-source menu applies to
/// the very next keystroke without anything having to be told about it
/// (`docs/contributing/ios-architecture.md` §3 — a snapshot taken at
/// construction is exactly what breaks mid-session TL↔POJ switching).
///
/// Instances cache nothing, so there is no shared one: the input-source menu
/// and the composition root each hold their own against the same defaults
/// domain, and a mode written through either is read by both.
///
/// `@unchecked Sendable` because `UserDefaults` carries no `Sendable`
/// annotation in Foundation while Apple documents the class itself as
/// thread-safe. Nothing else is stored here, so that one reference is the whole
/// of what the unchecked promise covers.
final class SettingsStore: @unchecked Sendable {
    /// Key spellings are the iOS ones (`ios/Sources/TaigiKeyboard/Settings/SharedSettings.swift:36-50`).
    /// macOS has its own defaults domain, so this is not shared storage and
    /// carries no binary-compatibility obligation — it is a deliberate
    /// cross-platform schema alignment, so that `defaults read` speaks the same
    /// vocabulary on both platforms and a future settings-transfer feature has
    /// one name per setting rather than two.
    enum Keys {
        static let inputMode = SettingsKey(
            name: "inputMode",
            defaultValue: EngineSettings.defaults.inputMode,
        )
        /// macOS-only OS integration: IMK applies the layout before events
        /// reach the engine, so this key is not in the Rust settings snapshot.
        static let keyboardLayout = SettingsKey(
            name: "keyboardLayout",
            defaultValue: KeyboardLayout.qwerty,
        )
        /// The romanization Switch TPS returns to: the one last left for
        /// TPS. Written by `switchInputMode(_:)` when leaving romanization for
        /// TPS, and by `setRomanization(_:)` while in TPS — `tl` or `poj`, and
        /// absent reads as TL (desktop-core `keys::LAST_ROMANIZATION_MODE`).
        static let lastRomanizationMode = SettingsKey(
            name: "lastRomanizationMode",
            defaultValue: "",
        )
        /// Whether the on-screen mini keyboard is up, whatever the input
        /// mode: flipped by Show Mini Keyboard (desktop-core
        /// `keys::TPS_KEYBOARD_SHOWN`).
        static let isTpsKeyboardShown = SettingsKey(
            name: "tpsKeyboardShown",
            defaultValue: false,
        )
        /// Where the user dragged the mini keyboard, as shares of the free
        /// room in ten-thousandths (negative until it is moved), and its scale
        /// in percent (desktop-core `keys::MINI_KEYBOARD_X` / `_Y` / `_SCALE`).
        static let miniKeyboardX = SettingsKey(name: "miniKeyboardX", defaultValue: -1)
        static let miniKeyboardY = SettingsKey(name: "miniKeyboardY", defaultValue: -1)
        static let miniKeyboardScale = SettingsKey(name: "miniKeyboardScale", defaultValue: 100)
        /// Whether the Telex guide is up while a romanization is typed: flipped
        /// by its shortcut, kept across mode switches so the guide comes back
        /// when TPS is left (desktop-core `keys::TELEX_GUIDE_SHOWN`).
        static let isTelexGuideShown = SettingsKey(
            name: "telexGuideShown",
            defaultValue: false,
        )
        static let isHanjiFirst = SettingsKey(
            name: "isTranslateSwapped",
            defaultValue: EngineSettings.defaults.isHanjiFirst,
        )
        /// Both scripts side by side, or the romanization alone. Stored as the
        /// enum's raw value like `inputMode`; the swap key above is left
        /// untouched by it — switching back restores whatever it holds.
        static let candidateDisplayMode = SettingsKey(
            name: "candidateDisplayMode",
            defaultValue: EngineSettings.defaults.candidateDisplayMode,
        )
        static let isLiteralRomanCandidateEnabled = SettingsKey(
            name: "literalRomanCandidateEnabled",
            defaultValue: EngineSettings.defaults.isLiteralRomanCandidateEnabled,
        )
        /// Stored as the enum's raw value like `candidateDisplayMode`.
        static let syllableSeparator = SettingsKey(
            name: "syllableSeparator",
            defaultValue: EngineSettings.defaults.syllableSeparator,
        )
        static let isNasalMarkerUppercaseEnabled = SettingsKey(
            name: "nasalMarkerUppercaseEnabled",
            defaultValue: EngineSettings.defaults.isNasalMarkerUppercaseEnabled,
        )
        /// Stored as the enum's raw value like `syllableSeparator`.
        static let nasalMarkerCaseMode = SettingsKey(
            name: "nasalMarkerCaseMode",
            defaultValue: EngineSettings.defaults.nasalMarkerCaseMode,
        )
        static let isKhinsiannInHanjiEnabled = SettingsKey(
            name: "khinsiannInHanjiEnabled",
            defaultValue: EngineSettings.defaults.isKhinsiannInHanjiEnabled,
        )
        /// Hàn-Lô lām — desktop-core `keys::IS_HAN_LO_MIXED_ENABLED`.
        static let isHanLoMixedEnabled = SettingsKey(
            name: "hanLoMixedEnabled",
            defaultValue: EngineSettings.defaults.isHanLoMixedEnabled,
        )
        /// Annotate in Brackets — desktop-core `keys::OUTPUT_BOTH_SCRIPTS`, the
        /// mobile spelling.
        static let isOutputBothScripts = SettingsKey(
            name: "outputBothScripts",
            defaultValue: EngineSettings.defaults.isOutputBothScripts,
        )
        /// Type ts / ch with c — desktop-core `keys::IS_C_AFFRICATE_ENABLED`.
        static let isCAffricateEnabled = SettingsKey(
            name: "cAffricateEnabled",
            defaultValue: EngineSettings.defaults.isCAffricateEnabled,
        )
        /// Type - with f — desktop-core `keys::IS_F_HYPHEN_ENABLED`.
        static let isFHyphenEnabled = SettingsKey(
            name: "fHyphenEnabled",
            defaultValue: EngineSettings.defaults.isFHyphenEnabled,
        )
        /// TPS keystroke auto-conversion — desktop-core `keys::IS_TPS_AUTO_CORRECT_ENABLED`.
        static let isTpsAutoCorrectEnabled = SettingsKey(
            name: "tpsAutoCorrectEnabled",
            defaultValue: EngineSettings.defaults.isTpsAutoCorrectEnabled,
        )
        static let isTpsAcPalatalizationEnabled = SettingsKey(
            name: "tpsAutoCorrectPalatalizationEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.palatalization,
        )
        static let isTpsAcStopPEnabled = SettingsKey(
            name: "tpsAutoCorrectStopPEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.stopP,
        )
        static let isTpsAcStopTEnabled = SettingsKey(
            name: "tpsAutoCorrectStopTEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.stopT,
        )
        static let isTpsAcStopKEnabled = SettingsKey(
            name: "tpsAutoCorrectStopKEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.stopK,
        )
        static let isTpsAcStopHEnabled = SettingsKey(
            name: "tpsAutoCorrectStopHEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.stopH,
        )
        static let isTpsAcNasalMEnabled = SettingsKey(
            name: "tpsAutoCorrectNasalMEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.nasalM,
        )
        static let isTpsAcNasalNEnabled = SettingsKey(
            name: "tpsAutoCorrectNasalNEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.nasalN,
        )
        static let isTpsAcNasalNgEnabled = SettingsKey(
            name: "tpsAutoCorrectNasalNgEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.nasalNg,
        )
        static let isTpsAcNasalSyllabicNgEnabled = SettingsKey(
            name: "tpsAutoCorrectNasalSyllabicNgEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.nasalSyllabicNg,
        )
        static let isTpsAcSyllabicMAfterInitialEnabled = SettingsKey(
            name: "tpsAutoCorrectSyllabicMAfterInitialEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.syllabicMAfterInitial,
        )
        static let isTpsAcSyllabicNAfterInitialEnabled = SettingsKey(
            name: "tpsAutoCorrectSyllabicNAfterInitialEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.syllabicNAfterInitial,
        )
        static let isTpsAcSyllabicNgAfterInitialEnabled = SettingsKey(
            name: "tpsAutoCorrectSyllabicNgAfterInitialEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.syllabicNgAfterInitial,
        )
        static let isTpsAcSyllabicMBeforeToneEnabled = SettingsKey(
            name: "tpsAutoCorrectSyllabicMBeforeToneEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.syllabicMBeforeTone,
        )
        static let isTpsAcSyllabicNgBeforeToneEnabled = SettingsKey(
            name: "tpsAutoCorrectSyllabicNgBeforeToneEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.syllabicNgBeforeTone,
        )
        static let isTpsAcNasalizedDiphthongEnabled = SettingsKey(
            name: "tpsAutoCorrectNasalizedDiphthongEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.nasalizedDiphthong,
        )
        static let isTpsAcToneEightDotEnabled = SettingsKey(
            name: "tpsAutoCorrectToneEightDotEnabled",
            defaultValue: EngineSettings.defaults.tpsAutoCorrectRules.toneEightDot,
        )
        /// TPS Shift-tap manual symbol conversion — desktop-core
        /// `keys::IS_TPS_MANUAL_CONVERSION_ENABLED`, default ON.
        static let isTpsManualConversionEnabled = SettingsKey(
            name: "tpsManualConversionEnabled",
            defaultValue: true,
        )
        /// Whether the `ㄧ` manual conversion cycle includes `ㆳ`
        /// (`ㄧ → ㆪ → ㆳ → ㄧ` instead of `ㄧ ↔ ㆪ`) — desktop-core
        /// `keys::IS_TPS_MANUAL_CONVERSION_INN_VARIANT_ENABLED`, default OFF.
        static let isTpsManualConversionInnVariantEnabled = SettingsKey(
            name: "tpsManualConversionInnVariantEnabled",
            defaultValue: false,
        )
        /// Show the candidate window immediately while typing TPS glyphs —
        /// desktop-core `keys::IS_TPS_DIRECT_CANDIDATE_WINDOW_ENABLED`,
        /// default OFF.
        static let isTpsDirectCandidateWindowEnabled = SettingsKey(
            name: "tpsDirectCandidateWindowEnabled",
            defaultValue: false,
        )
        /// Sok-phah (速拍) shorthand toggle — desktop-core `keys::IS_SOKPHAH_ENABLED`.
        static let isSokphahEnabled = SettingsKey(
            name: "sokphahEnabled",
            defaultValue: EngineSettings.defaults.isSokphahEnabled,
        )
        static let isCustomDictEnabled = SettingsKey(
            name: "customDictEnabled",
            defaultValue: EngineSettings.defaults.isCustomDictEnabled,
        )

        /// Auto-insert a trailing space after committing a word. Platform-side
        /// on every platform — the engine never reads it — so like
        /// `displayLanguage` the default is owned here rather than by
        /// `EngineSettings.defaults`. The key spelling is iOS's
        /// (`SharedSettings.swift:47`). Starts OFF, matching iOS and Android
        /// (USER 2026-09-02; was ON from 2026-08-23), so a future settings
        /// transfer must carry only values a user explicitly stored.
        static let isAutoSpaceEnabled = SettingsKey(
            name: "autoSpaceEnabled",
            defaultValue: false,
        )

        /// Han-Lo Auto-Space (child of `isAutoSpaceEnabled`, roadmap D1/D4).
        /// Ships OFF; masked off under TPS or when Romanization Auto-Space is off.
        static let isHanLoAutoSpaceEnabled = SettingsKey(
            name: "hanLoAutoSpaceEnabled",
            defaultValue: false,
        )

        /// Han-Lo In-Word Hyphen (child of `isHanLoAutoSpaceEnabled`, roadmap D1/D4/D7).
        /// Ships OFF; masked off under TPS or when either parent is off.
        static let isHanLoInWordHyphenEnabled = SettingsKey(
            name: "hanLoInWordHyphenEnabled",
            defaultValue: false,
        )

        // The dictionary sources. Key spellings are the iOS ones verbatim
        // (`SharedSettings.swift:53-66`) — including `khiin`, which is the one
        // key with no `Enabled` suffix. The name on the left is the engine's
        // vocabulary, the string on the right is the settings vocabulary; they
        // differ (`moeDictEnabled` ↔ `kautian`) and that is the iOS mapping.
        static let isKautianEnabled = SettingsKey(
            name: "moeDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautian,
        )
        static let isTaigitvEnabled = SettingsKey(
            name: "newwordDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.taigitv,
        )
        static let isItaigiEnabled = SettingsKey(
            name: "iTaigiDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.itaigi,
        )
        static let isSitbutEnabled = SettingsKey(
            name: "taiwanPlantDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.sitbut,
        )
        static let isTaihoaEnabled = SettingsKey(
            name: "taiHuaDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.taihoa,
        )
        static let isTaijitEnabled = SettingsKey(
            name: "taiwanJapanDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.taijit,
        )
        static let isKunggeEnabled = SettingsKey(
            name: "kunggeDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kungge,
        )
        static let isSttiEnabled = SettingsKey(
            name: "sttiDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.stti,
        )
        static let isKhpooEnabled = SettingsKey(
            name: "khpooDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.khpoo,
        )
        static let isVariantEnabled = SettingsKey(
            name: "variantEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.variant,
        )
        static let isKhiinEnabled = SettingsKey(
            name: "khiin",
            defaultValue: EngineSettings.defaults.dictionarySources.khiin,
        )
        static let isLkkEnabled = SettingsKey(
            name: "lkkDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.lkk,
        )
        static let isDevEnabled = SettingsKey(
            name: "devDictEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.dev,
        )

        /// Kautian subcollections (`SharedSettings.swift:74-84`), all default on.
        static let isKautianAccentLukangEnabled = SettingsKey(
            name: "kautianAccentLukangEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentLukang,
        )
        static let isKautianAccentSansiaEnabled = SettingsKey(
            name: "kautianAccentSansiaEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentSansia,
        )
        static let isKautianAccentTaipakEnabled = SettingsKey(
            name: "kautianAccentTaipakEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentTaipak,
        )
        static let isKautianAccentGilanEnabled = SettingsKey(
            name: "kautianAccentGilanEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentGilan,
        )
        static let isKautianAccentTainanEnabled = SettingsKey(
            name: "kautianAccentTainanEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentTainan,
        )
        static let isKautianAccentKaohsiungEnabled = SettingsKey(
            name: "kautianAccentKaohsiungEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentKaohsiung,
        )
        static let isKautianAccentKinmenEnabled = SettingsKey(
            name: "kautianAccentKinmenEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentKinmen,
        )
        static let isKautianAccentMakungEnabled = SettingsKey(
            name: "kautianAccentMakungEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentMakung,
        )
        static let isKautianAccentSintikEnabled = SettingsKey(
            name: "kautianAccentSintikEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentSintik,
        )
        static let isKautianAccentTaichungEnabled = SettingsKey(
            name: "kautianAccentTaichungEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.accentTaichung,
        )
        static let isKautianNameAppendixEnabled = SettingsKey(
            name: "kautianNameAppendixEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.nameAppendix,
        )
        static let isKautianAltReadingEnabled = SettingsKey(
            name: "kautianAltReadingEnabled",
            defaultValue: EngineSettings.defaults.dictionarySources.kautianSubcollections.altReading,
        )

        /// The app UI display language, as a `DisplayLanguage` tag. The only key here whose default
        /// does not come from `EngineSettings.defaults`: which language the UI is written in is not
        /// something the composing engine reads, so the roster owns the default instead.
        static let displayLanguage = SettingsKey(
            name: "displayLanguage",
            defaultValue: DisplayLanguage.defaultTag,
        )

        /// `UpdateChecker` bookkeeping, named here per the every-key-in-one-place
        /// rule: when the next automatic check may connect, which version was
        /// already announced (announced once, never repeated), the newer version
        /// waiting to be installed, and whether the user has been asked about
        /// notifications yet.
        static let updateNextCheckDate = SettingsKey(
            name: "updateNextCheckDate",
            defaultValue: Date.distantPast,
        )
        static let updateLastNotifiedVersion = SettingsKey(
            name: "updateLastNotifiedVersion",
            defaultValue: "",
        )
        /// The pending update, stored as the manifest's own wire JSON: version
        /// and download page are one fact, and two keys could be read torn —
        /// a new version beside the previous one's URL.
        static let updatePendingManifest = SettingsKey<Data?>(
            name: "updatePendingManifest",
            defaultValue: nil,
        )
        /// Whether the notification offer has been put to the user. One-time:
        /// declining is an answer, and asking again would be nagging.
        static let hasOfferedUpdateNotifications = SettingsKey(
            name: "hasOfferedUpdateNotifications",
            defaultValue: false,
        )

        /// The symbol picker's last picks, most recent first (desktop-core's
        /// `RecentSymbols`). Bookkeeping the picker writes on every pick, like
        /// the update keys above: not a choice, so no reset touches it.
        static let recentSymbols = SettingsKey(
            name: "recentSymbols",
            defaultValue: [String](),
        )

        /// The settings-window pane the sidebar reopens on. UI-only like
        /// `displayLanguage` — the engine never reads it — but registered here
        /// so every defaults key this app writes is named in one place.
        static let selectedSettingsPane = SettingsKey(
            name: "selectedSettingsPane",
            defaultValue: SettingsPane.general,
        )

        /// The Learning Records page's kind and order pickers, kept like the
        /// pane above so the page reopens on the last pick (#773). Stored as
        /// desktop-core's spellings (`keys::LEARNING_RECORDS_KIND` /
        /// `LEARNING_RECORDS_ORDER`), not the proto's integers.
        static let learningRecordsKind = SettingsKey(
            name: "learningRecordsKind",
            defaultValue: Taigi_DesktopShell_LearningRecordKind.frequency,
        )
        static let learningRecordsOrder = SettingsKey(
            name: "learningRecordsOrder",
            defaultValue: Taigi_DesktopShell_LearningRecordOrder.mostUsed,
        )

        /// Temporary adaptive-learning pause deadline in Unix epoch
        /// milliseconds (#1357). Absent, `<= nowMs`, or farther ahead than 30
        /// minutes means no timed pause is active (learning may still be paused
        /// manually via `isLearningPaused`).
        /// Not included in `resetGeneralSettings()`.
        /// Mirrors desktop-core `keys::LEARNING_PAUSED_UNTIL_MS`.
        static let learningPausedUntilMs = SettingsKey<Int64>(
            name: "learningPausedUntilMs",
            defaultValue: 0,
        )

        /// Manual indefinite adaptive-learning pause (#1357). When `true`,
        /// learning writes stay paused until switched back to Off. Not
        /// included in `resetGeneralSettings()`.
        /// Mirrors desktop-core `keys::LEARNING_PAUSED`.
        static let isLearningPaused = SettingsKey<Bool>(
            name: "learningPaused",
            defaultValue: false,
        )

        /// The candidate window's layout. Presentation-only — the engine never
        /// reads it — and macOS-only, so like `displayLanguage` its default is
        /// owned by its own type rather than `EngineSettings.defaults`.
        /// Vertical on every desktop (USER 2026-10-04); expandable before.
        static let candidateLayout = SettingsKey(
            name: "candidateLayout",
            defaultValue: CandidateLayout.vertical,
        )

        /// RETIRED 2026-11-30 (USER): `candidateTextSize`, the one size knob —
        /// replaced by the two text sizes below and the padding, the Linux
        /// row set. A stored step is carried over to the sizes that draw the
        /// window exactly as it did, then removed (`RetiredSettingsCleanup`).
        /// Earlier still, `candidateWindowSize` (retired 2026-09-23) is left in
        /// place, read by nothing; both spellings stay reserved.

        /// The candidate window's primary text size, in points: a paired
        /// cell's leading line and a one-script cell's only one. desktop-core
        /// `keys::HANJI_FONT_SIZE`, whose spelling it keeps; the default is
        /// macOS's own, the former Standard step
        /// (`CandidateAppearance.defaultPrimaryFontSize`).
        static let primaryFontSize = SettingsKey(
            name: "hanjiFontSize",
            defaultValue: Int(CandidateAppearance.defaultPrimaryFontSize),
        )

        /// The secondary text size: a paired cell's other line. desktop-core
        /// `keys::ROMAN_FONT_SIZE`.
        static let secondaryFontSize = SettingsKey(
            name: "romanFontSize",
            defaultValue: Int(CandidateAppearance.defaultSecondaryFontSize),
        )

        /// The air around the text, a cell's side padding in points. Absent
        /// follows the primary size — the native window. desktop-core
        /// `keys::CANDIDATE_WINDOW_PADDING`; unlike Linux's, absent is not a
        /// fixed number, so the default carried here is never read.
        static let candidatePadding = SettingsKey(
            name: "candidateWindowPadding",
            defaultValue: 0,
        )

        /// The window's corner radius in points. Absent is the native radius
        /// (Sequoia's 6pt, Tahoe's capsule). desktop-core
        /// `keys::CANDIDATE_CORNER_RADIUS`; the default is never read.
        static let candidateCornerRadius = SettingsKey(
            name: "candidateCornerRadius",
            defaultValue: 0,
        )

        /// How full the highlight is, 0–100. Absent is the native highlight
        /// (Sequoia's row bar, Tahoe's inset pill). desktop-core
        /// `keys::CANDIDATE_HIGHLIGHT_FILL`; the default is never read.
        static let candidateHighlightFill = SettingsKey(
            name: "candidateHighlightFill",
            defaultValue: 0,
        )

        /// Which colors the candidate window paints. desktop-core
        /// `keys::CANDIDATE_COLOR_THEME`'s key, with macOS's own value set
        /// (`CandidateColorTheme`); `default` is the native window.
        static let candidateColorTheme = SettingsKey(
            name: "candidateColorTheme",
            defaultValue: CandidateColorTheme.default,
        )

        /// Whether the custom theme keeps the native material behind its
        /// background color (`CandidateAppearance.isTranslucent`). Off paints
        /// the color opaque, as Linux does. macOS-only: Linux's window has no
        /// material to keep.
        static let isCandidateBackgroundTranslucent = SettingsKey(
            name: "candidateTranslucentBackground",
            defaultValue: false,
        )

        /// `#RRGGBB`, read while the color theme is custom; a hand-edited value
        /// that is not six hex digits reads as the default. desktop-core's
        /// four `keys::CANDIDATE_*_COLOR`, and their defaults.
        static let candidateTextColor = SettingsKey(
            name: "candidateTextColor",
            defaultValue: CandidateColors.stored(CandidateColors.customDefaults.text),
        )
        static let candidateSelectedTextColor = SettingsKey(
            name: "candidateSelectedTextColor",
            defaultValue: CandidateColors.stored(CandidateColors.customDefaults.selectedText),
        )
        static let candidateBackgroundColor = SettingsKey(
            name: "candidateBackgroundColor",
            defaultValue: CandidateColors.stored(CandidateColors.customDefaults.background),
        )
        static let candidateSelectedBackgroundColor = SettingsKey(
            name: "candidateSelectedBackgroundColor",
            defaultValue: CandidateColors.stored(CandidateColors.customDefaults.selectedBackground),
        )

        /// Which typeface the candidate window draws in. The key spelling is
        /// iOS's (`SharedSettings.swift`) like the rest of this enum, but the
        /// DEFAULT is macOS's own: a Mac starts on the system font
        /// (USER 2026-08-23) where iOS starts on Open Huninn. A future settings
        /// transfer must therefore carry the value a user explicitly stored,
        /// never a source platform's resolved default — materializing iOS's
        /// would silently put Open Huninn on a Mac.
        static let fontType = SettingsKey(
            name: "fontType",
            defaultValue: CandidateFontChoice.system,
        )

        /// Which typeface the user added the candidate window is set in, by the
        /// file name `CustomFontLibrary` stores it as. Read only while
        /// `fontType` holds `CandidateFontSelection.customRawValue`; the two are
        /// written separately, so every reader tolerates one without the other.
        ///
        /// macOS-only, and NOT part of the iOS schema alignment the keys above
        /// keep: a phone keyboard has no font library to name. A file name is
        /// also local by nature — a settings transfer carries the preference,
        /// never the typeface.
        static let customFontFile = SettingsKey(
            name: "customFontFile",
            defaultValue: "",
        )

        /// Which OS-installed family the candidate window is set in, by the
        /// name the OS reports. Read only while `fontType` holds
        /// `CandidateFontSelection.installedRawValue`; the same two-key shape
        /// as `customFontFile`, and its own key rather than that one because a
        /// family name is not a file name — the Windows reader treats
        /// `customFontFile` as a path component. macOS-only, and local like a
        /// file name: the same family may not exist on another machine.
        static let installedFontFamily = SettingsKey(
            name: "installedFontFamily",
            defaultValue: "",
        )

        /// Which weight of `installedFontFamily` the candidate window is set
        /// in, by the face's style name ("Light", "Bold", "W3"). Read only
        /// beside an installed family; "" is the family's default face — what
        /// every installed selection drew before this key existed. Local like
        /// the family. Mirrors `INSTALLED_FONT_FACE` in desktop-core's
        /// `settings/keys.rs`.
        static let installedFontFace = SettingsKey(
            name: "installedFontFace",
            defaultValue: "",
        )

        /// The romanization typeface, the same four-key shape as the four
        /// above, which are the Hanji typeface. Absent `romanFontType` is
        /// "the Hanji typeface": every install drew both scripts in one face
        /// before the two were split, and keeps doing so until a romanization
        /// face is picked. macOS-only, like the library it names; Linux keeps
        /// a fontconfig family name in `romanFontFamily` instead.
        static let romanFontType = SettingsKey(name: "romanFontType", defaultValue: "")
        static let romanCustomFontFile = SettingsKey(name: "romanCustomFontFile", defaultValue: "")
        static let romanInstalledFontFamily = SettingsKey(name: "romanInstalledFontFamily", defaultValue: "")
        static let romanInstalledFontFace = SettingsKey(name: "romanInstalledFontFace", defaultValue: "")

        /// Which keys type a tone, and so which keys pick a candidate
        /// (`ToneInputScheme`). macOS-only: the phone keyboards have a tone
        /// row of their own and no slot keys, so the default is desktop-core's
        /// (`keys::TONE_INPUT_SCHEME`, held equal by `DesktopCoreRuntimeTests`)
        /// rather than the shared `EngineSettings.defaults`.
        static let toneInputScheme = SettingsKey(
            name: "toneInputScheme",
            defaultValue: ToneInputScheme.standard,
        )

        /// Whether the candidate window is shown at all. Off means no fetch
        /// and no window — the user types romanization and Space / Return
        /// write it as typed (USER 2026-09-08: "for users who just want to type"). macOS-only
        /// like `toneInputScheme`: a phone keyboard's candidate bar is the
        /// keyboard, so the default is desktop-core's
        /// (`keys::IS_CANDIDATE_WINDOW_ENABLED`) rather than the shared
        /// `EngineSettings.defaults`.
        static let isCandidateWindowEnabled = SettingsKey(
            name: "candidateWindowEnabled",
            defaultValue: true,
        )

        /// The per-field composing chords are keyed by the name desktop-core
        /// gives each field (`ComposingShortcuts.Row.Field.settingsKey`) rather
        /// than named here one by one: the core's roster is the source of truth
        /// for which of them exist, and a second list would be one an action
        /// could be added to only one of.
        ///
        /// On a first field an absent key means "never touched" and reads as
        /// the action's default; a stored empty string means the user cleared
        /// it, which is why the two cannot be collapsed. A second field ships
        /// empty, so both read as empty there.
        static let clearedComposingChord = ""
    }

    /// The domain this store reads — also what the core back end builds each
    /// request's settings snapshot from.
    let userDefaults: UserDefaults

    /// The suite is injectable so a test can run against its own domain rather
    /// than the one the user's real settings live in.
    init(userDefaults: UserDefaults = .standard) {
        self.userDefaults = userDefaults
    }

    /// A setting stored as the raw value of a `String`-backed enum, read fresh
    /// on every access like the rest of the store so a change in the settings
    /// window applies to the very next keystroke.
    ///
    /// A stored value the type does not name — a hand-edited `defaults write`,
    /// or a choice a future version removes — reads as the default rather than
    /// leaving the reader with nothing.
    private func choice<Value: RawRepresentable>(_ key: SettingsKey<Value>) -> Value
        where Value.RawValue == String
    {
        userDefaults.string(forKey: key.name).flatMap(Value.init(rawValue:)) ?? key.defaultValue
    }

    /// The candidate window's layout.
    var candidateLayout: CandidateLayout {
        choice(Keys.candidateLayout)
    }

    /// A stored integer, or nil when the key was never written —
    /// `object(forKey:)` for the reason `bool(_:)` gives.
    private func storedInt(_ key: SettingsKey<Int>) -> Int? {
        (userDefaults.object(forKey: key.name) as? NSNumber)?.intValue
    }

    private func clamped(_ value: Int, to range: ClosedRange<Int>) -> Int {
        min(max(value, range.lowerBound), range.upperBound)
    }

    /// The candidate window's color theme.
    var candidateColorTheme: CandidateColorTheme {
        choice(Keys.candidateColorTheme)
    }

    /// The four colors the custom theme paints, from the four color keys.
    var customCandidateColors: CandidateColors {
        func rgb(_ key: SettingsKey<String>) -> UInt32 {
            CandidateColors.rgb(fromStored: string(key)) ?? CandidateColors.rgb(fromStored: key.defaultValue) ?? 0
        }
        return CandidateColors(
            text: rgb(Keys.candidateTextColor),
            selectedText: rgb(Keys.candidateSelectedTextColor),
            background: rgb(Keys.candidateBackgroundColor),
            selectedBackground: rgb(Keys.candidateSelectedBackgroundColor),
        )
    }

    /// The colors the candidate window paints, or nil for the native window:
    /// only the custom theme paints its own.
    var candidateColors: CandidateColors? {
        candidateColorTheme == .custom ? customCandidateColors : nil
    }

    /// The Appearance pane's sizes, chrome and colors, as the candidate
    /// window renders them. A stored size outside its row's range is clamped
    /// to it, as desktop-core clamps a hand edit.
    var candidateAppearance: CandidateAppearance {
        let primary = clamped(storedInt(Keys.primaryFontSize) ?? Keys.primaryFontSize.defaultValue, to: CandidateAppearance.fontSizeRange)
        let secondary = clamped(
            storedInt(Keys.secondaryFontSize) ?? Keys.secondaryFontSize.defaultValue,
            to: CandidateAppearance.fontSizeRange,
        )
        return CandidateAppearance(
            primaryFontSize: CGFloat(primary),
            secondaryFontSize: CGFloat(secondary),
            // The stored swap is the effective one wherever it matters here:
            // only Hanji–Romanization Pairing draws paired cells, and it is the
            // one display that keeps the swap (§42).
            hanjiLeads: storedIsHanjiFirst,
            padding: storedInt(Keys.candidatePadding).map { CGFloat(clamped($0, to: CandidateAppearance.chromeRange)) },
            cornerRadius: storedInt(Keys.candidateCornerRadius)
                .map { CGFloat(clamped($0, to: CandidateAppearance.chromeRange)) },
            highlightFill: storedInt(Keys.candidateHighlightFill)
                .map { clamped($0, to: CandidateAppearance.highlightFillRange) },
            colors: candidateColors,
            isTranslucent: bool(Keys.isCandidateBackgroundTranslucent),
        )
    }

    /// The Hanji typeface selection as stored, decoded from its four keys.
    var storedFontSelection: StoredFontSelection {
        StoredFontSelection(
            fontType: userDefaults.string(forKey: Keys.fontType.name) ?? Keys.fontType.defaultValue.rawValue,
            customFontFile: userDefaults.string(forKey: Keys.customFontFile.name) ?? "",
            installedFontFamily: userDefaults.string(forKey: Keys.installedFontFamily.name) ?? "",
            installedFontFace: userDefaults.string(forKey: Keys.installedFontFace.name) ?? "",
        )
    }

    /// The romanization typeface selection as stored, or nil while none was
    /// picked — both scripts then draw in the Hanji typeface.
    var storedRomanFontSelection: StoredFontSelection? {
        .roman(
            fontType: userDefaults.string(forKey: Keys.romanFontType.name),
            customFontFile: userDefaults.string(forKey: Keys.romanCustomFontFile.name),
            installedFontFamily: userDefaults.string(forKey: Keys.romanInstalledFontFamily.name),
            installedFontFace: userDefaults.string(forKey: Keys.romanInstalledFontFace.name),
        )
    }

    /// Stores `selection` as the romanization typeface, or — nil — puts the
    /// romanization back on the Hanji typeface. The four keys are written
    /// together, as `FontManagementPage` writes the Hanji four.
    func setStoredRomanFontSelection(_ selection: StoredFontSelection?) {
        guard let selection else {
            removeStoredValues(
                Keys.romanFontType.name, Keys.romanCustomFontFile.name,
                Keys.romanInstalledFontFamily.name, Keys.romanInstalledFontFace.name,
            )
            return
        }
        userDefaults.set(selection.fontType, forKey: Keys.romanFontType.name)
        userDefaults.set(selection.customFontFile, forKey: Keys.romanCustomFontFile.name)
        userDefaults.set(selection.installedFontFamily, forKey: Keys.romanInstalledFontFamily.name)
        userDefaults.set(selection.installedFontFace, forKey: Keys.romanInstalledFontFace.name)
    }

    /// The candidate window's Hanji typeface, resolved.
    ///
    /// A stored custom file is honoured only while it is in the library AND
    /// activates, and a stored installed family only while the OS still has
    /// it: a font that has gone missing renders in the system face rather than
    /// in nothing, and the stored preference is left alone — reading a setting
    /// must not erase the user's choice, and the file or the family may be back
    /// (an external volume, a restore, a reinstall) before they next look.
    ///
    /// A READ, and only a read: what activates a typeface is `CustomFontLibrary
    /// .activate`, called at launch (`AppDelegate`) and when the picker's
    /// selection changes (`FontManagementPage`). The candidate window reads
    /// this on every show, and a read that registered fonts would put Core Text
    /// on the path to a keystroke's candidates. The existence checks are memo
    /// hits after the first show (`RegisteredFace`).
    @MainActor
    var candidateFontSelection: CandidateFontSelection {
        Self.resolved(storedFontSelection)
    }

    /// The romanization typeface, resolved the same way, or nil for "the
    /// Hanji typeface".
    @MainActor
    var romanFontSelection: CandidateFontSelection? {
        storedRomanFontSelection.map(Self.resolved)
    }

    @MainActor
    private static func resolved(_ stored: StoredFontSelection) -> CandidateFontSelection {
        switch stored {
        case let .builtIn(choice):
            return .builtIn(choice)
        case let .customFile(fileName):
            guard let font = CustomFontLibrary.shared.activatedFont(fileName: fileName) else { return .default }
            return .custom(font)
        case let .installedFamily(family, face):
            guard RegisteredFace.isRegistered(.family(family)) else { return .default }
            // A weight the family no longer has draws its default face, the
            // preference kept — the family is there, so it is not missing.
            guard face.isEmpty || RegisteredFace.isRegistered(.face(family: family, style: face)) else {
                return .installed(family: family, face: "")
            }
            return .installed(family: family, face: face)
        }
    }

    /// The metrics the candidate window renders at. The one place the
    /// Appearance pane's settings and the two typefaces are resolved together,
    /// so no caller has to know how many settings the window is drawn from.
    @MainActor
    var candidateMetrics: CandidateMetrics {
        CandidateMetrics(
            appearance: candidateAppearance,
            fontSelection: candidateFontSelection,
            romanFontSelection: romanFontSelection,
            drawsShiftedSlotKeys: candidateSlotKeySet.hasShiftedLabels,
        )
    }

    /// Which keys type a tone, and so which keys pick a candidate.
    var toneInputScheme: ToneInputScheme {
        choice(Keys.toneInputScheme)
    }

    /// The user's romanization layout, kept while TPS uses fixed positions.
    var keyboardLayout: KeyboardLayout {
        choice(Keys.keyboardLayout)
    }

    /// Stored Sok-phah (速拍) toggle (roadmap D12). Masked off under TPS via
    /// `isTypingSokphah`.
    var isSokphahEnabled: Bool {
        get { bool(Keys.isSokphahEnabled) }
        set { userDefaults.set(newValue, forKey: Keys.isSokphahEnabled.name) }
    }

    /// Whether Sok-phah is active right now: enabled and not masked by TPS.
    /// CROSS-PLATFORM INVARIANT — mirrors desktop-core
    /// `SettingsDocument::is_typing_sokphah`.
    var isTypingSokphah: Bool {
        inputMode != .tps && isSokphahEnabled
    }

    /// The keys that pick a candidate, as the window labels them: shifted
    /// letters under TPS direct candidate window mode, digits under on-demand
    /// TPS, `1`…`9` under Sok-phah (for focused selection and the symbol
    /// picker — passive Sok-phah labels are overridden per candidate list in
    /// `windowContent`), and otherwise the tone scheme's keys, less `f` while
    /// Type - with f gives it the hyphen.
    /// CROSS-PLATFORM INVARIANT — mirrors desktop-core
    /// `ComposingKeyBindings::slot_key_set`, which decides which key picks;
    /// drift draws a key beside a candidate that does not pick it.
    var candidateSlotKeySet: CandidateSlotKeySet {
        if inputMode == .tps {
            return isTpsDirectCandidateWindowEnabled && isCandidateWindowEnabled
                ? .tpsShiftedLetters
                : .tpsDigits
        }
        if isTypingSokphah {
            return .digits
        }
        let set = toneInputScheme.slotKeySet
        return set == .bareKeys && bool(Keys.isFHyphenEnabled) ? .bareKeysWithoutF : set
    }

    /// Whether the candidate window is shown at all. Read by the controller's
    /// fetch paths, never by the engine — the composition itself is unchanged.
    var isCandidateWindowEnabled: Bool {
        bool(Keys.isCandidateWindowEnabled)
    }

    /// Whether the mini keyboard should be up, whatever the mode.
    var isTpsKeyboardShown: Bool {
        get { bool(Keys.isTpsKeyboardShown) }
        set { userDefaults.set(newValue, forKey: Keys.isTpsKeyboardShown.name) }
    }

    /// Where the user left the mini keyboard and at what size. Stored in the
    /// units of desktop-core `MiniKeyboardPlacement::store`.
    var miniKeyboardPlacement: MiniKeyboardPlacement {
        get {
            func share(_ key: SettingsKey<Int>) -> CGFloat? {
                let stored = storedInt(key) ?? key.defaultValue
                return stored >= 0 ? min(CGFloat(stored) / 10000, 1) : nil
            }
            var shares: CGPoint?
            if let x = share(Keys.miniKeyboardX), let y = share(Keys.miniKeyboardY) {
                shares = CGPoint(x: x, y: y)
            }
            let percent = storedInt(Keys.miniKeyboardScale) ?? Keys.miniKeyboardScale.defaultValue
            return MiniKeyboardPlacement(shares: shares, scale: CGFloat(percent) / 100)
        }
        set {
            if let shares = newValue.shares {
                userDefaults.set(Int((shares.x * 10000).rounded()), forKey: Keys.miniKeyboardX.name)
                userDefaults.set(Int((shares.y * 10000).rounded()), forKey: Keys.miniKeyboardY.name)
            }
            userDefaults.set(Int((newValue.scale * 100).rounded()), forKey: Keys.miniKeyboardScale.name)
        }
    }

    /// The user's wish for the Telex guide, whatever the mode.
    var isTelexGuideShown: Bool {
        get { bool(Keys.isTelexGuideShown) }
        set { userDefaults.set(newValue, forKey: Keys.isTelexGuideShown.name) }
    }

    /// Whether the Telex guide should be up: asked for, and neither TPS nor
    /// Sok-phah, neither of which types Telex keys.
    /// CROSS-PLATFORM INVARIANT — mirrors desktop-core
    /// `SettingsDocument::is_telex_guide_wanted`.
    var isTelexGuideWanted: Bool {
        inputMode != .tps && !isTypingSokphah && isTelexGuideShown
    }

    /// The symbol picker's recent picks, as stored; desktop-core normalizes
    /// them where it reads them (`KeyRules.symbolPickerSymbols`).
    var recentSymbols: [String] {
        stringArray(Keys.recentSymbols)
    }

    /// Moves `symbol` to the front of the recent picks, through the core's
    /// one writer (`KeyRules.notingRecentSymbol`). Re-picking the front
    /// symbol writes nothing.
    func noteRecentSymbol(_ symbol: String) {
        guard let after = KeyRules.notingRecentSymbol(symbol, in: recentSymbols) else { return }
        userDefaults.set(after, forKey: Keys.recentSymbols.name)
    }

    /// Records `chord` on `field`, or clears the field when it is nil.
    func setComposingChord(_ chord: ComposingKeyChord?, for field: ComposingShortcuts.Row.Field) {
        userDefaults.set(
            chord?.rawValue ?? Keys.clearedComposingChord,
            forKey: field.settingsKey,
        )
    }

    /// Puts every key the shortcuts pane owns on this side back to shipped state.
    ///
    /// Removes the stored values rather than writing the defaults over them, which
    /// is the difference between "never touched" and "cleared": a written-through
    /// default would be indistinguishable from a chord the user chose, and would
    /// pin this version's default onto an install that a later version means to
    /// move. The global half of the pane is `KeyboardShortcuts`' own registry and
    /// is restored by its `reset`, which writes each name's initial shortcut back.
    func resetComposingShortcuts(_ shortcuts: ComposingShortcuts) {
        for field in shortcuts.rows.flatMap(\.fields) {
            userDefaults.removeObject(forKey: field.settingsKey)
        }
    }

    /// Puts every key the Appearance pane owns back to shipped state.
    ///
    /// Removes the stored values rather than writing the defaults over them,
    /// for the reason `resetComposingShortcuts` states: a written-through
    /// default is indistinguishable from a value the user chose, and would pin
    /// this version's default onto an install a later version means to move.
    func resetAppearanceSettings() {
        removeStoredValues(
            // This list is desktop-core's `APPEARANCE_KEYS`, in its order,
            // plus the macOS-only `candidateTranslucentBackground`, which
            // desktop-core has no key for. Two of them are retired here —
            // the light / dark choice and the one size knob — and cleared
            // for a value a hand edit wrote back after the launch sweep
            // (`RetiredSettingsCleanup`).
            "candidateAppearanceMode",
            Keys.candidateLayout.name,
            Keys.candidateDisplayMode.name,
            "candidateTextSize",
            Keys.primaryFontSize.name,
            Keys.secondaryFontSize.name,
            // Linux's fontconfig family names. This pane does not show them;
            // a shared settings file still clears them here.
            "hanjiFontFamily",
            "romanFontFamily",
            Keys.candidateCornerRadius.name,
            Keys.candidatePadding.name,
            Keys.candidateHighlightFill.name,
            Keys.candidateColorTheme.name,
            Keys.isCandidateBackgroundTranslucent.name,
            Keys.candidateTextColor.name,
            Keys.candidateSelectedTextColor.name,
            Keys.candidateBackgroundColor.name,
            Keys.candidateSelectedBackgroundColor.name,
            // Linux's system candidate window switch; a shared settings file
            // still clears it here.
            "systemCandidateWindow",
        )
    }

    /// Puts the color theme back to Default and clears Custom's colors and
    /// Translucent Background — the Appearance pane's Custom colors sheet's
    /// Reset Colors. Removed rather than written, like
    /// `resetAppearanceSettings`.
    func resetCandidateColors() {
        removeStoredValues(
            Keys.candidateColorTheme.name,
            Keys.isCandidateBackgroundTranslucent.name,
            Keys.candidateTextColor.name,
            Keys.candidateSelectedTextColor.name,
            Keys.candidateBackgroundColor.name,
            Keys.candidateSelectedBackgroundColor.name,
        )
    }

    /// Puts every input setting the General pane owns back to shipped state — the
    /// romanization, the tone keys, the output script and the four switches.
    /// Removed rather than written, like `resetAppearanceSettings`, and
    /// spelled out like `resetDictionarySources`. The display language stays
    /// as chosen (USER 2026-09-20: the reset must not switch the UI language
    /// under the user); the update bookkeeping and the remembered pane are
    /// not settings of the user's and are left alone too.
    func resetGeneralSettings() {
        removeStoredValues(
            Keys.inputMode.name,
            Keys.keyboardLayout.name,
            Keys.lastRomanizationMode.name,
            Keys.isTpsKeyboardShown.name,
            Keys.miniKeyboardX.name,
            Keys.miniKeyboardY.name,
            Keys.miniKeyboardScale.name,
            Keys.isTelexGuideShown.name,
            Keys.toneInputScheme.name,
            Keys.isHanLoMixedEnabled.name,
            Keys.isCAffricateEnabled.name,
            Keys.isFHyphenEnabled.name,
            Keys.isTpsAutoCorrectEnabled.name,
            Keys.isTpsAcPalatalizationEnabled.name,
            Keys.isTpsAcStopPEnabled.name,
            Keys.isTpsAcStopTEnabled.name,
            Keys.isTpsAcStopKEnabled.name,
            Keys.isTpsAcStopHEnabled.name,
            Keys.isTpsAcNasalMEnabled.name,
            Keys.isTpsAcNasalNEnabled.name,
            Keys.isTpsAcNasalNgEnabled.name,
            Keys.isTpsAcNasalSyllabicNgEnabled.name,
            Keys.isTpsAcSyllabicMAfterInitialEnabled.name,
            Keys.isTpsAcSyllabicNAfterInitialEnabled.name,
            Keys.isTpsAcSyllabicNgAfterInitialEnabled.name,
            Keys.isTpsAcSyllabicMBeforeToneEnabled.name,
            Keys.isTpsAcSyllabicNgBeforeToneEnabled.name,
            Keys.isTpsAcNasalizedDiphthongEnabled.name,
            Keys.isTpsAcToneEightDotEnabled.name,
            Keys.isTpsManualConversionEnabled.name,
            Keys.isTpsManualConversionInnVariantEnabled.name,
            Keys.isTpsDirectCandidateWindowEnabled.name,
            Keys.isSokphahEnabled.name,
            Keys.isHanjiFirst.name,
            Keys.isOutputBothScripts.name,
            Keys.isAutoSpaceEnabled.name,
            Keys.isHanLoAutoSpaceEnabled.name,
            Keys.isHanLoInWordHyphenEnabled.name,
            Keys.isCandidateWindowEnabled.name,
            Keys.isLiteralRomanCandidateEnabled.name,
            Keys.syllableSeparator.name,
            Keys.isNasalMarkerUppercaseEnabled.name,
            Keys.nasalMarkerCaseMode.name,
            Keys.isKhinsiannInHanjiEnabled.name,
        )
    }

    /// Puts every toggle the Manage Dictionaries pane owns back to shipped state, the
    /// master sources and the accent subcollections alike.
    ///
    /// Removed rather than written, like `resetAppearanceSettings`.
    ///
    /// The roster is spelled out because each toggle is its own typed key;
    /// it mirrors the source keys in `Keys` and has to keep mirroring them — a
    /// source added there and forgotten here is a row this button visibly does
    /// not restore.
    func resetDictionarySources() {
        removeStoredValues(
            Keys.isKautianEnabled.name,
            Keys.isTaigitvEnabled.name,
            Keys.isKunggeEnabled.name,
            Keys.isSttiEnabled.name,
            Keys.isItaigiEnabled.name,
            Keys.isTaijitEnabled.name,
            Keys.isTaihoaEnabled.name,
            Keys.isSitbutEnabled.name,
            Keys.isVariantEnabled.name,
            Keys.isKhiinEnabled.name,
            Keys.isKhpooEnabled.name,
            Keys.isLkkEnabled.name,
            Keys.isDevEnabled.name,
            Keys.isKautianAccentLukangEnabled.name,
            Keys.isKautianAccentSansiaEnabled.name,
            Keys.isKautianAccentTaipakEnabled.name,
            Keys.isKautianAccentGilanEnabled.name,
            Keys.isKautianAccentTainanEnabled.name,
            Keys.isKautianAccentKaohsiungEnabled.name,
            Keys.isKautianAccentKinmenEnabled.name,
            Keys.isKautianAccentMakungEnabled.name,
            Keys.isKautianAccentSintikEnabled.name,
            Keys.isKautianAccentTaichungEnabled.name,
            Keys.isKautianNameAppendixEnabled.name,
            Keys.isKautianAltReadingEnabled.name,
        )
    }

    /// Puts `names` back to "never touched".
    ///
    /// Removing rather than writing the default over them is the rule every
    /// reset here follows: a written-through default is indistinguishable from
    /// a value the user chose, and would pin this version's default onto an
    /// install a later version means to move.
    private func removeStoredValues(_ names: String...) {
        for name in names {
            userDefaults.removeObject(forKey: name)
        }
    }

    /// The romanization being typed. Written as well as read, which is what
    /// keeps it out of the run of read-only choices above.
    var inputMode: InputMode {
        choice(Keys.inputMode)
    }

    /// Moves the input mode as `request` asks, through desktop-core's one
    /// mode writer (`SettingsDocument::switch_input_mode`, asked by
    /// `KeyRules.switchInputMode`), and stores what it answers — the
    /// romanization to come back to first, then the mode. Answers the mode
    /// now in force; nil, writing nothing, when the core gave no answer.
    @discardableResult
    func switchInputMode(_ request: InputModeSwitch) -> InputMode? {
        guard let answer = KeyRules.switchInputMode(
            request,
            inputMode: userDefaults.string(forKey: Keys.inputMode.name) ?? "",
            lastRomanizationMode: userDefaults.string(forKey: Keys.lastRomanizationMode.name) ?? "",
        ) else { return nil }
        if let lastRomanizationMode = answer.lastRomanizationMode {
            userDefaults.set(lastRomanizationMode.rawValue, forKey: Keys.lastRomanizationMode.name)
        }
        userDefaults.set(answer.inputMode.rawValue, forKey: Keys.inputMode.name)
        return answer.inputMode
    }

    /// Projected top-level input method derived from `inputMode` and `isSokphahEnabled`.
    var inputMethod: GeneralInputMethod {
        if inputMode == .tps {
            return .tps
        }
        return isSokphahEnabled ? .sokphah : .romanization
    }

    /// Romanization shown by the General picker: the active romanization, or
    /// the remembered `lastRomanizationMode` while TPS is active.
    var displayedRomanization: RomanizationScript {
        if inputMode != .tps {
            return inputMode == .poj ? .poj : .tl
        }
        return userDefaults.string(forKey: Keys.lastRomanizationMode.name) == InputMode.poj.rawValue ? .poj : .tl
    }

    /// Switches the projected `Input Method` picker while preserving
    /// `lastRomanizationMode` and `isSokphahEnabled` across trips through TPS.
    @discardableResult
    func setInputMethod(_ method: GeneralInputMethod) -> InputMode? {
        switch method {
        case .tps:
            if inputMode == .tps {
                return .tps
            }
            return switchInputMode(.pick(.tps))
        case .romanization:
            isSokphahEnabled = false
            if inputMode == .tps {
                return switchInputMode(.toggleTps)
            }
            return inputMode
        case .sokphah:
            isSokphahEnabled = true
            if inputMode == .tps {
                return switchInputMode(.toggleTps)
            }
            return inputMode
        }
    }

    /// Switches the projected `Romanization` picker: updates `inputMode`
    /// directly when typing romanization, or updates `lastRomanizationMode`
    /// without leaving TPS.
    @discardableResult
    func setRomanization(_ script: RomanizationScript) -> InputMode? {
        if inputMode == .tps {
            userDefaults.set(script.inputMode.rawValue, forKey: Keys.lastRomanizationMode.name)
            return .tps
        }
        return switchInputMode(.pick(script.inputMode))
    }

    /// The pane the settings window shows. Written as well as read, because a
    /// caller that opens the window ON a pane — the Check for Updates row, which needs
    /// General — moves it there: the window binds this key with `@AppStorage`, so
    /// a write lands even while it is already open. Left alone by the doorway
    /// row and its chord, which is what reopens the window where the user was.
    var selectedSettingsPane: SettingsPane {
        get { choice(Keys.selectedSettingsPane) }
        set { userDefaults.set(newValue.rawValue, forKey: Keys.selectedSettingsPane.name) }
    }

    /// The kind the Learning Records page reopens on.
    var learningRecordsKind: Taigi_DesktopShell_LearningRecordKind {
        get { spelledChoice(Keys.learningRecordsKind, UserDataRules.learningRecordKindSpellings) }
        set {
            setSpelledChoice(newValue, Keys.learningRecordsKind, UserDataRules.learningRecordKindSpellings)
        }
    }

    /// The order the Learning Records page reopens on.
    var learningRecordsOrder: Taigi_DesktopShell_LearningRecordOrder {
        get { spelledChoice(Keys.learningRecordsOrder, UserDataRules.learningRecordOrderSpellings) }
        set {
            setSpelledChoice(newValue, Keys.learningRecordsOrder, UserDataRules.learningRecordOrderSpellings)
        }
    }

    /// Reads a stored 64-bit integer, or `nil` when absent or not an integer
    /// (rejecting `Bool` and floating-point `NSNumber`s, which Foundation
    /// otherwise bridges as integers).
    static func storedInt64(forKey name: String, in userDefaults: UserDefaults) -> Int64? {
        guard let number = userDefaults.object(forKey: name) as? NSNumber,
              CFGetTypeID(number) != CFBooleanGetTypeID(),
              !CFNumberIsFloatType(number)
        else { return nil }
        return number.int64Value
    }

    static let learningPauseDurationMinutes = 30
    // CROSS-PLATFORM INVARIANT — mirrors desktop-core settings::learning_pause::PAUSE_DURATION_MS.
    static let learningPauseDurationMs: Int64 = Int64(learningPauseDurationMinutes) * 60 * 1000

    /// The stored Unix epoch ms deadline until which learning writes are paused,
    /// or `0` when inactive.
    var learningPausedUntilMs: Int64 {
        get { Self.storedInt64(forKey: Keys.learningPausedUntilMs.name, in: userDefaults) ?? Keys.learningPausedUntilMs.defaultValue }
        set { userDefaults.set(newValue, forKey: Keys.learningPausedUntilMs.name) }
    }

    /// Whether adaptive learning writes are manually paused indefinitely.
    var isLearningManuallyPaused: Bool {
        get { bool(Keys.isLearningPaused) }
        set { userDefaults.set(newValue, forKey: Keys.isLearningPaused.name) }
    }

    /// Milliseconds left in a timed pause with deadline `pausedUntilMs` at
    /// `nowMs`, or `0` when inactive, expired, or farther ahead than
    /// `learningPauseDurationMs` (e.g. clock stepped backward).
    static func learningPauseRemainingMs(pausedUntilMs: Int64, at nowMs: Int64) -> Int64 {
        let (diff, overflow) = pausedUntilMs.subtractingReportingOverflow(nowMs)
        guard !overflow, diff > 0, diff <= learningPauseDurationMs else {
            return 0
        }
        return diff
    }

    /// Whole minutes left in a timed pause with deadline `pausedUntilMs` at
    /// `nowMs`, rounded up (`1...30`, never `0`), or `nil` when inactive or expired.
    static func learningPauseRemainingMinutes(pausedUntilMs: Int64, at nowMs: Int64) -> Int? {
        let remainingMs = learningPauseRemainingMs(pausedUntilMs: pausedUntilMs, at: nowMs)
        guard remainingMs > 0 else { return nil }
        return Int((remainingMs + 59999) / 60000)
    }

    /// Effective 3-state pause mode derived from the two stored keys at `nowMs`.
    static func learningPauseMode(
        manuallyPaused: Bool,
        pausedUntilMs: Int64,
        at nowMs: Int64,
    ) -> LearningPauseMode {
        if manuallyPaused {
            return .untilTurnedOff
        }
        return learningPauseRemainingMs(pausedUntilMs: pausedUntilMs, at: nowMs) > 0 ? .thirtyMinutes : .off
    }

    /// Milliseconds left in the current timed pause at `nowMs`, or `0` when
    /// inactive, expired, or farther ahead than `learningPauseDurationMs`.
    func learningPauseRemainingMs(at nowMs: Int64) -> Int64 {
        Self.learningPauseRemainingMs(pausedUntilMs: learningPausedUntilMs, at: nowMs)
    }

    /// Whether adaptive learning writes are paused at `nowMs` (manually or via
    /// an active timed pause).
    func isLearningPaused(at nowMs: Int64) -> Bool {
        isLearningManuallyPaused || learningPauseRemainingMs(at: nowMs) > 0
    }

    /// Whole minutes left in the current timed pause, rounded up (`1...30`,
    /// never `0`), or `nil` when inactive or expired.
    func learningPauseRemainingMinutes(at nowMs: Int64) -> Int? {
        Self.learningPauseRemainingMinutes(pausedUntilMs: learningPausedUntilMs, at: nowMs)
    }

    /// Current 3-state pause mode at `nowMs`.
    func learningPauseMode(at nowMs: Int64) -> LearningPauseMode {
        Self.learningPauseMode(
            manuallyPaused: isLearningManuallyPaused,
            pausedUntilMs: learningPausedUntilMs,
            at: nowMs,
        )
    }

    /// Starts (or restarts) a 30-minute learning pause beginning at `nowMs`.
    func pauseLearning(at nowMs: Int64) {
        let (until, overflow) = nowMs.addingReportingOverflow(Self.learningPauseDurationMs)
        learningPausedUntilMs = overflow ? Int64.max : until
    }

    /// Resumes adaptive learning immediately by clearing both stored pause keys.
    func resumeLearning() {
        userDefaults.removeObject(forKey: Keys.isLearningPaused.name)
        userDefaults.removeObject(forKey: Keys.learningPausedUntilMs.name)
    }

    /// Applies the selected 3-state pause mode at `nowMs`, clearing the
    /// opposing key so manual and timed states never conflict.
    func setLearningPauseMode(_ mode: LearningPauseMode, at nowMs: Int64) {
        switch mode {
        case .off:
            resumeLearning()
        case .thirtyMinutes:
            userDefaults.removeObject(forKey: Keys.isLearningPaused.name)
            pauseLearning(at: nowMs)
        case .untilTurnedOff:
            userDefaults.removeObject(forKey: Keys.learningPausedUntilMs.name)
            isLearningManuallyPaused = true
        }
    }

    /// `choice(_:)` for a value whose own raw value is not its stored
    /// spelling (a proto enum's integer): `spellings` pairs each value with it.
    private func spelledChoice<Value: Equatable>(
        _ key: SettingsKey<Value>,
        _ spellings: [(value: Value, spelling: String)],
    ) -> Value {
        let stored = userDefaults.string(forKey: key.name)
        return spellings.first { $0.spelling == stored }?.value ?? key.defaultValue
    }

    /// Writes `value`'s spelling; a value `spellings` does not name (a proto
    /// `UNRECOGNIZED`) removes the key, so the default reads back.
    private func setSpelledChoice<Value: Equatable>(
        _ value: Value,
        _ key: SettingsKey<Value>,
        _ spellings: [(value: Value, spelling: String)],
    ) {
        guard !spellings.isEmpty else { return }
        userDefaults.set(spellings.first { $0.value == value }?.spelling, forKey: key.name)
    }

    /// The update-check bookkeeping. Engine-invisible like `displayLanguage`,
    /// and typed here for the same reason: this store is where every defaults
    /// key this app writes gets its one typed accessor.
    var updateNextCheckDate: Date {
        get { date(Keys.updateNextCheckDate) }
        set { userDefaults.set(newValue, forKey: Keys.updateNextCheckDate.name) }
    }

    var updateLastNotifiedVersion: String {
        get { string(Keys.updateLastNotifiedVersion) }
        set { userDefaults.set(newValue, forKey: Keys.updateLastNotifiedVersion.name) }
    }

    var updatePendingManifest: Data? {
        get { userDefaults.data(forKey: Keys.updatePendingManifest.name) }
        set { userDefaults.set(newValue, forKey: Keys.updatePendingManifest.name) }
    }

    var hasOfferedUpdateNotifications: Bool {
        get { bool(Keys.hasOfferedUpdateNotifications) }
        set { userDefaults.set(newValue, forKey: Keys.hasOfferedUpdateNotifications.name) }
    }

    /// How the candidate window renders each `(Hanji, romanization)` pair. Written by
    /// the Appearance pane through `@AppStorage`; the setter is here so a test can
    /// drive the mode the way it drives `inputMode`.
    var candidateDisplayMode: CandidateDisplayMode {
        get { choice(Keys.candidateDisplayMode) }
        set { userDefaults.set(newValue.rawValue, forKey: Keys.candidateDisplayMode.name) }
    }

    /// The candidate settings a shortcut can flip. Typed properties rather than
    /// a raw key write at the call site, so a toggle always goes through the
    /// same never-written-reads-as-default rule its readers use.
    ///
    /// `stored` in the name because these are the raw values and NOT what the
    /// engine composes under: desktop-core derives the effective swap from it
    /// and `candidateDisplayMode` (§42). A gate that read these directly would
    /// apply a swap the romanization-only display has switched off, which is
    /// why the callers are the writers — the shortcut toggle, the General
    /// pane's Output Script picker (through `@AppStorage` on the same key) —
    /// the width below, the paired cells' typefaces (`candidateAppearance`)
    /// and the tests.
    var storedIsHanjiFirst: Bool {
        get { bool(Keys.isHanjiFirst) }
        set { userDefaults.set(newValue, forKey: Keys.isHanjiFirst.name) }
    }

    /// Whether the Hanji/romanization swap changes which candidates exist, not
    /// only how they draw: side by side with romanized words as candidates in
    /// effect, whose romanization twins are listed only when the Hanji leads
    /// (`AppConfig::lists_roman_twins`). Mirrors desktop-core
    /// `global_action::swap_changes_the_list`, which the other desktops run.
    var swapChangesTheList: Bool {
        candidateDisplayMode == .sideBySide && bool(Keys.isHanLoMixedEnabled) && inputMode != .tps
    }

    /// Whether committing a word auto-inserts a trailing space. Read by the
    /// controller's commit paths, never by the engine.
    var isAutoSpaceEnabled: Bool {
        get { bool(Keys.isAutoSpaceEnabled) }
        set { userDefaults.set(newValue, forKey: Keys.isAutoSpaceEnabled.name) }
    }

    var isHanLoAutoSpaceEnabled: Bool {
        get { bool(Keys.isHanLoAutoSpaceEnabled) }
        set { userDefaults.set(newValue, forKey: Keys.isHanLoAutoSpaceEnabled.name) }
    }

    var isHanLoInWordHyphenEnabled: Bool {
        get { bool(Keys.isHanLoInWordHyphenEnabled) }
        set { userDefaults.set(newValue, forKey: Keys.isHanLoInWordHyphenEnabled.name) }
    }

    var isTpsManualConversionEnabled: Bool {
        get { bool(Keys.isTpsManualConversionEnabled) }
        set { userDefaults.set(newValue, forKey: Keys.isTpsManualConversionEnabled.name) }
    }

    var isTpsManualConversionInnVariantEnabled: Bool {
        get { bool(Keys.isTpsManualConversionInnVariantEnabled) }
        set { userDefaults.set(newValue, forKey: Keys.isTpsManualConversionInnVariantEnabled.name) }
    }

    var isTpsDirectCandidateWindowEnabled: Bool {
        get { bool(Keys.isTpsDirectCandidateWindowEnabled) }
        set { userDefaults.set(newValue, forKey: Keys.isTpsDirectCandidateWindowEnabled.name) }
    }

    /// The app UI display language tag. Read as a raw tag rather than a `DisplayLanguage` so a value
    /// naming no language — a hand-edited `defaults write`, or a language a future version removes —
    /// stays readable here and is clamped once, by `DisplayLanguage.fromTag`, at the display boundary.
    var displayLanguage: String {
        get { string(Keys.displayLanguage) }
        set { userDefaults.set(newValue, forKey: Keys.displayLanguage.name) }
    }

    /// Calls `onChange` whenever `key` changes in this store's domain, and answers the observation —
    /// which stays live only as long as the caller holds it.
    ///
    /// Key-value observing rather than `UserDefaults.didChangeNotification`, which only fires for
    /// writes made in this process: the point is to catch the ones made outside it, `defaults write`
    /// included. Live here rather than at the reader so the key and the domain — the two halves that
    /// have to agree — stay in the one type that knows both.
    ///
    /// `onChange` carries no value: it fires on whatever thread performed the write, so a reader has
    /// to hop to its own isolation and re-read anyway, and reading current state beats applying a
    /// value that may already be stale.
    func observeChanges(of key: SettingsKey<some Any>, onChange: @escaping @Sendable () -> Void) -> AnyObject {
        DefaultsKeyObserver(userDefaults: userDefaults, key: key.name, onChange: onChange)
    }

    /// `observeChanges(of:onChange:)` for a main-actor consumer. The hop is
    /// made here, so the caller's closure can capture main-actor state (a
    /// controller, a view) directly — a `@MainActor` closure is `Sendable` by
    /// its isolation, where a plain `[weak self]` in the `@Sendable` form is
    /// not once `self` is a non-`Sendable` class.
    func observeChanges(
        of key: SettingsKey<some Any>,
        onMainActor onChange: @escaping @MainActor () -> Void,
    ) -> AnyObject {
        observeChanges(of: key) { Task { @MainActor in onChange() } }
    }

    /// `observeChanges(of:onMainActor:)` gated by `SelfWriteGuard` so writes
    /// made through `guardState.perform` suppress their own synchronous KVO
    /// callback and invalidate any older queued observation task.
    func observeChanges(
        of key: SettingsKey<some Any>,
        skipping guardState: SelfWriteGuard,
        onMainActor onChange: @escaping @MainActor () -> Void,
    ) -> AnyObject {
        observeChanges(of: key) {
            guard let generation = guardState.beginExternalObservation() else { return }
            Task { @MainActor in
                guard guardState.isCurrent(generation) else { return }
                onChange()
            }
        }
    }

    /// `observeChanges(of:onMainActor:)` that runs synchronously when KVO
    /// fires on the main thread, hopping only when notified off-main.
    func observeChangesImmediatelyIfMain(
        of key: SettingsKey<some Any>,
        onMainActor onChange: @escaping @MainActor () -> Void,
    ) -> AnyObject {
        observeChanges(of: key) {
            if Thread.isMainThread {
                MainActor.assumeIsolated { onChange() }
            } else {
                Task { @MainActor in onChange() }
            }
        }
    }

    /// `object(forKey:)` rather than `bool(forKey:)`: the latter answers `false`
    /// for a key that was never written, which would silently turn every
    /// default-on setting off on a fresh install.
    private func bool(_ key: SettingsKey<Bool>) -> Bool {
        userDefaults.object(forKey: key.name) as? Bool ?? key.defaultValue
    }

    /// `object(forKey:)` like `bool(_:)`, and for the same reason: a key that
    /// was never written must read as its default, not as a reference date.
    private func date(_ key: SettingsKey<Date>) -> Date {
        userDefaults.object(forKey: key.name) as? Date ?? key.defaultValue
    }

    private func string(_ key: SettingsKey<String>) -> String {
        userDefaults.string(forKey: key.name) ?? key.defaultValue
    }

    private func stringArray(_ key: SettingsKey<[String]>) -> [String] {
        userDefaults.stringArray(forKey: key.name) ?? key.defaultValue
    }
}

/// Suppresses self-originated `UserDefaults` KVO callbacks when the caller
/// already handles its own write synchronously on the main actor, and drops any
/// older queued async KVO task superseded by a newer synchronous write.
final class SelfWriteGuard: Sendable {
    private struct State: Sendable {
        var isWritingOnMainThread = false
        var generation: UInt64 = 0
        var minValidGeneration: UInt64 = 0
    }

    private let state = OSAllocatedUnfairLock(initialState: State())

    @MainActor
    @discardableResult
    func perform<T>(_ write: () -> T, committed: (T) -> Bool = { _ in true }) -> T {
        // Bump generation before `write()` so a concurrent off-main write
        // during `write()` receives `nextGeneration` and is not dropped with
        // pre-write observations when `committed(result)` advances the floor.
        let nextGeneration = state.withLock { state in
            state.isWritingOnMainThread = true
            state.generation += 1
            return state.generation
        }
        defer { state.withLock { $0.isWritingOnMainThread = false } }
        let result = write()
        if committed(result) {
            state.withLock { $0.minValidGeneration = nextGeneration }
        }
        return result
    }

    func beginExternalObservation() -> UInt64? {
        let isMain = Thread.isMainThread
        return state.withLock { state in
            if isMain, state.isWritingOnMainThread {
                return nil
            }
            return state.generation
        }
    }

    func isCurrent(_ observedGeneration: UInt64) -> Bool {
        state.withLock { observedGeneration >= $0.minValidGeneration }
    }
}

/// One `UserDefaults` key observation, ended by letting go of the object.
///
/// KVO on `UserDefaults` predates typed observation, so this is a classic `NSObject` observer rather
/// than something `SettingsStore` can do itself.
private final class DefaultsKeyObserver: NSObject {
    /// This observer's own address, used as the KVO context: a callback for an observation registered
    /// by anyone else — a superclass, or another observer of the same key — is forwarded on rather than
    /// mistaken for ours. Per instance rather than one shared token, so the filter is exact.
    private var observationContext: UnsafeMutableRawPointer {
        Unmanaged.passUnretained(self).toOpaque()
    }

    private let userDefaults: UserDefaults
    private let key: String
    private let onChange: @Sendable () -> Void

    init(userDefaults: UserDefaults, key: String, onChange: @escaping @Sendable () -> Void) {
        self.userDefaults = userDefaults
        self.key = key
        self.onChange = onChange
        super.init()
        userDefaults.addObserver(self, forKeyPath: key, options: [], context: observationContext)
    }

    deinit {
        userDefaults.removeObserver(self, forKeyPath: key, context: observationContext)
    }

    override func observeValue(
        forKeyPath keyPath: String?,
        of object: Any?,
        change: [NSKeyValueChangeKey: Any]?,
        context: UnsafeMutableRawPointer?,
    ) {
        guard context == observationContext, keyPath == key else {
            super.observeValue(forKeyPath: keyPath, of: object, change: change, context: context)
            return
        }
        onChange()
    }
}
