import KeyboardKit
import SwiftUI

/// Tool-shortcut toolbar above the candidate row: an always-visible `+` toggle plus, when expanded,
/// nine equal-width buttons (4 input modes + symbol / layout / globe / keyboard / settings).
/// Drawn with `ToolShortcutsMetrics.regular`, or `.compact` where the regular bar does not fit
/// (the 80% docked bar of a one-handed keyboard on a 375–402 pt iPhone).
struct ToolShortcutsToolbar: View {
    @Binding var isExpanded: Bool
    let currentInputMode: InputMode
    let onInputModeChange: (InputMode) -> Void
    let onSymbolTap: () -> Void
    let onLayoutTap: () -> Void
    let keyboardToolbarAction: KeyboardToolbarAction
    let onKeyboardButtonTap: () -> Void
    let onKeyboardButtonLongPress: () -> Void
    let onSettingsTap: () -> Void

    @Environment(\.candidateTheme) private var theme
    // Resolves smartbar a11y labels under the picker's display language (mirrors Android
    // InputView.applyAccessibilityStrings). Reading lang.string(_:) in body registers the live-switch.
    @Environment(DisplayLanguageStore.self) private var lang
    @State private var isKeyboardButtonPressed = false

    var body: some View {
        HStack(spacing: 0) {
            // Outside the ViewThatFits, so one toggle view keeps its +/× rotation and the buttons
            // slide in the same way whichever metrics the buttons are drawn with.
            toggleButton

            if isExpanded {
                // The first set of buttons whose ideal width fits the width the toggle leaves;
                // the compact one otherwise.
                ViewThatFits(in: .horizontal) {
                    expandedButtons(metrics: .regular)
                    expandedButtons(metrics: .compact)
                }
                .transition(.move(edge: .bottom))
            }
        }
    }

    /// `+` expand/collapse button; rotates 45° into a `×` when expanded.
    private var toggleButton: some View {
        Button(action: {
            withAnimation(.easeInOut(duration: 0.2)) {
                isExpanded.toggle()
            }
        }) {
            Image(latinSystemName: "plus")
                .font(KeyboardFonts.globalFont(size: 16))
                .fontWeight(.light)
                .foregroundColor(theme.primaryTextColor)
                .rotationEffect(.degrees(isExpanded ? 45 : 0))
                .animation(.easeInOut(duration: 0.2), value: isExpanded)
                .frame(width: ToolShortcutsMetrics.toggleWidth, height: theme.rowHeight)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(lang.string(.keyboardToggleToolbar))
    }

    private func expandedButtons(metrics: ToolShortcutsMetrics) -> some View {
        HStack(spacing: 0) {
            ForEach(ToolShortcutsMetrics.inputModeChips, id: \.mode) { chip in
                inputModeButton(mode: chip.mode, label: chip.label, metrics: metrics)
            }

            ToolShortcutButton(
                systemName: "number",
                accessibilityLabel: lang.string(.keyboardSymbolPanel),
                metrics: metrics,
                action: onSymbolTap,
            )

            ToolShortcutButton(
                systemName: "photo",
                accessibilityLabel: lang.string(.keyboardSwitchLayout),
                metrics: metrics,
                action: onLayoutTap,
            )

            globeButton(metrics: metrics)

            keyboardButton(metrics: metrics)

            ToolShortcutButton(
                systemName: "gearshape",
                accessibilityLabel: lang.string(.commonSettings),
                metrics: metrics,
                action: onSettingsTap,
            )
        }
    }

    private func inputModeButton(mode: InputMode, label: String, metrics: ToolShortcutsMetrics) -> some View {
        let isSelected = currentInputMode == mode
        return Button(action: { onInputModeChange(mode) }) {
            Text(verbatim: label)
                .font(KeyboardFonts.globalFont(size: 16))
                .fontWeight(isSelected ? .semibold : .regular)
                .foregroundColor(isSelected ? .white : theme.primaryTextColor)
                .lineLimit(1)
                .fixedSize(horizontal: true, vertical: false)
                .padding(.horizontal, metrics.chipHorizontalPadding)
                .padding(.vertical, 6)
                .background(
                    RoundedRectangle(cornerRadius: 6)
                        .fill(isSelected ? Color.accentColor : Color.clear),
                )
                .animation(nil, value: isSelected)
        }
        .buttonStyle(.plain)
        .frame(maxWidth: .infinity)
        // VoiceOver reads the full mode name (Tâi-lô/Pe̍h-ōe-jī/…) via the existing InputMode.displayNameKey
        // while the visible chip stays the short code (TL/POJ/…). Selected state is conveyed by the
        // .isSelected trait, not baked into the label, so VoiceOver announces "selected" itself.
        .accessibilityLabel(lang.string(mode.displayNameKey))
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }

    /// Globe button — tap: next keyboard, long-press: keyboard picker.
    private func globeButton(metrics: ToolShortcutsMetrics) -> some View {
        Keyboard.NextKeyboardButton {
            ToolShortcutIcon(systemName: "globe", metrics: metrics)
        }
        .frame(maxWidth: .infinity)
        .accessibilityLabel(lang.string(.keyboardSwitchInputMethod))
        .accessibilityHint(lang.string(.keyboardSwitchInputMethodHint))
    }

    /// Keyboard button — tap: the last callout pick (dismiss / toggle a one-handed side),
    /// long-press: the one-handed callout. Plain gestures instead of `Button` so the
    /// long-press does not also fire the tap.
    private func keyboardButton(metrics: ToolShortcutsMetrics) -> some View {
        ToolShortcutIcon(systemName: keyboardToolbarAction.systemImageName, metrics: metrics)
            .modifier(ToolShortcutPressFeedback(isPressed: isKeyboardButtonPressed))
            .onTapGesture(perform: onKeyboardButtonTap)
            .onLongPressGesture(
                minimumDuration: 0.4,
                perform: onKeyboardButtonLongPress,
                onPressingChanged: { isKeyboardButtonPressed = $0 },
            )
            .frame(maxWidth: .infinity)
            .accessibilityElement()
            .accessibilityAddTraits(.isButton)
            .accessibilityLabel(lang.string(keyboardToolbarAction.labelKey))
            .accessibilityAction(named: lang.string(.keyboardOneHandedMode), onKeyboardButtonLongPress)
    }
}

extension KeyboardToolbarAction {
    /// SF Symbol shared by the toolbar button and its callout cell.
    var systemImageName: String {
        switch self {
        case .dismiss: "keyboard.chevron.compact.down"
        case .left: "keyboard.onehanded.left"
        case .right: "keyboard.onehanded.right"
        }
    }

    var labelKey: StringKey {
        switch self {
        case .dismiss: .keyboardDismissKeyboard
        case .left: .keyboardOneHandedLeft
        case .right: .keyboardOneHandedRight
        }
    }
}

// MARK: - Metrics

/// The fixed widths of the toolbar: every chip and icon also takes `.frame(maxWidth: .infinity)`,
/// but none shrinks below these, so they set the expanded bar's minimum width.
struct ToolShortcutsMetrics: Equatable {
    /// The `+` / `×` toggle, the same in both metrics: it is drawn once, outside the buttons'
    /// `ViewThatFits`, so expanding never moves it.
    static let toggleWidth: CGFloat = 36
    /// Padding on each side of an input-mode chip's label.
    let chipHorizontalPadding: CGFloat
    /// Each of the five icon buttons (symbol, layout, globe, keyboard, settings).
    let iconWidth: CGFloat
    /// The icon glyph's scale inside its frame.
    let iconScale: CGFloat

    /// The full-width bar (unchanged look).
    static let regular = ToolShortcutsMetrics(chipHorizontalPadding: 6, iconWidth: 30, iconScale: 1.2)
    /// Narrower chip padding and icon frames: with the toggle, fits the 300 pt bar docked to 80%
    /// of a 375 pt iPhone with every bundled font (`ToolShortcutsMetricsTests`).
    static let compact = ToolShortcutsMetrics(chipHorizontalPadding: 3, iconWidth: 25, iconScale: 1.0)

    static let iconCount = 5

    /// An input-mode chip: the label is the short code (VoiceOver reads the full name).
    struct InputModeChip {
        let mode: InputMode
        let label: String
    }

    /// The input-mode chips in bar order.
    static let inputModeChips = [
        InputModeChip(mode: .poj, label: "POJ"),
        InputModeChip(mode: .tl, label: "TL"),
        InputModeChip(mode: .english, label: "EN"),
        InputModeChip(mode: .tps, label: "TPS"),
    ]

    /// The expanded bar's minimum width (toggle included), given each chip label's text width.
    func minimumExpandedWidth(chipLabelWidths: [CGFloat]) -> CGFloat {
        let chips = chipLabelWidths.reduce(0) { $0 + $1 + 2 * chipHorizontalPadding }
        return Self.toggleWidth + chips + CGFloat(Self.iconCount) * iconWidth
    }
}

// MARK: - Icon shortcut button

/// Shared template for the symbol / layout / settings icon buttons.
private struct ToolShortcutButton: View {
    let systemName: String
    let accessibilityLabel: String
    let metrics: ToolShortcutsMetrics
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            ToolShortcutIcon(systemName: systemName, metrics: metrics)
        }
        .buttonStyle(ToolShortcutButtonStyle())
        .frame(maxWidth: .infinity)
        // No accessibilityHint: the label already names the action and VoiceOver appends
        // "button, double tap to activate" — an explicit hint would just restate it.
        .accessibilityLabel(accessibilityLabel)
    }
}

/// Shared icon layout so `ToolShortcutButton`, the globe `NextKeyboardButton` and the keyboard button look identical.
private struct ToolShortcutIcon: View {
    let systemName: String
    let metrics: ToolShortcutsMetrics

    @Environment(\.candidateTheme) private var theme

    var body: some View {
        Image(latinSystemName: systemName)
            .font(KeyboardFonts.globalFont(size: 18))
            .fontWeight(.light)
            .foregroundColor(theme.primaryTextColor)
            .scaleEffect(metrics.iconScale)
            .frame(width: metrics.iconWidth, height: theme.rowHeight)
            .contentShape(Rectangle())
    }
}

/// Press feedback for tool shortcut buttons (scale + opacity).
private struct ToolShortcutButtonStyle: SwiftUI.ButtonStyle {
    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .modifier(ToolShortcutPressFeedback(isPressed: configuration.isPressed))
    }
}

/// Shared press look for `ToolShortcutButtonStyle` and the gesture-driven keyboard button.
private struct ToolShortcutPressFeedback: ViewModifier {
    let isPressed: Bool

    func body(content: Content) -> some View {
        content
            .opacity(isPressed ? 0.5 : 1.0)
            .scaleEffect(isPressed ? 0.85 : 1.0)
            .animation(.easeInOut(duration: 0.1), value: isPressed)
    }
}
