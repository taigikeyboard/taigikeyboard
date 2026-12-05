// ActionHandler extension: per-key action handlers (character, space, backspace, return).
// Each handler returns true if handled (skips KeyboardKit default).

import Foundation
import KeyboardKit
import UIKit

extension ActionHandler {
    // MARK: - Character Input

    /// Returns true if handled (skip KeyboardKit default)
    func handleCharacterInput(_ char: String) -> Bool {
        let currentCase = keyboardContext.keyboardCase
        let autoCap = keyboardContext.settings.isAutocapitalizationEnabled

        logger.debug("[AUTOCAP][INPUT] char='\(char)' keyboardCase=\(String(describing: currentCase)) autoCap=\(autoCap)")

        guard !char.isEmpty else {
            return false
        }

        // The ↻ key of a TPS custom layout types nothing: while composing it turns the glyph before
        // the caret into the next of its key's ring (engine `TpsCycle`); idle it does nothing, and the
        // next-word row stays.
        if char == CustomLayout.cycleKey, settings.inputMode == .tps {
            if composingManager.isComposing, let layout = settings.activeCustomLayout {
                composingManager.tpsCycle(layout.cycleRings)
            }
            return true
        }

        // Unified case transformation. Adapter: KK's Keyboard.KeyboardCase →
        // RustEngineBridge.CaseTransformLetterCase. `autoCap` is read for
        // logging only — `transformInputCase` ignores it, as the legacy
        // `CaseTransformer.transformForInput` did.
        let processedChar = RustEngineBridge.transformInputCase(
            char,
            letterCase: currentCase.asLetterCase,
            isNasalMarkerUppercaseEnabled: settings.isNasalMarkerUppercaseEnabled,
        )

        // TPS keys go to the engine one key per op (`TpsKey`): it applies the
        // TPS auto-correct against the composition itself.
        let isTPS = settings.inputMode == .tps

        logger.debug("[AUTOCAP][INPUT] processedChar='\(processedChar)'")

        // English mode: insert directly, skip composing; punctuation still swaps
        // with an auto space a suggestion pick wrote (`hello ` + `,` → `hello, `).
        if settings.inputMode == .english {
            insertNonComposingCharacter(processedChar)
            // Reset single-shift (preserve Caps Lock)
            if keyboardContext.keyboardCase == .uppercased {
                keyboardContext.keyboardCase = .lowercased
            }
            return true
        }

        // Taigi mode (POJ/TL/TPS) composing logic

        // Standalone digit: commit directly without entering composing mode.
        // Digits only enter composing as tone markers appended to existing romanization.
        if !composingManager.isComposing, processedChar.first?.isNumber == true {
            if nextWordController.isShowing {
                nextWordController.clearDisplay()
            }
            hostText.insert(processedChar)
            return true
        }

        // Composing characters (letters, TPS symbols, hyphen, ˙) → enter composing
        if isComposingCharacter(processedChar) {
            if composingManager.isComposing {
                if isTPS {
                    composingManager.tpsKey(processedChar)
                } else if processedChar == "-" {
                    composingManager.appendHyphen()
                } else {
                    composingManager.appendCharacter(processedChar)
                }
            } else {
                // Not composing: clear any NextWord suggestions before entering composing
                if nextWordController.isShowing {
                    nextWordController.clearDisplay()
                }
                if isTPS {
                    composingManager.tpsKey(processedChar)
                } else {
                    composingManager.startComposing(with: processedChar)
                }
            }
        } else if composingManager.isComposing, processedChar.first?.isNumber == true {
            // Digit while composing → tone marker
            if isTPS {
                composingManager.tpsKey(processedChar)
            } else {
                composingManager.appendCharacter(processedChar)
            }
        } else {
            // Non-composing char (punctuation, symbols, etc.) → commit then output
            if composingManager.isComposing {
                commitCompositionWithLeadingHyphenSwallow()
            }
            // Model B §10.3: the engine commit (commitComposition→CommitRaw)
            // already applies the terminal next-word handshake (records the
            // association). Punctuation SUPPRESSES the next-word *display*
            // (converges with Space; resolves the iOS/Android Model-B
            // divergence). Unconditional on this path — mirrors Android's
            // unconditional `clearCandidates()` on the punctuation path so a
            // stale strip is also cleared when NextWord was showing and we
            // were NOT composing (Codex pre-impl P1). clearDisplay() bumps the
            // NextWord generation so the in-flight prediction query is dropped
            // stale; it is a cheap no-op when nothing is showing.
            nextWordController.clearDisplay()
            insertNonComposingCharacter(processedChar)
            // Text going into the document without passing through a
            // composition is still context: a full stop typed here is what
            // ends the sentence the next-word learning would otherwise carry
            // across (§40; mirrors desktop-core `note_character_typed_outside_composition`).
            if NextWordController.isContextCharacterOutsideComposition(processedChar) {
                nextWordController.noteCharacterTypedOutsideComposition(processedChar)
            }
            return true
        }

        // Reset single-shift (preserve Caps Lock) — only a cased letter spends it.
        if keyboardContext.keyboardCase == .uppercased, Self.consumesSingleShift(processedChar) {
            keyboardContext.keyboardCase = .lowercased
        }

        return true
    }

    /// Whether typing `char` spends a one-shot Shift: only a cased letter does.
    /// Tone digits, the hyphen, TPS Bopomofo and TPS tone marks carry no case,
    /// so a Shift stays armed across them for the next letter.
    // CROSS-PLATFORM INVARIANT — mirrors Android TextInputKeyHandler.kt
    // `consumesSingleShift`. Drift causes silent divergence.
    static func consumesSingleShift(_ char: String) -> Bool {
        guard let first = char.unicodeScalars.first else { return false }
        return first.properties.isUppercase || first.properties.isLowercase
    }

    /// Insert a non-composing character (punctuation / symbol), applying the
    /// auto-space "smart punctuation" swap: when auto-space is active and the
    /// character just before the cursor is the auto-inserted trailing space,
    /// attaching punctuation deletes that space and re-inserts it AFTER the
    /// punctuation (`guá ` + `?` → `guá? `, never `guá ?`). A full-width
    /// attaching mark and a joiner take the space's place instead
    /// (`taigi ` + `，` → `taigi，`; `hōo ` + `·` → `hōo·`).
    // CROSS-PLATFORM INVARIANT — mirrors Android
    // TextInputKeyHandler.commitNonComposingCharacter. Drift causes silent divergence.
    private func insertNonComposingCharacter(_ char: String) {
        if !insertPunctuationOverOwnSpace(char) {
            hostText.insert(char)
        }
    }

    /// The swap itself, for a key and for a symbol-panel pick
    /// (`insertExternalText`): writes `char` over the keyboard's own space
    /// before the caret and answers true, or writes nothing and answers false.
    func insertPunctuationOverOwnSpace(_ char: String) -> Bool {
        // The arm first: it is nil for almost every keystroke, which keeps
        // the engine and the host off the common path.
        guard isAutoSpaceSwapArmed else { return false }
        let proxy = controllerContext.textDocumentProxy
        guard let written = Self.punctuationOverOwnSpace(
            char,
            replacesWithJoiner: Self.joinerReplacesAutoSpace(
                isEnglishMode: settings.inputMode == .english,
                syllableSeparator: settings.syllableSeparator,
            ),
            textBeforeCaret: proxy.documentContextBeforeInput,
            hasSelection: !(proxy.selectedText ?? "").isEmpty,
        ) else { return false }
        hostText.deleteBackward()
        hostText.insert(written)
        // Still armed on the space the swap just wrote, so `?!` chains keep
        // swapping (`guá? ` + `!` → `guá?! `). A full-width mark or a joiner
        // wrote no space.
        if written.hasSuffix(" ") {
            retainAutoSpaceArm()
        }
        return true
    }

    /// What `char` writes in place of the keyboard's own space before the
    /// caret, or nil when it is no mark that swaps (or there is no such space
    /// to swap with) and goes in as it is. The caller has checked that the
    /// space is the keyboard's own (`isAutoSpaceSwapArmed`). A half-width
    /// attaching mark puts the space back after itself (`have ` + `?` →
    /// `have? `); a full-width one and a joiner leave none (`have ` + `？` →
    /// `have？`). With a selection the space before it is text, not an auto
    /// space: the mark replaces the selection as always.
    static func punctuationOverOwnSpace(
        _ char: String,
        replacesWithJoiner: Bool,
        textBeforeCaret: String?,
        hasSelection: Bool,
    ) -> String? {
        guard !hasSelection, textBeforeCaret?.last == " " else { return nil }
        if RustEngineBridge.isAttachingPunctuation(char) {
            return RustEngineBridge.isSpacedPunctuation(char) ? char + " " : char
        }
        if replacesWithJoiner, RustEngineBridge.isJoinerPunctuation(char) {
            return char
        }
        return nil
    }

    // MARK: - Space

    // Do not add drag detection here — ActionHandler.handle intercepts the spacebar drag gesture first.
    func handleSpaceAction() -> Bool {
        // Every mode: the space the keyboard wrote itself (after a swiped English word or an
        // English pick, after a Taigi candidate or prediction under Auto-Space) is this
        // press's space: nothing more is written (`word ` stays `word `, never `word  `).
        // The press consumes the arm, so the next punctuation key no longer swaps, and
        // counts as the first half of a double space, so a second press still writes the
        // period (`INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE`). An armed space means the
        // event before this one finished its commit, so nothing is composing; the check
        // keeps a TPS tone space and a composing commit out of it all the same.
        if isAutoSpaceSwapArmed, !composingManager.isComposing {
            let proxy = controllerContext.textDocumentProxy
            let hasSelection = !(proxy.selectedText ?? "").isEmpty
            if Self.shouldSwallowIdleSpace(
                isAutoSpaceSwapArmed: true,
                hasSelection: hasSelection,
                textBeforeCaret: hasSelection ? nil : proxy.documentContextBeforeInput,
            ) {
                notePlainSpace()
                return true
            }
        }

        // English mode: correct an obvious typo, then insert the space directly
        if settings.inputMode == .english {
            applyEnglishAutocorrection()
            insertSpaceOrDoubleSpacePeriod(isFullWidthPunctuation: false)
            return true
        }

        // TPS mode: space as tone 1/4 syllable boundary marker (like Microsoft
        // Zhuyin's space for tone 1). The engine takes it while the syllable has
        // no tone mark and does not already end in a space; otherwise it refuses
        // the key and Space commits below.
        if settings.inputMode == .tps, composingManager.isComposing, composingManager.tpsKey(" ") {
            return true
        }

        // Taigi mode (POJ/TL)
        if composingManager.isComposing {
            // Model B §10.3: the engine commit (commitComposition→CommitRaw)
            // applies the terminal next-word handshake → records the
            // association (the SOLE association source; the old manual
            // `process(triggerPrediction:false)` double-recorded it). Space
            // SUPPRESSES the next-word *display*: clearDisplay() AFTER the
            // commit bumps the NextWord generation so the engine's in-flight
            // prediction query is dropped stale. The space joins the held
            // commit, so the host gets one write (`HostTextWriter`, #352).
            commitCompositionWithLeadingHyphenSwallow()
            hostText.insert(" ")
            // A space press that wrote a space: the first half of a double
            // space, as after a word typed without composing.
            // CROSS-PLATFORM INVARIANT — mirrors Android TextInputKeyHandler.handleSpace.
            notePlainSpace()
            nextWordController.clearDisplay()
        } else if let period = insertSpaceOrDoubleSpacePeriod(isFullWidthPunctuation: settings.isFullWidthPunctuation) {
            // The period ends the sentence for next-word learning, as a typed one would (§40).
            nextWordController.noteCharacterTypedOutsideComposition(period)
        }
        return true
    }

    /// Whether an idle Space press should be absorbed by the auto-inserted space
    /// already in front of the caret (`INVARIANT_AUTO_SPACE_SWALLOW_FIRST_IDLE_SPACE`).
    /// Requires the provenance arm + live candidate-spacing switch, a collapsed
    /// caret, and a space immediately before it.
    // CROSS-PLATFORM INVARIANT — mirrors Android TextInputKeyHandler.kt
    // `shouldSwallowIdleSpace`. Drift causes silent divergence.
    static func shouldSwallowIdleSpace(
        isAutoSpaceSwapArmed: Bool,
        hasSelection: Bool,
        textBeforeCaret: String?,
    ) -> Bool {
        isAutoSpaceSwapArmed && !hasSelection && textBeforeCaret?.last == " "
    }

    /// The spaces a double-space period replaces: every ASCII space the text
    /// before the caret ends in, so the period lands right after the word.
    // CROSS-PLATFORM INVARIANT — mirrors Android TextInputKeyHandler.doubleSpaceTrailingSpaces.
    static func doubleSpaceTrailingSpaces(in textBeforeCaret: String) -> Int {
        textBeforeCaret.unicodeScalars.reversed().prefix(while: { $0 == " " }).count
    }

    /// The end of the text before the caret the double-space rule reads: every
    /// trailing ASCII space and the Character before them, however many spaces.
    // CROSS-PLATFORM INVARIANT — mirrors Android TextInputKeyHandler.doubleSpaceTail (UTF-16 units).
    static func doubleSpaceTail(of textBeforeCaret: String) -> String {
        String(textBeforeCaret.suffix(doubleSpaceTrailingSpaces(in: textBeforeCaret) + 1))
    }

    /// Writes a space, or — when the previous event was a space press that
    /// wrote or took up a space, nothing is selected and the engine's `doubleSpacePeriod`
    /// earns a period — replaces the spaces before the caret with it, so the
    /// period sits on the word: `word ` → `word. `, and the same however many
    /// spaces already stood after the word before the first press (the auto
    /// space after a pick, a correction or a swiped word, or spaces typed
    /// earlier): `word     ` → `word. `.
    /// Always on, no setting. Returns the period written, or nil for a plain space.
    // CROSS-PLATFORM INVARIANT — mirrors Android
    // TextInputKeyHandler.commitSpaceOrDoubleSpacePeriod. Drift causes silent divergence.
    @discardableResult
    private func insertSpaceOrDoubleSpacePeriod(isFullWidthPunctuation: Bool) -> String? {
        let proxy = controllerContext.textDocumentProxy
        let tail = Self.doubleSpaceTail(of: proxy.documentContextBeforeInput ?? "")
        // The selection is read last: most second spaces earn no period.
        let replacement: String? = if let millis = millisSincePlainSpace,
                                      let period = RustEngineBridge.doubleSpacePeriod(
                                          textBeforeCaret: tail,
                                          millisSincePlainSpace: millis,
                                          fullWidth: isFullWidthPunctuation,
                                      ),
                                      (proxy.selectedText ?? "").isEmpty
        {
            period
        } else {
            nil
        }
        guard let replacement else {
            hostText.insert(" ")
            notePlainSpace()
            return nil
        }
        for _ in 0 ..< Self.doubleSpaceTrailingSpaces(in: tail) {
            hostText.deleteBackward()
        }
        hostText.insert(replacement)
        return replacement.trimmingCharacters(in: .whitespaces)
    }

    // MARK: - Backspace

    func handleBackspaceAction() -> Bool {
        let caseBefore = String(describing: keyboardContext.keyboardCase)
        logger.debug("[AUTOCAP][BACKSPACE] BEFORE delete: \(caseBefore)")

        // Right after a swipe: the whole swiped word goes (English: with the keyboard's own
        // space; Taigi: its letters in the pre-edit). Never after a Space, so it cannot meet
        // an auto-correction to take back.
        if takeBackSwipedText() {
            return true
        }

        // English mode: take back the auto-correction just made, or delete directly
        if settings.inputMode == .english {
            if !revertEnglishAutocorrection() {
                let proxy = controllerContext.textDocumentProxy
                let textBeforeCaret = proxy.documentContextBeforeInput
                // A selection is deleted whole and leaves the text before it as it was.
                let deleteCount = (proxy.selectedText ?? "").isEmpty ? 1 : 0
                hostText.deleteBackward()
                if let textBeforeCaret {
                    noteEnglishBackspaceEdit(EnglishBackspaceEdit(deleting: deleteCount, from: textBeforeCaret))
                }
            }
            let caseAfter = String(describing: keyboardContext.keyboardCase)
            logger.debug("[AUTOCAP][BACKSPACE] AFTER delete: \(caseAfter)")
            return true
        }

        // Taigi mode
        if composingManager.isComposing {
            composingManager.deleteBackward()
        } else {
            hostText.deleteBackward()
            handleBackspaceForNextWord()
        }

        let caseAfter = String(describing: keyboardContext.keyboardCase)
        logger.debug("[AUTOCAP][BACKSPACE] AFTER delete: \(caseAfter)")
        return true
    }

    /// Re-predict NextWord after backspace based on last remaining character.
    /// Extracts context from text proxy, then delegates to NextWordController.
    private func handleBackspaceForNextWord() {
        let textBeforeCursor = controllerContext.textDocumentProxy.documentContextBeforeInput ?? ""
        let trimmedText = textBeforeCursor.trimmingCharacters(in: .whitespacesAndNewlines)

        if trimmedText.isEmpty {
            nextWordController.resetAndClearUI()
            return
        }

        // Re-predict based on last remaining character (not a word selection — no association recording)
        nextWordController.rePredictAfterBackspace(lastChar: String(trimmedText.last!))
    }

    // MARK: - Return

    func handleReturnAction() -> Bool {
        // English mode: insert newline directly
        if settings.inputMode == .english {
            hostText.insert("\n")
            return true
        }

        // Taigi mode
        if composingManager.isComposing {
            // Read before the commit, so a host callback cannot change the field first.
            let isActionField = Self.isActionReturnKey(controllerContext.textDocumentProxy.returnKeyType)

            // Enter commits the composition as rendered, not a converted
            // candidate, so English words pass through without tone
            // conversion (Google Pinyin convention: Enter = raw Latin text,
            // Space = converted text).
            //
            // Model B §10.3: `commitComposition()`→CommitRaw → the engine's
            // Continuous final-commit emits the terminal
            // next-word handshake (trigger on), applied in the same call and run
            // by `nextWordController.applyComposingDecision` → records the association +
            // predicts. Enter KEEPS the engine prediction (nothing clears
            // after; only auto-space inserts a literal). The old manual
            // `process(requireRomanMode:true)` was redundant — in swapped
            // mode it no-op'd (so the engine effect already drove
            // behavior since Phase 9 Item 3), in non-swapped mode it
            // double-recorded the association. Removing it is
            // behavior-preserving and makes the engine effect the SOLE
            // source (§10.3).
            let outcome = commitCompositionWithLeadingHyphenSwallow()

            // The first Return in an action field (Send / Search / Go …) only
            // confirms the composition, with no auto space; the next Return
            // runs the action (CROSS-PLATFORM INVARIANT — mirrors Android
            // TextInputKeyHandler.handleEnter).
            if isActionField {
                return true
            }

            // Auto-space follows what the commit WROTE, as the engine judged it
            // (`CommitResolution.earns_auto_space`: romanization off the TPS
            // input mode, no trailing hyphen); the gate is Auto-Space alone, as a
            // raw commit is no bracket unit. A commit that wrote nothing earns
            // nothing (CROSS-PLATFORM INVARIANT — mirrors Android
            // TextInputKeyHandler.handleEnter and the desktops).
            if case let .finalized(earnsAutoSpace, _) = outcome {
                appendAutoSpace(ifEarned: earnsAutoSpace && settings.isAutoSpaceEnabled)
            }
            return true
        } else {
            hostText.insert("\n")
        }
        return true
    }

    /// Whether the host labels Return as an action (Send, Search, Go …) rather
    /// than a newline. A hint only — the host decides what Return does.
    // CROSS-PLATFORM INVARIANT — mirrors Android TextInputKeyHandler.kt
    // `editorActionForEnter`.
    static func isActionReturnKey(_ returnKeyType: UIReturnKeyType?) -> Bool {
        switch returnKeyType {
        case nil, .default:
            false
        case .go, .google, .join, .next, .route, .search, .send, .yahoo, .done, .emergencyCall, .continue:
            true
        @unknown default:
            false
        }
    }
}
