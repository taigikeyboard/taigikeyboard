import Foundation
import SwiftUI

/// Keyboard-extension UI-facing settings contract.
///
/// Non-engine counterpart to `EngineSettingsProvider`: covers appearance,
/// input-mode writes, full-access writes, and exposes the App Group
/// `UserDefaults` the controller binds to `UserDefaults.didChangeNotification`
/// for cross-process settings sync.
///
/// ### Live-read semantics
/// Each property access reads the backing store fresh, so a setting change
/// in the host app becomes visible on the next read inside the keyboard
/// extension without the controller being reconstructed. This mirrors the
/// contract `EngineSettingsProvider` documents for engine-layer reads.
///
/// ### Consistency boundary
/// `snapshot(for:)` is the per-render-cycle consistency anchor. Hot render
/// paths should call it once and read the returned struct, rather than
/// referencing the live properties multiple times in the same body evaluation.
///
/// ### Scope
/// This is keyboard-extension / UI-facing only. Engine-layer code must not
/// depend on this protocol — it remains on `EngineSettings` /
/// `EngineSettingsProvider` (Foundation-only, read-only).
protocol KeyboardEnvironment: AnyObject {
    var inputMode: InputMode { get set }
    var isFullAccessEnabled: Bool { get set }
    // "default" is the factory appearance; built-in themes pick light/dark by colorScheme.
    // Font is a global setting and is deliberately not part of this bundle.
    func resolvedAppearance(for colorScheme: ColorScheme) -> ThemeAppearance
    // Global setting, not per-theme: read directly by call sites with no per-render snapshot.
    var fontType: FontType { get }
    var keyboardLayoutType: KeyboardLayoutType { get }
    // The custom layout replacing the keys of `keyboardLayoutType`'s table, if any.
    var activeCustomLayout: CustomLayout? { get }
    // Live read (not in the snapshot): a toolbar pick re-renders through KeyboardContext.objectWillChange.
    var oneHandedMode: OneHandedMode { get }
    // Live read: the controller re-evaluates it on every size change and settings sync.
    var splitKeyboardMode: SplitKeyboardMode { get }
    // Live reads: the space bar publishes its frame only while the flick is on, the controller
    // watches touches only then, and a flick in English goes back to the Taigi mode used last.
    var isSpaceFlickEnabled: Bool { get }
    var lastTaigiInputMode: InputMode { get }
    // Live read: the keys publish their frames only while it is on, the controller watches touches only then.
    var isSwipeTypingEnabled: Bool { get }
    // Live read: the English service asks it for every strip it builds after a finished word.
    var isEnglishNextWordEnabled: Bool { get }

    /// App Group `UserDefaults` used as the notification filter for
    /// `UserDefaults.didChangeNotification`. The controller observes changes
    /// on this object to pick up writes made by the host app.
    var settingsUserDefaults: UserDefaults { get }

    // The snapshot's colorSettings is already resolved for colorScheme (built-in light/dark decided here).
    func snapshot(for colorScheme: ColorScheme) -> SettingsSnapshot
}

extension SharedSettings: KeyboardEnvironment {
    var settingsUserDefaults: UserDefaults {
        Self.sharedUserDefaults
    }
}
