@testable import TaigiKeyboard
import XCTest

/// The pentagon and the cross open on the side of the flick and never leave the keyboard.
final class GoodTaigiFlickBubbleTests: XCTestCase {
    private let bounds = CGRect(x: 0, y: -50, width: 375, height: 266)
    private let gap = CGSize(width: 6, height: 9)

    private func cell(_ key: Int) -> CGRect {
        CGRect(x: CGFloat(key % 5) * 75, y: CGFloat(key / 5) * 54, width: 75, height: 54)
    }

    private func pentagon(_ slot: Int, _ key: Int) throws -> CGRect {
        try XCTUnwrap(GoodTaigiFlickBubble.pentagon(slot, key: cell(key).insetBy(dx: 3, dy: 4.5), gap: gap, bounds: bounds))
    }

    func testGoodTaigiWheel_followsTheFingerUpToTheTopOfTheKeyboard() {
        let size = CGSize(width: 75, height: 54)
        let radius = GoodTaigiWheel.radius(size)
        func center(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            GoodTaigiWheel.center(touch: CGPoint(x: x, y: y), cell: size, top: bounds.minY)
        }
        for key in 10 ..< GoodTaigiKeys.count {
            let touch = CGPoint(x: cell(key).midX, y: cell(key).midY)
            XCTAssertLessThan(center(touch.x, touch.y).y + radius, touch.y, "key \(key): the wheel is clear of the finger")
        }
        XCTAssertEqual(center(187, 189).y - center(187, 135).y, 54, accuracy: 0.01)
        XCTAssertEqual(center(187, 27).y, bounds.minY + radius)
        XCTAssertEqual(center(0, 135).x, radius)
        XCTAssertEqual(center(375, 135).x, 375 - radius)
    }

    func testGoodTaigiFlickBubble_pentagon_opensTowardsTheFlickWithItsTipOnTheKey() throws {
        let center = CGPoint(x: cell(7).midX, y: cell(7).midY)
        XCTAssertEqual(try pentagon(1, 7).minX, center.x + gap.width)
        XCTAssertEqual(try pentagon(3, 7).minY, center.y + gap.height)
        XCTAssertEqual(try pentagon(5, 7).maxX, center.x - gap.width)
        XCTAssertEqual(try pentagon(7, 7).maxY, center.y - gap.height)
        for slot in [1, 3, 5, 7] {
            let rect = try pentagon(slot, 7)
            let tip = GoodTaigiFlickBubble.corners(slot, in: rect)[0]
            XCTAssertTrue(cell(7).contains(tip), "slot \(slot)")
            XCTAssertFalse(cell(7).contains(GoodTaigiFlickBubble.labelCenter(slot, in: rect)), "slot \(slot): the character is clear of the finger's key")
        }
        XCTAssertNil(GoodTaigiFlickBubble.pentagon(0, key: cell(7), gap: gap, bounds: bounds))
    }

    func testGoodTaigiFlickBubble_everyKeyAndDirection_staysOnTheKeyboard() throws {
        for key in 0 ..< GoodTaigiKeys.count {
            for slot in [1, 3, 5, 7] {
                XCTAssertTrue(try bounds.contains(pentagon(slot, key)), "key \(key) slot \(slot)")
            }
        }
        for key in 0 ..< GoodTaigiKeys.count where GoodTaigiKeys.isCharacter(key) {
            let cells = GoodTaigiFlickBubble.cross(["a", "b", "", "c", "", "d", "", "e", ""], cell: cell(key), bounds: bounds)
            XCTAssertEqual(cells.count, 5)
            XCTAssertTrue(cells.values.allSatisfy(bounds.contains), "key \(key)")
        }
    }

    func testGoodTaigiFlickBubble_cross_leavesOutEmptyDirections() {
        let cells = GoodTaigiFlickBubble.cross(["a", "", "", "", "", "b", "", "c", ""], cell: cell(7), bounds: bounds)
        XCTAssertEqual(cells, [0: cell(7), 5: cell(6), 7: cell(2)])
    }
}
