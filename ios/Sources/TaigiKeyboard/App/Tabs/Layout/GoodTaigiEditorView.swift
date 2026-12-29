import SwiftUI

/// Custom GoodTaigi layout editor, worked like `LayoutEditorView`: the keyboard, the open key's flick
/// slots in the bubble below it, then the tray, all by taps. No key is open at first; a key
/// with two sets of slots has a chip for each, and one layer of a set shows at a time. Tap a key and a second one, then the swap button to swap them
/// (`GoodTaigiArrangement.canSwap`); the same for two slots; a slot and a tray key, then the swap button
/// to assign it; a slot or the emoji key, then the trash to empty or remove it. The keys that build
/// syllables and the function keys only move, so their slots are there to read. The undo button steps
/// back one edit at a time. Nothing is stored until Save; Back discards the draft. An edit's Save opens
/// `LayoutDetailsSheet` first.
struct GoodTaigiEditorView: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @Environment(\.dismiss) private var dismiss

    /// An edited draft and the key, bank and layer it was edited in, so undo shows what it changed.
    private struct Edit {
        let draft: GoodTaigiCustomLayout
        let key: Int?
        let bank: GoodTaigiSlotBank?
        let layer: Int
    }

    private static let layerTitles: [StringKey] = [.layoutGridFlick, .layoutGridHoldFlick]

    @State private var draft: GoodTaigiCustomLayout
    /// The open key, by its engine number; nil until one is tapped.
    @State private var key: Int?
    /// The key tapped before `key`, marked with it for the swap button.
    @State private var partnerKey: Int?
    /// The open key's bank; nil for a key that only moves, or none.
    @State private var bank: GoodTaigiSlotBank?
    @State private var layer = 0
    /// A slot of the bank, counted over its layers.
    @State private var selected: Int?
    /// The slot tapped before `selected`, marked with it for the swap button.
    @State private var partner: Int?
    /// The marked tray key, as a slot stores it.
    @State private var marked: String?
    /// The state before each edit, oldest first.
    @State private var history: [Edit] = []
    @State private var showsSaveSheet = false
    @State private var pendingName = ""
    @State private var pendingUse = LayoutUse.universal
    /// Set once the save sheet stored the draft, so closing the sheet also closes the editor.
    @State private var didSave = false
    private let switches = GoodTaigiSwitches()
    private let isEditing: Bool
    private let banks: [GoodTaigiSlotBank]

    init(_ layout: GoodTaigiCustomLayout, isEditing: Bool) {
        _draft = State(initialValue: layout)
        self.isEditing = isEditing
        // The tone wheel takes the place of the shortcut wheel.
        let hasToneRing = SharedSettings.sharedUserDefaults.bool(forKey: "gridToneRing")
        banks = GoodTaigiSlotBank.allCases.filter { $0 != .ring || !hasToneRing }
    }

    /// What the base chip, bubble, buttons and gaps (375) and a usable tray (120) need below the board. With less, the
    /// board scrolls with the tray: a small or landscape screen.
    private static let fixedHeaderMinHeight: CGFloat = 495

    var body: some View {
        GeometryReader { proxy in
            // As in `LayoutEditorView`, but measured down to the screen's edge.
            let boardWidth = max(0, min(
                proxy.size.width - 2 * AppStyle.horizontalPadding,
                (proxy.size.height + proxy.safeAreaInsets.bottom) * 0.5 * GalleryCardMetrics.previewAspectRatio,
            ))
            let scrollsWhole = proxy.size.height - boardWidth / GalleryCardMetrics.previewAspectRatio < Self.fixedHeaderMinHeight
            VStack(spacing: 16) {
                if !scrollsWhole {
                    editorHeader(boardWidth: boardWidth)
                }
                ScrollView {
                    VStack(spacing: 16) {
                        if scrollsWhole {
                            editorHeader(boardWidth: boardWidth)
                        }
                        tray
                            .padding(.horizontal, AppStyle.horizontalPadding)
                            .padding(.vertical, 8)
                    }
                }
            }
        }
        .padding(.top, 8)
        .background(Color(.systemGroupedBackground))
        .navigationTitle(draft.name)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button(lang.string(.commonSave)) {
                    if isEditing {
                        pendingName = draft.name
                        pendingUse = draft.use.goodTaigiUse(current: SharedSettings.shared.layoutScriptOwner.inputMode)
                        showsSaveSheet = true
                    } else if SharedSettings.shared.saveGoodTaigiLayout(draft) {
                        // A failed write (past the cap) keeps the editor open with the draft.
                        dismiss()
                    }
                }
            }
        }
        .sheet(isPresented: $showsSaveSheet, onDismiss: {
            if didSave {
                dismiss()
            }
        }) {
            LayoutDetailsSheet(
                name: $pendingName,
                use: $pendingUse,
                uses: LayoutUse.goodTaigi,
                confirmTitle: lang.string(.commonSave),
                onConfirm: commit,
            )
            .environment(lang)
        }
    }

    // MARK: - Sections

    /// The base chip, the keyboard, the open key's bubble and the buttons.
    private func editorHeader(boardWidth: CGFloat) -> some View {
        let labels = labels
        return VStack(spacing: 16) {
            // The one base; tapping it starts the board over, as in `LayoutEditorView`.
            LayoutEditorChips(items: [StringKey.layoutGoodTaigi], selected: .layoutGoodTaigi, titleKey: \.self) { _ in restart() }

            // Only what the next action works on is lit: the bubble's tail still names the key.
            GoodTaigiEditorBoard(arrangement: draft.keyArrangement, labels: labels, mode: mode, bank: bank, selected: selected == nil ? key : nil, partner: partnerKey, onTap: tapKey)
                .frame(width: boardWidth, height: boardWidth / GalleryCardMetrics.previewAspectRatio)
                .clipShape(RoundedRectangle(cornerRadius: AppStyle.previewCornerRadius))

            VStack(alignment: .leading, spacing: 8) {
                // A key without a bank keeps the chips' place, so the bubble has one height.
                LayoutEditorChips(
                    items: banks.filter { $0.key == (bank ?? .quick).key },
                    selected: bank ?? .quick,
                    titleKey: \.titleKey,
                    // Seen on the bubble, which is white in light mode.
                    unselectedFill: LayoutKeyGrid.boardColor,
                    edgePadding: 0,
                    onSelect: {
                        if $0 != bank {
                            show(key, $0)
                        }
                    },
                )
                .opacity(bank == nil ? 0 : 1)
                .disabled(bank == nil)
                .accessibilityHidden(bank == nil)
                // Its slots are fixed: a lock says so in the chips' place.
                .overlay(alignment: .leading) {
                    if shownKey != nil, bank == nil {
                        Image(systemName: "lock.fill")
                            .foregroundStyle(.secondary)
                            .accessibilityHidden(true)
                    }
                }
                layerPicker
                GoodTaigiSlotBoard(bank: bank, layer: layer, values: bank.map { $0 == .marks ? markLabels(draft[$0]) : draft[$0] } ?? shownKey.map { faceLabels(of: $0, in: labels) } ?? [], selected: selected, partner: partner, onTap: tap)
            }
            .calloutBubble { proxy in
                guard let shownKey else { return nil }
                let column = CGFloat(draft.keyArrangement.place(of: shownKey) % GoodTaigiKeys.columns) + 0.5
                return proxy.size.width / 2 + boardWidth * (column / CGFloat(GoodTaigiKeys.columns) - 0.5)
            }
            .padding(.horizontal, AppStyle.horizontalPadding)

            LayoutEditorActions(
                onSwap: canSwap ? swapMarked : nil,
                onUndo: history.isEmpty ? nil : undo,
                onRemove: canRemove ? removeSelected : nil,
            )
            .frame(width: boardWidth)
        }
    }

    /// The key the bubble is about: the open one, unless it is the place of the removed emoji key.
    private var shownKey: Int? {
        key == GoodTaigiKeys.emoji && !draft.keyArrangement.hasEmojiKey ? nil : key
    }

    /// The script the board pictures.
    private var mode: InputMode {
        draft.use.cardMode(current: SharedSettings.shared.layoutScriptOwner.inputMode)
    }

    private var fullWidth: Bool {
        mode == .tps || SharedSettings.shared.isFullWidthPunctuation
    }

    // Use the decoder’s width mapping without changing the saved slots.
    private func markLabels(_ values: [String]) -> [String] {
        let width = GoodTaigiSlotBank.layerSlots
        var request = switches.request(mode: mode, isFullWidth: fullWidth, layout: draft)
        return stride(from: 0, to: values.count, by: width).flatMap { start -> [String] in
            let row = Array(values.dropFirst(start).prefix(width))
            request.marks = row + Array(repeating: "", count: GoodTaigiSlotBank.marks.slotCount - row.count)
            guard let result = RustEngineBridge.goodTaigi(request) else { return row }
            return Array(faceLabels(of: GoodTaigiSlotBank.marks.key, in: result.labels).prefix(row.count))
        }
    }

    /// Every key's labels as the draft makes them.
    private var labels: [String] {
        var request = switches.request(mode: mode, isFullWidth: fullWidth, layout: draft)
        // The tone key shows the bank being edited.
        request.tones = draft[bank == .stoppedTones ? .stoppedTones : .openTones]
        return RustEngineBridge.goodTaigi(request)?.labels ?? []
    }

    private func faceLabels(of key: Int, in labels: [String]) -> [String] {
        Array(labels.dropFirst(key * GoodTaigiSlotBank.layerSlots).prefix(GoodTaigiSlotBank.layerSlots))
    }

    /// The layers by the gesture that reaches them. The shortcut wheel has the first alone, and a key
    /// that only moves none to pick, so the control stays in place, disabled.
    private var layerPicker: some View {
        Picker(selection: Binding(get: { layer }, set: { show(key, bank, layer: $0) })) {
            ForEach(Self.layerTitles.indices, id: \.self) { Text(lang.string(Self.layerTitles[$0])).tag($0) }
        } label: {
            EmptyView()
        }
        .pickerStyle(.segmented)
        .disabled((bank?.layers ?? 1) == 1)
    }

    private var tray: some View {
        VStack(spacing: 28) {
            if !draft.keyArrangement.hasEmojiKey {
                LayoutTrayGrid {
                    LayoutTrayButton(action: restoreEmojiKey) {
                        Image(latinSystemName: "face.smiling")
                    }
                    .accessibilityLabel(LayoutKeyGrid.accessibilityName(of: .emoji))
                }
            }
            if let bank {
                bankTray(bank)
            }
        }
    }

    /// What the slots of `bank` take.
    private func bankTray(_ bank: GoodTaigiSlotBank) -> some View {
        VStack(spacing: 28) {
            if bank.isTone {
                LayoutTraySection(title: lang.string(.layoutTrayTones)) {
                    LayoutTrayGrid {
                        ForEach(GoodTaigiSlotBank.toneCodes, id: \.self) { spareButton($0, $0) }
                    }
                }
            }
            if bank == .marks {
                LayoutTraySection(title: lang.string(.layoutGridMarks)) {
                    LayoutTrayGrid {
                        let marks = GoodTaigiSlotBank.punctuation
                        let display = markLabels(marks)
                        ForEach(marks.indices, id: \.self) { spareButton(marks[$0], display[$0]) }
                    }
                }
            }
            if bank == .quick || bank.isTone {
                LayoutTraySection(title: lang.string(.layoutGridQuick)) {
                    LayoutTrayGrid(minimumWidth: 88) {
                        ForEach(GoodTaigiSlotBank.commands, id: \.self) { command in
                            spareButton(bank.isTone ? GoodTaigiSlotBank.shortcutPrefix + command : command, command)
                        }
                    }
                }
            }
        }
    }

    private func spareButton(_ spare: String, _ label: String) -> some View {
        LayoutTrayButton(isSelected: spare == marked, action: { mark(spare) }) {
            Text(verbatim: label)
                .lineLimit(1)
                // A pair of full-width marks is wider than the 44 pt cell less a full inset.
                .minimumScaleFactor(0.7)
                .padding(.horizontal, 4)
        }
    }

    // MARK: - Editing

    /// Opens `key` on its first bank. A tap never edits: a key that can swap with the open one marks the
    /// pair for the swap button, and a tap after a pair starts over. Tapping the open key closes it.
    private func tapKey(_ key: Int) {
        let previous = self.key
        let isPairing = partnerKey == nil && previous.map { GoodTaigiArrangement.canSwap($0, key) } == true
        if partnerKey == nil, previous == key {
            closeKey()
        } else {
            show(key, banks.first { $0.key == key })
        }
        partnerKey = isPairing ? previous : nil
    }

    private func closeKey() {
        show(nil, nil)
    }

    private func show(_ key: Int?, _ bank: GoodTaigiSlotBank?, layer: Int = 0) {
        self.key = key
        self.bank = bank
        self.layer = layer
        clearMarks()
    }

    private func clearMarks() {
        partnerKey = nil
        selected = nil
        partner = nil
        marked = nil
    }

    /// A tap never edits. A second slot with other contents marks the pair for the swap button, and a tap after a pair
    /// starts over; with a tray key marked it only moves the selection.
    private func tap(_ slot: Int) {
        partnerKey = nil
        let isPairing = partner == nil && marked == nil && value(at: selected) != nil && value(at: selected) != value(at: slot)
        let isDeselecting = partner == nil && selected == slot
        partner = isPairing ? selected : nil
        selected = isDeselecting ? nil : slot
    }

    /// Marks `spare` for the swap button, clearing any pair; tapping the marked spare clears it.
    private func mark(_ spare: String) {
        partnerKey = nil
        partner = nil
        marked = spare == marked ? nil : spare
    }

    private var canSwap: Bool {
        partnerKey != nil || selected != nil && (partner != nil || marked != nil && marked != value(at: selected))
    }

    /// What slot `slot` of the open bank holds.
    private func value(at slot: Int?) -> String? {
        guard let bank, let slot else { return nil }
        return draft[bank][slot]
    }

    private var canRemove: Bool {
        guard partnerKey == nil else { return false }
        if let bank, let selected {
            return partner == nil && !draft[bank][selected].isEmpty
        }
        return key == GoodTaigiKeys.emoji && draft.keyArrangement.hasEmojiKey
    }

    /// Swaps the marked keys, else assigns the marked spare to the selected slot, else swaps the marked slots.
    private func swapMarked() {
        if let partnerKey, let key {
            edit { $0.keyArrangement.swap(partnerKey, key) }
            closeKey()
            return
        }
        guard let bank, let selected else { return }
        if let marked {
            fill(selected, of: bank, with: marked)
        } else if let partner {
            edit { $0[bank].swapAt(partner, selected) }
        }
    }

    private func removeSelected() {
        guard let bank, let selected else {
            edit { $0.keyArrangement.hasEmojiKey = false }
            closeKey()
            return
        }
        fill(selected, of: bank, with: "")
    }

    /// The slot stays selected, for another try.
    private func fill(_ slot: Int, of bank: GoodTaigiSlotBank, with value: String) {
        edit { $0[bank][slot] = value }
        selected = slot
    }

    private func restoreEmojiKey() {
        edit { $0.keyArrangement.hasEmojiKey = true }
        closeKey()
    }

    /// Every key and slot back as built in; the name and use stay (`CustomLayout.reset(to:)`).
    private func restart() {
        edit { draft in
            for bank in GoodTaigiSlotBank.allCases {
                draft[bank] = bank.defaults
            }
            draft.keyArrangement = .standard
        }
        closeKey()
    }

    private func edit(_ change: (inout GoodTaigiCustomLayout) -> Void) {
        var next = draft
        change(&next)
        if next != draft {
            history.append(Edit(draft: draft, key: key, bank: bank, layer: layer))
            withAnimation(.snappy(duration: 0.2)) {
                draft = next
            }
        }
        clearMarks()
    }

    private func undo() {
        guard let previous = history.popLast() else { return }
        withAnimation(.snappy(duration: 0.2)) {
            draft = previous.draft
        }
        show(previous.key, previous.bank, layer: previous.layer)
    }

    /// Names the draft from the sheet (blank → "New Layout") and sets its use, saves it,
    /// then closes the sheet and the editor. A failed write keeps the sheet open with the draft intact.
    private func commit() {
        let trimmed = pendingName.trimmingCharacters(in: .whitespacesAndNewlines)
        var layout = draft
        layout.name = trimmed.isEmpty ? lang.string(.layoutEditorTitleNew) : trimmed
        layout.use = pendingUse
        if SharedSettings.shared.saveGoodTaigiLayout(layout) {
            didSave = true
            showsSaveSheet = false
        }
    }
}
