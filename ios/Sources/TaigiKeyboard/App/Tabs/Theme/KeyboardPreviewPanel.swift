import KeyboardKit
import SwiftUI

/// A display-only keyboard preview that renders the real `TaigiKeyboardView`
/// against a supplied `ThemeAppearance` (a draft user theme, or the default
/// theme). Colors / sizes / shadow come from the appearance via
/// `ThemePreviewEnvironment`; row height + corner follow it through the injected
/// `CustomLayoutService` overload. Font is GLOBAL (not part of the theme), so
/// both the keys and the callout use `settings.fontType`. Nothing here writes
/// the live settings.
struct KeyboardPreviewPanel: View {
    /// The appearance to render — bound draft (theme editor) or default-theme appearance.
    let appearance: ThemeAppearance
    /// `true` for user-theme drafts (shadow slider 0 = flat); `false` for the
    /// default theme (keeps KeyboardKit's standard shadow, matching the keyboard).
    let appliesThemeShadow: Bool
    let colorScheme: ColorScheme
    /// `false` in the theme editor (it has no system backdrop to show through); the
    /// preview-asset generator passes `true` and paints the backdrop itself, so an
    /// adaptive theme draws as on the real keyboard.
    let isLiquidGlassEnabled: Bool
    /// The theme editor's preview switch: the GoodTaigi grid or the key rows; nil shows the keyboard in use.
    let showsGoodTaigi: Bool?

    @State private var previewState: KeyboardState
    // No next-word envelope: a preview commit teaches next word nothing.
    @State private var composingManager = ComposingManager()

    init(
        appearance: ThemeAppearance,
        appliesThemeShadow: Bool,
        colorScheme: ColorScheme,
        isLiquidGlassEnabled: Bool = false,
        showsGoodTaigi: Bool? = nil,
    ) {
        self.appearance = appearance
        self.appliesThemeShadow = appliesThemeShadow
        self.colorScheme = colorScheme
        self.isLiquidGlassEnabled = isLiquidGlassEnabled
        self.showsGoodTaigi = showsGoodTaigi
        // Before the first body: the row heights are read from this context, so setting it in
        // `onAppear` made the preview change height at its first redraw.
        let state = KeyboardState()
        Self.configure(state, colorScheme: colorScheme, isLiquidGlassEnabled: isLiquidGlassEnabled)
        _previewState = State(initialValue: state)
    }

    var body: some View {
        let services = KeyboardServices(state: previewState)
        let layout = CustomLayoutService()
            .keyboardLayout(for: previewState.keyboardContext, appearance: appearance)
        let settings = ThemePreviewEnvironment(
            appearance: appearance,
            appliesThemeShadow: appliesThemeShadow,
        )

        TaigiKeyboardView(
            settings: settings,
            services: services,
            layout: layout,
            emojiKeyboardView: { AnyView(EmptyView()) },
            calloutStyle: .taigi(for: settings.fontType),
            autocompleteContext: previewState.autocompleteContext,
            keyboardContext: previewState.keyboardContext,
            controllerContext: previewState.controllerContext,
            composingManager: composingManager,
            onSuggestionTap: { _ in },
            onTranslateToggle: {},
            onCandidateDisplayModeChange: { _ in },
            initialInputMode: settings.inputMode == .english ? .tl : nil,
            showsGoodTaigi: showsGoodTaigi,
        )
        .keyboardState(previewState)
        .onChange(of: colorScheme) { _, newValue in
            previewState.keyboardContext.colorScheme = newValue
        }
    }

    private static func configure(_ state: KeyboardState, colorScheme: ColorScheme, isLiquidGlassEnabled: Bool) {
        let ctx = state.keyboardContext
        ctx.isLiquidGlassEnabled = isLiquidGlassEnabled
        ctx.screenSize = UIScreen.main.bounds.size
        ctx.colorScheme = colorScheme
        state.autocompleteContext.suggestionsFromService = [
            .init(text: "mī-tê", title: "mī-tê", subtitle: "麵茶"),
            .init(text: "kú-nî", title: "kú-nî", subtitle: "久年"),
            .init(text: "gîm-á", title: "gîm-á", subtitle: "砛仔"),
        ]
    }
}
