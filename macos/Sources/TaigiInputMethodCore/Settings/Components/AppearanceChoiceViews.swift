// Picture choices for the Appearance pane: System Settings' thumbnail row and color-swatch row.

import SwiftUI

/// A row of picture choices, each a thumbnail with its name under it. This is
/// how System Settings' Appearance pane offers Light / Dark / Auto, and the
/// Appearance pane's mode row draws the same way.
///
/// Each choice is a plain `Button`, so VoiceOver reads it by its name, marks
/// the current one selected, and Full Keyboard Access can tab to it. SwiftUI on
/// macOS has no custom `PickerStyle`, so a hand-built row is the only way to
/// draw choices as pictures.
struct ThumbnailChoiceRow<Value: Hashable, Thumbnail: View>: View {
    @Environment(DisplayLanguageStore.self) private var language

    let titleKey: StringKey
    let choices: [Value]
    @Binding var selection: Value
    let labelKey: (Value) -> StringKey
    @ViewBuilder let thumbnail: (Value) -> Thumbnail

    static var thumbnailSize: CGSize {
        CGSize(width: 64, height: 42)
    }

    private static var cornerRadius: CGFloat {
        7
    }

    var body: some View {
        LabeledContent {
            HStack(alignment: .top, spacing: 14) {
                ForEach(choices, id: \.self) { choice in
                    tile(choice)
                }
            }
        } label: {
            SettingsRowLabel(titleKey: titleKey)
        }
    }

    private func tile(_ choice: Value) -> some View {
        let isSelected = choice == selection
        let name = language.string(labelKey(choice))
        return Button {
            selection = choice
        } label: {
            VStack(spacing: 6) {
                thumbnail(choice)
                    .frame(width: Self.thumbnailSize.width, height: Self.thumbnailSize.height)
                    .clipShape(RoundedRectangle(cornerRadius: Self.cornerRadius, style: .continuous))
                    .overlay {
                        RoundedRectangle(cornerRadius: Self.cornerRadius, style: .continuous)
                            .strokeBorder(Color.primary.opacity(0.15), lineWidth: 0.5)
                    }
                    // The selection ring sits just outside the picture, as in System Settings.
                    .padding(3)
                    .overlay {
                        RoundedRectangle(cornerRadius: Self.cornerRadius + 3, style: .continuous)
                            .strokeBorder(isSelected ? Color.accentColor : .clear, lineWidth: 3)
                    }
                Text(name)
                    .font(.caption)
                    .fontWeight(isSelected ? .semibold : .regular)
                    .foregroundStyle(isSelected ? .primary : .secondary)
                    .lineLimit(1)
                    .fixedSize()
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(name)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

/// The light / dark / auto picture: a window and a candidate window over a
/// wallpaper, in fixed colors so each tile shows its own mode whatever mode
/// the settings window is in. Auto splits the picture down the middle, light on
/// the left, as System Settings draws its Auto tile.
struct AppearanceModeThumbnail: View {
    let mode: AppearanceMode

    var body: some View {
        switch mode {
        case .light: Scene(isDark: false)
        case .dark: Scene(isDark: true)
        case .auto:
            ZStack {
                Scene(isDark: true)
                Scene(isDark: false)
                    .mask(alignment: .leading) {
                        GeometryReader { proxy in
                            Rectangle().frame(width: proxy.size.width / 2)
                        }
                    }
            }
        }
    }

    private struct Scene: View {
        let isDark: Bool

        var body: some View {
            GeometryReader { proxy in
                let size = proxy.size
                ZStack(alignment: .topLeading) {
                    LinearGradient(
                        colors: isDark
                            ? [Color(red: 0.10, green: 0.13, blue: 0.32), Color(red: 0.22, green: 0.18, blue: 0.48)]
                            : [Color(red: 0.62, green: 0.76, blue: 0.95), Color(red: 0.36, green: 0.52, blue: 0.90)],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing,
                    )
                    // A document window, with a line of text being typed.
                    RoundedRectangle(cornerRadius: 3, style: .continuous)
                        .fill(isDark ? Color(white: 0.17) : Color(white: 0.98))
                        .frame(width: size.width * 0.62, height: size.height * 0.56)
                        .overlay(alignment: .topLeading) {
                            Capsule()
                                .fill(isDark ? Color(white: 0.55) : Color(white: 0.62))
                                .frame(width: size.width * 0.30, height: 2)
                                .padding(.leading, 5)
                                .padding(.top, 7)
                        }
                        .offset(x: size.width * 0.08, y: size.height * 0.12)
                    // The candidate window below the typed line, first candidate highlighted.
                    HStack(spacing: 2) {
                        Capsule().fill(Color.accentColor).frame(width: 9, height: 5)
                        Capsule().fill(isDark ? Color(white: 0.6) : Color(white: 0.5)).frame(width: 7, height: 2)
                        Capsule().fill(isDark ? Color(white: 0.6) : Color(white: 0.5)).frame(width: 7, height: 2)
                    }
                    .padding(.horizontal, 3)
                    .padding(.vertical, 3)
                    .background(
                        RoundedRectangle(cornerRadius: 3, style: .continuous)
                            .fill(isDark ? Color(white: 0.24) : Color.white)
                            .shadow(color: .black.opacity(0.25), radius: 1, y: 0.5),
                    )
                    .offset(x: size.width * 0.26, y: size.height * 0.42)
                }
            }
        }
    }
}

/// A row of color swatches, System Settings' accent-color row: a circle per
/// choice, a ring around the current one, and the current one's name under it.
/// The other names show on hover and are what VoiceOver reads.
struct SwatchChoiceRow<Value: Hashable>: View {
    @Environment(DisplayLanguageStore.self) private var language

    let titleKey: StringKey
    let choices: [Value]
    @Binding var selection: Value
    let labelKey: (Value) -> StringKey
    let swatch: (Value) -> SwatchFill

    static var diameter: CGFloat {
        20
    }

    var body: some View {
        LabeledContent {
            HStack(alignment: .top, spacing: 9) {
                ForEach(Array(choices.enumerated()), id: \.element) { index, choice in
                    swatchButton(choice, nameAlignment: nameAlignment(index))
                }
            }
        } label: {
            SettingsRowLabel(titleKey: titleKey)
        }
    }

    /// A name is centered under its swatch, except under the last one, where
    /// it is aligned to the row's trailing edge so a name wider than its
    /// circle stays inside the row. The first swatch needs no such care: the
    /// row's title sits to its left, so a centered name has room to spread.
    private func nameAlignment(_ index: Int) -> Alignment {
        if index == choices.count - 1 {
            return .trailing
        }
        return .center
    }

    private func swatchButton(_ choice: Value, nameAlignment: Alignment) -> some View {
        let isSelected = choice == selection
        let name = language.string(labelKey(choice))
        let fill = swatch(choice)
        let ringWidth: CGFloat = 2.5
        let gap: CGFloat = 2
        let outer = Self.diameter + 2 * (ringWidth + gap)
        return Button {
            selection = choice
        } label: {
            VStack(spacing: 3) {
                ZStack {
                    Circle()
                        .strokeBorder(isSelected ? fill.ring : .clear, lineWidth: ringWidth)
                        .frame(width: outer, height: outer)
                    fill.view
                        .frame(width: Self.diameter, height: Self.diameter)
                        .clipShape(Circle())
                        .overlay { Circle().strokeBorder(Color.primary.opacity(0.18), lineWidth: 0.5) }
                }
                // Every swatch keeps the name's line so the row does not jump
                // when the selection moves; only the current one fills it.
                Text(isSelected ? name : " ")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .fixedSize()
                    .frame(width: outer, alignment: nameAlignment)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(name)
        .accessibilityLabel(name)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}

/// What a swatch circle is filled with, and the color of its selection ring.
struct SwatchFill {
    let view: AnyView
    let ring: Color

    /// System Settings' Multicolor swatch: the choice that follows the system.
    static var system: SwatchFill {
        SwatchFill(
            view: AnyView(AngularGradient(
                colors: [.red, .orange, .yellow, .green, .cyan, .blue, .purple, .pink, .red],
                center: .center,
            )),
            ring: .accentColor,
        )
    }

    /// One of System Settings' eight accents: a solid circle in its color.
    static func accent(_ accent: CandidateAccent) -> SwatchFill {
        let color = Color(nsColor: accent.controlAccentColor)
        return SwatchFill(view: AnyView(color), ring: color)
    }

    /// The custom theme's swatch: its background color with its highlight
    /// color in the lower-right half, so it reads apart from the solid accent
    /// swatches.
    static func custom(_ colors: CandidateColors) -> SwatchFill {
        let background = Color(nsColor: CandidateColors.color(colors.background))
        let highlight = Color(nsColor: CandidateColors.color(colors.selectedBackground))
        return SwatchFill(
            view: AnyView(ZStack {
                background
                DiagonalHalf().fill(highlight)
            }),
            ring: highlight,
        )
    }

    /// The lower-right triangle of the swatch's square.
    private struct DiagonalHalf: Shape {
        func path(in rect: CGRect) -> Path {
            Path { path in
                path.move(to: CGPoint(x: rect.maxX, y: rect.minY))
                path.addLine(to: CGPoint(x: rect.maxX, y: rect.maxY))
                path.addLine(to: CGPoint(x: rect.minX, y: rect.maxY))
                path.closeSubpath()
            }
        }
    }
}
