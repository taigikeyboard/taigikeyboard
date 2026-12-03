// Space-bar flick: a quick left or right flick on the space bar switches between English and the
// Taigi input mode used last. Pure value logic — no UIKit, no clock: the recogniser feeds it points
// and timestamps (`SpaceFlickController`).

import CoreGraphics
import Foundation

/// What a touch on the space bar is, and what a flick does.
///
/// Three gestures share the space bar. A tap types a space. A long press, then a drag, moves the
/// cursor (KeyboardKit). A flick is neither: the finger travels far sideways and lifts before the
/// long press can begin, so it is told from a tap by its travel and from the drag by its duration.
/// A flick to the left and one to the right do the same, so its direction is not kept.
enum SpaceFlick {
    /// Horizontal travel a flick needs, in points: about one letter key on a phone, so a tap that
    /// slides under the thumb stays a tap.
    static let minimumTravel: CGFloat = 40

    /// A finger still down after this long is no flick. Deliberately shorter than KeyboardKit's
    /// long-press delay, so a flick is over before the cursor drag can start. Source for that delay:
    /// 0.5 s in `GestureButtonDefaults` of the last open-source KeyboardKit (9.x). The app links
    /// 11.3.2, which ships as a binary; its delay was not checked.
    static let maximumDuration: TimeInterval = 0.3

    /// The horizontal travel must be at least this many times the vertical one.
    static let horizontalDominance: CGFloat = 2

    /// Whether a touch that went down at `start` and is at `end` `duration` seconds later is a
    /// flick; false for a tap, a slow drag, or a mostly vertical move. Only the two ends count, so
    /// a finger that comes back to where it started made none.
    static func isFlick(from start: CGPoint, to end: CGPoint, duration: TimeInterval) -> Bool {
        guard duration >= 0, duration <= maximumDuration else { return false }
        let horizontal = abs(end.x - start.x)
        let vertical = abs(end.y - start.y)
        return horizontal >= minimumTravel && horizontal >= vertical * horizontalDominance
    }

    /// The mode a flick switches to: English from any Taigi mode, and from English the Taigi mode
    /// used last (`SharedSettings.lastTaigiInputMode`).
    static func toggledMode(from current: InputMode, lastTaigi: InputMode) -> InputMode {
        guard current == .english else { return .english }
        return lastTaigi == .english ? .tl : lastTaigi
    }

    /// Whether a flick may start: not under a panel, and not while a syllable is being composed —
    /// a mode switch drops the pre-edit, and the toolbar's mode buttons are out of reach then too.
    static func isAllowed(isPanelOpen: Bool, isComposing: Bool) -> Bool {
        !isPanelOpen && !isComposing
    }
}

/// State machine of one touch on the space bar.
///
/// The touch is armed as soon as it has travelled a flick's distance in a flick's time: from then
/// on the space bar's own key release is held back (`ActionHandler.beginSpaceFlick()`). Whether it
/// was a flick is decided when the finger lifts.
struct SpaceFlickTracker: Equatable {
    enum Phase: Equatable {
        /// No touch on the space bar is tracked.
        case idle
        /// A touch went down on the space bar and may still be a tap or a long press.
        case pending
        /// The touch has moved like a flick; it is one if it lifts in time.
        case armed
    }

    private(set) var phase: Phase = .idle

    private var startPoint: CGPoint = .zero
    private var startTime: TimeInterval = 0

    /// A touch went down. Returns whether it is now tracked: on the space bar, with flicks allowed.
    @discardableResult
    mutating func begin(isOnSpaceBar: Bool, isAllowed: Bool, at point: CGPoint, time: TimeInterval) -> Bool {
        guard isOnSpaceBar, isAllowed else {
            phase = .idle
            return false
        }
        phase = .pending
        startPoint = point
        startTime = time
        return true
    }

    /// The tracked touch moved. Returns whether this move armed it.
    mutating func move(to point: CGPoint, time: TimeInterval) -> Bool {
        guard phase == .pending,
              SpaceFlick.isFlick(from: startPoint, to: point, duration: time - startTime)
        else { return false }
        phase = .armed
        return true
    }

    /// A second finger went down, or the system cancelled the touch: no flick.
    mutating func cancel() {
        phase = .idle
    }

    /// The tracked touch lifted at `point`. Returns whether it made a flick: false when it was a
    /// tap, a long press, or a move that came back or took too long.
    mutating func end(at point: CGPoint, time: TimeInterval) -> Bool {
        defer { phase = .idle }
        guard phase != .idle else { return false }
        return SpaceFlick.isFlick(from: startPoint, to: point, duration: time - startTime)
    }
}
