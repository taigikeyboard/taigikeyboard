import KeyboardKit
import SwiftUI

// What the English and number pages of the GoodTaigi grid show of a touch, as on azooKey: the key held, a
// pentagon out of it towards the flick, and a cross of all its characters once it is held.
// azooKey: `UnifiedFlickSuggestView.swift`, `UnifiedGenericKeyView.swift` (`e5c31f1e`).

/// The touch in progress on an English or number page.
struct GoodTaigiFlick: Equatable {
    let key: Int
    /// The direction flicked, in the engine's slot order; 0 while the finger is on the key.
    let slot: Int
    /// The key's characters by slot.
    let labels: [String]
    /// Whether the held key shows all of its characters.
    var isExpanded = false
}

/// Where the Taigi page's flick wheel goes: above the finger, following it.
enum GoodTaigiWheel {
    /// The space between the finger and the wheel, in key heights.
    private static let gap: CGFloat = 0.55

    static func radius(_ cell: CGSize) -> CGFloat {
        min(cell.height * 1.3, cell.width * 1.18)
    }

    /// The center of the wheel for a finger at `touch`, inside the sides of the grid. A keyboard extension
    /// draws nothing above its own view, so over the top rows the wheel stops at `top`; Android's has a
    /// window of its own and goes on.
    static func center(touch: CGPoint, cell: CGSize, top: CGFloat) -> CGPoint {
        let radius = radius(cell)
        return CGPoint(
            x: min(5 * cell.width - radius, max(radius, touch.x)),
            y: max(top + radius, touch.y - cell.height * gap - radius),
        )
    }
}

/// One of the wheel's eight slices: `slot` 1 points east, then clockwise.
struct GoodTaigiWheelSector: Shape {
    let slot: Int

    func path(in rect: CGRect) -> Path {
        let middle = Double(slot - 1) * 45
        let center = CGPoint(x: rect.midX, y: rect.midY)
        var path = Path()
        path.move(to: center)
        path.addArc(center: center, radius: rect.width / 2, startAngle: .degrees(middle - 22.5), endAngle: .degrees(middle + 22.5), clockwise: false)
        path.closeSubpath()
        return path
    }
}

/// The eight lines between the slices.
struct GoodTaigiWheelSpokes: Shape {
    func path(in rect: CGRect) -> Path {
        let radius = rect.width / 2
        var path = Path()
        for i in 0 ..< 8 {
            let angle = (Double(i) + 0.5) * Double.pi / 4
            path.move(to: CGPoint(x: rect.midX, y: rect.midY))
            path.addLine(to: CGPoint(x: rect.midX + radius * CGFloat(cos(angle)), y: rect.midY + radius * CGFloat(sin(angle))))
        }
        return path
    }
}

/// Where the pentagon and the cross go. Android `GoodTaigiFlickBubble` draws the same shapes.
enum GoodTaigiFlickBubble {
    /// How long a key rests before its cross opens, in milliseconds.
    static let expandMs: Int32 = 400
    /// How long the last state stays after the release, in milliseconds, so that a quick flick is seen.
    static let lingerMs: UInt64 = 70

    private static let right = 1, down = 3, left = 5, up = 7

    /// The pentagon of a flick from `key`: one and a half keys long, its tip near the middle of the key.
    /// Kept inside `bounds`, or the bottom row's downward flick would open below the keyboard.
    static func pentagon(_ slot: Int, key: CGRect, gap: CGSize, bounds: CGRect) -> CGRect? {
        let long = CGSize(width: key.width * 1.5, height: key.height * 1.2)
        let tall = CGSize(width: key.width * 1.2, height: key.height * 1.5)
        let rect: CGRect? = switch slot {
        case right: CGRect(origin: CGPoint(x: key.midX + gap.width, y: key.midY - long.height / 2), size: long)
        case down: CGRect(origin: CGPoint(x: key.midX - tall.width / 2, y: key.midY + gap.height), size: tall)
        case left: CGRect(origin: CGPoint(x: key.midX - gap.width - long.width, y: key.midY - long.height / 2), size: long)
        case up: CGRect(origin: CGPoint(x: key.midX - tall.width / 2, y: key.midY - gap.height - tall.height), size: tall)
        default: nil
        }
        return rect.map { $0.offsetBy(dx: shift($0.minX, $0.maxX, bounds.minX, bounds.maxX), dy: shift($0.minY, $0.maxY, bounds.minY, bounds.maxY)) }
    }

    /// The corners of the pentagon in `rect`, its tip first.
    static func corners(_ slot: Int, in rect: CGRect) -> [CGPoint] {
        let third = CGSize(width: rect.width / 3, height: rect.height / 3)
        return switch slot {
        case right: [CGPoint(x: rect.minX, y: rect.midY), CGPoint(x: rect.minX + third.width, y: rect.minY), CGPoint(x: rect.maxX, y: rect.minY),
                     CGPoint(x: rect.maxX, y: rect.maxY), CGPoint(x: rect.minX + third.width, y: rect.maxY)]
        case down: [CGPoint(x: rect.midX, y: rect.minY), CGPoint(x: rect.maxX, y: rect.minY + third.height), CGPoint(x: rect.maxX, y: rect.maxY),
                    CGPoint(x: rect.minX, y: rect.maxY), CGPoint(x: rect.minX, y: rect.minY + third.height)]
        case left: [CGPoint(x: rect.maxX, y: rect.midY), CGPoint(x: rect.maxX - third.width, y: rect.maxY), CGPoint(x: rect.minX, y: rect.maxY),
                    CGPoint(x: rect.minX, y: rect.minY), CGPoint(x: rect.maxX - third.width, y: rect.minY)]
        case up: [CGPoint(x: rect.midX, y: rect.maxY), CGPoint(x: rect.minX, y: rect.maxY - third.height), CGPoint(x: rect.minX, y: rect.minY),
                  CGPoint(x: rect.maxX, y: rect.minY), CGPoint(x: rect.maxX, y: rect.maxY - third.height)]
        default: []
        }
    }

    /// The center of the pentagon's character: towards the end away from the tip.
    static func labelCenter(_ slot: Int, in rect: CGRect) -> CGPoint {
        switch slot {
        case right: CGPoint(x: rect.maxX - rect.width * 0.4, y: rect.midY)
        case down: CGPoint(x: rect.midX, y: rect.maxY - rect.height * 0.4)
        case left: CGPoint(x: rect.minX + rect.width * 0.4, y: rect.midY)
        case up: CGPoint(x: rect.midX, y: rect.minY + rect.height * 0.4)
        default: CGPoint(x: rect.midX, y: rect.midY)
        }
    }

    /// The cells of a held key's cross by slot: the key's own `cell`, and one next to it for each direction
    /// with a character. The cross moves as a whole to stay inside `bounds`.
    static func cross(_ labels: [String], cell: CGRect, bounds: CGRect) -> [Int: CGRect] {
        guard labels.count == 9 else { return [:] }
        var cells = [0: cell]
        for (slot, dx, dy) in [(right, 1.0, 0.0), (down, 0.0, 1.0), (left, -1.0, 0.0), (up, 0.0, -1.0)] where !labels[slot].isEmpty {
            cells[slot] = cell.offsetBy(dx: dx * cell.width, dy: dy * cell.height)
        }
        let all = cells.values.reduce(cell) { $0.union($1) }
        let dx = shift(all.minX, all.maxX, bounds.minX, bounds.maxX)
        let dy = shift(all.minY, all.maxY, bounds.minY, bounds.maxY)
        return cells.mapValues { $0.offsetBy(dx: dx, dy: dy) }
    }

    /// How far to move `low ..< high` to lie inside the limits.
    private static func shift(_ low: CGFloat, _ high: CGFloat, _ lowest: CGFloat, _ highest: CGFloat) -> CGFloat {
        low < lowest ? lowest - low : min(0, highest - high)
    }
}

/// Draws the pentagon or the cross of `flick`, in the grid's coordinates.
struct GoodTaigiFlickBubbleView: View {
    let flick: GoodTaigiFlick
    let cell: CGRect
    /// The space around a key inside its cell.
    let margin: CGSize
    let bounds: CGRect
    let callout: KeyboardCalloutStyle?
    let highlight: (fill: Color, text: Color)
    let fontType: FontType

    var body: some View {
        let key = cell.insetBy(dx: margin.width, dy: margin.height)
        let gap = CGSize(width: 2 * margin.width, height: 2 * margin.height)
        ZStack(alignment: .topLeading) {
            if flick.isExpanded {
                let cells = GoodTaigiFlickBubble.cross(flick.labels, cell: cell, bounds: bounds)
                ForEach(cells.keys.sorted(), id: \.self) { slot in
                    if let rect = cells[slot] {
                        RoundedRectangle(cornerRadius: 5)
                            .fill(slot == 0 ? highlight.fill : panel)
                            .frame(width: rect.width, height: rect.height)
                            .position(x: rect.midX, y: rect.midY)
                        label(slot, key, color: slot == 0 ? highlight.text : text)
                            .position(x: rect.midX, y: rect.midY)
                    }
                }
            } else if flick.labels.indices.contains(flick.slot), !flick.labels[flick.slot].isEmpty,
                      let rect = GoodTaigiFlickBubble.pentagon(flick.slot, key: key, gap: gap, bounds: bounds)
            {
                RoundedPolygon(corners: GoodTaigiFlickBubble.corners(flick.slot, in: rect)).fill(panel)
                label(flick.slot, key, color: text).position(GoodTaigiFlickBubble.labelCenter(flick.slot, in: rect))
            }
        }
        .compositingGroup()
        .shadow(color: callout?.shadowColor ?? .black.opacity(0.35), radius: 3)
        .allowsHitTesting(false)
    }

    /// The key popup's colors, else azooKey's: opaque, or the keys below would show through the character.
    private var panel: Color {
        callout?.backgroundColor ?? Color(uiColor: UIColor { $0.userInterfaceStyle == .dark ? .systemGray4 : .white })
    }

    private var text: Color {
        callout?.foregroundColor ?? .primary
    }

    private func label(_ slot: Int, _ key: CGRect, color: Color) -> some View {
        Text(flick.labels[slot]).font(KeyboardFonts.font(for: fontType, size: min(34, key.height * 0.56)))
            .lineLimit(1).minimumScaleFactor(0.5).foregroundStyle(color)
            .frame(width: key.width, height: key.height)
    }
}

private struct RoundedPolygon: Shape {
    let corners: [CGPoint]

    func path(in _: CGRect) -> Path {
        var path = Path()
        guard let first = corners.first, let last = corners.last else { return path }
        // From the middle of an edge, so that every corner is rounded.
        path.move(to: CGPoint(x: (first.x + last.x) / 2, y: (first.y + last.y) / 2))
        for (corner, next) in zip(corners, corners.dropFirst() + [first]) {
            path.addArc(tangent1End: corner, tangent2End: next, radius: 5)
        }
        path.closeSubpath()
        return path
    }
}
