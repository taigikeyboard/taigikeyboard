import Foundation

/// Split keyboard setting: the key rows break into a left and a right half with an empty gap
/// between them, for two thumbs on a wide screen such as an unfolded foldable. The candidate
/// strip stays full width.
///
/// `rawValue` is the persisted string. Android has no split keyboard yet (#1005); when it lands it
/// should store the same strings.
enum SplitKeyboardMode: String, CaseIterable {
    /// Split when `SplitKeyboardTrigger` says the keyboard is wide and the screen near square.
    case automatic
    /// Always split, with no detection at all.
    case always
    /// Never split.
    case never

    var displayNameKey: StringKey {
        switch self {
        case .automatic: .settingsSplitKeyboardAutomatic
        case .always: .settingsSplitKeyboardAlways
        case .never: .settingsSplitKeyboardNever
        }
    }

    /// Whether the keys split. Only `.automatic` reads `metrics`.
    func isSplit(for metrics: @autoclosure () -> SplitKeyboardTrigger.Metrics) -> Bool {
        switch self {
        case .automatic: SplitKeyboardTrigger.automaticSplit(metrics())
        case .always: true
        case .never: false
        }
    }
}
