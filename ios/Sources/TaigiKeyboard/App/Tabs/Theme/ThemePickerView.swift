import SwiftUI

/// The theme tab root: a gallery of horizontal shelves (`GalleryShelf`, shared with the Layout
/// tab — 240pt cards with screenshot previews, horizontal scroll).
///
/// - **Custom Themes** — the user's saved themes (apply / edit / duplicate / delete via a
///   per-card menu) plus a `Create New…` card (hidden at the cap), which asks the theme's name and
///   then opens the editor, as on the Layout tab. These show a
///   live background preview (the theme surface, no sample key).
/// - **Filled / Outlined / Borderless** — one shelf per built-in key-style family
///   (`BuiltInThemes.families`). All three carry the SAME 7 colors (Default + 5 light
///   gradients + dark Catppuccin); they differ only in key style (Filled = filled keys, Outlined =
///   transparent keys + outline, Borderless = transparent keys). Each card shows its
///   screenshot (or a neutral placeholder until one ships) and applies on tap. Every card
///   but Default also has an apply / customize menu; Customize asks the name, prefilled
///   with the card's, and opens the editor on a new theme started from it (no menu at the cap, like Create New).
///
/// `selectedThemeId` / `themeRevision` are read via `@AppStorage` on the App
/// Group store so selection + the user-theme list refresh reactively when the
/// editor (or the keyboard) writes them — no `SharedSettings` publishing needed.
struct ThemePickerView: View {
    @AppStorage("selectedThemeId", store: UserDefaults(suiteName: SharedSettings.appGroupId))
    private var selectedThemeId = ThemeId.default

    // Bumped on every theme-file change (create / edit / delete) to drive a userThemes reload.
    @AppStorage("themeRevision", store: UserDefaults(suiteName: SharedSettings.appGroupId))
    private var themeRevision = 0

    @State private var userThemes: [UserTheme] = []
    @State private var editorRoute: ThemeEditorRoute?
    /// The built-in the theme being named starts from; nil for a blank one.
    @State private var newThemeBase: BuiltInTheme?
    @State private var newName = ""
    @State private var showsNameSheet = false

    @Environment(DisplayLanguageStore.self) private var lang

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: GalleryCardMetrics.shelfSpacing) {
                // Custom Themes: user's saved themes + Create New.
                GalleryShelf(title: lang.string(.themeCustomThemesSection)) {
                    if canCreateTheme {
                        GalleryCreateCard(title: lang.string(.themeCreateNewTheme)) { startCreating() }
                    }
                    ForEach(userThemes) { theme in
                        ThemeGalleryCard(
                            title: theme.name,
                            appearance: theme.appearance,
                            previewImageName: nil,
                            isSelected: selectedThemeId == theme.id.uuidString,
                            onTap: { apply(theme.id.uuidString) },
                            actions: userThemeActions(theme),
                        )
                    }
                }

                // Built-in families: one horizontal shelf each (Standard / Swifty / Minimal …).
                // The Standard family's first card is the app default (id == ThemeId.default).
                ForEach(BuiltInThemes.families, id: \.titleKey) { family in
                    GalleryShelf(title: lang.string(family.titleKey)) {
                        ForEach(family.themes, id: \.id) { theme in
                            ThemeGalleryCard(
                                title: lang.string(theme.displayNameKey),
                                previewImageName: theme.previewImageName,
                                isSelected: selectedThemeId == theme.id,
                                onTap: { apply(theme.id) },
                                actions: builtInActions(theme),
                            )
                        }
                    }
                }
            }
            .padding(.vertical, AppStyle.horizontalPadding)
        }
        // Matches the Form-backed tabs (systemGroupedBackground); a bare ScrollView defaults to systemBackground.
        .background(Color(.systemGroupedBackground))
        .navigationTitle(lang.string(TabType.theme.titleKey))
        // Any CRUD bump of themeRevision reloads the list; onAppear covers popping back to this page.
        .onAppear(perform: reloadUserThemes)
        .onChange(of: themeRevision) { _, _ in reloadUserThemes() }
        // The editor is pushed onto ThemeTab's NavigationStack instead of shown as a sheet; route ids
        // are stable (the theme id when editing).
        .navigationDestination(item: $editorRoute) { route in
            switch route {
            case let .create(name, base):
                ThemeEditorView(newNamed: name, base: base)
            case let .edit(theme):
                ThemeEditorView(editing: theme)
            }
        }
        .sheet(isPresented: $showsNameSheet) {
            NameSheet(themeName: $newName, lang: lang, confirmTitle: lang.string(.commonOk)) {
                showsNameSheet = false
                editorRoute = .create(name: lang.themeNameOrDefault(newName), base: newThemeBase)
            }
            .environment(lang)
        }
    }

    /// Asks the new theme's name before the editor opens; one customized from `base` starts with its name.
    private func startCreating(from base: BuiltInTheme? = nil) {
        newThemeBase = base
        newName = base.map { lang.string($0.displayNameKey) } ?? ""
        showsNameSheet = true
    }

    private var canCreateTheme: Bool {
        userThemes.count < UserThemeStore.maxUserThemes
    }

    /// Apply / Edit / Duplicate / Delete for a custom-theme card; Duplicate makes a new theme, so
    /// it hides at the cap like Create New.
    private func userThemeActions(_ theme: UserTheme) -> [ThemeCardAction] {
        var actions = [
            ThemeCardAction(title: lang.string(.themeCardMenuApply)) { apply(theme.id.uuidString) },
            ThemeCardAction(title: lang.string(.commonEdit)) { editorRoute = .edit(theme) },
        ]
        if canCreateTheme {
            actions.append(ThemeCardAction(title: lang.string(.commonDuplicate)) {
                SharedSettings.shared.duplicateUserTheme(theme, named: lang.resolver.commonDuplicateName(name: theme.name))
            })
        }
        actions.append(ThemeCardAction(title: lang.string(.commonDelete), role: .destructive) { delete(theme) })
        return actions
    }

    /// Apply / Customize for a built-in card; no menu for the adaptive Default heads (no customize
    /// base) or at the cap, where Apply alone would only repeat a tap on the card.
    private func builtInActions(_ theme: BuiltInTheme) -> [ThemeCardAction] {
        guard theme.isCustomizeBase, canCreateTheme else { return [] }
        return [
            ThemeCardAction(title: lang.string(.themeCardMenuApply)) { apply(theme.id) },
            ThemeCardAction(title: lang.string(.themeCardMenuCustomize)) { startCreating(from: theme) },
        ]
    }

    // The write flows @AppStorage → App Group, so the keyboard re-resolves on its next render.
    private func apply(_ id: String) {
        selectedThemeId = id
    }

    // Falls back to the default theme when the deleted one was selected, so no orphan id renders.
    private func delete(_ theme: UserTheme) {
        SharedSettings.shared.deleteUserTheme(id: theme.id)
        if selectedThemeId == theme.id.uuidString {
            selectedThemeId = ThemeId.default
        }
        reloadUserThemes()
    }

    private func reloadUserThemes() {
        userThemes = SharedSettings.shared.loadUserThemes()
    }
}

// MARK: - Editor route

/// Navigation route for the theme editor: create a new named theme (blank, or customized from a
/// built-in), or edit an existing one.
///
/// `Hashable` is required by `navigationDestination(item:)`; both `==` and
/// `hash(into:)` key on route `id` only, so `UserTheme` need not be `Hashable`.
enum ThemeEditorRoute: Hashable {
    case create(name: String, base: BuiltInTheme?)
    case edit(UserTheme)

    var id: String {
        switch self {
        case let .create(name, base): "create-\(base?.id ?? "")-\(name)"
        case let .edit(theme): theme.id.uuidString
        }
    }

    static func == (lhs: ThemeEditorRoute, rhs: ThemeEditorRoute) -> Bool {
        lhs.id == rhs.id
    }

    func hash(into hasher: inout Hasher) {
        hasher.combine(id)
    }
}

extension DisplayLanguageStore {
    /// A theme name as saved: a blank one becomes "New Theme" in the display language of that moment,
    /// an ordinary name the user can change later.
    /// CROSS-PLATFORM INVARIANT — mirrors android ui/tabs/theme/ThemePickerScreen.kt `themeNameOrDefault`.
    func themeNameOrDefault(_ name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? string(.themeEditorTitleNew) : trimmed
    }
}

// MARK: - Theme gallery card

/// A trailing-menu action for a theme card (apply / customize / edit / delete).
private struct ThemeCardAction: Identifiable {
    let id = UUID()
    let title: String
    var role: ButtonRole?
    let action: () -> Void
}

/// A theme cell (`GalleryCard`): a preview (screenshot when `previewImageName` is set, else a
/// live custom-theme background preview) + a title + an optional `…` action menu. Tapping the
/// preview applies the theme.
private struct ThemeGalleryCard: View {
    let title: String
    /// Full appearance for the live custom-theme preview; `nil` for built-in cards
    /// (they render via `previewImageName` and never reach the live preview).
    var appearance: ThemeAppearance?
    /// Screenshot asset name; `nil` → render the live custom-theme background preview.
    let previewImageName: String?
    let isSelected: Bool
    let onTap: () -> Void
    let actions: [ThemeCardAction]

    var body: some View {
        GalleryCard(title: title, isSelected: isSelected, onTap: onTap) {
            if let previewImageName {
                GalleryScreenshot(imageName: previewImageName, title: title)
            } else {
                CustomThemeBackgroundPreview(appearance: appearance ?? .default)
            }
        } accessory: {
            if !actions.isEmpty {
                GalleryCardMenu(title: title) {
                    ForEach(actions) { action in
                        Button(action.title, role: action.role, action: action.action)
                    }
                }
            }
        }
    }
}

// MARK: - Custom-theme background preview

/// A custom-theme card preview: the theme background alone (same surface view as the
/// keyboard root, `TaigiKeyboardView`) — no sample key, so the selection checkmark sits
/// on the bare surface like a built-in card's (USER 2026-09-26). User themes are seeded
/// on load, so a nil background only occurs for a malformed entry and falls back to the seed.
private struct CustomThemeBackgroundPreview: View {
    let appearance: ThemeAppearance

    var body: some View {
        ThemeBackgroundSurface(
            surface: appearance.colors.surface ?? ThemeSurface(background: UserThemeSeed.background, dimsTowardWhite: true),
            photoVariant: .thumbnail,
        ).equatable()
    }
}
