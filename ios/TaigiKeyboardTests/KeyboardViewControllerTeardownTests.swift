import KeyboardKit
@testable import TaigiKeyboard
import UIKit
import XCTest

/// Teardown must unparent KeyboardKit's hosting controller in `viewWillDisappear`
/// (`KeyboardViewController+Cleanup.swift`). Deallocation needs a real extension host
/// (simulator `heap` count), so only the detach is checked here.
final class KeyboardViewControllerTeardownTests: XCTestCase {
    func testKeyboardViewController_willDisappear_unparentsHostingControllerAndKeepsView() {
        let controller = KeyboardViewController()
        controller.loadViewIfNeeded()
        controller.viewWillAppear(false)
        XCTAssertEqual(controller.children.count, 1, "precondition: KeyboardKit installs one hosting controller by viewWillAppear")
        let hostingView = controller.children.first?.view

        controller.viewWillDisappear(false)

        XCTAssertTrue(controller.children.isEmpty, "hosting controller still parented after viewWillDisappear: \(controller.children)")
        XCTAssertTrue(
            hostingView?.superview === controller.view,
            "hosting view must stay in place so the dismissal still shows the keys",
        )
        XCTAssertEqual(hostingView?.isUserInteractionEnabled, false, "detached keys must not reach the torn-down ActionHandler")
    }

    /// iOS may re-show the same controller after cleanup (rotation on a foldable's inner
    /// screen); it must rebuild a real keyboard instead of KeyboardKit's empty view.
    func testKeyboardViewController_reshownAfterDisappear_rebuildsSession() {
        let controller = KeyboardViewController()
        controller.loadViewIfNeeded()
        controller.viewWillAppear(false)
        let detachedHostingView = controller.children.first?.view
        controller.viewWillDisappear(false)
        XCTAssertTrue(controller.isCleanedUp, "precondition: viewWillDisappear cleans up")
        XCTAssertNil(controller.actionHandler, "precondition: cleanup drops the ActionHandler")
        XCTAssertTrue(detachedHostingView?.superview === controller.view, "precondition: the detached view stays for the dismissal")

        controller.viewWillAppear(false)

        XCTAssertFalse(controller.isCleanedUp, "re-shown controller must leave the cleaned-up state")
        XCTAssertNotNil(controller.actionHandler, "re-shown controller must rebuild its ActionHandler")
        XCTAssertEqual(controller.children.count, 1, "KeyboardKit must install a fresh hosting controller")
        XCTAssertEqual(controller.children.first?.view.isUserInteractionEnabled, true)
        XCTAssertNil(detachedHostingView?.superview, "the detached hosting view must not stay stacked behind the new one")
    }

    /// UIKit's rotation transition callback is skipped on some foldable inner-screen rotations; a
    /// layout pass at a new size must re-lay out the keyboard, and one at the same size must not
    /// (no layout loop).
    func testKeyboardViewController_sizeChangeWithoutTransition_relayoutsOnce() {
        let controller = KeyboardViewController()
        controller.loadViewIfNeeded()
        controller.viewWillAppear(false)
        controller.view.frame = CGRect(x: 0, y: 0, width: 655, height: 330)

        XCTAssertTrue(controller.relayoutKeyboardIfGeometryChanged(), "first layout at a size must lay out the keyboard")
        XCTAssertFalse(controller.relayoutKeyboardIfGeometryChanged(), "same geometry must not lay out again")
        XCTAssertEqual(controller.lastKeyboardGeometry?.size, CGSize(width: 655, height: 330))

        controller.view.frame = CGRect(x: 0, y: 0, width: 801, height: 294)

        XCTAssertTrue(controller.relayoutKeyboardIfGeometryChanged(), "new size must re-lay out the keyboard")
        XCTAssertEqual(controller.lastKeyboardGeometry?.size, CGSize(width: 801, height: 294))
    }

    /// The real entry point: a layout pass at a new size reaches `viewDidLayoutSubviews()`, which
    /// re-lays out once; the pass it forces re-enters `viewDidLayoutSubviews()` and must stop there.
    func testKeyboardViewController_layoutPassAtNewSize_relayoutsThroughViewDidLayoutSubviews() {
        let controller = KeyboardViewController()
        controller.loadViewIfNeeded()
        controller.viewWillAppear(false)
        controller.view.frame = CGRect(x: 0, y: 0, width: 655, height: 330)
        controller.view.setNeedsLayout()
        controller.view.layoutIfNeeded()
        XCTAssertEqual(controller.lastKeyboardGeometry?.size, CGSize(width: 655, height: 330), "precondition: first layout pass recorded")

        controller.view.frame = CGRect(x: 0, y: 0, width: 801, height: 294)
        controller.view.setNeedsLayout()
        controller.view.layoutIfNeeded()

        XCTAssertEqual(controller.lastKeyboardGeometry?.size, CGSize(width: 801, height: 294), "layout pass must record the new size")
        XCTAssertFalse(controller.isRelayingOutKeyboard, "re-entrancy flag must be cleared after the pass")
        XCTAssertFalse(controller.relayoutKeyboardIfGeometryChanged(), "the pass already laid out this geometry")
    }

    /// A size change while the controller is cleaned up (dismissed, hosting controller unparented)
    /// must not be recorded; the re-shown controller then lays out its fresh hosting view.
    func testKeyboardViewController_geometryChangeWhileCleanedUp_relayoutsAfterReshow() {
        let controller = KeyboardViewController()
        controller.loadViewIfNeeded()
        controller.viewWillAppear(false)
        controller.view.frame = CGRect(x: 0, y: 0, width: 801, height: 294)
        XCTAssertTrue(controller.relayoutKeyboardIfGeometryChanged(), "precondition: live controller lays out")

        controller.viewWillDisappear(false)
        XCTAssertNil(controller.lastKeyboardGeometry, "cleanup must forget the last geometry")

        controller.view.frame = CGRect(x: 0, y: 0, width: 655, height: 330)
        XCTAssertFalse(controller.relayoutKeyboardIfGeometryChanged(), "cleaned-up controller must not lay out")
        controller.view.setNeedsLayout()
        controller.view.layoutIfNeeded()
        XCTAssertNil(controller.lastKeyboardGeometry, "a layout pass while cleaned up must not record the geometry")

        controller.viewWillAppear(false)
        controller.view.setNeedsLayout()
        controller.view.layoutIfNeeded()

        XCTAssertEqual(
            controller.lastKeyboardGeometry?.size,
            CGSize(width: 655, height: 330),
            "re-shown controller must lay out its fresh hosting view",
        )
    }

    /// SwiftUI can flush a queued `ViewGraph` transaction after a dismissed controller has
    /// deallocated. The `setupKeyboardView` closure must not trap on an `unowned self` capture.
    func testKeyboardViewController_deferredSwiftUIFlushAfterDeinit_doesNotCrash() {
        var window: UIWindow? = UIWindow(frame: CGRect(x: 0, y: 0, width: 390, height: 844))
        var hostingController: UIViewController?
        var hostingView: UIView?
        var keyboardContext: KeyboardContext?
        weak var weakController: KeyboardViewController?

        autoreleasepool {
            let controller = KeyboardViewController()
            weakController = controller
            controller.loadViewIfNeeded()
            controller.viewWillAppear(false)
            controller.view.frame = CGRect(x: 0, y: 0, width: 390, height: 300)
            window?.addSubview(controller.view)
            window?.isHidden = false
            window?.layoutIfNeeded()
            controller.view.layoutIfNeeded()

            hostingController = controller.children.first
            hostingView = hostingController?.view
            keyboardContext = controller.state.keyboardContext

            controller.viewWillDisappear(false)
            controller.view.removeFromSuperview()
            if let hostingView {
                window?.addSubview(hostingView)
            }
        }

        XCTAssertNotNil(hostingController, "precondition: hosting controller survived detach")
        XCTAssertNotNil(hostingView, "precondition: hosting view survived detach")

        withExtendedLifetime(hostingController) {
            // Drain transient UIKit/KeyboardKit references before checking deallocation.
            // Without the fix, this flush can already trap on the dead `unowned self`.
            let deadline = Date(timeIntervalSinceNow: 2.0)
            while weakController != nil, Date() < deadline {
                RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
            }
            XCTAssertNil(weakController, "precondition: controller must deallocate before the deferred SwiftUI flush")

            keyboardContext?.notifyDisplayChange()
            keyboardContext?.keyboardType = .numeric
            keyboardContext?.keyboardCase = .uppercased
            hostingView?.setNeedsLayout()
            hostingView?.layoutIfNeeded()
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.1))
        }

        hostingView?.removeFromSuperview()
        hostingView = nil
        hostingController = nil
        window?.isHidden = true
        window = nil
    }
}
