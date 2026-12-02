// The Appearance pane: how the candidate window looks — mode, layout, sizes, chrome and colors.

import SwiftUI

/// The Appearance pane of the settings window, the Linux row set
/// (`linux-roadmap.md` § L4) in macOS controls: a field to try the running
/// input method in, the light / dark thumbnails, the layout and what each cell
/// shows, the two text sizes, the air, the corners and the highlight, then the
/// color theme as System Settings' accent swatches — Multicolor (Default),
/// the eight accents, which change only the highlight, and Custom, which
/// reveals its four colors and the switch that keeps the native material
/// behind them (Translucent Background).
///
/// Default is the native window, and every row left untouched keeps it: the
/// air follows the text size, Sequoia rounds to 6pt and Tahoe to its capsule,
/// the highlight is the system's row bar or inset pill in the system accent,
/// and the backdrop is vibrancy or glass (`CandidateAppearance`). The five
/// number rows are System Settings' Accessibility number field: a field to
/// type in, a stepper beside it and the unit after. The three whose native
/// look follows something else — the padding, the corners and the highlight
/// fill — are empty while untouched, showing the native value as the
/// placeholder; the stepper moves from it, and clearing the field goes back
/// to native.
///
/// Two Linux rows live elsewhere, each argued where it lives: the typefaces in
/// Manage Fonts (`FontManagementPage`, which chooses Hanji's and
/// romanization's from one table), and no chrome-generation picker
/// (`CandidateWindowStyle`). The light / dark row, which Linux hides, stays:
/// it drives the settings window too, and the native window follows it — the
/// custom theme draws its own colors whatever it says.
///
/// `@AppStorage`-bound like `GeneralSettingsView`, and for the same reason:
/// the values are read live by the candidate-window router on every show, so
/// a change here applies from the next keystroke with nothing told about it.
struct AppearanceSettingsView: View {
    @Environment(DisplayLanguageStore.self) private var language

    @AppStorage(SettingsStore.Keys.appearanceMode.name)
    private var appearanceMode = SettingsStore.Keys.appearanceMode.defaultValue

    @AppStorage(SettingsStore.Keys.candidateLayout.name)
    private var candidateLayout = SettingsStore.Keys.candidateLayout.defaultValue

    @AppStorage(SettingsStore.Keys.candidateDisplayMode.name)
    private var candidateDisplayMode = SettingsStore.Keys.candidateDisplayMode.defaultValue

    @AppStorage(SettingsStore.Keys.primaryFontSize.name)
    private var primaryFontSize = SettingsStore.Keys.primaryFontSize.defaultValue

    @AppStorage(SettingsStore.Keys.secondaryFontSize.name)
    private var secondaryFontSize = SettingsStore.Keys.secondaryFontSize.defaultValue

    /// Nil while untouched — the native value, which the row shows.
    @AppStorage(SettingsStore.Keys.candidatePadding.name)
    private var padding: Int?

    @AppStorage(SettingsStore.Keys.candidateCornerRadius.name)
    private var cornerRadius: Int?

    @AppStorage(SettingsStore.Keys.candidateHighlightFill.name)
    private var highlightFill: Int?

    @AppStorage(SettingsStore.Keys.candidateColorTheme.name)
    private var colorTheme = SettingsStore.Keys.candidateColorTheme.defaultValue

    @AppStorage(SettingsStore.Keys.isCandidateBackgroundTranslucent.name)
    private var isBackgroundTranslucent = SettingsStore.Keys.isCandidateBackgroundTranslucent.defaultValue

    @AppStorage(SettingsStore.Keys.candidateTextColor.name)
    private var textColor = SettingsStore.Keys.candidateTextColor.defaultValue

    @AppStorage(SettingsStore.Keys.candidateSelectedTextColor.name)
    private var selectedTextColor = SettingsStore.Keys.candidateSelectedTextColor.defaultValue

    @AppStorage(SettingsStore.Keys.candidateBackgroundColor.name)
    private var backgroundColor = SettingsStore.Keys.candidateBackgroundColor.defaultValue

    @AppStorage(SettingsStore.Keys.candidateSelectedBackgroundColor.name)
    private var selectedBackgroundColor = SettingsStore.Keys.candidateSelectedBackgroundColor.defaultValue

    /// What the user typed into the try field. Not a setting: it is there for
    /// the input method to compose into, so the real candidate window is the
    /// sample.
    @State private var sample = ""

    var body: some View {
        Form {
            Section {
                // The placeholder is the PROMPT: in a grouped form a text
                // field's title is its row label, which `labelsHidden` hides
                // along with the only words the field had. The settings window
                // is the input method's own process, and composition does reach
                // this field there — checked on device 2026-11-30.
                TextField(text: $sample, prompt: Text(language.string(.desktopAppearanceTryPlaceholder))) {
                    EmptyView()
                }
                .labelsHidden()
            }

            // The mode row leads the pane's window group, drawn the way System
            // Settings' Appearance pane draws its own: a picture per mode, in
            // its order — Auto, Light, Dark (`ThumbnailChoiceRow`).
            Section {
                ThumbnailChoiceRow(
                    titleKey: .desktopAppearanceTab,
                    choices: AppearanceMode.allCases,
                    selection: $appearanceMode,
                    labelKey: \.labelKey,
                ) { mode in
                    AppearanceModeThumbnail(mode: mode)
                }
                Picker(selection: $candidateLayout) {
                    Text(language.string(CandidateLayout.expandable.labelKey)).tag(CandidateLayout.expandable)
                    Text(language.string(CandidateLayout.verticalExpandable.labelKey))
                        .tag(CandidateLayout.verticalExpandable)
                    Text(language.string(CandidateLayout.horizontal.labelKey)).tag(CandidateLayout.horizontal)
                    Text(language.string(CandidateLayout.vertical.labelKey)).tag(CandidateLayout.vertical)
                } label: {
                    SettingsRowLabel(
                        titleKey: .desktopCandidateWindowLayout,
                        selectedOptionKey: candidateLayout.labelKey,
                    )
                }
                // What each cell shows: both scripts side by side, each script
                // as its own adjacent cell, or the romanization alone. The open
                // bar re-renders on the write (`TaigiInputController`), the next
                // one reads it live.
                Picker(selection: $candidateDisplayMode) {
                    Text(language.string(.settingsCandidateDisplayModeSideBySide))
                        .tag(CandidateDisplayMode.sideBySide)
                    Text(language.string(.settingsCandidateDisplayModeCombined))
                        .tag(CandidateDisplayMode.combined)
                    Text(language.string(.settingsCandidateDisplayModeRomanOnly))
                        .tag(CandidateDisplayMode.romanOnly)
                } label: {
                    SettingsRowLabel(
                        titleKey: .settingsCandidateDisplayMode,
                        selectedOptionKey: candidateDisplayMode.displayNameKey,
                    )
                }
                let native = nativeMetrics
                AppearanceNumberRow(
                    titleKey: .desktopHanjiFontSize,
                    value: Binding(get: { primaryFontSize }, set: { primaryFontSize = $0 ?? primaryFontSize }),
                    range: CandidateAppearance.fontSizeRange,
                    unitKey: .desktopUnitPoints,
                )
                AppearanceNumberRow(
                    titleKey: .desktopRomanFontSize,
                    value: Binding(get: { secondaryFontSize }, set: { secondaryFontSize = $0 ?? secondaryFontSize }),
                    range: CandidateAppearance.fontSizeRange,
                    unitKey: .desktopUnitPoints,
                )
                AppearanceNumberRow(
                    titleKey: .desktopCandidateWindowPadding,
                    value: $padding,
                    range: CandidateAppearance.chromeRange,
                    nativeValue: Self.inRange(Int(native.horizontalPadding), CandidateAppearance.chromeRange),
                    unitKey: .desktopUnitPoints,
                )
                AppearanceNumberRow(
                    titleKey: .desktopCandidateCornerRadius,
                    value: $cornerRadius,
                    range: CandidateAppearance.chromeRange,
                    // Rounded, never truncated: a native x.5 shows as x+1, which
                    // the stored-radius cap (half the cell) draws back at x.5,
                    // so typing the shown number keeps the native window.
                    nativeValue: Self.inRange(
                        Int(native.containerCornerRadius(for: CandidateWindowStyle.systemStyle).rounded()),
                        CandidateAppearance.chromeRange,
                    ),
                    unitKey: .desktopUnitPoints,
                )
                // Steps 1–5, as the Linux row offers them; a hand-edited fill
                // between steps shows as its nearest step. No unit: a step is
                // not a length.
                AppearanceNumberRow(
                    titleKey: .desktopCandidateHighlightFill,
                    value: Binding(
                        get: { highlightFill.map(CandidateHighlightFillStep.step(forStored:)) },
                        set: { highlightFill = $0.map(CandidateHighlightFillStep.storedValue(forStep:)) },
                    ),
                    range: CandidateHighlightFillStep.range,
                    nativeValue: Self.nativeFillStep(of: native),
                )
            }

            Section {
                // System Settings' accent-color row, in its order: Multicolor
                // (Default) follows the system, each accent shows its own
                // color, and Custom, last, the colors it has stored.
                SwatchChoiceRow(
                    titleKey: .desktopCandidateColorTheme,
                    choices: CandidateColorTheme.allCases,
                    selection: $colorTheme,
                    labelKey: \.labelKey,
                    swatch: swatch(for:),
                )
                // Only Custom paints a background of its own; every other
                // theme is the native material already.
                if colorTheme == .custom {
                    Toggle(isOn: $isBackgroundTranslucent) {
                        SettingsRowLabel(titleKey: .desktopCandidateTranslucentBackground)
                    }
                    colorRow(.desktopCandidateTextColor, SettingsStore.Keys.candidateTextColor, $textColor)
                    colorRow(
                        .desktopCandidateSelectedTextColor,
                        SettingsStore.Keys.candidateSelectedTextColor,
                        $selectedTextColor,
                    )
                    colorRow(.desktopCandidateBackgroundColor, SettingsStore.Keys.candidateBackgroundColor, $backgroundColor)
                    colorRow(
                        .desktopCandidateSelectedBackgroundColor,
                        SettingsStore.Keys.candidateSelectedBackgroundColor,
                        $selectedBackgroundColor,
                    )
                }
            }

            // Its own section, at the end, drawn the way the Shortcuts pane draws
            // its own: it acts on every row above it rather than on any one of
            // them.
            Section {
                WideActionRow(titleKey: .themeEditorResetAll, action: restoreDefaults)
            }
        }
        .formStyle(.grouped)
    }

    /// The window the untouched rows describe: the stored sizes and chrome,
    /// with the system font, resolved for the cells the display mode shows —
    /// only Hanji–Romanization Pairing has a second line
    /// (`CandidateMetrics.forContent(hasAnnotations:)`). Built from the
    /// `@AppStorage` values above rather than a `SettingsStore`, so it reads
    /// the store the pane is given. The typefaces are left out: they cost a
    /// Core Text lookup per render, and move the native radius only for a face
    /// whose line box outgrows its point size.
    private var nativeMetrics: CandidateMetrics {
        let sizes = CandidateAppearance.fontSizeRange
        let appearance = CandidateAppearance(
            primaryFontSize: CGFloat(Self.inRange(primaryFontSize, sizes)),
            secondaryFontSize: CGFloat(Self.inRange(secondaryFontSize, sizes)),
            padding: padding.map { CGFloat(Self.inRange($0, CandidateAppearance.chromeRange)) },
            highlightFill: highlightFill.map { Self.inRange($0, CandidateAppearance.highlightFillRange) },
        )
        return CandidateMetrics(appearance: appearance, cellArrangement: candidateLayout.cellArrangement)
            .forContent(hasAnnotations: candidateDisplayMode == .sideBySide)
    }

    /// The step nearest the native highlight: how much of the cell's air its
    /// inset leaves, as a fill — Sequoia's whole-cell bar is 100, Tahoe's
    /// hairline pill a little less.
    private static func nativeFillStep(of metrics: CandidateMetrics) -> Int {
        let air = metrics.verticalPadding / 2
        let inset = metrics.highlightInset(for: CandidateWindowStyle.systemStyle) ?? 0
        let fill = air > 0 ? 100 - Int((inset / air * 100).rounded()) : 100
        return CandidateHighlightFillStep.step(forStored: fill)
    }

    private static func inRange(_ value: Int, _ range: ClosedRange<Int>) -> Int {
        min(max(value, range.lowerBound), range.upperBound)
    }

    /// A theme's swatch. Custom's is drawn from the color keys bound above,
    /// so it repaints as its color rows change.
    private func swatch(for theme: CandidateColorTheme) -> SwatchFill {
        if theme == .default {
            return .system
        }
        if let accent = theme.accent {
            return .accent(accent)
        }
        let defaults = CandidateColors.customDefaults
        let colors = CandidateColors(
            text: CandidateColors.rgb(fromStored: textColor) ?? defaults.text,
            selectedText: CandidateColors.rgb(fromStored: selectedTextColor) ?? defaults.selectedText,
            background: CandidateColors.rgb(fromStored: backgroundColor) ?? defaults.background,
            selectedBackground: CandidateColors.rgb(fromStored: selectedBackgroundColor) ?? defaults.selectedBackground,
        )
        return .custom(colors)
    }

    /// One of Custom's four color rows, bound to its `#RRGGBB` key. A stored
    /// value that is not six hex digits shows as the key's default — the
    /// color the candidate window paints for it (`SettingsStore
    /// .customCandidateColors`).
    private func colorRow(_ titleKey: StringKey, _ key: SettingsKey<String>, _ stored: Binding<String>) -> some View {
        ColorPicker(
            selection: Binding(
                get: {
                    let rgb = CandidateColors.rgb(fromStored: stored.wrappedValue)
                        ?? CandidateColors.rgb(fromStored: key.defaultValue) ?? 0
                    return Color(nsColor: CandidateColors.color(rgb))
                },
                set: { color in
                    guard let srgb = NSColor(color).usingColorSpace(.sRGB) else { return }
                    let channel = { (value: CGFloat) in UInt32((min(max(value, 0), 1) * 255).rounded()) }
                    let rgb = channel(srgb.redComponent) << 16 | channel(srgb.greenComponent) << 8
                        | channel(srgb.blueComponent)
                    stored.wrappedValue = CandidateColors.stored(rgb)
                },
            ),
            supportsOpacity: false,
        ) {
            SettingsRowLabel(titleKey: titleKey)
        }
    }

    /// Puts the whole pane back to what a fresh install renders with.
    ///
    /// The `@AppStorage` bindings above repaint on their own: removing a key
    /// is a `UserDefaults` change like any other, and each binding falls back
    /// to the default it was declared with.
    private func restoreDefaults() {
        SettingsStore().resetAppearanceSettings()
    }
}

/// A number row, as System Settings' Accessibility pane draws one: the value
/// in a field to type in, a stepper beside it, and the unit after.
///
/// A row with a `nativeValue` can be unset: the field is then empty with the
/// native value as its placeholder, the stepper moves from that value, and
/// clearing the field unsets it again. A row without one always holds a
/// value, and clearing its field puts the value back. A typed value outside
/// `range` is held to it, as a hand edit is (`SettingsStore`).
private struct AppearanceNumberRow: View {
    @Environment(DisplayLanguageStore.self) private var language

    let titleKey: StringKey
    @Binding var value: Int?
    let range: ClosedRange<Int>
    var nativeValue: Int?
    var unitKey: StringKey?

    var body: some View {
        LabeledContent {
            HStack(spacing: 6) {
                TextField(
                    value: Binding(
                        get: { value },
                        set: { typed in
                            if let typed {
                                value = min(max(typed, range.lowerBound), range.upperBound)
                            } else if nativeValue != nil {
                                value = nil
                            }
                        },
                    ),
                    format: .number.grouping(.never),
                    prompt: nativeValue.map { Text(verbatim: String($0)) },
                ) {
                    EmptyView()
                }
                .labelsHidden()
                .textFieldStyle(.roundedBorder)
                .multilineTextAlignment(.trailing)
                .frame(width: 52)
                Stepper(
                    value: Binding(
                        get: { value ?? nativeValue ?? range.lowerBound },
                        set: { value = $0 },
                    ),
                    in: range,
                ) {
                    EmptyView()
                }
                .labelsHidden()
                // A row with no unit keeps the unit's width, so every
                // stepper in the group lines up.
                Text(language.string(unitKey ?? .desktopUnitPoints))
                    .foregroundStyle(.secondary)
                    .opacity(unitKey == nil ? 0 : 1)
                    .accessibilityHidden(unitKey == nil)
            }
        } label: {
            SettingsRowLabel(titleKey: titleKey)
        }
    }
}
