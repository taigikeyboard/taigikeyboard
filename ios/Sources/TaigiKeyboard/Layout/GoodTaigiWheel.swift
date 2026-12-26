import SwiftUI

/// Where the flick wheel goes: above the finger, following it.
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
