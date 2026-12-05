// English-mode autocomplete service — Apple UITextChecker, the bundled word frequency list and the system's user lexicon; no Taigi dictionary or composing.

import Foundation
import KeyboardKit
import UIKit

/// Provides English completions and spelling corrections: `UITextChecker` says which words
/// exist and guesses at a misspelled one, `EnglishWordFrequencies` adds the common words a slip
/// away and how common every word is, `EnglishTypoModel` ranks and lays them out,
/// `EnglishUserLexicon` keeps the user's own words (contact names, text replacements) from
/// being corrected. After a word with nothing to correct and its space, `EnglishNextWords`
/// offers the words likely to come next, when the setting is on; after a swiped word they
/// share the strip with the swipe's best alternative (`swipeStrip`).
class EnglishAutocompleteService: EngineFreeAutocompleteService {
    // MARK: - Properties

    private static let maxSuggestions = 3
    /// How many words the frequency list is asked for; the checker then drops its misspellings.
    private static let maxListedWords = 8
    /// How many two-word readings of a word typed without its space are offered.
    private static let maxSpaceSplits = 2

    private let checker = UITextChecker()
    private let language: String

    /// Set from the main thread once the system answers, read wherever `autocomplete` runs.
    private let lexiconLock = NSLock()
    private var lexicon = EnglishUserLexicon.empty

    /// Swipe typing: the other words the last swipe could have meant, offered in place of
    /// corrections while the swiped word is still the one before the caret (`swipeStrip`).
    var swipeAlternatives: SwipeAlternativesStore?

    /// Whether the strip offers the words likely to follow a finished word (`EnglishNextWords`);
    /// a live read of the setting (`KeyboardEnvironment.isEnglishNextWordEnabled`).
    var isNextWordEnabled: () -> Bool = { false }

    /// Set from the main thread after every event (`ActionHandler.syncEnglishKeyboardCase`),
    /// read wherever `autocomplete` runs.
    private let caseLock = NSLock()
    private var nextWordStartsCapitalized = false

    // MARK: - Initialization

    init(language: String = "en_US") {
        self.language = language
        // Read off the main thread, so neither the first strip nor the first Space waits for it.
        DispatchQueue.global(qos: .userInitiated).async {
            _ = EnglishWordFrequencies.bundled
            _ = EnglishNextWords.bundled
        }
    }

    /// The user's own words (`UIInputViewController.requestSupplementaryLexicon`).
    func setUserLexicon(_ lexicon: EnglishUserLexicon) {
        lexiconLock.lock()
        defer { lexiconLock.unlock() }
        self.lexicon = lexicon
    }

    /// Whether the next letter starts a capitalised word, as auto-capitalisation decides it:
    /// the next words are offered in that case.
    func setNextWordStartsCapitalized(_ startsCapitalized: Bool) {
        caseLock.lock()
        defer { caseLock.unlock() }
        nextWordStartsCapitalized = startsCapitalized
    }

    // MARK: - KeyboardKit Protocol Methods

    func autocomplete(text: String, in _: Locale) async throws -> AutocompleteResult {
        let suggestions = getSuggestions(for: text)
        return AutocompleteResult(
            inputText: text,
            suggestions: suggestions,
        )
    }

    // MARK: - Auto-correction

    /// The word Space writes in place of `word`, or nil to leave it (`EnglishTypoModel.autocorrection`).
    /// Answered at once, from the word as it stands when Space is pressed: the strip is built
    /// asynchronously and may still show an earlier prefix.
    func autocorrection(for word: String) -> String? {
        let found = guesses(for: word, lexicon: currentLexicon())
        let frequencies = EnglishWordFrequencies.bundled
        return EnglishTypoModel.autocorrection(
            typed: word,
            guesses: found.checked,
            listed: found.listed,
            rarity: frequencies.rarity(of:),
            spelling: frequencies.capitalizedSpelling(of: word),
        )
    }

    // MARK: - Private Helpers

    /// Suggestions for the word a pick replaces (`EnglishWordEdit`): the one being typed, or the
    /// one just finished when a space or a mark follows it, which then gets corrections only,
    /// or the next words when it is a word as it stands (or was swiped: `swipeStrip`).
    private func getSuggestions(for text: String) -> [AutocompleteSuggestion] {
        let fragment = EnglishWordEdit.fragment(before: text)
        let word = fragment.word
        guard !word.isEmpty else { return [] }

        // A swiped word comes with its space, so it is always a finished word here.
        let swiped = fragment.isWordFinished ? swipeAlternatives?.alternatives(at: word) ?? [] : []
        if !swiped.isEmpty {
            return Self.swipeStrip(
                word: word,
                alternatives: swiped,
                nextWords: Self.nextWordStrip(
                    after: fragment,
                    isEnabled: isNextWordEnabled(),
                    startsCapitalized: currentNextWordStartsCapitalized(),
                    nextWords: .bundled,
                ),
            )
        }

        let lexicon = currentLexicon()
        let isWordFinished = fragment.isWordFinished
        let range = NSRange(0 ..< word.utf16.count)

        let frequencies = EnglishWordFrequencies.bundled
        let spellingGuesses = guesses(for: word, lexicon: lexicon)
        // A word with a digit the checker may let pass: read as letters, it is a word (`h3llo`).
        let isNumberRowSlip = word.contains(where: \.isNumber) && !spellingGuesses.listed.isEmpty
        let isKnownWord = !isNumberRowSlip
            && (EnglishTypoModel.isKnownWord(word, rarity: frequencies.rarity(of:)) || !spelledRight([word]).isEmpty)
        var names: [String] = []
        var completions: [String] = []
        var continuations: [String] = []
        var contractions: [String] = []
        if !isWordFinished {
            names = lexicon.completions(for: word, limit: Self.maxSuggestions)
            // The common words first: the checker's completions come in no order of likelihood.
            completions = spelledRight(frequencies.completions(of: word, limit: Self.maxListedWords))
                + (checker.completions(forPartialWordRange: range, in: word, language: language) ?? [])
            // `its` is a word, and it's is no completion of it: offered on their own account.
            contractions = frequencies.contractions(of: word)
            // Few words continue the typed letters: they may be a slip of another beginning,
            // unless they are a word as they stand.
            if completions.count < Self.maxSuggestions, !isKnownWord,
               EnglishTypoModel.isCorrectable(word), !lexicon.contains(word)
            {
                continuations = spelledRight(frequencies.continuations(ofMistyped: word, limit: Self.maxListedWords))
            }
        }

        let words = EnglishTypoModel.suggestions(
            typed: word,
            isWordFinished: isWordFinished,
            isKnownWord: isKnownWord,
            expansion: lexicon.expansion(for: word),
            names: names,
            completions: completions,
            guesses: EnglishTypoModel.pooled(spellingGuesses.checked, with: spellingGuesses.listed),
            continuations: continuations,
            contractions: contractions,
            rarity: frequencies.rarity(of:),
            spelling: frequencies.capitalizedSpelling(of: word),
            limit: Self.maxSuggestions,
        )
        guard words.isEmpty else {
            return words.map { Self.suggestion($0, for: word) }
        }
        // Nothing to correct in a finished word (a known word never has anything:
        // `EnglishTypoModel.suggestions`): the strip offers the words likely to come next.
        return Self.nextWordStrip(
            after: fragment,
            isEnabled: isNextWordEnabled(),
            startsCapitalized: currentNextWordStartsCapitalized(),
            nextWords: .bundled,
        ).map { Self.nextWordSuggestion($0, after: word) }
    }

    /// The strip after a finished word and its space (`EnglishWordEdit.takesNextWords`): the
    /// words likeliest to follow it, in as many cells as the strip has, cased as auto-capitalisation
    /// wants the next word. Empty with the setting off, after a mark or a line break, and for a
    /// word the list does not hold.
    static func nextWordStrip(
        after fragment: EnglishWordEdit.Fragment,
        isEnabled: Bool,
        startsCapitalized: Bool,
        nextWords: EnglishNextWords,
    ) -> [String] {
        guard isEnabled, EnglishWordEdit.takesNextWords(fragment) else { return [] }
        let words = nextWords.next(after: fragment.word, limit: maxSuggestions)
        return EnglishNextWords.cased(words, startsCapitalized: startsCapitalized)
    }

    /// A next word, which names the word it was offered after: a tap writes it after that word
    /// and its space, and only while they still stand before the caret (`ActionHandler.writeEnglishPick`).
    static func nextWordSuggestion(_ text: String, after word: String) -> AutocompleteSuggestion {
        AutocompleteSuggestion(
            text: text,
            title: text,
            subtitle: nil,
            additionalInfo: [EnglishWordEdit.previousWordInfoKey: word],
        )
    }

    /// The strip while a swiped word is still the one before the caret: the word itself first,
    /// so the strip shows which word was kept (the system keyboard does the same), then the other
    /// words the swipe could have meant, in the decoder's order, in as many cells as a swipe has
    /// alternatives. Without the word the strip read as corrections of a word swiped right.
    ///
    /// With `nextWords` (`nextWordStrip`) only the best alternative stays, enough to fix a
    /// swipe that went wrong, and the next words fill the other cells: a swipe that went right
    /// is the usual case, and its strip would otherwise never predict. An alternative replaces
    /// the swiped word (`suggestion(_:for:)`); a next word is written after it
    /// (`nextWordSuggestion(_:after:)`).
    static func swipeStrip(
        word: String,
        alternatives: [String],
        nextWords: [String] = [],
    ) -> [AutocompleteSuggestion] {
        let others = alternatives.filter { $0 != word }
        let kept = [word] + others.prefix(nextWords.isEmpty ? SwipeAlternatives.maxCount - 1 : 1)
        let next = nextWords.filter { !kept.contains($0) }.prefix(SwipeAlternatives.maxCount - kept.count)
        return kept.map { suggestion($0, for: word) } + next.map { nextWordSuggestion($0, after: word) }
    }

    /// A suggestion that names the word it was made for, so that a tap replaces that word and
    /// no other (`ActionHandler.writeEnglishPick`).
    static func suggestion(_ text: String, for word: String) -> AutocompleteSuggestion {
        AutocompleteSuggestion(
            text: text,
            title: text,
            subtitle: nil,
            additionalInfo: [EnglishWordEdit.wordInfoKey: word],
        )
    }

    /// Spelling guesses for `word`, both empty when it is spelled right: the checker's own
    /// (`checked`, in its order) and the common words a slip away (`listed`, likeliest first;
    /// `EnglishWordFrequencies`), which the checker often does not think of, then the two words
    /// it may be run together (`spaceSplits`: `ofthe` → `of the`). The user's own words and
    /// spellings (`isCorrectable`) and the list's most common words
    /// (`EnglishTypoModel.isKnownWord`, `ok` the checker may not know) are never corrected; a
    /// word the user taught the system is not reported misspelled in the first place. A word
    /// with a digit gets only the words it spells with the digits read as the letters under
    /// them (`numberRowReadings`: `h3llo` → hello), as `listed`.
    private func guesses(for word: String, lexicon: EnglishUserLexicon) -> (checked: [String], listed: [String]) {
        if word.contains(where: \.isNumber) {
            guard !lexicon.contains(word) else { return ([], []) }
            return ([], spelledRight(EnglishWordFrequencies.bundled.numberRowReadings(of: word)))
        }
        guard EnglishTypoModel.isCorrectable(word), !lexicon.contains(word),
              !EnglishTypoModel.isKnownWord(word, rarity: EnglishWordFrequencies.bundled.rarity(of:))
        else { return ([], []) }
        let range = NSRange(0 ..< word.utf16.count)
        let misspelledRange = checker.rangeOfMisspelledWord(
            in: word,
            range: range,
            startingAt: 0,
            wrap: false,
            language: language,
        )
        guard misspelledRange.location != NSNotFound else { return ([], []) }
        let checked = checker.guesses(forWordRange: misspelledRange, in: word, language: language) ?? []
        let frequencies = EnglishWordFrequencies.bundled
        let listed = spelledRight(
            frequencies.corrections(for: word, limit: Self.maxListedWords)
                + frequencies.spaceSplits(of: word, limit: Self.maxSpaceSplits),
        )
        return (checked, listed)
    }

    /// The words of `words` the checker accepts: the frequency list holds some misspellings.
    private func spelledRight(_ words: [String]) -> [String] {
        words.filter { word in
            checker.rangeOfMisspelledWord(
                in: word,
                range: NSRange(0 ..< word.utf16.count),
                startingAt: 0,
                wrap: false,
                language: language,
            ).location == NSNotFound
        }
    }

    private func currentLexicon() -> EnglishUserLexicon {
        lexiconLock.lock()
        defer { lexiconLock.unlock() }
        return lexicon
    }

    private func currentNextWordStartsCapitalized() -> Bool {
        caseLock.lock()
        defer { caseLock.unlock() }
        return nextWordStartsCapitalized
    }
}
