// ActionHandler extension: custom button actions (translate toggle, open main app).

import AudioToolbox
import Foundation
import KeyboardKit

extension KeyboardAction {
    /// Back to the GoodTaigi grid, in the Taigi mode used last.
    static let goodTaigi = KeyboardAction.custom(named: "goodTaigi")
}

extension ActionHandler {
    // The grid handles touch-down itself. Play once per contact, never once per emitted letter.
    func goodTaigiFeedback() {
        if feedbackContext.settings.isAudioFeedbackEnabled {
            AudioServicesPlaySystemSound(1104)
        }
        if feedbackContext.settings.isHapticFeedbackEnabled {
            triggerHapticFeedback(.lightImpact)
        }
    }

    struct GridPair {
        let document: UUID
        let generation: UInt64
        let before: String
        let after: String
    }

    func insertGridMark(_ mark: String) -> GridPair? {
        let pair = ["（）", "「」", "〈〉", "《》", "()", "’’", "””", "\"\""].contains(mark)
        guard pair || mark == "..." else {
            handle(.character(mark))
            return nil
        }
        performInputEvent {
            commitCompositionWithLeadingHyphenSwallow()
            hostText.insert(mark)
            recordExternalCommitAfterComposition(mark)
            nextWordController.clearDisplay()
        }
        guard pair else { return nil }
        let proxy = controllerContext.textDocumentProxy
        proxy.adjustTextPosition(byCharacterOffset: -1)
        if let before = proxy.documentContextBeforeInput, let after = proxy.documentContextAfterInput,
           before.last == mark.first, after.first == mark.last
        {
            return GridPair(document: proxy.documentIdentifier, generation: composingManager.currentGeneration, before: before, after: after)
        }
        return nil
    }

    func deleteGridPair(_ anchor: GridPair) -> Bool {
        let proxy = controllerContext.textDocumentProxy
        guard !composingManager.isComposing, composingManager.currentGeneration == anchor.generation, proxy.documentIdentifier == anchor.document,
              proxy.selectedText?.isEmpty != false, proxy.documentContextBeforeInput == anchor.before,
              proxy.documentContextAfterInput == anchor.after else { return false }
        clearSpaceMarks()
        nextWordController.resetAndClearUI()
        proxy.adjustTextPosition(byCharacterOffset: 1)
        // Never erase an unrelated character if the host refused the caret movement.
        guard let right = anchor.after.first, proxy.documentContextBeforeInput?.hasSuffix(String(anchor.before.suffix(1)) + String(right)) == true else { return false }
        hostText.deleteBackward()
        hostText.deleteBackward()
        return true
    }

    func handleCustomAction(_ name: String) {
        switch name {
        case "translate":
            handleTranslateToggle()
        case "goodTaigi":
            showGoodTaigiGrid()
        default:
            break
        }
    }

    private func showGoodTaigiGrid() {
        if settings.inputMode == .english {
            commitCompositionForSpaceFlick()
            settings.inputMode = settings.lastTaigiInputMode
        }
        // The keyboard view follows the mode on the main queue (`UserDefaults.didChangeNotification`); turning
        // the page behind it keeps the English letters from showing in between.
        DispatchQueue.main.async { [keyboardContext] in
            keyboardContext.keyboardType = .alphabetic
        }
    }

    /// Toggle romanization / Hanji display mode
    func handleTranslateToggle() {
        keyboardContext.toggleTranslateSwapped()
        if feedbackContext.settings.isHapticFeedbackEnabled {
            triggerHapticFeedback(.lightImpact)
        }
    }

    /// Open main app settings page
    func openMainAppSettings() {
        guard let url = URL(string: "taigikeyboard://"),
              let controller = keyboardController else { return }
        controller.openUrl(url)
    }
}
