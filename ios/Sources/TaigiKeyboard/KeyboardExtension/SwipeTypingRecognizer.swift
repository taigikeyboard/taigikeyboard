// Swipe typing, phase 0: a gesture recogniser that only watches. It never recognises, cancels or
// delays anything, so KeyboardKit's key gestures (tap, long-press callout, space drag) see every
// touch exactly as without it.

import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Receives the one touch a swipe may come from.
protocol SwipeTypingTouchObserver: AnyObject {
    /// The only finger on the keyboard went down.
    func swipeTouchBegan(_ touch: UITouch)
    /// It moved; `touches` are the coalesced samples in order.
    func swipeTouchMoved(_ touches: [UITouch])
    /// Another finger went down while it is still on the keyboard.
    func swipeTouchInterrupted()
    /// It lifted, or the system cancelled it.
    func swipeTouchFinished(_ touch: UITouch, cancelled: Bool)
}

/// Stays in `.possible` for the whole touch and fails when the last finger lifts.
/// API: `UIGestureRecognizer` subclassing (`UIGestureRecognizerSubclass`), `UIEvent.coalescedTouches(for:)`.
final class SwipeTypingRecognizer: UIGestureRecognizer {
    weak var observer: SwipeTypingTouchObserver?

    /// The first finger down while no other was; nil for every later finger of a multi-touch.
    private var trackedTouch: UITouch?

    override init(target: Any?, action: Selector?) {
        super.init(target: target, action: action)
        cancelsTouchesInView = false
        delaysTouchesBegan = false
        delaysTouchesEnded = false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        if trackedTouch == nil, touches.count == 1, Self.activeTouchCount(in: event) == 1, let touch = touches.first {
            trackedTouch = touch
            observer?.swipeTouchBegan(touch)
        } else if trackedTouch != nil {
            observer?.swipeTouchInterrupted()
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let touch = trackedTouch, touches.contains(touch) else { return }
        observer?.swipeTouchMoved(event.coalescedTouches(for: touch) ?? [touch])
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        finish(touches, with: event, cancelled: false)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        finish(touches, with: event, cancelled: true)
    }

    override func reset() {
        super.reset()
        trackedTouch = nil
    }

    // Never part of another recogniser's outcome, in either direction.

    override func canPrevent(_: UIGestureRecognizer) -> Bool {
        false
    }

    override func canBePrevented(by _: UIGestureRecognizer) -> Bool {
        false
    }

    private func finish(_ touches: Set<UITouch>, with event: UIEvent, cancelled: Bool) {
        if let touch = trackedTouch, touches.contains(touch) {
            trackedTouch = nil
            observer?.swipeTouchFinished(touch, cancelled: cancelled)
        }
        if Self.activeTouchCount(in: event) == 0 {
            state = .failed
        }
    }

    /// Fingers still on the keyboard, the ones of the current callback included while they begin
    /// or move, excluded once they end.
    private static func activeTouchCount(in event: UIEvent) -> Int {
        (event.allTouches ?? []).filter { $0.phase != .ended && $0.phase != .cancelled }.count
    }
}
