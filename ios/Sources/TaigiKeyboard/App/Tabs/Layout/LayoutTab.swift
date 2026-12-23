import SwiftUI

/// Layout tab.
///
/// A gallery of horizontal shelves (`GalleryShelf`, shared with the Theme tab): Custom Layouts
/// (the user's layouts, GoodTaigi ones last, after a create card whose menu picks a regular or a
/// GoodTaigi layout; a sheet then names it and picks where it shows, and opens `LayoutEditorView` or
/// `GoodTaigiEditorView`), Universal (layouts
/// with one key table for both scripts), Tâi-lô and Pe̍h-ōe-jī (the layouts whose POJ keys
/// differ, once per script), and Phonetic Symbols; each script shelf ends with its GoodTaigi card. A Tâi-lô / Pe̍h-ōe-jī card applies its layout
/// and switches the input mode to that script. A custom card's menu shares its link
/// (`CustomLayoutLink`); a link pasted into the create sheet adds the layout it carries.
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
    @AppStorage(SharedSettings.tpsGoodTaigiLayoutIdKey.key, store: SharedSettings.sharedUserDefaults)
    private var tpsGoodTaigiLayoutId = SharedSettings.tpsGoodTaigiLayoutIdKey.defaultValue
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
        let activeCustomLayoutId = CustomLayout.active(
            in: customLayouts,
            romanizationId: UUID(uuidString: selectedCustomLayoutId),
            tpsId: UUID(uuidString: tpsCustomLayoutId),
            layoutType: keyboardLayoutType,
        )?.id
        let activeGoodTaigiLayoutId = gridEnabled
            ? GoodTaigiCustomLayout.active(
                in: goodTaigiLayouts,
                romanizationId: UUID(uuidString: goodTaigiLayoutId),
                tpsId: UUID(uuidString: tpsGoodTaigiLayoutId),
                inputMode: inputMode,
            )?.id
            : nil
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: GalleryCardMetrics.shelfSpacing) {
                    GalleryShelf(title: lang.string(.layoutCustomLayoutsSection)) {
                        if canAddLayout || canAddGoodTaigiLayout {
                            GalleryCreateCard.menu(title: lang.string(.layoutCreateNewLayout)) {
                                Button(lang.string(.layoutRegularKeyboard)) {
                                    startCreating(.regular, use: LayoutEditorView.newDraft().use)
                                }
                                .disabled(!canAddLayout)
                                Button(lang.string(.layoutGoodTaigi)) {
                                    startCreating(.goodTaigi, use: inputMode == .tps ? .tps : .universal)
                                }
                                .disabled(!canAddGoodTaigiLayout)
                            }
                        }
                        ForEach(customLayouts) { layout in
                            customLayoutCard(layout, isSelected: !gridEnabled && activeCustomLayoutId == layout.id)
                        }
                        ForEach(goodTaigiLayouts) { layout in
                            goodTaigiLayoutCard(layout, isSelected: activeGoodTaigiLayoutId == layout.id)
                        }
                    }

                    ForEach(LayoutChoice.shelves, id: \.titleKey) { shelf in
                        GalleryShelf(title: lang.string(shelf.titleKey)) {
                            ForEach(shelf.choices, id: \.self) { choice in
                                let title = lang.string(choice.layout.displayNameKey)
                                GalleryCard(
                                    title: title,
                                    isSelected: !gridEnabled && activeCustomLayoutId == nil
                                        && choice.isSelected(layout: keyboardLayoutType, inputMode: inputMode),
                                    onTap: { select(choice) },
                                ) {
                                    GalleryScreenshot(imageName: choice.previewImageName, title: title)
                                }
                            }
                            if let mode = shelf.goodTaigiMode {
                                let title = lang.string(.layoutGoodTaigi)
                                GalleryCard(
                                    title: title,
                                    isSelected: gridEnabled && activeGoodTaigiLayoutId == nil && inputMode == mode,
                                    onTap: { selectGoodTaigi(mode) },
                                ) {
                                    GalleryScreenshot(imageName: GoodTaigiCard.previewImageName(for: mode), title: title)
                                }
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
        }
    }

    private func customLayoutCard(_ layout: CustomLayout, isSelected: Bool) -> some View {
        GalleryCard(title: layout.name, isSelected: isSelected, onTap: { apply(layout) }) {
            LayoutKeyGrid(rows: layout.rows(withGlobe: false))
        } accessory: {
            GalleryCardMenu(title: layout.name) {
                Button(lang.string(.themeCardMenuApply)) { apply(layout) }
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

    private func goodTaigiLayoutCard(_ layout: GoodTaigiCustomLayout, isSelected: Bool) -> some View {
        GalleryCard(title: layout.name, isSelected: isSelected, onTap: { apply(layout) }) {
            GalleryScreenshot(imageName: GoodTaigiCard.previewImageName(for: layout.use.cardMode(current: inputMode)), title: layout.name)
        } accessory: {
            GalleryCardMenu(title: layout.name) {
                Button(lang.string(.themeCardMenuApply)) { apply(layout) }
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
            return SharedSettings.shared.importCustomLayout(layout)
        }
        if var layout = CustomLayoutLink.goodTaigiLayout(from: link) {
            layout.name = nameOrDefault(layout.name)
            return SharedSettings.shared.importGoodTaigiLayout(layout)
        }
        return false
    }

    private func nameOrDefault(_ name: String) -> String {
        let trimmed = name.trimmingCharacters(in: .whitespacesAndNewlines)
        return trimmed.isEmpty ? lang.string(.layoutEditorTitleNew) : trimmed
    }

    /// Below the cap, a new layout fits: its create item and Duplicate show. Each kind has its own cap.
    private var canAddLayout: Bool {
        customLayouts.count < UserLayoutStore<CustomLayout>.maxLayouts
    }

    private var canAddGoodTaigiLayout: Bool {
        goodTaigiLayouts.count < UserLayoutStore<GoodTaigiCustomLayout>.maxLayouts
    }

    private func select(_ choice: LayoutChoice) {
        withAnimation(.easeInOut(duration: 0.15)) {
            choice.apply(to: SharedSettings.shared)
        }
    }

    private func selectGoodTaigi(_ mode: InputMode) {
        withAnimation(.easeInOut(duration: 0.15)) {
            SharedSettings.shared.selectGoodTaigi(mode)
        }
    }

    private func apply(_ layout: CustomLayout) {
        withAnimation(.easeInOut(duration: 0.15)) {
            SharedSettings.shared.applyCustomLayout(layout)
        }
    }

    private func apply(_ layout: GoodTaigiCustomLayout) {
        withAnimation(.easeInOut(duration: 0.15)) {
            SharedSettings.shared.applyGoodTaigiLayout(layout)
        }
    }

    private func reloadCustomLayouts() {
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

/// One Layout-tab card: a layout plus, on the Tâi-lô / Pe̍h-ōe-jī shelves, the script it applies.
struct LayoutChoice: Hashable {
    struct Shelf {
        let titleKey: StringKey
        let choices: [LayoutChoice]
        /// The script of the GoodTaigi card that ends the shelf; nil on the Universal shelf.
        var goodTaigiMode: InputMode?
    }

    let layout: KeyboardLayoutType
    /// nil on the Universal / Phonetic Symbols shelves: the card writes the layout only.
    let script: LayoutScript?

    static let shelves: [Shelf] = {
        let universal = KeyboardLayoutType.romanizationLayouts.filter(\.sharesTableAcrossScripts)
        let perScript = KeyboardLayoutType.romanizationLayouts.filter { !$0.sharesTableAcrossScripts }
        return [
            Shelf(titleKey: .layoutCommonLayoutsSection, choices: universal.map { LayoutChoice(layout: $0, script: nil) }),
            Shelf(titleKey: .layoutTlLayoutsSection, choices: perScript.map { LayoutChoice(layout: $0, script: .tl) }, goodTaigiMode: .tl),
            Shelf(titleKey: .layoutPojLayoutsSection, choices: perScript.map { LayoutChoice(layout: $0, script: .poj) }, goodTaigiMode: .poj),
            Shelf(titleKey: .layoutTpsLayoutsSection, choices: [LayoutChoice(layout: .tps, script: nil)], goodTaigiMode: .tps),
        ]
    }()

    var previewImageName: String {
        layout.previewImageName(for: script?.inputMode ?? .tl)
    }

    /// A script card is selected only in its own input mode (English or TPS selects neither);
    /// a layout-only card follows the stored layout.
    func isSelected(layout selectedLayout: KeyboardLayoutType, inputMode: InputMode) -> Bool {
        guard selectedLayout == layout else { return false }
        guard let script else { return true }
        return inputMode == script.inputMode
    }

    /// Writes the script's input mode, then the layout: entering the script first brings back its
    /// remembered layout (`LayoutScriptMemory`), which the card then replaces in that script only.
    /// Leaving TPS this way restores the pre-TPS layout before the card's.
    func apply(to settings: SharedSettings) {
        if let script {
            settings.inputMode = script.inputMode
        }
        settings.keyboardLayoutType = layout
    }
}
