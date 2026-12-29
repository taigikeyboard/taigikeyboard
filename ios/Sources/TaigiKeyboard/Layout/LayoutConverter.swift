import KeyboardKit
import UIKit

/// Converts KeyDef layout to KeyboardKit's KeyboardLayout
struct LayoutConverter {
    let context: KeyboardContext
    let config: KeyboardLayoutConfiguration
    /// Split keyboard: every row breaks into two halves around an empty gap this share of the
    /// width (`SplitKeyboardLayout`); nil keeps the rows whole. The toolbar above the rows is not
    /// part of the layout and stays full width.
    var splitGapFraction: CGFloat?

    /// Whole-row English alphabetic layout uses the built-in iOS Return width (`0.25` portrait /
    /// `0.195` landscape); Taigi and symbol pages, and English beside the key back to the GoodTaigi
    /// grid, keep the compact width (`0.15` / `0.095`).
    var usesWideReturnKey = false

    /// Entry point: converts [[KeyDef]] to KeyboardLayout. The 文/A key is
    /// dropped where it could flip nothing — Romanization Only (always half-width) and TPS
    /// (always full-width); `.space` is `.available`, so it takes the freed width.
    func convert(_ keyDefs: [[KeyDef]]) -> KeyboardLayout {
        let showsTranslateKey = context.candidateDisplayMode.allowsSwapToggle
            && SharedSettings.shared.keyboardLayoutType != .tps
        // Read once per layout, not per key.
        let typesFullWidth = context.isFullWidthPunctuation
        // Dropped before a split, so the halves are made of the keys actually shown.
        let shownRows = keyDefs.map { row in
            row.filter { keyDef in
                if case .translate = keyDef {
                    return showsTranslateKey
                }
                return true
            }
        }
        guard let splitGapFraction else {
            let itemRows = shownRows.map { row in
                row.map { createItem(from: $0, width: widthFor($0), typesFullWidth: typesFullWidth) }
            }
            return KeyboardLayout(itemRows: itemRows, configuration: config)
        }
        return KeyboardLayout(
            itemRows: splitItemRows(shownRows, gapFraction: splitGapFraction, typesFullWidth: typesFullWidth),
            configuration: config,
        )
    }

    /// Split rows: left half, the gap, right half. Every key gets an explicit share of the row
    /// (`SplitKeyboardLayout.widths`), so both halves are the same width and the letter keys the
    /// same size on every row; KeyboardKit's input-key width (the narrowest row's) plays no part.
    private func splitItemRows(
        _ rows: [[KeyDef]],
        gapFraction: CGFloat,
        typesFullWidth: Bool,
    ) -> [[KeyboardLayoutItem]] {
        let halfWidth = (1 - gapFraction) / 2
        let halves = rows.map { SplitKeyboardLayout.halves(of: $0) }
        let sizes = halves.map { half in
            (left: half.left.map(SplitKeyboardLayout.keySize), right: half.right.map(SplitKeyboardLayout.keySize))
        }
        let letterWidth = SplitKeyboardLayout.letterWidth(
            halves: sizes.flatMap { [$0.left, $0.right] },
            halfWidth: halfWidth,
        )
        return zip(halves, sizes).map { half, size in
            let left = SplitKeyboardLayout.widths(of: size.left, letterWidth: letterWidth, halfWidth: halfWidth)
            let right = SplitKeyboardLayout.widths(of: size.right, letterWidth: letterWidth, halfWidth: halfWidth)
            let leftItems = zip(half.left, left.widths).map { keyDef, width in
                createItem(from: keyDef, width: .percentage(width), typesFullWidth: typesFullWidth)
            }
            let rightItems = zip(half.right, right.widths).map { keyDef, width in
                createItem(from: keyDef, width: .percentage(width), typesFullWidth: typesFullWidth)
            }
            // A half that is not full leaves its room on the inner side: the gap takes it.
            let gap = splitGapItem(fraction: gapFraction + left.slack + right.slack)
            return leftItems + [gap] + rightItems
        }
    }

    // MARK: - Private

    private func createItem(
        from keyDef: KeyDef,
        width: KeyboardLayoutItem.Width?,
        typesFullWidth: Bool,
    ) -> KeyboardLayoutItem {
        let action = keyDefToAction(keyDef, typesFullWidth: typesFullWidth)
        return action.standardLayoutItem(for: config, width: width)
    }

    /// The empty gap between the halves of a split row. KeyboardKit draws a `.none` key with no
    /// fill, border or shadow and gives it no action, so a tap in the gap types nothing.
    private func splitGapItem(fraction: CGFloat) -> KeyboardLayoutItem {
        KeyboardAction.none.standardLayoutItem(for: config, width: .percentage(fraction))
    }

    /// Converts KeyDef to KeyboardAction; `.char` takes its `fullWidth` form
    /// when `typesFullWidth`.
    private func keyDefToAction(_ keyDef: KeyDef, typesFullWidth: Bool) -> KeyboardAction {
        switch keyDef {
        case let .char(char, fullWidth):
            .character(typesFullWidth ? (fullWidth ?? char) : char)

        case .shift:
            .shift(context.keyboardCase)

        case .backspace:
            .backspace

        case .space:
            .space

        case .return:
            .primary(.return)

        case .translate:
            .custom(named: "translate")

        case .numeric:
            .keyboardType(.numeric)

        case .symbolic:
            .keyboardType(.symbolic)

        case .alphabetic:
            .keyboardType(.alphabetic)

        case .globe:
            .nextKeyboard

        case .emoji:
            .keyboardType(.emojis)
        }
    }

    /// Determines key width on a whole row by KeyDef kind + screen orientation; `.char`
    /// returns nil to fall back to the default input-key width. A split row sizes its keys
    /// without the orientation (`SplitKeyboardLayout.keySize(for:)`).
    private func widthFor(_ keyDef: KeyDef) -> KeyboardLayoutItem.Width? {
        // Use UIKit native API for orientation (KeyboardKit 10 no longer provides interfaceOrientation)
        let screenBounds = UIScreen.main.bounds
        let isPortrait = screenBounds.height > screenBounds.width

        switch keyDef {
        case .shift, .backspace:
            return .percentage(LayoutConstants.shiftBackspace)

        case .space:
            return .available

        case .return:
            return .percentage(Self.returnButtonWidth(isPortrait: isPortrait, usesWideReturnKey: usesWideReturnKey))

        case .numeric, .symbolic, .alphabetic, .globe, .emoji:
            return .percentage(
                isPortrait ? LayoutConstants.BottomSystemButton.portrait
                    : LayoutConstants.BottomSystemButton.landscape,
            )

        case .translate:
            return .inputPercentage(Self.translateKeyScale(for: SharedSettings.shared.keyboardLayoutType))

        case .char:
            return nil // Use default input width
        }
    }

    /// Return key width fraction on a whole row.
    static func returnButtonWidth(isPortrait: Bool, usesWideReturnKey: Bool) -> CGFloat {
        if usesWideReturnKey {
            return isPortrait ? LayoutConstants.ReturnButton.englishPortrait
                : LayoutConstants.ReturnButton.englishLandscape
        }
        return isPortrait ? LayoutConstants.ReturnButton.portrait
            : LayoutConstants.ReturnButton.landscape
    }

    /// The 文 key's width in letter keys under `layoutType`.
    static func translateKeyScale(for layoutType: KeyboardLayoutType) -> CGFloat {
        (layoutType == .phahTaigi || layoutType == .moe1) ? 2.0 : 1.5
    }
}
