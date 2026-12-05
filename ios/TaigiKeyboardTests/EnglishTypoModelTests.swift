// Pins the keyboard-aware ranking of English spelling guesses and the layout of the English strip.

@testable import TaigiKeyboard
import XCTest

final class EnglishTypoModelTests: XCTestCase {
    private func cost(_ typed: String, _ candidate: String) -> Double {
        EnglishTypoModel.cost(typed: typed, candidate: candidate)
    }

    private func strip(
        _ typed: String,
        finished: Bool = false,
        known: Bool = false,
        expansion: String? = nil,
        names: [String] = [],
        completions: [String] = [],
        guesses: [String] = [],
        continuations: [String] = [],
        contractions: [String] = [],
        rarities: [String: Double] = [:],
        spelling: String? = nil,
    ) -> [String] {
        EnglishTypoModel.suggestions(
            typed: typed,
            isWordFinished: finished,
            isKnownWord: known,
            expansion: expansion,
            names: names,
            completions: completions,
            guesses: guesses,
            continuations: continuations,
            contractions: contractions,
            rarity: { rarities[$0] },
            spelling: spelling,
        )
    }

    // MARK: - Keys

    func testNeighbouringKeys_sideBySideAndDiagonal() {
        XCTAssertTrue(EnglishTypoModel.areNeighbouringKeys("e", "r"))
        XCTAssertTrue(EnglishTypoModel.areNeighbouringKeys("r", "e"))
        XCTAssertTrue(EnglishTypoModel.areNeighbouringKeys("a", "q"))
        XCTAssertTrue(EnglishTypoModel.areNeighbouringKeys("s", "z"))
        XCTAssertTrue(EnglishTypoModel.areNeighbouringKeys("h", "n"))
        XCTAssertFalse(EnglishTypoModel.areNeighbouringKeys("e", "t"))
        XCTAssertFalse(EnglishTypoModel.areNeighbouringKeys("q", "z"))
        XCTAssertTrue(EnglishTypoModel.areNeighbouringKeys("p", "l"))
        XCTAssertFalse(EnglishTypoModel.areNeighbouringKeys("p", "k"))
        XCTAssertFalse(EnglishTypoModel.areNeighbouringKeys("e", "e"))
        XCTAssertFalse(EnglishTypoModel.areNeighbouringKeys("e", "'"))
    }

    /// The number row sits half a key left of the top row: each digit over two letters.
    func testNumberRowLetters_theLettersUnderTheDigit() {
        XCTAssertEqual(EnglishTypoModel.numberRowLetters(of: "1"), ["q"])
        XCTAssertEqual(EnglishTypoModel.numberRowLetters(of: "3"), ["w", "e"])
        XCTAssertEqual(EnglishTypoModel.numberRowLetters(of: "4"), ["e", "r"])
        XCTAssertEqual(EnglishTypoModel.numberRowLetters(of: "0"), ["o", "p"])
        XCTAssertEqual(EnglishTypoModel.numberRowLetters(of: "e"), [])
        XCTAssertTrue(EnglishTypoModel.areNeighbouringKeys("3", "e"))
        XCTAssertFalse(EnglishTypoModel.areNeighbouringKeys("3", "r"))
        XCTAssertFalse(EnglishTypoModel.areNeighbouringKeys("3", "d"))
    }

    // MARK: - Cost

    func testCost_oneSlipOfAFingerIsHalfAnEdit() {
        XCTAssertEqual(cost("the", "the"), 0)
        XCTAssertEqual(cost("The", "the"), 0)
        XCTAssertEqual(cost("teh", "the"), 0.5, "swapped pair")
        XCTAssertEqual(cost("thr", "the"), 0.5, "neighbouring key")
        XCTAssertEqual(cost("thhe", "the"), 0.5, "letter typed twice")
        XCTAssertEqual(cost("hapy", "happy"), 0.5, "one of a double letter missing")
    }

    func testCost_otherEditsCostAWholeOne() {
        XCTAssertEqual(cost("thp", "the"), 1, "p is nowhere near e")
        XCTAssertEqual(cost("te", "the"), 1, "a missing letter")
        XCTAssertEqual(cost("thxe", "the"), 1, "an extra letter")
        XCTAssertEqual(cost("", "ab"), 2)
        XCTAssertEqual(cost("ab", ""), 2)
    }

    func testCost_apostropheAndSpaceAreCheapToMiss() {
        XCTAssertEqual(cost("dont", "don't"), 0.1, accuracy: 1e-9)
        XCTAssertEqual(cost("dont", "don\u{2019}t"), 0.1, accuracy: 1e-9)
        XCTAssertEqual(cost("don't", "don\u{2019}t"), 0)
        XCTAssertEqual(cost("alot", "a lot"), 0.6, accuracy: 1e-9)
    }

    func testCost_aKeyByTheSpaceBarOrANumberRowDigitIsOneSlip() {
        XCTAssertEqual(cost("thisbis", "this is"), 0.5)
        XCTAssertEqual(cost("gonmow", "go now"), 1, "n for the space, m for n")
        XCTAssertEqual(cost("thisgis", "this is"), 1, "g is nowhere near the space bar")
        XCTAssertEqual(cost("h3llo", "hello"), 0.5)
        XCTAssertEqual(cost("4ain", "rain"), 0.5)
        XCTAssertEqual(cost("h5llo", "hello"), 1, "5 is over t and r")
    }

    func testPhraseRarity_theWordsTogether() {
        let rarities = ["of": 0.1, "the": 0.0, "lot": 0.6]
        let rarity: (String) -> Double? = { rarities[$0.lowercased()] }

        XCTAssertEqual(EnglishTypoModel.phraseRarity("of the", rarity: rarity), 0.1)
        XCTAssertEqual(EnglishTypoModel.phraseRarity("a lot", rarity: rarity), 0.6, "a is among the commonest")
        XCTAssertEqual(EnglishTypoModel.phraseRarity("I lot", rarity: rarity), 0.6)
        XCTAssertNil(EnglishTypoModel.phraseRarity("of taigi", rarity: rarity))
        XCTAssertEqual(EnglishTypoModel.phraseRarity("lot", rarity: rarity), 0.6)
    }

    // MARK: - Ranking

    func testRank_fingerSlipsBeatTheCheckersOrder() {
        let ranked = EnglishTypoModel.rank(["tech", "tea", "the", "ten"], typed: "teh")

        XCTAssertEqual(ranked.map(\.word), ["the", "ten", "tech", "tea"])
        XCTAssertEqual(ranked.map(\.cost), [0.5, 0.5, 1, 1])
    }

    func testRank_equalCostsKeepTheCheckersOrder() {
        XCTAssertEqual(EnglishTypoModel.rank(["tip", "typ"], typed: "tup").map(\.word), ["tip", "typ"])
        XCTAssertEqual(EnglishTypoModel.rank(["typ", "tip"], typed: "tup").map(\.word), ["typ", "tip"])
    }

    // MARK: - Auto-correction

    private func autocorrection(_ typed: String, _ guesses: [String]) -> String? {
        EnglishTypoModel.autocorrection(typed: typed, guesses: guesses)
    }

    func testAutocorrection_anObviousSlipIsCorrected() {
        XCTAssertEqual(autocorrection("teh", ["tech", "the", "tea"]), "the")
        XCTAssertEqual(autocorrection("dont", ["don't", "done", "font"]), "don't")
        XCTAssertEqual(autocorrection("recieve", ["relieve", "receive"]), "receive")
        XCTAssertEqual(autocorrection("i", []), "I")
    }

    func testAutocorrection_takesTheTypedCase() {
        XCTAssertEqual(autocorrection("Teh", ["the"]), "The")
        XCTAssertEqual(autocorrection("TEH", ["the"]), "THE")
        XCTAssertEqual(autocorrection("im", ["I'm", "in"]), "I'm")
    }

    /// Two guesses one slip away: only the checker's own first choice is applied.
    func testAutocorrection_aTieGoesToTheCheckersFirstChoiceOrToNoOne() {
        XCTAssertEqual(autocorrection("teh", ["the", "ten"]), "the")
        XCTAssertNil(autocorrection("teh", ["tech", "ten", "the"]), "ten and the tie, tech leads the checker")
        XCTAssertEqual(autocorrection("tup", ["tip", "typ", "top"]), "tip")
        XCTAssertNil(autocorrection("tup", ["top", "typ", "tip"]))
    }

    func testAutocorrection_anythingLessObviousIsLeftAsTyped() {
        XCTAssertNil(autocorrection("hello", []), "spelled right: no guesses")
        XCTAssertNil(autocorrection("thp", ["the", "top"]), "a whole edit away")
        XCTAssertNil(autocorrection("alot", ["a lot", "allot"]), "splitting a word is offered, not applied")
        XCTAssertNil(autocorrection("hel", ["hell", "hello"]), "a guess that continues the word is a completion")
        XCTAssertNil(autocorrection("I", []))
        XCTAssertNil(autocorrection("The", ["the"]), "nothing to change")
    }

    /// A word always written with a capital (`EnglishWordFrequencies.capitalizedSpelling`) is
    /// spelled so by Space, mid-sentence too, also when it is a common word as it stands.
    func testAutocorrection_aWordAlwaysCapitalisedTakesItsCapital() {
        XCTAssertEqual(EnglishTypoModel.autocorrection(typed: "monday", guesses: [], spelling: "Monday"), "Monday")
        XCTAssertEqual(
            EnglishTypoModel.autocorrection(typed: "english", guesses: [], rarity: { _ in 0 }, spelling: "English"),
            "English",
            "a known word is still capitalised",
        )
        XCTAssertNil(EnglishTypoModel.autocorrection(typed: "Monday", guesses: [], spelling: "Monday"))
        XCTAssertNil(EnglishTypoModel.autocorrection(typed: "monday", guesses: []), "no capital in the list")
    }

    // MARK: - Frequency

    func testScore_rarityOrdersTheWordsOfOneCostAndNeverPassesAFingerSlip() {
        XCTAssertEqual(EnglishTypoModel.score(cost: 0.5, rarity: 0), 0.5)
        XCTAssertEqual(
            EnglishTypoModel.score(cost: 0.5, rarity: nil),
            EnglishTypoModel.score(cost: 0.5, rarity: 1),
            "a word the list does not hold counts as the rarest",
        )
        XCTAssertLessThan(
            EnglishTypoModel.score(cost: 0.5, rarity: 1),
            EnglishTypoModel.score(cost: 1, rarity: 0),
        )
    }

    func testRank_theMoreCommonWordOfOneCostComesFirst() {
        let rarities = ["the": 0.0, "ten": 0.6, "tech": 0.8]

        let ranked = EnglishTypoModel.rank(["tech", "ten", "the"], typed: "teh") { rarities[$0] }

        XCTAssertEqual(ranked.map(\.word), ["the", "ten", "tech"])
        XCTAssertEqual(ranked.map(\.cost), [0.5, 0.5, 1])
    }

    func testPooled_addsTheListedWordsTheCheckerDidNotName() {
        XCTAssertEqual(EnglishTypoModel.pooled(["The", "tech"], with: ["the", "ten"]), ["The", "tech", "ten"])
        XCTAssertEqual(EnglishTypoModel.pooled([], with: ["the"]), ["the"])
    }

    /// `teh` is one slip from `the` and from `ten`: the checker's order no longer decides it.
    func testAutocorrection_aVeryCommonWordWinsATieOfSlips() {
        let rarities = ["the": 0.0, "ten": 0.6, "tech": 0.8]

        XCTAssertEqual(
            EnglishTypoModel.autocorrection(typed: "teh", guesses: ["tech", "ten", "the"]) { rarities[$0] },
            "the",
        )
        XCTAssertEqual(
            EnglishTypoModel.autocorrection(typed: "Teh", guesses: ["tech"], listed: ["the", "ten"]) { rarities[$0] },
            "The",
        )
    }

    /// `help` and `hello` are both one slip from `helo` and neither is among the commonest
    /// words: both are offered, neither is applied. The list's first word is not the checker's.
    func testAutocorrection_aTieOfListedWordsIsLeftAsTyped() {
        let rarities = ["help": 0.41, "hello": 0.74]

        XCTAssertNil(
            EnglishTypoModel.autocorrection(typed: "helo", guesses: [], listed: ["help", "hello"]) { rarities[$0] },
        )
    }

    func testAutocorrection_aWholeEditToAListedWordClearlyAhead() {
        let rarities = ["definitely": 0.6, "think": 0.52, "thank": 0.66, "win": 0.4]
        let autocorrection: (String, [String], [String]) -> String? = { typed, guesses, listed in
            EnglishTypoModel.autocorrection(typed: typed, guesses: guesses, listed: listed) { rarities[$0] }
        }

        XCTAssertEqual(autocorrection("definately", ["defiantly"], ["definitely"]), "definitely")
        XCTAssertNil(autocorrection("Definately", ["defiantly"], ["definitely"]), "a capitalised word may be a name")
        XCTAssertNil(autocorrection("definately", ["defiantly", "definitively"], []), "no word of the list")
        XCTAssertNil(autocorrection("thnk", [], ["think", "thank"]), "two words as likely")
        XCTAssertNil(autocorrection("wic", [], ["win"]), "too short for a whole edit")
    }

    /// `best` is right and common: Space keeps it whatever guesses come with it, while `teh`
    /// still becomes `the`, however common `the` is.
    func testAutocorrection_aCommonWordIsNeverReplaced() {
        let rarities = ["the": 0.0, "best": 0.46, "breast": 0.71, "beat": 0.75, "ten": 0.6]
        let autocorrection: (String, [String], [String]) -> String? = { typed, guesses, listed in
            EnglishTypoModel.autocorrection(typed: typed, guesses: guesses, listed: listed) {
                rarities[$0.lowercased()]
            }
        }

        XCTAssertNil(autocorrection("best", [], ["breast", "beat"]))
        XCTAssertNil(autocorrection("best", ["beat", "bust"], ["breast"]))
        XCTAssertNil(autocorrection("Best", ["beat"], []))
        XCTAssertEqual(autocorrection("teh", ["tech", "ten", "the"], ["the", "ten"]), "the")
    }

    /// `ofthe ` and `thisbis `: one slip to two of the commonest words is applied; two slips
    /// (`gonmow`) or a rarer word (`alot`) is offered only.
    func testAutocorrection_twoWordsRunTogether() {
        let rarities = ["of": 0.1, "the": 0.0, "this": 0.2, "is": 0.2, "go": 0.45, "now": 0.4, "lot": 0.6]
        let autocorrection: (String, [String]) -> String? = { typed, listed in
            EnglishTypoModel.autocorrection(typed: typed, guesses: [], listed: listed) {
                rarities[$0.lowercased()]
            }
        }

        XCTAssertEqual(autocorrection("ofthe", ["of the"]), "of the")
        XCTAssertEqual(autocorrection("Ofthe", ["of the"]), "Of the")
        XCTAssertEqual(autocorrection("thisbis", ["this is"]), "this is")
        XCTAssertNil(autocorrection("gonmow", ["go now"]), "two slips")
        XCTAssertNil(autocorrection("alot", ["a lot"]), "lot is not among the commonest words")
    }

    /// `h3llo `: the reading is offered on the strip, never written by Space.
    func testAutocorrection_aWordWithADigitIsLeftAsTyped() {
        let rarities = ["hello": 0.4]
        XCTAssertNil(EnglishTypoModel.autocorrection(typed: "h3llo", guesses: [], listed: ["hello"]) { rarities[$0] })
        XCTAssertNil(EnglishTypoModel.autocorrection(typed: "mp3", guesses: []))
        XCTAssertNil(EnglishTypoModel.autocorrection(typed: "12345", guesses: []))
    }

    /// `lets ` and `id `: Space leaves a word of the list as typed even when its contraction is
    /// the likeliest guess; `dont `, in no list, still becomes `don't`.
    func testAutocorrection_aListedWordIsNeverReplacedByItsContraction() {
        let rarities = ["let's": 0.5, "lets": 0.7, "i'd": 0.45, "id": 0.6, "don't": 0.1]
        let autocorrection: (String, [String]) -> String? = { typed, listed in
            EnglishTypoModel.autocorrection(typed: typed, guesses: [], listed: listed) {
                rarities[$0.lowercased()]
            }
        }

        XCTAssertNil(autocorrection("lets", ["let's"]))
        XCTAssertNil(autocorrection("id", ["I'd"]))
        XCTAssertEqual(autocorrection("dont", ["don't"]), "don't")
    }

    func testIsKnownWord_theListsMostCommonWords() {
        let rarities = ["the": 0.0, "best": 0.46, "breast": 0.71]

        XCTAssertTrue(EnglishTypoModel.isKnownWord("best") { rarities[$0] })
        XCTAssertTrue(EnglishTypoModel.isKnownWord("Best") { rarities[$0.lowercased()] })
        XCTAssertFalse(EnglishTypoModel.isKnownWord("breast") { rarities[$0] }, "right, but the checker decides")
        XCTAssertFalse(EnglishTypoModel.isKnownWord("teh") { rarities[$0] }, "not in the list")
    }

    // MARK: - Correctable words

    func testIsCorrectable_plainWords() {
        XCTAssertTrue(EnglishTypoModel.isCorrectable("teh"))
        XCTAssertTrue(EnglishTypoModel.isCorrectable("Teh"))
        XCTAssertTrue(EnglishTypoModel.isCorrectable("TEH"))
        XCTAssertTrue(EnglishTypoModel.isCorrectable("dont"))
        XCTAssertTrue(EnglishTypoModel.isCorrectable("don't"))
    }

    func testIsCorrectable_theUsersOwnSpellingsAreLeftAlone() {
        XCTAssertFalse(EnglishTypoModel.isCorrectable("a"), "one letter")
        XCTAssertFalse(EnglishTypoModel.isCorrectable("iPhone"), "inner capital")
        XCTAssertFalse(EnglishTypoModel.isCorrectable("camelCase"))
        XCTAssertFalse(EnglishTypoModel.isCorrectable("h2o"), "digit")
        XCTAssertFalse(EnglishTypoModel.isCorrectable("well-knwon"), "hyphen")
        XCTAssertFalse(EnglishTypoModel.isCorrectable("tâi"), "romanized Taigi")
        XCTAssertFalse(EnglishTypoModel.isCorrectable("gí"))
        XCTAssertFalse(EnglishTypoModel.isCorrectable(""))
    }

    // MARK: - Strip

    /// `its|`, `lets|`, `id|`: a word of its own that is also a contraction without its
    /// apostrophe keeps the first cell and offers the contraction in the second, ahead of its
    /// completions, while it is typed. Once finished it is left alone.
    func testSuggestions_aKnownWordOffersItsContractionSecond() {
        XCTAssertEqual(
            strip("its", known: true, completions: ["itself"], contractions: ["it's"]),
            ["its", "it's", "itself"],
        )
        XCTAssertEqual(
            strip("lets", known: true, completions: ["letting"], contractions: ["let's"]),
            ["lets", "let's", "letting"],
        )
        XCTAssertEqual(
            strip("id", known: true, completions: ["idea", "ideal"], contractions: ["I'd"]),
            ["id", "I'd", "idea"],
        )
        XCTAssertEqual(strip("Its", known: true, contractions: ["it's"]), ["Its", "It's"], "the typed case")
        XCTAssertEqual(strip("its", finished: true, known: true, contractions: ["it's"]), [])
    }

    /// `thisbis|` and `h3llo|`: a one-slip reading leads the strip while the word is typed.
    func testSuggestions_aMissedSpaceOrANumberRowSlipLeads() {
        XCTAssertEqual(strip("thisbis", guesses: ["this is", "thesis"]), ["this is", "thesis"])
        XCTAssertEqual(strip("H3llo", guesses: ["hello"]), ["Hello"])
        XCTAssertEqual(strip("4ain", finished: true, guesses: ["rain"]), ["rain"])
        XCTAssertEqual(strip("gonmow", finished: true, guesses: ["go now", "go low"]), ["go now", "go low"])
    }

    /// `dont|`: a word in no list gets its contraction first, once.
    func testSuggestions_anUnknownWordOffersItsContractionFirst() {
        XCTAssertEqual(
            strip("dont", guesses: ["don't", "font"], contractions: ["don't"]),
            ["don't", "font"],
        )
    }

    func testSuggestions_whileTyping_completionsLead() {
        XCTAssertEqual(
            strip("hel", completions: ["hello", "help", "held", "helmet"], guesses: ["he'll", "hell", "help"]),
            ["hello", "help", "held"],
        )
    }

    /// `This is the best|`: the word typed right leads and its completions follow; nothing
    /// corrects it, and after Space there is nothing to offer.
    func testSuggestions_aKnownWordLeadsItsCompletions() {
        XCTAssertEqual(
            strip("best", known: true, completions: ["bestow", "bestseller", "bests"]),
            ["best", "bestow", "bestseller"],
        )
        XCTAssertEqual(strip("Best", known: true, completions: ["bestow"]), ["Best", "Bestow"])
        XCTAssertEqual(strip("best", finished: true, known: true, completions: ["bestow"]), [])
        XCTAssertEqual(strip("i", known: true, completions: ["in"]), ["I", "in"], "I still leads")
    }

    /// `monday|`: the list's capitalised spelling leads in place of the typed word, and is the
    /// pick once the word is finished; completions the list writes with a capital keep it.
    func testSuggestions_aWordAlwaysCapitalisedLeadsWithItsCapital() {
        XCTAssertEqual(
            strip("monday", known: true, completions: ["Mondays"], spelling: "Monday"),
            ["Monday", "Mondays"],
        )
        XCTAssertEqual(strip("monday", finished: true, known: true, spelling: "Monday"), ["Monday"])
        XCTAssertEqual(strip("ariz", completions: ["Arizona"]), ["Arizona"])
    }

    /// `This is the best |`: a known word is not corrected once finished, whatever guesses come
    /// in, so the strip is left to the next words; `i ` still gets `I`.
    func testSuggestions_afterAKnownWord_nothingToCorrect() {
        XCTAssertEqual(strip("best", finished: true, known: true, guesses: ["breast", "beat", "bet"]), [])
        XCTAssertEqual(strip("Best", finished: true, known: true, guesses: ["breast"]), [])
        XCTAssertEqual(strip("i", finished: true, known: true), ["I"])
    }

    /// `bset |`: a misspelled finished word still gets its corrections.
    func testSuggestions_afterAMisspelledWord_corrections() {
        XCTAssertEqual(
            strip("bset", finished: true, guesses: ["best", "beset", "bust"], rarities: ["best": 0.2]),
            ["best", "beset", "bust"],
        )
    }

    /// A guess that only continues the typed word is a completion, not a correction: `hell` for
    /// `hel` does not jump the queue however cheap it is.
    func testSuggestions_whileTyping_aOneSlipCorrectionGoesFirst() {
        XCTAssertEqual(
            strip("teh", completions: ["tehran"], guesses: ["tech", "the", "ten"]),
            ["the", "tehran", "ten"],
        )
        XCTAssertEqual(strip("hel", completions: ["hello"], guesses: ["hell", "gel"]), ["gel", "hello", "hell"])
    }

    func testSuggestions_whileTyping_noCompletions_guessesByCost() {
        XCTAssertEqual(
            strip("recieve", guesses: ["relieve", "receive", "reprieve", "recite"]),
            ["receive", "relieve", "reprieve"],
        )
    }

    /// Nothing continues `keybp`: the words its letters were meant to begin come before the
    /// checker's guesses at the fragment.
    func testSuggestions_whileTyping_aMistypedBeginningOffersTheWordsItMeant() {
        XCTAssertEqual(
            strip("keybp", guesses: ["keyed"], continuations: ["keyboard", "keyboards"]),
            ["keyboard", "keyboards", "keyed"],
        )
        XCTAssertEqual(
            strip("hel", completions: ["hello", "help", "held"], continuations: ["below"]),
            ["hello", "help", "held"],
        )
    }

    func testSuggestions_afterTheWord_theMoreCommonCorrectionComesFirst() {
        XCTAssertEqual(
            strip("wich", finished: true, guesses: ["witch", "which", "with"], rarities: ["with": 0.22, "which": 0.38]),
            ["with", "which", "witch"],
        )
    }

    func testSuggestions_afterTheWord_correctionsOnly() {
        XCTAssertEqual(
            strip("teh", finished: true, completions: ["tehran"], guesses: ["tech", "the", "tehran"]),
            ["the", "tech"],
        )
        XCTAssertEqual(strip("hello", finished: true, completions: ["hellos"]), [])
    }

    func testSuggestions_takeTheTypedCase() {
        XCTAssertEqual(strip("Teh", guesses: ["the"]), ["The"])
        XCTAssertEqual(strip("TEH", guesses: ["the"]), ["THE"])
        XCTAssertEqual(strip("Hel", completions: ["hello", "Helen"]), ["Hello", "Helen"])
    }

    func testSuggestions_theUsersOwnEntriesComeAsStored() {
        XCTAssertEqual(
            strip("omw", expansion: "On my way!", completions: ["omwards"]),
            ["On my way!", "omwards"],
        )
        XCTAssertEqual(
            strip("PA", names: ["Pamela"], completions: ["pat", "pal"]),
            ["Pamela", "PAT", "PAL"],
        )
    }

    func testSuggestions_neverRepeatAWordOrTheTypedOne() {
        XCTAssertEqual(strip("the", completions: ["the", "then", "then", "they"]), ["then", "they"])
        XCTAssertEqual(strip("i"), ["I"])
        XCTAssertEqual(strip("i", finished: true), ["I"])
        XCTAssertEqual(strip("I"), [])
    }
}
