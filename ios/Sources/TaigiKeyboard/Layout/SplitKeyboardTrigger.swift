// When the split keyboard turns on. Mirrors Android `SplitKeyboardPolicy.isSplitEligible` /
// `resolveSplitSpec`: the keys split by themselves on a wide keyboard on a large screen. Android's
// vertical-fold case is left out on purpose: Android reads the fold because it runs on many
// foldable shapes; the one foldable iPhone so far (book-style, 466 × 678 pt outer screen, inner
// screen 626 pt and up) is covered by the size rule below, and its crease sits in the middle of
// the centred gap. iOS 27.1's `UIView.ReservedRegion` (`.division`) / `UIHingeInteraction` would
// be the counterpart; revisit when there is more than one foldable iPhone. Unlike Android,
// the callout's Split also forces a split on a screen that does not split by itself
// (`ManualSplit`), for as long as the screen keeps its size; where even that does not fit, the
// callout hides Split (`canOfferSplit(metrics:)`).

import CoreGraphics

enum SplitKeyboardTrigger {
    /// What the keyboard extension can observe about where it is shown.
    struct Metrics: Equatable {
        /// Width of the keyboard's own view, in points.
        var keyboardWidth: CGFloat
        /// Size of the screen the keyboard is on, in points (orientation-dependent).
        var screenSize: CGSize
    }

    /// A split forced from the callout's Split on a screen that does not split by itself. Never
    /// stored: it holds while the screen keeps `screenSize`; a fold / unfold or a rotation ends
    /// it, and the automatic rule takes over again.
    struct ManualSplit: Equatable {
        var screenSize: CGSize
    }

    /// What the keyboard shows now. Equatable so the controller re-renders only on a change.
    struct State: Equatable {
        /// The window splits by itself (`isEligible(_:)`): the in-keyboard settings panel offers
        /// the Split Keyboard toggle (the automatic split) only then.
        var isEligible: Bool
        /// A Split tap can split this keyboard (`canOfferSplit(metrics:)`): the one-handed callout
        /// shows its Split cell only then.
        var canOfferSplit: Bool
        /// The geometry the rows split with now, or nil when they stay whole.
        var geometry: SplitKeyboardLayout.Geometry?

        /// Whole keys on a keyboard too narrow for any split.
        static let whole = State(isEligible: false, canOfferSplit: false, geometry: nil)
    }

    /// What the callout's Split toggles: one-handed mode, the Split Keyboard setting and a split
    /// forced on this screen.
    struct ToggleState: Equatable {
        var oneHandedMode: OneHandedMode
        var isEnabled: Bool
        var manualSplit: ManualSplit?
    }

    /// Narrowest keyboard that splits, and smallest screen side that counts as a large screen:
    /// Android's `MIN_SPLIT_CONTAINER_WIDTH_DP` and `LARGE_SCREEN_SW_DP` (600), points standing in
    /// for dp. Every iPhone so far is narrower than 600 pt in portrait and shorter in landscape,
    /// and so is the outer screen of a book-style foldable; its unfolded inner screen is not.
    // CROSS-PLATFORM INVARIANT — mirrors Android SplitKeyboardLayout.kt
    // SplitKeyboardPolicy.MIN_SPLIT_CONTAINER_WIDTH_DP (#1272). Drift causes silent divergence.
    static let minimumKeyboardWidth: CGFloat = 600
    // CROSS-PLATFORM INVARIANT — mirrors Android SplitKeyboardLayout.kt
    // SplitKeyboardPolicy.LARGE_SCREEN_SW_DP (#1272). Drift causes silent divergence.
    static let minimumScreenSmallestSide: CGFloat = 600

    /// Whether the window splits by itself: a keyboard at least 600 pt wide on a large screen
    /// (smaller side at least 600 pt, like an Android tablet, an iPad or an unfolded foldable).
    static func isEligible(_ metrics: Metrics) -> Bool {
        let shortSide = min(metrics.screenSize.width, metrics.screenSize.height)
        return metrics.keyboardWidth >= minimumKeyboardWidth && shortSide >= minimumScreenSmallestSide
    }

    /// Whether the callout's Split can split this keyboard: the window splits by itself, or it is
    /// wide enough for a manual split (`SplitKeyboardLayout.manualGeometry(keyboardWidth:)`, 424 pt
    /// and up). Elsewhere a tap could change nothing, so the callout hides the cell.
    static func canOfferSplit(metrics: Metrics) -> Bool {
        isEligible(metrics) || SplitKeyboardLayout.manualGeometry(keyboardWidth: metrics.keyboardWidth) != nil
    }

    /// The manual split still in force for `metrics`, or nil: one-handed mode ends it, and so does
    /// a new screen size (or a screen that now splits by itself), and a keyboard that has turned
    /// too narrow for the manual gap on the same screen (an iPad window resized under 424 pt).
    static func keptManualSplit(
        _ manualSplit: ManualSplit?,
        metrics: Metrics,
        oneHandedMode: OneHandedMode,
    ) -> ManualSplit? {
        guard let manualSplit,
              oneHandedMode == .off,
              manualSplit.screenSize == metrics.screenSize,
              !isEligible(metrics),
              SplitKeyboardLayout.manualGeometry(keyboardWidth: metrics.keyboardWidth) != nil
        else { return nil }
        return manualSplit
    }

    /// The split state for `metrics` under the Split Keyboard setting, a manual split and
    /// one-handed mode. One-handed mode takes precedence while on, without clearing the setting.
    /// A window that splits by itself follows the setting; any other splits only while a manual
    /// split holds, with the narrower gap of `SplitKeyboardLayout.manualGeometry(keyboardWidth:)`.
    /// Which keyboard pages split is decided when the layout is built
    /// (`CustomLayoutService.isSplittable(_:)`).
    static func resolve(
        metrics: Metrics,
        isEnabled: Bool,
        manualSplit: ManualSplit? = nil,
        oneHandedMode: OneHandedMode,
    ) -> State {
        let splitsByItself = isEligible(metrics)
        let offersSplit = canOfferSplit(metrics: metrics)
        let unsplit = State(isEligible: splitsByItself, canOfferSplit: offersSplit, geometry: nil)
        guard oneHandedMode == .off else { return unsplit }
        if splitsByItself {
            let geometry = isEnabled ? SplitKeyboardLayout.geometry(keyboardWidth: metrics.keyboardWidth) : nil
            return State(isEligible: true, canOfferSplit: true, geometry: geometry)
        }
        guard keptManualSplit(manualSplit, metrics: metrics, oneHandedMode: oneHandedMode) != nil,
              let geometry = SplitKeyboardLayout.manualGeometry(keyboardWidth: metrics.keyboardWidth)
        else { return unsplit }
        return State(isEligible: false, canOfferSplit: offersSplit, geometry: geometry)
    }

    /// The callout's Split tap. Split keys turn whole; anything else (whole keys, or a one-handed
    /// side docked) leaves one-handed mode and splits. A window that splits by itself toggles the
    /// Split Keyboard setting (Android `SplitKeyboardPolicy.nextSplitToggleState`); any other
    /// toggles a manual split on this screen and leaves the setting alone. Where even the manual
    /// split's narrowest gap (64 pt) leaves halves under 180 pt, a keyboard under 424 pt, the tap
    /// changes nothing; the callout hides Split there (`canOfferSplit(metrics:)`).
    static func nextToggleState(_ current: ToggleState, metrics: Metrics) -> ToggleState {
        if isEligible(metrics) {
            let isSplit = current.oneHandedMode == .off && current.isEnabled
            return ToggleState(oneHandedMode: .off, isEnabled: !isSplit, manualSplit: nil)
        }
        guard canOfferSplit(metrics: metrics) else { return current }
        let kept = keptManualSplit(current.manualSplit, metrics: metrics, oneHandedMode: current.oneHandedMode)
        let manualSplit = kept == nil ? ManualSplit(screenSize: metrics.screenSize) : nil
        return ToggleState(oneHandedMode: .off, isEnabled: current.isEnabled, manualSplit: manualSplit)
    }
}
