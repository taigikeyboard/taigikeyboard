import SwiftUI

private let arrows = ["•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗"]

struct GoodTaigiOptions: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @State private var input = ""
    @AppStorage("gridDigits", store: SharedSettings.sharedUserDefaults) private var digits = false
    @AppStorage("gridWheel", store: SharedSettings.sharedUserDefaults) private var wheel = true
    @AppStorage("gridToneRing", store: SharedSettings.sharedUserDefaults) private var toneRing = false
    @AppStorage("gridPojDot", store: SharedSettings.sharedUserDefaults) private var dot = false
    @AppStorage("gridToneOpen", store: SharedSettings.sharedUserDefaults) private var openBank = ""
    @AppStorage("gridToneStop", store: SharedSettings.sharedUserDefaults) private var stopBank = ""
    @AppStorage("gridRing", store: SharedSettings.sharedUserDefaults) private var ring = ""
    @AppStorage("gridHints", store: SharedSettings.sharedUserDefaults) private var hints = true
    @AppStorage("gridDialect", store: SharedSettings.sharedUserDefaults) private var dialect = false
    @AppStorage("gridLetters", store: SharedSettings.sharedUserDefaults) private var letters = false
    @AppStorage("gridConvert", store: SharedSettings.sharedUserDefaults) private var convert = true
    @AppStorage("gridTriples", store: SharedSettings.sharedUserDefaults) private var triples = true
    @AppStorage("gridTriangle", store: SharedSettings.sharedUserDefaults) private var triangle = false
    @AppStorage("gridNg", store: SharedSettings.sharedUserDefaults) private var directNg = false
    @AppStorage("gridMarks", store: SharedSettings.sharedUserDefaults) private var marks = ""
    @AppStorage("gridShortcuts", store: SharedSettings.sharedUserDefaults) private var stored = ""

    @State private var quickChoice = ""
    @State private var toneChoice = ""
    @State private var symbol = "-"

    var body: some View {
        Form {
            Toggle(lang.string(.layoutGridHints), isOn: $hints)
            Toggle(lang.string(.layoutGridWheel), isOn: $wheel)
            Toggle(lang.string(.layoutGridDigits), isOn: $digits)
            if SharedSettings.shared.inputMode == .poj {
                Toggle(lang.string(.layoutGridDot), isOn: $dot)
            }
            Toggle(lang.string(.layoutGridToneRing), isOn: $toneRing)
            if !toneRing {
                DisclosureGroup(lang.string(.layoutGridRing)) { assignments($ring, bank: 4) }
            }
            DisclosureGroup(lang.string(.layoutGridOpen)) { assignments($openBank, bank: 2) }
            DisclosureGroup(lang.string(.layoutGridStopped)) { assignments($stopBank, bank: 3) }
            Toggle(lang.string(.layoutGridDialect), isOn: $dialect)
            Toggle(isOn: $convert) { Text(verbatim: "en → ian") }
            Toggle(lang.string(.layoutGridLetters), isOn: $letters)
            Toggle(isOn: $triples) { Text(verbatim: "iau · uai / oai  \(lang.string(.layoutGridTriples))") }
            Toggle(lang.string(.layoutGridTriangle), isOn: $triangle)
            Toggle(lang.string(.layoutGridNg), isOn: $directNg)
            DisclosureGroup(lang.string(.layoutGridQuick)) {
                Text(lang.string(.layoutGridAssign)).font(.caption)
                assignments($stored, bank: 0)
            }
            DisclosureGroup(lang.string(.layoutGridMarks)) {
                Text(lang.string(.layoutGridPickMark)).font(.caption)
                LazyVGrid(columns: Array(repeating: GridItem(.flexible()), count: 6)) {
                    ForEach("-!?,.、：；…—「」『』（）《》〈〉～".map { String($0) } + [""], id: \.self) { mark in
                        Button { symbol = mark } label: {
                            Text(mark.isEmpty ? "⌫" : mark).frame(maxWidth: .infinity, minHeight: 32)
                                .background(.secondary.opacity(symbol == mark ? 0.3 : 0.08))
                        }
                    }
                }
                assignments($marks, bank: 1)
            }
        }.navigationTitle(lang.string(.layoutGoodTaigi)).buttonStyle(.borderless)
    }

    private func assignments(_ bank: Binding<String>, bank index: Int) -> some View {
        let values = gridShortcuts(bank.wrappedValue, bank: index)
        let original = gridShortcuts("", bank: index)
        let isTone = index == 2 || index == 3
        let custom = String(input.filter { $0 >= " " }.prefix(32))
        return VStack {
            if index != 1 {
                TextField(lang.string(.layoutGridCustom), text: $input)
                    .textFieldStyle(.roundedBorder)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
            }
            if index != 4 {
                Text(lang.string(.layoutGridBank)).font(.caption)
            }
            if index == 0 {
                Picker(lang.string(.layoutGridQuick), selection: $quickChoice) {
                    Text(lang.string(.layoutGridCustom) + " " + custom).tag("")
                    Text(verbatim: "斷候選").tag("斷候選")
                    Text(verbatim: "↻").tag("↻")
                }.pickerStyle(.menu)
            }
            if isTone {
                Picker(lang.string(.layoutGridCustom), selection: $toneChoice) {
                    ForEach(["1", "2", "3", "4", "5", "6", "7", "8", "9", "--", "␣", ""], id: \.self) { code in
                        Text(code.isEmpty ? "⌫" : code).tag(code)
                    }
                    Text(lang.string(.layoutGridCustom) + " " + custom).tag("@")
                    Text(lang.string(.layoutGridQuick) + " " + custom).tag("#")
                    Text(verbatim: "斷候選").tag("#斷候選")
                    Text(verbatim: "↻").tag("#↻")
                }.pickerStyle(.menu)
            }
            if index == 4 || isTone {
                Text(lang.string(.layoutGridAssign)).font(.caption)
            }
            ForEach(0 ..< 9, id: \.self) { i in
                HStack {
                    Text(arrows[i])
                    ForEach([i, i + 9], id: \.self) { j in
                        if values.indices.contains(j) {
                            Button {
                                var updated = values
                                if index == 1 {
                                    updated[j] = symbol
                                } else if isTone {
                                    updated[j] = ["@", "#"].contains(toneChoice) ? toneChoice + custom : toneChoice
                                } else {
                                    updated[j] = index == 0 && !quickChoice.isEmpty ? quickChoice : custom
                                }
                                bank.wrappedValue = updated.joined(separator: "\u{1f}")
                            } label: {
                                Text(isTone && (values[j].hasPrefix("@") || values[j].hasPrefix("#")) ? String(values[j].dropFirst()) : values[j])
                                    .frame(maxWidth: .infinity, minHeight: 32)
                                    .background(.secondary.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
                            }.disabled(index == 4 && j == 0)
                        }
                    }
                }
            }
            HStack {
                Text(lang.string(.layoutGridReset))
                if original.count == values.count {
                    ForEach(0 ..< (values.count / 9), id: \.self) { layer in
                        Button {
                            let next = values.indices.map { $0 / 9 == layer ? original[$0] : values[$0] }
                            bank.wrappedValue = next.joined(separator: "\u{1f}")
                        } label: { Text(verbatim: "↺ \(layer + 1)") }
                    }
                }
                Button { bank.wrappedValue = "" } label: { Text(verbatim: "↺") }
            }
        }
    }
}

struct GoodTaigiTheme: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @AppStorage("gridWheelStyle", store: SharedSettings.sharedUserDefaults) private var style = 0
    @AppStorage("gridMintColor", store: SharedSettings.sharedUserDefaults) private var mint = 0
    @AppStorage("gridPearlColor", store: SharedSettings.sharedUserDefaults) private var pearl = 1

    var body: some View {
        Form {
            Section {
                Picker(lang.string(.layoutGridWheel), selection: $style) {
                    Text(lang.string(.layoutGridGlass)).tag(0)
                    Text(lang.string(.layoutGridMint)).tag(1)
                    Text(lang.string(.layoutGridPearl)).tag(2)
                }.pickerStyle(.segmented)
                if style != 0 {
                    HStack {
                        Text(lang.string(.layoutGridTint))
                        ForEach(gridTints.indices, id: \.self) { i in
                            Button {
                                if style == 1 {
                                    mint = i
                                } else {
                                    pearl = i
                                }
                            } label: {
                                Image(systemName: (style == 1 ? mint : pearl) == i ? "checkmark.circle.fill" : "circle.fill")
                                    .foregroundStyle(gridTints[i]).frame(width: 32, height: 36)
                            }
                        }
                    }
                }
            }

        }.navigationTitle(lang.string(.layoutGoodTaigi)).buttonStyle(.borderless)
    }
}

struct GoodTaigiHelp: View {
    @Environment(DisplayLanguageStore.self) private var lang
    var body: some View {
        Form {
            Section(lang.string(.layoutGridHelp)) {
                Text(lang.string(.layoutGridGuide))
                Text(verbatim: "TL   p↑ ph · t→ n · i↑↓ iann\nPOJ   p↑ ph · t→ n · i←↓ iaⁿ\nㄅ↑ ㄆ · ㄉ→ ㄋ · ㄚ↓ ㄞ\na · a↑ at   a · a↗ ak   a · a↖ ap\na · a→ an   a · a↘ ang   a · a↙ am")
                Text(verbatim: "TL   i↑↘← iau · u↖↓→ uai\nPOJ   i←↘↑ iau · o↑→↙ oai\nTL   a↙ ang · i↙ ing · o↙ ong\nPOJ   a↙ ang · e↙ eng · o↙ ong\n← -á · ←→ ê · ←↓ --á · ←← --ê · → n\n↑↘ tshng · 1→↙ --bē")
                Text(verbatim: "TL   a↗↓ ann · a↗↙ am · a↗↘ ang\nPOJ   a↖↓ aⁿ · a↖↙ am · a↖↘ ang")
                Text(lang.string(.layoutGridCursor))
            }.font(.callout)

        }.navigationTitle(lang.string(.layoutGoodTaigi))
    }
}
