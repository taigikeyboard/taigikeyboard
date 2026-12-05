// Swipe typing, phase 2: the words a swipe can produce. Pure value logic — Foundation only.

import Foundation

/// One word a swipe can produce.
struct SwipeWord: Equatable {
    /// What the word writes (`don't`, `taigi`).
    let text: String
    /// The keys the finger stops on, as letter indices (`a` is 0, `z` is 25). A doubled letter
    /// is one stop: `hello` is swiped h-e-l-o. Two keys at least.
    let keys: [UInt8]
    /// Natural log of how likely the word is before any path is seen; 0 or below.
    let logPrior: Double

    static let keyCount = 26

    /// The word `text` as a swipe produces it, or nil when it cannot be swiped: it holds a
    /// character no letter key types (a digit, a space, `é`), or it is a single stop (`a`,
    /// `oo`). Apostrophes and hyphens are written but not swiped: `don't` is swiped d-o-n-t.
    init?(text: String, logPrior: Double) {
        var keys: [UInt8] = []
        for scalar in text.unicodeScalars {
            let key: UInt8
            switch scalar.value {
            case 0x61 ... 0x7A:
                key = UInt8(scalar.value - 0x61)
            case 0x41 ... 0x5A:
                key = UInt8(scalar.value - 0x41)
            case 0x27, 0x2019, 0x2D:
                continue
            default:
                return nil
            }
            if key != keys.last {
                keys.append(key)
            }
        }
        guard keys.count >= 2 else { return nil }
        self.text = text
        self.keys = keys
        self.logPrior = min(logPrior, 0)
    }

    /// The index of the key named `name` in the key frames (`SwipeTypingSurface.keyFrames`: one
    /// lower-case basic Latin letter), or nil for any other name.
    static func keyIndex(forName name: String) -> Int? {
        guard name.unicodeScalars.count == 1, let scalar = name.unicodeScalars.first,
              (0x61 ... 0x7A).contains(scalar.value)
        else { return nil }
        return Int(scalar.value - 0x61)
    }
}

/// A set of swipeable words, grouped by the key a swipe of them starts on: the decoder only
/// reads the groups whose key is where the finger went down.
struct SwipeLexicon {
    static let empty = SwipeLexicon(words: [])

    /// `SwipeWord.keyCount` groups, each in the order the words were given.
    let wordsByFirstKey: [[SwipeWord]]
    let count: Int

    var isEmpty: Bool {
        count == 0
    }

    init(words: [SwipeWord]) {
        var groups = [[SwipeWord]](repeating: [], count: SwipeWord.keyCount)
        for word in words {
            groups[Int(word.keys[0])].append(word)
        }
        wordsByFirstKey = groups
        count = words.count
    }

    /// A lexicon read from a bundled word list (`ios/tools/build_swipe_lexicons.py`): one
    /// `text<TAB>count` per line, `#` lines are comments. A word's prior is its share of all
    /// the counts in the list. Lines that do not parse, and words that cannot be swiped, are
    /// left out.
    init(countedLines text: String) {
        var entries: [(text: Substring, count: Double)] = []
        var total: Double = 0
        for line in text.split(whereSeparator: \.isNewline) where !line.hasPrefix("#") {
            let fields = line.split(separator: "\t")
            guard fields.count == 2, let count = Double(fields[1]), count > 0 else { continue }
            entries.append((fields[0], count))
            total += count
        }
        self.init(words: entries.compactMap { entry in
            SwipeWord(text: String(entry.text), logPrior: log(entry.count / total))
        })
    }
}
