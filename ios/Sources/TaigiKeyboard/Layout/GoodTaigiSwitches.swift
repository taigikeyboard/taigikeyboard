import SwiftUI

/// The grid's switches (Settings › GoodTaigi) and the engine request they make. Held by the keyboard's
/// grid and by the layout editor's board, so both show the same keys, and by the Settings section and the
/// keyboard's settings panel, so both list the same rows.
struct GoodTaigiSwitches: DynamicProperty {
    /// Whether English and numbers are flick pages too; the keyboard view reads it to pick the page.
    static let flickPagesKey = "gridPages"

    @AppStorage("gridDigits", store: SharedSettings.sharedUserDefaults) var digits = false
    @AppStorage("gridWheel", store: SharedSettings.sharedUserDefaults) var wheel = true
    @AppStorage("gridTrail", store: SharedSettings.sharedUserDefaults) var trail = false
    @AppStorage(Self.flickPagesKey, store: SharedSettings.sharedUserDefaults) private var flickPages = false
    @AppStorage("gridToneRing", store: SharedSettings.sharedUserDefaults) var toneRing = false
    @AppStorage("gridHints", store: SharedSettings.sharedUserDefaults) var hints = true
    @AppStorage("gridLetters", store: SharedSettings.sharedUserDefaults) var letters = false
    @AppStorage("gridPojDot", store: SharedSettings.sharedUserDefaults) private var dot = false
    @AppStorage("gridDialect", store: SharedSettings.sharedUserDefaults) private var dialect = false
    @AppStorage("gridConvert", store: SharedSettings.sharedUserDefaults) private var convert = true
    @AppStorage("gridTriples", store: SharedSettings.sharedUserDefaults) private var triples = true
    @AppStorage("gridTriangle", store: SharedSettings.sharedUserDefaults) private var triangle = false
    @AppStorage("gridNg", store: SharedSettings.sharedUserDefaults) private var directNg = false

    /// One switch as a settings row.
    struct Row: Identifiable {
        let id: String
        let label: String
        let isOn: Binding<Bool>
    }

    /// The rows of the Settings tab's section and the keyboard's settings panel, in order: what shows, which
    /// pages flick, extra flicks on the page keys, how finals are flicked, which finals come out, then tones.
    @MainActor
    func rows(_ lang: DisplayLanguageStore) -> [Row] {
        [
            Row(id: "gridHints", label: lang.string(.layoutGridHints), isOn: $hints),
            Row(id: "gridWheel", label: lang.string(.layoutGridWheel), isOn: $wheel),
            Row(id: "gridTrail", label: lang.string(.layoutGridTrail), isOn: $trail),
            Row(id: Self.flickPagesKey, label: lang.string(.layoutGridPages), isOn: $flickPages),
            Row(id: "gridLetters", label: lang.string(.layoutGridLetters), isOn: $letters),
            Row(id: "gridDigits", label: lang.string(.layoutGridDigits), isOn: $digits),
            Row(id: "gridTriples", label: "iau · uai / oai  \(lang.string(.layoutGridTriples))", isOn: $triples),
            Row(id: "gridTriangle", label: lang.string(.layoutGridTriangle), isOn: $triangle),
            Row(id: "gridNg", label: lang.string(.layoutGridNg), isOn: $directNg),
            Row(id: "gridConvert", label: "en → ian", isOn: $convert),
            Row(id: "gridDialect", label: lang.string(.layoutGridDialect), isOn: $dialect),
            Row(id: "gridToneRing", label: lang.string(.layoutGridToneRing), isOn: $toneRing),
            // Shown in every mode, like the POJ section's rows.
            Row(id: "gridPojDot", label: lang.string(.layoutGridDot), isOn: $dot),
        ]
    }

    /// Key -1 asks for every key's labels. A bank `layout` leaves out is the engine's.
    func request(
        key: Int = -1,
        page: Taigi_Engine_GoodTaigiPage = .taigi,
        raw: String = "",
        mode: InputMode,
        isFullWidth: Bool,
        left: Bool = false,
        letterCase: Taigi_Engine_LetterCase = .lowercased,
        layout: GoodTaigiCustomLayout?,
    ) -> Taigi_Engine_GoodTaigiStroke {
        var s = Taigi_Engine_GoodTaigiStroke()
        s.key = Int32(key)
        s.page = page
        s.raw = raw
        s.mode = mode.rawValue
        s.hanji = isFullWidth
        s.left = left
        s.letterCase = letterCase
        s.forceLowercaseNasalMarker = !SharedSettings.shared.isNasalMarkerUppercaseEnabled
        s.dialect = dialect
        s.keepEn = !convert
        s.letters = letters
        s.digits = digits
        s.pojDot = mode == .poj && dot
        s.toneRing = toneRing
        s.hideTriples = !triples
        s.triangle = triangle
        s.directNg = directNg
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
