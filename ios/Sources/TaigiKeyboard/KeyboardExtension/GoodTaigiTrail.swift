import UIKit

/// The line a finger leaves on the GoodTaigi grid: each piece thins and fades out behind the finger, as on
/// the web version.
// CROSS-PLATFORM INVARIANT — mirrors android .../ime/text/keyboard/GoodTaigiTrail.kt.
struct GoodTaigiTrail {
    struct Segment: Equatable {
        let from: CGPoint
        let to: CGPoint
        let width: CGFloat
        let opacity: CGFloat
    }

    /// How long a piece stays, in seconds.
    static let lifetime = 0.244
    static let onLightKeys = CodableColor(hex: 0x1674DF)
    static let onDarkKeys = CodableColor(hex: 0x89DCFF)
    private static let minimumStep: CGFloat = 1.4

    private var points: [(location: CGPoint, time: Double, startsStroke: Bool)] = []

    var isEmpty: Bool {
        points.isEmpty
    }

    /// `startsStroke`: the finger landed here, so nothing joins this point to the one before.
    mutating func add(_ location: CGPoint, at time: Double, startsStroke: Bool) {
        if !startsStroke, let last = points.last?.location, hypot(location.x - last.x, location.y - last.y) < Self.minimumStep {
            return
        }
        points.append((location, time, startsStroke))
    }

    mutating func expire(at time: Double) {
        points.removeAll { time - $0.time >= Self.lifetime }
    }

    mutating func clear() {
        points.removeAll()
    }

    /// The pieces to draw, oldest first. A piece is as old as the end the finger left first.
    func segments(at time: Double) -> [Segment] {
        zip(points, points.dropFirst()).compactMap { from, to in
            guard !to.startsStroke else { return nil }
            let left = min(1, max(0, 1 - (time - from.time) / Self.lifetime))
            return Segment(from: from.location, to: to.location, width: 1 + 5 * left, opacity: 0.75 * left * left)
        }
    }
}

/// Draws the trail over the grid, and over the candidate bar above it. It takes no touch. One shape layer a
/// piece: the system renders them, so the extension keeps no bitmap the size of the keyboard.
final class GoodTaigiTrailView: UIView {
    /// Nil draws nothing.
    var color: UIColor? {
        didSet {
            if color == nil {
                clear()
            }
        }
    }

    private var trail = GoodTaigiTrail()
    private var isDown = false
    private var pieces: [CAShapeLayer] = []
    /// Runs only while there is something to draw: it holds this view.
    private var link: CADisplayLink?

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func show(_ event: GoodTaigiTouchTracker<ObjectIdentifier>.Event) {
        guard color != nil, !UIAccessibility.isReduceMotionEnabled else { return }
        switch event {
        case let .changed(samples):
            add(samples)
        case let .ended(samples):
            add(samples)
            isDown = false
        case .cancelled:
            clear()
        }
    }

    func clear() {
        isDown = false
        trail.clear()
        stop()
    }

    private func add(_ samples: [GoodTaigiTouch]) {
        let now = CACurrentMediaTime()
        for sample in samples {
            trail.add(sample.location, at: now, startsStroke: !isDown)
            isDown = true
        }
        guard link == nil, window != nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    private func stop() {
        link?.invalidate()
        link = nil
        pieces.forEach { $0.removeFromSuperlayer() }
        pieces.removeAll()
    }

    @objc private func tick() {
        let now = CACurrentMediaTime()
        trail.expire(at: now)
        if trail.isEmpty {
            stop()
        } else {
            draw(trail.segments(at: now))
        }
    }

    override func willMove(toWindow newWindow: UIWindow?) {
        super.willMove(toWindow: newWindow)
        if newWindow == nil {
            clear()
        }
    }

    private func draw(_ segments: [GoodTaigiTrail.Segment]) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        while pieces.count < segments.count {
            let piece = CAShapeLayer()
            piece.lineCap = .round
            layer.addSublayer(piece)
            pieces.append(piece)
        }
        for (index, piece) in pieces.enumerated() {
            guard segments.indices.contains(index) else {
                piece.path = nil
                continue
            }
            let segment = segments[index]
            let path = CGMutablePath()
            path.move(to: segment.from)
            path.addLine(to: segment.to)
            piece.path = path
            piece.lineWidth = segment.width
            piece.strokeColor = color?.withAlphaComponent(segment.opacity).cgColor
        }
        CATransaction.commit()
    }
}
