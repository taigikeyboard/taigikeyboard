// Input-source observation: detects switches away from TaigiKeyboard even
// when delivered while the process is inactive.

import Foundation
@testable import TaigiInputMethodCore
import XCTest

@MainActor
final class InputSourceObserverTests: XCTestCase {
    private static let ownID = "com.siansiansu.inputmethod.TaigiKeyboard"
    private var simulatedSourceID: String?

    func testReconcile_reportsSelectionAgainstOwnInputSourceID() {
        var reported: [Bool] = []
        simulatedSourceID = "com.apple.keylayout.ABC"
        let observer = InputSourceObserver(
            ownInputSourceID: Self.ownID,
            currentInputSourceID: { [self] in simulatedSourceID },
            onSelectionChange: { reported.append($0) },
        )

        observer.reconcileCurrentInputSource()
        simulatedSourceID = Self.ownID
        observer.reconcileCurrentInputSource()

        XCTAssertEqual(reported, [false, true])
    }

    func testReconcile_ignoresUnreadableCurrentSource() {
        var reported: [Bool] = []
        let observer = InputSourceObserver(
            ownInputSourceID: Self.ownID,
            currentInputSourceID: { nil },
            onSelectionChange: { reported.append($0) },
        )

        observer.reconcileCurrentInputSource()

        XCTAssertEqual(reported, [], "a nil TIS answer must not falsely tear down an active session")
    }

    func testNotification_deliversImmediatelyWhileSuspended_andReadsLiveSource() async {
        let center = DistributedNotificationCenter.default()
        let wasSuspended = center.suspended
        center.suspended = true

        let noteName = Notification.Name("com.siansiansu.taigikeyboard.test.\(UUID().uuidString)")
        var reported: [Bool] = []
        simulatedSourceID = "com.apple.keylayout.ABC"
        let firstDelivered = expectation(description: "switch away delivered while suspended")
        let bounceDelivered = expectation(description: "rapid bounce delivered with live source")

        let observer = InputSourceObserver(
            ownInputSourceID: Self.ownID,
            currentInputSourceID: { [self] in simulatedSourceID },
            notificationCenter: center,
            notificationName: noteName,
            onSelectionChange: { isOwn in
                reported.append(isOwn)
                if reported.count == 1 {
                    firstDelivered.fulfill()
                } else if reported.count == 2 {
                    bounceDelivered.fulfill()
                }
            },
        )
        observer.start()
        defer {
            observer.stop()
            center.suspended = wasSuspended
        }

        // First switch: posted without deliverImmediately while the center is
        // suspended; `.deliverImmediately` on the observer must wake us anyway.
        center.postNotificationName(noteName, object: nil, userInfo: nil, deliverImmediately: false)
        await fulfillment(of: [firstDelivered], timeout: 5)

        // Rapid bounce back before the deferred main-actor task reads TIS:
        // the observer must read the live state rather than assuming away.
        simulatedSourceID = Self.ownID
        center.postNotificationName(noteName, object: nil, userInfo: nil, deliverImmediately: false)
        await fulfillment(of: [bounceDelivered], timeout: 5)

        XCTAssertEqual(reported, [false, true])
    }
}
