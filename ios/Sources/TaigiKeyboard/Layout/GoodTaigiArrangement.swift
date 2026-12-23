import Foundation

/// Where each key of the GoodTaigi grid sits, and whether it has the emoji key. The character keys swap
/// among the middle columns and the function keys among the outer two, in any row: the keys are all one size,
/// so unlike `CustomLayout.canSwap` a function key is not held to its row. Android `GoodTaigiArrangement` stores the same record.
struct GoodTaigiArrangement: Codable, Hashable {
    static let standard = GoodTaigiArrangement()

    /// The engine key at each place, both numbered row by row.
    private(set) var keys = Array(0 ..< GoodTaigiKeys.count)
    var hasEmojiKey = true

    /// Whether a decoded record can be shown: every key once, each where it can be moved to.
    var isValid: Bool {
        keys.sorted() == Self.standard.keys && keys.enumerated().allSatisfy { place, key in
            GoodTaigiKeys.isCharacter(place) == GoodTaigiKeys.isCharacter(key)
        }
    }

    static func canSwap(_ first: Int, _ second: Int) -> Bool {
        first != second && GoodTaigiKeys.isCharacter(first) == GoodTaigiKeys.isCharacter(second)
    }

    mutating func swap(_ first: Int, _ second: Int) {
        guard Self.canSwap(first, second) else { return }
        keys.swapAt(place(of: first), place(of: second))
    }

    func place(of key: Int) -> Int {
        keys.firstIndex(of: key) ?? key
    }

    /// The key that answers at grid position `i` of `page`, nil for the removed emoji key. The outer
    /// columns trade places when docked left. The English and number pages have their own characters,
    /// which stay put. 文/A means nothing in English, so the space key takes its place there.
    func key(at i: Int, left: Bool, page: Taigi_Engine_GoodTaigiPage) -> Int? {
        let isCharacter = GoodTaigiKeys.isCharacter(i)
        let place = left && !isCharacter ? GoodTaigiKeys.mirrored(i) : i
        let key = isCharacter && page != .taigi ? place : keys[place]
        if key == GoodTaigiKeys.emoji, !hasEmojiKey {
            return nil
        }
        return page == .english && key == GoodTaigiKeys.script ? GoodTaigiKeys.space : key
    }

    /// Whether the English page shows one tall space key: 文/A, whose place is a space key there, sits right
    /// above it.
    var joinsEnglishSpace: Bool {
        place(of: GoodTaigiKeys.script) + GoodTaigiKeys.columns == place(of: GoodTaigiKeys.space)
    }
}
