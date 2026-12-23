@testable import TaigiKeyboard
import XCTest

/// Tests for `GoodTaigiArrangement`: where the GoodTaigi keys sit. Mirrors GoodTaigiArrangementTest.kt.
final class GoodTaigiArrangementTests: XCTestCase {
    private func moved(_ pairs: (Int, Int)...) -> GoodTaigiArrangement {
        var arrangement = GoodTaigiArrangement.standard
        for (first, second) in pairs {
            arrangement.swap(first, second)
        }
        return arrangement
    }

    func testStandard_keysSitInOrderAndTheOuterColumnsTradePlacesWhenDockedLeft() {
        let standard = GoodTaigiArrangement.standard
        XCTAssertEqual((0 ..< 20).map { standard.key(at: $0, left: false, page: .taigi) }, Array(0 ..< 20))
        XCTAssertEqual((0 ..< 10).map { standard.key(at: $0, left: true, page: .taigi) }, [4, 1, 2, 3, 0, 9, 6, 7, 8, 5])
    }

    func testCanSwap_characterKeysAmongThemselvesFunctionKeysAmongThemselves() {
        XCTAssertTrue(GoodTaigiArrangement.canSwap(1, 18))
        XCTAssertTrue(GoodTaigiArrangement.canSwap(10, 14))
        XCTAssertTrue(GoodTaigiArrangement.canSwap(4, 19), "another row")
        XCTAssertTrue(moved((4, 19)).isValid)
        XCTAssertFalse(GoodTaigiArrangement.canSwap(0, 1), "a character and a function key")
        XCTAssertFalse(GoodTaigiArrangement.canSwap(1, 1))
        XCTAssertEqual(moved((0, 1)), .standard)
    }

    func testCharactersMoveOnTheTaigiPageOnlyFunctionKeysOnEveryPage() {
        let moved = moved((1, 17), (15, 19))
        XCTAssertTrue(moved.isValid)
        XCTAssertEqual(moved.key(at: 1, left: false, page: .taigi), 17)
        XCTAssertEqual(moved.key(at: 17, left: false, page: .taigi), 1)
        for page in [Taigi_Engine_GoodTaigiPage.number, .english] {
            XCTAssertEqual(moved.key(at: 1, left: false, page: page), 1)
        }
        for page in [Taigi_Engine_GoodTaigiPage.taigi, .number, .english] {
            XCTAssertEqual(moved.key(at: 15, left: false, page: page), 19)
            XCTAssertEqual(moved.key(at: 15, left: true, page: page), 15)
        }
    }

    func testEnglishSpace_takesThePlaceOfTheScriptKeyJoinedWhileTheyTouch() {
        let standard = GoodTaigiArrangement.standard
        XCTAssertTrue(standard.joinsEnglishSpace)
        XCTAssertEqual(standard.key(at: 9, left: false, page: .english), 14)
        XCTAssertEqual(standard.key(at: 5, left: true, page: .english), 14)
        XCTAssertEqual(standard.key(at: 9, left: false, page: .number), 9)
        let apart = moved((10, 14))
        XCTAssertFalse(apart.joinsEnglishSpace)
        XCTAssertEqual((0 ..< 20).filter { apart.key(at: $0, left: false, page: .english) == 14 }, [9, 10])
        XCTAssertTrue(moved((10, 14), (5, 9)).joinsEnglishSpace)
        // 文/A at the top right with Space right below it, in rows 0 and 1.
        let top = moved((9, 4), (14, 4))
        XCTAssertEqual([top.place(of: 9), top.place(of: 14)], [4, 9])
        XCTAssertTrue(top.joinsEnglishSpace)
        XCTAssertFalse(moved((9, 14)).joinsEnglishSpace, "Space above 文/A")
    }

    func testRemovedEmojiKey_leavesNoKeyOnAnyPage() {
        var removed = GoodTaigiArrangement.standard
        removed.hasEmojiKey = false
        for page in [Taigi_Engine_GoodTaigiPage.taigi, .number, .english] {
            XCTAssertNil(removed.key(at: 15, left: false, page: page))
        }
    }

    func testRecord_isTheOneAndroidReads() throws {
        // The same JSON as GoodTaigiArrangementTest.kt.
        func layout(_ keys: String) throws -> GoodTaigiCustomLayout {
            let json = #"{"id":"0B0E7A5C-3B52-4C57-8B0B-0D9B5F0C5A11","name":"Mine","use":"tl","slots":{},"#
                + #""arrangement":{"keys":\#(keys),"hasEmojiKey":false}}"#
            return try JSONDecoder().decode(GoodTaigiCustomLayout.self, from: Data(json.utf8))
        }
        let saved = try layout("[4,2,1,3,0,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19]")
        var expected = moved((0, 4), (1, 2))
        expected.hasEmojiKey = false
        XCTAssertTrue(saved.isValid)
        XCTAssertEqual(saved.keyArrangement, expected)
        XCTAssertEqual(try JSONDecoder().decode(GoodTaigiCustomLayout.self, from: JSONEncoder().encode(saved)), saved)
        for misplaced in [
            "[1,0,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19]",
            "[0,1,1,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19]",
            "[0,1]",
        ] {
            XCTAssertFalse(try layout(misplaced).isValid, misplaced)
        }
    }

    func testContinuesStroke_aFunctionKeyRepeatsOnlyItsOwnTap() {
        for key in [0, 4, 9, 10, 14, 19] {
            XCTAssertFalse(GoodTaigiKeys.continuesStroke(key, endpoint: "@swipe:iu"), "\(key)")
        }
        XCTAssertTrue(GoodTaigiKeys.continuesStroke(13, endpoint: "@swipe:iu"))
        XCTAssertTrue(GoodTaigiKeys.continuesStroke(0, endpoint: "@double"))
    }

    func testHasLanding_aReleaseOutsideTheRowsLandsOnlyForTheShortcutKey() {
        XCTAssertFalse(GoodTaigiKeys.hasLanding(12, isInsideRows: false))
        XCTAssertTrue(GoodTaigiKeys.hasLanding(12, isInsideRows: true))
        XCTAssertTrue(GoodTaigiKeys.hasLanding(GoodTaigiKeys.shortcut, isInsideRows: false))
    }

    func testBackToTheStandard_isNoLongerStored() throws {
        var layout = GoodTaigiCustomLayout(name: "Mine")
        layout.keyArrangement.swap(1, 2)
        XCTAssertTrue(try String(decoding: JSONEncoder().encode(layout), as: UTF8.self).contains("arrangement"))
        layout.keyArrangement.swap(1, 2)
        XCTAssertFalse(try String(decoding: JSONEncoder().encode(layout), as: UTF8.self).contains("arrangement"))
    }
}
