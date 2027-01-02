// GoodTaigi touches: every finger on the grid, in order, with nothing dropped.
//
// SwiftUI's `DragGesture` follows one finger for the whole grid: a key pressed while another finger
// was still down, or while the main thread was busy with the previous key, never reached the grid.
// It also hides the coalesced samples, so a turn made during a stall was lost.

import SwiftUI
import UIKit
import UIKit.UIGestureRecognizerSubclass

/// One sample of a contact, in the grid's coordinates.
struct GoodTaigiTouch: Equatable {
    let startLocation: CGPoint
    let location: CGPoint
    let time: Date

    var translation: CGSize {
        CGSize(width: location.x - startLocation.x, height: location.y - startLocation.y)
    }
}

/// Turns the fingers on the grid into one contact after another: a new finger completes the key
/// under the previous one, as on the system keyboard. While that one chooses a candidate or drags
/// the caret (`keepsCurrent`), a new finger is ignored instead: a stray touch must not commit it.
struct GoodTaigiTouchTracker<ID: Equatable> {
    enum Event: Equatable {
        /// The contact began or moved; the samples since the last event, oldest first.
        case changed([GoodTaigiTouch])
        case ended([GoodTaigiTouch])
        case cancelled
    }

    typealias Sample = (location: CGPoint, time: Date)

    /// Samples closer than this say nothing about the path, whose length the decoder caps.
    private static var minimumStep: CGFloat {
        2
    }

    private var id: ID?
    private var latest = GoodTaigiTouch(startLocation: .zero, location: .zero, time: .distantPast)

    mutating func began(_ id: ID, _ sample: Sample, keepsCurrent: Bool = false) -> [Event] {
        if self.id != nil, keepsCurrent {
            return []
        }
        var events: [Event] = []
        if self.id != nil {
            events.append(.ended([touch(at: (latest.location, sample.time))]))
        }
        self.id = id
        latest = GoodTaigiTouch(startLocation: sample.location, location: sample.location, time: sample.time)
        events.append(.changed([latest]))
        return events
    }

    mutating func moved(_ id: ID, _ samples: [Sample]) -> Event? {
        guard id == self.id, !samples.isEmpty else { return nil }
        return .changed(record(samples))
    }

    mutating func ended(_ id: ID, _ samples: [Sample]) -> Event? {
        guard id == self.id, !samples.isEmpty else { return nil }
        defer { self.id = nil }
        return .ended(record(samples))
    }

    mutating func cancelled(_ id: ID) -> Event? {
        guard id == self.id else { return nil }
        self.id = nil
        return .cancelled
    }

    private func touch(at sample: Sample) -> GoodTaigiTouch {
        GoodTaigiTouch(startLocation: latest.startLocation, location: sample.location, time: sample.time)
    }

    /// The newest sample always counts: it carries the time and the landing.
    private mutating func record(_ samples: [Sample]) -> [GoodTaigiTouch] {
        var kept: [GoodTaigiTouch] = []
        for (index, sample) in samples.enumerated() {
            let from = latest.location
            let step = max(abs(sample.location.x - from.x), abs(sample.location.y - from.y))
            guard index == samples.count - 1 || (step >= Self.minimumStep && sample.time > latest.time) else { continue }
            latest = touch(at: sample)
            kept.append(latest)
        }
        return kept
    }
}

/// Covers the grid, reports its contacts and draws their trail.
struct GoodTaigiTouchSurface: UIViewRepresentable {
    /// Nil leaves no trail.
    let trailColor: Color?
    var trailEffect: Int = 0
    let keepsCurrent: () -> Bool
    let onEvent: (GoodTaigiTouchTracker<ObjectIdentifier>.Event) -> Void

    func makeCoordinator() -> GoodTaigiTouchRecognizer {
        GoodTaigiTouchRecognizer(target: nil, action: nil)
    }

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.isMultipleTouchEnabled = true
        view.backgroundColor = .clear
        view.addGestureRecognizer(context.coordinator)
        view.addSubview(context.coordinator.trail)
        return view
    }

    func updateUIView(_: UIView, context: Context) {
        context.coordinator.trail.effect = trailEffect
        context.coordinator.trail.color = trailColor.map { UIColor($0) }
        context.coordinator.keepsCurrent = keepsCurrent
        context.coordinator.onEvent = onEvent
    }

    static func dismantleUIView(_: UIView, coordinator: GoodTaigiTouchRecognizer) {
        coordinator.keepsCurrent = nil
        coordinator.onEvent = nil
        coordinator.trail.clear()
    }
}

/// Watches every finger on the grid. A recogniser and not the view's own `touchesBegan`: the
/// system's edge gestures hold touches near the screen edge back from views, not from recognisers.
/// Stays in `.possible` for the whole sequence, like `PassiveTouchRecognizer`.
final class GoodTaigiTouchRecognizer: UIGestureRecognizer {
    typealias Tracker = GoodTaigiTouchTracker<ObjectIdentifier>

    var keepsCurrent: (() -> Bool)?
    var onEvent: ((Tracker.Event) -> Void)?
    let trail = GoodTaigiTrailView()
    private var tracker = Tracker()

    override init(target: Any?, action: Selector?) {
        super.init(target: target, action: action)
        cancelsTouchesInView = false
        delaysTouchesBegan = false
        delaysTouchesEnded = false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with _: UIEvent) {
        for touch in touches.sorted(by: { ($0.timestamp, location($0).x) < ($1.timestamp, location($1).x) }) {
            tracker.began(ObjectIdentifier(touch), sample(touch), keepsCurrent: keepsCurrent?() ?? false).forEach(send)
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
        touches.forEach { send(tracker.moved(ObjectIdentifier($0), samples($0, event))) }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
        touches.forEach { send(tracker.ended(ObjectIdentifier($0), samples($0, event))) }
        failAfterLastFinger(event)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent) {
        touches.forEach { send(tracker.cancelled(ObjectIdentifier($0))) }
        failAfterLastFinger(event)
    }

    override func canPrevent(_: UIGestureRecognizer) -> Bool {
        false
    }

    override func canBePrevented(by _: UIGestureRecognizer) -> Bool {
        false
    }

    private func failAfterLastFinger(_ event: UIEvent) {
        if (event.touches(for: self) ?? []).allSatisfy({ $0.phase == .ended || $0.phase == .cancelled }) {
            state = .failed
        }
    }

    private func send(_ event: Tracker.Event?) {
        if let event {
            trail.show(event)
            onEvent?(event)
        }
    }

    private func samples(_ touch: UITouch, _ event: UIEvent) -> [Tracker.Sample] {
        // The coalesced list ends with the touch itself, but a release may come without one.
        let coalesced = event.coalescedTouches(for: touch) ?? []
        return coalesced.filter { $0.timestamp < touch.timestamp }.map(sample) + [sample(touch)]
    }

    private func location(_ touch: UITouch) -> CGPoint {
        touch.location(in: view)
    }

    /// Touch timestamps count from boot; the grid only compares them with each other.
    private func sample(_ touch: UITouch) -> Tracker.Sample {
        (location(touch), Date(timeIntervalSinceReferenceDate: touch.timestamp))
    }
}
