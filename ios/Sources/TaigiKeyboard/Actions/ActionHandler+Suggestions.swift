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
            let hostCursor = hostText.cursorContext(caretMatchesArm: compositionCaretMatchesArm)
            let outcome = composingManager.commitContinuous(pick, hostCursor: hostCursor)
            if case let .finalized(_, _, _, appendsTrailingSpace, nextArm) = outcome {
                requestSwallowPrecedingSpaceIfNeeded(for: outcome)
                if appendsTrailingSpace {
                    hostText.insert(" ")
                }
                applyEngineArm(nextArm, fromMarkedCommit: true)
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
        let proxy = controllerContext.textDocumentProxy
        let preBefore = proxy.documentContextBeforeInput ?? ""
        let preAfter = proxy.documentContextAfterInput
        let caretMatches = wasEngineSpaceArmedAtEventStart
            && !hostText.hasMarkedText
            && hostText.matchesArmedCaretAnchor()
        let hostCursor = hostText.cursorContext(caretMatchesArm: caretMatches)
        guard let commit = composingManager.commitPrediction(pick, hostCursor: hostCursor) else {
            logger.debug(
                "[SELECT] prediction ignored by the engine; dropping tap. "
                    + "additionalInfo=\(suggestion.additionalInfo.description)",
            )
            return
        }
        if commit.swallowsPrecedingAutoSpace {
            hostText.deleteBackward()
        }
        let written = (commit.prependsLeadingSpace ? " " : "")
            + commit.text
            + (commit.appendsTrailingSpace ? " " : "")
        hostText.insert(written)
        logger.debug("[SELECT] prediction script=\(pick.script) textToCommit='\(written)'")
        let baseBefore = commit.swallowsPrecedingAutoSpace ? String(preBefore.dropLast()) : preBefore
        applyEngineArm(
            commit.nextArm,
            fromMarkedCommit: false,
            preBefore: baseBefore,
            written: written,
            after: preAfter,
        )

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
    /// (`ActionHandler.handle(_:)` English-mode branch), which are not bracket units.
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

    /// True when `charAfter` is horizontal whitespace (including `\u{00A0}` NBSP
    /// and `\u{3000}` ideographic space) or attaching punctuation (D10 best-effort
    /// 1-char look-ahead). Mirrors `engine/composing/src/auto_space.rs::char_after_suppresses_trailing`
    /// for mobile English mode (D13).
    // CROSS-PLATFORM INVARIANT — mirrors android/.../composing/HostCursorProbe.kt charAfterSuppressesTrailingSpace.
    static func charAfterSuppressesTrailingSpace(_ charAfter: String) -> Bool {
        guard let first = charAfter.unicodeScalars.first else { return false }
        let isLineBreak = first == "\n" || first == "\r"
            || first == "\u{000B}" || first == "\u{000C}"
            || first == "\u{0085}" || first == "\u{2028}" || first == "\u{2029}"
        if first.properties.isWhitespace, !isLineBreak {
            return true
        }
        return RustEngineBridge.isAttachingPunctuation(charAfter)
    }
}
