// English mode, pure: how likely a typed word is a slip of a spelling guess, and what the strip shows.

import Foundation

/// Ranks `UITextChecker`'s spelling guesses by how the typed word would come out of them on a
/// QWERTY keyboard, and lays out the English strip.
///
/// `UITextChecker` knows the dictionary but not the keyboard: its guesses come in its own order,
/// with a neighbouring-key slip (`thr` for `the`) and a swapped pair (`teh`) weighed like any
/// other edit. The cost here is an edit distance (optimal string alignment) whose steps are
/// cheaper when a finger explains them: a neighbouring key, also a digit of the number row for
/// the letter under it (`h3llo` → `hello`), and a key by the space bar for a space (`thisbis`
/// → `this is`).
enum EnglishTypoModel {
    /// A correction this cheap is one slip of a finger: shown ahead of completions.
    static let confidentCost = 0.5

    /// What a missed space costs (`ofthe` → `of the`); also the dearest two-word reading Space
    /// applies (`autocorrection`).
    static let missedSpaceCost = 0.6

    /// The letter keys that touch the space bar on an iPhone: one of them hit for the space
    /// runs two words together with a stray letter (`thisbis`, `gonmow`).
    static let spaceSlipKeys: Set<Character> = ["x", "c", "v", "b", "n", "m"]

    // MARK: - Strip

    /// The words the strip shows for `typed`, best first, at most `limit`.
    ///
    /// - `expansion`: the text replacement or contact spelling of `typed` itself.
    /// - `names`: user-lexicon entries `typed` begins.
    /// - `completions`: dictionary words `typed` begins.
    /// - `guesses`: spelling guesses, empty when `typed` is spelled right or not to be corrected.
    /// - `continuations`: longer words whose beginning `typed` is a slip of (`keybp` for
    ///   `keyboard`), likeliest first.
    /// - `contractions`: the contractions `typed` spells without its apostrophe
    ///   (`EnglishWordFrequencies.contractions`: `its` → `it's`). While the word is typed they
    ///   come right after it, also when it is a word of its own, so `its`, `lets` or `id` offer
    ///   it's, let's or I'd in the second cell; Space never writes them in its place.
    /// - `rarity`: how rare a word is in the frequency list (`score`); nil for a word not in it.
    /// - `spelling`: how the frequency list writes `typed` when it writes it with a capital
    ///   (`EnglishWordFrequencies.capitalizedSpelling`: `monday` → `Monday`). It leads the strip
    ///   in place of the typed word, as `I` does for `i`.
    /// - `isKnownWord`: `typed` is a word as it stands (`isKnownWord(_:rarity:)` or the
    ///   checker's word): it leads the strip, as on the system keyboard, so a word typed right
    ///   is never seen to be swapped for another; completions follow it. Once finished, it
    ///   gets nothing (`i` still gets `I`, `monday` `Monday`), so the strip can offer the next
    ///   words.
    ///
    /// A word still being typed is mostly an unfinished word, so completions lead and only a
    /// one-slip correction goes ahead of them; a guess that merely continues the word is a
    /// completion, not a correction. When few words continue it, the typed letters are likely
    /// a slip themselves: the words they were meant to begin follow, then every guess, likeliest
    /// first (`rank`). Once whitespace follows the word (`isWordFinished`) only corrections
    /// of a misspelled word are left to offer. Corrections and completions take the typed
    /// word's case; the user's own entries are written as stored.
    static func suggestions(
        typed: String,
        isWordFinished: Bool,
        isKnownWord: Bool = false,
        expansion: String?,
        names: [String],
        completions: [String],
        guesses: [String],
        continuations: [String] = [],
        contractions: [String] = [],
        rarity: (String) -> Double? = { _ in nil },
        spelling: String? = nil,
        limit: Int = 3,
    ) -> [String] {
        let typedKey = typed.lowercased()
        let ranked = rank(guesses, typed: typed, rarity: rarity)
        // A finished word that is a word as it stands has nothing to correct, whatever the
        // guesses say (`best ` is not `breast`): the strip is left to the next words.
        var corrections: [(word: String, cost: Double)] = isKnownWord && isWordFinished
            ? []
            : ranked.filter { !$0.word.lowercased().hasPrefix(typedKey) }
        if let capitalized = typed == "i" ? "I" : spelling {
            corrections.insert((word: capitalized, cost: 0), at: 0)
        }
        let cased: (String) -> String = { EnglishWordEdit.matchingCase($0, typed: typed) }
        // A known word gets no guesses; `i` still leads with `I`, `monday` with `Monday`.
        let keepsTyped = isKnownWord && !isWordFinished && corrections.isEmpty

        var words: [String] = []
        if let expansion {
            words.append(expansion)
        }
        if keepsTyped {
            words.append(typed)
        }
        if isWordFinished {
            words += corrections.map { cased($0.word) }
        } else {
            words += corrections.filter { $0.cost <= confidentCost }.prefix(1).map { cased($0.word) }
            words += contractions.map(cased)
            words += names
            words += completions.map(cased)
            words += continuations.map(cased)
            // What is left when few words continue the typed one: every guess, likeliest first.
            words += ranked.map { cased($0.word) }
        }

        var seen: Set<String> = keepsTyped ? [] : [typed]
        return Array(words.filter { seen.insert($0).inserted }.prefix(limit))
    }

    /// Whether a spelling correction may be offered for `word`: two letters or more, plain
    /// ASCII letters and apostrophes, and all lowercase, Capitalised or ALL CAPS. A word with a
    /// digit, a hyphen, a diacritic (romanized Taigi) or inner capitals (`iPhone`, `camelCase`)
    /// is the user's own spelling.
    static func isCorrectable(_ word: String) -> Bool {
        let letters = word.filter(\.isLetter)
        guard letters.count >= 2,
              word.allSatisfy({ ($0.isASCII && $0.isLetter) || isApostrophe($0) })
        else {
            return false
        }
        return letters.dropFirst().allSatisfy(\.isLowercase) || letters.allSatisfy(\.isUppercase)
    }

    /// How rare a word of the frequency list may be and still be taken as meant whatever the
    /// checker says: about the 400 most common words (`best`, `ok`). Their misspellings sit far
    /// down the list.
    static let knownRarity = 0.55

    /// Whether `word` is one of the frequency list's most common words (`knownRarity`). Such a
    /// word, like one the checker accepts, is never corrected, on the strip or by Space: no
    /// guess is ever likely enough to replace a word that common.
    static func isKnownWord(_ word: String, rarity: (String) -> Double?) -> Bool {
        (rarity(word) ?? 1) <= knownRarity
    }

    // MARK: - Auto-correction

    /// How much cheaper than the next guess a guess must be to be applied on its own account.
    static let clearLead = 0.25

    /// The dearest correction applied unasked: one whole edit (`definately` → `definitely`).
    static let wholeEditCost = 1.0
    /// Shortest word a whole-edit correction is applied to: shorter ones have too many
    /// neighbours a whole edit away.
    static let wholeEditMinimumLength = 4
    /// How rare a word may be and still win a tie of finger slips on its frequency alone
    /// (`the` over `ten` for `teh`): the few hundred most common words.
    static let commonRarity = 0.3

    /// The word Space writes in place of `typed`, or nil to leave it as typed. Only an obvious
    /// correction is applied: the likeliest guess (`rank`) when it is
    /// - one finger slip away (`confidentCost`) and clearly cheaper than every other guess
    ///   (`clearLead`), or the checker's own first choice, or a very common word
    ///   (`commonRarity`) clearly ahead of the next guess on `score`;
    /// - one whole edit away (`wholeEditCost`), a word of the frequency list clearly ahead of
    ///   the next guess on `score`, and `typed` has `wholeEditMinimumLength` letters or more
    ///   and no capital: a capitalised word nobody knows is a name more often than a typo;
    /// - two words run together with one slip (`missedSpaceCost`: `ofthe`, `thisbis`), both
    ///   among the list's commonest words (`knownRarity`), clearly ahead of the next guess.
    ///
    /// A word with a digit is never corrected by Space; its number-row reading is offered on
    /// the strip.
    ///
    /// A guess that only continues the typed word is never applied unasked, nothing replaces
    /// one of the list's most common words (`isKnownWord`), and a word of the list is never
    /// replaced by its own contraction (`lets` stays `lets`; `dont`, in no list, becomes `don't`).
    ///
    /// - `guesses`: the checker's guesses in its order, empty for a word spelled right or not
    ///   to be corrected (`isCorrectable`).
    /// - `listed`: the frequency list's words a slip away (`EnglishWordFrequencies.corrections`).
    /// - `rarity`: how rare a word is in the frequency list (`score`); nil for a word not in it.
    /// - `spelling`: how the frequency list writes `typed` when it writes it with a capital
    ///   (`EnglishWordFrequencies.capitalizedSpelling`). Space writes it, as `I` for `i`:
    ///   `monday` → `Monday`, `arizona` → `Arizona`, also mid-sentence.
    static func autocorrection(
        typed: String,
        guesses: [String],
        listed: [String] = [],
        rarity: (String) -> Double? = { _ in nil },
        spelling: String? = nil,
    ) -> String? {
        if typed == "i" {
            return "I"
        }
        if let spelling, spelling != typed {
            return spelling
        }
        guard !isKnownWord(typed, rarity: rarity) else { return nil }
        // A word with a digit is offered its number-row reading (`h3llo` → hello) on the strip
        // only: too many codes and names mix the two (`mp3`, `b2b`, `covid19`).
        guard !typed.contains(where: \.isNumber) else { return nil }
        let typedKey = typed.lowercased()
        func wordsRarity(_ phrase: String) -> Double? {
            phraseRarity(phrase, rarity: rarity)
        }
        let ranked = rank(pooled(guesses, with: listed), typed: typed, rarity: rarity)
            .filter { !$0.word.lowercased().hasPrefix(typedKey) }
        guard let best = ranked.first else { return nil }
        // A word of the list typed without an apostrophe is a word of its own (`lets`, `wont`,
        // `id`): its contraction is offered on the strip, never written in its place.
        if rarity(typed) != nil, best.word.lowercased().filter({ !isApostrophe($0) }) == typedKey {
            return nil
        }
        let others = ranked.dropFirst()
        let bestScore = score(cost: best.cost, rarity: wordsRarity(best.word))
        let isAheadOnScore = others.first.map { next in
            score(cost: next.cost, rarity: wordsRarity(next.word)) >= bestScore + clearLead
        } ?? true
        let isObvious: Bool
        if best.word.contains(" ") {
            // Two words run together: one slip only (a missed space, or a key by the space bar
            // hit for it), two of the commonest words, clearly ahead (`ofthe` → `of the`;
            // `gonmow` → `go now` is two slips, offered only).
            isObvious = best.cost <= missedSpaceCost
                && isAheadOnScore
                && best.word.split(separator: " ").allSatisfy { word in
                    (wordRarity(String(word), rarity: rarity) ?? 1) <= knownRarity
                }
        } else if best.cost <= confidentCost {
            let isCheapest = others.allSatisfy { $0.cost >= best.cost + clearLead }
            let isCommon = (rarity(best.word) ?? 1) <= commonRarity
            isObvious = isCheapest || best.word == guesses.first || (isAheadOnScore && isCommon)
        } else {
            isObvious = best.cost <= wholeEditCost
                && typed.count >= wholeEditMinimumLength
                && typed.first?.isUppercase != true
                && rarity(best.word) != nil
                && isAheadOnScore
        }
        guard isObvious else { return nil }
        let corrected = EnglishWordEdit.matchingCase(best.word, typed: typed)
        return corrected == typed ? nil : corrected
    }

    /// The checker's `guesses` followed by the `listed` words it did not name, whatever their case.
    static func pooled(_ guesses: [String], with listed: [String]) -> [String] {
        var seen = Set(guesses.map { $0.lowercased() })
        return guesses + listed.filter { seen.insert($0.lowercased()).inserted }
    }

    // MARK: - Ranking

    /// How much the rarest known word is set back against the most common one, in edits: less
    /// than one finger slip, so frequency orders the words of one cost and never lets a common
    /// word two slips away pass a rare one that is one slip away.
    static let rarityWeight = 0.45

    /// What a word costs as the one meant by `typed`: its edit `cost` plus how rare it is.
    /// `rarity` is 0 for the most common word to 1 for the rarest, nil for a word the
    /// frequency list does not hold, which counts as the rarest.
    static func score(cost: Double, rarity: Double?) -> Double {
        cost + rarityWeight * (rarity ?? 1)
    }

    /// How rare a guess of two words is (`of the`): the rarities of its words added, as their
    /// frequencies multiplied, so two words are rarer than either; nil when a word is not in
    /// the list. A guess of one word is `rarity` itself.
    static func phraseRarity(_ text: String, rarity: (String) -> Double?) -> Double? {
        guard text.contains(" ") else { return rarity(text) }
        var total = 0.0
        for word in text.split(separator: " ") {
            guard let part = wordRarity(String(word), rarity: rarity) else { return nil }
            total += part
        }
        return total
    }

    /// `rarity` of a word of a phrase: the list holds no word of one letter, and `a` and `I`
    /// are among the commonest there are.
    static func wordRarity(_ word: String, rarity: (String) -> Double?) -> Double? {
        rarity(word) ?? (["a", "i"].contains(word.lowercased()) ? 0 : nil)
    }

    /// `guesses` ordered by `score`, likeliest first; equal scores keep the given order (the
    /// checker's). Without `rarity` that is the order of `cost` alone. A guess of two words is
    /// as rare as its words together (`phraseRarity`).
    static func rank(
        _ guesses: [String],
        typed: String,
        rarity: (String) -> Double? = { _ in nil },
    ) -> [(word: String, cost: Double)] {
        guesses.enumerated()
            .map { guess -> (offset: Int, word: String, cost: Double, score: Double) in
                let edits = cost(typed: typed, candidate: guess.element)
                let guessRarity = phraseRarity(guess.element, rarity: rarity)
                return (guess.offset, guess.element, edits, score(cost: edits, rarity: guessRarity))
            }
            .sorted { ($0.score, $0.offset) < ($1.score, $1.offset) }
            .map { (word: $0.word, cost: $0.cost) }
    }

    /// What it costs to read `typed` as a slip of `candidate`; 0 when they differ in case only.
    ///
    /// | step | cost |
    /// |---|---|
    /// | a neighbouring key hit instead (`thr` → `the`) | 0.5 |
    /// | two letters swapped (`teh` → `the`) | 0.5 |
    /// | a letter typed twice (`thhe` → `the`) | 0.5 |
    /// | one of a double letter missing (`hapy` → `happy`) | 0.5 |
    /// | a missing apostrophe (`dont` → `don't`) | 0.1 |
    /// | a missing space (`alot` → `a lot`) | 0.6 |
    /// | a key by the space bar hit for a space (`thisbis` → `this is`) | 0.5 |
    /// | a digit hit for a letter under it (`h3llo` → `hello`) | 0.5 |
    /// | any other letter wrong, extra or missing | 1 |
    static func cost(typed: String, candidate: String) -> Double {
        editCost(from: Array(typed.lowercased()), to: Array(candidate.lowercased()))
    }

    /// `cost(typed:candidate:)` over lowercased characters, for callers that hold them already
    /// (`EnglishWordFrequencies`).
    static func editCost(from: [Character], to: [Character]) -> Double {
        guard !from.isEmpty else { return to.indices.reduce(0) { $0 + missingCost(to, at: $1) } }
        guard !to.isEmpty else { return Double(from.count) }

        var table = [[Double]](
            repeating: [Double](repeating: 0, count: to.count + 1),
            count: from.count + 1,
        )
        for row in 1 ... from.count {
            table[row][0] = table[row - 1][0] + extraCost(from, at: row - 1)
        }
        for column in 1 ... to.count {
            table[0][column] = table[0][column - 1] + missingCost(to, at: column - 1)
        }
        for row in 1 ... from.count {
            for column in 1 ... to.count {
                var best = min(
                    table[row - 1][column] + extraCost(from, at: row - 1),
                    table[row][column - 1] + missingCost(to, at: column - 1),
                    table[row - 1][column - 1] + substitutionCost(from[row - 1], to[column - 1]),
                )
                if row > 1, column > 1,
                   from[row - 1] == to[column - 2],
                   from[row - 2] == to[column - 1],
                   from[row - 1] != from[row - 2]
                {
                    best = min(best, table[row - 2][column - 2] + 0.5)
                }
                table[row][column] = best
            }
        }
        return table[from.count][to.count]
    }

    /// The letters a digit of the number row sits over, half a key to the left as on a
    /// keyboard with a number row (`3` → w, e; `1` → q; `0` → o, p); none for anything else.
    static func numberRowLetters(of digit: Character) -> [Character] {
        guard let position = keyPositions[digit], position.row < 0 else { return [] }
        return Array("qwertyuiop").filter { areNeighbouringKeys(digit, $0) }
    }

    /// Whether two keys touch on the QWERTY layout, side by side or diagonally; a digit of the
    /// number row touches the two letters under it.
    static func areNeighbouringKeys(_ first: Character, _ second: Character) -> Bool {
        guard let one = keyPositions[first], let other = keyPositions[second] else { return false }
        let across = abs(one.column - other.column)
        switch abs(one.row - other.row) {
        case 0: return across == 1
        case 1: return across <= 1
        default: return false
        }
    }

    // MARK: - Private

    /// Key centres in key widths: each letter row is centred under the ten-key top row; the
    /// number row (row -1) sits half a key to the left of it.
    private static let keyPositions: [Character: (row: Int, column: Double)] = {
        let rows: [(keys: String, row: Int, inset: Double)] = [
            ("1234567890", -1, -0.5), ("qwertyuiop", 0, 0), ("asdfghjkl", 1, 0.5), ("zxcvbnm", 2, 1.5),
        ]
        var positions: [Character: (row: Int, column: Double)] = [:]
        for line in rows {
            for (index, key) in line.keys.enumerated() {
                positions[key] = (row: line.row, column: Double(index) + line.inset)
            }
        }
        return positions
    }()

    private static func isApostrophe(_ character: Character) -> Bool {
        character == "'" || character == "\u{2019}"
    }

    private static func substitutionCost(_ typed: Character, _ wanted: Character) -> Double {
        if typed == wanted || (isApostrophe(typed) && isApostrophe(wanted)) {
            return 0
        }
        if wanted == " ", spaceSlipKeys.contains(typed) {
            return 0.5
        }
        return areNeighbouringKeys(typed, wanted) ? 0.5 : 1
    }

    /// The typed word has a character the candidate lacks.
    private static func extraCost(_ typed: [Character], at index: Int) -> Double {
        let isRepeat = (index > 0 && typed[index - 1] == typed[index])
            || (index + 1 < typed.count && typed[index + 1] == typed[index])
        return isRepeat ? 0.5 : 1
    }

    /// The typed word lacks a character of the candidate.
    private static func missingCost(_ wanted: [Character], at index: Int) -> Double {
        let character = wanted[index]
        if isApostrophe(character) {
            return 0.1
        }
        if character == " " {
            return 0.6
        }
        let isDouble = (index > 0 && wanted[index - 1] == character)
            || (index + 1 < wanted.count && wanted[index + 1] == character)
        return isDouble ? 0.5 : 1
    }
}
