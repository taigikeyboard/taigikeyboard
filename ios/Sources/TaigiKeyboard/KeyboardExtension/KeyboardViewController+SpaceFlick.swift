// Space-bar flick: starts and stops the touch watcher with its setting (off by default), and
// switches the input mode when a flick is made. With the setting off nothing is installed — no
// recogniser, no space-bar frame measuring.

import KeyboardKit
import UIKit

extension KeyboardViewController {
    /// Follows the setting: called on every settings sync (`syncSettings()`), a no-op when nothing changed.
    func refreshSpaceFlickIfNeeded() {
        guard !isCleanedUp else { return }
        let isEnabled = keyboardSettings.isSpaceFlickEnabled
        if isEnabled, spaceFlick == nil {
            let controller = SpaceFlickController(controller: self)
            controller.install(in: view)
            spaceFlick = controller
        } else if !isEnabled, spaceFlick != nil {
            tearDownSpaceFlick()
        }
    }

    /// Removes the touch watcher. Safe from `deinit`: it never touches `view`.
    func tearDownSpaceFlick() {
        spaceFlick?.uninstall()
        spaceFlick = nil
    }

    /// Whether a flick may start now (`SpaceFlickController`): no panel open, and a keyboard page
    /// with a space bar. The emoji keyboard has none (its frame may be a stale one from the page
    /// before); panels are the keyboard view's to report (`SpaceFlickSurface.isPanelOpen`). A
    /// composition under way is no bar: the flick commits it (`switchInputModeForSpaceFlick()`).
    var isSpaceFlickAllowedNow: Bool {
        actionHandler != nil
            && state.keyboardContext.keyboardType != .emojis
            && !spaceFlickSurface.isPanelOpen
    }

    /// A flick was made (`SpaceFlickController`): English ↔ the Taigi mode used last, through the
    /// same write as the toolbar's mode buttons. `syncSettings()` then swaps the autocomplete
    /// service, and the keyboard view moves its toolbar's selected mode on the settings change.
    func switchInputModeForSpaceFlick() {
        // A long press that began in the meantime owns the touch: it moved the cursor.
        guard !isCleanedUp, !state.keyboardContext.isSpacebarDragGestureActive else { return }
        // The switch resets the composition (`syncSettings()`): commit it first, so a flick in the
        // middle of a syllable keeps what was typed and switches, as the user meant.
        actionHandler?.commitCompositionForSpaceFlick()
        keyboardSettings.inputMode = SpaceFlick.toggledMode(
            from: keyboardSettings.inputMode,
            lastTaigi: keyboardSettings.lastTaigiInputMode,
        )
    }
}
