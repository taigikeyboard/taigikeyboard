// Swipe typing, phase 2: the other words the last swipe could have meant, how a swiped
// English word is written, and what a Backspace right after a swipe takes back. Pure value
// logic — Foundation only.

import Foundation

/// The words a swipe decoded to besides the one it wrote, offered in the candidate strip until
/// the text moves on.
struct SwipeAlternatives: Equatable {
    /// `AutocompleteSuggestion.additionalInfo` key of a Taigi alternative cell: the word a tap
    /// puts in the pre-edit in place of the swiped one.
    static let infoKey = "swipeAlternative"
    /// The best word and up to this many more are kept.
    static let maxCount = 4

    /// The word the swipe wrote.
    let word: String
    /// The next best words, best first.
    let alternatives: [String]
    /// The text the alternatives belong to: the pre-edit as it stood right after the swipe
    /// (Taigi), or the word written to the document (English). They are offered only while
    /// that text is still there.
    let anchor: String

    /// The alternatives of a swipe that decoded to `words`, best first; nil when it decoded to
    /// one word only.
    init?(words: [String], anchor: String) {
        guard let word = words.first, words.count > 1 else { return nil }
        self.init(word: word, alternatives: Array(words.dropFirst().prefix(Self.maxCount)), anchor: anchor)
    }

    private init(word: String, alternatives: [String], anchor: String) {
        self.word = word
        self.alternatives = alternatives
        self.anchor = anchor
    }

    /// The alternatives to offer while the text is `current`; none once it has moved on.
    func alternatives(at current: String) -> [String] {
        current == anchor ? alternatives : []
    }

    /// The state after `pick` took the word's place and the text became `anchor`: the word is
    /// now offered where the pick was, so a wrong tap can be taken back. Nil when `pick` is
    /// not one of the alternatives.
    func picking(_ pick: String, anchor: String) -> SwipeAlternatives? {
        guard let index = alternatives.firstIndex(of: pick) else { return nil }
        var others = alternatives
        others[index] = word
        return SwipeAlternatives(word: pick, alternatives: others, anchor: anchor)
    }
}

/// Holds the alternatives of the last swipe. Written by `ActionHandler` on the main thread,
/// read by the autocomplete services wherever `autocomplete` runs.
final class SwipeAlternativesStore {
    private let lock = NSLock()
    private var stored: SwipeAlternatives?

    var current: SwipeAlternatives? {
        get {
            lock.lock()
            defer { lock.unlock() }
            return stored
        }
        set {
            lock.lock()
            defer { lock.unlock() }
            stored = newValue
        }
    }

    /// The alternatives to offer while the text is `text` (`SwipeAlternatives.alternatives(at:)`).
    func alternatives(at text: String) -> [String] {
        current?.alternatives(at: text) ?? []
    }
}

/// What the swipe that just ended wrote, kept for the one Backspace that may come right after
/// it: that Backspace takes the whole swipe back, as the system keyboard does, where any later
/// one deletes a character. Both cases are checked against the text as it stands at the
/// Backspace, so a caret that moved in between takes nothing back.
enum SwipedText: Equatable {
    /// English: everything the swipe put in the document, in order: the space before the word
    /// when it wrote one, the word, the keyboard's own space after it when it wrote one.
    case document(String)
    /// Taigi: the pre-edit as the swipe left it and how many of its last characters the swipe
    /// typed. Letters typed before the swipe stay.
    case preedit(rawInput: String, letterCount: Int)

    /// The text of an English swipe.
    static func written(word: String, hasLeadingSpace: Bool, hasTrailingSpace: Bool) -> SwipedText {
        .document((hasLeadingSpace ? " " : "") + word + (hasTrailingSpace ? " " : ""))
    }

    /// The pre-edit of a Taigi swipe that turned `before` into `after`; nil when it typed
    /// nothing, or the pre-edit is not `before` with letters added (the engine rewrote it).
    static func typed(before: String, after: String) -> SwipedText? {
        guard after.count > before.count, after.hasPrefix(before) else { return nil }
        return .preedit(rawInput: after, letterCount: after.count - before.count)
    }

    /// How many backward deletes take an English swipe out of the document, or nil when the
    /// text before the caret no longer ends in what the swipe wrote.
    func documentDeleteCount(textBeforeCaret: String?) -> Int? {
        guard case let .document(written) = self, !written.isEmpty,
              let text = textBeforeCaret, text.hasSuffix(written)
        else { return nil }
        return written.count
    }

    /// How many backward deletes take a Taigi swipe out of the pre-edit `rawInput`, or nil when
    /// the pre-edit is no longer what the swipe left.
    func preeditDeleteCount(rawInput: String) -> Int? {
        guard case let .preedit(anchor, letterCount) = self, rawInput == anchor else { return nil }
        return letterCount
    }
}

/// How a swiped English word goes into the document.
enum SwipeTypingText {
    /// `word` under the keyboard's case: Shift (or auto-capitalisation) capitalises it, Caps
    /// Lock writes it in capitals. A word's own capitals are kept.
    static func cased(_ word: String, as letterCase: RustEngineBridge.CaseTransformLetterCase) -> String {
        switch letterCase {
        case .lowercased:
            return word
        case .uppercased:
            guard let first = word.first else { return word }
            return first.uppercased() + word.dropFirst()
        case .capsLocked:
            return word.uppercased()
        }
    }

    /// Whether a swiped word needs a space written before it: it would otherwise run into the
    /// text before the caret. Not at the start of the text, after whitespace, or after a mark
    /// a word attaches to (an opening bracket or quote, a hyphen, a slash, `@`, `#`).
    static func needsLeadingSpace(textBeforeCaret: String?) -> Bool {
        guard let last = textBeforeCaret?.last, !last.isWhitespace else { return false }
        return !"([{<\"'\u{201C}\u{2018}-/@#".contains(last)
    }

    /// Whether a swiped word gets the keyboard's own space after it: not when the text after
    /// the caret already begins with a space, or with a mark that attaches to the word
    /// (`word| next` stays one space apart, `(word|)` stays closed).
    static func needsTrailingSpace(textAfterCaret: String?) -> Bool {
        guard let next = textAfterCaret?.first else { return true }
        if next.isNewline {
            return true
        }
        return !next.isWhitespace && !".,!?;:)]}>\"'\u{201D}\u{2019}".contains(next)
    }
}
