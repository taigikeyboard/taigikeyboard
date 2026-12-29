import ISEmojiView
import UIKit
import XCTest

/// Scrolling the emoji keyboard must not add memory with every emoji shown.
@MainActor
final class EmojiKeyboardMemoryTests: XCTestCase {
    /// CoreText keeps about 112 KB for each emoji it draws from one font: these 600 and more came to over 60 MB.
    func testEmojiKeyboard_scrolledThrough_freesTheEmojiOffScreen() throws {
        // The app has no `emoji.json`; only the keyboard extension does.
        let emojis = (0x1F300 ... 0x1F64F).compactMap(UnicodeScalar.init)
            .filter(\.properties.isEmojiPresentation)
            .map { Emoji(emojis: [String($0)]) }
        let settings = KeyboardSettings(bottomType: .categories)
        settings.customEmojis = [EmojiCategory(category: .smileysAndPeople, emojis: emojis)]
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 400, height: 260))
        let keyboard = EmojiView(keyboardSettings: settings)
        keyboard.frame = window.bounds
        window.addSubview(keyboard)
        window.isHidden = false
        defer { window.isHidden = true }
        for _ in 0 ..< 5 {
            keyboard.layoutIfNeeded()
            settle()
        }

        let grid = try XCTUnwrap(Self.collectionViews(in: keyboard).max { $0.contentSize.width < $1.contentSize.width })
        let lastOffset = grid.contentSize.width - grid.bounds.width
        XCTAssertGreaterThan(lastOffset, grid.bounds.width * 15, "the grid holds enough emoji to tell")
        let before = Self.footprintMegabytes()
        for offset in stride(from: 0, through: lastOffset, by: grid.bounds.width) {
            // Freed at every step, as the run loop does between frames.
            autoreleasepool {
                grid.contentOffset.x = offset
                grid.layoutIfNeeded()
                Self.draw(grid.layer)
                settle()
            }
        }
        let isDrawn = grid.visibleCells.first?.subviews.contains { $0.layer.contents != nil }
        XCTAssertEqual(isDrawn, true, "the emoji are drawn")
        XCTAssertLessThan(Self.footprintMegabytes() - before, 30)
    }

    private func settle() {
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
    }

    /// A test window is not on screen, so its layers draw only when told to.
    private static func draw(_ layer: CALayer) {
        layer.setNeedsDisplay()
        layer.displayIfNeeded()
        layer.sublayers?.forEach(draw)
    }

    private static func collectionViews(in view: UIView) -> [UICollectionView] {
        (view as? UICollectionView).map { [$0] } ?? view.subviews.flatMap(collectionViews)
    }

    /// The figure the system holds against the keyboard extension's memory cap.
    private static func footprintMegabytes() -> Double {
        var info = task_vm_info_data_t()
        var count = mach_msg_type_number_t(MemoryLayout<task_vm_info_data_t>.size / MemoryLayout<natural_t>.size)
        let result = withUnsafeMutablePointer(to: &info) { pointer in
            pointer.withMemoryRebound(to: integer_t.self, capacity: Int(count)) {
                task_info(mach_task_self_, task_flavor_t(TASK_VM_INFO), $0, &count)
            }
        }
        precondition(result == KERN_SUCCESS)
        return Double(info.phys_footprint) / 1_048_576
    }
}
