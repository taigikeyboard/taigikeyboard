// ActionHandler extension: custom button actions (translate toggle, open main app).

import Foundation
import KeyboardKit

extension KeyboardAction {
    /// Back to the GoodTaigi grid, in the Taigi mode used last.
    static let goodTaigi = KeyboardAction.custom(named: "goodTaigi")
}

extension ActionHandler {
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
