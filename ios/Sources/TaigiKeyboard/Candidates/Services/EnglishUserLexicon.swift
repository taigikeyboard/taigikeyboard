// English mode, pure: the words the system lexicon says are the user's own (contacts, text replacements).

import Foundation

/// The user's own words as `UILexicon` hands them to a keyboard: contact names and the Text
/// Replacement shortcuts of Settings. A word in it is never offered a spelling correction; a
/// shortcut is offered its replacement, and a name its completion.
struct EnglishUserLexicon {
    /// One `UILexiconEntry`: what the user types and what the document should read.
    struct Entry: Equatable {
        let userInput: String
        let documentText: String
    }

    static let empty = EnglishUserLexicon(entries: [])

    /// Shortest prefix a name is completed from; one letter would list every contact.
    static let minimumPrefixLength = 2

    /// Entries with their input lowercased once, in the system's order.
    private let entries: [(key: String, text: String)]
    private let expansions: [String: String]
    private let knownWords: Set<String>

    init(entries: [Entry]) {
        var keyed: [(key: String, text: String)] = []
        var expansions: [String: String] = [:]
        var knownWords: Set<String> = []
        for entry in entries where !entry.userInput.isEmpty && !entry.documentText.isEmpty {
            let key = entry.userInput.lowercased()
            keyed.append((key: key, text: entry.documentText))
            // The first entry for an input wins, as the system lists it first.
            if expansions[key] == nil {
                expansions[key] = entry.documentText
            }
            knownWords.insert(key)
            for token in entry.documentText.split(whereSeparator: { !EnglishWordEdit.isWordCharacter($0) }) {
                knownWords.insert(token.lowercased())
            }
        }
        self.entries = keyed
        self.expansions = expansions
        self.knownWords = knownWords
    }

    /// Whether `word` is a shortcut, a name or a word of either, whatever its case.
    func contains(_ word: String) -> Bool {
        knownWords.contains(word.lowercased())
    }

    /// What the system would write for `word` typed whole (`omw` → `On my way!`, `gregory` →
    /// `Gregory`); nil when there is no entry or it reads exactly as typed.
    func expansion(for word: String) -> String? {
        guard let text = expansions[word.lowercased()], text != word else { return nil }
        return text
    }

    /// The entries `prefix` begins and does not finish, as the document should read them.
    func completions(for prefix: String, limit: Int) -> [String] {
        guard prefix.count >= Self.minimumPrefixLength else { return [] }
        let key = prefix.lowercased()
        var seen: Set<String> = []
        var result: [String] = []
        for entry in entries where entry.key.count > key.count && entry.key.hasPrefix(key) {
            guard seen.insert(entry.text).inserted else { continue }
            result.append(entry.text)
            if result.count == limit {
                break
            }
        }
        return result
    }
}
