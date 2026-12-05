// Split keyboard on a wide screen: reads what the extension can observe about its size, and
// re-renders the keys when the split decision flips (fold / unfold, rotation, a settings change).
//
// Whether to split never depends on a fold API: Automatic uses sizes only
// (`SplitKeyboardTrigger`), Always uses nothing.

import KeyboardKit
import UIKit

private let splitLogger = DebugLogger(category: "KeyboardViewController+SplitKeyboard")

extension KeyboardViewController {
    /// What `SplitKeyboardTrigger` decides from: the keyboard view's own width and the screen its
    /// window is on. Before the view is in a window it has neither; a keyboard spans its screen,
    /// so the main screen stands in until the first layout pass.
    var splitKeyboardMetrics: SplitKeyboardTrigger.Metrics {
        let screenSize = (view.window?.screen ?? UIScreen.main).bounds.size
        let viewWidth = view.bounds.width
        return SplitKeyboardTrigger.Metrics(
            keyboardWidth: viewWidth > 0 ? viewWidth : screenSize.width,
            screenSize: screenSize,
            isPhone: UIDevice.current.userInterfaceIdiom == .phone,
        )
    }

    /// The gap of the split keyboard now, or nil when the rows stay whole. Read live: the setting
    /// is in the App Group, the size changes with the fold.
    var currentSplitGapFraction: CGFloat? {
        guard keyboardSettings.splitKeyboardMode.isSplit(for: splitKeyboardMetrics) else { return nil }
        return SplitKeyboardLayout.gapFraction
    }

    /// Re-renders the keys when the split decision changed since the last call. Same path as a
    /// custom-layout switch (`KeyboardContext.notifyDisplayChange()`): the layout is rebuilt in
    /// place, so the keyboard stays up and the composing text and candidates are kept.
    /// Called on every layout pass (fold / unfold and rotation resize the view) and on a settings
    /// sync; a no-op when nothing changed.
    func refreshSplitKeyboardIfNeeded() {
        guard !isCleanedUp else { return }
        let gapFraction = currentSplitGapFraction
        guard lastSplitGapFraction != gapFraction else { return }
        splitLogger.debug("[SPLIT] gap \(lastSplitGapFraction.map { "\($0)" } ?? "none") -> \(gapFraction.map { "\($0)" } ?? "none") width=\(view.bounds.width)")
        lastSplitGapFraction = gapFraction
        state.keyboardContext.notifyDisplayChange()
    }
}
