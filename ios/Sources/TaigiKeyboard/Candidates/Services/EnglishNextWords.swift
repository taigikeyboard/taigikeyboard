// English mode, pure: the bundled next-word list, the words likely to follow a finished English word.

import Foundation

/// The words that most often follow each common English word, read from `english_next_words.txt`
/// (`ios/tools/build_swipe_lexicons.py`, from the SymSpell English bigram dictionary; about
/// 10 500 words of the English word list, `EnglishWordFrequencies`, with up to five next words each).
///
/// The strip offers them after a finished word and its space (`EnglishAutocompleteService`), as
/// the system keyboard does: `best ` → `of`, `to`, `in`. A word the list does not hold gets
/// none. The source was counted on text split at apostrophes, so no contraction leads an entry
/// or follows one.
struct EnglishNextWords {
    static let empty = EnglishNextWords(lines: "")

    static let resourceName = "english_next_words"

    /// The bundled list, read once, on first use.
    static let bundled = read(from: .main)

    /// The list in `bundle`; empty when the resource is missing.
    static func read(from bundle: Bundle) -> EnglishNextWords {
        guard let url = bundle.url(forResource: resourceName, withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8)
        else {
            return .empty
        }
        return EnglishNextWords(lines: text)
    }

    /// Keyed by the word lowercased; the next words as the list writes them (`I`), likeliest first.
    private let following: [String: [String]]

    var isEmpty: Bool {
        following.isEmpty
    }

    /// A list read from `word<TAB>next next ...` lines; `#` lines are comments, lines that do
    /// not parse are left out, and a word listed twice keeps its first line.
    init(lines text: String) {
        var following: [String: [String]] = [:]
        for line in text.split(whereSeparator: \.isNewline) where !line.hasPrefix("#") {
            let fields = line.split(separator: "\t")
            guard fields.count == 2 else { continue }
            let nexts = fields[1].split(separator: " ").map(String.init)
            let key = Self.key(String(fields[0]))
            guard !nexts.isEmpty, following[key] == nil else { continue }
            following[key] = nexts
        }
        self.following = following
    }

    /// The likeliest words after `word`, whatever its case and its apostrophe (`’`), at most
    /// `limit`; empty for a word the list does not hold.
    func next(after word: String, limit: Int) -> [String] {
        guard limit > 0, let nexts = following[Self.key(word)] else { return [] }
        return Array(nexts.prefix(limit))
    }

    /// `next` in the case the next letter takes: a capital first letter when it starts a
    /// capitalised word (`the` → `The`); a word's own capitals are kept (`I`).
    static func cased(_ words: [String], startsCapitalized: Bool) -> [String] {
        guard startsCapitalized else { return words }
        return words.map { word in
            guard let head = word.first, head.isLowercase else { return word }
            return head.uppercased() + word.dropFirst()
        }
    }

    private static func key(_ word: String) -> String {
        word.lowercased().replacingOccurrences(of: "\u{2019}", with: "'")
    }
}
