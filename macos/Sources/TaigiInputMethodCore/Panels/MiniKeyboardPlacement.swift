// Where the on-screen mini keyboard sits and how large it is, once the user has dragged or resized it.

import AppKit

/// CROSS-PLATFORM INVARIANT — mirrors desktop-core `MiniKeyboardPlacement`
/// (`keys/mini_keyboard_placement.rs`), which Windows and Linux ask; a twin
/// because AppKit's y runs up. The place is a share of the room the panel
/// leaves on screen, so it lands on screen on any display at any size.
struct MiniKeyboardPlacement: Equatable {
    /// The sizes the grip reaches, as multiples of the shipped size.
    static let scaleRange: ClosedRange<CGFloat> = 0.75 ... 2

    /// How far across the free room the panel sits, left to right and top to
    /// bottom, each 0…1. Nil until the user has moved it.
    var shares: CGPoint?
    var scale: CGFloat = 1

    /// The panel's frame on a screen whose visible frame is `area`: `base` is
    /// its size at scale 1, `bottomMargin` the room under it before the user
    /// has moved it.
    func frame(in area: NSRect, base: NSSize, bottomMargin: CGFloat) -> NSRect {
        let scale = min(scale, Self.largestScale(in: area.size, base: base))
        let size = NSSize(width: base.width * scale, height: base.height * scale)
        let free = NSSize(width: area.width - size.width, height: area.height - size.height)
        guard let shares else {
            return NSRect(
                x: area.minX + free.width / 2,
                y: area.minY + min(bottomMargin, free.height),
                width: size.width,
                height: size.height,
            )
        }
        return NSRect(
            x: area.minX + free.width * shares.x,
            y: area.minY + free.height * (1 - shares.y),
            width: size.width,
            height: size.height,
        )
    }

    /// The placement that puts the panel at `frame` in `area`.
    init(frame: NSRect, in area: NSRect, base: NSSize) {
        func share(_ offset: CGFloat, of free: CGFloat) -> CGFloat {
            free > 0 ? min(max(offset / free, 0), 1) : 0
        }
        shares = CGPoint(
            x: share(frame.minX - area.minX, of: area.width - frame.width),
            y: share(area.maxY - frame.maxY, of: area.height - frame.height),
        )
        scale = Self.clamped(frame.width / base.width)
    }

    init(shares: CGPoint? = nil, scale: CGFloat = 1) {
        self.shares = shares
        self.scale = Self.clamped(scale)
    }

    /// `start` dragged by `delta`, kept inside `area`.
    static func moved(_ start: NSRect, by delta: CGVector, in area: NSRect) -> NSRect {
        func within(_ value: CGFloat, _ low: CGFloat, _ room: CGFloat) -> CGFloat {
            min(max(value, low), low + max(room, 0))
        }
        return NSRect(
            x: within(start.minX + delta.dx, area.minX, area.width - start.width),
            y: within(start.minY + delta.dy, area.minY, area.height - start.height),
            width: start.width,
            height: start.height,
        )
    }

    /// `start` resized by dragging its bottom-right corner by `delta`, its
    /// shape kept. The top left stays until the panel reaches an edge of
    /// `area`; from there it grows away from that edge. The corner follows
    /// whichever axis the pointer pulled further.
    static func resized(_ start: NSRect, by delta: CGVector, in area: NSRect, base: NSSize) -> NSRect {
        let started = start.width / base.width
        let across = (start.width + delta.dx) / base.width
        let down = (start.height - delta.dy) / base.height
        let asked = abs(across - started) >= abs(down - started) ? across : down
        let scale = min(clamped(asked), largestScale(in: area.size, base: base))
        let size = NSSize(width: base.width * scale, height: base.height * scale)
        let resized = NSRect(x: start.minX, y: start.maxY - size.height, width: size.width, height: size.height)
        return moved(resized, by: .zero, in: area)
    }

    private static func clamped(_ scale: CGFloat) -> CGFloat {
        min(max(scale, scaleRange.lowerBound), scaleRange.upperBound)
    }

    private static func largestScale(in room: NSSize, base: NSSize) -> CGFloat {
        min(room.width / base.width, room.height / base.height)
    }
}
