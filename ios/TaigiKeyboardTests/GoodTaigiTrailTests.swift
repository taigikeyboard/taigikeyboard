@testable import TaigiKeyboard
import XCTest

/// The trail thins, fades and goes away behind the finger, with the web version's numbers.
final class GoodTaigiTrailTests: XCTestCase {
    private func trail(_ points: [(x: CGFloat, ms: Double, starts: Bool)]) -> GoodTaigiTrail {
        var trail = GoodTaigiTrail()
        for point in points {
            trail.add(CGPoint(x: point.x, y: 0), at: point.ms / 1000, startsStroke: point.starts)
        }
        return trail
    }

    func testGoodTaigiTrail_thinsAndFadesWithTheAgeOfItsOlderEnd() throws {
        let trail = trail([(0, 0, true), (10, 122, false), (20, 122, false)])
        let segments = trail.segments(at: 0.122)
        XCTAssertEqual(segments.map(\.to.x), [10, 20])
        // Half of 244 ms is gone: 1 + 5 × 0.5 and 0.75 × 0.5².
        let half = try XCTUnwrap(segments.first)
        XCTAssertEqual(half.width, 3.5, accuracy: 0.001)
        XCTAssertEqual(half.opacity, 0.1875, accuracy: 0.001)
        let fresh = try XCTUnwrap(segments.last)
        XCTAssertEqual(fresh.width, 6, accuracy: 0.001)
        XCTAssertEqual(fresh.opacity, 0.75, accuracy: 0.001)
    }

    func testGoodTaigiTrail_aNewTouchIsNotJoinedToTheLast() {
        let trail = trail([(0, 0, true), (10, 10, false), (90, 20, true), (100, 30, false)])
        XCTAssertEqual(trail.segments(at: 0.03).map(\.from.x), [0, 90])
    }

    func testGoodTaigiTrail_dropsStepsTooSmallToSeeButKeepsATap() {
        var trail = trail([(0, 0, true), (1, 10, false), (1.4, 20, false)])
        XCTAssertEqual(trail.segments(at: 0.02).map(\.to.x), [1.4])
        trail.add(CGPoint(x: 1.4, y: 0), at: 0.03, startsStroke: true)
        trail.add(CGPoint(x: 9, y: 0), at: 0.04, startsStroke: false)
        XCTAssertEqual(trail.segments(at: 0.04).map(\.to.x), [1.4, 9])
    }

    func testGoodTaigiTrail_isGoneAfterItsLifetime() {
        var trail = trail([(0, 0, true), (10, 100, false)])
        trail.expire(at: 0.244)
        XCTAssertTrue(trail.segments(at: 0.244).isEmpty)
        XCTAssertFalse(trail.isEmpty)
        trail.expire(at: 0.345)
        XCTAssertTrue(trail.isEmpty)
    }

    func testGoodTaigiTrailView_removesEveryPieceOnCancelAndOnLeavingTheWindow() throws {
        try XCTSkipIf(UIAccessibility.isReduceMotionEnabled)
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 300, height: 200))
        let view = GoodTaigiTrailView()
        view.color = .blue
        window.addSubview(view)
        window.isHidden = false
        func pieces() -> Int {
            view.layer.sublayers?.count ?? 0
        }
        func stroke() {
            view.show(.changed([0, 20, 40].map { GoodTaigiTouch(startLocation: .zero, location: CGPoint(x: $0, y: 10), time: Date()) }))
            let deadline = Date(timeIntervalSinceNow: 2)
            while pieces() == 0, Date() < deadline {
                RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
            }
        }

        stroke()
        XCTAssertEqual(pieces(), 2)
        view.show(.cancelled)
        XCTAssertEqual(pieces(), 0)

        stroke()
        XCTAssertEqual(pieces(), 2)
        view.removeFromSuperview()
        XCTAssertEqual(pieces(), 0)
    }
}
