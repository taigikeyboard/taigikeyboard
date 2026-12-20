import KeyboardKit
import SwiftUI

private let arrows = ["•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗"]

private func shortcuts(_ stored: String, marks: Bool = false) -> [String] {
    let values = stored.components(separatedBy: "\u{1f}")
    if values.count == 18 {
        return values
    }
    var request = Taigi_Engine_GoodTaigiStroke()
    request.key = -1
    return Array((RustEngineBridge.goodTaigi(request)?.defaults ?? []).dropFirst(marks ? 18 : 0).prefix(18))
}

struct GoodTaigiOptions: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @Binding var enabled: Bool
    let input: String
    @AppStorage("gridHints") private var hints = true
    @AppStorage("gridDialect") private var dialect = false
    @AppStorage("gridLetters") private var letters = false
    @AppStorage("gridConvert") private var convert = true
    @AppStorage("gridTriples") private var triples = true
    @AppStorage("gridTriangle") private var triangle = false
    @AppStorage("gridNg") private var directNg = false
    @AppStorage("gridMarks") private var marks = ""
    @AppStorage("gridShortcuts") private var stored = ""

    @State private var symbol = "-"

    var body: some View {
        Toggle(lang.string(.layoutGoodTaigi), isOn: $enabled)
        if enabled {
            DisclosureGroup(lang.string(.layoutGridHelp)) {
                Text(lang.string(.layoutGridGuide))
                Text(verbatim: "TL   p↑ ph · t→ n · i↑↓ iann\nPOJ   p↑ ph · t→ n · i←↓ iaⁿ\nㄅ↑ ㄆ · ㄉ→ ㄋ · ㄚ↓ ㄞ\na · a↑ at   a · a↗ ak   a · a↖ ap\na · a→ an   a · a↘ ang   a · a↙ am")
                Text(verbatim: "TL   i↑↘← iau · u↖↓→ uai\nPOJ   i←↘↑ iau · o↑→↙ oai\nTL   a↙ ang · i↙ ing · o↙ ong\nPOJ   a↙ ang · e↙ eng · o↙ ong\n← -á → ê → --ê   ·   → n")
                Text(lang.string(.layoutGridCursor))
            }.font(.callout)
            Toggle(lang.string(.layoutGridHints), isOn: $hints)
            Toggle(lang.string(.layoutGridDialect), isOn: $dialect)
            Toggle(isOn: $convert) { Text(verbatim: "en → ian") }
            Toggle(lang.string(.layoutGridLetters), isOn: $letters)
            Toggle(isOn: $triples) { Text(verbatim: "iau · uai / oai  \(lang.string(.layoutGridTriples))") }
            Toggle(lang.string(.layoutGridTriangle), isOn: $triangle)
            Toggle(lang.string(.layoutGridNg), isOn: $directNg)
            DisclosureGroup(lang.string(.layoutGridQuick)) {
                Text(lang.string(.layoutGridAssign)).font(.caption)
                Text(verbatim: "↻ · \(input) → ↓").font(.caption)
                assignments($stored, punctuation: false)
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
                assignments($marks, punctuation: true)
            }
        }
    }

    private func assignments(_ bank: Binding<String>, punctuation: Bool) -> some View {
        let values = shortcuts(bank.wrappedValue, marks: punctuation)
        return VStack {
            Text(lang.string(.layoutGridBank)).font(.caption)
            ForEach(0 ..< 9, id: \.self) { i in
                HStack {
                    Text(arrows[i])
                    ForEach([i, i + 9], id: \.self) { j in
                        if values.indices.contains(j) {
                            Button {
                                var updated = values
                                updated[j] = punctuation ? symbol : String(input.filter { $0 >= " " }.prefix(32))
                                bank.wrappedValue = updated.joined(separator: "\u{1f}")
                            } label: {
                                Text(values[j]).frame(maxWidth: .infinity, minHeight: 32)
                                    .background(.secondary.opacity(0.12), in: RoundedRectangle(cornerRadius: 6))
                            }
                        }
                    }
                }
            }
            Button { bank.wrappedValue = "" } label: { Text(verbatim: "↺") }
        }
    }
}

struct GoodTaigiGrid: View {
    let parent: TaigiKeyboardView
    let mode: InputMode
    let hanji: Bool
    let left: Bool
    let suggestions: [AutocompleteSuggestion]
    @AppStorage("goodTaigi") private var enabled = false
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
    @State private var pendingRaw = ""
    @State private var markTimer: Task<Void, Never>?
    @State private var stroke: Taigi_Engine_GoodTaigiStroke?
    @State private var start = Date.distantPast
    @State private var last = Date.distantPast
    @State private var landing = -1
    @State private var endpoint = ""
    @State private var history: [(String, String)] = []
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
        s.hideTriples = !triples
        s.triangle = triangle
        s.directNg = directNg
        if !marks.isEmpty {
            s.marks = shortcuts(marks, marks: true)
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
                            .position(x: (CGFloat(i % 5) + 0.5) * w, y: (CGFloat(i / 5) + 0.5) * h)
                    }
                }
                if !preview.isEmpty {
                    Text(preview).font(.title3).padding(10).background(.tint, in: Capsule())
                        .foregroundStyle(.white).position(position)
                }
            }
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0)
                .onChanged { update($0, w, h, false) }
                .onEnded { update($0, w, h, true) })
        }
        .onChange(of: mode) { _, _ in finishMark(false); clear() }
        .onDisappear { finishMark(false) }
    }

    private func finishMark(_ send: Bool) {
        markTimer?.cancel()
        markTimer = nil
        let result = pendingMark
        pendingMark = nil
        if send, let result, raw == pendingRaw {
            apply(result)
        }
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
                Text(labels[j]).font(.system(size: j == 0 ? 17 : 10))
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
            let secondMark = k == 18 && pendingMark != nil
            finishMark(!secondMark)
            var s = request(k)
            if secondMark {
                s.previous = "@mark"
            } else if k == landing, value.time.timeIntervalSince(last) < 0.38, history.last?.1 == raw {
                s.previous = endpoint
            }
            stroke = s
        }
        guard var s = stroke else { return }
        s.path += [Int32(100 * value.translation.width / w), Int32(100 * value.translation.height / h),
                   Int32(value.time.timeIntervalSince(start) * 1000)]
        stroke = s
        var input = s
        if s.previous == "@quick", let prior = history.last {
            input.raw = prior.0
        }
        guard let result = RustEngineBridge.goodTaigi(input) else { stroke = nil; preview = ""; return }
        position = CGPoint(x: min(w * 4.5, max(w / 2, value.location.x)), y: value.location.y - h)
        if result.action == "cursor" {
            let steps = Int(value.translation.width / 10)
            let change = steps - moved
            if change != 0 {
                clear()
                if parent.composingManager.isComposing {
                    for _ in 0 ..< abs(change) {
                        parent.composingManager.moveCaret(right: change > 0)
                    }
                } else {
                    parent.controllerContext.textDocumentProxy.adjustTextPosition(byCharacterOffset: change)
                }
                moved = steps
            }
        }
        preview = s.key == 14 ? "" : result.preview
        if ended {
            stroke = nil
            preview = ""
            last = value.time
            landing = index(value.location)
            guard raw == s.raw else { return }
            if s.key == 18, s.previous != "@mark", s.marks.dropFirst(9).contains(where: { !$0.isEmpty }),
               value.time.timeIntervalSince(start) < 0.3,
               abs(value.translation.width) < w * 0.18, abs(value.translation.height) < h * 0.18
            {
                pendingRaw = raw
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

    private func undo() {
        guard let (before, after) = history.last, after == raw, before != after else { return }
        history.removeLast()
        while raw.count > before.count, raw.hasPrefix(before) {
            let old = raw
            parent.composingManager.deleteBackward()
            if old == raw {
                break
            }
        }
    }

    private func apply(_ r: Taigi_Engine_GoodTaigiResult) {
        let handler = parent.services.actionHandler
        endpoint = ""
        if history.last?.1 != raw {
            clear()
        }
        if r.replace {
            undo()
        }
        let before = raw
        switch r.action {
        case "abc": enabled = false
        case "numbers": handler.handle(.keyboardType(.numeric))
        case "shift": handler.handle(.shift(parent.keyboardContext.keyboardCase))
        case "emoji": handler.handle(.keyboardType(.emojis))
        case "delete":
            selection = 0
            if history.isEmpty {
                handler.handle(.backspace)
            } else {
                undo()
            }
        case "direct": _ = parent.composingManager.commitComposition()
        case "translate": parent.onTranslateToggle()
        case "space": handler.handle(.space)
        case "cursor":
            break
        case "previous", "next":
            if !suggestions.isEmpty {
                selection = (selection + suggestions.count + (r.action == "next" ? 1 : -1)) % suggestions.count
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
            if raw != before, raw.hasPrefix(before) {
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
