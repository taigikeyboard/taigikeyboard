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
    /// The theme editor's preview switch: the GoodTaigi grid or the key rows; nil shows the keyboard in use.
    let showsGoodTaigi: Bool?

    @State private var previewState: KeyboardState
    /// The screen the layout was last solved for; `body` reads it to solve the layout again after a rotation.
    @State private var screenSize = UIScreen.main.bounds.size
    // No next-word envelope: a preview commit teaches next word nothing.
    @State private var composingManager = ComposingManager()

    init(
        appearance: ThemeAppearance,
        appliesThemeShadow: Bool,
        colorScheme: ColorScheme,
        showsGoodTaigi: Bool? = nil,
    ) {
        self.appearance = appearance
        self.appliesThemeShadow = appliesThemeShadow
        self.colorScheme = colorScheme
        self.showsGoodTaigi = showsGoodTaigi
        // Before the first body: the row heights are read from this context, so setting it in
        // `onAppear` made the preview change height at its first redraw.
        let state = KeyboardState()
        Self.configure(state, colorScheme: colorScheme)
        _previewState = State(initialValue: state)
    }

    var body: some View {
        let _ = screenSize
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
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { _ in
            // The row heights and key widths follow the screen's orientation. A rotation changes this
            // width before `UIScreen` reports the turned bounds, so they are read once it is through.
            DispatchQueue.main.async {
                let size = UIScreen.main.bounds.size
                guard size != screenSize else { return }
                Self.setScreen(size, in: previewState.keyboardContext)
                screenSize = size
            }
        }
    }

    /// KeyboardKit picks the row height by the context's orientation, a value of its own beside the screen size.
    private static func setScreen(_ size: CGSize, in context: KeyboardContext) {
        context.screenSize = size
        context.interfaceOrientation = size.width > size.height ? .landscapeLeft : .portrait
    }

    private static func configure(_ state: KeyboardState, colorScheme: ColorScheme) {
        let ctx = state.keyboardContext
        // As the keyboard sets it (`KeyboardViewController+Setup`): KeyboardKit's row height and toolbar
        // spacing follow it, so without it the preview is taller than the keyboard. An adaptive theme
        // then draws no background of its own; the preview-asset generator paints the backdrop.
        if ctx.isLiquidGlassAvailable {
            ctx.isLiquidGlassEnabled = true
        }
        setScreen(UIScreen.main.bounds.size, in: ctx)
        ctx.colorScheme = colorScheme
        state.autocompleteContext.suggestionsFromService = [
            .init(text: "mī-tê", title: "mī-tê", subtitle: "麵茶"),
            .init(text: "kú-nî", title: "kú-nî", subtitle: "久年"),
            .init(text: "gîm-á", title: "gîm-á", subtitle: "砛仔"),
        ]
    }
}
