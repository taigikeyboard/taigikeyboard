// Keyboard geometry: re-lays out the keyboard and its hosting view whenever its
// size or the scene's interface orientation changes.
//
// UIKit's rotation transition callback is skipped on some foldable inner-screen rotations, so a
// check in every layout pass catches the size change instead; without it the keyboard kept a
// stale (~10 pt) height until the host app restarted.

import KeyboardKit
import UIKit

extension KeyboardViewController {
    /// What the keyboard was last laid out for: the view's size and the scene's orientation.
    struct KeyboardGeometry: Equatable {
        var size: CGSize
        var orientation: UIInterfaceOrientation?
    }

    var currentKeyboardGeometry: KeyboardGeometry {
        KeyboardGeometry(
            size: view.bounds.size,
            orientation: view.window?.windowScene?.effectiveGeometry.interfaceOrientation,
        )
    }

    /// Called from `viewDidLayoutSubviews` and on a size-class change. Acts only on a live
    /// controller with a hosting view, and only when the geometry changed. The layout pass it
    /// forces re-enters `viewDidLayoutSubviews`; `isRelayingOutKeyboard` stops that nested call,
    /// and the geometry is remembered after the pass, at the size it settled on, so the next pass
    /// finds nothing new. Returns whether it re-laid out.
    @discardableResult
    func relayoutKeyboardIfGeometryChanged() -> Bool {
        guard !isCleanedUp, let hostingView = children.first?.view else { return false }
        guard !isRelayingOutKeyboard else { return false }
        guard lastKeyboardGeometry != currentKeyboardGeometry else { return false }
        isRelayingOutKeyboard = true
        defer { isRelayingOutKeyboard = false }
        hostingView.invalidateIntrinsicContentSize()
        hostingView.setNeedsLayout()
        view.setNeedsLayout()
        view.layoutIfNeeded()
        hostingView.layoutIfNeeded()
        lastKeyboardGeometry = currentKeyboardGeometry
        return true
    }

    /// Size classes change on a rotation even when no transition is reported. The handler gets
    /// the controller as a parameter, so the registration holds no strong reference to it.
    func observeKeyboardGeometryTraits() {
        registerForTraitChanges([UITraitHorizontalSizeClass.self, UITraitVerticalSizeClass.self]) { (self: Self, _: UITraitCollection) in
            self.relayoutKeyboardIfGeometryChanged()
        }
    }
}
