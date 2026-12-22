import SwiftUI

/// GoodTaigi settings: display and typing switches, then one sub-page per editable set of flick slots.
struct GoodTaigiOptions: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @AppStorage("gridDigits", store: SharedSettings.sharedUserDefaults) private var digits = false
    @AppStorage("gridWheel", store: SharedSettings.sharedUserDefaults) private var wheel = true
    @AppStorage("gridToneRing", store: SharedSettings.sharedUserDefaults) private var toneRing = false
    @AppStorage("gridPojDot", store: SharedSettings.sharedUserDefaults) private var dot = false
    @AppStorage("gridHints", store: SharedSettings.sharedUserDefaults) private var hints = true
    @AppStorage("gridDialect", store: SharedSettings.sharedUserDefaults) private var dialect = false
    @AppStorage("gridLetters", store: SharedSettings.sharedUserDefaults) private var letters = false
    @AppStorage("gridConvert", store: SharedSettings.sharedUserDefaults) private var convert = true
    @AppStorage("gridTriples", store: SharedSettings.sharedUserDefaults) private var triples = true
    @AppStorage("gridTriangle", store: SharedSettings.sharedUserDefaults) private var triangle = false
    @AppStorage("gridNg", store: SharedSettings.sharedUserDefaults) private var directNg = false

    var body: some View {
        Form {
            Section {
                Toggle(lang.string(.layoutGridHints), isOn: $hints)
                Toggle(lang.string(.layoutGridWheel), isOn: $wheel)
                Toggle(lang.string(.layoutGridDigits), isOn: $digits)
                Toggle(lang.string(.layoutGridLetters), isOn: $letters)
                Toggle(lang.string(.layoutGridToneRing), isOn: $toneRing)
            } header: {
                Text(lang.string(.settingsKeyboardSectionTitle)).font(AppStyle.sectionHeaderFont)
            }

            Section {
                Toggle(lang.string(.layoutGridDialect), isOn: $dialect)
                Toggle(isOn: $convert) { Text(verbatim: "en → ian") }
                Toggle(isOn: $triples) { Text(verbatim: "iau · uai / oai  \(lang.string(.layoutGridTriples))") }
                Toggle(lang.string(.layoutGridTriangle), isOn: $triangle)
                Toggle(lang.string(.layoutGridNg), isOn: $directNg)
                if SharedSettings.shared.inputMode == .poj {
                    Toggle(lang.string(.layoutGridDot), isOn: $dot)
                }
            } header: {
                Text(lang.string(.settingsTypingSectionTitle)).font(AppStyle.sectionHeaderFont)
            }

            Section {
                ForEach(GoodTaigiSlotBank.allCases, id: \.self) { bank in
                    if bank != .ring || !toneRing {
                        NavigationLink(lang.string(bank.titleKey)) { GoodTaigiSlotEditor(bank: bank) }
                    }
                }
            } header: {
                Text(lang.string(.layoutGridCustom)).font(AppStyle.sectionHeaderFont)
            }
        }
        .navigationTitle(lang.string(.layoutGoodTaigi))
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// The editable flick slots; the raw value is the bank number `gridShortcuts` reads.
enum GoodTaigiSlotBank: Int, CaseIterable {
    case quick = 0
    case marks = 1
    case openTones = 2
    case stoppedTones = 3
    case ring = 4

    var titleKey: StringKey {
        switch self {
        case .quick: .layoutGridQuick
        case .marks: .layoutGridMarks
        case .openTones: .layoutGridOpen
        case .stoppedTones: .layoutGridStopped
        case .ring: .layoutGridRing
        }
    }

    var storageKey: String {
        switch self {
        case .quick: "gridShortcuts"
        case .marks: "gridMarks"
        case .openTones: "gridToneOpen"
        case .stoppedTones: "gridToneStop"
        case .ring: "gridRing"
        }
    }
}

/// Edits one bank: choose what to assign at the top, then tap the slot that takes it.
private struct GoodTaigiSlotEditor: View {
    private static let arrows = ["•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗"]
    private static let marks = "-!?,.、：；…—「」『』（）《》〈〉～".map { String($0) } + [""]
    private static let toneCodes = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "--", "␣", ""]

    let bank: GoodTaigiSlotBank

    @Environment(DisplayLanguageStore.self) private var lang
    @AppStorage private var stored: String
    @State private var input = ""
    @State private var quickChoice = ""
    @State private var toneChoice = ""
    @State private var symbol = "-"

    init(bank: GoodTaigiSlotBank) {
        self.bank = bank
        _stored = AppStorage(wrappedValue: "", bank.storageKey, store: SharedSettings.sharedUserDefaults)
    }

    private var isTone: Bool {
        bank == .openTones || bank == .stoppedTones
    }

    private var custom: String {
        String(input.filter { $0 >= " " }.prefix(32))
    }

    /// What a tap on a slot stores.
    private var assignment: String {
        switch bank {
        case .marks: symbol
        case .openTones, .stoppedTones: ["@", "#"].contains(toneChoice) ? toneChoice + custom : toneChoice
        case .quick: quickChoice.isEmpty ? custom : quickChoice
        case .ring: custom
        }
    }

    var body: some View {
        let values = gridShortcuts(stored, bank: bank.rawValue)
        Form {
            Section {
                source
            } footer: {
                Text(lang.string(bank == .marks ? .layoutGridPickMark : .layoutGridAssign))
            }

            Section {
                ForEach(0 ..< 9, id: \.self) { direction in
                    HStack(spacing: 12) {
                        Text(verbatim: Self.arrows[direction])
                            .foregroundColor(.secondary)
                            .frame(width: 24)
                        ForEach([direction, direction + 9], id: \.self) { slot in
                            if values.indices.contains(slot) {
                                slotButton(slot, values)
                            }
                        }
                    }
                }
            } footer: {
                if bank != .ring {
                    Text(lang.string(.layoutGridBank))
                }
            }

            resetSection(values)
        }
        .buttonStyle(.borderless)
        .navigationTitle(lang.string(bank.titleKey))
        .navigationBarTitleDisplayMode(.inline)
    }

    @ViewBuilder
    private var source: some View {
        if bank == .marks {
            LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 6)) {
                ForEach(Self.marks, id: \.self) { mark in
                    Button { symbol = mark } label: {
                        Text(verbatim: mark.isEmpty ? "⌫" : mark)
                            .foregroundColor(.primary)
                            .frame(maxWidth: .infinity, minHeight: 36)
                            .background(.secondary.opacity(symbol == mark ? 0.3 : 0.08), in: RoundedRectangle(cornerRadius: 6))
                    }
                }
            }
        } else {
            TextField(lang.string(.layoutGridCustom), text: $input)
                .textInputAutocapitalization(.never)
                .autocorrectionDisabled()
        }
        if bank == .quick {
            Picker(lang.string(.layoutGridQuick), selection: $quickChoice) {
                Text(verbatim: lang.string(.layoutGridCustom) + " " + custom).tag("")
                Text(verbatim: "斷候選").tag("斷候選")
                Text(verbatim: "↻").tag("↻")
            }
            .pickerStyle(.navigationLink)
        }
        if isTone {
            Picker(lang.string(bank.titleKey), selection: $toneChoice) {
                ForEach(Self.toneCodes, id: \.self) { code in
                    Text(verbatim: code.isEmpty ? "⌫" : code).tag(code)
                }
                Text(verbatim: lang.string(.layoutGridCustom) + " " + custom).tag("@")
                Text(verbatim: lang.string(.layoutGridQuick) + " " + custom).tag("#")
                Text(verbatim: "斷候選").tag("#斷候選")
                Text(verbatim: "↻").tag("#↻")
            }
            .pickerStyle(.navigationLink)
        }
    }

    private func slotButton(_ slot: Int, _ values: [String]) -> some View {
        let value = values[slot]
        let isPrefixed = isTone && (value.hasPrefix("@") || value.hasPrefix("#"))
        return Button {
            var updated = values
            updated[slot] = assignment
            stored = updated.joined(separator: "\u{1f}")
        } label: {
            Text(verbatim: isPrefixed ? String(value.dropFirst()) : value)
                .foregroundColor(.primary)
                .lineLimit(1)
                .frame(maxWidth: .infinity, minHeight: 32)
                .background(.secondary.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
        }
        // The shortcut wheel's centre is the key itself.
        .disabled(bank == .ring && slot == 0)
    }

    /// One button per layer, then the whole bank.
    private func resetSection(_ values: [String]) -> some View {
        let original = gridShortcuts("", bank: bank.rawValue)
        return Section {
            HStack(spacing: 20) {
                Text(lang.string(.layoutGridReset))
                Spacer()
                if values.count == 18, original.count == 18 {
                    ForEach(0 ..< 2, id: \.self) { layer in
                        Button {
                            stored = values.indices.map { $0 / 9 == layer ? original[$0] : values[$0] }.joined(separator: "\u{1f}")
                        } label: { Text(verbatim: "↺ \(layer + 1)") }
                    }
                }
                Button { stored = "" } label: { Text(verbatim: "↺") }
            }
        }
    }
}
