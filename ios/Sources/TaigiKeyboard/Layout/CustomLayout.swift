import Foundation

// A user-made layout: a built-in romanization or TPS key table with its keys rearranged.

/// The script of the key table a custom layout was made from — Lohankha and the MOE layouts have
/// different TL and POJ tables (`TaigiLayouts.Alphabetic.table`).
enum LayoutScript: String, Codable {
    case tl
    case poj

    /// POJ for `.poj`; TL for every other mode (English and TPS never pick a romanization table).
    init(inputMode: InputMode) {
        self = inputMode == .poj ? .poj : .tl
    }

    var inputMode: InputMode {
        switch self {
        case .tl: .tl
        case .poj: .poj
        }
    }
}

/// Where a custom layout shows: in both Tâi-lô and Pe̍h-ōe-jī, in one of them, or in Phonetic
/// Symbols (a TPS layout). Chosen when the layout is created; editing a romanization layout can
/// change it among the romanization uses on save. A TPS layout stays TPS.
enum LayoutUse: String, CaseIterable, Codable {
    case tl, poj, tps, universal

    /// The uses a romanization layout can take.
    static let romanization: [LayoutUse] = [.tl, .poj, .universal]

    /// The uses a GoodTaigi layout can take. Its keys are a fixed set that differs between the scripts, so
    /// none is universal; one saved as universal before 2026-12-27 still shows in both romanizations.
    static let goodTaigi: [LayoutUse] = [.tl, .poj, .tps]

    var nameKey: StringKey {
        switch self {
        case .universal: .layoutCommonLayoutsSection
        case .tl: .layoutTlLayoutsSection
        case .poj: .layoutPojLayoutsSection
        case .tps: .settingsTpsMode
        }
    }

    /// The script this use lays the keys out in; nil for universal, which keeps the layout's, and
    /// for TPS, whose one table serves no romanization script.
    var script: LayoutScript? {
        switch self {
        case .universal, .tps: nil
        case .tl: .tl
        case .poj: .poj
        }
    }
}

/// A custom layout over the `base` × `script` table, below its digit row (TPS has none, so every
/// row of its table is editable; its `script` is `.tl` and unused):
/// - `keys` fills the character keys in reading order; nil marks a removed key.
/// - `functionKeys` fills the function keys in reading order; each stays in its own row.
/// - `hasEmojiKey` false hides the emoji key, the one function key that can be removed.
/// - `callouts` holds the long-press lists the user set, by half-width key label; a key without one
///   keeps the built-in list (`TaigiCallouts.calloutChars`).
/// - `isUniversal` shows it in both scripts; otherwise only in `script`. Always false for TPS.
/// The globe key is not part of it: the keyboard puts it right after 123 when the device needs it.
/// The editor only swaps, trades a key for a spare or removes one, so a key never appears twice.
struct CustomLayout: StoredLayout, Hashable {
    static let fileName = "user_layouts.json"

    /// A key the editor can select: a slot of `keys`, or a slot of `functionKeys`.
    enum Place: Hashable {
        case key(Int)
        case function(Int)
    }

    /// A function key as stored in a record.
    enum FunctionKey: String, Codable {
        case shift, backspace, space, `return`, translate, numeric, symbolic, alphabetic, emoji

        /// nil for a character key and for the globe key.
        init?(_ keyDef: KeyDef) {
            switch keyDef {
            case .shift: self = .shift
            case .backspace: self = .backspace
            case .space: self = .space
            case .return: self = .return
            case .translate: self = .translate
            case .numeric: self = .numeric
            case .symbolic: self = .symbolic
            case .alphabetic: self = .alphabetic
            case .emoji: self = .emoji
            case .char, .globe: return nil
            }
        }

        var keyDef: KeyDef {
            switch self {
            case .shift: .shift
            case .backspace: .backspace
            case .space: .space
            case .return: .return
            case .translate: .translate
            case .numeric: .numeric
            case .symbolic: .symbolic
            case .alphabetic: .alphabetic
            case .emoji: .emoji
            }
        }
    }

    private(set) var id: UUID
    var name: String
    private(set) var base: KeyboardLayoutType
    private(set) var script: LayoutScript
    private(set) var keys: [String?]
    private(set) var functionKeys: [FunctionKey]
    private(set) var hasEmojiKey: Bool
    private(set) var callouts: [String: [String]]
    private(set) var isUniversal: Bool

    /// The most entries one key's long-press list holds: a universal `n` holds seven tones, both
    /// tone-9 marks and ⁿ.
    static let maxCallouts = 9

    /// A removed key's place in `editorRows`; never on the keyboard.
    static let removedSlot = KeyDef.char("")

    /// The keys of every romanization table, both scripts.
    private static let romanizationKeys = KeyboardLayoutType.romanizationLayouts.flatMap { base in
        [LayoutScript.tl, .poj].flatMap { characterKeys(of: baseTable(base, $0)) }
    }

    private static let symbolPageKeys = Array(TaigiLayouts.Numeric.iPhone.joined()).filter(\.isCharacter)

    private static let secondSymbolPageKeys = Array(TaigiLayouts.Symbolic.iPhone.joined()).filter(\.isCharacter)

    /// Finals spelled the same in TL and POJ, most frequent first (share of dictionary syllables
    /// whose final contains them). No built-in table has them; each is a plain key.
    private static let trayFinals = [
        "an", "ia", "in", "au", "ong", "ian", "un", "ai", "iu", "ann", "ang", "ui", "inn", "iau", "er", "ir", "or",
    ]

    /// `ee` [ɛ], spelled the same in TL and POJ. No built-in table has it; it is a plain key.
    private static let trayVowels = ["ee"]

    /// The nasal marker ⁿ (POJ `siaⁿ`). No built-in table has it on the board (only the `n`
    /// long-press); it is a plain key, and Shift turns it into ᴺ in the engine.
    private static let trayNasalMarker = "\u{207F}"

    /// Letters offered in the spare tray: a–z, o͘, ⁿ, `ee`, `-`, then every multi-letter key of the
    /// romanization layouts (MOE2 `ph`, `tsh`, `ch` …), whatever the base, then `trayFinals`.
    private static let trayLetters: [String] = {
        let symbols = symbolPageLabelSet
        let single = "abcdefghijklmnopqrstuvwxyz".map(String.init) + ["o\u{0358}", trayNasalMarker] + trayVowels + ["-"]
        return unique(single + romanizationKeys.compactMap(\.characterLabel).filter { !symbols.contains($0) } + trayFinals)
    }()

    /// Punctuation and symbols offered in the spare tray: the common symbol page (the 123 key).
    private static let traySymbols = symbolPageKeys.compactMap(\.characterLabel).filter { !trayLetters.contains($0) }

    /// Labels of the common symbol page (the 123 key).
    private static let symbolPageLabelSet = Set(symbolPageKeys.compactMap(\.characterLabel))

    /// Labels of both symbol pages: what any layout, TPS included, can put on its board.
    private static let symbolPageLabels = symbolPageLabelSet.union(secondSymbolPageKeys.compactMap(\.characterLabel))

    /// The TPS table's glyphs in reading order (its `,` is a symbol-page key).
    private static let tpsBoardGlyphs = labels(of: baseTable(.tps, .tl)).filter { !symbolPageLabelSet.contains($0) }

    /// Each TPS table key's long-press variants (ㆴ on ㄅ …) in table order, digits left out.
    private static let tpsVariants = tpsBoardGlyphs.flatMap { glyph in
        (TaigiCallouts.TPSCallouts.glyphActions[glyph] ?? []).filter { $0.first?.isASCII != true }
    }

    /// Glyphs a TPS layout can put on its board: the table's, then its long-press variants, then
    /// the tone-9 mark ˆ, which the engine reads (`engine/phonetics/src/tps.rs` `ZHUYIN_TONES`)
    /// but the table has no key for; never a digit (digits stay long-press entries) or a Latin
    /// letter.
    private static let tpsGlyphs: [String] = unique(tpsBoardGlyphs + tpsVariants + ["\u{02C6}"])

    private static let tpsGlyphSet = Set(tpsGlyphs)

    /// The ↻ key a TPS layout can place: it turns the glyph before the caret into the next of its
    /// key's ring (`cycleRings`, engine `TpsCycle`). Never in a long-press list, kept out of
    /// `tpsGlyphs` so the tray's long-press group never offers it. Android `CustomLayout.CYCLE_KEY`.
    static let cycleKey = "↻"

    /// Characters a TPS key's long-press list can take beyond the symbols: every TPS glyph, then
    /// the digits the built-in row-1 lists hold (ㆠ → 1 …).
    private static let tpsCalloutCharacters = tpsGlyphs + "1234567890".map(String.init)

    /// Every key the tray can offer, so a moved key keeps its full-width form. The symbol page
    /// comes first: its `(` `)` carry full-width forms that MOE1's own keys leave out (a base's
    /// own keys still win, `filledRows`). The second symbol page comes after the tables, so a key
    /// they share keeps its form.
    private static let catalog: [String: KeyDef] = Dictionary(
        (symbolPageKeys + romanizationKeys + secondSymbolPageKeys + ([trayNasalMarker] + trayVowels + trayFinals).map { KeyDef.char($0) })
            .compactMap { key in key.characterLabel.map { ($0, key) } },
        uniquingKeysWith: { first, _ in first },
    )

    /// A fresh layout: the `base` × `script` table, unchanged.
    init(id: UUID = UUID(), name: String = "", base: KeyboardLayoutType, script: LayoutScript) {
        self.id = id
        self.name = name
        self.base = base
        self.script = script
        keys = Self.labels(of: Self.baseTable(base, script))
        functionKeys = Self.functionKeys(of: Self.baseTable(base, script))
        hasEmojiKey = true
        callouts = [:]
        isUniversal = base.sharesTableAcrossScripts
    }

    /// A record saved before function keys could move or the emoji key could go keeps the base's. One
    /// saved before its use could be chosen shows where its base's table does.
    init(from decoder: Decoder) throws {
        let container = try decoder.container(keyedBy: CodingKeys.self)
        // A shared link's record has no id: the decoder supplies a new one (`CustomLayoutLink`).
        if let newId = decoder.userInfo[Self.newIdUserInfoKey] as? UUID {
            id = newId
        } else {
            id = try container.decode(UUID.self, forKey: .id)
        }
        name = try container.decode(String.self, forKey: .name)
        base = try container.decode(KeyboardLayoutType.self, forKey: .base)
        script = try container.decode(LayoutScript.self, forKey: .script)
        keys = try container.decode([String?].self, forKey: .keys)
        functionKeys = try container.decodeIfPresent([FunctionKey].self, forKey: .functionKeys)
            ?? Self.functionKeys(of: Self.baseTable(base, script))
        hasEmojiKey = try container.decodeIfPresent(Bool.self, forKey: .hasEmojiKey) ?? true
        callouts = try container.decodeIfPresent([String: [String]].self, forKey: .callouts) ?? [:]
        // Lenient like Android's optBoolean: a malformed flag reads as the default, not a lost record.
        // A TPS record is never universal, whatever it holds.
        isUniversal = base != .tps && ((try? container.decodeIfPresent(Bool.self, forKey: .isUniversal)) ?? base.sharesTableAcrossScripts)
    }

    /// Whether a decoded record can be shown: one entry per slot, every key placeable on its base
    /// (`isPlaceable`), none twice, each row's function keys the base row's. Records failing it are dropped
    /// on load.
    var isValid: Bool {
        let placed = keys.compactMap(\.self)
        return keys.count == baseLabels.count
            && placed.allSatisfy(isPlaceable)
            && Set(placed).count == placed.count
            && functionKeysByRow(functionKeys) == functionKeysByRow(baseFunctionKeys)
    }

    /// The selected layout in `layouts` while its base is the stored layout: TPS entered through
    /// the input mode suspends a romanization one until leaving TPS restores the base, and a TPS
    /// one shows only while the layout is TPS.
    static func active(in layouts: [CustomLayout], selectedId: UUID?, layoutType: KeyboardLayoutType) -> CustomLayout? {
        guard let selectedId else { return nil }
        return layouts.first { $0.id == selectedId && $0.base == layoutType }
    }

    /// The active layout given both selection slots: the TPS one's while the layout is TPS, else the
    /// romanization one's.
    static func active(
        in layouts: [CustomLayout],
        romanizationId: UUID?,
        tpsId: UUID?,
        layoutType: KeyboardLayoutType,
    ) -> CustomLayout? {
        active(in: layouts, selectedId: layoutType == .tps ? tpsId : romanizationId, layoutType: layoutType)
    }

    /// The bases the editor offers: the romanization ones, or a TPS layout's own (it restarts the board).
    var editorBases: [KeyboardLayoutType] {
        base == .tps ? [.tps] : KeyboardLayoutType.romanizationLayouts
    }

    /// The uses an edit's save offers: a romanization layout's three, or TPS alone.
    var editorUses: [LayoutUse] {
        base == .tps ? [.tps] : LayoutUse.romanization
    }

    /// Where the layout shows. Picking one script lays the keys as arranged on that script's table
    /// (`moveKeys(to:)`).
    var use: LayoutUse {
        get {
            guard base != .tps else { return .tps }
            guard !isUniversal else { return .universal }
            switch script {
            case .tl: return .tl
            case .poj: return .poj
            }
        }
        set {
            isUniversal = base != .tps && newValue == .universal
            if let script = newValue.script {
                moveKeys(to: script)
            }
        }
    }

    /// Lays `keys` on `newScript`'s table row by row. Most bases have the same places in both
    /// scripts; where a row has more (QWERTY's Pe̍h-ōe-jī `o͘`), removed keys fill its end, and
    /// where it has fewer, its last keys go back to the tray with their long-press lists.
    private mutating func moveKeys(to newScript: LayoutScript) {
        let oldCounts = Self.characterCountsPerRow(of: Self.baseTable(base, script))
        let newCounts = Self.characterCountsPerRow(of: Self.baseTable(base, newScript))
        var remaining = keys[...]
        var moved: [String?] = []
        for (oldCount, newCount) in zip(oldCounts, newCounts) {
            moved += remaining.prefix(min(oldCount, newCount))
            moved += Array(repeating: nil, count: max(0, newCount - oldCount))
            remaining = remaining.dropFirst(oldCount)
        }
        let kept = Set(moved.compactMap(\.self))
        callouts = callouts.filter { kept.contains($0.key) }
        keys = moved
        script = newScript
    }

    /// This layout under a new id and `name` — what the Duplicate card action saves.
    func duplicated(named name: String) -> CustomLayout {
        var copy = self
        copy.id = UUID()
        copy.name = name
        return copy
    }

    /// Decoder `userInfo` key whose UUID replaces a missing record id (a shared link's record).
    static let newIdUserInfoKey = CodingUserInfoKey(rawValue: "CustomLayout.newId")!

    /// Longest long-press entry a shared link may carry, in Unicode scalars: the editor's longest
    /// (`tsh`, `iau`, a tone-marked `o͘`) are three.
    static let maxImportedCalloutScalars = 3

    /// Longest name a shared link's layout keeps, in characters.
    static let maxImportedNameLength = 40

    /// Whether a shared link's long-press entry could have come from the editor: short, and with no
    /// whitespace, control, format (bidi overrides, zero-width), private-use or unassigned scalars
    /// (a link is untrusted text).
    static func isImportableCallout(_ entry: String) -> Bool {
        entry.unicodeScalars.count <= maxImportedCalloutScalars && !entry.unicodeScalars.contains(where: isHiddenOrUnassigned)
    }

    /// A shared link's layout name without hidden characters (plain spaces stay), cut to `maxImportedNameLength`.
    static func importedName(_ name: String) -> String {
        let visible = name.unicodeScalars.filter { $0 == " " || !isHiddenOrUnassigned($0) }
        return String(String(String.UnicodeScalarView(visible)).prefix(maxImportedNameLength))
    }

    private static func isHiddenOrUnassigned(_ scalar: Unicode.Scalar) -> Bool {
        switch scalar.properties.generalCategory {
        case .control, .format, .privateUse, .unassigned: true
        default: scalar.properties.isWhitespace
        }
    }

    /// A layout read from a shared link (`CustomLayoutLink`), cleaned the way the editor would have
    /// stored it: the name without hidden characters (spaces stay) and at most
    /// `maxImportedNameLength` long; a TPS layout's unused script TL; long-press lists only for keys
    /// on the board, each entry importable (`isImportableCallout`), each list normalised by
    /// `setCallouts`. `isValid` still decides whether it can be shown.
    func imported() -> CustomLayout {
        var copy = self
        copy.name = Self.importedName(name)
        if base == .tps {
            copy.script = .tl
        }
        copy.callouts = [:]
        let onBoard = Set(keys.compactMap(\.self))
        for (label, entries) in callouts where onBoard.contains(label) {
            copy.setCallouts(entries.filter(Self.isImportableCallout), for: label)
        }
        return copy
    }

    /// The key table the keyboard shows: removed keys leave their row (the rest keep their width),
    /// and a row left empty goes too.
    func rows(withGlobe: Bool) -> [[KeyDef]] {
        var rows = filledRows
            .map { $0.filter { $0 != Self.removedSlot && (hasEmojiKey || $0 != .emoji) } }
            .filter { !$0.isEmpty }
        if withGlobe, var bottomRow = rows.popLast() {
            bottomRow.insert(.globe, at: (bottomRow.firstIndex(of: .numeric) ?? 0) + 1)
            rows.append(bottomRow)
        }
        return rows
    }

    /// The key table the editor shows: every place stays on the board, a removed one included
    /// (see `removedPlaces`).
    var editorRows: [[KeyDef]] {
        filledRows
    }

    /// The key at `place` on the editor board.
    func keyDef(at place: Place) -> KeyDef? {
        let rows = editorRows
        for (row, places) in Self.places(of: rows).enumerated() {
            if let column = places.firstIndex(of: place) {
                return rows[row][column]
            }
        }
        return nil
    }

    var removedPlaces: Set<Place> {
        var places = Set(keys.indices.filter { keys[$0] == nil }.map(Place.key))
        if !hasEmojiKey, let emojiPlace {
            places.insert(emojiPlace)
        }
        return places
    }

    /// The emoji key's place.
    var emojiPlace: Place? {
        functionKeys.firstIndex(of: .emoji).map(Place.function)
    }

    /// Spare letters, multi-letter keys included; on a TPS layout, spare TPS glyphs, then ↻.
    var spareLetters: [String] {
        spares(from: base == .tps ? Self.tpsGlyphs + [Self.cycleKey] : Self.trayLetters)
    }

    /// The rings the ↻ key sends (engine `TpsCycle`): each board key but ↻ in reading order, its
    /// label then the long-press list it shows. The engine picks the TPS glyphs out.
    var cycleRings: [[String]] {
        keys.compactMap(\.self).filter { $0 != Self.cycleKey }.map { [$0] + callouts(for: $0) }
    }

    /// A TPS layout's long-press group in the tray: the TPS glyphs on the board and the digits (the
    /// spare glyphs already show with the letters). Empty for a romanization layout.
    var trayTpsCallouts: [String] {
        guard base == .tps else { return [] }
        let spare = Set(spareLetters)
        return Self.tpsCalloutCharacters.filter { !spare.contains($0) }
    }

    /// Spare punctuation and symbols.
    var spareSymbols: [String] {
        spares(from: Self.traySymbols)
    }

    /// The place of each key in `rows`: the character keys below the digit row (if any) number the
    /// slots of `keys` and the function keys those of `functionKeys`, in reading order; nil for the
    /// digit row and the globe key.
    static func places(of rows: [[KeyDef]]) -> [[Place?]] {
        var nextKey = 0
        var nextFunction = 0
        let firstRow = firstEditableRow(of: rows)
        return rows.enumerated().map { row, keys in
            keys.map { key in
                guard row >= firstRow else { return nil }
                if key.isCharacter {
                    defer { nextKey += 1 }
                    return .key(nextKey)
                }
                guard FunctionKey(key) != nil else { return nil }
                defer { nextFunction += 1 }
                return .function(nextFunction)
            }
        }
    }

    /// Character keys swap anywhere; function keys only within their row.
    func canSwap(_ first: Place, _ second: Place) -> Bool {
        switch (first, second) {
        case let (.key(firstIndex), .key(secondIndex)):
            firstIndex != secondIndex
        case let (.function(firstIndex), .function(secondIndex)):
            firstIndex != secondIndex && baseFunctionRows[firstIndex] == baseFunctionRows[secondIndex]
        default:
            false
        }
    }

    mutating func swap(_ first: Place, _ second: Place) {
        guard canSwap(first, second) else { return }
        switch (first, second) {
        case let (.key(firstIndex), .key(secondIndex)): keys.swapAt(firstIndex, secondIndex)
        case let (.function(firstIndex), .function(secondIndex)): functionKeys.swapAt(firstIndex, secondIndex)
        default: break
        }
    }

    /// Whether `spare` can go on `place`: a character place and a key placeable on this base
    /// (`isPlaceable`) not on the board. A full-width form and a long-press-only symbol never are.
    func canReplace(_ place: Place, with spare: String) -> Bool {
        guard case .key = place else { return false }
        return isPlaceable(spare) && !keys.contains(spare)
    }

    /// Whether a key labelled `label` can sit on this layout's board: a TPS layout takes TPS glyphs,
    /// symbol-page keys and ↻, a romanization layout any catalog key.
    private func isPlaceable(_ label: String) -> Bool {
        base == .tps
            ? Self.tpsGlyphSet.contains(label) || Self.symbolPageLabels.contains(label) || label == Self.cycleKey
            : Self.catalog[label] != nil
    }

    /// Puts `spare` on a character place (a removed one too); the key it replaces returns to the tray,
    /// without its long-press list.
    mutating func replace(_ place: Place, with spare: String) {
        guard canReplace(place, with: spare), case let .key(index) = place else { return }
        dropCallouts(at: index)
        keys[index] = spare
    }

    /// Whether the key at `place` can go to the tray: a character key, or the emoji key.
    func canRemove(_ place: Place) -> Bool {
        switch place {
        case let .key(index): keys[index] != nil
        case .function: place == emojiPlace && hasEmojiKey
        }
    }

    /// Takes the key at `place` off the board; it returns to the spare tray, without its long-press list.
    mutating func remove(_ place: Place) {
        guard canRemove(place) else { return }
        switch place {
        case let .key(index):
            dropCallouts(at: index)
            keys[index] = nil
        case .function: hasEmojiKey = false
        }
    }

    /// Puts the emoji key back in its place.
    mutating func restoreEmojiKey() {
        hasEmojiKey = true
    }

    /// Restarts from `base`, keeping the script and the use chosen when the layout was created.
    mutating func reset(to base: KeyboardLayoutType) {
        self.base = base
        keys = baseLabels
        functionKeys = baseFunctionKeys
        hasEmojiKey = true
        callouts = [:]
    }

    // MARK: - Long-press lists

    /// Tone-marked letters for the long-press tray, one row per lowercase base (Shift uppercases them
    /// on the keyboard): a e i o oo o͘ u m n ng first (TL `oo` = POJ `o͘`), then any other base; each
    /// row the engine's universal list (both scripts' marks, both tone-9 marks).
    static let toneRows: [[String]] = {
        let universal = TaigiCallouts.TaigiToneMaps.universal
        let bases = Set(universal.keys).filter { $0 == $0.lowercased() }
        let leading = ["a", "e", "i", "o", "oo", "o\u{0358}", "u", "m", "n", "ng"].filter(bases.contains)
        return (leading + bases.subtracting(leading).sorted()).map { base in
            // ⁿ rides the `n` list but is no tone mark: it sits with the letters.
            (universal[base] ?? []).filter { $0 != trayNasalMarker }
        }
    }()

    /// Symbols for the long-press tray: both symbol pages, then every entry of the built-in long-press
    /// lists; half-width forms first, then full-width ones.
    static let calloutSymbols: [String] = {
        let symbolPages = (TaigiLayouts.Numeric.iPhone + TaigiLayouts.Symbolic.iPhone).joined().flatMap { key -> [String] in
            guard case let .char(label, fullWidth) = key else { return [] }
            return [label] + (fullWidth.map { [$0] } ?? [])
        }
        let builtInLists = [TaigiCallouts.SymbolCallouts.actions, TaigiCallouts.MOE1Callouts.actions, TaigiCallouts.MOE2Callouts.actions]
            .flatMap { map in map.keys.sorted().flatMap { map[$0] ?? [] } }
        // ▶ ◀ (emoji-capable, U+2190 and up) draw as colour emoji in the tray; © ® ™ stay text.
        func drawsAsEmoji(_ char: String) -> Bool {
            guard let scalar = char.unicodeScalars.first else { return false }
            return scalar.properties.isEmoji && scalar.value >= 0x2190
        }
        return halfWidthFirst(composedUnique(symbolPages + builtInLists).filter { !drawsAsEmoji($0) })
    }()

    /// The tray's symbol group: spare symbols for the board, then the long-press symbols, each once,
    /// half-width forms first.
    var traySymbols: [String] {
        Self.halfWidthFirst(Self.unique(spareSymbols + Self.calloutSymbols))
    }

    /// Whether the key labelled `label` already holds `char` in its long-press list.
    func holdsCallout(_ char: String, for label: String) -> Bool {
        callouts(for: label).contains { $0.precomposedStringWithCanonicalMapping == char }
    }

    /// Whether the key labelled `label` has a long-press list to edit: every key but ↻.
    static func takesCallouts(_ label: String) -> Bool {
        label != cycleKey
    }

    /// Whether `char` can join the long-press list of the key labelled `label`: never ↻, and not
    /// already there.
    func canAddCallout(_ char: String, for label: String) -> Bool {
        char != Self.cycleKey && Self.takesCallouts(label) && !holdsCallout(char, for: label)
    }

    /// The built-in long-press list of the key labelled `label` on this base and script; a universal
    /// layout's tone marks are both scripts', both tone-9 marks.
    func defaultCallouts(for label: String) -> [String] {
        TaigiCallouts.calloutChars(for: label, inputMode: script.inputMode, layoutType: base, universalTones: isUniversal) ?? []
    }

    /// The long-press list the key labelled `label` shows: the user's, else the built-in one.
    func callouts(for label: String) -> [String] {
        callouts[label] ?? defaultCallouts(for: label)
    }

    /// Sets the long-press list of the key labelled `label`: entries are trimmed, blanks and repeats
    /// dropped, the rest capped at `maxCallouts`. A list equal to the built-in one is not stored, so
    /// the key follows the built-in list again. An empty list leaves the key without a long-press.
    /// The ↻ key never holds a list, nor is it an entry.
    mutating func setCallouts(_ entries: [String], for label: String) {
        guard Self.takesCallouts(label) else {
            callouts[label] = nil
            return
        }
        let trimmed = entries.map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty && $0 != Self.cycleKey }
        let list = Array(Self.unique(trimmed).prefix(Self.maxCallouts))
        callouts[label] = list == defaultCallouts(for: label) ? nil : list
    }

    /// The user's long-press list for a board key the keyboard sends as `char`, or nil when that key
    /// keeps the built-in list. `char` may be a key's full-width form, or a letter Shift turned
    /// uppercase (the list is then uppercased too, as Android's popup cells are).
    func calloutOverride(for char: String) -> [String]? {
        guard !callouts.isEmpty else { return nil }
        if let label = keys.contains(char) ? char : halfWidthLabel(ofFullWidth: char), let entries = callouts[label] {
            return entries
        }
        let lowered = char.lowercased()
        guard lowered != char, keys.contains(lowered), let entries = callouts[lowered] else { return nil }
        return entries.map { $0.uppercased() }
    }

    /// A long-press list as the keyboard types it. Full-width punctuation gives each entry the form
    /// the board would type (`,` → `，`): the board's key with that label first (MOE1 `(` stays
    /// half-width), else the catalog key; each entry once. Half-width keeps the list as stored, so a
    /// stored `，` stays full-width. Android `CustomLayoutTables.applyCallouts`.
    func typedCallouts(_ entries: [String], typesFullWidth: Bool) -> [String] {
        guard typesFullWidth else { return entries }
        let boardKeys = Self.characterKeys(of: filledRows)
        return Self.unique(entries.map { entry in
            let key = boardKeys.first { $0.characterLabel == entry } ?? Self.catalog[entry]
            guard case let .char(_, fullWidth?)? = key else { return entry }
            return fullWidth
        })
    }

    // MARK: - Private

    private mutating func dropCallouts(at index: Int) {
        if let label = keys[index] {
            callouts[label] = nil
        }
    }

    /// The half-width label of the board key whose full-width form is `char`.
    private func halfWidthLabel(ofFullWidth char: String) -> String? {
        for case let .char(label, fullWidth?) in filledRows.joined() where fullWidth == char {
            return label
        }
        return nil
    }

    private var baseLabels: [String] {
        Self.labels(of: Self.baseTable(base, script))
    }

    private var baseFunctionKeys: [FunctionKey] {
        Self.functionKeys(of: Self.baseTable(base, script))
    }

    /// The row of each `functionKeys` slot in the base table.
    private var baseFunctionRows: [Int] {
        // The slice keeps the table's row numbers.
        let rows = Self.editableRows(of: Self.baseTable(base, script))
        return zip(rows.indices, rows).flatMap { row, keys in
            keys.compactMap(FunctionKey.init).map { _ in row }
        }
    }

    /// Each row's function keys, order ignored — what a reorder must keep.
    private func functionKeysByRow(_ keys: [FunctionKey]) -> [Int: [String]] {
        let rows = baseFunctionRows
        guard keys.count == rows.count else { return [:] }
        return Dictionary(grouping: zip(rows, keys), by: { $0.0 }).mapValues { $0.map(\.1.rawValue).sorted() }
    }

    /// The base table with `keys` and `functionKeys` in their slots and `removedSlot` where a
    /// character key was removed. A character key the base has keeps the base's form (MOE1 `(`
    /// stays half-width); others come from `catalog`.
    private var filledRows: [[KeyDef]] {
        var rows = Self.baseTable(base, script)
        let baseKeys = Dictionary(
            Self.characterKeys(of: rows).compactMap { key in key.characterLabel.map { ($0, key) } },
            uniquingKeysWith: { first, _ in first },
        )
        for (row, places) in Self.places(of: rows).enumerated() {
            for (column, place) in places.enumerated() {
                switch place {
                case let .key(slot):
                    rows[row][column] = keys[slot].map { baseKeys[$0] ?? Self.catalog[$0] ?? .char($0) } ?? Self.removedSlot
                case let .function(slot):
                    rows[row][column] = functionKeys[slot].keyDef
                case nil:
                    continue
                }
            }
        }
        return rows
    }

    /// Spares from `pool`: the keys not on the board.
    private func spares(from pool: [String]) -> [String] {
        let onBoard = Set(keys.compactMap(\.self))
        return pool.filter { !onBoard.contains($0) }
    }

    /// The iPhone (globe-less) table.
    private static func baseTable(_ base: KeyboardLayoutType, _ script: LayoutScript) -> [[KeyDef]] {
        TaigiLayouts.Alphabetic.table(base, script: script, withGlobe: false)
    }

    /// 1 when `rows` opens with a digit row (romanization tables), which stays the base's; 0 for a
    /// table without one (TPS). A digit row is non-empty and holds only the keys `0`–`9`, so a TPS
    /// first row with every key removed (`removedSlot`, an empty label) stays editable.
    private static func firstEditableRow(of rows: [[KeyDef]]) -> Int {
        guard let first = rows.first, !first.isEmpty else { return 0 }
        let isDigitRow = first.allSatisfy { key in
            key.characterLabel.map { $0.count == 1 && $0.allSatisfy { $0.isASCII && $0.isNumber } } ?? false
        }
        return isDigitRow ? 1 : 0
    }

    /// The rows `places` numbers: all but the digit row.
    private static func editableRows(of rows: [[KeyDef]]) -> ArraySlice<[KeyDef]> {
        rows.dropFirst(firstEditableRow(of: rows))
    }

    /// The character keys `places` numbers, in slot order.
    private static func characterKeys(of rows: [[KeyDef]]) -> [KeyDef] {
        editableRows(of: rows).flatMap { $0.filter(\.isCharacter) }
    }

    private static func characterCountsPerRow(of rows: [[KeyDef]]) -> [Int] {
        editableRows(of: rows).map { $0.count(where: \.isCharacter) }
    }

    private static func labels(of rows: [[KeyDef]]) -> [String] {
        characterKeys(of: rows).compactMap(\.characterLabel)
    }

    /// The function keys `places` numbers, in slot order.
    private static func functionKeys(of rows: [[KeyDef]]) -> [FunctionKey] {
        editableRows(of: rows).flatMap { $0.compactMap(FunctionKey.init) }
    }

    /// TL and POJ tables spell some marked letters in different Unicode forms (ň precomposed or
    /// n + U+030C); one composed form each keeps a letter from showing twice.
    private static func composedUnique(_ chars: [String]) -> [String] {
        unique(chars.map(\.precomposedStringWithCanonicalMapping))
    }

    /// `chars` with CJK punctuation and full-width forms (U+2E80 and up, as the full-width punctuation
    /// mode types) moved after the rest, order otherwise kept.
    private static func halfWidthFirst(_ chars: [String]) -> [String] {
        chars.filter { !isFullWidth($0) } + chars.filter(isFullWidth)
    }

    static func isFullWidth(_ char: String) -> Bool {
        char.unicodeScalars.contains { $0.value >= 0x2E80 }
    }

    private static func unique(_ labels: [String]) -> [String] {
        var seen = Set<String>()
        return labels.filter { seen.insert($0).inserted }
    }
}

extension KeyDef {
    var isCharacter: Bool {
        characterLabel != nil
    }

    /// The half-width label of a `.char` key; nil for function keys.
    var characterLabel: String? {
        if case let .char(label, _) = self {
            return label
        }
        return nil
    }
}

// Raw-value Codable, so a stored record keeps the layout id string shared with `SharedSettings`.
extension KeyboardLayoutType: Codable {}
