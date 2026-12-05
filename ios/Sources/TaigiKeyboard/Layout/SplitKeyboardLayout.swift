// Split keyboard geometry: where each key row breaks into a left and a right half, and how wide
// the empty gap between them is. LayoutConverter builds the rows; this file only decides.

import CoreGraphics

enum SplitKeyboardLayout {
    /// Share of the keyboard width the empty gap between the halves takes. Wide enough to keep
    /// every row's gap over the middle of the screen (where a foldable's hinge is) despite the row
    /// stagger, narrow enough to keep the keys larger than on a phone. A quarter of the width;
    /// Android should take the same value when #1005 lands.
    static let gapFraction: CGFloat = 0.25

    /// The two halves of `row` under `layoutType` (which sets the 文 key's width). The split point
    /// balances the key widths of the halves (a tie puts the extra key on the left, like the iPad
    /// split keyboard: `q w e r t | y u i o p`, `a s d f g | h j k l`). A row with a space bar gets
    /// one in each half, so either thumb can type a space; no other key repeats.
    static func halves(of row: [KeyDef], layoutType: KeyboardLayoutType) -> (left: [KeyDef], right: [KeyDef]) {
        guard let spaceIndex = row.firstIndex(of: .space) else {
            let split = balancedSplitIndex(of: row, layoutType: layoutType)
            return (Array(row[..<split]), Array(row[split...]))
        }
        var others = row
        others.remove(at: spaceIndex)
        // Index into `others`: its first `split` keys go left.
        let split = balancedSplitIndex(of: others, layoutType: layoutType)
        if spaceIndex <= split {
            // The space bar sits in the left half (or right at the split): the left half keeps it
            // where it is, the right half opens with a second one.
            return (Array(row[...split]), [.space] + row[(split + 1)...])
        }
        // The space bar sits in the right half: the left half closes with a second one.
        return (Array(row[..<split]) + [.space], Array(row[split...]))
    }

    /// The index that splits `row` into two halves of the most equal width. A space bar weighs
    /// nothing: it stretches to fill whatever its half leaves.
    static func balancedSplitIndex(of row: [KeyDef], layoutType: KeyboardLayoutType) -> Int {
        let weights = row.map { weight(of: $0, layoutType: layoutType) }
        let total = weights.reduce(0, +)
        var bestIndex = 0
        var bestImbalance = CGFloat.infinity
        var leftWidth: CGFloat = 0
        for index in 0 ... row.count {
            if index > 0 {
                leftWidth += weights[index - 1]
            }
            let imbalance = abs(2 * leftWidth - total)
            // On a tie the later index wins, so the left half gets the extra key. The tolerance
            // keeps a tie a tie when the weights (0.13 × 10, …) are not exact in binary.
            if imbalance <= bestImbalance + 1e-9 {
                bestImbalance = imbalance
                bestIndex = index
            }
        }
        return bestIndex
    }

    /// A key's width in letter-key units: the portrait widths `LayoutConverter` gives the keys (a
    /// letter key is a tenth of the row there), the 文 key's from the same
    /// `LayoutConverter.translateKeyScale(for:)`. Only used to pick the split point.
    static func weight(of key: KeyDef, layoutType: KeyboardLayoutType) -> CGFloat {
        switch key {
        case .char: 1
        case .space: 0
        case .shift, .backspace: LayoutConstants.shiftBackspace * 10
        case .numeric, .symbolic, .alphabetic, .globe, .emoji: LayoutConstants.BottomSystemButton.portrait * 10
        case .return: LayoutConstants.ReturnButton.portrait * 10
        case .translate: LayoutConverter.translateKeyScale(for: layoutType)
        }
    }
}
