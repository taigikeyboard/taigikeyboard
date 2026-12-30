import SwiftUI

/// Icon button with press feedback animation for the expanded overlay control panel
struct ExpandedCandidateControlButton: View {
    let iconName: String
    let yOffset: CGFloat
    /// VoiceOver label — the parent resolves it via DisplayLanguageStore so it follows the picker.
    let accessibilityLabel: String
    let action: () -> Void

    @Environment(\.candidateTheme) private var theme

    var body: some View {
        BarButton(action: action) { isPressed in
            Image(latinSystemName: iconName)
                .font(KeyboardFonts.globalFont(size: 20))
                .foregroundColor(theme.primaryTextColor)
                .frame(width: 45, height: 45, alignment: .center)
                // Themed pressed tint (matches the pressed candidate cells), else the neutral gray.
                // CROSS-PLATFORM INVARIANT — mirrors android .../overlays/CandidateOverlayContent.kt buttonPressed.
                .background(isPressed ? theme.pressedCandidateColor ?? Color.gray.opacity(0.3) : Color.clear)
                .scaleEffect(isPressed ? 0.95 : 1.0)
        }
        .accessibilityLabel(accessibilityLabel)
        .offset(y: yOffset)
    }
}

/// Vertical and horizontal divider lines for the right-side control panel area
struct FixedColumnDivider: View {
    @Environment(\.candidateTheme) private var theme

    var body: some View {
        GeometryReader { geometry in
            let cellHeight: CGFloat = 58

            Path { path in
                path.move(to: CGPoint(x: 0, y: 0))
                path.addLine(to: CGPoint(x: 0, y: geometry.size.height))

                var y: CGFloat = cellHeight
                while y < geometry.size.height {
                    path.move(to: CGPoint(x: 0, y: y))
                    path.addLine(to: CGPoint(x: geometry.size.width, y: y))
                    y += cellHeight
                }
            }
            .stroke(theme.gridLineColor ?? CandidateViewModels.Colors.separatorColor, lineWidth: 0.5)
        }
        .frame(width: 60)
    }
}
