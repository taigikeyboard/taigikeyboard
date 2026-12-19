// ActionHandler extension: suggestion selection (Continuous and NextWord prediction taps, auto space).

import Foundation
import KeyboardKit

extension ActionHandler {
    // MARK: - Suggestion Selection

    func handleSuggestionSelection(_ suggestion: AutocompleteSuggestion) {
        // Continuous candidate (R5): the engine resolves what the pick writes
        // from the candidate's own scripts under the live settings, counts the
        // pick, and answers the auto-space verdict — so Continuous commits match
        // macOS / Windows / Linux / Android by construction. The pick is read
        // off the suggestion's metadata, never its view-rewritten `text`.
        if suggestion.additionalInfo["isContinuous"] == "true" {
            // Strict-required metadata (Item 4 fork F2=A): missing → drop the
            // tap. Committing the cell text without it would lose
            // `consumedBytes` and corrupt `Phase::Continuous { raw }` alignment.
            guard let pick = Self.continuousPick(for: suggestion) else {
                logger.debug(
                    "[SELECT] continuous metadata decode failed; dropping tap. "
                        + "additionalInfo=\(suggestion.additionalInfo.description)",
                )
                return
            }
            // Auto-space only on the FINAL commit, as the engine judged what the
            // pick wrote (romanization, no trailing `-`, §23); a nail keeps
            // composing and a stale / rejected pick wrote nothing.
            let outcome = composingManager.commitContinuous(pick)
            if case let .finalized(earnsAutoSpace, _) = outcome {
                requestSwallowPrecedingSpaceIfNeeded(for: outcome)
                appendAutoSpace(ifEarned: earnsAutoSpace && isCandidateSpacingOn)
            }
            return
        }

        // Every composing-time candidate is a Continuous one (above), so what
        // remains is a NextWord prediction tap or a plain insert.
        guard suggestion.additionalInfo["isNextWord"] == "true" else {
            hostText.insert(suggestion.text)
            return
        }

        // A NextWord prediction tap (D1): the engine resolves what it writes
        // from the prediction's own scripts under the live settings and counts
        // the pick — the strip / overlay may have rewritten `text` (the swap,
        // the TPS rendering), so the pick is read off the metadata.
        let pick = Self.predictionPick(for: suggestion)
        guard let commit = composingManager.commitPrediction(pick) else {
            logger.debug(
                "[SELECT] prediction ignored by the engine; dropping tap. "
                    + "additionalInfo=\(suggestion.additionalInfo.description)",
            )
            return
        }
        if commit.swallowsPrecedingAutoSpace, isAutoSpaceSwapArmed, !hostText.hasMarkedText {
            let proxy = controllerContext.textDocumentProxy
            let hasSelection = !(proxy.selectedText ?? "").isEmpty
            let textBeforeCaret = hasSelection ? nil : proxy.documentContextBeforeInput
            if Self.shouldSwallowPredictionSpace(
                swallowsPrecedingAutoSpace: true,
                isAutoSpaceSwapArmed: true,
                hasMarkedText: false,
                hasSelection: hasSelection,
                textBeforeCaret: textBeforeCaret,
            ) {
                hostText.deleteBackward()
            }
        }
        hostText.insert(commit.text)
        logger.debug("[SELECT] prediction script=\(pick.script) textToCommit='\(commit.text)'")
        appendAutoSpace(ifEarned: commit.earnsAutoSpace && isCandidateSpacingOn)

        // NextWord learns the reading as sent, so it gets the canonical TL,
        // never the rendered `roman` (POJ in POJ mode; a POJ → TL fold would
        // misread TL `eng` / `ek`).
        nextWordController.process(text: pick.canonicalText, roman: pick.canonicalTl)
    }

    // MARK: - Suggestion Helpers

    /// The engine request for a Continuous candidate tap, read off the
    /// suggestion's metadata alone (`TaigiAutocompleteService.continuousSidechannels`)
    /// — the view may have rewritten `text` (`CandidateCellHelper.suggestionToHandle`:
    /// the swap, the TPS rendering). `nil` when a strict key is missing.
    static func continuousPick(for suggestion: AutocompleteSuggestion) -> RustEngineBridge.ContinuousPick? {
        let info = suggestion.additionalInfo
        guard let canonicalText = info["displayText"],
              let roman = info["roman"],
              let consumedBytes = info["consumedBytes"].flatMap(UInt32.init),
              let syllableCount = info["syllableCount"].flatMap(UInt32.init)
        else {
            return nil
        }
        return RustEngineBridge.ContinuousPick(
            script: commitScript(for: suggestion),
            roman: roman,
            canonicalText: canonicalText,
            // Absent only when the pick carries no reading (TPS-OOV) → "" → the
            // engine uses the raw committed slice for NextWord.
            associationTl: info["canonicalTl"] ?? "",
            hanji: info["hanji"],
            consumedBytes: consumedBytes,
            syllableCount: syllableCount,
        )
    }

    /// Which script a Continuous tap commits: a §42 split cell the one its
    /// marker names, every other cell what the output settings lead with. A
    /// defective marker is declined by `CandidateCellScript.marker`, so the
    /// cell commits the lead, as the render guard shows it.
    // CROSS-PLATFORM INVARIANT — mirrors android CandidateClickHandler.kt `commitScript`.
    static func commitScript(for suggestion: AutocompleteSuggestion) -> Taigi_Engine_CommitScript {
        switch CandidateCellScript.marker(for: suggestion) {
        case CandidateCellScript.hanji: .hanji
        case CandidateCellScript.roman: .roman
        default: .lead
        }
    }

    /// The engine request for a NextWord prediction tap, read off the
    /// suggestion's metadata (`ActionHandler.predictionIdentity`) — never its
    /// view-rewritten `text` / `subtitle`. A §42 split cell commits the script
    /// its marker names (`commitScript(for:)`); a split cell whose own script
    /// is missing commits the lead, as a Continuous pick does.
    static func predictionPick(for suggestion: AutocompleteSuggestion) -> RustEngineBridge.PredictionPick {
        let info = suggestion.additionalInfo
        return RustEngineBridge.PredictionPick(
            script: commitScript(for: suggestion),
            roman: info["roman"] ?? "",
            hanji: info["hanzi"] ?? "",
            canonicalTl: info["canonicalTl"] ?? "",
            canonicalText: info["displayText"] ?? "",
        )
    }

    /// Whether a NextWord prediction tap should swallow the auto-inserted space
    /// immediately before the caret (`INVARIANT_AUTO_SPACE_SWALLOW_LEADING_HYPHEN`):
    /// requires the engine verdict (`swallowsPrecedingAutoSpace`), the armed
    /// provenance + live spacing switch, no marked text, a collapsed caret, and
    /// a space immediately before it.
    // CROSS-PLATFORM INVARIANT — mirrors android/.../candidates/CandidateClickHandler.kt
    // `shouldSwallowPredictionSpace`. Drift causes silent divergence.
    static func shouldSwallowPredictionSpace(
        swallowsPrecedingAutoSpace: Bool,
        isAutoSpaceSwapArmed: Bool,
        hasMarkedText: Bool,
        hasSelection: Bool,
        textBeforeCaret: String?,
    ) -> Bool {
        swallowsPrecedingAutoSpace
            && isAutoSpaceSwapArmed
            && !hasMarkedText
            && !hasSelection
            && textBeforeCaret?.last == " "
    }

    /// Whether an English-word pick takes the trailing auto-space: the setting
    /// is on and the word does not end in a hyphen continuation. The one
    /// commit that never reaches the engine; every other commit reads the
    /// engine's `CommitResolution.earns_auto_space`
    /// (`engine/composing/src/commit_text.rs` `should_append_space`).
    // CROSS-PLATFORM INVARIANT — mirrors android/.../candidates/CandidateClickHandler.kt
    // `shouldAppendAutoSpace`. Drift causes silent divergence (one platform spacing
    // after a hyphen continuation).
    static func shouldAppendAutoSpace(
        isAutoSpaceEnabled: Bool,
        documentText: String,
    ) -> Bool {
        isAutoSpaceEnabled && !documentText.hasSuffix("-")
    }

    /// Whether a candidate or prediction commit may take the engine's earned
    /// space: Auto-Space is on, or Annotate in Brackets is (EFFECTIVE, so never
    /// under Romanization Only) — bracket units are always spaced apart, as one
    /// composition already spaces them (`INVARIANT_BRACKETS_SPACE_CANDIDATE_COMMITS`,
    /// roadmap D2). Also gates the swap of that space. Not for the Return
    /// commit (`handleReturnAction`) and the English-word pick
    /// (`appendAutoSpaceIfEarned`), which are not bracket units.
    // CROSS-PLATFORM INVARIANT — mirrors android/.../candidates/CandidateClickHandler.kt
    // `spacesCandidateCommits`. Drift causes silent divergence (one platform gluing
    // bracket units).
    static func spacesCandidateCommits(
        isAutoSpaceEnabled: Bool,
        isOutputBothScripts: Bool,
    ) -> Bool {
        isAutoSpaceEnabled || isOutputBothScripts
    }

    /// `spacesCandidateCommits` over the live settings.
    var isCandidateSpacingOn: Bool {
        Self.spacesCandidateCommits(
            isAutoSpaceEnabled: settings.isAutoSpaceEnabled,
            isOutputBothScripts: settings.isOutputBothScripts,
        )
    }

    /// Whether a typed joiner takes the place of the auto space before it. Not
    /// in English, where the dot is plain punctuation, and not under the Space
    /// separator, where candidates render `hōo ·guá` with that very space
    /// (`AppConfig::rendered_syllable_joiner`).
    // CROSS-PLATFORM INVARIANT — mirrors android/.../candidates/CandidateClickHandler.kt
    // `joinerReplacesAutoSpace`. Drift causes silent divergence.
    static func joinerReplacesAutoSpace(
        isEnglishMode: Bool,
        syllableSeparator: SyllableSeparator,
    ) -> Bool {
        !isEnglishMode && syllableSeparator != .space
    }

    /// The English-word pick's auto space (`shouldAppendAutoSpace`).
    func appendAutoSpaceIfEarned(documentText: String) {
        appendAutoSpace(ifEarned: Self.shouldAppendAutoSpace(
            isAutoSpaceEnabled: settings.isAutoSpaceEnabled,
            documentText: documentText,
        ))
    }

    /// Inserts the trailing auto space when this commit earned it, and arms
    /// the punctuation swap on it — the ONE insertion site, so the space and
    /// the knowledge that it is ours can never come apart. `isEarned` is the
    /// whole verdict, the live setting included.
    ///
    /// A commit that earns nothing arms nothing: the event already consumed
    /// the previous arm (`performInputEvent`), so the next punctuation key sees
    /// no space of ours to swap.
    func appendAutoSpace(ifEarned isEarned: Bool) {
        guard isEarned else { return }
        hostText.insert(" ")
        armAutoSpaceSwap()
    }
}
