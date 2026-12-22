import KeyboardKit
import SwiftUI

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
            s.ring = gridShortcuts(ring, bank: 4)
        }
        if !openBank.isEmpty || !stopBank.isEmpty {
            s.tones = gridShortcuts(openBank, bank: 2) + gridShortcuts(stopBank, bank: 3)
        }
        s.hideTriples = !triples
        s.triangle = triangle
        s.directNg = directNg
        if !marks.isEmpty {
            s.marks = gridShortcuts(marks, bank: 1)
        }
        if !stored.isEmpty {
            s.shortcuts = gridShortcuts(stored)
        }
        return s
    }

    var body: some View {
        let labels = RustEngineBridge.goodTaigi(request(-1))?.labels ?? []
        let look = parent.settings.snapshot(for: parent.keyboardContext.colorScheme)
        GeometryReader { proxy in
            let w = proxy.size.width / 5
            let h = proxy.size.height / 4
            ZStack(alignment: .topLeading) {
                ForEach(0 ..< 20, id: \.self) { i in
                    let k = key(i)
                    if labels.count == 180 {
                        cell(k, Array(labels[k * 9 ..< k * 9 + 9]), look: look, w: w, h: h)
                            .overlay {
                                if k == 0 && letters || k == 5 && digits {
                                    RoundedRectangle(cornerRadius: look.keyCornerRadius).fill(Color.blue.opacity(0.09))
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
        ZStack {
            Circle().fill(.regularMaterial)
            ForEach(1 ..< 9, id: \.self) { i in
                let angle = Double(i - 1) * Double.pi / 4
                Text(petals[i]).lineLimit(1).minimumScaleFactor(0.4)
                    .font(.system(size: r * 0.2, weight: .medium))
                    .foregroundStyle(i == picked ? Color.white : Color.primary)
                    .frame(width: r * 0.46, height: r * 0.46)
                    .background(i == picked ? Color.blue : Color.clear, in: Circle())
                    .offset(x: CGFloat(cos(angle)) * r * 0.74, y: CGFloat(sin(angle)) * r * 0.74)
            }
            Text(preview).lineLimit(1).minimumScaleFactor(0.36)
                .font(.system(size: r * 0.32, weight: .semibold)).foregroundStyle(.white)
                .frame(width: r * 0.84, height: r * 0.84).background(Color.blue, in: Circle())
        }.frame(width: 2 * r, height: 2 * r).allowsHitTesting(false)
            .animation(.easeOut(duration: 0.1), value: picked)
    }

    private func key(_ i: Int) -> Int {
        left && (i % 5 == 0 || i % 5 == 4) ? i / 5 * 5 + 4 - i % 5 : i
    }

    /// Shift, Delete, the page switches and Return take the theme's special-key fill.
    private func action(_ key: Int) -> KeyboardAction {
        switch key {
        case 0: .keyboardType(.alphabetic)
        case 4: .backspace
        case 5: .keyboardType(.numeric)
        case 10: .shift(parent.keyboardContext.keyboardCase)
        case 19: .primary(.return)
        default: .character("a")
        }
    }

    private func cell(_ key: Int, _ labels: [String], look: SettingsSnapshot, w: CGFloat, h: CGFloat) -> some View {
        let context = parent.keyboardContext
        let isSpecial = [0, 4, 5, 10, 19].contains(key)
        let themed = isSpecial ? look.colorSettings.specialKeyFillColor : look.colorSettings.normalKeyFillColor
        var shown = hints ? labels : [labels[0]] + Array(repeating: "", count: 8)
        if key == 10, context.keyboardCase.isUppercasedOrCapslocked {
            shown[0] = "⇪"
        }
        return GoodTaigiKey(
            labels: shown,
            size: CGSize(width: max(1, w - 6), height: max(1, h - 9)),
            fontType: look.fontType,
            textColor: look.colorSettings.keyTextColor?.color ?? Color(.label),
            fill: themed?.color ?? action(key).standardButtonStyle(for: context).backgroundColor ?? .keyboardButtonBackground,
            cornerRadius: look.keyCornerRadius,
            borderWidth: look.keyBorderWidth,
            returnSymbol: ButtonImageProvider.returnKeySymbolName(for: parent.controllerContext.textDocumentProxy.returnKeyType),
        )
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
