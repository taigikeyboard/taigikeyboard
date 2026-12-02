// Floating HUD panels follow the system's appearance, with no override of their own.

import AppKit
@testable import TaigiInputMethodCore
import XCTest

/// HIG, Dark Mode: "Avoid offering an app-specific appearance setting." A panel
/// whose `appearance` is nil resolves against the system's, Auto included.
@MainActor
final class HUDPanelAppearanceTests: XCTestCase {
    func testPanels_followTheSystemAppearance() {
        XCTAssertNil(ModeFlashPanel.makePanel(text: "台羅").appearance)
        XCTAssertNil(TelexGuidePanel.makePanel(language: .shared).appearance)
    }
}
