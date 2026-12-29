import Foundation

// A user-made GoodTaigi layout: where the grid's keys sit and what each flick direction of its editable keys types.

/// The editable flick slots of the GoodTaigi grid. The raw value names the bank in a stored record;
/// Android `GoodTaigiSlotBank` uses the same names.
enum GoodTaigiSlotBank: String, CaseIterable, Codable {
    case quick, marks, openTones, stoppedTones, ring

    /// Slots of one layer: the tap, then the eight flicks clockwise from east (the engine's order).
    static let layerSlots = 9

    var titleKey: StringKey {
        switch self {
        case .quick: .layoutGridQuick
        case .marks: .layoutGridMarks
        case .openTones: .layoutGridOpen
        case .stoppedTones: .layoutGridStopped
        case .ring: .layoutGridRing
        }
    }

    var isTone: Bool {
        self == .openTones || self == .stoppedTones
    }

    /// The grid key the slots belong to. The shortcut wheel opens from the shortcut key.
    var key: Int {
        switch self {
        case .openTones, .stoppedTones: 16
        case .quick, .ring: 17
        case .marks: 18
        }
    }

    /// The shortcut wheel has one layer; every other bank a second one, for a held key.
    var layers: Int {
        self == .ring ? 1 : 2
    }

    var slotCount: Int {
        layers * Self.layerSlots
    }

    /// The shortcut wheel's centre is the key itself.
    func isEditable(_ slot: Int) -> Bool {
        self != .ring || slot != 0
    }

    /// A tone slot holds a tone code, or text behind one of these: typed as it is, or as a shortcut.
    static let textPrefix = "@"
    static let shortcutPrefix = "#"

    /// What the editor's tray offers.
    static let punctuation = "-!?,.、：；…—「」『』（）《》〈〉～⋯/@&<>".map(String.init) + ["（）", "「」", "〈〉", "《》"]
    static let toneCodes = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "--", "␣"]
    static let commands = ["斷候選", "↻"]

    /// `values` with each text the user typed (until 2026-12 the editor had a field for it) back at the
    /// slot's default. The built-in contents stay wherever they were moved, and so do the emptied slots.
    func withoutTypedText(_ values: [String]) -> [String] {
        let offered = switch self {
        case .quick, .ring: Self.commands
        case .marks: Self.punctuation
        case .openTones, .stoppedTones: Self.toneCodes + Self.commands.map { Self.shortcutPrefix + $0 }
        }
        let defaults = defaults
        let known = Set(offered + defaults + [""])
        return zip(values, defaults).map { known.contains($0) ? $0 : $1 }
    }

    /// A slot's value as shown, without a tone bank's prefix.
    func label(of value: String) -> String {
        let hasPrefix = isTone && [Self.textPrefix, Self.shortcutPrefix].contains(String(value.prefix(1)))
        return hasPrefix ? String(value.dropFirst()) : value
    }

    /// What the engine types while nothing is customized.
    var defaults: [String] {
        let offset = Self.allCases.prefix { $0 != self }.reduce(0) { $0 + $1.slotCount }
        return Array(Self.engineDefaults.dropFirst(offset).prefix(slotCount))
    }

    /// Whether the engine named its defaults. Without them nothing tells a customized slot from a built-in one,
    /// so stored slots must be left as they are.
    static var hasDefaults: Bool {
        allCases.allSatisfy { $0.defaults.count == $0.slotCount }
    }

    /// Every bank's default slots, in `allCases` order.
    private static let engineDefaults: [String] = {
        var request = Taigi_Engine_GoodTaigiStroke()
        request.key = -1
        return RustEngineBridge.goodTaigi(request)?.defaults ?? []
    }()
}

/// The GoodTaigi grid with its keys moved and its editable slots assigned by the user. Android `GoodTaigiCustomLayout.kt`
/// stores the same record.
struct GoodTaigiCustomLayout: StoredLayout, Hashable {
    static let fileName = "user_goodtaigi_layouts.json"

    private(set) var id: UUID
    var name: String
    /// The input modes it shows in.
    var use: LayoutUse
    /// The customized banks by name; one that types what the engine does by default is absent, so
    /// it follows the engine.
    private var slots: [String: [String]]
    /// Absent while the keys are where the built-in grid has them.
    private var arrangement: GoodTaigiArrangement?

    init(id: UUID = UUID(), name: String = "", use: LayoutUse = .universal) {
        self.id = id
        self.name = name
        self.use = use
        slots = [:]
    }

    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        // A shared link's record has no id: the decoder supplies a new one (`CustomLayoutLink`).
        if let newId = decoder.userInfo[CustomLayout.newIdUserInfoKey] as? UUID {
            id = newId
        } else {
            id = try container.decode(UUID.self, forKey: .id)
        }
        name = try container.decode(String.self, forKey: .name)
        use = try container.decode(LayoutUse.self, forKey: .use)
        slots = try container.decode([String: [String]].self, forKey: .slots)
        arrangement = try container.decodeIfPresent(GoodTaigiArrangement.self, forKey: .arrangement)
    }

    var keyArrangement: GoodTaigiArrangement {
        get { arrangement ?? .standard }
        set { arrangement = newValue == .standard ? nil : newValue }
    }

    /// Whether a decoded record can be shown: each bank it holds is complete and its keys are well placed.
    var isValid: Bool {
        keyArrangement.isValid && GoodTaigiSlotBank.allCases.allSatisfy { bank in
            slots[bank.rawValue].map { $0.count == bank.slotCount } ?? true
        }
    }

    /// The bank as customized; nil while it is the engine's.
    func customized(_ bank: GoodTaigiSlotBank) -> [String]? {
        slots[bank.rawValue]
    }

    subscript(bank: GoodTaigiSlotBank) -> [String] {
        get { customized(bank) ?? bank.defaults }
        set { slots[bank.rawValue] = newValue == bank.defaults ? nil : newValue }
    }

    /// This layout with every bank's `GoodTaigiSlotBank.withoutTypedText`.
    func withoutTypedText() -> GoodTaigiCustomLayout {
        var copy = self
        for bank in GoodTaigiSlotBank.allCases {
            if let values = customized(bank) {
                copy[bank] = bank.withoutTypedText(values)
            }
        }
        return copy
    }

    /// A valid layout read from a shared link (`CustomLayoutLink`), cleaned the way the editor would have
    /// stored it: the name as a regular layout's (`CustomLayout.importedName`), only the known banks, and in
    /// each only contents the editor offers (`withoutTypedText`), the wheel's centre being the engine's.
    func imported() -> GoodTaigiCustomLayout {
        var copy = GoodTaigiCustomLayout(id: id, name: CustomLayout.importedName(name), use: use)
        copy.keyArrangement = keyArrangement
        for bank in GoodTaigiSlotBank.allCases {
            guard let values = customized(bank) else { continue }
            var cleaned = bank.withoutTypedText(values)
            for slot in cleaned.indices where !bank.isEditable(slot) {
                cleaned[slot] = bank.defaults[slot]
            }
            copy[bank] = cleaned
        }
        return copy
    }

    /// The layout in `layouts` with `selectedId`, while `inputMode` is a mode it shows in; elsewhere the
    /// built-in grid shows.
    static func active(in layouts: [GoodTaigiCustomLayout], selectedId: UUID?, inputMode: InputMode) -> GoodTaigiCustomLayout? {
        guard let selectedId else { return nil }
        return layouts.first { $0.id == selectedId && $0.use.shows(in: inputMode) }
    }

    /// This layout under a new id and `name` — what the Duplicate card action saves.
    func duplicated(named name: String) -> GoodTaigiCustomLayout {
        var copy = self
        copy.id = UUID()
        copy.name = name
        return copy
    }
}

extension LayoutUse {
    /// Whether a GoodTaigi layout with this use shows in `inputMode`; English shows no grid.
    func shows(in inputMode: InputMode) -> Bool {
        switch self {
        case .universal: inputMode == .tl || inputMode == .poj
        case .tl: inputMode == .tl
        case .poj: inputMode == .poj
        case .tps: inputMode == .tps
        }
    }

    /// The Taigi modes a layout with this use shows in.
    var modes: [InputMode] {
        [.tl, .poj, .tps].filter(shows(in:))
    }

    /// The script a GoodTaigi card with this use pictures: its own, or the current one's.
    func cardMode(current: InputMode) -> InputMode {
        switch self {
        case .universal: LayoutScript(inputMode: current).inputMode
        case .tl: .tl
        case .poj: .poj
        case .tps: .tps
        }
    }

    /// The use a GoodTaigi layout takes from this one: itself, or for universal the script of `current`,
    /// the romanization mode used last.
    func goodTaigiUse(current: InputMode) -> LayoutUse {
        guard self == .universal else { return self }
        return cardMode(current: current) == .poj ? .poj : .tl
    }
}
