// Space-bar flick: watches the touches on the space bar and reports a quick left or right flick.
//
// Flow: `PassiveTouchRecognizer` (touches; it only watches, so KeyboardKit's tap, long press and
// cursor drag see every touch as before) → `SpaceFlickTracker` (tap, drag or flick?) → once the
// touch has moved like a flick, `ActionHandler.beginSpaceFlick()` holds the space bar's own key
// release back → on touch-up `ActionHandler.endSpaceFlick(isFlick:)` drops that release (a flick)
// or types it after all (no flick), and a flick switches the input mode through the controller.

import UIKit
import UIKit.UIGestureRecognizerSubclass

/// Owns the recogniser for one `KeyboardViewController`, which owns this object and is held weakly
/// here, like its `actionHandler`.
final class SpaceFlickController {
    private weak var controller: KeyboardViewController?
    private let surface: SpaceFlickSurface
    private let recognizer = PassiveTouchRecognizer(target: nil, action: nil)

    private var tracker = SpaceFlickTracker()
    /// `ActionHandler.beginSpaceFlick()` was called and its end is still owed.
    private var isFlickOpen = false

    init(controller: KeyboardViewController) {
        self.controller = controller
        surface = controller.spaceFlickSurface
        recognizer.flickController = self
    }

    /// Starts watching touches on `view` (the controller's root view).
    func install(in view: UIView) {
        view.addGestureRecognizer(recognizer)
    }

    /// Stops watching; a touch under way is no flick and types nothing by itself.
    func uninstall() {
        recognizer.view?.removeGestureRecognizer(recognizer)
        tracker.cancel()
        isFlickOpen = false
        controller?.actionHandler?.cancelSpaceFlick()
    }

    // MARK: - Touches (from the recogniser)

    /// The only finger on the keyboard went down.
    fileprivate func touchBegan(_ touch: UITouch) {
        let handler = controller?.actionHandler
        // A release still owed to the previous flick can no longer be told from this touch's own.
        handler?.clearPendingSpaceFlickRelease()
        if isFlickOpen {
            isFlickOpen = false
            handler?.cancelSpaceFlick()
        }
        guard let anchor = surface.anchorView, anchor.window != nil else {
            tracker.cancel()
            return
        }
        let point = touch.location(in: anchor)
        let isOnSpaceBar = surface.spaceBarFrames.contains { $0.contains(point) }
        tracker.begin(
            isOnSpaceBar: isOnSpaceBar,
            // The composing read behind `isSpaceFlickAllowedNow` is skipped for a touch off the space bar.
            isAllowed: isOnSpaceBar && (controller?.isSpaceFlickAllowedNow ?? false),
            at: point,
            time: touch.timestamp,
        )
    }

    /// It moved; `touches` are the coalesced samples in order.
    fileprivate func touchMoved(_ touches: [UITouch]) {
        guard tracker.phase == .pending, let anchor = surface.anchorView else { return }
        for touch in touches {
            let didArm = tracker.move(to: touch.location(in: anchor), time: touch.timestamp)
            if didArm {
                openFlick()
            }
        }
    }

    /// Another finger went down while it is still on the keyboard.
    fileprivate func touchInterrupted() {
        // A second finger: no flick. The first finger is still down, so its release is yet to come
        // and types its space as always.
        tracker.cancel()
        closeFlick(isFlick: false)
    }

    /// It lifted, or the system cancelled it.
    fileprivate func touchFinished(_ touch: UITouch, cancelled: Bool) {
        var isFlick = false
        if !cancelled, let anchor = surface.anchorView {
            isFlick = tracker.end(at: touch.location(in: anchor), time: touch.timestamp)
        } else {
            tracker.cancel()
        }
        if isFlick, !isFlickOpen {
            // The last sample alone made it a flick: the release may still be on its way.
            openFlick()
        }
        closeFlick(isFlick: isFlick)
        if isFlick {
            controller?.switchInputModeForSpaceFlick()
        }
    }

    // MARK: - Private

    /// The touch has moved like a flick: from now on the space bar's release is held back.
    private func openFlick() {
        guard !isFlickOpen, let handler = controller?.actionHandler else { return }
        handler.beginSpaceFlick()
        isFlickOpen = true
    }

    private func closeFlick(isFlick: Bool) {
        guard isFlickOpen else { return }
        isFlickOpen = false
        controller?.actionHandler?.endSpaceFlick(isFlick: isFlick)
    }
}

/// A gesture recogniser that only watches. It never recognises, cancels or delays anything, so
/// KeyboardKit's key gestures (tap, long-press callout, space drag) see every touch exactly as
/// without it. Stays in `.possible` for the whole touch and fails when the last finger lifts; it
/// follows one touch, the first finger down while no other was.
/// API: `UIGestureRecognizer` subclassing (`UIGestureRecognizerSubclass`), `UIEvent.coalescedTouches(for:)`.
private final class PassiveTouchRecognizer: UIGestureRecognizer {
    weak var flickController: SpaceFlickController?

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
            flickController?.touchBegan(touch)
        } else if trackedTouch != nil {
            flickController?.touchInterrupted()
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        guard let touch = trackedTouch, touches.contains(touch) else { return }
        flickController?.touchMoved(event.coalescedTouches(for: touch) ?? [touch])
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
            flickController?.touchFinished(touch, cancelled: cancelled)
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
