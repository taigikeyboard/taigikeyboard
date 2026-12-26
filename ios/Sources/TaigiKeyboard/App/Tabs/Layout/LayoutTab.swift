import SwiftUI

/// Layout tab.
///
/// A gallery of horizontal shelves (`GalleryShelf`, shared with the Theme tab), in two parts.
///
/// Custom Layouts manages the user's layouts on four shelves, one per use (`LayoutUse`). Every shelf is
/// always there and starts with a create card, so adding or deleting a layout only changes how far a
/// shelf scrolls, never the height of the page. The create card's menu picks a regular or a GoodTaigi
/// layout; a sheet then names it, starting from the shelf's use, and opens `LayoutEditorView` or
/// `GoodTaigiEditorView`. The shelf's layouts follow, GoodTaigi ones last. A card opens its layout's
/// editor; its menu shares the link (`CustomLayoutLink`), and a link pasted into the create sheet adds
/// the layout it carries. Nothing here changes the layout in use.
///
/// Input Mode has one shelf per script — Tâi-lô, Pe̍h-ōe-jī, Phonetic Symbols — to choose that
/// script's layout: the custom layouts that show in it, every built-in one, the GoodTaigi card last. Each
/// script has its own layout, so each shelf checks one card, and a layout for both romanizations is on
/// both shelves. A card changes its shelf's script only and leaves the input mode alone.
struct LayoutTab: View {
    private enum CreateKind: Identifiable {
        case regular, goodTaigi

        var id: Self {
            self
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
    /// The kind the create sheet makes; nil while the sheet is closed.
    @State private var createKind: CreateKind?
    @State private var newName = ""
    @State private var newUse = LayoutUse.universal
    /// A shared layout link pasted into the create sheet; when set, OK imports it instead of creating.
    @State private var newLink = ""
    @State private var showsImportError = false
    /// A failed import waits for the create sheet to close before its alert shows.
    @State private var importFailed = false

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: GalleryCardMetrics.shelfSpacing) {
                    partHeading(lang.string(.layoutCustomLayoutsSection))
                    ForEach(LayoutUse.allCases, id: \.self) { use in
                        GalleryShelf(title: lang.string(use.nameKey)) {
                            createCard(for: use)
                            ForEach(customLayouts.filter { $0.use == use }) { layout in
                                customLayoutCard(layout)
                            }
                            ForEach(goodTaigiLayouts.filter { $0.use == use }) { layout in
                                goodTaigiLayoutCard(layout)
                            }
                        }
                    }

                    partHeading(lang.string(.settingsInputMode))
                    ForEach(LayoutChoice.shelves, id: \.mode) { shelf in
                        GalleryShelf(title: lang.string(shelf.mode.displayNameKey)) {
                            ForEach(customLayouts.filter { $0.use.shows(in: shelf.mode) }) { layout in
                                choiceCard(layout.name, .custom(layout.id), for: shelf.mode) {
                                    LayoutKeyGrid(rows: layout.rows(withGlobe: false))
                                }
                            }
                            ForEach(goodTaigiLayouts.filter { $0.use.shows(in: shelf.mode) }) { layout in
                                choiceCard(layout.name, .goodTaigi(layout.id), for: shelf.mode) {
                                    GalleryScreenshot(imageName: GoodTaigiCard.previewImageName(for: shelf.mode), title: layout.name)
                                }
                            }
                            ForEach(shelf.choices, id: \.self) { choice in
                                let title = lang.string(choice.layout.displayNameKey)
                                choiceCard(title, .builtIn(choice.layout), for: choice.mode) {
                                    GalleryScreenshot(imageName: choice.previewImageName, title: title)
                                }
                            }
                            let title = lang.string(.layoutGoodTaigi)
                            choiceCard(title, .goodTaigi(nil), for: shelf.mode) {
                                GalleryScreenshot(imageName: GoodTaigiCard.previewImageName(for: shelf.mode), title: title)
                            }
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
                case let .create(name, use): LayoutEditorView(newNamed: name, use: use)
                case let .edit(layout): LayoutEditorView(editing: layout)
                case let .createGoodTaigi(layout): GoodTaigiEditorView(layout, isEditing: false)
                case let .editGoodTaigi(layout): GoodTaigiEditorView(layout, isEditing: true)
                }
            }
            .sheet(item: $createKind, onDismiss: {
                showsImportError = importFailed
                importFailed = false
            }) { kind in
                LayoutDetailsSheet(name: $newName, use: $newUse, link: $newLink, confirmTitle: lang.string(.commonOk)) {
                    createKind = nil
                    let link = newLink.trimmingCharacters(in: .whitespacesAndNewlines)
                    if link.isEmpty {
                        let name = nameOrDefault(newName)
                        editorRoute = kind == .goodTaigi
                            ? .createGoodTaigi(GoodTaigiCustomLayout(name: name, use: newUse))
                            : .create(name: name, use: newUse)
                    } else {
                        importFailed = !importLayout(from: link)
                    }
                }
                .environment(lang)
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

    /// The title of one of the page's two parts, above its shelves.
    private func partHeading(_ title: String) -> some View {
        Text(title)
            .font(AppStyle.headlineFont)
            .padding(.horizontal, AppStyle.horizontalPadding)
            .accessibilityAddTraits(.isHeader)
    }

    /// Leads each Custom Layouts shelf. It stays at the caps, with its items disabled.
    private func createCard(for use: LayoutUse) -> some View {
        GalleryCreateCard.menu(title: lang.string(.layoutCreateNewLayout)) {
            Button(lang.string(.layoutRegularKeyboard)) { startCreating(.regular, use: use) }
                .disabled(!canAddLayout)
            Button(lang.string(.layoutGoodTaigi)) { startCreating(.goodTaigi, use: use) }
                .disabled(!canAddGoodTaigiLayout)
        }
    }

    /// A card on a script's shelf: checked while it is that script's layout, and makes it so.
    private func choiceCard(
        _ title: String,
        _ choice: ShownLayout,
        for mode: InputMode,
        @ViewBuilder preview: () -> some View,
    ) -> some View {
        GalleryCard(
            title: title,
            isSelected: shownLayouts[mode] == choice,
            onTap: {
                withAnimation(.easeInOut(duration: 0.15)) {
                    SharedSettings.shared.chooseLayout(choice, for: mode)
                    reloadShownLayouts()
                }
            },
            preview: preview,
        )
    }

    private func customLayoutCard(_ layout: CustomLayout) -> some View {
        GalleryCard(title: layout.name, isSelected: false, onTap: { editorRoute = .edit(layout) }) {
            LayoutKeyGrid(rows: layout.rows(withGlobe: false))
        } accessory: {
            GalleryCardMenu(title: layout.name) {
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
    }

    private func goodTaigiLayoutCard(_ layout: GoodTaigiCustomLayout) -> some View {
        GalleryCard(title: layout.name, isSelected: false, onTap: { editorRoute = .editGoodTaigi(layout) }) {
            GalleryScreenshot(imageName: GoodTaigiCard.previewImageName(for: layout.use.cardMode(current: inputMode)), title: layout.name)
        } accessory: {
            GalleryCardMenu(title: layout.name) {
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

    private func startCreating(_ kind: CreateKind, use: LayoutUse) {
        newName = ""
        newUse = use
        newLink = ""
        createKind = kind
    }

    /// Saves the layout `link` carries under its own name and use; false when the link holds no
    /// layout the keyboard can show, or the save fails. The link says which kind it is, whichever
    /// kind's sheet it was pasted into.
    private func importLayout(from link: String) -> Bool {
        if var layout = CustomLayoutLink.layout(from: link) {
            layout.name = nameOrDefault(layout.name)
            return SharedSettings.shared.saveCustomLayout(layout)
        }
        if var layout = CustomLayoutLink.goodTaigiLayout(from: link) {
            layout.name = nameOrDefault(layout.name)
            return SharedSettings.shared.saveGoodTaigiLayout(layout)
        }
        return false
    }

    private func nameOrDefault(_ name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? lang.string(.layoutEditorTitleNew) : trimmed
    }

    /// Below the cap, a new layout fits: its create item is enabled and Duplicate shows. Each kind has its own cap.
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
/// chose, or an edit of a saved one, for each kind.
enum LayoutEditorRoute: Hashable {
    case create(name: String, use: LayoutUse)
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
