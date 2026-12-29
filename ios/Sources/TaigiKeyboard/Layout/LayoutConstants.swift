// Key widths as a fraction of screen width, portrait and landscape. Values follow the stock iOS
// keyboard and KeyboardKit defaults; LayoutConverter turns them into itemWidth.

import CoreGraphics

enum LayoutConstants {
    // MARK: - Bottom Row

    /// System keys on the bottom row (123, emoji, globe).
    enum BottomSystemButton {
        /// 30% wider than a letter key (10%).
        static let portrait: CGFloat = 0.13

        static let landscape: CGFloat = 0.10
    }

    enum ReturnButton {
        /// Compact width for Taigi and symbol layouts whose bottom rows also carry 文/A,
        /// punctuation, or TPS consonants. Mirrors Android `KeyboardLayoutSolver` (`0.15` / `0.095`).
        static let portrait: CGFloat = 0.15

        static let landscape: CGFloat = 0.095

        /// Stock iOS / KeyboardKit width for the English alphabetic layout, whose bottom row has
        /// no extra keys to the right of the space bar (matches Apple's built-in iOS English
        /// keyboard and centers the space bar on no-globe iPhones).
        static let englishPortrait: CGFloat = 0.25

        static let englishLandscape: CGFloat = 0.195
    }

    /// The key back to the GoodTaigi grid on the English and symbol rows: what the compact Return leaves
    /// of the wide one in either orientation, so the English space bar keeps its place and width.
    static let goodTaigiKey: CGFloat = 0.10

    // MARK: - Letter Rows

    /// Shift and Backspace — wide enough for a comfortable hit target.
    static let shiftBackspace: CGFloat = 0.13
}
