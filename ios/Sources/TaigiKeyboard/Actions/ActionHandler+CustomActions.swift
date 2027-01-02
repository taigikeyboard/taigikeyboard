// ActionHandler extension: custom button actions (translate toggle, open main app).

import AudioToolbox
import Foundation
import KeyboardKit
import UIKit

extension KeyboardAction {
    /// Back to the GoodTaigi grid, in the Taigi mode used last.
    static let goodTaigi = KeyboardAction.custom(named: "goodTaigi")

    /// `ABC` on the symbol pages while the GoodTaigi grid is on: English, whichever mode they were opened in.
    /// Acts on press (`ActionHandler.handle(_:on:)`).
    static let goodTaigiEnglish = KeyboardAction.custom(named: "goodTaigiEnglish")

    /// Whether this is one of the two keys above, which look like the `123` / `ABC` keys.
    var isGoodTaigiSwitch: Bool {
        self == .goodTaigi || self == .goodTaigiEnglish
    }
}

extension ActionHandler {
    // The grid handles touch-down itself. Play once per contact, never once per emitted letter.
    func goodTaigiFeedback() {
        if feedbackContext.settings.isAudioFeedbackEnabled {
            AudioServicesPlaySystemSound(1104)
        }
        if feedbackContext.settings.isHapticFeedbackEnabled {
            UIImpactFeedbackGenerator(style: .medium).impactOccurred(intensity: 1)
        }
    }

    /// An empty pair of marks the grid just typed, which one Backspace takes back.
    struct GridPair {
        let document: UUID
        let generation: UInt64
        let marks: String
    }

    /// Types a mark of the grid. `suggestion` is the candidate it commits first: both are one input
    /// event, so the host gets one write — two in one turn arrive mark first (`HostTextWriter`).
    @discardableResult
    func insertGridMark(_ mark: String, committing suggestion: AutocompleteSuggestion? = nil) -> GridPair? {
        guard ["（）", "「」", "〈〉", "《》", "()", "’’", "””", "\"\""].contains(mark) else {
            guard let suggestion else {
                handle(.character(mark))
                return nil
            }
            performInputEvent {
                handleSuggestionSelection(suggestion)
                _ = handleCharacterInput(mark)
            }
            keyboardController?.performAutocomplete()
            return nil
        }
        performInputEvent {
            if let suggestion {
                handleSuggestionSelection(suggestion)
            }
            commitCompositionWithLeadingHyphenSwallow()
            hostText.insertPair(mark)
            recordExternalCommitAfterComposition(mark)
            nextWordController.clearDisplay()
        }
        let document = controllerContext.textDocumentProxy.documentIdentifier
        return GridPair(document: document, generation: composingManager.currentGeneration, marks: mark)
    }

    /// Deletes `pair` while the caret is still between its marks.
    func deleteGridPair(_ pair: GridPair) -> Bool {
        hostText.flushDeferredWrite()
        let proxy = controllerContext.textDocumentProxy
        guard !composingManager.isComposing, composingManager.currentGeneration == pair.generation, proxy.documentIdentifier == pair.document,
              proxy.selectedText?.isEmpty != false, proxy.documentContextBeforeInput?.last == pair.marks.first,
              proxy.documentContextAfterInput?.first == pair.marks.last else { return false }
        clearSpaceMarks()
        nextWordController.resetAndClearUI()
        proxy.adjustTextPosition(byCharacterOffset: 1)
        // Never erase an unrelated character if the host refused the caret movement.
        guard proxy.documentContextBeforeInput?.hasSuffix(pair.marks) == true else { return false }
        hostText.deleteBackward()
        hostText.deleteBackward()
        return true
    }

    func handleCustomAction(_ name: String) {
        switch name {
        case "translate":
            handleTranslateToggle()
        case "goodTaigi":
            showLetters(of: settings.inputMode == .english ? settings.lastTaigiInputMode : settings.inputMode)
        default:
            break
        }
    }

    func showLetters(of mode: InputMode) {
        if settings.inputMode != mode {
            commitCompositionForSpaceFlick()
            settings.inputMode = mode
        }
        // The keyboard view follows the mode on the main queue (`UserDefaults.didChangeNotification`); turning
        // the page behind it keeps the letters of the mode just left from showing in between.
        DispatchQueue.main.async { [keyboardContext] in
            keyboardContext.keyboardType = .alphabetic
        }
    }

    /// Toggle romanization / Hanji display mode
    func handleTranslateToggle() {
        keyboardContext.toggleTranslateSwapped()
        if feedbackContext.settings.isHapticFeedbackEnabled {
            UIImpactFeedbackGenerator(style: .medium).impactOccurred(intensity: 1)
        }
    }

    /// Open main app settings page
    func openMainAppSettings() {
        guard let url = URL(string: "taigikeyboard://"),
              let controller = keyboardController else { return }
        controller.openUrl(url)
    }
}
