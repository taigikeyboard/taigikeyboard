// Swipe typing (experimental): starts and stops the touch watcher with the
// Swipe Typing setting. With the setting off nothing is installed — no recogniser, no trail view,
// no key-frame measuring — so the keyboard is exactly what it was.

import KeyboardKit
import SwiftUI
import UIKit

extension KeyboardViewController {
    /// Follows the setting: called on every settings sync (`syncSettings()`), a no-op when nothing changed.
    func refreshSwipeTypingIfNeeded() {
        guard !isCleanedUp else { return }
        let isEnabled = keyboardSettings.isSwipeTypingEnabled
        if isEnabled, swipeTyping == nil {
            let controller = SwipeTypingController(
                surface: swipeTypingSurface,
                dependencies: SwipeTypingController.Dependencies(
                    isAllowed: { [weak self] in self?.isSwipeTypingAllowedNow ?? false },
                    lexiconKind: { [weak self] in
                        (self?.keyboardSettings.inputMode).flatMap(SwipeLexiconStore.Kind.init(inputMode:))
                    },
                    actionHandler: { [weak self] in self?.actionHandler },
                    trailColor: { [weak self] in self?.swipeTrailColor ?? .label },
                    recordingDirectory: { [weak self] in
                        self?.hasFullAccess == true ? SharedSettings.sharedContainerURL : nil
                    },
                ),
            )
            controller.install(in: view)
            swipeTyping = controller
        } else if !isEnabled, swipeTyping != nil {
            tearDownSwipeTyping()
        }
    }

    /// Removes the touch watcher and the trail. Safe from `deinit`: it never touches `view`.
    func tearDownSwipeTyping() {
        swipeTyping?.uninstall()
        swipeTyping = nil
    }

    /// Swipes write Latin letters: a Tâi-lô / Pe̍h-ōe-jī / English letter page. Panels are the
    /// keyboard view's to report (`SwipeTypingSurface.isPanelOpen`).
    private var isSwipeTypingAllowedNow: Bool {
        SwipeTypingKeys.isAllowed(
            inputMode: keyboardSettings.inputMode,
            isAlphabeticPage: state.keyboardContext.keyboardType == .alphabetic,
            isPanelOpen: swipeTypingSurface.isPanelOpen,
        )
    }

    /// The theme's key-text colour (adaptive label colour when the theme sets none), as on the keys.
    private var swipeTrailColor: UIColor {
        keyboardSettings.snapshot(for: state.keyboardContext.colorScheme)
            .colorSettings.keyTextColor
            .map { UIColor($0.color) } ?? .label
    }
}
