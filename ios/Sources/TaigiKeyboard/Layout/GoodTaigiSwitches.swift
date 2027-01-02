import SwiftUI

/// The grid's switches (Settings › GoodTaigi) and the engine request they make. Held by the keyboard's
/// grid and by the layout editor's board, so both show the same keys, and by the Settings section and the
/// keyboard's settings panel, so both list the same rows.
struct GoodTaigiSwitches: DynamicProperty {
    @AppStorage("gridDigits", store: SharedSettings.sharedUserDefaults) var digits = false
    @AppStorage("gridWheel", store: SharedSettings.sharedUserDefaults) var wheel = true
    @AppStorage("gridTrail", store: SharedSettings.sharedUserDefaults) var trail = true
    @AppStorage("gridToneRing", store: SharedSettings.sharedUserDefaults) var toneRing = false
    @AppStorage("gridHints", store: SharedSettings.sharedUserDefaults) var hints = true
    @AppStorage("gridLetters", store: SharedSettings.sharedUserDefaults) var letters = true
    @AppStorage("gridPojDot", store: SharedSettings.sharedUserDefaults) private var dot = false
    @AppStorage("gridDialect", store: SharedSettings.sharedUserDefaults) private var dialect = false
    @AppStorage("gridConvert", store: SharedSettings.sharedUserDefaults) private var convert = false
    @AppStorage("gridTriples", store: SharedSettings.sharedUserDefaults) private var triples = true
    @AppStorage("gridTriangle", store: SharedSettings.sharedUserDefaults) private var triangle = true
    @AppStorage("gridNg", store: SharedSettings.sharedUserDefaults) private var directNg = true
    @AppStorage("gridNn", store: SharedSettings.sharedUserDefaults) private var directNn = true
    @AppStorage("gridM", store: SharedSettings.sharedUserDefaults) private var directM = true
    @AppStorage("gridDraw", store: SharedSettings.sharedUserDefaults) private var draw = true
    @AppStorage("gridTPSDialect", store: SharedSettings.sharedUserDefaults) private var tpsDialect = true
    @AppStorage("gridTPSNg", store: SharedSettings.sharedUserDefaults) private var tpsNg = false

    @AppStorage("gridFinalsTL", store: SharedSettings.sharedUserDefaults) private var tlFinals = ""
    @AppStorage("gridFinalsPOJ", store: SharedSettings.sharedUserDefaults) private var pojFinals = ""
    @AppStorage("gridFinalsTPS", store: SharedSettings.sharedUserDefaults) private var tpsFinals = ""
    @State private var pending = ""
    @State private var conflict = ""
    @State private var target = InputMode.tl

    private func stored(_ mode: InputMode) -> Binding<String> {
        switch mode {
        case .poj: $pojFinals
        case .tps: $tpsFinals
        default: $tlFinals
        }
    }

    // ng, nn, m, other finals by flick, other finals by drawing.
    private func profile(_ mode: InputMode) -> [Bool] {
        let bits = stored(mode).wrappedValue
        if bits.count == 5 {
            return bits.map { $0 == "1" }
        }
        if mode == .tps {
            return [tpsNg, false, false, tpsDialect, false]
        }
        return [directNg, directNn && !dialect, directM && !dialect, dialect, draw && !dialect]
    }

    var alertVisible: Binding<Bool> {
        Binding(get: { !conflict.isEmpty }, set: {
            if !$0 {
                conflict = ""
            }
        })
    }

    var explanation: String {
        conflict
    }

    func accept() {
        stored(target).wrappedValue = pending
    }

    private func option(_ mode: InputMode, _ index: Int) -> Binding<Bool> {
        Binding(get: { profile(mode)[index] }, set: { enabled in
            var values = profile(mode)
            values[index] = enabled
            let collisions = mode == .tps ? [2] : [1, 2]
            let blocked = enabled && values[3] && (index == 3 || collisions.contains(index)) ? collisions.filter { values[$0] } : []
            if enabled, index == 3 {
                values[4] = false
                for i in blocked {
                    values[i] = false
                }
            } else if enabled, index == 4 || !blocked.isEmpty {
                values[3] = false
            }
            let bits = values.map { $0 ? "1" : "0" }.joined()
            if blocked.isEmpty {
                stored(mode).wrappedValue = bits; return
            }
            target = mode
            pending = bits
            let pairs = blocked.map { i in
                if i == 1 {
                    return mode == .poj ? "ⁿ / ir, er, or" : "nn / er, ir, or"
                }
                return mode == .poj ? "m ↗ ior" : mode == .tps ? "ㆬ ↖ ㄧㆦ" : "m ↖ ioo"
            }
            conflict = pairs.joined(separator: "、") + " 仝位。欲換做這項無？別項照舊。"
        })
    }

    /// One switch as a settings row.
    struct Row: Identifiable {
        let id: String
        let label: String
        let isOn: Binding<Bool>
    }

    /// The rows of the Settings tab's section and the keyboard's settings panel, in order: what shows, extra
    /// flicks on the page keys, how finals are flicked, which finals come out, then tones.
    @MainActor
    func rows(_ lang: DisplayLanguageStore) -> [Row] {
        let mode = SharedSettings.shared.gridMode
        let prefix = mode == .tps ? "方音" : mode == .poj ? "POJ" : "TL"
        return [
            Row(id: "gridHints", label: lang.string(.layoutGridHints), isOn: $hints),
            Row(id: "gridWheel", label: lang.string(.layoutGridWheel), isOn: $wheel),
            Row(id: "gridTrail", label: lang.string(.layoutGridTrail), isOn: $trail),
            Row(id: "gridLetters", label: lang.string(.layoutGridLetters), isOn: $letters),
            Row(id: "gridDigits", label: lang.string(.layoutGridDigits), isOn: $digits),
            Row(id: "gridTriples", label: "iau · uai / oai  \(lang.string(.layoutGridTriples))", isOn: $triples),
            Row(id: "gridTriangle", label: lang.string(.layoutGridTriangle), isOn: $triangle),
            Row(id: "gridNg", label: prefix + " · " + lang.string(.layoutGridNg), isOn: option(mode, 0)),
            Row(id: "gridNn", label: prefix + " · nn / ⁿ 直掰", isOn: option(mode, 1)),
            Row(id: "gridM", label: prefix + " · m 直掰", isOn: option(mode, 2)),
            Row(id: "gridDraw", label: prefix + " · 其他韻母用手勢", isOn: option(mode, 4)),
            Row(id: "gridConvert", label: "en → ian  ·  TL e↗↓ enn", isOn: $convert),
            Row(id: "gridDialect", label: prefix + " · 其他韻母用掰的", isOn: option(mode, 3)),
            Row(id: "gridToneRing", label: lang.string(.layoutGridToneRing), isOn: $toneRing),
            // Shown in every mode, like the POJ section's rows.
            Row(id: "gridPojDot", label: lang.string(.layoutGridDot), isOn: $dot),
        ].filter { mode != .tps || !["gridLetters", "gridDraw", "gridNn"].contains($0.id) }
    }

    /// Key -1 asks for every key's labels. A bank `layout` leaves out is the engine's.
    func request(
        key: Int = -1,
        raw: String = "",
        mode: InputMode,
        isFullWidth: Bool,
        left: Bool = false,
        letterCase: Taigi_Engine_LetterCase = .lowercased,
        layout: GoodTaigiCustomLayout?,
    ) -> Taigi_Engine_GoodTaigiStroke {
        var s = Taigi_Engine_GoodTaigiStroke()
        s.key = Int32(key)
        s.raw = raw
        s.mode = mode.rawValue
        s.hanji = isFullWidth
        s.left = left
        s.letterCase = letterCase
        s.forceLowercaseNasalMarker = !SharedSettings.shared.isNasalMarkerUppercaseEnabled
        let values = profile(mode)
        s.dialect = values[3]
        s.rimeGestures = mode != .tps && values[4]
        s.directNn = mode != .tps && values[1]
        s.directM = values[2]
        s.keepEn = !convert
        s.letters = mode != .tps && letters
        s.digits = digits
        s.pojDot = mode == .poj && dot
        s.toneRing = toneRing
        s.hideTriples = !triples
        s.triangle = triangle
        s.directNg = values[0]
        if let layout {
            s.shortcuts = layout.customized(.quick) ?? []
            s.marks = layout.customized(.marks) ?? []
            s.ring = layout.customized(.ring) ?? []
            // Both tone banks travel together.
            if layout.customized(.openTones) != nil || layout.customized(.stoppedTones) != nil {
                s.tones = layout[.openTones] + layout[.stoppedTones]
            }
        }
        return s
    }
}
