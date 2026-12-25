import KeyboardKit
import SwiftUI

struct GoodTaigiGrid: View {
    let parent: TaigiKeyboardView
    let mode: InputMode
    let page: Taigi_Engine_GoodTaigiPage
    /// The width of the other layouts' punctuation, not the lead script: 文/A flips only the width
    /// where each candidate carries both scripts, and TPS is always full-width.
    let isFullWidth: Bool
    let left: Bool
    let suggestions: [AutocompleteSuggestion]
    @State private var choosing = false
    @State private var focused = 0
    @State private var edge = 0
    @State private var pageTurn: Task<Void, Never>?
    @State private var repeatRaw = ""
    /// The text before the caret when a key that can hold ↻ was last released with nothing composed.
    @State private var committed = ""
    /// Steps from the end of the preedit back to the caret. An edit at the caret leaves it as is.
    @State private var caretFromEnd = 0
    @State private var tracking = false
    @State private var holdTimer: Task<Void, Never>?
    /// The hold of Delete or of the emoji key.
    @State private var keyHold: Task<Void, Never>?
    /// The held key has already acted, so its release does nothing more.
    @State private var hasActedOnHold = false
    private let switches = GoodTaigiSwitches()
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
    @State private var touching = false
    @State private var petals: [String] = []
    @State private var picked = 0
    @State private var preview = ""
    @State private var position = CGPoint.zero
    /// The touch as the English and number pages show it; it outlives the release by a moment.
    @State private var flick: GoodTaigiFlick?
    @State private var flickDismissal: Task<Void, Never>?
    @Environment(\.candidateTheme) private var candidateTheme
    @Binding var selection: Int
    @State private var moved = 0

    private var raw: String {
        parent.composingManager.rawInput
    }

    /// Whether 文/A could flip anything: not under Romanization Only, TPS or English, where the other layouts drop the key.
    private var isScriptToggleAvailable: Bool {
        parent.keyboardContext.candidateDisplayMode.allowsSwapToggle && mode != .tps && mode != .english
    }

    /// The keys as the custom layout shown places them. The English page keeps those of the layout it was
    /// entered from, so its function keys do not move.
    private var arrangement: GoodTaigiArrangement {
        let settings = SharedSettings.shared
        return settings.goodTaigiLayout(for: mode == .english ? settings.lastTaigiInputMode : mode)?.keyArrangement ?? .standard
    }

    private var letterCase: Taigi_Engine_LetterCase {
        switch parent.keyboardContext.keyboardCase {
        case .capsLocked: .capsLocked
        case .uppercased: .uppercased
        default: .lowercased
        }
    }

    private func request(_ key: Int) -> Taigi_Engine_GoodTaigiStroke {
        switches.request(
            key: key,
            page: page,
            raw: raw,
            mode: mode,
            isFullWidth: isFullWidth,
            left: left,
            letterCase: letterCase,
            layout: SharedSettings.shared.goodTaigiLayout(for: mode),
        )
    }

    var body: some View {
        let labels = RustEngineBridge.goodTaigi(request(-1))?.labels ?? []
        let look = parent.settings.snapshot(for: parent.keyboardContext.colorScheme)
        // Fill and text together or neither: a theme without a callout color keeps the adaptive look.
        let callout = look.colorSettings.calloutFill == nil ? nil : parent.calloutStyle.themed(by: look.colorSettings)
        let highlight = look.colorSettings.goodTaigiHighlight
        let isLight = look.colorSettings.keyTextColor?.isDark ?? (parent.keyboardContext.colorScheme == .light)
        let arrangement = arrangement
        let joinsSpace = page == .english && arrangement.joinsEnglishSpace
        GeometryReader { proxy in
            let w = proxy.size.width / 5
            let h = proxy.size.height / 4
            ZStack(alignment: .topLeading) {
                ForEach(0 ..< GoodTaigiKeys.count, id: \.self) { i in
                    let key = arrangement.key(at: i, left: left, page: page)
                    let isJoinedSpace = joinsSpace && key == GoodTaigiKeys.space
                    // The upper place of a joined space key is covered by the lower one.
                    if labels.count == 180, let k = key, !isJoinedSpace || GoodTaigiKeys.row(i) == GoodTaigiKeys.row(arrangement.place(of: GoodTaigiKeys.space)) {
                        cell(k, Array(labels[k * 9 ..< k * 9 + 9]), look: look, w: w, h: isJoinedSpace ? 2 * h : h)
                            .overlay {
                                if page == .taigi, k == 0 && switches.letters || k == 5 && switches.digits {
                                    RoundedRectangle(cornerRadius: look.keyCornerRadius).fill(highlight.fill.opacity(0.09))
                                }
                            }
                            .position(x: (CGFloat(i % 5) + 0.5) * w, y: (CGFloat(i / 5) + (isJoinedSpace ? 0 : 0.5)) * h)
                    }
                }
                if touching, choosing {
                    candidatePanel(w, h, callout: callout, mark: highlight.fill)
                } else if touching, tracking {
                    ZStack {
                        floating(RoundedRectangle(cornerRadius: 10), callout: callout)
                        ForEach(1 ..< 30, id: \.self) { i in
                            Rectangle().fill(callout?.foregroundColor.opacity(0.6) ?? Color.secondary).frame(width: 1, height: h * (i % 5 == 0 ? 0.38 : 0.20))
                                .offset(x: (CGFloat(i) - 15) * w * 4.6 / 30)
                        }
                        Capsule().fill(highlight.fill).frame(width: 4, height: h * 0.52).offset(x: position.x - w * 2.5)
                    }.frame(width: w * 4.7, height: h * 0.64).position(x: w * 2.5, y: max(h / 2, position.y))
                } else if page != .taigi {
                    if let flick, let place = (0 ..< GoodTaigiKeys.count).first(where: { arrangement.key(at: $0, left: left, page: page) == flick.key }) {
                        GoodTaigiFlickBubbleView(
                            flick: flick,
                            cell: CGRect(x: CGFloat(place % 5) * w, y: CGFloat(place / 5) * h, width: w, height: h),
                            margin: Self.keyMargin,
                            // The top row's upward flick opens over the candidate bar.
                            bounds: CGRect(x: 0, y: -candidateTheme.height, width: 5 * w, height: 4 * h + candidateTheme.height),
                            callout: callout,
                            highlight: highlight,
                            fontType: look.fontType,
                        )
                    }
                } else if touching, !preview.isEmpty {
                    if switches.wheel, petals.count == 9, petals.dropFirst().contains(where: { !$0.isEmpty }) {
                        let cell = CGSize(width: w, height: h)
                        let touch = CGPoint(x: position.x, y: position.y + h)
                        wheelView(GoodTaigiWheel.radius(cell), style: look.goodTaigiWheelStyle, callout: callout, highlight: highlight)
                            .position(GoodTaigiWheel.center(touch: touch, cell: cell, top: -candidateTheme.height))
                    } else {
                        Text(preview).font(.title3).padding(10).background(highlight.fill, in: Capsule())
                            .foregroundStyle(highlight.text).position(position)
                    }
                }
            }
            .overlay {
                GoodTaigiTouchSurface(
                    // By the key text, not the color scheme: a custom theme looks the same in both.
                    trailColor: switches.trail ? (isLight ? GoodTaigiTrail.onLightKeys : GoodTaigiTrail.onDarkKeys).color : nil,
                    keepsCurrent: { choosing || tracking },
                ) { event in
                    switch event {
                    case let .changed(samples):
                        touching = true
                        update(samples, w, h, false)
                    case let .ended(samples):
                        update(samples, w, h, true)
                        resetContact()
                    case .cancelled:
                        resetContact()
                    }
                }
            }
        }
        .onChange(of: mode) { _, _ in resetContact(); flick = nil; finishMark(false); clear() }
        .onChange(of: page) { _, _ in resetContact(); flick = nil; finishMark(false); clear() }
        .onDisappear { resetContact(); finishMark(false) }
    }

    /// The face of the wheel or the ruler: the key popup's colors and edge, so it stands out from keys
    /// of the same fill.
    @ViewBuilder
    private func floating(_ shape: some Shape, callout: KeyboardCalloutStyle?) -> some View {
        if let callout {
            shape.fill(callout.backgroundColor)
                .shadow(color: callout.borderColor, radius: 0.4)
                .shadow(color: callout.shadowColor, radius: callout.shadowRadius)
        } else {
            shape.fill(.regularMaterial)
        }
    }

    private func candidatePanel(_ w: CGFloat, _ h: CGFloat, callout: KeyboardCalloutStyle?, mark: Color) -> some View {
        let first = focused / 16 * 16
        return ZStack(alignment: .topLeading) {
            callout?.backgroundColor ?? Color(uiColor: .systemGray6)
            ForEach(0 ..< 16, id: \.self) { j in
                if suggestions.indices.contains(first + j) {
                    Text(suggestions[first + j].text).font(.callout).lineLimit(1).minimumScaleFactor(0.5)
                        .foregroundStyle(callout?.foregroundColor ?? Color.primary)
                        .frame(width: w * 1.25, height: h)
                        .overlay(alignment: .bottom) {
                            if focused == first + j {
                                Circle().fill(mark).frame(width: 7, height: 7).padding(.bottom, 4)
                            }
                        }
                        .position(x: (CGFloat(j % 4) + 0.5) * w * 1.25, y: (CGFloat(j / 4) + 0.5) * h)
                }
            }
        }.frame(width: w * 5, height: h * 4)
    }

    private func aim(_ value: GoodTaigiTouch, _ w: CGFloat, _ h: CGFloat) {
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

    /// The candidates of the preedit as it is now. The list on screen follows a key press later, so
    /// a quick next key would act on the previous one.
    private func currentSuggestions() -> [AutocompleteSuggestion] {
        guard !raw.isEmpty, let service = parent.services.autocompleteService as? TaigiAutocompleteService else {
            // Without a preedit only next-word rows count, never what is left of the last word.
            return parent.autocompleteContext.suggestions.filter { $0.additionalInfo["consumedBytes"] == nil }
        }
        return service.buildContinuousSuggestions(from: parent.composingManager.fetchContinuousCandidates())
    }

    private func resetContact() {
        choosing = false
        edge = 0
        pageTurn?.cancel()
        pageTurn = nil
        holdTimer?.cancel()
        holdTimer = nil
        keyHold?.cancel()
        keyHold = nil
        tracking = false
        touching = false
        stroke = nil
        preview = ""
        if flick != nil {
            flickDismissal?.cancel()
            flickDismissal = Task { @MainActor in
                do { try await Task.sleep(nanoseconds: GoodTaigiFlickBubble.lingerMs * 1_000_000) } catch { return }
                guard !Task.isCancelled else { return }
                flick = nil
            }
        }
    }

    /// Shows the touch on an English or number page. A cross stays open while the finger rests on its key.
    private func showFlick(_ key: Int32, _ result: Taigi_Engine_GoodTaigiResult) {
        guard page != .taigi else { return }
        flickDismissal?.cancel()
        let slot = Int(result.picked)
        flick = GoodTaigiFlick(key: Int(key), slot: slot, labels: result.labels, isExpanded: slot == 0 && flick?.isExpanded == true)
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

    private func wheelView(
        _ r: CGFloat,
        style: GoodTaigiWheelStyle,
        callout: KeyboardCalloutStyle?,
        highlight: (fill: Color, text: Color),
    ) -> some View {
        ZStack {
            if style != .beads {
                floating(Circle(), callout: callout)
            }
            if style == .sector {
                ForEach(1 ..< 9, id: \.self) { i in
                    GoodTaigiWheelSector(slot: i).fill(i == picked ? highlight.fill : Color.clear)
                }
                GoodTaigiWheelSpokes().stroke((callout?.foregroundColor ?? Color.primary).opacity(0.15), lineWidth: 1)
            }
            ForEach(1 ..< 9, id: \.self) { i in
                let angle = Double(i - 1) * Double.pi / 4
                let hasLabel = !petals[i].trimmingCharacters(in: .whitespaces).isEmpty
                Text(petals[i]).lineLimit(1).minimumScaleFactor(0.4)
                    .font(.system(size: r * 0.2, weight: .medium))
                    .foregroundStyle(i == picked ? highlight.text : callout?.foregroundColor ?? Color.primary)
                    .frame(width: r * 0.46, height: r * 0.46)
                    .background(i == picked && style != .sector ? highlight.fill : Color.clear, in: Circle())
                    .background {
                        if style == .beads, hasLabel {
                            floating(Circle(), callout: callout)
                        }
                    }
                    .offset(x: CGFloat(cos(angle)) * r * 0.74, y: CGFloat(sin(angle)) * r * 0.74)
            }
            Text(preview).lineLimit(1).minimumScaleFactor(0.36)
                .font(.system(size: r * 0.32, weight: .semibold)).foregroundStyle(highlight.text)
                .frame(width: r * 0.84, height: r * 0.84).background(highlight.fill, in: Circle())
        }.frame(width: 2 * r, height: 2 * r).allowsHitTesting(false)
            .animation(.easeOut(duration: 0.1), value: picked)
    }

    /// Deletes again and again while Delete is held, at KeyboardKit's own pace
    /// (`GestureButtonDefaults.repeatDelay`, `GestureButtonTimer`), as on the other layouts.
    private func startDeleteRepeat() {
        keyHold?.cancel()
        let generation = parent.composingManager.currentGeneration
        var delete = Taigi_Engine_GoodTaigiResult()
        delete.action = "delete"
        keyHold = Task { @MainActor in
            var delay: UInt64 = 500_000_000
            while true {
                do { try await Task.sleep(nanoseconds: delay) } catch { return }
                // The generation changes with the input field: a hold never deletes in the next one.
                guard !Task.isCancelled, parent.composingManager.currentGeneration == generation else { return }
                hasActedOnHold = true
                apply(delete)
                delay = 100_000_000
            }
        }
    }

    /// Switches to the next keyboard once the emoji key is held: the grid has no globe key. A finger
    /// that has moved off the tap is no hold.
    private func startKeyboardSwitch() {
        keyHold?.cancel()
        keyHold = Task { @MainActor in
            do { try await Task.sleep(nanoseconds: 500_000_000) } catch { return }
            guard !Task.isCancelled, let path = stroke?.path, path.suffix(3).dropLast().allSatisfy({ abs($0) < 18 }) else { return }
            hasActedOnHold = true
            // As before a script switch: leaving the keyboard resets the composition.
            (parent.services.actionHandler as? ActionHandler)?.commitCompositionForSpaceFlick()
            parent.onNextKeyboard()
        }
    }

    /// Turns to another keyboard page. KeyboardKit's action does it on press, and a stroke only has
    /// a release to send.
    private func show(_ type: Keyboard.KeyboardType) {
        parent.keyboardContext.keyboardType = type
    }

    /// Switches the script and shows its letters. The composition is the old script's: it is
    /// committed first, as before a space-bar flick, or the mode change would drop it.
    private func showLetters(in newMode: InputMode, _ handler: ActionHandler) {
        if newMode != mode {
            handler.commitCompositionForSpaceFlick()
            parent.switchInputMode(to: newMode)
        }
        if page == .number {
            show(.alphabetic)
        }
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

    /// The image the other layouts draw on the same key.
    private func image(_ key: Int) -> Image? {
        let context = parent.keyboardContext
        return switch key {
        case 4, 10: action(key).standardButtonImage(for: context)
        case 9: Image(latinSystemName: ButtonImageProvider.translateSymbolName(for: context))
        case 15: KeyboardAction.keyboardType(.emojis).standardButtonImage(for: context)
        // The action symbol stays while composing.
        case 19: Image(latinSystemName: ButtonImageProvider.returnKeySymbolName(for: parent.controllerContext.textDocumentProxy.returnKeyType))
        default: nil
        }
    }

    /// The space around a key inside its cell.
    private static let keyMargin = CGSize(width: 3, height: 4.5)

    private func cell(_ key: Int, _ labels: [String], look: SettingsSnapshot, w: CGFloat, h: CGFloat) -> some View {
        let context = parent.keyboardContext
        let isSpecial = [0, 4, 5, 10, 19].contains(key)
        let isPressed = page != .taigi && flick?.key == key
        let themeFill = isSpecial ? look.colorSettings.specialKeyFillColor : look.colorSettings.normalKeyFillColor
        let pressedFill = isPressed ? themeFill?.pressedKeyFill : nil
        let themed = pressedFill ?? themeFill
        // 文/A keeps its place in the grid but shows nothing where it could flip nothing.
        let isBlank = key == 9 && !isScriptToggleAvailable
        let empty = Array(repeating: "", count: 8)
        let standard = action(key).standardButtonStyle(for: context)
        // KeyboardKit's own fill brings its text color: an active Shift is white in dark mode too. A theme's fill does not.
        let adaptiveText = (themed == nil ? standard.foregroundColor : nil) ?? Color(.label)
        return GoodTaigiKey(
            labels: isBlank ? [""] + empty : (switches.hints ? labels : [labels[0]] + empty),
            tapImage: isBlank ? nil : image(key),
            size: CGSize(width: max(1, w - 2 * Self.keyMargin.width), height: max(1, h - 2 * Self.keyMargin.height)),
            fontType: look.fontType,
            fontScale: look.keyFontSizeScale,
            textColor: look.colorSettings.keyTextColor?.color ?? adaptiveText,
            fill: themed?.color ?? standard.backgroundColor ?? .keyboardButtonBackground,
            cornerRadius: look.keyCornerRadius,
            borderWidth: look.keyBorderWidth,
            // KeyboardKit's pressed fill hardly shows on these keys, and a see-through theme has none.
            isDimmed: isPressed && pressedFill == nil,
        )
        // KeyboardKit's emoji asset has a dark variant that must follow the theme, as on the other layouts.
        .environment(
            \.colorScheme,
            (key == 15 ? TaigiKeyboardView.emojiAssetColorScheme(for: .keyboardType(.emojis), colors: look.colorSettings) : nil)
                ?? context.colorScheme,
        )
        // Outside the emoji key's color scheme, so every key casts the same shadow. KeyboardKit cuts
        // the key's shape out of it: nothing shows through a see-through key.
        .background {
            Keyboard.ButtonShadow()
                .keyboardButtonStyle(.init(cornerRadius: look.keyCornerRadius, shadow: look.themeKeyShadow ?? standard.shadow))
        }
    }

    /// When the engine opens the hold of a key (`good_taigi.rs` `hold_ms`), in milliseconds.
    private static func holdMs(_ key: Int32) -> Int32 {
        switch key {
        case 7, 8, 11 ... 13: 190
        case 16 ... 18: 260
        default: 300
        }
    }

    /// Whether a path sample (x, y, time) lies on the center of its key, where a finger holds.
    private static func isAtCenter(_ sample: some Sequence<Int32>) -> Bool {
        sample.prefix(2).allSatisfy { abs($0) < 18 }
    }

    /// Whether the last `newSamples` brought the finger back to the center, where its hold starts over.
    private static func isBackAtCenter(_ path: [Int32], newSamples: Int) -> Bool {
        let recent = path.suffix(3 * (newSamples + 1))
        return isAtCenter(recent.suffix(3))
            && stride(from: recent.startIndex, to: recent.endIndex, by: 3).contains { !isAtCenter(recent[$0 ..< $0 + 3]) }
    }

    private func update(_ samples: [GoodTaigiTouch], _ w: CGFloat, _ h: CGFloat, _ ended: Bool) {
        guard w > 0, h > 0, let value = samples.last else { return }
        func index(_ p: CGPoint) -> Int {
            let i = min(3, max(0, Int(p.y / h))) * 5 + min(4, max(0, Int(p.x / w)))
            return arrangement.key(at: i, left: left, page: page) ?? -1
        }
        if stroke == nil {
            flick = nil
            start = value.time
            moved = 0
            let k = index(value.startLocation)
            let secondMark = k == pendingKey && pendingMark != nil
            finishMark(!secondMark)
            // A blank 文/A key and the place of a removed emoji key take no touch.
            guard k >= 0, k != 9 || isScriptToggleAvailable else { return }
            var s = request(k)
            if secondMark {
                s.previous = k == 5 ? "@double" : "@mark"
            } else if k == landing, GoodTaigiKeys.continuesStroke(k, endpoint: endpoint), value.time.timeIntervalSince(last) < 0.38, history.last?.1 == raw || (endpoint == "@again" && repeatRaw == raw) {
                s.previous = endpoint
            }
            stroke = s
            hasActedOnHold = false
            if k == 4 {
                startDeleteRepeat()
            } else if k == 15 {
                startKeyboardSwitch()
            }
        }
        guard var s = stroke else { return }
        for sample in samples {
            s.path += [Int32(100 * sample.translation.width / w), Int32(100 * sample.translation.height / h),
                       Int32(sample.time.timeIntervalSince(start) * 1000)]
        }
        stroke = s
        let onset = page == .taigi && ((1 ... 3).contains(s.key) || s.key == 6) && s.previous.isEmpty
        if !ended, onset || s.path.count == 3 || !choosing && Self.isBackAtCenter(s.path, newSamples: samples.count) {
            holdTimer?.cancel()
            // A frame's margin: a sample from before the hold, delivered after it, would close the layer again.
            let expands = page != .taigi && GoodTaigiKeys.isCharacter(Int(s.key))
            // The engine's `NG_PAUSE_CENTER_MS` and `NG_PAUSE_FLICKED_MS`.
            let onsetMs: Int32 = Self.isAtCenter(s.path.suffix(3)) ? 205 : 140
            let delay = onset ? onsetMs : expands ? GoodTaigiFlickBubble.expandMs : Self.holdMs(s.key) + 20
            holdTimer = Task { @MainActor in
                do { try await Task.sleep(nanoseconds: UInt64(delay) * 1_000_000) } catch { return }
                // Cancelled after the sleep, while the main thread was busy: that contact is over.
                guard !Task.isCancelled, var sample = stroke, sample.path.count >= 3 else { return }
                let coords = Array(sample.path.suffix(3))
                guard onset || Self.isAtCenter(coords) else { return }
                sample.path += [coords[0], coords[1], coords[2] + delay]
                if let held = RustEngineBridge.goodTaigi(sample) {
                    petals = held.labels
                    picked = Int(held.picked)
                    tracking = held.action == "cursor"
                    if held.action == "choose", raw == sample.raw {
                        aim(value, w, h)
                    }
                    preview = held.preview
                    showFlick(s.key, held)
                    if expands, switches.wheel {
                        // The engine's center is a circle inside the hold's square: a finger in a corner has flicked.
                        flick?.isExpanded = held.picked == 0
                    }
                }
            }
        }
        var input = s
        if s.previous == "@quick", let prior = history.last {
            input.raw = prior.0
        }
        if ended, s.key == GoodTaigiKeys.tone || s.key == GoodTaigiKeys.shortcut {
            // Read at the release: at the touch the host may still show the previous key's composition.
            // The second of two taps still means the text before the first, which may be composed by now.
            if raw.isEmpty {
                committed = String((parent.controllerContext.textDocumentProxy.documentContextBeforeInput ?? "").suffix(GoodTaigiKeys.committedLookbehind))
            }
            if input.raw.isEmpty {
                input.committed = committed
            }
        }
        guard let result = RustEngineBridge.goodTaigi(input) else { stroke = nil; preview = ""; return }
        if ended, value.time.timeIntervalSince(start) < 0.3 {
            // A quick tap whose release waited behind the hold timer is no hold.
            choosing = false
        }
        if result.action == "choose" || choosing {
            if raw == s.raw {
                aim(value, w, h)
            }
            if ended {
                let pick = focused
                let current = currentSuggestions()
                let valid = choosing && raw == s.raw && suggestions.indices.contains(pick) && current.indices.contains(pick)
                    && current[pick].text == suggestions[pick].text && current[pick].subtitle == suggestions[pick].subtitle
                resetContact()
                if valid {
                    clear()
                    parent.onSuggestionTap(current[pick])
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
                    if let handler = parent.services.actionHandler as? ActionHandler {
                        handler.clearSpaceMarks()
                        handler.nextWordController.resetAndClearUI()
                    }
                    parent.controllerContext.textDocumentProxy.adjustTextPosition(byCharacterOffset: change)
                }
                moved = steps
            }
        }
        petals = result.labels
        picked = Int(result.picked)
        preview = result.preview
        showFlick(s.key, result)
        if ended {
            resetContact()
            last = value.time
            let isInsideRows = (0 ..< 4 * h).contains(value.location.y)
            landing = GoodTaigiKeys.hasLanding(Int(s.key), isInsideRows: isInsideRows) ? index(value.location) : -1
            guard raw == s.raw, !hasActedOnHold else { return }
            let digit = s.key == 5 && s.digits && result.endpoint == "@double"
            let mark = page == .taigi && s.key == 18 && s.previous != "@mark" && s.marks.dropFirst(9).contains(where: { !$0.isEmpty })
            if digit || mark,
               value.time.timeIntervalSince(start) * 1000 < Double(Self.holdMs(s.key)),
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
        case "abc": showLetters(in: .english, handler)
        case "taigi":
            showLetters(in: mode == .english ? parent.settings.lastTaigiInputMode : mode, handler)
        case "numbers": show(.numeric)
        case "shift": handler.handle(.shift(parent.keyboardContext.keyboardCase))
        case "emoji": show(.emojis)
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
        case "direct": handler.performInputEvent { handler.commitCompositionWithoutTrailingSpace() }
        case "translate": parent.onTranslateToggle()
        case "space": handler.handle(.space)
        case "cursor":
            break
        case "next":
            let current = currentSuggestions()
            if !current.isEmpty {
                history.removeAll()
                selection = (selection + 1) % current.count
            } else {
                handler.handle(.space)
            }
        case "enter":
            defer { selection = 0 }
            let current = raw.isEmpty ? [] : currentSuggestions()
            if current.indices.contains(selection) {
                parent.onSuggestionTap(current[selection])
            } else {
                handler.handle(.primary(.return))
            }
        case "punctuation", "character": handler.handle(.character(r.preview))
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
                    handler.recordExternalCommitAfterComposition(r.literal)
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
        // 斷 with nothing to split keeps its endpoint: a second tap opens the second shortcuts.
        if raw.isEmpty, r.action != "split" {
            clear()
        }
    }
}
