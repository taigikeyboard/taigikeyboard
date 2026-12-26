import Combine
@testable import TaigiKeyboard
import XCTest

final class UserDefaultsKeyObserverTests: XCTestCase {
    private var suiteName: String!
    private var defaults: UserDefaults!

    override func setUp() {
        super.setUp()
        suiteName = "UserDefaultsKeyObserverTests.\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suiteName)!
    }

    override func tearDown() {
        defaults.removePersistentDomain(forName: suiteName)
        defaults = nil
        suiteName = nil
        super.tearDown()
    }

    /// Picks and edits as the app makes them, through its own `UserDefaults` object. Most change one key only,
    /// so each of those keys has to be in `layoutKeys`.
    func testUserDefaultsKeyObserver_layoutPicks_areReported() throws {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent(suiteName)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: directory) }
        let app = try SharedSettings(userDefaults: XCTUnwrap(UserDefaults(suiteName: suiteName)), themesContainerURL: directory)
        let observer = UserDefaultsKeyObserver(defaults: defaults, keys: SharedSettings.layoutKeys)
        var count = 0
        let subscription = observer.changes.sink { count += 1 }
        defer { subscription.cancel() }

        func assertReported(_ name: String, _ pick: () -> Void) {
            // Let changes of the step before arrive first.
            RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05))
            count = 0
            pick()
            let deadline = Date(timeIntervalSinceNow: 2)
            while count == 0, Date() < deadline {
                RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.01))
            }
            XCTAssertGreaterThan(count, 0, name)
        }

        assertReported("built-in") { app.keyboardLayoutType = .moe1 }
        for base in [KeyboardLayoutType.moe1, .tps] {
            app.applyCustomLayout(CustomLayout(base: base, script: .tl))
            assertReported("another custom layout on \(base)") { app.applyCustomLayout(CustomLayout(base: base, script: .tl)) }
        }
        for use in [LayoutUse.tl, .poj, .tps] {
            app.applyGoodTaigiLayout(GoodTaigiCustomLayout(name: "A", use: use))
            assertReported("another GoodTaigi layout for \(use)") { app.applyGoodTaigiLayout(GoodTaigiCustomLayout(name: "B", use: use)) }
        }
        assertReported("saved layout") { _ = app.saveCustomLayout(CustomLayout(base: .moe1, script: .tl)) }
        assertReported("input mode") { app.inputMode = .poj }
    }

    func testUserDefaultsKeyObserver_cancelled_reportsNothing() {
        let observer = UserDefaultsKeyObserver(defaults: defaults, keys: ["inputMode"])
        var count = 0
        let subscription = observer.changes.sink { count += 1 }
        defaults.set("poj", forKey: "inputMode")
        XCTAssertEqual(count, 1)
        observer.cancel()
        defaults.set("tps", forKey: "inputMode")
        XCTAssertEqual(count, 1)
        subscription.cancel()
    }
}
