import PhotosUI
import SwiftUI

/// The user-theme editor: the full appearance bundle + a live draft preview
/// pinned at the bottom. Pushed as a child page (uses the parent `NavigationStack`);
/// reuses `ThemeColorRow` / `ThemeSliderRow`. A gradient's direction and a photo's
/// position are set by dragging on the preview (`GradientDirectionOverlay` /
/// `PhotoPositionOverlay`), not by form rows.
///
/// Three sections, one per visual surface (USER 2026-09-19): **Background** (type
/// Solid / Gradient / Photo and its rows — the keyboard and the candidate bar share this
/// one surface), **Keys** (fills, text, shape, size), **Candidate Bar** (text + highlight color, size),
/// then Reset to Defaults. Font is a global setting, not part of a theme, so the editor
/// has no font control. The photo comes from `PhotosPicker` (no library permission
/// needed) and is stored through `ThemeImageStore.save`.
///
/// A new theme arrives named (the Theme tab asks first) and Save stores it; an edit's Save asks the
/// name in `NameSheet`, so it can be renamed there. Neither is an inline field, so the
/// software keyboard never appears to squeeze the pinned preview.
/// Save persists via the view model and auto-applies; back/pop discards.
struct ThemeEditorView: View {
    @Environment(\.dismiss) private var dismiss
    @Environment(DisplayLanguageStore.self) private var lang
    @StateObject private var viewModel: ThemeEditorViewModel
    @State private var showsCapAlert = false
    @State private var showsNameSheet = false
    /// Set once the name sheet stored the draft, so closing the sheet also closes the editor.
    @State private var didSave = false
    @State private var pendingName = ""
    @State private var pickedPhoto: PhotosPickerItem?
    /// The pinned preview folds away so the settings get the whole screen to scroll in
    /// (USER 2026-09-28: the short list above the preview was hard to scroll).
    @State private var isPreviewCollapsed = false
    /// Which keyboard the preview shows; starts on the one in use and changes only the preview.
    @State private var previewsGoodTaigi = SharedSettings.sharedUserDefaults.bool(forKey: "goodTaigi")

    init(editing theme: UserTheme) {
        _viewModel = StateObject(wrappedValue: ThemeEditorViewModel(editing: theme))
    }

    /// A new theme, customized from `base` when set.
    init(newNamed name: String, base: BuiltInTheme?) {
        _viewModel = StateObject(wrappedValue: ThemeEditorViewModel(newNamed: name, base: base))
    }

    var body: some View {
        VStack(spacing: 0) {
            Form {
                // Background: one surface for keyboard + candidate bar.
                Section(header: Text(lang.string(.themeBackgroundSection))) {
                    Picker("", selection: viewModel.backgroundKindBinding) {
                        Text(lang.string(.themeBackgroundTypeSolid)).tag(ThemeBackground.Kind.solid)
                        Text(lang.string(.themeBackgroundTypeGradient)).tag(ThemeBackground.Kind.gradient)
                        Text(lang.string(.themeBackgroundTypePhoto)).tag(ThemeBackground.Kind.image)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()

                    switch viewModel.backgroundKind {
                    case .solid:
                        ThemeColorRow(
                            label: lang.string(.themeColorKeyboardBackground),
                            color: viewModel.solidBackgroundBinding,
                            onReset: viewModel.isSolidBackgroundCustomized ? { viewModel.resetSolidBackground() } : nil,
                        )
                    case .gradient:
                        // The two stops ARE the gradient, not overrides of a seed → no reset arrow.
                        ColorPicker(lang.string(.themeGradientStartColor), selection: viewModel.gradientStopBinding(0), supportsOpacity: false)
                        ColorPicker(lang.string(.themeGradientEndColor), selection: viewModel.gradientStopBinding(1), supportsOpacity: false)
                    // No Direction row: the pointer on the preview below is the direction control.
                    case .image:
                        ThemePhotoRow(
                            label: lang.string(viewModel.photo == nil ? .themePhotoPick : .themePhotoChange),
                            file: viewModel.photo?.file,
                            selection: $pickedPhoto,
                        )
                        if viewModel.photo != nil {
                            sliderRow(lang.string(.themePhotoDim), viewModel.photoDimBinding,
                                      ThemeImageBackground.dimRange, ThemeImageBackground.dimStep,
                                      defaultValue: ThemeImageBackground.defaultDim)
                        }
                    }
                }

                // Keys: style, fill + text + GoodTaigi highlight and wheel, then shape, then size. Outlined / Borderless keys are
                // see-through, so they hide the fill and shadow rows; Borderless also the border.
                Section(header: Text(lang.string(.themeColorKeySection))) {
                    Picker("", selection: viewModel.keyStyleBinding) {
                        Text(lang.string(.themeFamilyClassic)).tag(ThemeKeyStyle.classic)
                        Text(lang.string(.themeFamilyFramed)).tag(ThemeKeyStyle.framed)
                        Text(lang.string(.themeFamilyClean)).tag(ThemeKeyStyle.clean)
                    }
                    .pickerStyle(.segmented)
                    .labelsHidden()

                    let keyStyle = viewModel.appearance.keyStyle
                    if !keyStyle.hasTransparentKeys {
                        colorRow(lang.string(.themeColorKeyFill), \.keyFillColor)
                    }
                    colorRow(lang.string(.themeColorKeyText), \.keyTextColor)
                    ThemeColorRow(
                        label: lang.string(.themeColorGoodTaigiHighlight),
                        color: viewModel.goodTaigiHighlightBinding,
                        onReset: viewModel.isGoodTaigiHighlightCustomized ? { viewModel.resetGoodTaigiHighlight() } : nil,
                    )
                    VStack(alignment: .leading, spacing: 8) {
                        Text(lang.string(.layoutGridWheel))
                        Picker(lang.string(.layoutGridWheel), selection: $viewModel.appearance.goodTaigiWheelStyle) {
                            Text(lang.string(.themeWheelCircle)).tag(GoodTaigiWheelStyle.circle)
                            Text(lang.string(.themeWheelSector)).tag(GoodTaigiWheelStyle.sector)
                            Text(lang.string(.themeWheelBeads)).tag(GoodTaigiWheelStyle.beads)
                        }
                        .pickerStyle(.segmented)
                        .labelsHidden()
                    }
                    sliderRow(lang.string(.themeKeyCornerRadius), \.keyCornerRadius,
                              ThemeSliderRanges.radius, ThemeSliderRanges.radiusStep)
                    if keyStyle != .clean {
                        sliderRow(lang.string(.themeKeyBorderWidth), \.keyBorderWidth,
                                  ThemeSliderRanges.borderWidth, ThemeSliderRanges.borderWidthStep)
                    }
                    if !keyStyle.hasTransparentKeys {
                        sliderRow(lang.string(.themeKeyShadow), \.keyShadowIntensity,
                                  ThemeSliderRanges.shadow, ThemeSliderRanges.shadowStep)
                    }
                    sliderRow(lang.string(.themeKeyHeight), \.keyHeightScale,
                              ThemeSliderRanges.keyHeight, ThemeSliderRanges.scaleStep)
                    sliderRow(lang.string(.themeKeyFontSize), \.keyFontSizeScale,
                              ThemeSliderRanges.scale, ThemeSliderRanges.scaleStep)
                }

                // Candidates: text + highlight color, then size (the bar shares the background surface).
                Section(header: Text(lang.string(.themeCandidateSection))) {
                    colorRow(lang.string(.themeColorCandidateText), \.candidateTextColor)
                    ThemeColorRow(
                        label: lang.string(.themeColorCandidateHighlight),
                        color: viewModel.candidateHighlightBinding,
                        onReset: viewModel.isCandidateHighlightCustomized ? { viewModel.resetCandidateHighlight() } : nil,
                    )
                    sliderRow(lang.string(.themeCandidateTextSize), \.candidateTextSizeScale,
                              ThemeSliderRanges.scale, ThemeSliderRanges.scaleStep)
                }

                // Reset the draft appearance to the seed (name kept). Draft-only —
                // does not persist or change the applied theme until Save.
                Section {
                    Button(role: .destructive) {
                        viewModel.resetToDefaults()
                    } label: {
                        Text(lang.string(.themeEditorResetAll))
                            .frame(maxWidth: .infinity, alignment: .center)
                    }
                }
            }

            // Live draft preview, anchored at the bottom (mirrors where the real
            // keyboard sits on screen). The editor has no inline text input (the
            // name is entered in a sheet), so the software keyboard never
            // appears to squeeze it. User themes own shadow (slider 0 = flat) →
            // `appliesThemeShadow: true`. While the background is a gradient the
            // preview doubles as the direction control (drag to set the angle); while
            // it is a photo, as the position control (drag to move, pinch to zoom the photo; a
            // gesture hint shows until the first touch).
            // The panel has its own color and a line on top, apart from the settings it follows.
            VStack(spacing: 0) {
                Divider()
                previewBar
                if !isPreviewCollapsed {
                    preview
                        .padding(.bottom, 12)
                }
            }
            .background(Color(.systemGray5))
        }
        .navigationTitle(viewModel.name)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button(lang.string(.commonSave)) {
                    if viewModel.isEditing {
                        pendingName = viewModel.name
                        showsNameSheet = true
                    } else if viewModel.save() {
                        dismiss()
                    } else {
                        // Past the cap: the editor stays open with the draft.
                        showsCapAlert = true
                    }
                }
            }
        }
        .task(id: pickedPhoto) {
            guard let pickedPhoto, let data = try? await pickedPhoto.loadTransferable(type: Data.self) else { return }
            // Downsample + encode + write off the main actor; only the file name comes back.
            let file = await Task.detached(priority: .userInitiated) { ThemeImageCache.shared.store.save(data) }.value
            if let file {
                viewModel.setPhoto(file: file)
            }
            self.pickedPhoto = nil
        }
        // A photo picked then discarded (Back, or replaced before Save) is an orphan file
        // until a theme mutation sweeps; sweep on the way out so it never lingers.
        .onDisappear { SharedSettings.shared.sweepThemeImages() }
        .sheet(isPresented: $showsNameSheet, onDismiss: {
            if didSave {
                dismiss()
            }
        }) {
            NameSheet(themeName: $pendingName, lang: lang, confirmTitle: lang.string(.commonSave)) {
                viewModel.name = lang.themeNameOrDefault(pendingName)
                didSave = viewModel.save()
                showsNameSheet = false
            }
            .environment(lang)
        }
        .alert(lang.string(.themeCapReachedTitle), isPresented: $showsCapAlert) {
            Button(lang.string(.commonOk), role: .cancel) {}
        } message: {
            Text(lang.string(.themeCapReachedMessage))
        }
    }

    // MARK: - Row builders (bind into the draft)

    private func colorRow(
        _ label: String,
        _ keyPath: WritableKeyPath<KeyboardColorSettings, CodableColor?>,
    ) -> some View {
        ThemeColorRow(
            label: label,
            color: viewModel.colorBinding(keyPath),
            onReset: viewModel.isColorCustomized(keyPath) ? { viewModel.resetColor(keyPath) } : nil,
        )
    }

    /// How large the pinned preview draws the keyboard, so the settings above keep most of the screen.
    // CROSS-PLATFORM INVARIANT — mirrors android .../ui/tabs/theme/ThemeEditorScreen.kt PREVIEW_SCALE.
    private static let previewScale: CGFloat = 0.8

    /// The preview panel's one row: which keyboard it shows, and the button that folds the keyboard
    /// away (or back), freeing the screen for the settings list.
    private var previewBar: some View {
        HStack(spacing: 4) {
            Picker("", selection: $previewsGoodTaigi) {
                Text(lang.string(.layoutRegularKeyboard)).tag(false)
                Text(lang.string(.layoutGoodTaigi)).tag(true)
            }
            .pickerStyle(.segmented)
            .labelsHidden()
            Button {
                withAnimation(.easeInOut(duration: 0.2)) { isPreviewCollapsed.toggle() }
            } label: {
                Image(latinSystemName: isPreviewCollapsed ? "chevron.up" : "chevron.down")
                    .font(AppStyle.captionFont)
                    .foregroundColor(.secondary)
                    .frame(width: 44, height: 44)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(lang.string(isPreviewCollapsed ? .themePreviewExpand : .themePreviewCollapse))
        }
        .padding(.leading, AppStyle.horizontalPadding)
        .padding(.trailing, 4)
        .padding(.vertical, 2)
    }

    /// The live draft preview with its gradient-direction / photo-position gesture overlay.
    private var preview: some View {
        ScaledLayout(scale: Self.previewScale) {
            KeyboardPreviewPanel(
                appearance: viewModel.appearance,
                appliesThemeShadow: true,
                // A user theme renders light whatever the system appearance, as on the keyboard.
                colorScheme: .light,
                showsGoodTaigi: previewsGoodTaigi,
            )
            .scaleEffect(Self.previewScale, anchor: .topLeading)
        }
        .overlay {
            if viewModel.backgroundKind == .gradient {
                GradientDirectionOverlay(
                    label: lang.string(.themeGradientDirection),
                    angle: viewModel.gradientAngleBinding,
                )
            } else if let photo = viewModel.photoBinding {
                ThemePhotoImage(file: photo.wrappedValue.file, variant: .full) { image in
                    PhotoPositionOverlay(
                        label: lang.string(.themePhotoPosition),
                        moveHint: lang.string(.themePhotoHintMove),
                        zoomHint: lang.string(.themePhotoHintZoom),
                        imageSize: image.size,
                        photo: photo,
                    )
                } placeholder: {
                    // A real view, not EmptyView: inside `.overlay` an empty body yields no
                    // node, so ThemePhotoImage's `.task` never starts and the drag overlay
                    // stayed missing after a pick until an unrelated edit re-rendered it.
                    Color.clear
                }
            }
        }
        .clipShape(RoundedRectangle(cornerRadius: 12))
    }

    private func sliderRow(
        _ label: String,
        _ keyPath: WritableKeyPath<ThemeAppearance, Double>,
        _ range: ClosedRange<Double>,
        _ step: Double,
    ) -> some View {
        sliderRow(label, viewModel.scalarBinding(keyPath), range, step, defaultValue: ThemeAppearance.default[keyPath: keyPath])
    }

    private func sliderRow(
        _ label: String,
        _ value: Binding<Double>,
        _ range: ClosedRange<Double>,
        _ step: Double,
        defaultValue: Double,
    ) -> some View {
        ThemeSliderRow(
            label: label,
            value: value,
            range: range, step: step,
            defaultValue: defaultValue,
            onChanged: { _ in },
        )
    }
}

/// Lays its one subview out at the full width offered and takes `scale` times its size; the subview
/// draws itself smaller with a `scaleEffect` from its top leading corner.
private struct ScaledLayout: Layout {
    let scale: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache _: inout ()) -> CGSize {
        let size = subviews[0].sizeThatFits(ProposedViewSize(width: proposal.width, height: nil))
        return CGSize(width: size.width * scale, height: size.height * scale)
    }

    func placeSubviews(in bounds: CGRect, proposal _: ProposedViewSize, subviews: Subviews, cache _: inout ()) {
        subviews[0].place(at: bounds.origin, proposal: ProposedViewSize(width: bounds.width / scale, height: bounds.height / scale))
    }
}
