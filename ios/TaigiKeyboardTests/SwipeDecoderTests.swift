import CoreGraphics
@testable import TaigiKeyboard
import XCTest

/// Pins swipe typing's decoder (phase 2): which keys a word is swiped through (`SwipeWord`), how a
/// bundled word list is read (`SwipeLexicon`), and which word a path decodes to (`SwipeDecoder`).
///
/// The fixture keyboard is QWERTY with keys 40 pt wide and 50 pt tall; the rows start at x 0, 20
/// and 60. The split variant moves every key from x 200 on 120 pt to the right.
final class SwipeDecoderTests: XCTestCase {
    private static let rows = ["qwertyuiop", "asdfghjkl", "zxcvbnm"]
    private static let rowOffsets: [CGFloat] = [0, 20, 60]

    private static func keyboard(isSplit: Bool = false, without missing: String = "") -> [String: CGRect] {
        var frames: [String: CGRect] = [:]
        for (rowIndex, row) in rows.enumerated() {
            for (column, letter) in row.enumerated() where !missing.contains(letter) {
                var x = rowOffsets[rowIndex] + CGFloat(column) * 40
                if isSplit, x >= 200 {
                    x += 120
                }
                frames[String(letter)] = CGRect(x: x, y: CGFloat(rowIndex) * 50, width: 40, height: 50)
            }
        }
        return frames
    }

    private static let qwerty = keyboard()

    /// A lexicon of `counts`: each word's prior is its share of the counts.
    private static func lexicon(_ counts: [String: Double]) -> SwipeLexicon {
        let total = counts.values.reduce(0, +)
        return SwipeLexicon(words: counts.keys.sorted().compactMap { text in
            SwipeWord(text: text, logPrior: log((counts[text] ?? 1) / total))
        })
    }

    /// The path a finger draws through the key centres of `letters`, 40 samples, moved by `offset`.
    private static func path(
        _ letters: String,
        in frames: [String: CGRect] = qwerty,
        offset: CGSize = .zero,
    ) -> [CGPoint] {
        let centres = letters.compactMap { letter -> CGPoint? in
            guard let frame = frames[String(letter)] else { return nil }
            return CGPoint(x: frame.midX + offset.width, y: frame.midY + offset.height)
        }
        return SwipeDecoder.resampled(centres, count: 40)
    }

    private static func decodedTexts(
        _ path: [CGPoint],
        _ lexicon: SwipeLexicon,
        in frames: [String: CGRect] = qwerty,
        limit: Int = SwipeDecoder.maxMatches,
    ) -> [String] {
        SwipeDecoder.decode(path: path, frames: frames, lexicon: lexicon, limit: limit).map(\.word.text)
    }

    // MARK: - Words

    func testSwipeWord_keys_areLetterIndices() {
        XCTAssertEqual(SwipeWord(text: "tai", logPrior: -1)?.keys, [19, 0, 8])
        XCTAssertEqual(SwipeWord(text: "Tai", logPrior: -1)?.keys, [19, 0, 8], "case is not a key")
        XCTAssertEqual(SwipeWord(text: "Tai", logPrior: -1)?.text, "Tai")
    }

    func testSwipeWord_doubledLetter_isOneStop() {
        XCTAssertEqual(SwipeWord(text: "hello", logPrior: -1)?.keys, [7, 4, 11, 14])
        XCTAssertEqual(SwipeWord(text: "hoo", logPrior: -1)?.keys, [7, 14])
    }

    func testSwipeWord_apostropheAndHyphen_areWrittenNotSwiped() {
        XCTAssertEqual(SwipeWord(text: "don't", logPrior: -1)?.keys, [3, 14, 13, 19])
        XCTAssertEqual(SwipeWord(text: "tai-gi", logPrior: -1)?.keys, [19, 0, 8, 6, 8])
        XCTAssertEqual(SwipeWord(text: "don't", logPrior: -1)?.text, "don't")
    }

    func testSwipeWord_unswipeable_isNil() {
        for text in ["", "a", "oo", "a1", "two words", "é", "ㄅㄆ", "-"] {
            XCTAssertNil(SwipeWord(text: text, logPrior: -1), "'\(text)' cannot be swiped")
        }
    }

    func testSwipeWord_logPrior_isNeverPositive() {
        XCTAssertEqual(SwipeWord(text: "tai", logPrior: 2)?.logPrior, 0)
        XCTAssertEqual(SwipeWord(text: "tai", logPrior: -3)?.logPrior, -3)
    }

    func testSwipeWord_keyIndex_onlyLowerCaseBasicLatin() {
        XCTAssertEqual(SwipeWord.keyIndex(forName: "a"), 0)
        XCTAssertEqual(SwipeWord.keyIndex(forName: "z"), 25)
        for name in ["", "A", "1", "ab", "o͘", "é"] {
            XCTAssertNil(SwipeWord.keyIndex(forName: name), "'\(name)' is no swipe key")
        }
    }

    // MARK: - Lexicon

    func testSwipeLexicon_countedLines_readsWordsAndSkipsTheRest() {
        let text = "# a comment\ntai\t30\ngua\t10\n\nbroken line\nnocount\tx\nzero\t0\na\t500\n"
        let lexicon = SwipeLexicon(countedLines: text)
        // `a` cannot be swiped but its count still weighs in the total (540).
        XCTAssertEqual(lexicon.count, 2)
        XCTAssertFalse(lexicon.isEmpty)
        let tai = lexicon.wordsByFirstKey[19]
        XCTAssertEqual(tai.map(\.text), ["tai"])
        XCTAssertEqual(tai.first?.logPrior ?? 0, log(30.0 / 540.0), accuracy: 1e-9)
        XCTAssertEqual(lexicon.wordsByFirstKey[6].map(\.text), ["gua"])
    }

    func testSwipeLexicon_groupsByFirstKey() {
        let lexicon = Self.lexicon(["tai": 1, "tsit": 1, "gua": 1])
        XCTAssertEqual(lexicon.wordsByFirstKey.count, SwipeWord.keyCount)
        XCTAssertEqual(lexicon.wordsByFirstKey[19].map(\.text), ["tai", "tsit"])
        XCTAssertEqual(lexicon.wordsByFirstKey[6].map(\.text), ["gua"])
        XCTAssertTrue(SwipeLexicon.empty.isEmpty)
        XCTAssertTrue(SwipeLexicon(countedLines: "").isEmpty)
    }

    // MARK: - Decoding

    func testSwipeDecoder_pathThroughAWordsKeys_decodesToThatWord() {
        let lexicon = Self.lexicon(["tai": 10, "thai": 10, "ta": 10, "tsai": 10, "lai": 10, "tui": 10])
        XCTAssertEqual(Self.decodedTexts(Self.path("tai"), lexicon).first, "tai")
    }

    func testSwipeDecoder_shortChatWord_beatsAMoreFrequentNeighbour() {
        // Counts as in the bundled list: `on` is six times as common as `ok`.
        let lexicon = Self.lexicon(["ok": 600, "on": 3750, "pm": 605, "oil": 82, "oak": 21])
        XCTAssertEqual(Self.decodedTexts(Self.path("ok"), lexicon).first, "ok")
    }

    func testSwipeDecoder_keysOnlyPassedOver_doNotCount() {
        // g → u → a crosses y, t, r, f, d and s on the way; phase 1 typed them all.
        let lexicon = Self.lexicon(["gua": 10, "ga": 10, "gia": 10, "kua": 10])
        XCTAssertEqual(Self.decodedTexts(Self.path("gua"), lexicon).first, "gua")
    }

    func testSwipeDecoder_doubledLetter_needsNoLoop() {
        let lexicon = Self.lexicon(["hello": 10, "help": 10, "halo": 10, "hero": 10])
        XCTAssertEqual(Self.decodedTexts(Self.path("helo"), lexicon).first, "hello")
    }

    func testSwipeDecoder_apostrophe_isWrittenByTheWord() {
        let lexicon = Self.lexicon(["don't": 10, "dot": 10, "dint": 10])
        XCTAssertEqual(Self.decodedTexts(Self.path("dont"), lexicon).first, "don't")
    }

    func testSwipeDecoder_sameLine_thePriorDecides() {
        // p, o, i, u and t share a row: the three words are one straight line.
        let lexicon = Self.lexicon(["pit": 1, "put": 100, "pot": 10])
        XCTAssertEqual(Self.decodedTexts(Self.path("pt"), lexicon), ["put", "pot", "pit"])
    }

    func testSwipeDecoder_pathDrawnOffCentre_stillDecodes() {
        let path = Self.path("taigi", offset: CGSize(width: 10, height: -8))
        let even = Self.lexicon(["taigi": 10, "tai": 10, "tsit": 10, "taiji": 10, "thinn": 10])
        XCTAssertEqual(Self.decodedTexts(path, even).first, "taigi")
        // A thousandfold more frequent neighbour does not take a well-drawn path over.
        let skewed = Self.lexicon(["taigi": 1, "tai": 1000, "tsit": 10, "taiji": 1000, "thinn": 10])
        XCTAssertEqual(Self.decodedTexts(path, skewed).first, "taigi")
    }

    func testSwipeDecoder_splitKeyboard_usesTheKeysWhereTheyAre() {
        let split = Self.keyboard(isSplit: true)
        XCTAssertEqual(split["g"]?.minX, 180)
        XCTAssertEqual(split["h"]?.minX, 340, "the right half starts past the gap")
        let lexicon = Self.lexicon(["lang": 10, "lan": 10, "kang": 10, "long": 10])
        XCTAssertEqual(Self.decodedTexts(Self.path("lang", in: split), lexicon, in: split).first, "lang")
    }

    func testSwipeDecoder_wordWithAKeyTheLayoutLacks_isSkipped() {
        let frames = Self.keyboard(without: "a")
        let lexicon = Self.lexicon(["tai": 10, "ti": 10])
        XCTAssertEqual(Self.decodedTexts(Self.path("ti", in: frames), lexicon, in: frames), ["ti"])
    }

    func testSwipeDecoder_noWordNearThePath_isEmpty() {
        XCTAssertEqual(Self.decodedTexts(Self.path("mn"), Self.lexicon(["tai": 10])), [])
        XCTAssertEqual(Self.decodedTexts(Self.path("tai"), .empty), [])
    }

    func testSwipeDecoder_degenerateInput_isEmpty() {
        let lexicon = Self.lexicon(["tai": 10])
        XCTAssertEqual(Self.decodedTexts([], lexicon), [])
        XCTAssertEqual(Self.decodedTexts([CGPoint(x: 180, y: 25)], lexicon), [])
        // A path of no length.
        XCTAssertEqual(Self.decodedTexts([CGPoint(x: 180, y: 25), CGPoint(x: 180, y: 25)], lexicon), [])
        XCTAssertEqual(Self.decodedTexts(Self.path("tai"), lexicon, in: [:]), [])
        XCTAssertEqual(Self.decodedTexts(Self.path("tai"), lexicon, limit: 0), [])
    }

    func testSwipeDecoder_limitAndOrder() {
        let lexicon = Self.lexicon(["pit": 1, "put": 100, "pot": 10])
        let matches = SwipeDecoder.decode(path: Self.path("pt"), frames: Self.qwerty, lexicon: lexicon, limit: 2)
        XCTAssertEqual(matches.map(\.word.text), ["put", "pot"])
        XCTAssertLessThan(matches[0].cost, matches[1].cost)
    }

    /// `its` and `it's` are one path: the likelier one is written, the other is offered right
    /// after it, ahead of a word (`is`) whose cost lies between the two.
    func testSwipeDecoder_wordsOnTheSameKeys_theLikelierLeadsAndTheOtherFollows() {
        let contractionLeads = Self.lexicon(["it's": 300, "its": 100, "is": 500, "ids": 1, "us": 200])
        XCTAssertEqual(Array(Self.decodedTexts(Self.path("its"), contractionLeads).prefix(2)), ["it's", "its"])
        let wordLeads = Self.lexicon(["well": 300, "we'll": 100, "will": 400, "week": 90, "who": 500])
        XCTAssertEqual(Array(Self.decodedTexts(Self.path("wel"), wordLeads).prefix(2)), ["well", "we'll"])
    }

    /// A twin too rare to make the list on its own cost still takes the second place, and the
    /// list stays `limit` long.
    func testSwipeDecoder_wordsOnTheSameKeys_theTwinIsNeverCutOff() {
        let lexicon = Self.lexicon(["I'll": 1_000_000, "ill": 0.000_001, "oil": 1000, "ol": 1000, "ok": 1000])
        let texts = Self.decodedTexts(Self.path("il"), lexicon, limit: 3)
        XCTAssertEqual(Array(texts.prefix(2)), ["I'll", "ill"])
        XCTAssertEqual(texts.count, 3)
        XCTAssertEqual(Self.decodedTexts(Self.path("il"), lexicon, limit: 1), ["I'll"])
    }

    /// A word that only passes near the best one's keys is no twin: order is by cost.
    func testSwipeDecoder_wordsOnOtherKeys_keepTheirOrder() {
        let lexicon = Self.lexicon(["pit": 1, "put": 100, "pot": 10, "pout": 50])
        let matches = SwipeDecoder.decode(path: Self.path("pt"), frames: Self.qwerty, lexicon: lexicon)
        XCTAssertEqual(matches.map(\.cost), matches.map(\.cost).sorted())
    }

    func testSwipeDecoder_sameTextTwice_isListedOnce() throws {
        let rare = try XCTUnwrap(SwipeWord(text: "tai", logPrior: -9))
        let common = try XCTUnwrap(SwipeWord(text: "tai", logPrior: -1))
        let matches = SwipeDecoder.decode(
            path: Self.path("tai"),
            frames: Self.qwerty,
            lexicon: SwipeLexicon(words: [rare, common]),
        )
        XCTAssertEqual(matches.map(\.word), [common])
    }

    // MARK: - Result

    func testSwipeDecoder_result() {
        let lexicon = Self.lexicon(["tai": 10, "tsai": 5])
        let path = Self.path("tai")
        let keys = ["t", "r", "e", "w", "a", "s", "d", "f", "g", "h", "u", "i"]
        XCTAssertEqual(
            SwipeDecoder.result(passedKeys: keys, path: path, frames: Self.qwerty, lexicon: lexicon),
            .words(["tai", "tsai"]),
        )
        // No word list (the resource is missing): what phase 1 typed, so the failure shows.
        XCTAssertEqual(
            SwipeDecoder.result(passedKeys: keys, path: path, frames: Self.qwerty, lexicon: nil),
            .letters(keys),
        )
        XCTAssertEqual(
            SwipeDecoder.result(passedKeys: keys, path: path, frames: Self.qwerty, lexicon: .empty),
            .letters(keys),
        )
        // A word list with no word for the path types nothing.
        XCTAssertEqual(
            SwipeDecoder.result(passedKeys: ["m", "n"], path: Self.path("mn"), frames: Self.qwerty, lexicon: lexicon),
            .nothing,
        )
        // No swipe (a tap, a cancelled touch).
        XCTAssertEqual(
            SwipeDecoder.result(passedKeys: [], path: path, frames: Self.qwerty, lexicon: lexicon),
            .nothing,
        )
    }

    // MARK: - Geometry

    func testSwipeDecoder_resampled_isEvenlySpacedAndKeepsTheEnds() {
        let corner = [CGPoint(x: 0, y: 0), CGPoint(x: 30, y: 0), CGPoint(x: 30, y: 30)]
        let points = SwipeDecoder.resampled(corner, count: 7)
        XCTAssertEqual(points.count, 7)
        XCTAssertEqual(points.first, corner.first)
        XCTAssertEqual(points[6].x, 30, accuracy: 1e-6)
        XCTAssertEqual(points[6].y, 30, accuracy: 1e-6)
        // 60 pt of path in 6 steps: the fourth point is the corner.
        XCTAssertEqual(points[3].x, 30, accuracy: 1e-6)
        XCTAssertEqual(points[3].y, 0, accuracy: 1e-6)
        XCTAssertEqual(points[4].y, 10, accuracy: 1e-6)
    }

    func testSwipeDecoder_resampled_degenerate() {
        let point = CGPoint(x: 5, y: 5)
        XCTAssertEqual(SwipeDecoder.resampled([point, point], count: 4), [point, point, point, point])
        XCTAssertEqual(SwipeDecoder.resampled([], count: 4), [])
    }

    func testSwipeDecoder_shape_isCentredAndScaled() {
        let points = [CGPoint(x: 100, y: 50), CGPoint(x: 300, y: 50)]
        let shape = SwipeDecoder.shape(of: points, minimumSide: 40)
        XCTAssertEqual(shape, [CGPoint(x: -0.5, y: 0), CGPoint(x: 0.5, y: 0)])
        // A path shorter than a key is not blown up to full size.
        let short = SwipeDecoder.shape(of: [CGPoint(x: 0, y: 0), CGPoint(x: 10, y: 0)], minimumSide: 40)
        XCTAssertEqual(short, [CGPoint(x: -0.125, y: 0), CGPoint(x: 0.125, y: 0)])
    }

    func testSwipeDecoder_keyWidthAndCentres() {
        XCTAssertEqual(SwipeDecoder.keyWidth(of: Self.qwerty), 40)
        XCTAssertEqual(SwipeDecoder.keyWidth(of: [:]), 0)
        let centres = SwipeDecoder.keyCentres(of: ["a": CGRect(x: 20, y: 50, width: 40, height: 50), "1": .zero])
        XCTAssertEqual(centres.count, SwipeWord.keyCount)
        XCTAssertEqual(centres[0], CGPoint(x: 40, y: 75))
        XCTAssertNil(centres[1])
    }
}
