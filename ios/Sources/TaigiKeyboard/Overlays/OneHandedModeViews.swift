// One-handed mode UI: the toolbar keyboard button's long-press callout, the side panel in the docked gap
// and the layout that docks the candidate bar with the keys.

import KeyboardKit
import SwiftUI

/// Long-press callout of the toolbar keyboard button: Dismiss / Split / Left / Right (Dismiss /
/// Left / Right where Split is hidden). The docked side, or Split while the keys are split, is
/// highlighted; Dismiss never is. No Normal item: a tap on the toolbar button or the side panel's
/// restore button already returns to full width (or to the split keys, when Split is on). Mirrors Android `OneHandedMenuContent`, except that
/// Split also shows where the keys do not split by themselves: there it forces a split for this
/// screen size (`SplitKeyboardTrigger.ManualSplit`). It is hidden on a keyboard too narrow for two
/// 180 pt halves and a 64 pt gap (under 424 pt), where a tap could change nothing
/// (`SplitKeyboardTrigger.canOfferSplit(metrics:)`).
struct OneHandedModeCallout: View {
    let currentMode: OneHandedMode
    /// This page is one that splits (`CustomLayoutService.isSplittable(_:)`) and a tap can split
    /// this keyboard (`SplitKeyboardTrigger.canOfferSplit(metrics:)`).
    let showsSplit: Bool
    /// The keys are split now, by themselves or by hand, with no side docked.
    let isSplitActive: Bool
    /// The key long-press callout style (theme key fill + key text), so both callouts look alike.
    let style: KeyboardCalloutStyle
    let onSelectMode: (OneHandedMode) -> Void
    let onToggleSplit: () -> Void
    let onSelectDismiss: () -> Void

    /// SF Symbol of the Split cell: a rectangle in two halves.
    static let splitSystemImageName = "rectangle.split.2x1"

    @Environment(DisplayLanguageStore.self) private var lang

    var body: some View {
        HStack(spacing: Metrics.cellSpacing) {
            cell(
                systemName: KeyboardToolbarAction.dismiss.systemImageName,
                label: lang.string(.keyboardDismissKeyboard),
                isSelected: false,
                action: onSelectDismiss,
            )
            if showsSplit {
                cell(
                    systemName: Self.splitSystemImageName,
                    label: lang.string(.keyboardSplitKeyboard),
                    isSelected: isSplitActive,
                    action: onToggleSplit,
                )
            }
            modeCell(.left, systemName: KeyboardToolbarAction.left.systemImageName, labelKey: .keyboardOneHandedLeft)
            modeCell(.right, systemName: KeyboardToolbarAction.right.systemImageName, labelKey: .keyboardOneHandedRight)
        }
        .padding(Metrics.calloutPadding)
        .background(style.backgroundColor, in: RoundedRectangle(cornerRadius: 12))
        .shadow(color: .black.opacity(0.2), radius: 6, y: 2)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(lang.string(.keyboardOneHandedMode))
    }

    private func modeCell(_ mode: OneHandedMode, systemName: String, labelKey: StringKey) -> some View {
        cell(
            systemName: systemName,
            label: lang.string(labelKey),
            isSelected: currentMode == mode,
            action: { onSelectMode(mode) },
        )
    }

    private func cell(systemName: String, label: String, isSelected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            VStack(spacing: 4) {
                Image(latinSystemName: systemName)
                    .font(KeyboardFonts.globalFont(size: 22))
                    .fontWeight(.light)
                // Not fixed-size: where four cells do not fit the docked key area (Split on a
                // 424–440 pt iPhone), the label shrinks instead of pushing the callout off screen.
                Text(label)
                    .font(KeyboardFonts.globalFont(size: Metrics.labelFontSize))
                    .lineLimit(1)
                    .minimumScaleFactor(Metrics.minimumLabelScale)
            }
            .foregroundColor(isSelected ? .white : style.foregroundColor)
            .frame(minWidth: Metrics.cellMinWidth, minHeight: Metrics.cellMinWidth)
            .padding(.horizontal, Metrics.cellHorizontalPadding)
            .background(
                RoundedRectangle(cornerRadius: 8)
                    .fill(isSelected ? Color.accentColor : Color.clear),
            )
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    /// The callout's fixed sizes. Its host insets it by `edgeInset` on each side of the width it
    /// is offered (the docked key area in one-handed mode), so it never reaches the screen edge.
    enum Metrics {
        static let labelFontSize: CGFloat = 12
        /// The smallest a label shrinks to before it is truncated.
        static let minimumLabelScale: CGFloat = 0.7
        /// A cell's minimum width and height, before its horizontal padding.
        static let cellMinWidth: CGFloat = 56
        static let cellHorizontalPadding: CGFloat = 4
        static let cellSpacing: CGFloat = 4
        static let calloutPadding: CGFloat = 6
        static let edgeInset: CGFloat = 8

        /// The width the callout and its edge insets need with every label at its minimum scale,
        /// given each label's full-size text width: above it, a label is truncated.
        static func minimumWidth(labelWidths: [CGFloat]) -> CGFloat {
            let cells = labelWidths.reduce(0) {
                $0 + max(cellMinWidth, $1 * minimumLabelScale) + 2 * cellHorizontalPadding
            }
            let gaps = CGFloat(max(labelWidths.count - 1, 0)) * cellSpacing
            return cells + gaps + 2 * calloutPadding + 2 * edgeInset
        }
    }
}

/// Buttons in the gap beside the docked keys: move the keys to the other edge, or restore full width.
/// Mirrors Android `OneHandedSidePanel`.
struct OneHandedSidePanel: View {
    let mode: OneHandedMode
    let onSwapSide: () -> Void
    let onRestore: () -> Void

    @Environment(\.candidateTheme) private var theme
    @Environment(DisplayLanguageStore.self) private var lang

    var body: some View {
        VStack(spacing: 24) {
            // The chevron points at the gap: that is where the keys move to.
            panelButton(
                systemName: mode == .left ? "chevron.right" : "chevron.left",
                label: lang.string(.keyboardOneHandedSwapSide),
                action: onSwapSide,
            )
            panelButton(
                systemName: "arrow.up.left.and.arrow.down.right",
                label: lang.string(.keyboardOneHandedOff),
                action: onRestore,
            )
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    private func panelButton(systemName: String, label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(latinSystemName: systemName)
                .font(KeyboardFonts.globalFont(size: 22))
                .foregroundColor(theme.primaryTextColor)
                .frame(width: 48, height: 48)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}

/// Docks its content to the key area of a one-handed keyboard, so the candidate bar and what hangs
/// off it line up with the docked keys and leave the side-panel column free. The layout itself
/// keeps the full offered width; `.off` lays the content out as if the layout were not there.
/// A `Layout`, not a `GeometryReader`: it takes its content's height, where a GeometryReader would
/// take all the height offered (the whole toolbar slot).
///
/// `.left` / `.right` are the leading / trailing edge, like KeyboardKit's `Keyboard.DockEdge` the
/// key rows dock to and the side panel's alignment: the layout keeps SwiftUI's default
/// `layoutDirectionBehavior` (it mirrors), so under a right-to-left layout direction the bar
/// still sits over the keys.
struct OneHandedDockLayout: Layout {
    let mode: OneHandedMode

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache _: inout ()) -> CGSize {
        guard mode != .off, let width = proposal.width, width.isFinite else {
            return fittingSize(of: subviews, proposal: proposal)
        }
        let span = mode.keyAreaSpan(inWidth: width)
        let content = fittingSize(
            of: subviews,
            proposal: ProposedViewSize(width: span.width, height: proposal.height),
        )
        return CGSize(width: width, height: content.height)
    }

    func placeSubviews(in bounds: CGRect, proposal _: ProposedViewSize, subviews: Subviews, cache _: inout ()) {
        let span = mode.keyAreaSpan(inWidth: bounds.width)
        let origin = CGPoint(x: bounds.minX + span.x, y: bounds.minY)
        let docked = ProposedViewSize(width: span.width, height: bounds.height)
        for subview in subviews {
            subview.place(at: origin, anchor: .topLeading, proposal: docked)
        }
    }

    private func fittingSize(of subviews: Subviews, proposal: ProposedViewSize) -> CGSize {
        var size = CGSize.zero
        for subview in subviews {
            let fit = subview.sizeThatFits(proposal)
            size.width = max(size.width, fit.width)
            size.height = max(size.height, fit.height)
        }
        return size
    }
}
