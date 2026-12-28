@testable import TaigiKeyboard
import XCTest

final class GoodTaigiWheelTests: XCTestCase {
    private let bounds = CGRect(x: 0, y: -50, width: 375, height: 266)

    private func cell(_ key: Int) -> CGRect {
        CGRect(x: CGFloat(key % 5) * 75, y: CGFloat(key / 5) * 54, width: 75, height: 54)
    }

    func testGoodTaigiWheel_topRowSlidesAsideWithoutLeavingExtension() {
        for width: CGFloat in [51, 75, 120] {
            let size = CGSize(width: width, height: 54)
            for key in [1, 2, 3] {
                let x = width * (CGFloat(key) + 0.5)
                let left = key >= 2
                let start = GoodTaigiWheel.placement(touch: CGPoint(x: x, y: 27), cell: size, top: -50, onLeft: left)
                let end = GoodTaigiWheel.placement(touch: CGPoint(x: x, y: -27), cell: size, top: -50, onLeft: left)
                XCTAssertLessThan(end.center.y, start.center.y)
                XCTAssertGreaterThanOrEqual(end.center.y - end.radius, -50.001)
                XCTAssertGreaterThanOrEqual(end.center.x - end.radius, -0.001)
                XCTAssertLessThanOrEqual(end.center.x + end.radius, width * 5 + 0.001)
                XCTAssertGreaterThan(abs(end.center.x - x), end.radius)
            }
        }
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
}
