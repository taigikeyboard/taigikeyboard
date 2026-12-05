// Swipe typing, phase 0: what the SwiftUI keyboard tells the UIKit swipe recogniser — where the
// letter keys are, and whether a panel covers them. A plain reference object, not SwiftUI state:
// writing it never re-renders the keyboard.

import SwiftUI
import UIKit

/// Shared between `TaigiKeyboardView` (writes) and `SwipeTypingController` (reads). The view holds
/// this object, never the controller (`docs/contributing/ios-guidelines.md` § Keyboard-extension memory).
final class SwipeTypingSurface {
    /// Coordinate space the key frames are in: the bounds of `anchorView`.
    static let coordinateSpaceName = "swipeTypingSurface"

    /// Touch area of every letter key by its letter. Covers whatever is on screen — split halves
    /// (the gap is no key) and one-handed docking included; empty off the letter page.
    var keyFrames: [String: CGRect] = [:]

    /// A toolbar panel or the expanded candidate grid is open: no swipe starts.
    var isPanelOpen = false

    /// A view that fills the area `keyFrames` are measured in, so a touch converts into the same
    /// coordinates (`UITouch.location(in:)`) whatever SwiftUI's hosting view does with safe areas.
    weak var anchorView: UIView?
}

/// Each letter key's frame in `SwipeTypingSurface.coordinateSpaceName` (pattern: `LayoutKeyGrid.KeyFrames`).
struct SwipeTypingKeyFrames: PreferenceKey {
    static let defaultValue: [String: CGRect] = [:]

    static func reduce(value: inout [String: CGRect], nextValue: () -> [String: CGRect]) {
        value.merge(nextValue()) { $1 }
    }
}

/// Publishes one key's frame; `letter` nil (swipe typing off, or not a letter key) adds nothing.
struct SwipeTypingKeyFrameReporter: ViewModifier {
    let letter: String?

    func body(content: Content) -> some View {
        if let letter {
            content.background(GeometryReader { proxy in
                Color.clear.preference(
                    key: SwipeTypingKeyFrames.self,
                    value: [letter: proxy.frame(in: .named(SwipeTypingSurface.coordinateSpaceName))],
                )
            })
        } else {
            content
        }
    }
}

/// Applied to the key area: defines the coordinate space, mounts the anchor view and copies the
/// key frames and the panel state into the surface.
struct SwipeTypingSurfaceHost: ViewModifier {
    let surface: SwipeTypingSurface?
    let isPanelOpen: Bool

    func body(content: Content) -> some View {
        content
            .background(SwipeTypingAnchor(surface: surface))
            .coordinateSpace(name: SwipeTypingSurface.coordinateSpaceName)
            .onPreferenceChange(SwipeTypingKeyFrames.self) { [surface] frames in
                surface?.keyFrames = frames
            }
            .onChange(of: isPanelOpen, initial: true) { _, isOpen in
                surface?.isPanelOpen = isOpen
            }
    }
}

/// An empty, non-interactive UIKit view the size of the key area.
private struct SwipeTypingAnchor: UIViewRepresentable {
    let surface: SwipeTypingSurface?

    func makeUIView(context _: Context) -> UIView {
        let view = UIView()
        view.isUserInteractionEnabled = false
        view.backgroundColor = .clear
        return view
    }

    func updateUIView(_ uiView: UIView, context _: Context) {
        surface?.anchorView = uiView
    }
}
