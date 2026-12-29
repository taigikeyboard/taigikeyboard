// Outermost SwiftUI view of the keyboard extension — candidate bar, the KeyboardKit keyboard,
// four overlays and the background. Live setting changes (colors / font size / borders) sync into
// @State via the UserDefaults didChange notification.

import KeyboardKit
import SwiftUI

struct TaigiKeyboardView: View {
    let settings: any KeyboardEnvironment
    let services: KeyboardServices
    let layout: KeyboardLayout
    let emojiKeyboardView: () -> AnyView
    let calloutStyle: KeyboardCalloutStyle

    @ObservedObject var autocompleteContext: AutocompleteContext
    @ObservedObject var keyboardContext: KeyboardContext
    let controllerContext: KeyboardControllerContext
    let composingManager: ComposingManager

    let onSuggestionTap: (AutocompleteSuggestion) -> Void
    let onTranslateToggle: () -> Void
    let onCandidateDisplayModeChange: (CandidateDisplayMode) -> Void
    var initialInputMode: InputMode?
    /// Which keyboard the theme preview shows, the GoodTaigi grid or the key rows; nil follows the setting.
    var showsGoodTaigi: Bool?
    /// Where the space bar reports its frame for the space-bar flick; nil where no flick is taken
    /// (the theme preview). Used only while the setting is on.
    var spaceFlickSurface: SpaceFlickSurface?
    /// The window splits by itself (`SplitKeyboardTrigger.State.isEligible`): the in-keyboard
    /// settings panel offers the Split Keyboard toggle only then.
    var isSplitEligible: Bool
    /// A Split tap can split this keyboard (`SplitKeyboardTrigger.State.canOfferSplit`), by itself
    /// or by hand: the one-handed callout offers Split only then.
    var canOfferSplit: Bool
    /// The rows are split now (`SplitKeyboardTrigger.State.geometry`), automatically or by hand;
    /// the split itself is baked into `layout`.
    var isSplit: Bool
    /// The callout's Split tap (`KeyboardViewController.toggleSplitKeyboard()`).
    let onToggleSplitKeyboard: () -> Void
    /// The GoodTaigi grid's held emoji key (`advanceToNextInputMode()`); nothing in the theme preview.
    let onNextKeyboard: () -> Void

    @StateObject private var expandState = CandidateExpandState()
    @AppStorage("goodTaigi", store: SharedSettings.sharedUserDefaults) private var isGoodTaigiOn = false
    @State private var gridChoice = 0
    @State private var currentInputMode: InputMode
    @State private var panels = OverlayPanelState()
    // Re-render trigger for the settings-edit axis. A colorScheme change already comes through
    // `keyboardContext`, but a host-app color/theme edit leaves it untouched, so didChange bumps this.
    @State private var settingsRevision = 0
    // This extension process owns its own display-language store (the host is a separate process).
    // View-owned @State so paths that build TaigiKeyboardView directly (e.g. KeyboardPreviewPanel)
    // carry one; injected into the environment for the overlays to read.
    @State private var displayLanguageStore = DisplayLanguageStore()

    init(
        settings: any KeyboardEnvironment,
        services: KeyboardServices,
        layout: KeyboardLayout,
        emojiKeyboardView: @escaping () -> AnyView,
        calloutStyle: KeyboardCalloutStyle,
        autocompleteContext: AutocompleteContext,
        keyboardContext: KeyboardContext,
        controllerContext: KeyboardControllerContext,
        composingManager: ComposingManager,
        onSuggestionTap: @escaping (AutocompleteSuggestion) -> Void,
        onTranslateToggle: @escaping () -> Void,
        onCandidateDisplayModeChange: @escaping (CandidateDisplayMode) -> Void,
        initialInputMode: InputMode? = nil,
        showsGoodTaigi: Bool? = nil,
        spaceFlickSurface: SpaceFlickSurface? = nil,
        isSplitEligible: Bool = false,
        canOfferSplit: Bool = false,
        isSplit: Bool = false,
        onToggleSplitKeyboard: @escaping () -> Void = {},
        onNextKeyboard: @escaping () -> Void = {},
    ) {
        self.settings = settings
        self.services = services
        self.layout = layout
        self.emojiKeyboardView = emojiKeyboardView
        self.calloutStyle = calloutStyle
        self.autocompleteContext = autocompleteContext
        self.keyboardContext = keyboardContext
        self.controllerContext = controllerContext
        self.composingManager = composingManager
        self.onSuggestionTap = onSuggestionTap
        self.onTranslateToggle = onTranslateToggle
        self.onCandidateDisplayModeChange = onCandidateDisplayModeChange
        self.initialInputMode = initialInputMode
        self.showsGoodTaigi = showsGoodTaigi
        self.spaceFlickSurface = spaceFlickSurface
        self.isSplitEligible = isSplitEligible
        self.canOfferSplit = canOfferSplit
        self.isSplit = isSplit
        self.onToggleSplitKeyboard = onToggleSplitKeyboard
        self.onNextKeyboard = onNextKeyboard
        _currentInputMode = State(initialValue: settings.inputMode)
    }

    /// Per-render-cycle cached settings and providers.
    /// Created once per body evaluation to avoid repeated UserDefaults reads.
    private struct RenderProviders {
        let settings: SettingsSnapshot
        let keyTextColor: Color
        let font: ButtonFontProvider
        let text: ButtonTextProvider
        let image: ButtonImageProvider

        init(
            keyboardContext: KeyboardContext,
            controllerContext: KeyboardControllerContext,
            settings: SettingsSnapshot,
        ) {
            self.settings = settings
            keyTextColor = settings.colorSettings.keyTextColor?.color ?? Color(.label)
            font = ButtonFontProvider(keyboardContext: keyboardContext, settings: settings)
            text = ButtonTextProvider(keyboardContext: keyboardContext, settings: settings)
            image = ButtonImageProvider(keyboardContext: keyboardContext, controllerContext: controllerContext)
        }
    }

    /// The side the candidate bar, the expanded candidates, the one-handed callout and the side
    /// panel dock to right now (`settings.oneHandedMode` is the side the key rows dock to): full
    /// width under the emoji keyboard and the settings / layout / symbol panels, which are never
    /// docked, so no bar sits beside an empty corner above a full-width surface.
    private var effectiveOneHandedMode: OneHandedMode {
        settings.oneHandedMode.effective(
            isFullWidthSurfaceUp: keyboardContext.keyboardType == .emojis || panels.isFullWidthPanelOpen,
        )
    }

    var body: some View {
        // Invalidation edge settingsRevision → body. Reading it inside body is what guarantees the
        // re-render; relying on "a @State write invalidates" alone is not a documented guarantee.
        // The `let _ =` declaration form is required — ViewBuilder rejects a bare `_ =` expression.
        let _ = settingsRevision
        // Resolved once from keyboardContext's colorScheme; all six color sinks read this one
        // `p.settings.colorSettings` so there is no duplicate resolution or split source.
        let p = RenderProviders(
            keyboardContext: keyboardContext,
            controllerContext: controllerContext,
            settings: settings.snapshot(for: keyboardContext.colorScheme),
        )
        let colors = p.settings.colorSettings

        let suggestions = autocompleteContext.suggestions
        let isHanjiFirst = keyboardContext.isHanjiFirst
        // Read beside the swap on the same live path: both come from SharedSettings via the
        // KeyboardContext extension, so a mode change re-renders exactly like a swap does.
        let candidateDisplayMode = keyboardContext.candidateDisplayMode
        // A flick can move the selection while composing.
        let selectedCandidateIndex = composingManager.isComposing ? (isGoodTaigiGridUp && suggestions.indices.contains(gridChoice) ? gridChoice : 0) : -1
        let theme = CandidateTheme.resolved(
            candidateTextSizeScale: p.settings.candidateTextSizeScale,
            colorSettings: colors,
        )
        let candidateStyle = Self.candidateStyle(
            for: keyboardContext,
            colorSettings: colors,
            height: theme.height,
        )
        // Liquid Glass only for an adaptive surface: any custom background (solid or
        // gradient) owns the whole keyboard + candidate-bar surface and paints it itself.
        let useLiquidGlassBg = keyboardContext.isLiquidGlassEnabled && colors.background == nil
        let isTPSLayout = p.settings.keyboardLayoutType == .tps

        keyboardWithOverlays(
            p: p,
            suggestions: suggestions,
            selectedCandidateIndex: selectedCandidateIndex,
            isHanjiFirst: isHanjiFirst,
            candidateDisplayMode: candidateDisplayMode,
            candidateStyle: candidateStyle,
            candidateTheme: theme,
            isTPSLayout: isTPSLayout,
        )
        .candidateTheme(theme)
        .keyboardToolbarStyle(
            Keyboard.ToolbarStyle(
                // Use Liquid Glass pass-through only when enabled AND
                // no custom background color is set; otherwise clear
                // so the external .background() color shows through.
                backgroundColor: useLiquidGlassBg
                    ? .white.opacity(0.001)
                    : .clear,
            ),
        )
        .keyboardViewStyle(
            // Always make KK's internal background transparent so our
            // external .background() controls the color consistently
            // in both the keyboard extension and the preview panel.
            KeyboardViewStyle(
                background: useLiquidGlassBg
                    ? .color(Color.white.opacity(0.001))
                    : .color(.clear),
            ),
        )
        .background {
            // The theme background paints ONE surface spanning the candidate bar down
            // to the keyboard bottom (the bar is made transparent in `candidateStyle`
            // for a gradient, and takes the same solid colour otherwise).
            if useLiquidGlassBg {
                Color.white.opacity(0.001)
            } else if let surface = colors.surface {
                ThemeBackgroundSurface(surface: surface).equatable()
            } else {
                Color.keyboardBackground
            }
        }
        // Publish the colorScheme used for theme resolution so child views still reading
        // @Environment(\.colorScheme) (CandidateView / CandidateButtonView) share its source.
        .environment(\.colorScheme, keyboardContext.colorScheme)
        // Publish the display-language store; overlays read it via @Environment and live-switch.
        // Applying it after the overlays are mounted still propagates (same path as colorScheme above).
        .environment(displayLanguageStore)
        .hidingScrollEdgeEffects()
        .onAppear {
            if initialInputMode == nil {
                SharedSettings.shared.migrateGoodTaigi(from: .standard)
                SharedSettings.shared.carryOverGoodTaigiSlots(named: displayLanguageStore.string(.layoutGoodTaigi))
                SharedSettings.shared.clearTypedGoodTaigiText()
            }
            if let mode = initialInputMode {
                currentInputMode = mode
            }
        }
        .onReceive(
            NotificationCenter.default
                .publisher(for: UserDefaults.didChangeNotification)
                .receive(on: DispatchQueue.main),
        ) { _ in
            // A host-app settings edit bumps settingsRevision to force a redraw; body re-resolves the
            // theme from the live colorScheme. Sizes / borders / shadows / font all come from
            // `settings.snapshot` (per-theme resolved) rather than separate @State mirrors.
            settingsRevision &+= 1
            // The input mode written outside the toolbar's own buttons (a space-bar flick): the
            // toolbar's selected mode follows. Not in the theme preview, which pins its own mode,
            // and not while the layout panel is open: a layout picked there is followed once the
            // panel closes (`onChange(of: panels.isLayoutExpanded)`), and no flick fires under a panel.
            if initialInputMode == nil, !panels.isLayoutExpanded, currentInputMode != settings.inputMode {
                currentInputMode = settings.inputMode
            }
            // Best-effort in-process language sync. Apple only contracts didChangeNotification for
            // writes from this process, so the reliable cross-process re-read is the overlay's
            // .onAppear. Idempotent: an unchanged language leaves the store's didSet inert.
            displayLanguageStore.syncFromSettings()
        }
    }

    /// This page is one that splits and a Split tap can split this keyboard: the one-handed
    /// callout offers Split only then (Android `canSplitCurrentMode` asks for a window that splits
    /// by itself; iOS can also force a split on a keyboard of 424 pt and up).
    private var canSplitCurrentPage: Bool {
        canOfferSplit && CustomLayoutService.isSplittable(keyboardContext.keyboardType)
    }

    private var goodTaigi: Bool {
        showsGoodTaigi ?? isGoodTaigiOn
    }

    /// The GoodTaigi grid takes the place of the key rows, which keep their height but draw no keys.
    private var isGoodTaigiGridUp: Bool {
        goodTaigi && !isSplit && GoodTaigiKeys.showsGrid(for: keyboardContext.keyboardType, mode: currentInputMode)
    }

    /// The grid or the emoji keyboard shows in place of the key rows. KeyboardKit keeps the rows under the emoji
    /// keyboard too, transparent.
    private var areKeyRowsCovered: Bool {
        isGoodTaigiGridUp || keyboardContext.keyboardType == .emojis
    }

    /// Writes the input mode and moves the view with it, so no frame shows the old one.
    func switchInputMode(to mode: InputMode) {
        // The theme editor's preview shows the Taigi keyboards only; its switch between them stands in the Taigi candidate row.
        guard showsGoodTaigi == nil || mode != .english else { return }
        currentInputMode = mode
        settings.inputMode = mode
    }

    // MARK: - Keyboard with Overlays

    /// Core keyboard + overlay panels + state change handlers.
    /// Extracted from body to reduce type-checker complexity.
    private func keyboardWithOverlays(
        p: RenderProviders,
        suggestions: [AutocompleteSuggestion],
        selectedCandidateIndex: Int,
        isHanjiFirst: Bool,
        candidateDisplayMode: CandidateDisplayMode,
        candidateStyle: CandidateView.Style,
        candidateTheme: CandidateTheme,
        isTPSLayout: Bool,
    ) -> some View {
        coreKeyboard(
            p: p,
            suggestions: suggestions,
            selectedCandidateIndex: selectedCandidateIndex,
            isHanjiFirst: isHanjiFirst,
            candidateDisplayMode: candidateDisplayMode,
            candidateStyle: candidateStyle,
            isTPSLayout: isTPSLayout,
        )
        .overlay(alignment: .bottom) {
            if isGoodTaigiGridUp {
                OneHandedDockLayout(mode: effectiveOneHandedMode) {
                    GoodTaigiGrid(parent: self, mode: currentInputMode, isFullWidth: SharedSettings.shared.isFullWidthPunctuation,
                                  left: effectiveOneHandedMode == .left, selection: $gridChoice)
                        .candidateViewStyle(candidateStyle)
                        .frame(height: layout.totalHeight)
                }
            }
        }
        .withKeyboardOverlays(
            panels: $panels,
            expandState: expandState,
            suggestions: suggestions,
            selectedCandidateIndex: selectedCandidateIndex,
            onSuggestionTap: onSuggestionTap,
            isHanjiFirst: isHanjiFirst,
            candidateDisplayMode: candidateDisplayMode,
            onTranslateToggle: onTranslateToggle,
            onCandidateDisplayModeChange: onCandidateDisplayModeChange,
            candidateStyle: candidateStyle,
            candidateTheme: candidateTheme,
            isTPSLayout: isTPSLayout,
            onSymbolInsert: { [controllerContext, weak services] symbol in
                guard let services else { return }
                // Same route as an emoji: the toolbar stays reachable while
                // composing, so an active preedit commits with the symbol.
                if let handler = services.actionHandler as? ActionHandler {
                    handler.insertExternalText(symbol)
                } else {
                    controllerContext.textDocumentProxy.insertText(symbol)
                }
            },
            onOpenSettingsApp: { [weak services] in
                services?.actionHandler.handle(.settings)
            },
            // One-handed mode takes precedence over the split keyboard: the layout is whole while
            // a side is docked (`SplitKeyboardTrigger.resolve`).
            oneHandedMode: settings.oneHandedMode,
            isSplitEligible: isSplitEligible,
            canSplitCurrentPage: canSplitCurrentPage,
            isSplitActive: canSplitCurrentPage && isSplit,
            effectiveOneHandedMode: effectiveOneHandedMode,
            oneHandedCalloutStyle: calloutStyle.themed(by: p.settings.colorSettings),
            onSelectOneHandedMode: { [keyboardContext] mode in
                panels.isOneHandedMenuExpanded = false
                keyboardContext.selectOneHandedMode(mode)
            },
            onToggleSplitKeyboard: { [onToggleSplitKeyboard] in
                panels.isOneHandedMenuExpanded = false
                onToggleSplitKeyboard()
            },
            onSelectDismissKeyboard: { [keyboardContext, weak services] in
                guard let services else { return }
                panels.closeAll()
                keyboardContext.selectDismissToolbarAction()
                services.actionHandler.handle(.dismissKeyboard)
            },
        )
        // The highlight and what Return commits both read `gridChoice`; a new list starts over.
        .onChange(of: goodTaigi ? suggestions.map(\.text) : []) { _, _ in
            gridChoice = 0
        }
        .onChange(of: expandState.isExpanded) { _, isExpanded in
            if isExpanded {
                panels.closeAll()
            }
        }
        .onChange(of: composingManager.isComposing) { _, isComposing in
            guard isComposing else { return }
            if panels.isSymbolExpanded {
                panels.isSymbolExpanded = false
            }
            if panels.isSettingsExpanded {
                panels.isSettingsExpanded = false
            }
        }
        // Picking a Tâi-lô / Pe̍h-ōe-jī or TPS custom layout in the layout panel switches the mode
        // (`SharedSettings.applyCustomLayout`); the toolbar follows it once the panel closes.
        .onChange(of: panels.isLayoutExpanded) { _, isExpanded in
            if !isExpanded, currentInputMode != settings.inputMode {
                currentInputMode = settings.inputMode
            }
        }
    }

    // MARK: - Core Keyboard View

    /// Builds the KeyboardView with button content, style, and toolbar.
    /// Extracted from body to reduce type-checker complexity.
    private func coreKeyboard(
        p: RenderProviders,
        suggestions: [AutocompleteSuggestion],
        selectedCandidateIndex: Int,
        isHanjiFirst: Bool,
        candidateDisplayMode: CandidateDisplayMode,
        candidateStyle: CandidateView.Style,
        isTPSLayout: Bool,
    ) -> some View {
        // The space bar measures itself only while the flick is on: nil with the setting off.
        let activeFlickSurface = settings.isSpaceFlickEnabled ? spaceFlickSurface : nil
        // KeyboardKit 10: uses layout: and services: parameters
        return KeyboardView(
            layout: layout,
            services: services,
            buttonContent: { params in
                TaigiButtonContent(
                    action: params.item.action,
                    keyboardContext: keyboardContext,
                    standardContent: params.view,
                    textProvider: p.text,
                    imageProvider: p.image,
                    fontProvider: p.font,
                    keyTextColor: p.keyTextColor,
                    inputMode: p.settings.inputMode,
                )
                // The emoji-switch key renders KeyboardKit's `keyboardEmoji` TEMPLATE
                // asset, which ships a dark-luminosity variant selected by `\.colorScheme`.
                // Under a themed keyboard the variant must follow the THEME palette, not the
                // system appearance: a light theme in dark mode would otherwise pick the dark
                // (filled) variant and the dark keyText tint renders it as a black blob. Force
                // only this key's content scheme to the palette-matched value; every other key
                // keeps the system colorScheme (the keyboard-root environment, line ~172).
                .environment(
                    \.colorScheme,
                    Self.emojiAssetColorScheme(for: params.item.action, colors: p.settings.colorSettings)
                        ?? keyboardContext.colorScheme,
                )
            },
            buttonView: { params in
                let borderWidth = p.settings.keyBorderWidth
                // The key's whole touch area (insets included).
                let spaceBarFrame = SpaceBarFrameReporter(
                    isSpaceBar: activeFlickSurface != nil && params.item.action == .space,
                )
                if areKeyRowsCovered {
                    // The rows hold their height and draw no key, because a key that is only transparent
                    // keeps its whole view tree in the extension's memory.
                    Color.clear.frame(height: params.item.size.height)
                } else if borderWidth > 0, params.item.action != .none {
                    // Border follows the key text color (role-first → adaptive
                    // Color(.label) when the theme leaves keyTextColor nil), so the
                    // The Outlined family's outline stays visible on both light and adaptive-dark
                    // backgrounds (a hardcoded black border vanishes in dark mode).
                    params.view.overlay(
                        RoundedRectangle(cornerRadius: p.settings.keyCornerRadius)
                            .strokeBorder(p.keyTextColor, lineWidth: borderWidth)
                            .padding(params.item.edgeInsets),
                    )
                    .modifier(spaceBarFrame)
                } else {
                    params.view
                        .modifier(spaceBarFrame)
                }
            },
            collapsedView: { $0.view },
            emojiKeyboard: { _ in
                // KeyboardKit 10: ISEmojiView requires explicit height
                emojiKeyboardView()
                    .frame(height: layout.totalHeight)
            },
            toolbar: { params in
                // Unified CandidateView; English mode passes in KeyboardKit's default view.
                // One-handed: the bar (candidates and tool shortcuts alike) docks with the keys.
                OneHandedDockLayout(mode: effectiveOneHandedMode) {
                    CandidateView(
                        suggestions: suggestions,
                        selectedCandidateIndex: selectedCandidateIndex,
                        onSuggestionTap: onSuggestionTap,
                        isHanjiFirst: isHanjiFirst,
                        candidateDisplayMode: candidateDisplayMode,
                        onSettingsTap: {
                            let wasOpen = panels.isSettingsExpanded
                            panels.closeAll()
                            expandState.collapse()
                            if !wasOpen {
                                panels.isSettingsExpanded = true
                            }
                        },
                        onLayoutTap: {
                            let wasOpen = panels.isLayoutExpanded
                            panels.closeAll()
                            expandState.collapse()
                            if !wasOpen {
                                panels.isLayoutExpanded = true
                            }
                        },
                        onSymbolTap: {
                            let wasOpen = panels.isSymbolExpanded
                            panels.closeAll()
                            expandState.collapse()
                            if !wasOpen {
                                panels.isSymbolExpanded = true
                            }
                        },
                        keyboardToolbarAction: keyboardContext.keyboardToolbarAction,
                        onKeyboardButtonTap: {
                            panels.closeAll()
                            if keyboardContext.performKeyboardToolbarAction() {
                                services.actionHandler.handle(.dismissKeyboard)
                            }
                        },
                        onKeyboardButtonLongPress: {
                            panels.closeAll()
                            expandState.collapse()
                            panels.isOneHandedMenuExpanded = true
                        },
                        currentInputMode: currentInputMode,
                        onInputModeChange: { newMode in
                            switchInputMode(to: newMode)
                            panels.closeAll()
                        },
                        englishAutocompleteView: currentInputMode == .english ? AnyView(params.view) : nil,
                        isComposing: composingManager.isComposing,
                        isTPSLayout: isTPSLayout,
                    )
                    .environmentObject(expandState)
                    .candidateViewStyle(candidateStyle)
                }
            },
        )
        .keyboardButtonStyle { params in
            // The split keyboard's gap is a `.none` item: keep KeyboardKit's invisible style, or
            // the theme's shadow below would draw a key there.
            guard params.action != .none else { return params.standardStyle() }
            // `台` and `ABC` of the GoodTaigi grid look like the `123` / `ABC` keys: KeyboardKit
            // fills a custom action as a letter key.
            var style = params.action.isGoodTaigiSwitch
                ? KeyboardAction.keyboardType(.alphabetic).standardButtonStyle(for: keyboardContext, isPressed: params.isPressed)
                : params.standardStyle()
            style.keyboardFont = p.font.buttonKeyboardFont(for: params.action)
            style.cornerRadius = p.settings.keyCornerRadius

            if let shadow = p.settings.themeKeyShadow {
                style.shadow = shadow
            }

            // Apply resolved theme colors (single source: the per-render snapshot).
            let colors = p.settings.colorSettings
            if let textColor = colors.keyTextColor?.color {
                style.foregroundColor = textColor
            }
            // Differentiate normal vs special key backgrounds.
            // Set both backgroundColor and background to cover KK10 rendering:
            // ButtonKey renders .background(style.background) on top of
            // .background(style.backgroundColor), so we must set both to
            // ensure the custom color shows regardless of which layer the
            // standard style populates. A pressed key takes the derived pressed fill
            // (KK API: Keyboard.ButtonStyleBuilderParams.isPressed).
            let customFill: CodableColor? = switch params.action {
            case .backspace, .shift, .nextKeyboard, .keyboardType, .dismissKeyboard, .settings,
                 .primary, .custom:
                colors.specialKeyFillColor
            case .character, .space:
                colors.normalKeyFillColor
            default:
                nil
            }
            if let customFill {
                let fill = ((params.isPressed ? customFill.pressedKeyFill : nil) ?? customFill).color
                style.backgroundColor = fill
                style.background = .color(fill)
            }
            return style
        }
        .keyboardCalloutActions(TaigiCallouts.taigiCalloutActions)
        .keyboardCalloutStyle(calloutStyle.themed(by: p.settings.colorSettings))
        // KeyboardKit docking narrows only the key rows to 80% and aligns them to the edge; the
        // toolbar slot stays full width, so `OneHandedDockLayout` docks the candidate bar inside it.
        // API: View.keyboardDockEdge(_:).
        .keyboardDockEdge(settings.oneHandedMode.dockEdge)
        // Around the docked rows, so the frame is where the space bar really is.
        .modifier(SpaceFlickSurfaceHost(
            surface: activeFlickSurface,
            // The grid covers the space bar too, and its bottom row takes sideways drags itself.
            isPanelOpen: panels.isAnyOpen || expandState.isExpanded || isGoodTaigiGridUp,
        ))
        .overlay {
            if effectiveOneHandedMode != .off {
                oneHandedSidePanel(mode: effectiveOneHandedMode)
            }
        }
    }

    /// Side panel in the 20% gap KeyboardKit leaves beside the docked keys, key-area high: the gap
    /// beside the docked candidate bar above it stays empty.
    private func oneHandedSidePanel(mode: OneHandedMode) -> some View {
        GeometryReader { geo in
            OneHandedSidePanel(
                mode: mode,
                onSwapSide: { keyboardContext.selectOneHandedMode(mode.flipped) },
                onRestore: { keyboardContext.selectOneHandedMode(.off) },
            )
            .frame(width: geo.size.width * (1 - OneHandedMode.keyAreaFraction), height: layout.totalHeight)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: mode == .left ? .bottomTrailing : .bottomLeading)
        }
    }

    /// The colorScheme the emoji-switch key's content should render in, so KeyboardKit's
    /// `keyboardEmoji` template asset picks the variant matching the active theme's palette
    /// instead of the system appearance. Returns nil for non-emoji keys and for the
    /// default/adaptive theme (keyTextColor nil) — both keep the system colorScheme.
    /// Dark keyText ⇒ light-palette theme ⇒ `.light` (light asset variant); light keyText
    /// (e.g. Catppuccin) ⇒ `.dark` (dark variant, correctly tinted light on a dark keycap).
    static func emojiAssetColorScheme(
        for action: KeyboardAction,
        colors: KeyboardColorSettings,
    ) -> ColorScheme? {
        guard action == .keyboardType(.emojis), let keyText = colors.keyTextColor else { return nil }
        return keyText.isDark ? .light : .dark
    }

    private static func candidateStyle(
        for context: KeyboardContext,
        colorSettings: KeyboardColorSettings,
        height: CGFloat,
    ) -> CandidateView.Style {
        var style = CandidateView.Style.adaptive(for: context)
        style.height = height
        // The candidate bar is the keyboard surface: a gradient / photo shows through (the
        // bar goes transparent so the root paint runs candidate→bottom as one fill); a
        // solid background colours the bar the same; adaptive keeps KeyboardKit's bar.
        switch colorSettings.background {
        case .gradient, .image:
            style.backgroundColor = .clear
        case let .solid(color):
            style.backgroundColor = color.color
        case nil:
            break
        }
        return style
    }
}

private extension View {
    /// Opts every SwiftUI `ScrollView` in the keyboard (candidate strip, expanded grid, toolbar
    /// overlays) out of the iOS 26+ scroll edge effect. On iOS 27 the system applied its soft
    /// blur to the top edge of the candidate strip and hid the Hanji line (#304); the keyboard
    /// pins no bars over its scroll views, so the effect never has anything to separate.
    @ViewBuilder
    func hidingScrollEdgeEffects() -> some View {
        if #available(iOS 26.0, *) {
            scrollEdgeEffectHidden(true, for: .all)
        } else {
            self
        }
    }
}
