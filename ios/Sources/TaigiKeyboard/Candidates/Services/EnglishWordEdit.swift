// English mode, pure: the word a suggestion belongs to and the host edit that writes a pick over it.

import Foundation

/// The English word in front of the caret and the edit a suggestion tap makes on it. The strip
/// (`EnglishAutocompleteService`) and the tap (`ActionHandler.writeEnglishPick`) read the same
/// rule, so a pick always replaces the word its suggestion was made for.
enum EnglishWordEdit {
    /// `AutocompleteSuggestion.additionalInfo` key: the word the suggestion was made for.
    static let wordInfoKey = "englishWord"
    /// `AutocompleteSuggestion.additionalInfo` key of a next word (`EnglishNextWords`): the word
    /// it was offered after. Such a suggestion carries no `wordInfoKey`.
    static let previousWordInfoKey = "englishPreviousWord"

    /// The word before the caret and what was typed after it.
    struct Fragment: Equatable {
        /// Letters, digits, apostrophes and hyphens, starting at a letter or digit. Empty when
        /// the text ends in anything else (`(`, a closing bracket, an emoji).
        let word: String
        /// Sentence punctuation (`.,!?;:`) and whitespace between `word` and the caret: the word
        /// is finished but still the one the strip corrects (`teh ` and `teh, ` still offer `the`).
        let tail: String

        /// A space or a mark follows the word: it gets corrections, no completions.
        var isWordFinished: Bool {
            !tail.isEmpty
        }
    }

    /// The host edit of one pick: `deleteCount` backward deletes, then `insertText`, then a
    /// space of the keyboard's own when `appendsSpace`.
    struct Replacement: Equatable {
        let deleteCount: Int
        let insertText: String
        let appendsSpace: Bool
    }

    /// An opening quote or bracket, an emoji or a closing bracket is never part of the word or
    /// its tail, so a pick cannot delete it. Android's `EnglishAutocompleteService.extractCurrentWord`
    /// reads a looser rule (everything after the last whitespace or `.,!?;:`).
    static func fragment(before text: String) -> Fragment {
        let tail = text.reversed().prefix(while: isTailCharacter)
        let body = text.dropLast(tail.count)
        let run = body.reversed().prefix(while: isWordCharacter)
        let word = run.reversed().drop(while: isJoiner)
        return Fragment(word: String(word), tail: String(tail.reversed()))
    }

    /// The edit that writes `pick` over the word before the caret, or nil when that word is no
    /// longer `expectedWord`, the one the suggestion was made for: the strip is stale (the user
    /// typed on, or moved the caret) and the pick must write nothing.
    ///
    /// - The word and the tail typed after it are deleted and the tail written back, so a pick
    ///   made after Space corrects the word instead of adding a second one (`teh ` + `the` →
    ///   `the `, `teh, ` → `the, `; a line break stays a line break).
    /// - The deleted range holds word characters, `.,!?;:` and whitespace only, counted in
    ///   `Character`s as `deleteBackward()` deletes them; an emoji is never in it.
    /// - Caret inside a word: only the part before the caret can be replaced (the proxy cannot
    ///   delete forward), and no space is added that would split the word.
    /// - The trailing space is added only where it starts nothing new: at the end of the text or
    ///   of a line. Before punctuation, a space or more text (`teh| world`, `teh|.`) none is.
    /// - `expectedWord` nil (a suggestion that names no word) skips the check.
    static func replacement(
        pick: String,
        expectedWord: String?,
        textBeforeCaret: String?,
        textAfterCaret: String?,
    ) -> Replacement? {
        let fragment = Self.fragment(before: textBeforeCaret ?? "")
        let after = textAfterCaret ?? ""
        if let expectedWord, !isWord(expectedWord, at: fragment, textAfterCaret: after) {
            return nil
        }
        let endsLine = after.first.map(\.isNewline) ?? true
        guard !fragment.word.isEmpty else {
            // No word to replace (a host that reports no context): the pick is inserted.
            return Replacement(deleteCount: 0, insertText: pick, appendsSpace: endsLine)
        }
        return Replacement(
            deleteCount: fragment.word.count + fragment.tail.count,
            insertText: pick + fragment.tail,
            appendsSpace: fragment.tail.isEmpty && endsLine,
        )
    }

    /// Whether `expected` is still the word at the caret: the word before it, or, with the caret
    /// inside a word, that word whole (the suggestion may have been made for either).
    private static func isWord(_ expected: String, at fragment: Fragment, textAfterCaret: String) -> Bool {
        if expected == fragment.word {
            return true
        }
        guard !fragment.word.isEmpty, fragment.tail.isEmpty else { return false }
        return expected == fragment.word + textAfterCaret.prefix(while: isWordCharacter)
    }

    // MARK: - Next words

    /// Whether the strip offers the words that follow `fragment.word`: a space (or a few)
    /// follows it and nothing else. After a mark (`best, `, `end. `) or a line break it offers none.
    static func takesNextWords(_ fragment: Fragment) -> Bool {
        !fragment.word.isEmpty && !fragment.tail.isEmpty && fragment.tail.allSatisfy { $0 == " " }
    }

    /// The edit that writes the next word `pick` after the space that follows `previousWord`,
    /// or nil when the text before the caret no longer ends in that word and its space (the
    /// strip is stale). Nothing is deleted; the trailing space follows the rule of a pick
    /// (`replacement`): only at the end of the text or of a line.
    static func nextWordInsertion(
        pick: String,
        previousWord: String,
        textBeforeCaret: String?,
        textAfterCaret: String?,
    ) -> Replacement? {
        let fragment = Self.fragment(before: textBeforeCaret ?? "")
        guard fragment.word == previousWord, takesNextWords(fragment) else { return nil }
        let endsLine = (textAfterCaret ?? "").first.map(\.isNewline) ?? true
        return Replacement(deleteCount: 0, insertText: pick, appendsSpace: endsLine)
    }

    // MARK: - Auto-correction on Space

    /// A correction Space made: what the user typed and what was written instead.
    struct Autocorrection: Equatable {
        let typed: String
        let corrected: String
    }

    /// The word a Space pressed now would finish, or nil when the caret does not end one: it
    /// follows a space or a mark, or stands inside a word.
    static func wordFinishedBySpace(textBeforeCaret: String?, textAfterCaret: String?) -> String? {
        let fragment = Self.fragment(before: textBeforeCaret ?? "")
        guard !fragment.word.isEmpty, fragment.tail.isEmpty else { return nil }
        if let next = (textAfterCaret ?? "").first, isWordCharacter(next) {
            return nil
        }
        return fragment.word
    }

    /// The edit a Backspace makes right after `autocorrection`: the corrected word and its space
    /// give way to the typed word and a space, so typing goes on and Space does not correct the
    /// word again. Nil when the text before the caret is no longer that correction.
    static func revert(_ autocorrection: Autocorrection, textBeforeCaret: String?) -> Replacement? {
        let written = autocorrection.corrected + " "
        guard let text = textBeforeCaret, text.hasSuffix(written) else { return nil }
        return Replacement(deleteCount: written.count, insertText: autocorrection.typed + " ", appendsSpace: false)
    }

    // MARK: - Case

    /// `suggestion` in the case the word was typed in: `Teh` → `The`, `TEH` → `THE`. A
    /// suggestion's own capitals are kept (`i` → `I`, `monday` → `Monday`).
    static func matchingCase(_ suggestion: String, typed: String) -> String {
        let letters = typed.filter(\.isLetter)
        guard let first = letters.first, first.isUppercase else { return suggestion }
        if letters.count > 1, letters.allSatisfy(\.isUppercase) {
            return suggestion.uppercased()
        }
        guard let head = suggestion.first, head.isLowercase else { return suggestion }
        return head.uppercased() + suggestion.dropFirst()
    }

    /// A letter or digit (with its combining marks), an apostrophe or a hyphen. An emoji built
    /// on a digit (a keycap) is not one.
    static func isWordCharacter(_ character: Character) -> Bool {
        if isJoiner(character) {
            return true
        }
        guard character.isLetter || character.isNumber else { return false }
        return !character.unicodeScalars.contains { scalar in
            scalar.properties.isVariationSelector || scalar.properties.generalCategory == .enclosingMark
        }
    }

    /// What may stand between a finished word and the caret.
    private static func isTailCharacter(_ character: Character) -> Bool {
        character.isWhitespace || ".,!?;:".contains(character)
    }

    /// Joins the letters of one word (`don't`, `well-known`) but does not start one.
    private static func isJoiner(_ character: Character) -> Bool {
        character == "'" || character == "\u{2019}" || character == "-"
    }
}
