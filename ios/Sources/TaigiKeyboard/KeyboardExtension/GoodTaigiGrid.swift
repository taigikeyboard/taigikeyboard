import KeyboardKit
import SwiftUI

private let arrows = ["•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗"]

private let gridTints: [Color] = [.teal, .blue, .purple, .pink, .orange]

private func shortcuts(_ stored: String, bank: Int = 0) -> [String] {
    let values = stored.components(separatedBy: "\u{1f}")
    let count = bank == 4 ? 9 : 18
    if values.count == count {
        return values
    }
    var request = Taigi_Engine_GoodTaigiStroke()
    request.key = -1
    return Array((RustEngineBridge.goodTaigi(request)?.defaults ?? []).dropFirst(bank * 18).prefix(count))
}

struct GoodTaigiOptions: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @Binding var enabled: Bool
    let input: String
    @AppStorage("gridDigits") private var digits = false
    @AppStorage("gridWheel") private var wheel = true
    @AppStorage("gridWheelStyle") private var style = 0
    @AppStorage("gridMintColor") private var mint = 0
    @AppStorage("gridPearlColor") private var pearl = 1
    @AppStorage("gridToneRing") private var toneRing = false
    @AppStorage("gridPojDot") private var dot = false
    @AppStorage("gridToneOpen") private var openBank = ""
    @AppStorage("gridToneStop") private var stopBank = ""
    @AppStorage("gridRing") private var ring = ""
    @AppStorage("gridHints") private var hints = true
    @AppStorage("gridDialect") private var dialect = false
    @AppStorage("gridLetters") private var letters = false
    @AppStorage("gridConvert") private var convert = true
    @AppStorage("gridTriples") private var triples = true
    @AppStorage("gridTriangle") private var triangle = false
    @AppStorage("gridNg") private var directNg = false
    @AppStorage("gridMarks") private var marks = ""
    @AppStorage("gridShortcuts") private var stored = ""

    @State private var spacing = SharedSettings.shared.isAutoSpaceEnabled
    @State private var quickChoice = ""
    @State private var toneChoice = ""
    @State private var symbol = "-"

    var body: some View {
        Toggle(lang.string(.layoutGoodTaigi), isOn: $enabled)
        if enabled {
            DisclosureGroup(lang.string(.layoutGridHelp)) {
                Text(lang.string(.layoutGridGuide))
                Text(verbatim: "TL   p↑ ph · t→ n · i↑↓ iann\nPOJ   p↑ ph · t→ n · i←↓ iaⁿ\nㄅ↑ ㄆ · ㄉ→ ㄋ · ㄚ↓ ㄞ\na · a↑ at   a · a↗ ak   a · a↖ ap\na · a→ an   a · a↘ ang   a · a↙ am")
                Text(verbatim: "TL   i↑↘← iau · u↖↓→ uai\nPOJ   i←↘↑ iau · o↑→↙ oai\nTL   a↙ ang · i↙ ing · o↙ ong\nPOJ   a↙ ang · e↙ eng · o↙ ong\n← -á · ←→ ê · ←↓ --á · ←← --ê · → n\n↑↘ tshng · 1→↙ --bē")
                Text(lang.string(.layoutGridCursor))
            }.font(.callout)
            Toggle(lang.string(.layoutGridHints), isOn: $hints)
            Toggle(lang.string(.layoutGridWheel), isOn: $wheel)
            if wheel {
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
            Toggle(lang.string(.layoutGridDigits), isOn: $digits)
            if SharedSettings.shared.inputMode == .poj {
                Toggle(lang.string(.layoutGridDot), isOn: $dot)
            }
            Toggle(lang.string(.layoutGridSpace), isOn: $spacing)
                .onChange(of: spacing) { _, value in SharedSettings.shared.isAutoSpaceEnabled = value }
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
                Text(verbatim: "↻ · \(input) → ↓").font(.caption)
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
        }
    }

    private func assignments(_ bank: Binding<String>, bank index: Int) -> some View {
        let values = shortcuts(bank.wrappedValue, bank: index)
        let original = shortcuts("", bank: index)
        let isTone = index == 2 || index == 3
        let custom = String(input.filter { $0 >= " " }.prefix(32))
        return VStack {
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

struct GoodTaigiGrid: View {
    let parent: TaigiKeyboardView
    let mode: InputMode
    let hanji: Bool
    let left: Bool
    let suggestions: [AutocompleteSuggestion]
    @State private var choosing = false
    @State private var focused = 0
    @State private var edge = 0
    @State private var pageTurn: Task<Void, Never>?
    @State private var repeatRaw = ""
    /// Steps from the end of the preedit back to the caret. An edit at the caret leaves it as is.
    @State private var caretFromEnd = 0
    @State private var tracking = false
    @State private var holdTimer: Task<Void, Never>?
    @AppStorage("gridDigits") private var digits = false
    @AppStorage("gridWheel") private var wheel = true
    @AppStorage("gridWheelStyle") private var style = 0
    @AppStorage("gridMintColor") private var mint = 0
    @AppStorage("gridPearlColor") private var pearl = 1
    @AppStorage("gridToneRing") private var toneRing = false
    @AppStorage("gridPojDot") private var dot = false
    @AppStorage("gridToneOpen") private var openBank = ""
    @AppStorage("gridToneStop") private var stopBank = ""
    @AppStorage("gridRing") private var ring = ""
    @AppStorage("gridHints") private var hints = true
    @AppStorage("gridDialect") private var dialect = false
    @AppStorage("gridLetters") private var letters = false
    @AppStorage("gridConvert") private var convert = true
    @AppStorage("gridTriples") private var triples = true
    @AppStorage("gridTriangle") private var triangle = false
    @AppStorage("gridNg") private var directNg = false
    @AppStorage("gridMarks") private var marks = ""
    @AppStorage("gridShortcuts") private var stored = ""
    @State private var pendingMark: Taigi_Engine_GoodTaigiResult?
    @State private var pendingKey = -1
    @State private var pendingRaw = ""
    @State private var pendingGeneration: UInt64 = 0
    @State private var markTimer: Task<Void, Never>?
    @State private var stroke: Taigi_Engine_GoodTaigiStroke?
    @State private var start = Date.distantPast
    @State private var last = Date.distantPast
    @State private var landing = -1
    @State private var endpoint = ""
    @State private var history: [(String, String)] = []
    @GestureState private var touching = false
    @State private var petals: [String] = []
    @State private var picked = 0
    @State private var preview = ""
    @State private var position = CGPoint.zero
    @Binding var selection: Int
    @State private var moved = 0

    private var raw: String {
        parent.composingManager.rawInput
    }

    private func request(_ key: Int) -> Taigi_Engine_GoodTaigiStroke {
        var s = Taigi_Engine_GoodTaigiStroke()
        s.key = Int32(key)
        s.raw = raw
        s.mode = mode.rawValue
        s.hanji = hanji
        s.left = left
        s.dialect = dialect
        s.keepEn = !convert
        s.letters = letters
        s.digits = digits
        s.pojDot = mode == .poj && dot
        s.toneRing = toneRing
        if !ring.isEmpty {
            s.ring = shortcuts(ring, bank: 4)
        }
        if !openBank.isEmpty || !stopBank.isEmpty {
            s.tones = shortcuts(openBank, bank: 2) + shortcuts(stopBank, bank: 3)
        }
        s.hideTriples = !triples
        s.triangle = triangle
        s.directNg = directNg
        if !marks.isEmpty {
            s.marks = shortcuts(marks, bank: 1)
        }
        if !stored.isEmpty {
            s.shortcuts = shortcuts(stored)
        }
        return s
    }

    var body: some View {
        let labels = RustEngineBridge.goodTaigi(request(-1))?.labels ?? []
        GeometryReader { proxy in
            let w = proxy.size.width / 5
            let h = proxy.size.height / 4
            ZStack(alignment: .topLeading) {
                Color(uiColor: .systemGray4)
                ForEach(0 ..< 20, id: \.self) { i in
                    let k = key(i)
                    if labels.count == 180 {
                        cell(Array(labels[k * 9 ..< k * 9 + 9]), w: w, h: h)
                            .overlay {
                                if k == 0 && letters || k == 5 && digits {
                                    RoundedRectangle(cornerRadius: 8).fill(Color.blue.opacity(0.09))
                                }
                            }
                            .position(x: (CGFloat(i % 5) + 0.5) * w, y: (CGFloat(i / 5) + 0.5) * h)
                    }
                }
                if touching, choosing {
                    candidatePanel(w, h)
                } else if touching, tracking {
                    ZStack {
                        RoundedRectangle(cornerRadius: 10).fill(.regularMaterial)
                        ForEach(1 ..< 30, id: \.self) { i in
                            Rectangle().fill(Color.secondary).frame(width: 1, height: h * (i % 5 == 0 ? 0.38 : 0.20))
                                .offset(x: (CGFloat(i) - 15) * w * 4.6 / 30)
                        }
                        Capsule().fill(.tint).frame(width: 4, height: h * 0.52).offset(x: position.x - w * 2.5)
                    }.frame(width: w * 4.7, height: h * 0.64).position(x: w * 2.5, y: max(h / 2, position.y))
                } else if touching, !preview.isEmpty {
                    if wheel, petals.count == 9, petals.dropFirst().contains(where: { !$0.isEmpty }) {
                        let radius = min(w * 1.18, h * 1.3)
                        wheelView(radius)
                            .position(x: min(w * 5 - radius, max(radius, position.x)), y: max(radius, position.y + h * 0.76 - radius))
                    } else {
                        Text(preview).font(.title3).padding(10).background(.tint, in: Capsule())
                            .foregroundStyle(.white).position(position)
                    }
                }
            }
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .updating($touching) { _, state, _ in state = true }
                .onChanged { update($0, w, h, false) }
                .onEnded { update($0, w, h, true) })
        }
        .onChange(of: touching) { _, active in
            // A cancelled drag never receives onEnded.
            if !active {
                resetContact()
            }
        }
        .onChange(of: mode) { _, _ in resetContact(); finishMark(false); clear() }
        .onDisappear { resetContact(); finishMark(false) }
    }

    private func candidatePanel(_ w: CGFloat, _ h: CGFloat) -> some View {
        let first = focused / 16 * 16
        return ZStack(alignment: .topLeading) {
            Color(uiColor: .systemGray6)
            ForEach(0 ..< 16, id: \.self) { j in
                if suggestions.indices.contains(first + j) {
                    Text(suggestions[first + j].text).font(.callout).lineLimit(1).minimumScaleFactor(0.5)
                        .frame(width: w * 1.25, height: h)
                        .overlay(alignment: .bottom) {
                            if focused == first + j {
                                Circle().fill(Color.teal).frame(width: 7, height: 7).padding(.bottom, 4)
                            }
                        }
                        .position(x: (CGFloat(j % 4) + 0.5) * w * 1.25, y: (CGFloat(j / 4) + 0.5) * h)
                }
            }
        }.frame(width: w * 5, height: h * 4)
    }

    private func aim(_ value: DragGesture.Value, _ w: CGFloat, _ h: CGFloat) {
        guard !suggestions.isEmpty else { return }
        if !choosing {
            focused = max(0, min(selection, suggestions.count - 1))
        }
        choosing = true
        guard abs(value.translation.width) + abs(value.translation.height) >= h * 0.15 else { return }
        let col = max(0, min(3, Int(value.location.x / (w * 1.25))))
        let row = max(0, min(3, Int(value.location.y / h)))
        let page = focused / 16 * 16
        focused = min(page + row * 4 + col, suggestions.count - 1)
        let direction = value.location.y < h * 0.16 ? -1 : (value.location.y > h * 3.84 ? 1 : 0)
        guard edge != direction else { return }
        pageTurn?.cancel()
        edge = direction
        let next = page + direction * 16
        if direction != 0, suggestions.indices.contains(next) {
            pageTurn = Task { @MainActor in
                do { try await Task.sleep(nanoseconds: 380_000_000) } catch { return }
                if choosing {
                    focused = min(next + col, suggestions.count - 1)
                }
            }
        }
    }

    private func resetContact() {
        choosing = false
        edge = 0
        pageTurn?.cancel()
        pageTurn = nil
        holdTimer?.cancel()
        holdTimer = nil
        tracking = false
        stroke = nil
        preview = ""
    }

    private func finishMark(_ send: Bool) {
        markTimer?.cancel()
        markTimer = nil
        let result = pendingMark
        pendingMark = nil
        // The generation changes with the input field: a mark tapped in the old one is dropped.
        if send, let result, raw == pendingRaw, parent.composingManager.currentGeneration == pendingGeneration {
            apply(result)
        }
    }

    private func wheelView(_ r: CGFloat) -> some View {
        let tint = style == 1 ? mint : pearl
        let accent: Color = style == 0 || !gridTints.indices.contains(tint) ? .blue : gridTints[tint]
        return ZStack {
            Circle().fill(.regularMaterial)
            if style != 0 {
                Circle().fill(accent.opacity(0.12))
            }
            ForEach(1 ..< 9, id: \.self) { i in
                let angle = Double(i - 1) * Double.pi / 4
                Text(petals[i]).lineLimit(1).minimumScaleFactor(0.4)
                    .font(.system(size: r * 0.2, weight: .medium))
                    .foregroundStyle(i == picked ? Color.white : Color.primary)
                    .frame(width: r * 0.46, height: r * 0.46)
                    .background(i == picked ? accent : accent.opacity(style == 2 ? 0.14 : 0), in: Circle())
                    .offset(x: CGFloat(cos(angle)) * r * 0.74, y: CGFloat(sin(angle)) * r * 0.74)
            }
            Text(preview).lineLimit(1).minimumScaleFactor(0.36)
                .font(.system(size: r * 0.32, weight: .semibold)).foregroundStyle(.white)
                .frame(width: r * 0.84, height: r * 0.84).background(accent, in: Circle())
        }.frame(width: 2 * r, height: 2 * r).allowsHitTesting(false)
            .animation(.easeOut(duration: 0.1), value: picked)
    }

    private func key(_ i: Int) -> Int {
        left && (i % 5 == 0 || i % 5 == 4) ? i / 5 * 5 + 4 - i % 5 : i
    }

    private func cell(_ labels: [String], w: CGFloat, h: CGFloat) -> some View {
        let alignment: [Alignment] = [.center, .trailing, .bottomTrailing, .bottom, .bottomLeading,
                                      .leading, .topLeading, .top, .topTrailing]
        return ZStack {
            RoundedRectangle(cornerRadius: 8).fill(Color(uiColor: .secondarySystemGroupedBackground))
            ForEach(0 ..< (hints ? 9 : 1), id: \.self) { j in
                Text(labels[j]).font(.system(size: j == 0 ? (labels[j] == "斷" ? 14 : 17) : 10))
                    .foregroundStyle(Color.primary.opacity(j == 0 ? 1 : 0.63))
                    .lineLimit(1).minimumScaleFactor(0.5)
                    .frame(width: w * (j == 0 ? 0.56 : 0.31))
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: alignment[j])
                    .padding(2)
            }
        }.frame(width: max(1, w - 5), height: max(1, h - 6))
    }

    private func update(_ value: DragGesture.Value, _ w: CGFloat, _ h: CGFloat, _ ended: Bool) {
        guard w > 0, h > 0 else { return }
        func index(_ p: CGPoint) -> Int {
            key(min(3, max(0, Int(p.y / h))) * 5 + min(4, max(0, Int(p.x / w))))
        }
        if stroke == nil {
            start = value.time
            moved = 0
            let k = index(value.startLocation)
            let secondMark = k == pendingKey && pendingMark != nil
            finishMark(!secondMark)
            var s = request(k)
            if secondMark {
                s.previous = k == 5 ? "@double" : "@mark"
            } else if k == landing, value.time.timeIntervalSince(last) < 0.38, history.last?.1 == raw || (endpoint == "@again" && repeatRaw == raw) {
                s.previous = endpoint
            }
            stroke = s
        }
        guard var s = stroke else { return }
        s.path += [Int32(100 * value.translation.width / w), Int32(100 * value.translation.height / h),
                   Int32(value.time.timeIntervalSince(start) * 1000)]
        stroke = s
        let onset = ((1 ... 3).contains(s.key) || s.key == 6) && s.previous.isEmpty
        if !ended, onset || s.path.count == 3 {
            holdTimer?.cancel()
            let delay: Int32 = onset ? 125 : (s.key == 14 ? 300 : 350)
            holdTimer = Task { @MainActor in
                do { try await Task.sleep(nanoseconds: UInt64(delay) * 1_000_000) } catch { return }
                guard var sample = stroke, sample.path.count >= 3 else { return }
                let coords = Array(sample.path.suffix(3))
                guard onset || coords.dropLast().allSatisfy({ abs($0) < 18 }) else { return }
                sample.path += [coords[0], coords[1], coords[2] + delay]
                if let held = RustEngineBridge.goodTaigi(sample) {
                    petals = held.labels
                    picked = Int(held.picked)
                    tracking = held.action == "cursor"
                    if held.action == "choose", raw == sample.raw {
                        aim(value, w, h)
                    }
                    preview = sample.key == 14 ? "" : held.preview
                }
            }
        }
        var input = s
        if s.previous == "@quick", let prior = history.last {
            input.raw = prior.0
        }
        guard let result = RustEngineBridge.goodTaigi(input) else { stroke = nil; preview = ""; return }
        if result.action == "choose" || choosing {
            if raw == s.raw {
                aim(value, w, h)
            }
            if ended {
                let pick = focused
                let valid = choosing && raw == s.raw && suggestions.indices.contains(pick)
                resetContact()
                if valid {
                    clear()
                    parent.onSuggestionTap(suggestions[pick])
                }
            }
            return
        }
        position = CGPoint(x: min(w * 4.5, max(w / 2, value.location.x)), y: value.location.y - h)
        tracking = result.action == "cursor"
        if tracking {
            let steps = Int(value.translation.width / 10)
            let change = steps - moved
            if change != 0 {
                clear()
                if parent.composingManager.isComposing {
                    for _ in 0 ..< abs(change) {
                        if parent.composingManager.moveCaret(change > 0 ? .right : .left) {
                            caretFromEnd += change > 0 ? -1 : 1
                        }
                    }
                } else {
                    parent.controllerContext.textDocumentProxy.adjustTextPosition(byCharacterOffset: change)
                }
                moved = steps
            }
        }
        petals = result.labels
        picked = Int(result.picked)
        preview = s.key == 14 ? "" : result.preview
        if ended {
            resetContact()
            last = value.time
            landing = index(value.location)
            guard raw == s.raw else { return }
            let digit = s.key == 5 && s.digits && result.endpoint == "@double"
            let mark = s.key == 18 && s.previous != "@mark" && s.marks.dropFirst(9).contains(where: { !$0.isEmpty })
            if digit || mark,
               value.time.timeIntervalSince(start) < 0.3,
               abs(value.translation.width) < w * 0.18, abs(value.translation.height) < h * 0.18
            {
                pendingKey = Int(s.key)
                pendingRaw = raw
                pendingGeneration = parent.composingManager.currentGeneration
                pendingMark = result
                markTimer = Task { @MainActor in
                    do { try await Task.sleep(nanoseconds: 300_000_000) } catch { return }
                    finishMark(true)
                }
            } else {
                apply(result)
            }
        }
    }

    private func clear() {
        history.removeAll()
        selection = 0
        endpoint = ""
    }

    // A new composition would discard previously selected words.
    private func editBoundary(_ suffix: String, remove: Bool) {
        let composer = parent.composingManager
        composer.editBeforeSuffix(suffix) {
            if remove {
                composer.deleteBackward()
            } else {
                composer.appendHyphen()
            }
        }
        caretFromEnd = 0
    }

    private func undo() {
        guard let (before, after) = history.last, after == raw, before != after else { return }
        history.removeLast()
        if !after.hasPrefix(before) {
            let prefix = before.commonPrefix(with: after)
            let rest = after.dropFirst(prefix.count)
            if rest.first == "-", prefix + String(rest.dropFirst()) == before {
                editBoundary(String(rest.dropFirst()), remove: true)
            }
            return
        }
        while raw.count > before.count, raw.hasPrefix(before) {
            let old = raw
            parent.composingManager.deleteBackward()
            if old == raw {
                break
            }
        }
    }

    private func apply(_ r: Taigi_Engine_GoodTaigiResult) {
        guard let handler = parent.services.actionHandler as? ActionHandler else { return }
        endpoint = ""
        // An empty history says nothing about the preedit, so the highlight stays.
        if let last = history.last, last.1 != raw {
            clear()
        }
        if raw.isEmpty {
            caretFromEnd = 0
        }
        if r.replace {
            undo()
        }
        if r.action != "split", r.action != "delete", let (prior, current) = history.last, !current.hasPrefix(prior) {
            history.removeAll()
        }
        let before = raw
        switch r.action {
        case "abc":
            handler.commitCompositionForSpaceFlick()
            SharedSettings.shared.inputMode = .english
        case "numbers": handler.handle(.keyboardType(.numeric))
        case "shift": handler.handle(.shift(parent.keyboardContext.keyboardCase))
        case "emoji": handler.handle(.keyboardType(.emojis))
        case "split":
            if let suffix = r.tokens.first, !suffix.isEmpty, before.hasSuffix(suffix) {
                editBoundary(suffix, remove: false)
                if before != raw {
                    history.append((before, raw))
                }
            }
            endpoint = r.endpoint
            repeatRaw = endpoint == "@again" ? raw : ""
            selection = 0
        case "delete":
            selection = 0
            if history.isEmpty {
                handler.handle(.backspace)
            } else {
                undo()
            }
        case "direct": handler.performInputEvent { handler.commitCompositionWithLeadingHyphenSwallow() }
        case "translate": parent.onTranslateToggle()
        case "space": handler.handle(.space)
        case "cursor":
            break
        case "next":
            if !suggestions.isEmpty {
                history.removeAll()
                selection = (selection + 1) % suggestions.count
            } else {
                handler.handle(.space)
            }
        case "enter":
            defer { selection = 0 }
            if !raw.isEmpty, suggestions.indices.contains(selection) {
                parent.onSuggestionTap(suggestions[selection])
            } else {
                handler.handle(.primary(.return))
            }
        case "punctuation": handler.handle(.character(r.preview))
        default:
            for token in r.tokens {
                for c in token {
                    handler.handle(.character(String(c)))
                }
            }
            if !r.literal.isEmpty {
                // One host write for the preedit and the literal (`HostTextWriter`).
                handler.performInputEvent {
                    handler.commitCompositionWithLeadingHyphenSwallow()
                    handler.hostText.insert(r.literal)
                    // As after Space: the word is learned, but no next-word row follows.
                    handler.nextWordController.clearDisplay()
                }
                clear()
            } else if raw != before, raw.hasPrefix(before), caretFromEnd == 0 {
                // Group undo deletes at the end, so an edit at a moved caret is not a group.
                if history.count >= 64 {
                    history.removeFirst()
                }
                history.append((before, raw))
                endpoint = r.endpoint
                selection = 0
            }
        }
        if raw.isEmpty {
            clear()
        }
    }
}
