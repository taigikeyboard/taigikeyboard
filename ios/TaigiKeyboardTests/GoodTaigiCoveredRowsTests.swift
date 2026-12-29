import SwiftUI
@testable import TaigiKeyboard
import UIKit
import XCTest

/// The GoodTaigi grid stands alone: the key rows it covers draw nothing.
@MainActor
final class GoodTaigiCoveredRowsTests: XCTestCase {
    private func layerCount(showsGoodTaigi: Bool) -> Int {
        let panel = KeyboardPreviewPanel(
            appearance: ThemeResolver.resolved(themeId: ThemeId.default, colorScheme: .light, userThemes: []),
            appliesThemeShadow: false,
            colorScheme: .light,
            showsGoodTaigi: showsGoodTaigi,
        )
        let host = UIHostingController(rootView: panel)
        let window = UIWindow(frame: CGRect(x: 0, y: 0, width: 372, height: 600))
        window.rootViewController = host
        window.isHidden = false
        defer { window.isHidden = true }
        RunLoop.main.run(until: Date().addingTimeInterval(1))
        host.view.layoutIfNeeded()
        return Self.count(host.view.layer)
    }

    private static func count(_ layer: CALayer) -> Int {
        1 + (layer.sublayers ?? []).map(count).reduce(0, +)
    }

    /// A transparent key still costs its views and layers: with the rows left under it, the grid drew more than the
    /// rows alone (439 layers to 341) and took 16 MB more of the extension's memory.
    func testGoodTaigiGrid_drawsNoRowsUnderneath() {
        let grid = layerCount(showsGoodTaigi: true)
        XCTAssertGreaterThan(grid, GoodTaigiKeys.count * 2, "the grid itself is drawn")
        XCTAssertLessThan(grid, layerCount(showsGoodTaigi: false))
    }
}
