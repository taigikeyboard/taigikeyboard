// English mode, pure: the bundled word frequency list as a source of the words a typo likely meant.

import Foundation

/// The common English words and how common each is, read from the list swipe typing decodes
/// with (`swipe_words_english.txt`, about 12 000 words; `ios/tools/build_swipe_lexicons.py`).
///
/// `UITextChecker` knows which words exist but not which are likely: its guesses come without
/// a frequency and only for a whole word. This list adds the likely words a slip of a finger
/// away (`corrections`), the likely words a typed beginning leads to (`completions`), also when
/// the beginning itself has a slip in it (`continuations`), two words run together
/// (`spaceSplits`), the word a digit of the number row was hit in (`numberRowReadings`), and
/// the rarity `EnglishTypoModel` ranks every guess with. The list holds words of plain
/// letters and the contractions as they are written (`don't`, `I'm`), which a word typed
/// without its apostrophe is a cheap slip of;
/// lowercase but for the words always written with a capital (`Monday`, `Arizona`, `English`),
/// which a word typed in lower case is spelled as (`capitalizedSpelling`). A few of the words
/// are misspellings: the caller keeps the words the checker accepts.
struct EnglishWordFrequencies {
    static let empty = EnglishWordFrequencies(countedLines: "")

    static let resourceName = "swipe_words_english"

    /// The bundled list, read once, on first use.
    static let bundled = read(from: .main)

    /// The list in `bundle`; empty when the resource is missing.
    static func read(from bundle: Bundle) -> EnglishWordFrequencies {
        guard let url = bundle.url(forResource: resourceName, withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8)
        else {
            return .empty
        }
        return EnglishWordFrequencies(countedLines: text)
    }

    /// Shortest typed word that may be two slips (`longWordCost`) from the word it meant.
    static let longWordLength = 6
    static let shortWordCost = 1.0
    static let longWordCost = 1.5
    /// How many letters longer or shorter than the typed word a correction may be.
    static let lengthSlack = 2
    /// Shortest beginning `continuations` reads: fewer letters begin too many words.
    static let continuationMinimumLength = 3
    /// Shortest typed word `spaceSplits` reads as two.
    static let splitMinimumLength = 4
    /// Most digits `numberRowReadings` reads as letters: each has two.
    static let numberRowMaximumDigits = 2

    private struct Entry {
        /// As the list writes it (`I'm`).
        let word: String
        /// Lowercased, the apostrophe included.
        let letters: [Character]
        /// 0 for the most common word of the list to 1 for the rarest, on a log scale.
        let rarity: Double
    }

    /// Most common first.
    private let entries: [Entry]
    private let rarities: [String: Double]
    /// The words written with a capital, keyed by the word lowercased.
    private let capitalized: [String: String]
    /// The contractions as written, most common first, keyed by their letters lowercased
    /// without the apostrophe (`its` → `it's`, `id` → `I'd`).
    private let contractionsByLetters: [String: [String]]

    var isEmpty: Bool {
        entries.isEmpty
    }

    /// A list read from `word<TAB>count` lines; `#` lines are comments, lines that do not
    /// parse are left out, and a word listed twice (whatever its case) keeps its higher count.
    init(countedLines text: String) {
        var counted: [(word: String, count: Double)] = []
        for line in text.split(whereSeparator: \.isNewline) where !line.hasPrefix("#") {
            let fields = line.split(separator: "\t")
            guard fields.count == 2, let count = Double(fields[1]), count > 0 else { continue }
            counted.append((word: String(fields[0]), count: count))
        }
        counted.sort { $0.count > $1.count }
        var listed: Set<String> = []
        counted = counted.filter { listed.insert($0.word.lowercased()).inserted }
        let top = counted.first?.count ?? 1
        let span = log(top / (counted.last?.count ?? 1))

        var entries: [Entry] = []
        var rarities: [String: Double] = [:]
        var capitalized: [String: String] = [:]
        var contractionsByLetters: [String: [String]] = [:]
        for item in counted {
            let rarity = span > 0 ? log(top / item.count) / span : 0
            let key = item.word.lowercased()
            entries.append(Entry(word: item.word, letters: Array(key), rarity: rarity))
            rarities[key] = rarity
            if key != item.word {
                capitalized[key] = item.word
            }
            let letters = key.filter { !Self.isApostrophe($0) }
            if letters != key {
                contractionsByLetters[letters, default: []].append(item.word)
            }
        }
        self.entries = entries
        self.rarities = rarities
        self.capitalized = capitalized
        self.contractionsByLetters = contractionsByLetters
    }

    /// The contractions `typed` spells without its apostrophe, as the list writes them, most
    /// common first: `its` → `it's`, `lets` → `let's`, `id` → `I'd`, `well` → `we'll`. Offered
    /// also when `typed` is a word of its own, which is never corrected (`EnglishTypoModel`).
    func contractions(of typed: String) -> [String] {
        let key = typed.lowercased()
        guard !key.contains(where: Self.isApostrophe) else { return [] }
        return contractionsByLetters[key] ?? []
    }

    /// How the list writes `typed` when it writes the word with a capital (`monday` → `Monday`,
    /// `arizona` → `Arizona`, `i'm` → `I'm`), for a word typed all in lower case; nil for a
    /// word the list writes in lower case, or one typed with a capital of its own (the user's
    /// case, kept as typed).
    func capitalizedSpelling(of typed: String) -> String? {
        guard !typed.contains(where: \.isUppercase) else { return nil }
        return capitalized[typed]
    }

    /// How rare `word` is, whatever its case: 0 for the most common word to 1 for the rarest;
    /// nil for a word not in the list.
    func rarity(of word: String) -> Double? {
        rarities[word.lowercased()]
    }

    /// The words `prefix` begins and does not finish, most common first.
    func completions(of prefix: String, limit: Int) -> [String] {
        let key = Array(prefix.lowercased())
        guard !key.isEmpty, limit > 0 else { return [] }
        var result: [String] = []
        for entry in entries where entry.letters.count > key.count && entry.letters.starts(with: key) {
            result.append(entry.word)
            if result.count == limit {
                break
            }
        }
        return result
    }

    /// The words `typed` is likely a slip of, likeliest first (`EnglishTypoModel.score`): at
    /// most one whole edit away, or a slip more for a typed word of `longWordLength` letters.
    /// Never `typed` itself.
    func corrections(for typed: String, limit: Int) -> [String] {
        let key = Array(typed.lowercased())
        guard key.count >= 2 else { return [] }
        let maxCost = key.count >= Self.longWordLength ? Self.longWordCost : Self.shortWordCost
        return likeliest(limit: limit) { entry in
            guard abs(entry.letters.count - key.count) <= Self.lengthSlack,
                  entry.letters != key,
                  Self.mayBegin(entry.letters, typedAs: key)
            else {
                return nil
            }
            let cost = EnglishTypoModel.editCost(from: key, to: entry.letters)
            return cost <= maxCost ? cost : nil
        }
    }

    /// The longer words whose beginning `typed` is one finger slip of (`keybp` → `keyboard`),
    /// likeliest first. Words `typed` begins as it stands are `completions`, not these.
    func continuations(ofMistyped typed: String, limit: Int) -> [String] {
        let key = Array(typed.lowercased())
        guard key.count >= Self.continuationMinimumLength else { return [] }
        return likeliest(limit: limit) { entry in
            guard entry.letters.count > key.count, Self.mayBegin(entry.letters, typedAs: key) else { return nil }
            let beginning = Array(entry.letters[..<key.count])
            guard beginning != key else { return nil }
            let cost = EnglishTypoModel.editCost(from: key, to: beginning)
            return cost <= EnglishTypoModel.confidentCost ? cost : nil
        }
    }

    /// The two words `typed` likely is, run together, likeliest first (`EnglishTypoModel.score`,
    /// the pair as rare as its words together: `phraseRarity`): split where the space was
    /// missed (`ofthe` → `of the`), or where a key by the space bar was hit for it (`thisbis` →
    /// `this is`), each word as typed or one of them a neighbouring key off (`gonmow` → `go
    /// now`). A word of one letter is `a` or `I`, one of two letters one of the commonest
    /// (`knownRarity`); a stray letter by the space bar leaves two letters or more on each
    /// side (`inmy` is `in my`, not `I my`). Plain letters only, `splitMinimumLength` or more.
    func spaceSplits(of typed: String, limit: Int) -> [String] {
        let key = Array(typed.lowercased())
        guard limit > 0, key.count >= Self.splitMinimumLength,
              key.allSatisfy({ $0.isASCII && $0.isLetter })
        else {
            return []
        }
        var scores: [String: Double] = [:]
        func consider(_ left: ArraySlice<Character>, _ right: ArraySlice<Character>) {
            let lefts = splitReadings(of: Array(left))
            let rights = splitReadings(of: Array(right))
            let pairs = lefts.exact.flatMap { word in rights.exact.map { (word, $0) } }
                + lefts.slipped.flatMap { word in rights.exact.map { (word, $0) } }
                + lefts.exact.flatMap { word in rights.slipped.map { (word, $0) } }
            for (first, second) in pairs {
                let phrase = first + " " + second
                guard scores[phrase] == nil else { continue }
                let cost = EnglishTypoModel.editCost(from: key, to: Array(phrase.lowercased()))
                let pairRarity = EnglishTypoModel.phraseRarity(phrase, rarity: rarity(of:))
                scores[phrase] = EnglishTypoModel.score(cost: cost, rarity: pairRarity)
            }
        }
        for index in 1 ..< key.count {
            consider(key[..<index], key[index...])
            if index >= 2, key.count - index > 2, EnglishTypoModel.spaceSlipKeys.contains(key[index]) {
                consider(key[..<index], key[(index + 1)...])
            }
        }
        return scores.sorted { ($0.value, $0.key) < ($1.value, $1.key) }.prefix(limit).map(\.key)
    }

    /// The words of the list a word with a digit or two spells when each digit is read as a
    /// letter under it on the number row (`EnglishTypoModel.numberRowLetters`: `h3llo` →
    /// `hello`, `4ain` → `rain`), most common first. Nothing for a number, for a word of the
    /// list as typed, for fewer than two letters (`4g`), and for three characters but one of
    /// the commonest words (`th3` → `the`; `co2` and `4am` stay). Codes rarely spell a word
    /// this way (`mp3`, `b2b`, `covid19`, `3rd`).
    func numberRowReadings(of typed: String) -> [String] {
        let key = Array(typed.lowercased())
        let digits = key.filter(\.isNumber).count
        guard key.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber) }),
              (1 ... Self.numberRowMaximumDigits).contains(digits),
              key.count - digits >= 2, key.count >= 3,
              rarities[String(key)] == nil
        else {
            return []
        }
        var readings: [[Character]] = [[]]
        for character in key {
            let letters = character.isNumber ? EnglishTypoModel.numberRowLetters(of: character) : [character]
            readings = readings.flatMap { reading in letters.map { reading + [$0] } }
        }
        return readings
            .compactMap { reading -> (word: String, rarity: Double)? in
                let word = String(reading)
                return rarities[word].map { (word: word, rarity: $0) }
            }
            .filter { key.count > 3 || $0.rarity <= EnglishTypoModel.knownRarity }
            .sorted { $0.rarity < $1.rarity }
            .map { capitalized[$0.word] ?? $0.word }
    }

    // MARK: - Private

    private static let letterKeys = Array("abcdefghijklmnopqrstuvwxyz")

    /// `part` of a run-together pair as a word of the list, as the list writes it: as typed
    /// (`exact`), or a neighbouring key off at one letter (`slipped`).
    private func splitReadings(of part: [Character]) -> (exact: [String], slipped: [String]) {
        let exact = splitWord(part).map { [$0] } ?? []
        var slipped: [String] = []
        for index in part.indices {
            for letter in Self.letterKeys where EnglishTypoModel.areNeighbouringKeys(part[index], letter) {
                var variant = part
                variant[index] = letter
                if let word = splitWord(variant), !slipped.contains(word) {
                    slipped.append(word)
                }
            }
        }
        return (exact, slipped)
    }

    /// `letters` as the list writes them when they may stand as one word of a pair: `a` or `I`,
    /// a word of two letters among the commonest (`knownRarity`), any longer word of the list.
    private func splitWord(_ letters: [Character]) -> String? {
        let word = String(letters)
        switch letters.count {
        case 1:
            return word == "a" ? "a" : word == "i" ? "I" : nil
        case 2:
            guard let rarity = rarities[word], rarity <= EnglishTypoModel.knownRarity else { return nil }
        default:
            guard rarities[word] != nil else { return nil }
        }
        return capitalized[word] ?? word
    }

    private static func isApostrophe(_ character: Character) -> Bool {
        character == "'" || character == "\u{2019}"
    }

    /// The `limit` entries `cost` answers for, by `EnglishTypoModel.score`; ties go to the
    /// more common word.
    private func likeliest(limit: Int, cost: (Entry) -> Double?) -> [String] {
        var found: [(index: Int, score: Double)] = []
        for (index, entry) in entries.enumerated() {
            guard let edits = cost(entry) else { continue }
            found.append((index: index, score: EnglishTypoModel.score(cost: edits, rarity: entry.rarity)))
        }
        return found
            .sorted { ($0.score, $0.index) < ($1.score, $1.index) }
            .prefix(max(limit, 0))
            .map { entries[$0.index].word }
    }

    /// A cheap first look before the edit distance: a slip rarely changes how a word begins by
    /// more than a neighbouring key, a swapped pair, or one letter missing or extra.
    private static func mayBegin(_ word: [Character], typedAs typed: [Character]) -> Bool {
        guard let wanted = word.first, let hit = typed.first else { return false }
        if wanted == hit || EnglishTypoModel.areNeighbouringKeys(wanted, hit) {
            return true
        }
        return (word.count > 1 && word[1] == hit) || (typed.count > 1 && typed[1] == wanted)
    }
}
