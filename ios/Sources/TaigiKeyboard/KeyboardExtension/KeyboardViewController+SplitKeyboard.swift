// Split keyboard: reads what the extension can observe about its size, holds a split forced from
// the callout on a screen that does not split by itself, and re-renders the keys when the split
// state changes (fold / unfold, rotation, a settings change, one-handed mode on or off).
//
// Whether to split never depends on a fold API, on purpose: the size rule covers the one foldable
// iPhone so far (`SplitKeyboardTrigger`).

import KeyboardKit
import UIKit

private let splitLogger = DebugLogger(category: "KeyboardViewController+SplitKeyboard")

extension KeyboardViewController {
    /// What `SplitKeyboardTrigger` decides from: the keyboard view's own width and the screen its
    /// window is on. Before the view is in a window it has neither width nor screen; a keyboard
    /// spans its screen, so the main screen stands in until the first layout pass, which
    /// re-checks (`viewDidLayoutSubviews`).
    var splitKeyboardMetrics: SplitKeyboardTrigger.Metrics {
        let screenSize = (view.window?.screen ?? UIScreen.main).bounds.size
        let viewWidth = view.bounds.width
        return SplitKeyboardTrigger.Metrics(
            keyboardWidth: viewWidth > 0 ? viewWidth : screenSize.width,
            screenSize: screenSize,
        )
    }

    /// The split state now. Read live: the settings are in the App Group, the size changes with
    /// the fold. First drops a manual split that no longer holds (one-handed mode, a new screen
    /// size), so it does not come back when one-handed mode ends or the screen turns back.
    func resolveSplitKeyboardState() -> SplitKeyboardTrigger.State {
        let metrics = splitKeyboardMetrics
        let oneHandedMode = keyboardSettings.oneHandedMode
        manualSplitKeyboard = SplitKeyboardTrigger.keptManualSplit(
            manualSplitKeyboard,
            metrics: metrics,
            oneHandedMode: oneHandedMode,
        )
        return SplitKeyboardTrigger.resolve(
            metrics: metrics,
            isEnabled: keyboardSettings.isSplitKeyboardEnabled,
            manualSplit: manualSplitKeyboard,
            oneHandedMode: oneHandedMode,
        )
    }

    /// Re-renders the keys when the split state changed since the layout was last built. Same
    /// path as a custom-layout switch (`KeyboardContext.notifyDisplayChange()`): the layout is
    /// rebuilt in place, so the keyboard stays up and the composing text and candidates are kept.
    /// Called on every layout pass (fold / unfold and rotation resize the view) and on a settings
    /// sync; a no-op when nothing changed.
    func refreshSplitKeyboardIfNeeded() {
        guard !isCleanedUp else { return }
        let split = resolveSplitKeyboardState()
        guard lastSplitKeyboardState != split else { return }
        splitLogger.debug("[SPLIT] eligible=\(split.isEligible) manual=\(manualSplitKeyboard != nil) gap=\(split.geometry.map { "\($0.gapWidth)" } ?? "none") width=\(view.bounds.width)")
        lastSplitKeyboardState = split
        state.keyboardContext.notifyDisplayChange()
    }

    /// The callout's Split tap (`SplitKeyboardTrigger.nextToggleState`). On a screen that splits
    /// by itself it toggles the Split Keyboard setting; on any other it toggles a split for this
    /// screen size only, never stored. Either way a docked side is left. Re-renders through
    /// `refreshSplitKeyboardIfNeeded()`; the rebuilt layout reads the new state live (`createKeyboardView`).
    /// Mirrors Android `ToolbarManager.toggleSplitKeyboard`.
    func toggleSplitKeyboard() {
        let settings = SharedSettings.shared
        let metrics = splitKeyboardMetrics
        let next = SplitKeyboardTrigger.nextToggleState(
            SplitKeyboardTrigger.ToggleState(
                oneHandedMode: settings.oneHandedMode,
                isEnabled: settings.isSplitKeyboardEnabled,
                manualSplit: manualSplitKeyboard,
            ),
            metrics: metrics,
        )
        // The measured sizes decide whether a forced split fits: logged so a tap that changes
        // nothing on a device can be told apart from a split that is dropped later.
        splitLogger.debug("[SPLIT] toggle keyboardWidth=\(metrics.keyboardWidth) screen=\(metrics.screenSize.width)x\(metrics.screenSize.height) manual=\(next.manualSplit != nil)")
        manualSplitKeyboard = next.manualSplit
        // Writes only changed values: every App Group write also fires `didChangeNotification` →
        // `syncSettings()`.
        if settings.oneHandedMode != next.oneHandedMode {
            settings.oneHandedMode = next.oneHandedMode
        }
        if settings.isSplitKeyboardEnabled != next.isEnabled {
            settings.isSplitKeyboardEnabled = next.isEnabled
        }
        // Same path as a layout pass: re-renders only if the split state really changed, and
        // records it, so the next layout pass does not re-render a second time.
        refreshSplitKeyboardIfNeeded()
    }
}
