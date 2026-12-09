import Foundation

/// Value-type container for the mutually-dismissable overlay panels
/// mounted on `TaigiKeyboardView` (layout / symbol / settings / one-handed callout).
///
/// `CandidateExpandState` is tracked separately as a reference type because
/// it is shared with child views via `@EnvironmentObject`.
struct OverlayPanelState: Equatable {
    var isLayoutExpanded = false
    var isSymbolExpanded = false
    var isSettingsExpanded = false
    var isOneHandedMenuExpanded = false

    /// Any panel open.
    var isAnyOpen: Bool {
        isLayoutExpanded || isSymbolExpanded || isSettingsExpanded || isOneHandedMenuExpanded
    }

    /// A full-width panel (layout / symbol / settings) open; the one-handed callout is not one.
    var isFullWidthPanelOpen: Bool {
        isLayoutExpanded || isSymbolExpanded || isSettingsExpanded
    }

    // Closes all at once; typically called on keyboard-type switch or an outside tap.
    mutating func closeAll() {
        isLayoutExpanded = false
        isSymbolExpanded = false
        isSettingsExpanded = false
        isOneHandedMenuExpanded = false
    }
}
