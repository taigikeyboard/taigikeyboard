// Space-bar flick: what the SwiftUI keyboard tells the UIKit touch watcher (`SpaceFlickController`)
// — where the space bar is, and whether a panel covers the keys. A plain reference object, not
// SwiftUI state: writing it never re-renders the keyboard.

import SwiftUI
import UIKit

/// Shared between `TaigiKeyboardView` (writes) and `SpaceFlickController` (reads). The view holds
/// this object, never the controller (`docs/contributing/ios-guidelines.md` § Keyboard-extension memory).
final class SpaceFlickSurface {
    /// Coordinate space the frames are in: the bounds of `anchorView`.
    static let coordinateSpaceName = "spaceFlickSurface"

    /// Touch area of the space bar, wherever it is on screen (one-handed docking included); empty
    /// on a page without one.
    var spaceBarFrames: [CGRect] = []

    /// A toolbar panel, the expanded candidate grid or the GoodTaigi grid covers the keys: no flick starts.
    var isPanelOpen = false

    /// A view that fills the area the frames are measured in, so a touch converts into the same
    /// coordinates (`UITouch.location(in:)`) whatever SwiftUI's hosting view does with safe areas.
    weak var anchorView: UIView?
}

/// The space bar's frame in `SpaceFlickSurface.coordinateSpaceName`; a list, should a layout ever
/// show more than one (pattern: `LayoutKeyGrid.KeyFrames`).
struct SpaceBarFrames: PreferenceKey {
    static let defaultValue: [CGRect] = []

    static func reduce(value: inout [CGRect], nextValue: () -> [CGRect]) {
        value.append(contentsOf: nextValue())
    }
}

/// Publishes the space bar's frame. Any other key, or the setting off, adds nothing.
struct SpaceBarFrameReporter: ViewModifier {
    let isSpaceBar: Bool

    func body(content: Content) -> some View {
        if isSpaceBar {
            content.background(GeometryReader { proxy in
                Color.clear.preference(
                    key: SpaceBarFrames.self,
                    value: [proxy.frame(in: .named(SpaceFlickSurface.coordinateSpaceName))],
                )
            })
        } else {
            content
        }
    }
}

/// Applied to the key area: defines the coordinate space, mounts the anchor view and copies the
/// space bar's frame and the panel state into the surface. A nil surface (the setting off, or a
/// preview) records nothing.
struct SpaceFlickSurfaceHost: ViewModifier {
    let surface: SpaceFlickSurface?
    let isPanelOpen: Bool

    func body(content: Content) -> some View {
        content
            .background(SpaceFlickAnchor(surface: surface, isPanelOpen: isPanelOpen))
            .coordinateSpace(name: SpaceFlickSurface.coordinateSpaceName)
            .onPreferenceChange(SpaceBarFrames.self) { [surface] frames in
                surface?.spaceBarFrames = frames
            }
    }
}

/// An empty, non-interactive UIKit view the size of the key area. Every update writes the surface
/// afresh, so a panel state that changed while the surface was nil (the setting off) is never stale.
private struct SpaceFlickAnchor: UIViewRepresentable {
    let surface: SpaceFlickSurface?
    let isPanelOpen: Bool

    func makeUIView(context _: Context) -> UIView {
        let view = UIView()
        view.isUserInteractionEnabled = false
        view.backgroundColor = .clear
        return view
    }

    func updateUIView(_ uiView: UIView, context _: Context) {
        surface?.anchorView = uiView
        surface?.isPanelOpen = isPanelOpen
    }
}
