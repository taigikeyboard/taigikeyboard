@testable import TaigiKeyboard
import XCTest

/// Fingers that overlap or arrive in one batch each become a contact of their own.
final class GoodTaigiTouchTrackerTests: XCTestCase {
    private typealias Tracker = GoodTaigiTouchTracker<Int>

    private func at(_ x: CGFloat, _ y: CGFloat, _ ms: Double) -> Tracker.Sample {
        (CGPoint(x: x, y: y), Date(timeIntervalSinceReferenceDate: ms / 1000))
    }

    private func touch(from start: CGPoint, _ sample: Tracker.Sample) -> GoodTaigiTouch {
        GoodTaigiTouch(startLocation: start, location: sample.location, time: sample.time)
    }

    func testGoodTaigiTouchTracker_secondFingerWhileFirstIsDown_completesTheFirst() {
        var tracker = Tracker()
        let a = at(10, 10, 0), b = at(90, 10, 60)
        XCTAssertEqual(tracker.began(1, a), [.changed([touch(from: a.location, a)])])
        XCTAssertEqual(tracker.began(2, b), [
            .ended([touch(from: a.location, at(10, 10, 60))]),
            .changed([touch(from: b.location, b)]),
        ])
        XCTAssertNil(tracker.moved(1, [at(12, 40, 70)]), "the first finger already typed its key")
        XCTAssertNil(tracker.ended(1, [at(12, 40, 80)]))
        XCTAssertEqual(tracker.ended(2, [at(90, 10, 90)]), .ended([touch(from: b.location, at(90, 10, 90))]))
    }

    func testGoodTaigiTouchTracker_secondFingerDuringFlick_keepsTheFlick() {
        var tracker = Tracker()
        _ = tracker.began(1, at(10, 50, 0))
        _ = tracker.moved(1, [at(10, 0, 40)])
        XCTAssertEqual(tracker.began(2, at(90, 10, 60)).first, .ended([touch(from: CGPoint(x: 10, y: 50), at(10, 0, 60))]))
    }

    func testGoodTaigiTouchTracker_coalescedTurn_keepsTheCornerAndTheRelease() {
        var tracker = Tracker()
        let start = CGPoint(x: 100, y: 0)
        _ = tracker.began(1, at(100, 0, 0))
        let samples = [at(50, 0, 30), at(0, 0, 60), at(0, 1, 65), at(0, 50, 90), at(0, 51, 120)]
        XCTAssertEqual(tracker.ended(1, samples), .ended([samples[0], samples[1], samples[3], samples[4]].map { touch(from: start, $0) }))
    }

    func testGoodTaigiTouchTracker_secondFingerWhileChoosing_isIgnored() {
        var tracker = Tracker()
        _ = tracker.began(1, at(10, 10, 0))
        XCTAssertEqual(tracker.began(2, at(90, 10, 400), keepsCurrent: true), [])
        XCTAssertNil(tracker.ended(2, [at(90, 10, 450)]))
        XCTAssertNotNil(tracker.ended(1, [at(10, 10, 500)]))
    }

    func testGoodTaigiTouchTracker_cancelledFinger_endsNothingAndFreesTheGrid() {
        var tracker = Tracker()
        _ = tracker.began(1, at(10, 10, 0))
        XCTAssertNil(tracker.cancelled(2))
        XCTAssertEqual(tracker.cancelled(1), .cancelled)
        XCTAssertNil(tracker.ended(1, [at(10, 10, 20)]))
        XCTAssertEqual(tracker.began(2, at(90, 10, 40)).count, 1)
    }
}
