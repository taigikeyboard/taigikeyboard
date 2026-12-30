// Pins what a finger on a candidate-bar button does: a tap, a long press, or nothing when it leaves or a scroll takes over.

@testable import TaigiKeyboard
import UIKit
import XCTest

@MainActor
final class BarTapRecognizerTests: XCTestCase {
    private final class StubTouch: UITouch {
        var point: CGPoint
        init(_ point: CGPoint) {
            self.point = point
        }

        override func location(in _: UIView?) -> CGPoint {
            point
        }
    }

    private var button: UIView!
    private var recognizer: BarTapRecognizer!
    private var log: [String] = []

    override func setUp() async throws {
        button = UIView(frame: CGRect(x: 0, y: 0, width: 40, height: 56))
        recognizer = BarTapRecognizer(target: nil, action: nil)
        button.addGestureRecognizer(recognizer)
        log = []
        recognizer.onTap = { [weak self] in self?.log.append("tap") }
        recognizer.onPressedChange = { [weak self] in self?.log.append($0 ? "down" : "up") }
    }

    func testBarTapRecognizer_liftOnButton_taps() {
        let touch = StubTouch(CGPoint(x: 20, y: 1))
        recognizer.touchesBegan([touch], with: UIEvent())
        recognizer.touchesEnded([touch], with: UIEvent())
        XCTAssertEqual(log, ["down", "up", "tap"])
    }

    func testBarTapRecognizer_liftFarFromButton_doesNotTap() {
        let touch = StubTouch(CGPoint(x: 20, y: 28))
        recognizer.touchesBegan([touch], with: UIEvent())
        touch.point = CGPoint(x: 20, y: 56 + BarTapRecognizer.releaseTolerance + 1)
        recognizer.touchesMoved([touch], with: UIEvent())
        recognizer.touchesEnded([touch], with: UIEvent())
        XCTAssertEqual(log, ["down", "up"])
    }

    func testBarTapRecognizer_scrollTakesOver_doesNotTap() {
        let touch = StubTouch(CGPoint(x: 20, y: 28))
        recognizer.touchesBegan([touch], with: UIEvent())
        recognizer.reset()
        recognizer.touchesEnded([touch], with: UIEvent())
        XCTAssertEqual(log, ["down", "up"])
    }

    func testBarTapRecognizer_onlyScrollPanStopsIt() {
        let scrollView = UIScrollView()
        let tap = UITapGestureRecognizer()
        scrollView.addGestureRecognizer(tap)
        XCTAssertTrue(recognizer.canBePrevented(by: scrollView.panGestureRecognizer))
        XCTAssertFalse(recognizer.canBePrevented(by: tap))
        XCTAssertFalse(recognizer.canPrevent(scrollView.panGestureRecognizer))
    }

    func testBarTapRecognizer_restingFinger_longPressesInsteadOfTapping() {
        let fired = expectation(description: "long press")
        recognizer.onLongPress = { [weak self] in
            self?.log.append("long")
            fired.fulfill()
        }
        let touch = StubTouch(CGPoint(x: 20, y: 28))
        recognizer.touchesBegan([touch], with: UIEvent())
        wait(for: [fired], timeout: BarTapRecognizer.longPressDuration + 2)
        recognizer.touchesEnded([touch], with: UIEvent())
        XCTAssertEqual(log, ["down", "up", "long"])
    }
}
