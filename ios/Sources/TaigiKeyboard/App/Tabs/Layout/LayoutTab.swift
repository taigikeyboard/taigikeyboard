import SwiftUI

/// Layout tab: a gallery of horizontal shelves (`GalleryShelf`) that works as the Theme tab does. A tap on
/// a card applies it, its menu does the rest, and one create card leads the Custom Layouts shelf. No shelf
/// is ever empty, so adding or deleting a layout only changes how far one scrolls, never the page's height.
///
/// - **Custom Layouts** — the user's layouts, regular and GoodTaigi, grouped by where they show
///   (`LayoutUse`, the line under the name). A card applies its layout to every script it shows in and is
///   checked while any script has it. Its menu applies, edits, shares (`CustomLayoutLink`), duplicates or
///   deletes. The create card (hidden once both kinds are at their cap) asks the name, the kind and the
///   use, then opens `LayoutEditorView` or `GoodTaigiEditorView`; a link pasted there adds the layout it
///   carries instead.
/// - **Tâi-lô / Pe̍h-ōe-jī / Phonetic Symbols** — the built-in layouts, GoodTaigi last. A card applies to
///   its shelf's script only; Customize starts a new layout from it.
///
/// Each script has its own layout, and no card changes the input mode.
struct LayoutTab: View {
    /// What the create sheet makes a new layout from.
    private enum CreateStart: Identifiable, Hashable {
        /// The create card.
        case blank
        case builtIn(LayoutChoice)
        /// The GoodTaigi card on a mode's shelf.
        case goodTaigi(InputMode)

        var id: Self {
            self
        }

        /// The uses offered for a new layout of `kind`.
        func uses(for kind: LayoutKind) -> [LayoutUse] {
            guard kind == .regular else { return LayoutUse.goodTaigi }
            guard case let .builtIn(choice) = self else { return LayoutUse.allCases }
            return choice.mode == .tps ? [.tps] : LayoutUse.romanization
        }
    }

    @Environment(DisplayLanguageStore.self) private var lang

    // Read-only observers of the App Group store, so a mode change on the Settings tab (or in the
    // keyboard) moves the checkmark; every write goes through `SharedSettings`.
    @AppStorage(SharedSettings.keyboardLayoutTypeKey.key, store: SharedSettings.sharedUserDefaults)
    private var keyboardLayoutType = SharedSettings.keyboardLayoutTypeKey.defaultValue
    @AppStorage(SharedSettings.inputModeKey.key, store: SharedSettings.sharedUserDefaults)
    private var inputMode = SharedSettings.inputModeKey.defaultValue
    @AppStorage(SharedSettings.selectedCustomLayoutIdKey.key, store: SharedSettings.sharedUserDefaults)
    private var selectedCustomLayoutId = SharedSettings.selectedCustomLayoutIdKey.defaultValue
    @AppStorage(SharedSettings.tpsCustomLayoutIdKey.key, store: SharedSettings.sharedUserDefaults)
    private var tpsCustomLayoutId = SharedSettings.tpsCustomLayoutIdKey.defaultValue
    @AppStorage(SharedSettings.layoutRevisionKey.key, store: SharedSettings.sharedUserDefaults)
    private var layoutRevision = SharedSettings.layoutRevisionKey.defaultValue

    @AppStorage("goodTaigi", store: SharedSettings.sharedUserDefaults) private var gridEnabled = false
    @AppStorage(SharedSettings.goodTaigiLayoutIdKey.key, store: SharedSettings.sharedUserDefaults)
    private var goodTaigiLayoutId = SharedSettings.goodTaigiLayoutIdKey.defaultValue
    @AppStorage(SharedSettings.pojGoodTaigiLayoutIdKey.key, store: SharedSettings.sharedUserDefaults)
    private var pojGoodTaigiLayoutId = SharedSettings.pojGoodTaigiLayoutIdKey.defaultValue
    @AppStorage(SharedSettings.tpsGoodTaigiLayoutIdKey.key, store: SharedSettings.sharedUserDefaults)
    private var tpsGoodTaigiLayoutId = SharedSettings.tpsGoodTaigiLayoutIdKey.defaultValue
    @AppStorage(SharedSettings.goodTaigiScriptsKey, store: SharedSettings.sharedUserDefaults) private var goodTaigiScripts = ""
    /// Each script's layout, read again when one of the observed values above changes.
    @State private var shownLayouts: [InputMode: ShownLayout] = [:]
    @State private var customLayouts: [CustomLayout] = []
    /// Each saved layout's share link, built once per store change rather than per render.
    @State private var shareLinks: [UUID: String] = [:]
    @State private var goodTaigiLayouts: [GoodTaigiCustomLayout] = []
    @State private var editorRoute: LayoutEditorRoute?
    /// Nil while the create sheet is closed.
    @State private var createStart: CreateStart?
    @State private var newName = ""
    @State private var newKind = LayoutKind.regular
    @State private var newUse = LayoutUse.universal
    /// A shared layout link pasted into the create sheet; when set, OK imports it instead of creating.
    @State private var newLink = ""
    @State private var showsImportError = false
    /// A failed import waits for the create sheet to close before its alert shows.
    @State private var importFailed = false

    var body: some View {
        // Read here, not only in the lazy stack's closures: a value `onAppear` loads would not redraw the cards.
        let _ = (shownLayouts, customLayouts, goodTaigiLayouts)
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: GalleryCardMetrics.shelfSpacing) {
                    GalleryShelf(title: lang.string(.layoutCustomLayoutsSection)) {
                        if !kindsBelowCap.isEmpty {
                            GalleryCreateCard(title: lang.string(.layoutCreateNewLayout), reservesSubtitle: true) {
                                startCreating(.blank, use: inputMode == .tps ? .tps : .universal)
                            }
                        }
                        ForEach(LayoutUse.allCases, id: \.self) { use in
                            ForEach(customLayouts.filter { $0.use == use }) { layout in
                                customLayoutCard(layout)
                            }
                            ForEach(goodTaigiLayouts.filter { $0.use == use }) { layout in
                                goodTaigiLayoutCard(layout)
                            }
                        }
                    }

                    ForEach(LayoutChoice.shelves, id: \.mode) { shelf in
                        GalleryShelf(title: lang.string(shelf.mode.displayNameKey)) {
                            ForEach(shelf.choices, id: \.self) { choice in
                                builtInCard(
                                    title: lang.string(choice.layout.displayNameKey),
                                    imageName: choice.previewImageName,
                                    choice: .builtIn(choice.layout),
                                    start: .builtIn(choice),
                                    mode: shelf.mode,
                                )
                            }
                            builtInCard(
                                title: lang.string(.layoutGoodTaigi),
                                imageName: GoodTaigiCard.previewImageName(for: shelf.mode),
                                choice: .goodTaigi(nil),
                                start: .goodTaigi(shelf.mode),
                                mode: shelf.mode,
                            )
                        }
                    }
                }
                .padding(.vertical, AppStyle.horizontalPadding)
            }
            // Matches the Form-backed tabs (systemGroupedBackground); a bare ScrollView defaults to systemBackground.
            .background(Color(.systemGroupedBackground))
            .navigationTitle(lang.string(TabType.layout.titleKey))
            .navigationBarTitleDisplayMode(.large)
            .navigationDestination(item: $editorRoute) { route in
                switch route {
                case let .create(name, use, builtIn): LayoutEditorView(newNamed: name, use: use, from: builtIn)
                case let .edit(layout): LayoutEditorView(editing: layout)
                case let .createGoodTaigi(layout): GoodTaigiEditorView(layout, isEditing: false)
                case let .editGoodTaigi(layout): GoodTaigiEditorView(layout, isEditing: true)
                }
            }
            .sheet(item: $createStart, onDismiss: {
                showsImportError = importFailed
                importFailed = false
            }) { start in
                LayoutDetailsSheet(
                    name: $newName,
                    use: $newUse,
                    uses: start.uses(for: newKind),
                    kind: start == .blank ? $newKind : nil,
                    kinds: kindsBelowCap,
                    link: start == .blank ? $newLink : nil,
                    confirmTitle: lang.string(.commonOk),
                ) {
                    confirmCreating(from: start)
                }
                .environment(lang)
                .onChange(of: newKind) { _, kind in
                    if kind == .goodTaigi {
                        newUse = newUse.goodTaigiUse(current: SharedSettings.shared.layoutScriptOwner.inputMode)
                    }
                }
            }
            .alert(lang.string(.commonError), isPresented: $showsImportError) {
                Button(lang.string(.commonOk)) {}
            } message: {
                Text(lang.string(.commonImportFailed))
            }
            // Every store write bumps layoutRevision; onAppear covers popping back from the editor.
            .onAppear(perform: reloadCustomLayouts)
            .onChange(of: layoutRevision) { _, _ in reloadCustomLayouts() }
            .onChange(of: selectionValues) { _, _ in reloadShownLayouts() }
        }
    }

    private func apply(_ choice: ShownLayout, for modes: [InputMode]) {
        withAnimation(.easeInOut(duration: 0.15)) {
            SharedSettings.shared.chooseLayout(choice, for: modes)
            reloadShownLayouts()
        }
    }

    /// A built-in layout or grid on `mode`'s shelf. No menu once its kind is at the cap, where Apply alone
    /// would only repeat a tap on the card.
    private func builtInCard(title: String, imageName: String, choice: ShownLayout, start: CreateStart, mode: InputMode) -> some View {
        GalleryCard(title: title, isSelected: shownLayouts[mode] == choice, onTap: { apply(choice, for: [mode]) }) {
            GalleryScreenshot(imageName: imageName, title: title)
        } accessory: {
            if choice == .goodTaigi(nil) ? canAddGoodTaigiLayout : canAddLayout {
                GalleryCardMenu(title: title) {
                    Button(lang.string(.themeCardMenuApply)) { apply(choice, for: [mode]) }
                    Button(lang.string(.themeCardMenuCustomize)) {
                        startCreating(start, named: title, use: LayoutUse(rawValue: mode.rawValue) ?? .universal)
                    }
                }
            }
        }
    }

    private func customLayoutCard(_ layout: CustomLayout) -> some View {
        customCard(layout.name, use: layout.use, choice: .custom(layout.id)) {
            LayoutKeyGrid(rows: layout.rows(withGlobe: false))
        } menu: {
            Button(lang.string(.commonEdit)) { editorRoute = .edit(layout) }
            shareButton(for: layout.id)
            if canAddLayout {
                Button(lang.string(.commonDuplicate)) {
                    SharedSettings.shared.duplicateCustomLayout(layout, named: lang.resolver.commonDuplicateName(name: layout.name))
                }
            }
            Button(lang.string(.commonDelete), role: .destructive) {
                SharedSettings.shared.deleteCustomLayout(id: layout.id)
            }
        }
    }

    private func goodTaigiLayoutCard(_ layout: GoodTaigiCustomLayout) -> some View {
        customCard(layout.name, use: layout.use, choice: .goodTaigi(layout.id)) {
            GalleryScreenshot(imageName: GoodTaigiCard.previewImageName(for: layout.use.cardMode(current: inputMode)), title: layout.name)
        } menu: {
            Button(lang.string(.commonEdit)) { editorRoute = .editGoodTaigi(layout) }
            shareButton(for: layout.id)
            if canAddGoodTaigiLayout {
                Button(lang.string(.commonDuplicate)) {
                    SharedSettings.shared.duplicateGoodTaigiLayout(layout, named: lang.resolver.commonDuplicateName(name: layout.name))
                }
            }
            Button(lang.string(.commonDelete), role: .destructive) {
                SharedSettings.shared.deleteGoodTaigiLayout(id: layout.id)
            }
        }
    }

    /// A saved layout's card; its menu is Apply, then `menu`.
    private func customCard(
        _ name: String,
        use: LayoutUse,
        choice: ShownLayout,
        @ViewBuilder preview: () -> some View,
        @ViewBuilder menu: () -> some View,
    ) -> some View {
        let items = menu()
        return GalleryCard(
            title: name,
            subtitle: lang.string(use.nameKey),
            isSelected: shownLayouts.values.contains(choice),
            onTap: { apply(choice, for: use.modes) },
            preview: preview,
        ) {
            GalleryCardMenu(title: name) {
                Button(lang.string(.themeCardMenuApply)) { apply(choice, for: use.modes) }
                items
            }
        }
    }

    /// The card menu's Share item. Text only, like the menu's other items (ui-style-guide § External links exception).
    @ViewBuilder
    private func shareButton(for id: UUID) -> some View {
        if let link = shareLinks[id] {
            ShareLink(item: link) {
                Text(lang.string(.layoutShare))
            }
        }
    }

    private func startCreating(_ start: CreateStart, named name: String = "", use: LayoutUse) {
        newName = name
        newKind = kindsBelowCap.first ?? .regular
        if case .goodTaigi = start {
            newKind = .goodTaigi
        }
        newUse = newKind == .goodTaigi ? use.goodTaigiUse(current: SharedSettings.shared.layoutScriptOwner.inputMode) : use
        newLink = ""
        createStart = start
    }

    private func confirmCreating(from start: CreateStart) {
        createStart = nil
        let link = newLink.trimmingCharacters(in: .whitespacesAndNewlines)
        guard link.isEmpty else {
            importFailed = !importLayout(from: link)
            return
        }
        let name = nameOrDefault(newName)
        switch (newKind, start) {
        case (.goodTaigi, _): editorRoute = .createGoodTaigi(GoodTaigiCustomLayout(name: name, use: newUse))
        case let (.regular, .builtIn(choice)): editorRoute = .create(name: name, use: newUse, from: choice)
        case (.regular, _): editorRoute = .create(name: name, use: newUse, from: nil)
        }
    }

    /// Saves the layout `link` carries under its own name and use (one script for a universal GoodTaigi layout); false when the link holds no
    /// layout the keyboard can show, or the save fails. The link says which kind it is, whichever
    /// kind the sheet has picked.
    private func importLayout(from link: String) -> Bool {
        if var layout = CustomLayoutLink.layout(from: link) {
            layout.name = nameOrDefault(layout.name)
            return SharedSettings.shared.importCustomLayout(layout)
        }
        if var layout = CustomLayoutLink.goodTaigiLayout(from: link) {
            layout.name = nameOrDefault(layout.name)
            layout.use = layout.use.goodTaigiUse(current: SharedSettings.shared.layoutScriptOwner.inputMode)
            return SharedSettings.shared.importGoodTaigiLayout(layout)
        }
        return false
    }

    private func nameOrDefault(_ name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? lang.string(.layoutEditorTitleNew) : trimmed
    }

    /// The kinds a new layout still fits in.
    private var kindsBelowCap: [LayoutKind] {
        LayoutKind.allCases.filter { $0 == .goodTaigi ? canAddGoodTaigiLayout : canAddLayout }
    }

    /// Below the cap a new layout fits, so Duplicate and Customize show. Each kind has its own cap.
    private var canAddLayout: Bool {
        customLayouts.count < UserLayoutStore<CustomLayout>.maxLayouts
    }

    private var canAddGoodTaigiLayout: Bool {
        goodTaigiLayouts.count < UserLayoutStore<GoodTaigiCustomLayout>.maxLayouts
    }

    /// The stored values the scripts' layouts are read from, compared as one.
    private var selectionValues: [String] {
        [
            keyboardLayoutType.rawValue, inputMode.rawValue, selectedCustomLayoutId, tpsCustomLayoutId,
            String(gridEnabled), goodTaigiScripts, goodTaigiLayoutId, pojGoodTaigiLayoutId, tpsGoodTaigiLayoutId,
        ]
    }

    private func reloadShownLayouts() {
        shownLayouts = Dictionary(uniqueKeysWithValues: LayoutChoice.shelves.map { ($0.mode, SharedSettings.shared.shownLayout(in: $0.mode)) })
    }

    private func reloadCustomLayouts() {
        reloadShownLayouts()
        goodTaigiLayouts = SharedSettings.shared.loadGoodTaigiLayouts()
        customLayouts = SharedSettings.shared.loadCustomLayouts()
        let links = customLayouts.map { ($0.id, CustomLayoutLink.text(for: $0)) }
            + goodTaigiLayouts.map { ($0.id, CustomLayoutLink.text(for: $0)) }
        shareLinks = Dictionary(links) { first, _ in first }.compactMapValues(\.self)
    }
}

// MARK: - Editor route

/// Navigation route for the layout editor: a new layout with the name and use the create sheet
/// chose (from a built-in card when customizing one), or an edit of a saved one, for each kind.
enum LayoutEditorRoute: Hashable {
    case create(name: String, use: LayoutUse, from: LayoutChoice?)
    case edit(CustomLayout)
    case createGoodTaigi(GoodTaigiCustomLayout)
    case editGoodTaigi(GoodTaigiCustomLayout)
}

// MARK: - Layout choice

/// One Layout-tab card of a built-in layout: the layout and the script whose shelf it is on.
struct LayoutChoice: Hashable {
    struct Shelf {
        let mode: InputMode
        let choices: [LayoutChoice]
    }

    let layout: KeyboardLayoutType
    let mode: InputMode

    static let shelves: [Shelf] = [InputMode.tl, .poj, .tps].map { mode in
        let layouts = mode == .tps ? [.tps] : KeyboardLayoutType.romanizationLayouts
        return Shelf(mode: mode, choices: layouts.map { LayoutChoice(layout: $0, mode: mode) })
    }

    var previewImageName: String {
        layout.previewImageName(for: mode)
    }
}
