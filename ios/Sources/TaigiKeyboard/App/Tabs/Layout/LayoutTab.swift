import SwiftUI

/// Layout tab.
///
/// A gallery of horizontal shelves (`GalleryShelf`, shared with the Theme tab): Custom Layouts
/// (the user's layouts after a create card that names the layout and picks where it shows, then
/// opens `LayoutEditorView`), Universal (layouts
/// with one key table for both scripts), Tâi-lô and Pe̍h-ōe-jī (the layouts whose POJ keys
/// differ, once per script), and Phonetic Symbols. A Tâi-lô / Pe̍h-ōe-jī card applies its layout
/// and switches the input mode to that script. A custom card's menu shares its link
/// (`CustomLayoutLink`); the toolbar's Import Layout adds the layout a copied link carries.
struct LayoutTab: View {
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

    @State private var customLayouts: [CustomLayout] = []
    /// Each saved layout's share link, built once per store change rather than per render.
    @State private var shareLinks: [UUID: URL] = [:]
    @State private var editorRoute: LayoutEditorRoute?
    @State private var showsCreateSheet = false
    @State private var newName = ""
    @State private var newUse = LayoutUse.universal
    /// The layout a pasted link carries, waiting for its name (`importSheet`).
    @State private var importedLayout: CustomLayout?
    @State private var importName = ""
    @State private var showsImportError = false
    /// A failed save waits for the name sheet to close before its alert shows.
    @State private var importSaveFailed = false

    var body: some View {
        let activeCustomLayoutId = CustomLayout.active(
            in: customLayouts,
            romanizationId: UUID(uuidString: selectedCustomLayoutId),
            tpsId: UUID(uuidString: tpsCustomLayoutId),
            layoutType: keyboardLayoutType,
        )?.id
        NavigationStack {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: GalleryCardMetrics.shelfSpacing) {
                    GalleryShelf(title: lang.string(.layoutCustomLayoutsSection)) {
                        if canAddLayout {
                            GalleryCreateCard(title: lang.string(.layoutCreateNewLayout)) {
                                newName = ""
                                newUse = LayoutEditorView.newDraft().use
                                showsCreateSheet = true
                            }
                        }
                        ForEach(customLayouts) { layout in
                            customLayoutCard(layout, isSelected: activeCustomLayoutId == layout.id)
                        }
                    }

                    ForEach(LayoutChoice.shelves, id: \.titleKey) { shelf in
                        GalleryShelf(title: lang.string(shelf.titleKey)) {
                            ForEach(shelf.choices, id: \.self) { choice in
                                let title = lang.string(choice.layout.displayNameKey)
                                GalleryCard(
                                    title: title,
                                    isSelected: activeCustomLayoutId == nil
                                        && choice.isSelected(layout: keyboardLayoutType, inputMode: inputMode),
                                    onTap: { select(choice) },
                                ) {
                                    GalleryScreenshot(imageName: choice.previewImageName, title: title)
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
            .toolbar {
                if canAddLayout {
                    ToolbarItem(placement: .primaryAction) {
                        Button(action: importFromPasteboard) {
                            Image(latinSystemName: "square.and.arrow.down")
                        }
                        .accessibilityLabel(lang.string(.layoutImportLayout))
                    }
                }
            }
            .navigationDestination(item: $editorRoute) { route in
                switch route {
                case let .create(name, use): LayoutEditorView(newNamed: name, use: use)
                case let .edit(layout): LayoutEditorView(editing: layout)
                }
            }
            .sheet(isPresented: $showsCreateSheet) {
                LayoutDetailsSheet(name: $newName, use: $newUse, confirmTitle: lang.string(.commonOk)) {
                    let trimmed = newName.trimmingCharacters(in: .whitespacesAndNewlines)
                    showsCreateSheet = false
                    editorRoute = .create(name: trimmed.isEmpty ? lang.string(.layoutEditorTitleNew) : trimmed, use: newUse)
                }
                .environment(lang)
            }
            .sheet(item: $importedLayout, onDismiss: {
                showsImportError = importSaveFailed
                importSaveFailed = false
            }) { layout in
                importSheet(layout)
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
                if let url = shareLinks[layout.id] {
                    // The share sheet leaves the app: the one link icon (ui-style-guide § Links).
                    ShareLink(item: url) {
                        Label {
                            Text(lang.string(.layoutShare))
                        } icon: {
                            Image(latinSystemName: "arrow.up.forward.square")
                        }
                    }
                }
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

    /// Names the imported layout over a preview of its keys; its use comes with the link.
    private func importSheet(_ layout: CustomLayout) -> some View {
        LayoutDetailsSheet(
            name: $importName,
            use: .constant(layout.use),
            uses: [layout.use],
            previewRows: layout.rows(withGlobe: false),
            confirmTitle: lang.string(.commonOk),
        ) {
            var named = layout
            let trimmed = importName.trimmingCharacters(in: .whitespacesAndNewlines)
            named.name = trimmed.isEmpty ? lang.string(.layoutEditorTitleNew) : trimmed
            importSaveFailed = !SharedSettings.shared.importCustomLayout(named)
            importedLayout = nil
        }
        .environment(lang)
    }

    /// Reads a layout link from the pasteboard (the tap is the user action that allows it); text
    /// without a layout the keyboard can show is an import failure.
    private func importFromPasteboard() {
        guard let layout = UIPasteboard.general.string.flatMap(CustomLayoutLink.layout(from:)) else {
            showsImportError = true
            return
        }
        importName = layout.name
        importedLayout = layout
    }

    /// Below the cap, a new layout fits: the create card, Import Layout and Duplicate show.
    private var canAddLayout: Bool {
        customLayouts.count < UserLayoutStore.maxLayouts
    }

    private func select(_ choice: LayoutChoice) {
        withAnimation(.easeInOut(duration: 0.15)) {
            choice.apply(to: SharedSettings.shared)
        }
    }

    private func apply(_ layout: CustomLayout) {
        withAnimation(.easeInOut(duration: 0.15)) {
            SharedSettings.shared.applyCustomLayout(layout)
        }
    }

    private func reloadCustomLayouts() {
        customLayouts = SharedSettings.shared.loadCustomLayouts()
        shareLinks = Dictionary(uniqueKeysWithValues: customLayouts.compactMap { layout in
            CustomLayoutLink.url(for: layout).map { (layout.id, $0) }
        })
    }
}

// MARK: - Editor route

/// Navigation route for the layout editor: a new layout with the name and use the create sheet
/// chose, or an edit of a saved one.
enum LayoutEditorRoute: Hashable {
    case create(name: String, use: LayoutUse)
    case edit(CustomLayout)
}

// MARK: - Layout choice

/// One Layout-tab card: a layout plus, on the Tâi-lô / Pe̍h-ōe-jī shelves, the script it applies.
struct LayoutChoice: Hashable {
    struct Shelf {
        let titleKey: StringKey
        let choices: [LayoutChoice]
    }

    let layout: KeyboardLayoutType
    /// nil on the Universal / Phonetic Symbols shelves: the card writes the layout only.
    let script: LayoutScript?

    static let shelves: [Shelf] = {
        let universal = KeyboardLayoutType.romanizationLayouts.filter(\.sharesTableAcrossScripts)
        let perScript = KeyboardLayoutType.romanizationLayouts.filter { !$0.sharesTableAcrossScripts }
        return [
            Shelf(titleKey: .layoutCommonLayoutsSection, choices: universal.map { LayoutChoice(layout: $0, script: nil) }),
            Shelf(titleKey: .settingsTlMode, choices: perScript.map { LayoutChoice(layout: $0, script: .tl) }),
            Shelf(titleKey: .settingsPojMode, choices: perScript.map { LayoutChoice(layout: $0, script: .poj) }),
            Shelf(titleKey: .settingsTpsMode, choices: [LayoutChoice(layout: .tps, script: nil)]),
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
