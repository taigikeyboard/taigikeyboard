// Manage Fonts: which typefaces the candidate window sets Hanji and romanization in — bundled, added by the user, or installed on this Mac.

import SwiftUI
import UniformTypeIdentifiers

/// One row of the typeface list: a bundled face, one the user added, or a
/// family the OS has installed.
///
/// The three kinds are rows of ONE list on purpose. The list's selection is
/// the typeface the chosen script draws in, whichever kind it is — so there
/// is one selection with one meaning, which is what a picker in Appearance beside a
/// table here could not have had (the picker's selection and the table's would
/// have been two highlights meaning different things).
private struct FontRow: Identifiable {
    /// What selecting this row stores.
    let stored: StoredFontSelection
    let title: String
    /// Only a typeface the user added can leave the list; `−` is disabled on
    /// the bundled five and on the installed families, which are the OS's to
    /// remove.
    let customFont: CustomFont?

    var id: String {
        "\(stored.fontType).\(stored.customFontFile)\(stored.installedFontFamily)"
    }
}

/// Which script the typeface table is choosing for. Hanji's is the selection
/// every install had before the two were split (`fontType` and its three
/// companions); romanization's has its own four keys and, until one is
/// picked, draws in Hanji's (`SettingsStore.Keys.romanFontType`).
enum FontTarget: CaseIterable {
    case hanji
    case roman

    var labelKey: StringKey {
        switch self {
        case .hanji: .desktopHanjiFont
        case .roman: .desktopRomanFont
        }
    }
}

/// The typeface pane: the whole roster in one table, a search field above it,
/// `+` / `−` under it, and above them which script the table chooses for —
/// Linux's two family rows (`linux-roadmap.md` § L4), as a switch over the one
/// table rather than two pop-ups, for the reason the table exists.
///
/// A table whose selection is the live typeface, rather than a pop-up menu:
/// this list grows and shrinks with what the user installs, and System Settings
/// states such a list the same way — Sound's output devices, Displays' displays,
/// where selecting a row is what makes it the one in use.
///
/// The list's SHAPE is Custom Dictionary's (`CustomDictionaryPage.entryTable`): a search
/// field, an inset table with no striping, one page of rows at a time, and the
/// `+` / `−` pair under it with the pager at its trailing end. The search field
/// and the pager are what make a few hundred installed families usable in one
/// table (USER 2026-09-11) — the alternative, a sub-page or a sheet for them,
/// is the popup this pane's shape was chosen to avoid.
///
/// No Reset to Defaults row (USER 2026-09-08): every other pane's reset restores rows the
/// user cannot otherwise put back one by one, while this list's default is a row
/// in it — System, first in the table, one click away.
struct FontManagementPage: View {
    @Environment(DisplayLanguageStore.self) private var language

    @AppStorage(SettingsStore.Keys.fontType.name)
    private var fontTypeRawValue = SettingsStore.Keys.fontType.defaultValue.rawValue

    @AppStorage(SettingsStore.Keys.customFontFile.name)
    private var customFontFile = SettingsStore.Keys.customFontFile.defaultValue

    @AppStorage(SettingsStore.Keys.installedFontFamily.name)
    private var installedFontFamily = SettingsStore.Keys.installedFontFamily.defaultValue

    @AppStorage(SettingsStore.Keys.installedFontFace.name)
    private var installedFontFace = SettingsStore.Keys.installedFontFace.defaultValue

    /// The romanization's four keys, optional: absent is "none picked", and
    /// writing nil removes the key rather than storing an empty string, as
    /// `SettingsStore.setStoredRomanFontSelection(nil)` does.
    @AppStorage(SettingsStore.Keys.romanFontType.name)
    private var romanFontType: String?

    @AppStorage(SettingsStore.Keys.romanCustomFontFile.name)
    private var romanCustomFontFile: String?

    @AppStorage(SettingsStore.Keys.romanInstalledFontFamily.name)
    private var romanInstalledFontFamily: String?

    @AppStorage(SettingsStore.Keys.romanInstalledFontFace.name)
    private var romanInstalledFontFace: String?

    @State private var target: FontTarget

    /// `target` opens the switch on that side — Hanji, as the window opens it,
    /// unless a test lays out the other.
    init(target: FontTarget) {
        _target = State(initialValue: target)
    }

    init() {
        self.init(target: .hanji)
    }

    @State private var customFonts: [CustomFont] = []
    @State private var installedFamilies: [String] = []
    /// The weights of the stored installed family, and the style it draws in
    /// with none picked — read for that family only (`reloadFaces`).
    @State private var faces: [RegisteredFace.Face] = []
    @State private var defaultFaceStyle: String?
    @State private var filter = ""
    /// Which page of the filtered rows is on screen, zero-based. Clamped when
    /// read: the rows under it change with the filter and with what the OS
    /// has, and a page past the end shows the last one rather than nothing.
    @State private var page = 0
    @State private var message: UserDataPageMessage?

    /// How many rows one page holds — the table's height, exactly, as Custom Dictionary
    /// does it (`UserDataListMetrics.pageSize`): a page that fits the
    /// table never needs a scroller of its own, which a `Table` inside a
    /// `Form` cannot have (`UserDataListPager`). The installed families make
    /// this list a few hundred rows; the search field finds one, the pager
    /// reaches every one.
    private static let pageSize = 10

    var body: some View {
        // Resolved once per render: the list is a few hundred rows and the
        // search field re-renders on every keystroke, so the controls, the
        // table and the binding below all read these locals.
        let rows = rows
        let matchingRows = filter.isEmpty ? rows : rows.filter { $0.title.localizedStandardContains(filter) }
        let pageCount = max(1, (matchingRows.count + Self.pageSize - 1) / Self.pageSize)
        let currentPage = min(page, pageCount - 1)
        let visibleRows = Array(matchingRows.dropFirst(currentPage * Self.pageSize).prefix(Self.pageSize))
        // One row per family: the stored family's row at whichever weight.
        let selectedRow = rows.first { $0.stored.isSameTypeface(as: stored) }
        let visibleSelectedRow = visibleRows.contains { $0.id == selectedRow?.id } ? selectedRow : nil
        Form {
            Section {
                Picker(selection: $target) {
                    ForEach(FontTarget.allCases, id: \.self) { target in
                        Text(language.string(target.labelKey)).tag(target)
                    }
                } label: {
                    EmptyView()
                }
                .pickerStyle(.segmented)
                .labelsHidden()
                // The way back to drawing in the Hanji typeface: on clears the
                // romanization's keys, off gives it the Hanji typeface as its
                // own to change from. Picking a row turns it off, since that
                // stores a typeface of its own.
                if target == .roman {
                    Toggle(isOn: Binding(
                        get: { romanStored == nil },
                        set: { romanStored = $0 ? nil : hanjiStored },
                    )) {
                        SettingsRowLabel(titleKey: .desktopRomanFontSameAsHanji)
                    }
                }
                if selectedRow == nil {
                    // The file or family the preference names is gone or will
                    // not activate. Said rather than silently corrected: the
                    // preference is kept (`SettingsStore.candidateFontSelection`),
                    // and an external volume, a restore or a reinstall may bring
                    // it back.
                    Text(language.string(.desktopCustomFontMissing))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                }
                UserDataFilterField(text: $filter)
                fontTable(rows: visibleRows, selectedID: visibleSelectedRow?.id)
                UserDataListControls(
                    add: (.desktopCustomFontAdd, add),
                    // The VISIBLE selected row: a custom typeface the search
                    // has hidden must not be deletable by a button beside a
                    // table that shows no selection.
                    isRemoveEnabled: visibleSelectedRow?.customFont != nil,
                    onRemove: {
                        if let font = visibleSelectedRow?.customFont {
                            remove(font)
                        }
                    },
                ) {
                    UserDataListPager(
                        page: currentPage,
                        pageCount: pageCount,
                        onBackward: { page = currentPage - 1 },
                        onForward: { page = currentPage + 1 },
                    )
                }
            }
            if case let .installedFamily(family, face) = stored, faces.count > 1 {
                Section {
                    weightPicker(family: family, face: face)
                }
            }
        }
        .formStyle(.grouped)
        // A new search starts from its first page; the old page number was
        // about rows that may no longer match.
        .onChange(of: filter) { page = 0 }
        .onChange(of: installedFontFamily) { reloadFaces() }
        .onChange(of: romanInstalledFontFamily) { reloadFaces() }
        .onChange(of: romanFontType) { reloadFaces() }
        .onChange(of: target) { reloadFaces() }
        .onAppear(perform: reload)
        .onReceive(FontRegistryObserver.registrationListMoved) { reload() }
        .userDataPageChrome(activity: .idle, message: $message)
    }

    /// The table's selection IS the setting. A `Table`'s selection is optional
    /// (it can be cleared); this pane's is not, because a typeface is always in
    /// use. A cleared selection is therefore ignored rather than written —
    /// including the one the search field clears by hiding the selected row,
    /// which is why the table is handed the VISIBLE selection while the
    /// setting itself stays put.
    private func fontTable(rows: [FontRow], selectedID: FontRow.ID?) -> some View {
        Table(rows, selection: Binding(
            get: { selectedID },
            set: { newValue in
                if let row = rows.first(where: { $0.id == newValue }) {
                    select(row)
                }
            },
        )) {
            TableColumn(language.string(.themeCustomFont)) { row in
                Text(row.title)
            }
        }
        .tableStyle(.inset)
        // Every row the same colour, as on the Custom Dictionary table: settings
        // content, not a spreadsheet.
        .alternatingRowBackgrounds(.disabled)
        .frame(height: UserDataListMetrics.tableHeight(rows: Self.pageSize))
        .contextMenu(forSelectionType: FontRow.ID.self) { ids in
            if let font = rows.first(where: { $0.id == ids.first })?.customFont {
                Button(language.string(.commonDelete), role: .destructive) { remove(font) }
            }
        }
    }

    /// Which weight of the selected installed family the candidate window is
    /// set in — a second choice beside the table's one row per family, shown
    /// only while that family has more than one (Discord report 2026-09-28).
    ///
    /// Shows the stored weight, or — with none picked, or one the family no
    /// longer has — the face the candidate window then draws, so the pop-up
    /// never claims a weight that is not on screen; blank when that face is
    /// not one it offers. Setting the shown weight again writes nothing, so a
    /// "" preference is not turned into an explicit one by the pop-up itself.
    private func weightPicker(family: String, face: String) -> some View {
        let styles = faces.map(\.style)
        let shown = styles.contains(face) ? face : defaultFaceStyle.flatMap { styles.contains($0) ? $0 : nil }
        return Picker(language.string(.desktopFontWeight), selection: Binding(
            get: { shown },
            set: { newValue in
                guard let newValue, newValue != shown else { return }
                stored = .installedFamily(family, face: newValue)
            },
        )) {
            // The names the font declares — its own words, not translated.
            ForEach(styles, id: \.self) { style in
                Text(style).tag(Optional(style))
            }
        }
    }

    /// The bundled roster first, in the order the four platforms share, then
    /// what the user added, then what the OS has — a list that reads as "what
    /// ships", "what I added" and "what my Mac has", rather than one sorted
    /// order hiding the difference.
    private var rows: [FontRow] {
        CandidateFontChoice.allCases.map {
            FontRow(stored: .builtIn($0), title: language.string($0.labelKey), customFont: nil)
        }
            + customFonts.map {
                // The font's own name, which is text out of a file the user
                // chose — shown, never trusted.
                FontRow(stored: .customFile($0.fileName), title: $0.displayName, customFont: $0)
            }
            + installedFamilies.map {
                FontRow(stored: .installedFamily($0), title: $0, customFont: nil)
            }
    }

    /// The Hanji typeface's four stored keys, read and written as one
    /// (`StoredFontSelection`), so a row can never leave `fontType` naming a
    /// custom or installed typeface with nothing beside it.
    private var hanjiStored: StoredFontSelection {
        get {
            StoredFontSelection(
                fontType: fontTypeRawValue, customFontFile: customFontFile,
                installedFontFamily: installedFontFamily, installedFontFace: installedFontFace,
            )
        }
        nonmutating set {
            fontTypeRawValue = newValue.fontType
            customFontFile = newValue.customFontFile
            installedFontFamily = newValue.installedFontFamily
            installedFontFace = newValue.installedFontFace
        }
    }

    /// The romanization typeface's four keys the same way, or nil while none
    /// was picked (`SettingsStore.storedRomanFontSelection`).
    private var romanStored: StoredFontSelection? {
        get {
            .roman(
                fontType: romanFontType, customFontFile: romanCustomFontFile,
                installedFontFamily: romanInstalledFontFamily, installedFontFace: romanInstalledFontFace,
            )
        }
        nonmutating set {
            romanFontType = newValue?.fontType
            romanCustomFontFile = newValue?.customFontFile
            romanInstalledFontFamily = newValue?.installedFontFamily
            romanInstalledFontFace = newValue?.installedFontFace
        }
    }

    /// The selection the table shows and sets: the target script's. A
    /// romanization with none picked shows Hanji's, which is the one it
    /// draws in; picking a row gives it its own.
    private var stored: StoredFontSelection {
        get {
            switch target {
            case .hanji: hanjiStored
            case .roman: romanStored ?? hanjiStored
            }
        }
        nonmutating set {
            switch target {
            case .hanji: hanjiStored = newValue
            case .roman: romanStored = newValue
            }
        }
    }

    private func select(_ row: FontRow) {
        stored = row.stored
        // Selecting is what activates: the candidate window reads the
        // selection on every show and registers nothing itself
        // (`SettingsStore.candidateFontSelection`).
        if let font = row.customFont {
            CustomFontLibrary.shared.activate(fileName: font.fileName)
        }
    }

    /// Asks for a font file, takes it in, and selects it.
    ///
    /// Selecting it is the point of adding it: a user who just chose a typeface
    /// wants to see it, and the alternative — finding the row they just created
    /// and clicking it — is a second step for nothing.
    private func add() {
        Task {
            await UserDataFilePanels.withSettingsWindow { window in
                guard let url = await UserDataFilePanels.chooseFileToOpen(
                    contentTypes: [.font],
                    in: window,
                ) else { return }
                do {
                    let font = try CustomFontLibrary.shared.addFont(from: url)
                    reload()
                    show(FontRow(stored: .customFile(font.fileName), title: font.displayName, customFont: font))
                } catch let CustomFontLibrary.ImportFailure.nameAlreadyResolves(postScriptName) {
                    // The face is already on this Mac — installed, or bundled.
                    // The user asked to type in it, not to own a copy of it, so
                    // the row that already draws it is selected (USER
                    // 2026-09-11: "show a notice and jump to that typeface"). The file
                    // name they gave it is irrelevant: the face is known by
                    // the name inside the file.
                    reload()
                    if let row = rowDrawing(postScriptName) {
                        show(row)
                        message = .done(.desktopCustomFontAlreadyInstalled)
                    } else {
                        message = .failure(.commonImportFailed, CustomFontLibrary.ImportFailure.nameAlreadyResolves(postScriptName))
                    }
                } catch {
                    message = .failure(.commonImportFailed, error)
                    reload()
                }
            }
        }
    }

    /// Selects `row` and turns to its page with the search cleared: a row
    /// the user just added or was sent to lands after the bundled five and
    /// the other imports, which may be past the first page, and a search
    /// would hide it.
    private func show(_ row: FontRow) {
        select(row)
        filter = ""
        if let index = rows.firstIndex(where: { $0.id == row.id }) {
            page = index / Self.pageSize
        }
    }

    /// The row that already draws the face named `postScriptName`: the bundled
    /// row carrying that name, the import that carries it, or the installed
    /// row of its family.
    private func rowDrawing(_ postScriptName: String) -> FontRow? {
        let rows = rows
        if let bundled = CandidateFontChoice.allCases.first(where: { $0.postScriptName == postScriptName }) {
            return rows.first { $0.stored == .builtIn(bundled) }
        }
        if let imported = customFonts.first(where: { $0.postScriptName == postScriptName }) {
            return rows.first { $0.stored == .customFile(imported.fileName) }
        }
        guard let family = RegisteredFace.font(.postScript(postScriptName), ofSize: 12)?.familyName else { return nil }
        return rows.first { $0.stored == .installedFamily(family) }
    }

    /// Takes `font` out of the library.
    ///
    /// In this order, and the order is the whole of it: the selection moves off
    /// the typeface first, then every panel built in it is dropped, and only
    /// then is the font unregistered and its file deleted. A panel built in a
    /// face is a use of it, and Core Text refuses to unregister a font that is
    /// in use — which would otherwise leave this process drawing from a deleted
    /// file. Only the panels drawn in THIS face: dropping the others would
    /// rebuild a window's worth of cells to delete a typeface they were never
    /// set in.
    private func remove(_ font: CustomFont) {
        if hanjiStored == .customFile(font.fileName) {
            hanjiStored = .builtIn(.system)
        }
        // A romanization set in the removed face goes back to drawing in
        // Hanji's, which is what it did before it had one of its own.
        if romanStored == .customFile(font.fileName) {
            romanStored = nil
        }
        for panel in CandidatePanel.allInstances {
            panel.releaseCachedPanels(drawing: font)
        }
        do {
            try CustomFontLibrary.shared.remove(font)
        } catch {
            message = .failure(.desktopCustomFontRemoveFailed, error)
        }
        reload()
    }

    /// Re-reads the library and the OS's families.
    ///
    /// Forced rather than asked: the scan is invalidated by whoever changed the
    /// directory, but the user may have been in Finder — or Font Book — since
    /// this pane was last on screen. The families this process registered
    /// itself are left out of the installed list — they are rows already.
    private func reload() {
        CustomFontLibrary.shared.invalidateCache()
        customFonts = CustomFontLibrary.shared.installedFonts()
        installedFamilies = RegisteredFace.installedFamilies(
            excluding: Self.bundledFamilies.union(CustomFontLibrary.shared.registeredFamilies()),
        )
        reloadFaces()
    }

    /// Re-reads the weights of the stored family when it is an installed one
    /// — on appear, on every registration change (a weight installed or
    /// removed in Font Book), and when another family is picked.
    private func reloadFaces() {
        guard case let .installedFamily(family, _) = stored else {
            faces = []
            defaultFaceStyle = nil
            return
        }
        faces = RegisteredFace.faces(ofFamily: family)
        defaultFaceStyle = RegisteredFace.defaultStyle(ofFamily: family)
    }

    /// The families of the bundled roster — registered at launch and never
    /// withdrawn, so resolved once. Left out of the installed list for the same
    /// reason the library's own registrations are (`CustomFontLibrary
    /// .registeredFamilies`).
    private static let bundledFamilies: Set<String> = Set(
        CandidateFontChoice.allCases
            .compactMap(\.postScriptName)
            .compactMap { RegisteredFace.font(.postScript($0), ofSize: 12)?.familyName },
    )
}
