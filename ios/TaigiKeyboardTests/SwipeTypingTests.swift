import CoreGraphics
@testable import TaigiKeyboard
import XCTest

/// Pins swipe typing's capture logic (phase 0): when a touch becomes a swipe
/// (`SwipeTypingTracker`), which keys a path passes through, the collapsing of repeated keys,
/// which keys are swipeable and where swiping is allowed (`SwipeTypingKeys`), and the recording cap.
///
/// Keys in the fixtures are 40 pt wide: `a` at x 0–40, `s` at 40–80, `d` at 80–120, one row 0–50.
final class SwipeTypingTests: XCTestCase {
    private static let keyWidth: CGFloat = 40
    private static let frames: [String: CGRect] = [
        "a": CGRect(x: 0, y: 0, width: 40, height: 50),
        "s": CGRect(x: 40, y: 0, width: 40, height: 50),
        "d": CGRect(x: 80, y: 0, width: 40, height: 50),
    ]

    private static func point(_ x: CGFloat) -> CGPoint {
        CGPoint(x: x, y: 25)
    }

    /// A tracker whose touch went down in the middle of `a` at time 0.
    private func trackerStartedOnA() -> SwipeTypingTracker {
        var tracker = SwipeTypingTracker()
        tracker.begin(key: "a", isAllowed: true, at: Self.point(20), time: 0, startKeyWidth: Self.keyWidth)
        return tracker
    }

    // MARK: - Activation

    func testSwipeTypingTracker_touchOnALetterKey_isPendingNotYetASwipe() {
        var tracker = SwipeTypingTracker()
        let isTracked = tracker.begin(key: "a", isAllowed: true, at: Self.point(20), time: 0, startKeyWidth: Self.keyWidth)
        XCTAssertTrue(isTracked)
        XCTAssertEqual(tracker.phase, .pending)
        XCTAssertEqual(tracker.keys, ["a"])
    }

    func testSwipeTypingTracker_touchOffTheLetterKeys_isNotTracked() {
        var tracker = SwipeTypingTracker()
        // Space, Shift, a digit, the split gap: the caller resolves all of them to no key.
        XCTAssertFalse(tracker.begin(key: nil, isAllowed: true, at: Self.point(20), time: 0, startKeyWidth: 0))
        XCTAssertEqual(tracker.phase, .idle)
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(60), time: 0.05), .none)
        XCTAssertNil(tracker.end())
    }

    func testSwipeTypingTracker_swipingNotAllowed_isNotTracked() {
        var tracker = SwipeTypingTracker()
        XCTAssertFalse(tracker.begin(key: "a", isAllowed: false, at: Self.point(20), time: 0, startKeyWidth: Self.keyWidth))
        XCTAssertEqual(tracker.phase, .idle)
        XCTAssertNil(tracker.end())
    }

    func testSwipeTypingTracker_enteringASecondKeyInTime_becomesASwipe() {
        var tracker = trackerStartedOnA()
        XCTAssertEqual(tracker.move(key: "a", at: Self.point(35), time: 0.03), .none)
        XCTAssertEqual(tracker.phase, .pending)
        // 20 → 60 is 40 pt, past the 20 pt (half a key) the finger must travel.
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(60), time: 0.08), .becameSwipe)
        XCTAssertEqual(tracker.phase, .swiping)
        XCTAssertEqual(tracker.move(key: "d", at: Self.point(100), time: 0.2), .none)
        // Once a swipe, the long-press delay no longer applies.
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(60), time: 0.9), .none)
        XCTAssertEqual(tracker.end(), ["a", "s", "d", "s"])
        XCTAssertEqual(tracker.phase, .idle)
    }

    func testSwipeTypingTracker_liftedOnTheStartKey_isATap() {
        var tracker = trackerStartedOnA()
        XCTAssertEqual(tracker.move(key: "a", at: Self.point(25), time: 0.05), .none)
        XCTAssertNil(tracker.end(), "a tap is left to the keyboard")
        XCTAssertEqual(tracker.phase, .idle)
    }

    func testSwipeTypingTracker_rollingOverTheKeyEdge_staysATap() {
        // Down near the right edge of `a`, lifted just inside `s`: 6 pt of travel, under half a key.
        var tracker = SwipeTypingTracker()
        tracker.begin(key: "a", isAllowed: true, at: Self.point(37), time: 0, startKeyWidth: Self.keyWidth)
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(43), time: 0.05), .none)
        XCTAssertEqual(tracker.phase, .pending)
        XCTAssertNil(tracker.end())
    }

    func testSwipeTypingTracker_stillOnTheStartKeyAfterTheLongPressDelay_belongsToTheCallout() {
        var tracker = trackerStartedOnA()
        let late = SwipeTypingTracker.longPressDelay
        XCTAssertEqual(tracker.move(key: "a", at: Self.point(22), time: late), .cancelled)
        XCTAssertEqual(tracker.phase, .cancelled)
        // Sliding along the callout afterwards starts no swipe.
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(60), time: late + 0.1), .none)
        XCTAssertNil(tracker.end())
    }

    func testSwipeTypingTracker_leavingTheStartKeyOnlyAfterTheLongPressDelay_isNoSwipe() {
        var tracker = trackerStartedOnA()
        // No sample arrived in between (a finger held still sends none).
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(60), time: SwipeTypingTracker.longPressDelay + 0.01), .cancelled)
        XCTAssertNil(tracker.end())
    }

    func testSwipeTypingTracker_betweenKeys_waitsForTheNextLetterKey() {
        var tracker = trackerStartedOnA()
        // Over a gap or a non-letter key: still pending, nothing added.
        XCTAssertEqual(tracker.move(key: nil, at: Self.point(60), time: 0.05), .none)
        XCTAssertEqual(tracker.phase, .pending)
        XCTAssertEqual(tracker.move(key: "d", at: Self.point(100), time: 0.1), .becameSwipe)
        XCTAssertEqual(tracker.move(key: nil, at: Self.point(130), time: 0.15), .none)
        XCTAssertEqual(tracker.end(), ["a", "d"])
    }

    func testSwipeTypingTracker_secondFingerBeforeTheSwipe_cancels() {
        var tracker = trackerStartedOnA()
        XCTAssertFalse(tracker.cancel(), "no swipe was under way")
        XCTAssertEqual(tracker.phase, .cancelled)
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(60), time: 0.05), .none)
        XCTAssertNil(tracker.end())
    }

    func testSwipeTypingTracker_secondFingerDuringTheSwipe_cancelsAndTypesNothing() {
        var tracker = trackerStartedOnA()
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(60), time: 0.05), .becameSwipe)
        XCTAssertTrue(tracker.cancel(), "the start key's release is still to be swallowed")
        XCTAssertEqual(tracker.move(key: "d", at: Self.point(100), time: 0.1), .none)
        XCTAssertNil(tracker.end())
    }

    func testSwipeTypingTracker_cancelWithNoTouch_staysIdle() {
        var tracker = SwipeTypingTracker()
        XCTAssertFalse(tracker.cancel())
        XCTAssertEqual(tracker.phase, .idle)
    }

    func testSwipeTypingTracker_nextTouch_startsClean() {
        var tracker = trackerStartedOnA()
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(60), time: 0.05), .becameSwipe)
        XCTAssertEqual(tracker.end(), ["a", "s"])
        tracker.begin(key: "d", isAllowed: true, at: Self.point(100), time: 1, startKeyWidth: Self.keyWidth)
        XCTAssertEqual(tracker.phase, .pending)
        XCTAssertEqual(tracker.keys, ["d"])
        XCTAssertNil(tracker.end())
    }

    // MARK: - Repeated keys

    func testSwipeTypingTracker_stayingOnAKey_countsItOnce() {
        var tracker = trackerStartedOnA()
        XCTAssertEqual(tracker.move(key: "s", at: Self.point(50), time: 0.05), .becameSwipe)
        _ = tracker.move(key: "s", at: Self.point(60), time: 0.06)
        _ = tracker.move(key: "s", at: Self.point(70), time: 0.07)
        // Leaving the row and coming back to the same key adds nothing either.
        _ = tracker.move(key: nil, at: CGPoint(x: 70, y: 60), time: 0.08)
        _ = tracker.move(key: "s", at: Self.point(70), time: 0.09)
        _ = tracker.move(key: "a", at: Self.point(20), time: 0.12)
        XCTAssertEqual(tracker.end(), ["a", "s", "a"])
    }

    func testCollapsingConsecutiveDuplicates() {
        let collapse = SwipeTypingTracker.collapsingConsecutiveDuplicates
        XCTAssertEqual(collapse([]), [])
        XCTAssertEqual(collapse(["a"]), ["a"])
        XCTAssertEqual(collapse(["a", "a", "a"]), ["a"])
        XCTAssertEqual(collapse(["t", "t", "a", "a", "i", "i"]), ["t", "a", "i"])
        // Only neighbours collapse: a key the path returns to counts again.
        XCTAssertEqual(collapse(["a", "s", "a", "a", "s"]), ["a", "s", "a", "s"])
    }

    // MARK: - Keys

    func testSwipeTypingKeys_letter_onlyBasicLatinLetters() {
        XCTAssertEqual(SwipeTypingKeys.letter(forCharacter: "a"), "a")
        XCTAssertEqual(SwipeTypingKeys.letter(forCharacter: "z"), "z")
        XCTAssertEqual(SwipeTypingKeys.letter(forCharacter: "N"), "n", "a shifted key is the same key")
        for other in ["1", "-", ",", "?", "", "nn", "o͘", "á", "ㄅ", "ˋ", "，"] {
            XCTAssertNil(SwipeTypingKeys.letter(forCharacter: other), "'\(other)' is no swipe key")
        }
    }

    func testSwipeTypingKeys_keyAtPoint() {
        XCTAssertEqual(SwipeTypingKeys.key(at: Self.point(20), in: Self.frames), "a")
        XCTAssertEqual(SwipeTypingKeys.key(at: Self.point(79), in: Self.frames), "s")
        XCTAssertEqual(SwipeTypingKeys.key(at: Self.point(119), in: Self.frames), "d")
        // `CGRect.contains` takes the min edge, not the max edge: x 40 is `s`.
        XCTAssertEqual(SwipeTypingKeys.key(at: Self.point(40), in: Self.frames), "s")
        XCTAssertNil(SwipeTypingKeys.key(at: Self.point(120), in: Self.frames))
        XCTAssertNil(SwipeTypingKeys.key(at: CGPoint(x: 20, y: 51), in: Self.frames))
        XCTAssertNil(SwipeTypingKeys.key(at: Self.point(20), in: [:]))
    }

    func testSwipeTypingKeys_keyAtPoint_inASplitRow_theGapIsNoKey() {
        // Halves around a gap from x 80 to 160, as `SplitKeyboardLayout` lays a row out.
        let split: [String: CGRect] = [
            "a": CGRect(x: 0, y: 0, width: 40, height: 50),
            "s": CGRect(x: 40, y: 0, width: 40, height: 50),
            "d": CGRect(x: 160, y: 0, width: 40, height: 50),
        ]
        XCTAssertEqual(SwipeTypingKeys.key(at: Self.point(60), in: split), "s")
        XCTAssertNil(SwipeTypingKeys.key(at: Self.point(120), in: split))
        XCTAssertEqual(SwipeTypingKeys.key(at: Self.point(180), in: split), "d")
    }

    func testSwipeTypingKeys_isAllowed_onlyOnALatinLetterPage() {
        XCTAssertTrue(SwipeTypingKeys.isAllowed(inputMode: .tl, isAlphabeticPage: true, isPanelOpen: false))
        XCTAssertTrue(SwipeTypingKeys.isAllowed(inputMode: .poj, isAlphabeticPage: true, isPanelOpen: false))
        XCTAssertTrue(SwipeTypingKeys.isAllowed(inputMode: .english, isAlphabeticPage: true, isPanelOpen: false))
        XCTAssertFalse(SwipeTypingKeys.isAllowed(inputMode: .tps, isAlphabeticPage: true, isPanelOpen: false))
        XCTAssertFalse(SwipeTypingKeys.isAllowed(inputMode: .tl, isAlphabeticPage: false, isPanelOpen: false))
        XCTAssertFalse(SwipeTypingKeys.isAllowed(inputMode: .tl, isAlphabeticPage: true, isPanelOpen: true))
    }

    // MARK: - Recording

    func testSwipeTypingRecorder_appending_keepsTheNewest() {
        func recording(_ result: String) -> SwipeTypingRecording {
            SwipeTypingRecording(keys: [], points: [[0, 0, 0]], result: result)
        }
        var all: [SwipeTypingRecording] = []
        for result in ["a", "b", "c", "d"] {
            all = SwipeTypingRecorder.appending(recording(result), to: all, limit: 3)
        }
        XCTAssertEqual(all.map(\.result), ["b", "c", "d"])
        XCTAssertEqual(SwipeTypingRecorder.appending(recording("x"), to: all, limit: 0), [])
    }

    func testSwipeTypingRecording_roundTripsThroughJSON() throws {
        let recording = SwipeTypingRecording(
            keys: [SwipeTypingRecording.Key(key: "a", x: 0, y: 0, width: 40, height: 50)],
            points: [[20, 25, 0], [60, 25, 0.08]],
            result: "as",
        )
        let data = try JSONEncoder().encode([recording])
        XCTAssertEqual(try JSONDecoder().decode([SwipeTypingRecording].self, from: data), [recording])
    }
}
