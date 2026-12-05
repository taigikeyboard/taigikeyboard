// When the Automatic split keyboard turns on. Kept to this one function on purpose: iOS gives a
// keyboard extension no fold, hinge or posture state, so the decision rests only on sizes the
// extension can observe. If Apple adds a fold API that extensions may read, it replaces
// `automaticSplit(_:)` and nothing else changes.

import CoreGraphics

enum SplitKeyboardTrigger {
    /// What the keyboard extension can observe about where it is shown.
    struct Metrics: Equatable {
        /// Width of the keyboard's own view, in points.
        var keyboardWidth: CGFloat
        /// Size of the screen the keyboard is on, in points (orientation-dependent).
        var screenSize: CGSize
        /// `UIUserInterfaceIdiom.phone`. iPadOS has its own split and floating keyboards.
        var isPhone: Bool
    }

    /// Narrowest keyboard that splits. Every iPhone so far is narrower in portrait (≤ 440 pt),
    /// so the portrait outer screen of a foldable never splits.
    static let minimumKeyboardWidth: CGFloat = 600

    /// Widest screen shape (long side / short side) that splits. Phones are about 2.17
    /// (19.5:9; the iPhone SE 1.78), so a phone in landscape — wide enough to pass the width
    /// test — stays whole. An unfolded book-style foldable is close to square (about 1.2–1.45).
    static let maximumScreenAspectRatio: CGFloat = 1.6

    /// Whether the Automatic setting splits the keys: an iPhone whose keyboard is at least
    /// `minimumKeyboardWidth` wide on a screen no more oblong than `maximumScreenAspectRatio`.
    /// That shape is what an unfolded foldable looks like from inside the extension; the
    /// extension cannot tell an unfolded foldable from any other phone of that shape.
    static func automaticSplit(_ metrics: Metrics) -> Bool {
        guard metrics.isPhone, metrics.keyboardWidth >= minimumKeyboardWidth else { return false }
        let longSide = max(metrics.screenSize.width, metrics.screenSize.height)
        let shortSide = min(metrics.screenSize.width, metrics.screenSize.height)
        guard shortSide > 0 else { return false }
        return longSide / shortSide <= maximumScreenAspectRatio
    }
}
