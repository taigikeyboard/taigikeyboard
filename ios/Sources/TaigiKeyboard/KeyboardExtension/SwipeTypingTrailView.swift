// Swipe typing, phase 0: the line that follows the finger. A `CAShapeLayer` in a view the
// controller owns, drawn outside SwiftUI so a moving finger never re-renders the keyboard.

import UIKit

/// Covers the keyboard, takes no touches, and shows the path of the current swipe.
final class SwipeTypingTrailView: UIView {
    private static let lineWidth: CGFloat = 6
    private static let lineOpacity: CGFloat = 0.45
    private static let fadeDuration: TimeInterval = 0.25

    private let path = UIBezierPath()
    private var hasPoints = false

    override class var layerClass: AnyClass {
        CAShapeLayer.self
    }

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
        isOpaque = false
        backgroundColor = .clear
        autoresizingMask = [.flexibleWidth, .flexibleHeight]
        guard let shape = layer as? CAShapeLayer else { return }
        shape.fillColor = nil
        shape.lineWidth = Self.lineWidth
        shape.lineCap = .round
        shape.lineJoin = .round
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Starts an empty trail in `color` (the theme's key-text colour).
    func begin(color: UIColor) {
        layer.removeAllAnimations()
        alpha = 1
        path.removeAllPoints()
        hasPoints = false
        guard let shape = layer as? CAShapeLayer else { return }
        shape.strokeColor = color.resolvedColor(with: traitCollection)
            .withAlphaComponent(Self.lineOpacity).cgColor
        shape.path = nil
    }

    /// Extends the trail to `point`, in this view's coordinates.
    func add(_ point: CGPoint) {
        if hasPoints {
            path.addLine(to: point)
        } else {
            path.move(to: point)
            hasPoints = true
        }
        (layer as? CAShapeLayer)?.path = path.cgPath
    }

    /// Fades the trail away after the finger lifts.
    func fadeOut() {
        guard hasPoints else { return }
        UIView.animate(withDuration: Self.fadeDuration, delay: 0, options: [.curveEaseOut]) {
            self.alpha = 0
        } completion: { [weak self] finished in
            // A new swipe that began meanwhile cancelled the fade and owns the path now.
            guard finished, let self else { return }
            path.removeAllPoints()
            hasPoints = false
            (layer as? CAShapeLayer)?.path = nil
        }
    }
}
