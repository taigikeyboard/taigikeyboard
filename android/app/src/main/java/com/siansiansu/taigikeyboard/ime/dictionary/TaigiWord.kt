// region Shared-Core Candidate
// Pure logic, Kotlin stdlib only. Eligible for cross-platform extraction.
// endregion

package com.siansiansu.taigikeyboard.ime.dictionary

/**
 * Data class representing a Taigi word entry
 * @property id Database row ID
 * @property roman Romanized form with tone marks (POJ or TL)
 * @property hanji Chinese characters representation (nullable)
 *
 * Compose stability contract — declared stable in
 * `android/app/compose_compiler_config.conf` so `CandidateCell(word:
 * TaigiWord)` gets `Object.equals()` strong-skipping (default for unstable
 * params would be instance equality `===`, which almost never skips on the
 * per-keystroke candidate-strip rebuild). The contract holds while every
 * property stays `val` and `additionalInfo` is built immutably (via `mapOf`
 * or default `emptyMap()`) and never mutated after construction. Any new
 * `var`, mutable collection, or non-stable property MUST be matched by
 * either dropping the stability-config entry or proving the new field is
 * Compose-state-backed (e.g. wrapped in `mutableStateOf` / `MutableState`).
 */
data class TaigiWord(
    val id: Int,
    val roman: String,
    val hanji: String?,
    /**
     * Per-cell metadata sidechannel — mirror of iOS
     * `Autocomplete.Suggestion.additionalInfo: [String: String]`. Kept as a
     * separate map (not extra fields) so feature flags can grow the contract
     * without touching this DTO again. See [MetadataKeys] for the key dictionary.
     */
    val additionalInfo: Map<String, String> = emptyMap(),
) {
    /**
     * Display text prioritizes hanji over roman
     */
    val displayText: String
        get() = if (!hanji.isNullOrEmpty()) hanji else roman

    /** What this cell shows under the TPS layout ([MetadataKeys.TPS_TEXT]); empty when absent. */
    val tpsText: String
        get() = additionalInfo[MetadataKeys.TPS_TEXT].orEmpty()

    /**
     * Reserved [additionalInfo] key strings shared between producers
     * ([com.siansiansu.taigikeyboard.ime.text.candidates.TaigiAutocompleteService])
     * and consumers ([com.siansiansu.taigikeyboard.ime.text.candidates.CandidateClickHandler],
     * [com.siansiansu.taigikeyboard.ime.text.candidates.TaigiCandidateStrip]).
     * Adding a new feature → add a const here, do not sprinkle string literals.
     */
    object MetadataKeys {
        /** `"true"` on Continuous-mode candidate cells (slots 1..n). Routes tap to commitContinuous. */
        const val IS_CONTINUOUS = "isContinuous"

        /** Decimal-string `consumedSpanEnd` (UInt32) — passed verbatim to `commitContinuous`. */
        const val CONSUMED_BYTES = "consumedBytes"

        /** Decimal-string `syllableCount` (UInt32) — passed verbatim to `commitContinuous`. */
        const val SYLLABLE_COUNT = "syllableCount"

        /**
         * Engine-supplied raw display text. Read verbatim by the tap path —
         * protects `commitContinuous` alignment from any platform view-
         * rewrite of `roman` (e.g. TPS layout transforms).
         */
        const val DISPLAY_TEXT = "displayText"

        /**
         * v3.6.1 R2 — canonical TL identity (`CandidateMessage.canonical_tl`).
         * Forwarded by the tap path as `ContinuousPick.associationTl`
         * so the NextWord association learns the same `next_tl`/`prev_tl` a
         * normal candidate commit records. Distinct from the display `roman`
         * (POJ-rendered in POJ mode).
         */
        const val CANONICAL_TL = "canonicalTl"

        /**
         * What a Continuous cell shows under the TPS layout (`CandidateMessage.tps_text`):
         * the Hanji, or the Bopomofo reading of a Hanji-less candidate; empty off TPS.
         */
        const val TPS_TEXT = "tpsText"

        // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Candidates/Services/TaigiAutocompleteService.swift additionalInfo["cellScript"].
        // Drift causes silent divergence (one platform's tap commits the other script).

        /**
         * Hanji with Romanization split-cell commit-script marker ([CELL_SCRIPT_HANJI] or
         * [CELL_SCRIPT_ROMAN]). Present only on the split cells the builder
         * emits under Hanji with Romanization (`behavioral-invariants.md` §42 second
         * exception); says what the cell SHOWS and COMMITS. Identity fields
         * (`hanji`, [DISPLAY_TEXT], [CANONICAL_TL]) stay on both cells so
         * Word-frequency / NextWord keys are marker-independent.
         */
        const val CELL_SCRIPT = "cellScript"

        /** [CELL_SCRIPT] value: the cell shows and commits the Hanji. */
        const val CELL_SCRIPT_HANJI = "hanji"

        // CROSS-PLATFORM INVARIANT — mirrors ios/Sources/TaigiKeyboard/Candidates/Services/TaigiAutocompleteService.swift additionalInfo["listingToken"].

        /** Decimal-string non-zero `ContinuousResponse.listing_token` (63-bit positive Long). */
        const val LISTING_TOKEN = "listingToken"

        /** [CELL_SCRIPT] value: the cell shows and commits the bare romanization. */
        const val CELL_SCRIPT_ROMAN = "roman"
    }
}
