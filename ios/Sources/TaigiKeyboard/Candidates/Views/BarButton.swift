// Button for the candidate bar and the expanded candidates: SwiftUI draws it, a UIKit recogniser takes its touches.

import SwiftUI
import UIKit
import UIKit.UIGestureRecognizerSubclass

/// A button that also works in the top 16 pt of the keyboard.
///
/// On a device (seen on iOS 27.3, never on the simulator) UIKit's double-tap interaction on the
/// keyboard window holds back every gesture that starts there, so a SwiftUI `Button` never fires.
/// `BarTapRecognizer` does not wait for other gestures. A `UIControl` would fire too, but a
/// scroll view does not take a touch back from one, so a held finger could not scroll the candidates.
struct BarButton<Label: View>: View {
    /// How far the touch area reaches past the label on each side, to cover the gaps between buttons.
    var touchOutset: CGSize = .zero
    let action: () -> Void
    /// Runs instead of `action` once the finger has rested on the button.
    var onLongPress: (() -> Void)?
    /// Draws the button; the argument is whether it is pressed.
    @ViewBuilder let label: (Bool) -> Label

    @State private var isPressed = false

    var body: some View {
        label(isPressed)
            .overlay {
                BarTouchArea(action: action, onLongPress: onLongPress) { pressed in
                    withAnimation(.easeInOut(duration: 0.1)) {
                        isPressed = pressed
                    }
                }
                .padding(.horizontal, -touchOutset.width)
                .padding(.vertical, -touchOutset.height)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityAddTraits(.isButton)
            .accessibilityAction { action() }
    }
}

private struct BarTouchArea: UIViewRepresentable {
    let action: () -> Void
    let onLongPress: (() -> Void)?
    let onPressedChange: (Bool) -> Void

    func makeCoordinator() -> BarTapRecognizer {
        BarTapRecognizer(target: nil, action: nil)
    }

    func makeUIView(context: Context) -> UIView {
        let view = UIView()
        view.addGestureRecognizer(context.coordinator)
        return view
    }

    func updateUIView(_: UIView, context: Context) {
        context.coordinator.onTap = action
        context.coordinator.onLongPress = onLongPress
        context.coordinator.onPressedChange = onPressedChange
    }

    static func dismantleUIView(_: UIView, coordinator: BarTapRecognizer) {
        coordinator.onTap = nil
        coordinator.onLongPress = nil
        coordinator.onPressedChange = nil
    }
}

/// Follows the first finger on a bar button. Stays in `.possible` and reports the tap itself, like
/// `PassiveTouchRecognizer`, so no other gesture can delay it; only a scroll view that starts to
/// scroll stops it.
final class BarTapRecognizer: UIGestureRecognizer {
    static let longPressDuration: TimeInterval = 0.4
    /// How far past the touch area the finger may lift and still tap.
    static let releaseTolerance: CGFloat = 30

    var onTap: (() -> Void)?
    var onLongPress: (() -> Void)?
    var onPressedChange: ((Bool) -> Void)?

    private var trackedTouch: UITouch?
    private var longPressTimer: Timer?
    private var isPressed = false {
        didSet {
            if isPressed != oldValue {
                onPressedChange?(isPressed)
            }
        }
    }

    override init(target: Any?, action: Selector?) {
        super.init(target: target, action: action)
        cancelsTouchesInView = false
        delaysTouchesBegan = false
        delaysTouchesEnded = false
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
        guard trackedTouch == nil, let touch = touches.first else {
            touches.forEach { ignore($0, for: event) }
            return
        }
        touches.filter { $0 != touch }.forEach { ignore($0, for: event) }
        trackedTouch = touch
        isPressed = true
        if onLongPress != nil {
            longPressTimer = Timer.scheduledTimer(withTimeInterval: Self.longPressDuration, repeats: false) { [weak self] _ in
                self?.longPress()
            }
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with _: UIEvent) {
        guard let touch = trackedTouch, touches.contains(touch) else { return }
        isPressed = isOnButton(touch)
        if !isPressed {
            stopLongPressTimer()
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with _: UIEvent) {
        guard let touch = trackedTouch, touches.contains(touch) else { return }
        let isTap = isOnButton(touch)
        finish()
        if isTap {
            onTap?()
        }
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with _: UIEvent) {
        guard let touch = trackedTouch, touches.contains(touch) else { return }
        finish()
    }

    /// Also runs when a scroll view's pan stops this recogniser mid-touch.
    override func reset() {
        super.reset()
        clearTouch()
    }

    override func canPrevent(_: UIGestureRecognizer) -> Bool {
        false
    }

    override func canBePrevented(by recognizer: UIGestureRecognizer) -> Bool {
        (recognizer.view as? UIScrollView)?.panGestureRecognizer === recognizer
    }

    private func longPress() {
        guard trackedTouch != nil else { return }
        finish()
        onLongPress?()
    }

    private func finish() {
        clearTouch()
        state = .failed
    }

    private func clearTouch() {
        stopLongPressTimer()
        trackedTouch = nil
        isPressed = false
    }

    private func stopLongPressTimer() {
        longPressTimer?.invalidate()
        longPressTimer = nil
    }

    private func isOnButton(_ touch: UITouch) -> Bool {
        guard let view else { return false }
        return view.bounds.insetBy(dx: -Self.releaseTolerance, dy: -Self.releaseTolerance).contains(touch.location(in: view))
    }
}
