import CoreGraphics
@testable import TaigiKeyboard
import XCTest

/// Pins the space-bar flick: which touches are a flick (`SpaceFlick.isFlick`), when a touch is
/// armed and what it ends as (`SpaceFlickTracker`), which mode a flick switches to
/// (`SpaceFlick.toggledMode`). How `SharedSettings` remembers the Taigi mode used last is in
/// `SharedSettingsTests`.
///
/// Touches start at x 100, y 20 on a space bar 44 pt high.
final class SpaceFlickTests: XCTestCase {
    private static let start = CGPoint(x: 100, y: 20)

    private static func point(dx: CGFloat, dy: CGFloat = 0) -> CGPoint {
        CGPoint(x: start.x + dx, y: start.y + dy)
    }

    /// A tracker whose touch went down on the space bar at time 0.
    private func trackerStartedOnSpaceBar() -> SpaceFlickTracker {
        var tracker = SpaceFlickTracker()
        tracker.begin(isOnSpaceBar: true, isAllowed: true, at: Self.start, time: 0)
        return tracker
    }

    // MARK: - Classifier

    func testSpaceFlick_quickMoveRight_isAFlick() {
        XCTAssertTrue(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: 60), duration: 0.12))
    }

    func testSpaceFlick_quickMoveLeft_isAFlick() {
        XCTAssertTrue(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: -60), duration: 0.12))
    }

    func testSpaceFlick_tap_isNoFlick() {
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.start, duration: 0.08))
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: 6, dy: 2), duration: 0.08))
    }

    func testSpaceFlick_shortSlide_isNoFlick() {
        let justShort = SpaceFlick.minimumTravel - 1
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: justShort), duration: 0.1))
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: -justShort), duration: 0.1))
    }

    func testSpaceFlick_exactlyTheMinimumTravel_isAFlick() {
        let travel = SpaceFlick.minimumTravel
        XCTAssertTrue(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: travel), duration: 0.1))
    }

    func testSpaceFlick_slowDrag_isNoFlick() {
        // The long press's cursor drag: far, but the finger stayed down too long.
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: 120), duration: 0.8))
        let justLate = SpaceFlick.maximumDuration + 0.01
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: 120), duration: justLate))
    }

    func testSpaceFlick_liftAtTheTimeLimit_isAFlick() {
        let limit = SpaceFlick.maximumDuration
        XCTAssertTrue(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: -80), duration: limit))
    }

    func testSpaceFlick_mostlyVerticalMove_isNoFlick() {
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: 45, dy: -60), duration: 0.1))
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: 45, dy: 30), duration: 0.1))
    }

    func testSpaceFlick_slightlySlantedMove_isAFlick() {
        XCTAssertTrue(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: 60, dy: -20), duration: 0.1))
    }

    func testSpaceFlick_negativeDuration_isNoFlick() {
        XCTAssertFalse(SpaceFlick.isFlick(from: Self.start, to: Self.point(dx: 60), duration: -0.1))
    }

    // MARK: - Tracker

    func testSpaceFlickTracker_touchOffTheSpaceBar_isNotTracked() {
        var tracker = SpaceFlickTracker()
        XCTAssertFalse(tracker.begin(isOnSpaceBar: false, isAllowed: true, at: Self.start, time: 0))
        XCTAssertEqual(tracker.phase, .idle)
        XCTAssertFalse(tracker.move(to: Self.point(dx: 80), time: 0.1))
        XCTAssertFalse(tracker.end(at: Self.point(dx: 80), time: 0.12))
    }

    func testSpaceFlickTracker_touchWhileNotAllowed_isNotTracked() {
        var tracker = SpaceFlickTracker()
        XCTAssertFalse(tracker.begin(isOnSpaceBar: true, isAllowed: false, at: Self.start, time: 0))
        XCTAssertFalse(tracker.end(at: Self.point(dx: 80), time: 0.12))
    }

    func testSpaceFlickTracker_tap_staysPendingAndEndsAsNoFlick() {
        var tracker = trackerStartedOnSpaceBar()
        XCTAssertEqual(tracker.phase, .pending)
        XCTAssertFalse(tracker.move(to: Self.point(dx: 4), time: 0.05))
        XCTAssertEqual(tracker.phase, .pending)
        XCTAssertFalse(tracker.end(at: Self.point(dx: 4), time: 0.09))
        XCTAssertEqual(tracker.phase, .idle)
    }

    func testSpaceFlickTracker_flick_armsOnceAndEndsAsAFlick() {
        var tracker = trackerStartedOnSpaceBar()
        XCTAssertFalse(tracker.move(to: Self.point(dx: -20), time: 0.04))
        XCTAssertTrue(tracker.move(to: Self.point(dx: -45), time: 0.08), "armed on crossing the travel")
        XCTAssertEqual(tracker.phase, .armed)
        XCTAssertFalse(tracker.move(to: Self.point(dx: -70), time: 0.1), "armed only once")
        XCTAssertTrue(tracker.end(at: Self.point(dx: -70), time: 0.12))
        XCTAssertEqual(tracker.phase, .idle)
    }

    func testSpaceFlickTracker_slowMove_neverArms() {
        var tracker = trackerStartedOnSpaceBar()
        XCTAssertFalse(tracker.move(to: Self.point(dx: 20), time: 0.3))
        XCTAssertFalse(tracker.move(to: Self.point(dx: 80), time: 0.7))
        XCTAssertEqual(tracker.phase, .pending)
        XCTAssertFalse(tracker.end(at: Self.point(dx: 80), time: 0.9))
    }

    func testSpaceFlickTracker_armedButHeld_endsAsNoFlick() {
        // Moved like a flick, then stayed down into the long press: the cursor drag's, not a flick.
        var tracker = trackerStartedOnSpaceBar()
        XCTAssertTrue(tracker.move(to: Self.point(dx: 50), time: 0.1))
        XCTAssertFalse(tracker.end(at: Self.point(dx: 90), time: 0.9))
    }

    func testSpaceFlickTracker_armedButCameBack_endsAsNoFlick() {
        var tracker = trackerStartedOnSpaceBar()
        XCTAssertTrue(tracker.move(to: Self.point(dx: 50), time: 0.1))
        XCTAssertFalse(tracker.end(at: Self.point(dx: 3), time: 0.2))
    }

    func testSpaceFlickTracker_liftWithoutAMove_canStillBeAFlick() {
        // The touch-up sample is the first one past the travel.
        var tracker = trackerStartedOnSpaceBar()
        XCTAssertTrue(tracker.end(at: Self.point(dx: 55), time: 0.1))
    }

    func testSpaceFlickTracker_cancel_endsAsNoFlick() {
        var tracker = trackerStartedOnSpaceBar()
        XCTAssertTrue(tracker.move(to: Self.point(dx: 50), time: 0.1))
        tracker.cancel()
        XCTAssertEqual(tracker.phase, .idle)
        XCTAssertFalse(tracker.end(at: Self.point(dx: 60), time: 0.12))
    }

    // MARK: - Target mode

    func testSpaceFlick_toggledMode_fromATaigiMode_isEnglish() {
        XCTAssertEqual(SpaceFlick.toggledMode(from: .tl, lastTaigi: .poj), .english)
        XCTAssertEqual(SpaceFlick.toggledMode(from: .poj, lastTaigi: .tl), .english)
        XCTAssertEqual(SpaceFlick.toggledMode(from: .tps, lastTaigi: .tl), .english)
    }

    func testSpaceFlick_toggledMode_fromEnglish_isTheLastTaigiMode() {
        XCTAssertEqual(SpaceFlick.toggledMode(from: .english, lastTaigi: .tl), .tl)
        XCTAssertEqual(SpaceFlick.toggledMode(from: .english, lastTaigi: .poj), .poj)
        XCTAssertEqual(SpaceFlick.toggledMode(from: .english, lastTaigi: .tps), .tps)
        XCTAssertEqual(SpaceFlick.toggledMode(from: .english, lastTaigi: .english), .tl, "never stuck in English")
    }

    func testSpaceFlick_isAllowed_onlyWithNoPanelAndNoComposition() {
        XCTAssertTrue(SpaceFlick.isAllowed(isPanelOpen: false, isComposing: false))
        XCTAssertFalse(SpaceFlick.isAllowed(isPanelOpen: true, isComposing: false))
        XCTAssertFalse(SpaceFlick.isAllowed(isPanelOpen: false, isComposing: true))
    }
}
