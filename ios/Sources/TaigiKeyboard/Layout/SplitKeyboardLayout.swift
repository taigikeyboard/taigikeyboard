// Split keyboard geometry: how wide the empty gap between the halves is, where each key row
// breaks, and how wide each key of a half is. LayoutConverter builds the rows; this file only
// decides, and where a split row's invisible inner hit zones go. Mirrors Android
// `SplitKeyboardPolicy` (gap and row rules) except the odd-row center-key repeat (`halves(of:)`),
// and without the hinge clearance, on purpose (`SplitKeyboardTrigger`): on the one foldable iPhone so far the keyboard spans the
// inner screen, so the centred gap (96 pt and up) already covers the crease. Android's clearance
// (fold width + 2 × 12 dp, halves kept off the fold) is only needed for a fold away from the
// keyboard's centre; revisit with iOS 27.1's `.division` reserved region if that ever happens.

import CoreGraphics

enum SplitKeyboardLayout {
    // CROSS-PLATFORM INVARIANT — mirrors Android `SplitKeyboardPolicy` MIN_SPLIT_GAP_FRACTION,
    // MIN_SPLIT_GAP_DP, MAX_SPLIT_HALF_WIDTH_DP and MIN_SPLIT_HALF_WIDTH_DP (points for dp).
    static let minimumGapFraction: CGFloat = 0.18
    static let minimumGapWidth: CGFloat = 96
    static let maximumHalfWidth: CGFloat = 300
    static let minimumHalfWidth: CGFloat = 180

    // iOS only, no Android counterpart: Android has no split forced from the callout
    // (`manualGeometry(keyboardWidth:)`). A forced split narrows the gap to keep halves of 200 pt,
    // down to a 64 pt gap (still about a key and a half of empty space), and then keeps the
    // 180 pt halves above.
    static let manualMinimumGapWidth: CGFloat = 64
    static let manualPreferredHalfWidth: CGFloat = 200

    /// Fewest letter keys a half is sized for: half of a 10-key row, so a page whose halves are
    /// all short keeps phone-sized keys instead of stretching them.
    static let minimumLettersPerHalf: CGFloat = 5

    /// Two equal halves flush with the keyboard's edges and an empty gap between them.
    struct Geometry: Equatable {
        var keyboardWidth: CGFloat
        var gapWidth: CGFloat

        var halfWidth: CGFloat {
            (keyboardWidth - gapWidth) / 2
        }

        /// The gap's share of the row, what `LayoutConverter` lays the rows out with.
        var gapFraction: CGFloat {
            gapWidth / keyboardWidth
        }
    }

    /// Android's no-fold geometry: the gap is the largest of 18% of the width, 96 pt and what
    /// keeps each half at most 300 pt, capped so each half stays at least 180 pt. Nil (whole rows)
    /// when even no gap at all leaves halves of 180 pt.
    static func geometry(keyboardWidth width: CGFloat) -> Geometry? {
        guard width > 0 else { return nil }
        let maximumGap = width - 2 * minimumHalfWidth
        guard maximumGap > 0 else { return nil }
        let gap = max(width * minimumGapFraction, minimumGapWidth, width - 2 * maximumHalfWidth)
        return Geometry(keyboardWidth: width, gapWidth: min(gap, maximumGap))
    }

    /// The geometry of a split forced on a screen that does not split by itself (iOS only): the
    /// automatic gap, narrowed where it would leave halves under 200 pt, but never under 64 pt.
    /// The automatic gap from 496 pt up (the outer screen of a book-style foldable in landscape,
    /// 678 pt, keeps 122 pt); 66 pt and halves of 200 pt on that outer screen in portrait
    /// (466 pt); 64 pt below 464 pt. Nil (whole rows) on a keyboard narrower than 424 pt, the
    /// width of two 180 pt halves and a 64 pt gap: the 430 / 440 pt iPhones in portrait still
    /// split, the narrower ones do not.
    static func manualGeometry(keyboardWidth width: CGFloat) -> Geometry? {
        guard let automatic = geometry(keyboardWidth: width) else { return nil }
        let narrowed = min(automatic.gapWidth, width - 2 * manualPreferredHalfWidth)
        let gap = max(narrowed, manualMinimumGapWidth)
        guard width - gap >= 2 * minimumHalfWidth else { return nil }
        return Geometry(keyboardWidth: width, gapWidth: gap)
    }

    // MARK: - Rows

    /// Index up to which a space bar repeats in both halves even past the row's midpoint.
    /// Mirrors Android `SplitKeyboardPolicy.splitRow` (`spaceIndex in 0..max(midSplit, 4)`): a
    /// short bottom row with several keys before its space bar (English on an iPad in a `.url` /
    /// `.emailAddress` field, PhahTaigi / MOE1 with the globe key and no 文 key) still repeats it.
    static let minimumSpaceRepeatIndex = 4

    /// The two halves of `row`:
    /// - A space bar at or before the midpoint (`(count + 1) / 2`, or index 4 on a shorter row)
    ///   repeats at the inner edge of both halves, so either thumb reaches it. As on Android.
    /// - Any other row breaks at the midpoint with nothing repeated; an odd row gives its extra
    ///   key to the left half (`a s d f g | h j k l`, `⇧ z x c v | b n m ⌫`). Android repeats the
    ///   center key (`g`, `v`) in both halves instead; iOS leaves the halves' inner keys single
    ///   and gives each an invisible hit zone in the gap (`innerHitZoneWidth`), so the far thumb
    ///   still reaches it without the keyboard showing a key twice.
    static func halves(of row: [KeyDef]) -> (left: [KeyDef], right: [KeyDef]) {
        guard !row.isEmpty else { return ([], []) }
        let midSplit = (row.count + 1) / 2
        if let spaceIndex = row.firstIndex(of: .space), spaceIndex <= max(midSplit, minimumSpaceRepeatIndex) {
            return (Array(row[...spaceIndex]), Array(row[spaceIndex...]))
        }
        return (Array(row[..<midSplit]), Array(row[midSplit...]))
    }

    // MARK: - Inner hit zones

    /// Width of an inner hit zone, in letter keys, and the most of the gap one may take: two
    /// zones never cover more than half the gap, so its middle stays empty.
    static let innerHitZoneLetters: CGFloat = 0.5
    static let innerHitZoneMaximumGapShare: CGFloat = 0.25

    /// Whether a split row gets inner hit zones: both halves end on a character key at the gap
    /// (a repeated space bar already sits on both sides).
    static func hasInnerHitZones(left: [KeyDef], right: [KeyDef]) -> Bool {
        guard case .char = left.last, case .char = right.first else { return false }
        return true
    }

    /// Width of each of a row's two inner hit zones, in the unit of `letterWidth` and `gapWidth`:
    /// half a letter key, capped at a quarter of the gap. The zone beside the left half types the
    /// right half's first key and the zone beside the right half the left half's last key, so a
    /// thumb that reaches past its own half types the key it was reaching for.
    static func innerHitZoneWidth(letterWidth: CGFloat, gapWidth: CGFloat) -> CGFloat {
        max(0, min(letterWidth * innerHitZoneLetters, gapWidth * innerHitZoneMaximumGapShare))
    }

    // MARK: - Key widths

    /// How a key of a half is sized, in letter keys.
    enum KeySize: Equatable {
        /// Scales with the letter width and never shrinks: a character key is 1. Keeps the
        /// letter keys the same width on every row and in both halves.
        case letters(CGFloat)
        /// A function key's split width (`keySize(for:)`). Shrinks to fit when its half is full.
        case fixed(CGFloat)
        /// A space bar: takes what its half leaves.
        case flexible

        /// The least a key of this size takes when it shrinks: a letter key all of its width, a
        /// function key that is narrower than a letter key all of its own.
        var minimumLetters: CGFloat {
            switch self {
            case let .letters(scale): scale
            case let .fixed(scale): min(scale, 1)
            case .flexible: 1
            }
        }
    }

    // CROSS-PLATFORM INVARIANT — mirrors Android KeyboardLayoutSolver SPLIT_* slot fractions
    // (#1272), in letter keys (Android's fractions over a 0.1 letter slot): Shift / Backspace
    // 0.12, the bottom-row system keys 0.095, Return 0.12, the 文 key 0.12. The same in portrait
    // and landscape, unlike a whole row (`LayoutConstants`). Drift causes silent divergence.
    static let shiftBackspaceLetters: CGFloat = 1.2
    static let systemKeyLetters: CGFloat = 0.95
    static let returnLetters: CGFloat = 1.2
    static let translateLetters: CGFloat = 1.2

    /// A key's size on a split row. Fixed ratios that do not depend on the orientation: a split
    /// keyboard is wide in both, and the halves are sized from the keyboard's own width.
    static func keySize(for keyDef: KeyDef) -> KeySize {
        switch keyDef {
        case .char: .letters(1)
        case .space: .flexible
        case .shift, .backspace: .fixed(shiftBackspaceLetters)
        case .return: .fixed(returnLetters)
        case .translate: .fixed(translateLetters)
        case .numeric, .symbolic, .alphabetic, .globe, .emoji: .fixed(systemKeyLetters)
        }
    }

    /// The letter-key width on a split page, in the unit of `halfWidth`: the widest half (keys at
    /// their minimum) fills its half, and no half is sized for fewer than five letters.
    /// The built-in pages all come to five letter keys a half.
    static func letterWidth(halves: [[KeySize]], halfWidth: CGFloat) -> CGFloat {
        let widest = halves.map { half in half.reduce(0) { $0 + $1.minimumLetters } }.max() ?? 0
        return halfWidth / max(minimumLettersPerHalf, widest)
    }

    /// The width of each key of `half`, and the room it leaves unused, in the unit of `halfWidth`.
    /// Letter keys take `letterWidth` each; function keys their split width, scaled down
    /// together when they do not fit; space bars share the rest. A half with no space bar
    /// that is not full leaves `slack`: the caller adds it to the gap, so the keys stay flush
    /// with the keyboard's outer edge (Android aligns the halves the same way).
    static func widths(
        of half: [KeySize],
        letterWidth: CGFloat,
        halfWidth: CGFloat,
    ) -> (widths: [CGFloat], slack: CGFloat) {
        var letters: CGFloat = 0
        var fixed: CGFloat = 0
        var flexibleCount = 0
        for size in half {
            switch size {
            case let .letters(scale): letters += scale * letterWidth
            case let .fixed(scale): fixed += scale * letterWidth
            case .flexible: flexibleCount += 1
            }
        }
        let roomForFixed = max(0, halfWidth - letters - CGFloat(flexibleCount) * letterWidth)
        let fixedScale: CGFloat = fixed > roomForFixed ? roomForFixed / fixed : 1
        let fixedTotal = fixed * fixedScale
        let rest = max(0, halfWidth - letters - fixedTotal)
        let flexibleWidth = flexibleCount > 0 ? rest / CGFloat(flexibleCount) : 0
        let widths = half.map { size -> CGFloat in
            switch size {
            case let .letters(scale): scale * letterWidth
            case let .fixed(scale): scale * letterWidth * fixedScale
            case .flexible: flexibleWidth
            }
        }
        return (widths, flexibleCount > 0 ? 0 : rest)
    }
}
