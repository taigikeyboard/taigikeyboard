import KeyboardKit
@testable import TaigiKeyboard
import XCTest

/// Pins the toolbar keyboard button's tap rule and the one-handed storage values
/// (shared with Android `OneHandedModeTest`).
final class OneHandedModeTests: XCTestCase {
    func testRawValuesMatchAndroidStorage() {
        XCTAssertEqual(OneHandedMode.allCases.map(\.rawValue), ["off", "left", "right"])
        XCTAssertEqual(KeyboardToolbarAction.allCases.map(\.rawValue), ["dismiss", "left", "right"])
    }

    func testDismissActionAlwaysDismisses() {
        for mode in OneHandedMode.allCases {
            XCTAssertNil(KeyboardToolbarAction.dismiss.tapResult(current: mode))
        }
    }

    func testSideActionTogglesBetweenSideAndOff() {
        XCTAssertEqual(KeyboardToolbarAction.right.tapResult(current: .off), .right)
        XCTAssertEqual(KeyboardToolbarAction.right.tapResult(current: .right), .off)
        XCTAssertEqual(KeyboardToolbarAction.right.tapResult(current: .left), .right)
        XCTAssertEqual(KeyboardToolbarAction.left.tapResult(current: .off), .left)
        XCTAssertEqual(KeyboardToolbarAction.left.tapResult(current: .left), .off)
        XCTAssertEqual(KeyboardToolbarAction.left.tapResult(current: .right), .left)
    }

    func testActionForModeSkipsOff() {
        XCTAssertNil(KeyboardToolbarAction(mode: .off))
        XCTAssertEqual(KeyboardToolbarAction(mode: .left), .left)
        XCTAssertEqual(KeyboardToolbarAction(mode: .right), .right)
    }

    func testKeyAreaSpan_docksToTheModeSide() {
        let off = OneHandedMode.off.keyAreaSpan(inWidth: 400)
        XCTAssertEqual(off.x, 0)
        XCTAssertEqual(off.width, 400)
        let left = OneHandedMode.left.keyAreaSpan(inWidth: 400)
        XCTAssertEqual(left.x, 0)
        XCTAssertEqual(left.width, 320, accuracy: 0.001)
        let right = OneHandedMode.right.keyAreaSpan(inWidth: 400)
        XCTAssertEqual(right.x, 80, accuracy: 0.001)
        XCTAssertEqual(right.width, 320, accuracy: 0.001)
    }

    func testEffective_isOffUnderAFullWidthSurface() {
        for mode in OneHandedMode.allCases {
            XCTAssertEqual(mode.effective(isFullWidthSurfaceUp: false), mode)
            XCTAssertEqual(mode.effective(isFullWidthSurfaceUp: true), .off)
        }
    }

    func testOverlayPanelState_fullWidthPanelsExcludeTheOneHandedCallout() {
        var panels = OverlayPanelState()
        XCTAssertFalse(panels.isFullWidthPanelOpen)
        panels.isOneHandedMenuExpanded = true
        XCTAssertFalse(panels.isFullWidthPanelOpen)
        let fullWidthPanels: [WritableKeyPath<OverlayPanelState, Bool>] = [\.isSettingsExpanded, \.isLayoutExpanded, \.isSymbolExpanded]
        for open in fullWidthPanels {
            panels = OverlayPanelState()
            panels[keyPath: open] = true
            XCTAssertTrue(panels.isFullWidthPanelOpen)
        }
    }

    func testFlippedAndDockEdge() {
        XCTAssertEqual(OneHandedMode.left.flipped, .right)
        XCTAssertEqual(OneHandedMode.right.flipped, .left)
        XCTAssertEqual(OneHandedMode.off.flipped, .off)
        XCTAssertNil(OneHandedMode.off.dockEdge)
        XCTAssertEqual(OneHandedMode.left.dockEdge, .left)
        XCTAssertEqual(OneHandedMode.right.dockEdge, .right)
    }
}
