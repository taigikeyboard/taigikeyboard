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
        if points.count >= 100 {
            points.removeFirst()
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

    var effect = 0
    private var previous: CGPoint?
    private var until: CGFloat = 9
    private var count = 0
    private var bursts: [(layer: CALayer, expiry: Double)] = []

    private func burst(_ point: CGPoint, angle: CGFloat, now: Double) {
        if bursts.count >= 12 {
            bursts.removeFirst().layer.removeFromSuperlayer()
        }
        let group = CALayer()
        group.position = point
        layer.addSublayer(group)
        let duration = effect == 1 ? 0.41 : effect == 2 ? 0.46 : 0.38
        bursts.append((group, now + duration))
        let tint = [UIColor.systemPink, .systemOrange, .systemGreen][count % 3]
        count += 1
        let rays = effect == 3 ? 4 : 12
        for j in 0 ..< (rays + (effect == 1 ? 2 : 0)) {
            let piece = CAShapeLayer()
            let fruit = j >= rays
            let direction = fruit ? angle + (j == rays ? 0 : CGFloat.pi) : CGFloat(j) * 2 * .pi / CGFloat(rays)
            let path = UIBezierPath()
            if fruit {
                path.addArc(withCenter: .zero, radius: 10, startAngle: direction, endAngle: direction + .pi, clockwise: true)
                path.close()
                piece.fillColor = tint.cgColor
            } else {
                path.move(to: .zero)
                let length: CGFloat = effect == 1 ? 2 : 6
                path.addLine(to: CGPoint(x: cos(direction) * length, y: sin(direction) * length))
                piece.strokeColor = (effect == 3 ? UIColor.systemYellow : tint).cgColor
                piece.lineWidth = 1.8
            }
            piece.path = path.cgPath
            group.addSublayer(piece)
            let movement = CAKeyframeAnimation(keyPath: "position")
            movement.values = (0 ... 5).map { index -> NSValue in
                let t = CGFloat(index) / 5
                let dx: CGFloat = fruit ? -sin(direction) * 12 : effect == 3 ? 0 : cos(direction) * 22
                let dy: CGFloat = fruit ? cos(direction) * 12 : effect == 3 ? -16 : sin(direction) * 22
                return NSValue(cgPoint: CGPoint(x: dx * t, y: dy * t + (effect == 3 ? 0 : 22 * t * t)))
            }
            movement.duration = duration
            piece.add(movement, forKey: "move")
        }
        let fade = CABasicAnimation(keyPath: "opacity")
        fade.fromValue = 1
        fade.toValue = 0
        fade.duration = duration
        group.opacity = 0
        group.add(fade, forKey: "fade")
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
            if !isDown {
                until = 9
            }
            if effect != 0, isDown, let last = previous {
                let dx = sample.location.x - last.x
                let dy = sample.location.y - last.y
                let length = hypot(dx, dy)
                if length > 0 {
                    var budget = 12
                    while until <= length, budget > 0 {
                        burst(CGPoint(x: last.x + dx * until / length, y: last.y + dy * until / length), angle: atan2(dy, dx), now: now)
                        until += effect == 1 ? 58 : effect == 2 ? 42 : 23
                        budget -= 1
                    }
                    until = max(0, until - length)
                }
            }
            previous = sample.location
            trail.add(sample.location, at: now, startsStroke: !isDown)
            isDown = true
        }
        guard link == nil, window != nil else { return }
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    private func stop() {
        bursts.forEach { $0.layer.removeFromSuperlayer() }
        bursts.removeAll()
        link?.invalidate()
        link = nil
        pieces.forEach { $0.removeFromSuperlayer() }
        pieces.removeAll()
    }

    @objc private func tick() {
        let now = CACurrentMediaTime()
        trail.expire(at: now)
        bursts.removeAll { item in
            guard now >= item.expiry else { return false }
            item.layer.removeFromSuperlayer()
            return true
        }
        if trail.isEmpty, bursts.isEmpty {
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
            piece.strokeColor = (effect == 3 ? UIColor.systemPurple : color)?.withAlphaComponent(segment.opacity).cgColor
        }
        CATransaction.commit()
    }
}
