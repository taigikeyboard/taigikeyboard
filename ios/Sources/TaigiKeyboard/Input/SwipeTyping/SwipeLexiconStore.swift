// Swipe typing, phase 2: loads the bundled word list of the current input mode. Foundation only.

import Foundation

/// Reads the word lists `ios/tools/build_swipe_lexicons.py` generates (bundled next to this
/// file) and keeps the one in use: a second mode replaces the first, so at most one list is in
/// memory (about 12 000 words).
final class SwipeLexiconStore {
    /// A bundled word list, by its resource name.
    enum Kind: String, CaseIterable {
        case taigiTL = "swipe_words_taigi_tl"
        case taigiPOJ = "swipe_words_taigi_poj"
        case english = "swipe_words_english"

        /// The list an input mode swipes from; nil where there is none (Bopomofo keys).
        init?(inputMode: InputMode) {
            switch inputMode {
            case .tl: self = .taigiTL
            case .poj: self = .taigiPOJ
            case .english: self = .english
            case .tps: return nil
            }
        }
    }

    private static let queue = DispatchQueue(label: "SwipeLexiconStore", qos: .userInitiated)

    private let bundle: Bundle
    private let lock = NSLock()
    private var loadedKind: Kind?
    private var loaded = SwipeLexicon.empty

    init(bundle: Bundle = .main) {
        self.bundle = bundle
    }

    /// The word list of `kind`, read on first use; nil when the resource is missing or holds
    /// no word. Waits for a `warmUp` of the same list that is still running.
    func lexicon(for kind: Kind) -> SwipeLexicon? {
        lock.lock()
        defer { lock.unlock() }
        if loadedKind != kind {
            loaded = Self.read(kind, from: bundle)
            loadedKind = kind
        }
        return loaded.isEmpty ? nil : loaded
    }

    /// Reads the list of `kind` off the main thread, so the first swipe does not wait for it.
    func warmUp(_ kind: Kind) {
        Self.queue.async { [weak self] in
            _ = self?.lexicon(for: kind)
        }
    }

    static func read(_ kind: Kind, from bundle: Bundle) -> SwipeLexicon {
        guard let url = bundle.url(forResource: kind.rawValue, withExtension: "txt"),
              let text = try? String(contentsOf: url, encoding: .utf8)
        else {
            return .empty
        }
        return SwipeLexicon(countedLines: text)
    }
}
