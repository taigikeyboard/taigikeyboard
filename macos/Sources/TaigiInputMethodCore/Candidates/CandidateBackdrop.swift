// The candidate window's background: vibrancy on Sequoia, glass on Tahoe, or the custom theme's fill.

import AppKit

/// Type-erased wrapper for the candidate window's background view, ported from
/// MacishType's `MacishBackdrop` (`references/MacishType/macos/MacishType/
/// MacishCandidateWindow/MacishBasePanel.swift:497-566`; MIT, © 2026 Luke
/// Chang). It encapsulates the version branch between `NSVisualEffectView`
/// (macOS 14+) and `NSGlassEffectView` (macOS 26+) so panels never see
/// `if #available`.
///
/// Corners are applied as a mask rather than a layer radius because the
/// horizontal window is asymmetric while paging arrows are shown: square-ish
/// on the candidate side, a half-height pill on the arrow side.
@MainActor
struct CandidateBackdrop {
    /// The view installed as the panel's `contentView`.
    let view: NSView
    /// Where the panel's own subviews go — the glass view requires content in
    /// a designated container rather than as direct subviews.
    let contentArea: NSView

    private let uniformCorners: (NSSize, CGFloat) -> Void
    private let asymmetricCorners: (NSSize, CGFloat, CGFloat) -> Void

    func applyUniformCorners(size: NSSize, radius: CGFloat) {
        uniformCorners(size, radius)
    }

    func applyAsymmetricCorners(size: NSSize, leftRadius: CGFloat, rightRadius: CGFloat) {
        asymmetricCorners(size, leftRadius, rightRadius)
    }

    /// Builds the backdrop for `style`, falling back to vibrancy for a
    /// `.tahoe` asked for below macOS 26 — `NSGlassEffectView` does not exist
    /// there to construct. Production never asks: the style comes from
    /// `CandidateWindowStyle.systemStyle`.
    ///
    /// `fill` is the custom theme's background (`0xRRGGBB`). Opaque by default,
    /// in place of the material: a theme names the window's color, and the
    /// material would let whatever is behind the window tint it. With
    /// `translucent` the native material stays and the color tints it instead
    /// — the glass's own `tintColor` on Tahoe, a wash over the vibrancy on
    /// Sequoia — at `translucentFillAlpha`, so the theme still reads while the
    /// desktop shows through. Nil keeps the native material untinted.
    static func make(style: CandidateWindowStyle, fill: UInt32? = nil, translucent: Bool = false) -> CandidateBackdrop {
        if let fill, !translucent {
            let solid = SolidBackgroundView(color: CandidateColors.color(fill))
            return CandidateBackdrop(
                view: solid,
                contentArea: solid,
                uniformCorners: { solid.applyAsymmetricCorners(size: $0, leftRadius: $1, rightRadius: $1) },
                asymmetricCorners: {
                    solid.applyAsymmetricCorners(size: $0, leftRadius: $1, rightRadius: $2)
                },
            )
        }
        let tint = fill.map { CandidateColors.color($0, alpha: translucentFillAlpha) }
        if style == .tahoe, #available(macOS 26, *) {
            let glass = GlassBackgroundView()
            glass.tintColor = tint
            return CandidateBackdrop(
                view: glass,
                contentArea: glass.container,
                uniformCorners: { glass.applyUniformCorners(size: $0, radius: $1) },
                asymmetricCorners: {
                    glass.applyAsymmetricCorners(size: $0, leftRadius: $1, rightRadius: $2)
                },
            )
        }
        let vibrancy = VibrancyBackgroundView()
        if let tint {
            // Under everything the panel adds later, over the material.
            let wash = NSView()
            wash.wantsLayer = true
            wash.layer?.backgroundColor = tint.cgColor
            wash.translatesAutoresizingMaskIntoConstraints = false
            vibrancy.addSubview(wash)
            NSLayoutConstraint.activate([
                wash.topAnchor.constraint(equalTo: vibrancy.topAnchor),
                wash.bottomAnchor.constraint(equalTo: vibrancy.bottomAnchor),
                wash.leadingAnchor.constraint(equalTo: vibrancy.leadingAnchor),
                wash.trailingAnchor.constraint(equalTo: vibrancy.trailingAnchor),
            ])
        }
        return CandidateBackdrop(
            view: vibrancy,
            contentArea: vibrancy,
            uniformCorners: { vibrancy.applyUniformCorners(size: $0, radius: $1) },
            asymmetricCorners: {
                vibrancy.applyAsymmetricCorners(size: $0, leftRadius: $1, rightRadius: $2)
            },
        )
    }
}

/// How much of a translucent theme's background color covers the material:
/// enough that the theme's text colors keep their contrast, little enough that
/// the material still shows. A visual constant, dogfood-tuned.
private let translucentFillAlpha: CGFloat = 0.6

/// A rounded-rectangle path whose left and right corner radii differ — the
/// pill-ended shape the horizontal window takes while its paging edge shows.
private func asymmetricCornerPath(
    size: NSSize,
    leftRadius: CGFloat,
    rightRadius: CGFloat,
) -> CGPath {
    let rect = CGRect(origin: .zero, size: size)
    // Each radius fits the height, and the two together fit the width: on a
    // frame narrower than its two corners (a tall thin column at a large
    // radius) the top and bottom edges would otherwise run backwards and the
    // arcs cross. Scaled down together, so their ratio — the pill end
    // against the paging edge — survives.
    var left = min(leftRadius, rect.height / 2)
    var right = min(rightRadius, rect.height / 2)
    if left + right > rect.width, left + right > 0 {
        let scale = rect.width / (left + right)
        left *= scale
        right *= scale
    }
    let path = CGMutablePath()
    path.move(to: CGPoint(x: left, y: rect.maxY))
    path.addLine(to: CGPoint(x: rect.maxX - right, y: rect.maxY))
    path.addArc(
        center: CGPoint(x: rect.maxX - right, y: rect.maxY - right),
        radius: right, startAngle: .pi / 2, endAngle: 0, clockwise: true,
    )
    path.addLine(to: CGPoint(x: rect.maxX, y: right))
    path.addArc(
        center: CGPoint(x: rect.maxX - right, y: right),
        radius: right, startAngle: 0, endAngle: -.pi / 2, clockwise: true,
    )
    path.addLine(to: CGPoint(x: left, y: 0))
    path.addArc(
        center: CGPoint(x: left, y: left),
        radius: left, startAngle: -.pi / 2, endAngle: -.pi, clockwise: true,
    )
    path.addLine(to: CGPoint(x: 0, y: rect.maxY - left))
    path.addArc(
        center: CGPoint(x: left, y: rect.maxY - left),
        radius: left, startAngle: .pi, endAngle: .pi / 2, clockwise: true,
    )
    path.closeSubpath()
    return path
}

/// The Sequoia backdrop: HUD vibrancy behind the window, corners cut with a
/// mask image so they can be asymmetric.
private final class VibrancyBackgroundView: NSVisualEffectView {
    private var cachedSize: NSSize = .zero
    private var cachedLeft: CGFloat = -1
    private var cachedRight: CGFloat = -1

    override init(frame: NSRect) {
        super.init(frame: frame)
        material = .hudWindow
        state = .active
        blendingMode = .behindWindow
        wantsLayer = true
        layer?.masksToBounds = true
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError()
    }

    func applyUniformCorners(size: NSSize, radius: CGFloat) {
        applyAsymmetricCorners(size: size, leftRadius: radius, rightRadius: radius)
    }

    func applyAsymmetricCorners(size: NSSize, leftRadius: CGFloat, rightRadius: CGFloat) {
        guard size.width > 0, size.height > 0 else { return }
        // Rebuilding the mask image is the expensive part, and resize events
        // repeat the same geometry — repaint only when it actually changed.
        if size == cachedSize, leftRadius == cachedLeft, rightRadius == cachedRight {
            return
        }
        cachedSize = size
        cachedLeft = leftRadius
        cachedRight = rightRadius
        let path = asymmetricCornerPath(size: size, leftRadius: leftRadius, rightRadius: rightRadius)
        maskImage = NSImage(size: size, flipped: false) { _ in
            NSBezierPath(cgPath: path).fill()
            return true
        }
    }
}

/// Fits `mask` to `size` with the asymmetric-corner path, in a transaction
/// with implicit actions off. A mask is a standalone `CAShapeLayer`, not a
/// view's backing layer, so Core Animation would otherwise animate its frame
/// and path over a quarter second — the mask trailing the window frame on
/// every show, page turn and expansion step.
private func setMaskWithoutAnimation(
    _ mask: CAShapeLayer,
    size: NSSize,
    leftRadius: CGFloat,
    rightRadius: CGFloat,
) {
    CATransaction.begin()
    CATransaction.setDisableActions(true)
    mask.frame = CGRect(origin: .zero, size: size)
    mask.path = asymmetricCornerPath(size: size, leftRadius: leftRadius, rightRadius: rightRadius)
    CATransaction.commit()
}

/// The custom theme's opaque backdrop: one color, corners cut with a shape-layer
/// mask so they can be asymmetric like the vibrancy view's.
private final class SolidBackgroundView: NSView {
    private let maskLayer = CAShapeLayer()

    init(color: NSColor) {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.backgroundColor = color.cgColor
        layer?.masksToBounds = true
        layer?.mask = maskLayer
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError()
    }

    func applyAsymmetricCorners(size: NSSize, leftRadius: CGFloat, rightRadius: CGFloat) {
        guard size.width > 0, size.height > 0 else { return }
        setMaskWithoutAnimation(maskLayer, size: size, leftRadius: leftRadius, rightRadius: rightRadius)
    }
}

/// The Tahoe backdrop: the macOS 26 glass material, corners via the view's own
/// radius when uniform and a shape-layer mask when asymmetric.
@available(macOS 26, *)
private final class GlassBackgroundView: NSGlassEffectView {
    fileprivate let container = NSView()
    private var maskLayer: CAShapeLayer?

    override init(frame: NSRect) {
        super.init(frame: frame)
        style = .regular
        contentView = container
        // PRIVATE API, inherited from upstream (`MacishBasePanel.swift:663-670`)
        // and kept deliberately: without it a small glass surface picks its own
        // light/dark scheme from what is behind it, flipping the text colour
        // against the window's appearance mid-typing. Guarded so a macOS build
        // that drops the selector degrades to that cosmetic flicker, not a
        // crash. Remove when a public equivalent appears.
        if responds(to: Selector(("_adaptiveAppearance"))) {
            setValue(1, forKey: "_adaptiveAppearance")
        }
        wantsLayer = true
        layer?.masksToBounds = true
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError()
    }

    func applyUniformCorners(size _: NSSize, radius: CGFloat) {
        layer?.mask = nil
        maskLayer = nil
        cornerRadius = radius
    }

    func applyAsymmetricCorners(size: NSSize, leftRadius: CGFloat, rightRadius: CGFloat) {
        guard size.width > 0, size.height > 0 else { return }
        cornerRadius = 0
        let shape = maskLayer ?? {
            let shape = CAShapeLayer()
            layer?.mask = shape
            maskLayer = shape
            return shape
        }()
        setMaskWithoutAnimation(shape, size: size, leftRadius: leftRadius, rightRadius: rightRadius)
    }
}
