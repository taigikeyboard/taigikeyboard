// Hiding the candidate window: unseen with the key, ordered out after it.

import AppKit
@testable import TaigiInputMethodCore
import XCTest

/// `orderOut` waits for the window server, so a hide leaves it for after the
/// key that caused it. What these pin: the user sees the window go at once, it
/// does go, and a list shown in between is not taken down by the late order.
@MainActor
final class CandidateWindowHidingTests: XCTestCase {
    private static let cells = [CandidateCellContent(text: "台灣", annotation: "Tâi-uân")]

    func testHide_isUnseenAtOnceAndOrderedOutAfterTheKey() throws {
        for panel in panels() {
            try show(panel)
            panel.clear()
            XCTAssertEqual(panel.alphaValue, 0)
            XCTAssertTrue(panel.isVisible, "the key does not wait for the window server")

            finishKey()
            XCTAssertFalse(panel.isVisible)
        }
    }

    func testShowRightAfterHide_staysOnScreen() throws {
        for panel in panels() {
            defer { panel.orderOut(nil) }
            try show(panel)
            panel.clear()
            try show(panel)

            finishKey()
            XCTAssertTrue(panel.isVisible)
            XCTAssertEqual(panel.alphaValue, 1)
        }
    }

    func testDiscard_ordersOutAtOnce() throws {
        for panel in panels() {
            try show(panel)
            panel.discard()
            XCTAssertFalse(panel.isVisible)
        }
    }

    private func panels() -> [CandidateBasePanel] {
        let metrics = TestFixtures.defaultCandidateMetrics
        return [
            VerticalCandidatePanel(style: .sequoia, metrics: metrics),
            HorizontalCandidatePanel(style: .sequoia, metrics: metrics),
            ExpandableCandidatePanel(style: .sequoia, metrics: metrics),
        ]
    }

    private func show(_ panel: CandidateBasePanel) throws {
        let screen = try XCTUnwrap(NSScreen.screens.first, "a candidate window needs a display").visibleFrame
        panel.present(
            panelSize: panel.layout(Self.cells, within: screen),
            anchoredTo: CGRect(x: screen.midX, y: screen.midY, width: 1, height: 18),
            within: screen,
            hostWindowLevel: 0,
            hostBundleIdentifier: nil,
        )
        XCTAssertTrue(panel.isVisible)
    }

    /// Runs what is queued on the main queue when a key event returns.
    private func finishKey() {
        let done = expectation(description: "the main queue ran")
        DispatchQueue.main.async { done.fulfill() }
        wait(for: [done], timeout: 5)
    }
}
