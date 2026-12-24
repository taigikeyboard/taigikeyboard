// region Shared-Core Candidate
// Pure logic, Kotlin stdlib only. Eligible for cross-platform extraction.
// endregion

package com.siansiansu.taigikeyboard.ime.settings

/**
 * Read-only view of the settings the lexicon / input engine needs to make
 * decisions during candidate search, composing, and suggestion ranking.
 * Supplied to engine services via [EngineSettingsProvider].
 *
 * Kept Kotlin-stdlib-only (no android.*, no androidx.*, no
 * kotlinx.coroutines.*) so engine-layer files can depend on this interface
 * without pulling platform frameworks — matches iOS
 * `Settings/EngineSettings.swift`.
 *
 * All getters MUST be live-read (see [EngineSettingsProvider]). Concrete
 * implementations should not snapshot values in the initializer — each
 * property access re-reads the underlying store so user-settings updates
 * propagate without rebuilding the engine graph.
 *
 * ### Divergence from iOS (deferred)
 * - [inputMode] is a `String` on Android because the platform's
 *   `InputMode` enum has only POJ/TL/ENGLISH and cannot represent `tps`.
 *   Engine-side call sites key on the raw string (`"tps"`, `"poj"`, `"tl"`).
 *   iOS uses the full `InputMode` enum (4 cases). A future round unifies
 *   the shape.
 */
interface EngineSettings {
    /** Current input mode — `"poj"`, `"tl"`, `"tps"`, or `"english"`. */
    val inputMode: String

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:candidateDisplayMode.
    // Drift causes silent divergence (one platform collapses same-roman candidates, the other does not).

    /**
     * Candidate cell rendering mode (Hanji–Romanization Pairing / Romanization Only / Hanji with Romanization). Under
     * [CandidateDisplayMode.ROMAN_ONLY] the two script flags below read
     * `false` regardless of their stored values; under
     * [CandidateDisplayMode.COMBINED] `isHanjiFirst` reads `true`.
     */
    val candidateDisplayMode: CandidateDisplayMode

    /**
     * EFFECTIVE translate-swap: `true` under Hanji with Romanization, else stored AND mode != roman-only. The
     * stored read-write flag lives on the concrete implementation
     * (`PrefHelper.storedIsHanjiFirst`); engine / commit readers must
     * use this derived view. Punctuation width is NOT this flag — the layout
     * reads `PrefHelper.isFullWidthPunctuation` (stored swap, off under roman-only).
     */
    val isHanjiFirst: Boolean

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:isOutputBothScripts.
    // Drift causes silent divergence (hanji-first spurious word-boundary spaces).

    /**
     * EFFECTIVE output-both-scripts ("both-scripts"): stored flag AND mode
     * != roman-only. The continuous-input §10.2 word-boundary-spacing
     * predicate needs this to tell hanji-first (no inter-segment space)
     * from both-scripts (`hit (彼)` — space wanted); [isHanjiFirst]
     * is `true` for both.
     */
    val isOutputBothScripts: Boolean

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:isLiteralRomanCandidateEnabled.
    // Drift causes silent divergence (one platform shows the §34 candidate, the other does not).

    /**
     * Literal-roman candidate toggle (§34/S22). When on (default), TL/POJ
     * composing surfaces the preedit literal (`derived_display`) as the
     * index-0 candidate so Hanji-with-romanization mixing commits the romanization in one tap.
     * `ComposingManager` inverts it into
     * `FetchAtPos.literalRomanCandidateDisabled`. Gates ONLY that forced
     * prepend, not naturally-produced roman candidates.
     */
    val isLiteralRomanCandidateEnabled: Boolean

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:syllableSeparator.
    // Drift causes silent divergence (one platform still shows hyphens).

    /**
     * Syllable Separator (`behavioral-invariants.md` §49) as stored. Forwarded verbatim
     * as `AppConfig.syllable_separator`; the engine exempts the TPS layout itself.
     */
    val syllableSeparator: SyllableSeparator

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:isKhinsiannInHanjiEnabled.

    /**
     * Opt-in neutral-tone (khinsiann) markers (`--` / `-`) in Hanji output.
     */
    val isKhinsiannInHanjiEnabled: Boolean

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:isHanLoMixedEnabled.

    /**
     * Hàn-Lô lām (`AppConfig.han_lo_mixed`): every word also offers its romanization as a
     * candidate and a next-word prediction of its own. The engine ignores it under
     * Romanization Only and the TPS layout.
     */
    val isHanLoMixedEnabled: Boolean

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:isAutoSpaceEnabled.

    /**
     * Romanization Auto-Space (`AppConfig.auto_space_enabled`, tag 23; auto-space revamp D1–D5).
     * Ignored by the engine under TPS.
     */
    val isAutoSpaceEnabled: Boolean

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:isHanLoAutoSpaceEnabled.

    /**
     * Han-Lo Auto-Space (`AppConfig.han_lo_auto_space_enabled`, tag 24; auto-space revamp D1–D5).
     * Child of [isAutoSpaceEnabled]; ignored by the engine under TPS.
     */
    val isHanLoAutoSpaceEnabled: Boolean

    // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Settings/EngineSettings.swift:isHanLoInWordHyphenEnabled.

    /**
     * Han-Lo In-Word Hyphen (`AppConfig.han_lo_in_word_hyphen_enabled`, tag 25; auto-space revamp D1–D5).
     * Child of [isHanLoAutoSpaceEnabled]; ignored by the engine under TPS.
     */
    val isHanLoInWordHyphenEnabled: Boolean

    /**
     * The POJ marker options (double-tap folds + Nasal mark in POJ capitals, §53) bundled as a
     * live-read value so `ComposingState` / `ToneConverter` can stay
     * Kotlin-stdlib-pure.
     */
    val pojMarkerOptions: PojMarkerOptions

    val isCustomDictEnabled: Boolean

    val isTpsOrMappedToER: Boolean

    // Dictionary toggles (match iOS names)
    val isMoeDictEnabled: Boolean
    val isNewwordDictEnabled: Boolean
    val isKunggeDictEnabled: Boolean
    val isITaigiDictEnabled: Boolean
    val isTaiwanJapanDictEnabled: Boolean
    val isTaiHuaDictEnabled: Boolean
    val isTaiwanPlantDictEnabled: Boolean
    val isSttiDictEnabled: Boolean
    val isKhpooDictEnabled: Boolean
    val isVariantEnabled: Boolean
    val isKhiinEnabled: Boolean
    val isLkkDictEnabled: Boolean
    val isDevDictEnabled: Boolean

    // kautian subcollection toggles (nested under the MOE/kautian master). Order
    // mirrors config.yaml dialect_columns; the bridge packs these into the
    // KautianSubcollectionToggles proto and Rust dictionary_filter_bitmask owns the subtag
    // bit layout.
    val isKautianAccentLukangEnabled: Boolean
    val isKautianAccentSansiaEnabled: Boolean
    val isKautianAccentTaipakEnabled: Boolean
    val isKautianAccentGilanEnabled: Boolean
    val isKautianAccentTainanEnabled: Boolean
    val isKautianAccentKaohsiungEnabled: Boolean
    val isKautianAccentKinmenEnabled: Boolean
    val isKautianAccentMakungEnabled: Boolean
    val isKautianAccentSintikEnabled: Boolean
    val isKautianAccentTaichungEnabled: Boolean
    val isKautianNameAppendixEnabled: Boolean
    val isKautianAltReadingEnabled: Boolean
}
