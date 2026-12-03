// The Appearance pane: how the candidate window looks — layout, sizes, chrome and colors.

import SwiftUI

/// The Appearance pane of the settings window, the Linux row set
/// (`linux-roadmap.md` § L4) in macOS controls: a field to try the running
/// input method in, the layout and what each cell shows, the two text sizes,
/// the air, the corners and the highlight, then the colors — Edit…, which
/// opens a sheet (`CandidateColorsSheet`) whose Custom Colors switch is the
/// color theme, above Custom's four colors and the switch that keeps the
/// native material behind them (Translucent Background).
///
/// Default is the native window, and every row left untouched keeps it: the
/// air follows the text size, Sequoia rounds to 6pt and Tahoe to its capsule,
/// the highlight is the system's row bar or inset pill in the system accent,
/// and the backdrop is vibrancy or glass (`CandidateAppearance`). The four
/// number rows are System Settings' Accessibility number field: a field to
/// type in, a stepper beside it and the unit after. The two whose native
/// look follows something else — the padding and the corners — are empty
/// while untouched, showing the native value as the placeholder; the stepper
/// moves from it, and clearing the field goes back to native. The highlight
/// fill is a pop-up, Default first: the native highlight is none of its steps.
///
/// Two Linux rows live elsewhere, each argued where it lives: the typefaces in
/// Manage Fonts (`FontManagementPage`, which chooses Hanji's and
/// romanization's from one table), and no chrome-generation picker
/// (`CandidateWindowStyle`).
///
/// What the system already sets is not offered again, as HIG asks: no
/// light / dark row ("Avoid offering an app-specific appearance setting",
/// Dark Mode) and no accent of the pane's own — the highlight takes the
/// accent picked in System Settings (Color › App accent colors; Settings:
/// "avoid including redundant versions" of systemwide settings).
///
/// `@AppStorage`-bound like `GeneralSettingsView`, and for the same reason:
/// the values are read live by the candidate-window router on every show, so
/// a change here applies from the next keystroke with nothing told about it.
struct AppearanceSettingsView: View {
    @Environment(DisplayLanguageStore.self) private var language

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

    /// What the user typed into the try field. Not a setting: it is there for
    /// the input method to compose into, so the real candidate window is the
    /// sample.
    @State private var sample = ""

    @State private var isEditingColors = false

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
            } header: {
                // Names the field once typing clears its placeholder (HIG,
                // Text fields: "include a separate label describing the
                // field"). A header, not the row label, keeps the field the
                // row's full width.
                Text(language.string(.desktopAppearanceTryTitle))
            }

            Section {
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
                )
                AppearanceNumberRow(
                    titleKey: .desktopRomanFontSize,
                    value: Binding(get: { secondaryFontSize }, set: { secondaryFontSize = $0 ?? secondaryFontSize }),
                    range: CandidateAppearance.fontSizeRange,
                )
                AppearanceNumberRow(
                    titleKey: .desktopCandidateWindowPadding,
                    value: $padding,
                    range: CandidateAppearance.chromeRange,
                    nativeValue: Self.inRange(Int(native.horizontalPadding), CandidateAppearance.chromeRange),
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
                )
                // A pop-up, Default first: a flat list of mutually exclusive
                // choices with a default selection (HIG, Pop-up buttons). The
                // native highlight — Sequoia's square row bar, Tahoe's hairline
                // pill — is none of the five steps (each insets and rounds it
                // concentrically with the window), so it is a choice of its own
                // rather than a number the row would misstate and could not
                // step back to. A hand-edited fill between steps shows as its
                // nearest step, so the pop-up never shows a blank selection.
                Picker(selection: Binding(
                    get: {
                        highlightFill.map {
                            CandidateHighlightFillStep.storedValue(forStep: CandidateHighlightFillStep.step(forStored: $0))
                        }
                    },
                    set: { highlightFill = $0 },
                )) {
                    Text(language.string(.themePaletteDefault)).tag(Int?.none)
                    ForEach(Array(CandidateHighlightFillStep.range), id: \.self) { step in
                        Text(verbatim: String(step))
                            .tag(Int?.some(CandidateHighlightFillStep.storedValue(forStep: step)))
                    }
                } label: {
                    SettingsRowLabel(titleKey: .desktopCandidateHighlightFill)
                }
            }

            Section {
                // Edit… alone, which opens the colors in a sheet whose Custom
                // Colors switch chooses the theme: opening it changes nothing,
                // so a look that stays the system's needs no step back (USER
                // 2026-12-03). No Default / Custom pop-up and no theme name
                // beside the button. A sheet rather than rows in the pane (HIG, Pop-up buttons: "avoid
                // cluttering the interface with items or controls that people
                // need only occasionally"; Buttons: an ellipsis "when a push
                // button opens another window, view, or app"): rows dimmed
                // under Default read as live and drew clicks, and rows that
                // appeared on Custom moved the pane under the pointer.
                LabeledContent {
                    Button(language.string(.commonEdit) + "\u{2026}") { isEditingColors = true }
                } label: {
                    SettingsRowLabel(titleKey: .desktopCandidateColorSettings)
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
        .sheet(isPresented: $isEditingColors) {
            CandidateColorsSheet()
                .frame(width: CandidateColorsSheet.width)
        }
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
        )
        return CandidateMetrics(appearance: appearance, cellArrangement: candidateLayout.cellArrangement)
            .forContent(hasAnnotations: candidateDisplayMode == .sideBySide)
    }

    private static func inRange(_ value: Int, _ range: ClosedRange<Int>) -> Int {
        min(max(value, range.lowerBound), range.upperBound)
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

/// The candidate window's colors, opened from the Appearance pane's Colors row
/// (`desktop.candidateColorSettings`). Custom Colors, first, is the color
/// theme: off is Default — the native window — and on is Custom, which paints
/// the four colors below and, with Translucent Background, keeps the native
/// material behind them. Those rows take effect only under Custom, and
/// changing one turns the switch on (USER 2026-12-03); they stay shown and
/// live under Default, so the sheet never changes size.
/// Each change is stored as it is made, like every other row of the pane, so
/// the sheet has nothing to save and closes with Close (HIG, Sheets: "The
/// Cancel (or Close) button dismisses a sheet without saving any changes").
/// Reset Colors goes back to Default and the colors a fresh install starts
/// Custom from (`SettingsStore.resetCandidateColors`).
struct CandidateColorsSheet: View {
    /// The pane's own width, where these rows were laid out before they
    /// moved here: a grouped form asks for about 530pt whatever the language.
    /// Applied where the sheet is presented, so a layout test can host the
    /// sheet unpinned at this width and see a row that does not fit.
    static let width = SettingsPaneLayout.detailWidth

    @Environment(\.dismiss) private var dismiss
    @Environment(DisplayLanguageStore.self) private var language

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

    var body: some View {
        VStack(spacing: 0) {
            Form {
                Section {
                    Toggle(isOn: Binding(
                        get: { colorTheme == .custom },
                        set: { colorTheme = $0 ? .custom : .default },
                    )) {
                        SettingsRowLabel(titleKey: .desktopCandidateCustomColors)
                    }
                    // The primary setting at regular size over the mini
                    // switches a grouped form draws (HIG, Toggles: "use a
                    // regular switch for the primary setting and mini switches
                    // for the subordinate settings").
                    .controlSize(.regular)
                }
                // Always shown and live, so the sheet keeps its size and
                // nothing reads as off: changing one is asking to use them, so
                // it turns Custom Colors on (USER 2026-12-03). Hiding them
                // under Default resized the sheet; dimming them did not read
                // as off.
                Section {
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
                    Toggle(isOn: Binding(
                        get: { isBackgroundTranslucent },
                        set: {
                            isBackgroundTranslucent = $0
                            colorTheme = .custom
                        },
                    )) {
                        SettingsRowLabel(titleKey: .desktopCandidateTranslucentBackground)
                    }
                }
            }
            .formStyle(.grouped)
            // A grouped form is a scroll view with no height of its own: left
            // to itself it collapses to nothing in a sheet. Sized to its rows,
            // which always fit, instead.
            .scrollDisabled(true)
            .fixedSize(horizontal: false, vertical: true)
            HStack {
                Button(language.string(.desktopCandidateColorReset)) {
                    SettingsStore().resetCandidateColors()
                    dismiss()
                }
                Spacer()
                Button(language.string(.commonClose)) { dismiss() }
                    .keyboardShortcut(.defaultAction)
            }
            .padding([.horizontal, .bottom], 20)
        }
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
                    colorTheme = .custom
                },
            ),
            supportsOpacity: false,
        ) {
            SettingsRowLabel(titleKey: titleKey)
        }
    }
}

/// A number row, as System Settings' Accessibility pane draws one: the value
/// in a field to type in, a stepper beside it, and the unit (points) after.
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
                Text(language.string(.desktopUnitPoints))
                    .foregroundStyle(.secondary)
            }
        } label: {
            SettingsRowLabel(titleKey: titleKey)
        }
    }
}
