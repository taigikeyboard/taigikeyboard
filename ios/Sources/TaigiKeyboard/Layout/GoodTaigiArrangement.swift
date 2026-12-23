import Foundation

/// Where each key of the GoodTaigi grid sits, and whether it has the emoji key. Keys move as in a regular
/// custom layout (`CustomLayout.canSwap`): character keys anywhere, function keys within their row, which
/// holds one in each outer column. Android `GoodTaigiArrangement` stores the same record.
struct GoodTaigiArrangement: Codable, Hashable {
    static let standard = GoodTaigiArrangement()

    /// The engine key at each place, both numbered row by row.
    private(set) var keys = Array(0 ..< GoodTaigiKeys.count)
    var hasEmojiKey = true

    /// Whether a decoded record can be shown: every key once, each where it can be moved to.
    var isValid: Bool {
        keys.sorted() == Self.standard.keys && keys.enumerated().allSatisfy { place, key in
            GoodTaigiKeys.isCharacter(place) == GoodTaigiKeys.isCharacter(key)
                && (GoodTaigiKeys.isCharacter(key) || GoodTaigiKeys.row(place) == GoodTaigiKeys.row(key))
        }
    }

    static func canSwap(_ first: Int, _ second: Int) -> Bool {
        guard first != second, GoodTaigiKeys.isCharacter(first) == GoodTaigiKeys.isCharacter(second) else { return false }
        return GoodTaigiKeys.isCharacter(first) || GoodTaigiKeys.row(first) == GoodTaigiKeys.row(second)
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

    /// Whether the two places of the space key on the English page touch, and so show one tall key.
    var joinsEnglishSpace: Bool {
        place(of: GoodTaigiKeys.script) + GoodTaigiKeys.columns == place(of: GoodTaigiKeys.space)
    }
}
