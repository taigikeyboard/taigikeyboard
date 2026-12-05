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

    /// Entry point: converts [[KeyDef]] to KeyboardLayout. The 文/A key is
    /// dropped where it could flip nothing — Romanization Only and English (always half-width)
    /// and TPS (always full-width); `.space` is `.available`, so it takes the freed width.
    func convert(_ keyDefs: [[KeyDef]]) -> KeyboardLayout {
        let layoutType = SharedSettings.shared.keyboardLayoutType
        let showsTranslateKey = context.candidateDisplayMode.allowsSwapToggle
            && layoutType != .tps
            && SharedSettings.shared.inputMode != .english
        // Read once per layout, not per key.
        let typesFullWidth = context.isFullWidthPunctuation
        // Dropped before a split, so the halves balance the keys actually shown.
        let shownRows = keyDefs.map { row in
            row.filter { keyDef in
                if case .translate = keyDef {
                    return showsTranslateKey
                }
                return true
            }
        }
        let itemRows = shownRows.map { row -> [KeyboardLayoutItem] in
            guard let splitGapFraction else {
                return row.map { createItem(from: $0, typesFullWidth: typesFullWidth) }
            }
            let halves = SplitKeyboardLayout.halves(of: row, layoutType: layoutType)
            return halves.left.map { createItem(from: $0, typesFullWidth: typesFullWidth) }
                + [splitGapItem(fraction: splitGapFraction)]
                + halves.right.map { createItem(from: $0, typesFullWidth: typesFullWidth) }
        }
        return KeyboardLayout(itemRows: itemRows, configuration: config)
    }

    // MARK: - Private

    private func createItem(from keyDef: KeyDef, typesFullWidth: Bool) -> KeyboardLayoutItem {
        let action = keyDefToAction(keyDef, typesFullWidth: typesFullWidth)
        var width = widthFor(keyDef)
        // A percentage is of the whole row, gap included; split, the keys share only the rest.
        // Input-width keys need no scaling: KeyboardKit sizes them from what each row leaves.
        if let splitGapFraction, case let .percentage(share)? = width {
            width = .percentage(share * (1 - splitGapFraction))
        }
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

    /// Determines key width by KeyDef kind + screen orientation; `.char`
    /// returns nil to fall back to the default input-key width.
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
            return .percentage(
                isPortrait ? LayoutConstants.ReturnButton.portrait
                    : LayoutConstants.ReturnButton.landscape,
            )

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

    /// The 文 key's width in letter keys under `layoutType`. Shared with `SplitKeyboardLayout`,
    /// which weighs the keys to pick each row's split point.
    static func translateKeyScale(for layoutType: KeyboardLayoutType) -> CGFloat {
        (layoutType == .phahTaigi || layoutType == .moe1) ? 2.0 : 1.5
    }
}
