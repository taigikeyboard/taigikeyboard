import KeyboardKit
@testable import TaigiKeyboard
import XCTest

/// The grid's labels never touch each other or leave the key, whatever the script, options or key size.
final class GoodTaigiKeyLabelsTests: XCTestCase {
    func testPunctuationSkipsOnlyAnEqualSpanLiteralInHanjiMode() {
        let echo = AutocompleteSuggestion(text: "likamtsai", title: "likamtsai", subtitle: nil, additionalInfo: ["consumedBytes": "9"])
        let phrase = AutocompleteSuggestion(text: "lí kám tsai", title: "lí kám tsai", subtitle: "你敢知", additionalInfo: ["consumedBytes": "9", "hanji": "你敢知"])
        let part = AutocompleteSuggestion(text: "li̍k", title: "li̍k", subtitle: "綠", additionalInfo: ["consumedBytes": "3", "hanji": "綠"])
        let roman = AutocompleteSuggestion(text: "lí kám tsai", title: "lí kám tsai", subtitle: nil, additionalInfo: ["consumedBytes": "9", "cellScript": "roman"])
        XCTAssertEqual(GoodTaigiKeys.punctuationChoice([roman, phrase], selected: 0, hanji: true), 0)
        let words = [echo, phrase, part]
        XCTAssertEqual(GoodTaigiKeys.punctuationChoice(words, selected: 0, hanji: true), 1)
        XCTAssertEqual(GoodTaigiKeys.punctuationChoice(words, selected: 0, hanji: false), 0)
        XCTAssertEqual(GoodTaigiKeys.punctuationChoice(words, selected: 2, hanji: true), 2)
        XCTAssertEqual(GoodTaigiKeys.punctuationChoice([echo, part], selected: 0, hanji: true), 0)
    }

    /// iPhone portrait, narrow one-handed, landscape and iPad keys.
    private static let sizes = [CGSize(width: 68, height: 48), CGSize(width: 50, height: 48), CGSize(width: 120, height: 31), CGSize(width: 150, height: 70)]

    func testGoodTaigiKeyLabels_allScriptsAndOptions_labelsStayApartInsideTheKey() throws {
        for mode in GoodTaigiCard.modes {
            for hasOptions in [false, true] {
                var request = Taigi_Engine_GoodTaigiStroke()
                request.key = -1
                request.mode = mode.rawValue
                request.hanji = !hasOptions
                request.digits = hasOptions
                request.letters = hasOptions
                request.dialect = hasOptions
                request.directNg = hasOptions
                try assertApart(request, "\(mode) options=\(hasOptions)")
            }
        }
    }

    func testShowsGrid_forTheTaigiLettersOnly() {
        for mode in GoodTaigiCard.modes {
            XCTAssertTrue(GoodTaigiKeys.showsGrid(for: .alphabetic, mode: mode))
            for type in [Keyboard.KeyboardType.numeric, .symbolic, .emojis] {
                XCTAssertFalse(GoodTaigiKeys.showsGrid(for: type, mode: mode))
            }
        }
        XCTAssertFalse(GoodTaigiKeys.showsGrid(for: .alphabetic, mode: .english))
        XCTAssertFalse(GoodTaigiKeys.showsGrid(for: .numeric, mode: .english))
    }

    func testStackingSides_splitsTwoLettersButKeepsALoneSlash() {
        XCTAssertEqual(GoodTaigiKeyLabels.stackingSides(["1", "ㆡ/ㆢ", "", "", "", "/", "", "", ""]), ["1", "ㆡ\nㆢ", "", "", "", "/", "", "", ""])
    }

    func testFontType_everyToneMarkHasAWidthInEveryKeyFont() throws {
        XCTAssertNotNil(UIFont(name: KeyboardFonts.openHuninnFontName, size: 20), "the bundled font is not registered")
        var request = Taigi_Engine_GoodTaigiStroke()
        request.key = -1
        request.mode = InputMode.tps.rawValue
        let labels = try XCTUnwrap(RustEngineBridge.goodTaigi(request)).labels
        for fontType in FontType.allCases {
            for label in labels[16 * 9 ..< 17 * 9] {
                let font = KeyboardFonts.uiFont(for: GoodTaigiKeyLabels.fontType(for: label, in: fontType), size: 12)
                XCTAssertGreaterThan((label as NSString).size(withAttributes: [.font: font]).width, 0, "\(label) in \(fontType)")
            }
        }
        XCTAssertEqual(GoodTaigiKeyLabels.fontType(for: "ㄅ", in: .openHuninn), .openHuninn)
    }

    func testPlace_fontScale_resizesALabelWithRoomToSpare() {
        let labels = ["a"] + Array(repeating: "", count: 8)
        let sizes = [0.85, 1, 1.15].map { scale in
            GoodTaigiKeyLabels.place(labels, in: CGSize(width: 68, height: 48), fontScale: scale) { _, fontSize in fontSize / 2 }[0].fontSize
        }
        // trace: no hints → tap = 48 × 0.46 = 22.08, times the scale; the 40 pt inner height leaves it whole.
        XCTAssertEqual(sizes[0], 18.768, accuracy: 0.001)
        XCTAssertEqual(sizes[1], 22.08, accuracy: 0.001)
        XCTAssertEqual(sizes[2], 25.392, accuracy: 0.001)
    }

    private func assertApart(_ request: Taigi_Engine_GoodTaigiStroke, _ context: String) throws {
        let labels = try XCTUnwrap(RustEngineBridge.goodTaigi(request)).labels
        XCTAssertEqual(labels.count, 180)
        for key in 0 ..< 20 {
            for size in Self.sizes {
                assertApart(GoodTaigiKeyLabels.stackingSides(Array(labels[key * 9 ..< key * 9 + 9])), size, "\(context) key=\(key)")
            }
        }
    }

    private func assertApart(_ labels: [String], _ size: CGSize, _ context: String) {
        // The theme's key font size runs from 0.85 to 1.15.
        for fontScale in [0.85, 1, 1.15] {
            assertApart(labels, size, fontScale: fontScale, "\(context) x\(fontScale)")
        }
    }

    private func assertApart(_ labels: [String], _ size: CGSize, fontScale: CGFloat, _ context: String) {
        let placed = GoodTaigiKeyLabels.place(labels, in: size, fontScale: fontScale) { slot, fontSize in
            (labels[slot] as NSString).size(withAttributes: [.font: UIFont.systemFont(ofSize: fontSize)]).width
        }
        XCTAssertEqual(placed.count, labels.count(where: { !$0.isEmpty }), context)
        let key = CGRect(origin: .zero, size: size)
        for (index, item) in placed.enumerated() {
            XCTAssertTrue(key.contains(item.frame), "\(context) \(size): \(labels[item.slot]) leaves the key")
            for other in placed.dropFirst(index + 1) {
                XCTAssertFalse(
                    item.frame.intersects(other.frame),
                    "\(context) \(size): \(labels[item.slot]) overlaps \(labels[other.slot])",
                )
            }
        }
    }
}
