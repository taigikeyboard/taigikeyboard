import SwiftUI

/// Custom GoodTaigi layout editor, worked like `LayoutEditorView`: a chip per flick-slot bank, the
/// bank's slots, then the tray, all by taps. Tap a slot and a second one, then the swap button to swap
/// them; a slot and a tray key, then the swap button to assign it; a slot, then the trash to empty
/// it. The undo button steps back one edit at a time. Nothing is stored until Save; Back discards
/// the draft. An edit's Save opens `LayoutDetailsSheet` first.
struct GoodTaigiEditorView: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @Environment(\.dismiss) private var dismiss

    /// A tray key. The typed-text ones follow the text field, so they mark a place, not a value.
    private enum Spare: Hashable {
        case value(String)
        case text
        /// Tone banks only: the text typed as a shortcut.
        case shortcut
    }

    /// An edited draft and the bank it was edited in, so undo shows what it changed.
    private struct Edit {
        let draft: GoodTaigiCustomLayout
        let bank: GoodTaigiSlotBank
    }

    private static let marks = "-!?,.、：；…—「」『』（）《》〈〉～".map(String.init)
    private static let toneCodes = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "--", "␣"]
    private static let commands = ["斷候選", "↻"]
    private static let maxTextLength = 32

    @State private var draft: GoodTaigiCustomLayout
    @State private var bank = GoodTaigiSlotBank.quick
    @State private var selected: Int?
    /// The slot tapped before `selected`, marked with it for the swap button.
    @State private var partner: Int?
    @State private var marked: Spare?
    @State private var input = ""
    /// The state before each edit, oldest first.
    @State private var history: [Edit] = []
    @State private var showsSaveSheet = false
    @State private var pendingName = ""
    @State private var pendingUse = LayoutUse.universal
    /// Set once the save sheet stored the draft, so closing the sheet also closes the editor.
    @State private var didSave = false
    private let isEditing: Bool
    private let banks: [GoodTaigiSlotBank]

    init(_ layout: GoodTaigiCustomLayout, isEditing: Bool) {
        _draft = State(initialValue: layout)
        self.isEditing = isEditing
        // The tone wheel takes the place of the shortcut wheel.
        let hasToneRing = SharedSettings.sharedUserDefaults.bool(forKey: "gridToneRing")
        banks = GoodTaigiSlotBank.allCases.filter { $0 != .ring || !hasToneRing }
    }

    var body: some View {
        // One scroll, so the field stays in view above the keyboard.
        ScrollView {
            VStack(spacing: 16) {
                LayoutEditorChips(items: banks, selected: bank, titleKey: \.titleKey, onSelect: show)

                VStack(spacing: 16) {
                    VStack(alignment: .leading, spacing: 6) {
                        GoodTaigiSlotBoard(bank: bank, values: draft[bank], selected: selected, partner: partner, onTap: tap)
                        if bank.layers > 1 {
                            Text(lang.string(.layoutGridBank))
                                .font(.footnote)
                                .foregroundStyle(.secondary)
                        }
                    }

                    LayoutEditorActions(
                        onSwap: canSwap ? swapMarked : nil,
                        onUndo: history.isEmpty ? nil : undo,
                        onRemove: canRemove ? removeSelected : nil,
                    )

                    tray
                        .padding(.vertical, 8)
                }
                .padding(.horizontal, AppStyle.horizontalPadding)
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
                        pendingUse = draft.use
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
                confirmTitle: lang.string(.commonSave),
                onConfirm: commit,
            )
            .environment(lang)
        }
    }

    // MARK: - Tray

    private var tray: some View {
        VStack(spacing: 28) {
            if bank.isTone {
                LayoutTraySection(title: lang.string(.layoutTrayTones)) {
                    LayoutTrayGrid {
                        ForEach(Self.toneCodes, id: \.self) { spareButton(.value($0), $0) }
                    }
                }
            }
            if bank == .marks {
                LayoutTraySection(title: lang.string(.layoutGridMarks)) {
                    LayoutTrayGrid {
                        ForEach(Self.marks, id: \.self) { spareButton(.value($0), $0) }
                    }
                }
            } else {
                textSection
            }
            if bank == .quick || bank.isTone {
                LayoutTraySection(title: lang.string(.layoutGridQuick)) {
                    LayoutTrayGrid(minimumWidth: 88) {
                        if bank.isTone {
                            spareButton(.shortcut, text)
                        }
                        ForEach(Self.commands, id: \.self) { command in
                            spareButton(.value(bank.isTone ? GoodTaigiSlotBank.shortcutPrefix + command : command), command)
                        }
                    }
                }
            }
            LayoutTraySection(title: lang.string(.layoutGridReset)) {
                LayoutTrayGrid(minimumWidth: 88) {
                    if bank.layers > 1 {
                        ForEach(0 ..< bank.layers, id: \.self) { layer in
                            LayoutTrayButton(action: { reset(layer: layer) }) { Text(verbatim: "↺ \(layer + 1)") }
                        }
                    }
                    LayoutTrayButton(action: { edit { $0[bank] = bank.defaults } }) { Text(verbatim: "↺") }
                }
            }
        }
    }

    /// The text field, then the tray key that carries what it holds.
    private var textSection: some View {
        LayoutTraySection(title: lang.string(.layoutGridCustom)) {
            VStack(spacing: 8) {
                TextField(lang.string(.layoutGridCustom), text: $input)
                    .font(AppStyle.bodyFont)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .padding(.horizontal, 12)
                    .frame(minHeight: 44)
                    .background(Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 8))
                    .onChange(of: input) {
                        // Typing readies the text for the swap button; a marked shortcut stays one.
                        partner = nil
                        if text.isEmpty {
                            marked = nil
                        } else if marked != .shortcut {
                            marked = .text
                        }
                    }
                spareButton(.text, text)
            }
        }
    }

    /// What the field holds, as a slot stores it.
    private var text: String {
        String(input.filter { $0 >= " " }.prefix(Self.maxTextLength))
    }

    private func spareButton(_ spare: Spare, _ label: String) -> some View {
        let isEmpty = label.isEmpty
        return LayoutTrayButton(isSelected: spare == marked, action: { mark(spare) }) {
            Text(verbatim: label)
                .lineLimit(1)
                .padding(.horizontal, 8)
        }
        .disabled(isEmpty)
        .opacity(isEmpty ? 0.3 : 1)
    }

    // MARK: - Editing

    private func show(_ bank: GoodTaigiSlotBank) {
        self.bank = bank
        clearMarks()
    }

    private func clearMarks() {
        selected = nil
        partner = nil
        marked = nil
    }

    /// A tap never edits. A second slot marks the pair for the swap button, and a tap after a pair
    /// starts over; with a tray key marked it only moves the selection.
    private func tap(_ slot: Int) {
        let isPairing = partner == nil && marked == nil && selected != nil && selected != slot
        let isDeselecting = partner == nil && selected == slot
        partner = isPairing ? selected : nil
        selected = isDeselecting ? nil : slot
    }

    /// Marks `spare` for the swap button, clearing any pair; tapping the marked spare clears it.
    private func mark(_ spare: Spare) {
        partner = nil
        marked = spare == marked ? nil : spare
    }

    private var canSwap: Bool {
        selected != nil && (partner != nil || marked != nil)
    }

    private var canRemove: Bool {
        selected.map { partner == nil && !draft[bank][$0].isEmpty } ?? false
    }

    /// Assigns the marked spare to the selected slot, else swaps the marked pair.
    private func swapMarked() {
        guard let selected else { return }
        if let marked {
            let value = switch marked {
            case let .value(value): value
            case .text: (bank.isTone ? GoodTaigiSlotBank.textPrefix : "") + text
            case .shortcut: GoodTaigiSlotBank.shortcutPrefix + text
            }
            edit { $0[bank][selected] = value }
        } else if let partner {
            edit { $0[bank].swapAt(partner, selected) }
        }
    }

    private func removeSelected() {
        guard let selected else { return }
        edit { $0[bank][selected] = "" }
    }

    private func reset(layer: Int) {
        let slots = layer * GoodTaigiSlotBank.layerSlots ..< (layer + 1) * GoodTaigiSlotBank.layerSlots
        edit { $0[bank].replaceSubrange(slots, with: bank.defaults[slots]) }
    }

    private func edit(_ change: (inout GoodTaigiCustomLayout) -> Void) {
        var next = draft
        change(&next)
        if next != draft {
            history.append(Edit(draft: draft, bank: bank))
            draft = next
        }
        clearMarks()
    }

    private func undo() {
        guard let previous = history.popLast() else { return }
        draft = previous.draft
        show(previous.bank)
    }

    /// Names the draft from the sheet (blank → "New Layout") and sets its use, saves and applies it,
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
