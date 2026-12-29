import KeyboardKit
@testable import TaigiKeyboard
import XCTest

/// Presses `台` and `ABC` of the GoodTaigi grid through KeyboardKit's gesture sequence.
@MainActor
final class GoodTaigiSwitchKeyTests: XCTestCase {
    private final class FeedbackSpy: KeyboardFeedbackService {
        var events: [String] = []

        func triggerAudioFeedback(_ feedback: KeyboardAudioFeedback) {
            events.append("audio \(feedback)")
        }

        func triggerHapticFeedback(_ feedback: KeyboardHapticFeedback) {
            events.append("haptic \(feedback)")
        }
    }

    private let defaults = SharedSettings.sharedUserDefaults
    private var stored: [String: Any] = [:]
    private var controller: KeyboardViewController!

    override func setUp() async throws {
        stored = defaults.dictionaryRepresentation()
        SharedSettings.shared.selectGoodTaigi(.tl)
        controller = KeyboardViewController()
        controller.loadViewIfNeeded()
        controller.viewWillAppear(false)
    }

    override func tearDown() async throws {
        controller.viewWillDisappear(false)
        controller = nil
        for key in defaults.dictionaryRepresentation().keys where stored[key] == nil {
            defaults.removeObject(forKey: key)
        }
        for key in ["goodTaigi", "goodTaigiScripts", "inputMode", "lastTaigiInputMode", "keyboardLayoutType"] {
            defaults.set(stored[key], forKey: key)
        }
    }

    private func press(_ action: KeyboardAction) throws {
        let handler = try XCTUnwrap(controller.actionHandler)
        for gesture in [Keyboard.Gesture.press, .release, .end] {
            handler.handle(gesture, on: action)
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
    }

    func testSymbolPages_leadToEnglishAndToTheGridFromEitherMode() throws {
        let context = controller.state.keyboardContext
        for mode in [InputMode.tl, .english] {
            for (action, expected) in [(KeyboardAction.goodTaigiEnglish, InputMode.english), (.goodTaigi, .tl)] {
                SharedSettings.shared.inputMode = mode
                context.keyboardType = .numeric
                try press(action)
                XCTAssertEqual(SharedSettings.shared.inputMode, expected, "\(action) from \(mode)")
                XCTAssertEqual(context.keyboardType, .alphabetic, "\(action) from \(mode)")
            }
        }
    }

    /// `123` turns the page on press, which puts `ABC` under the finger: the release of that same tap goes to `ABC`.
    func testNumericKeyOfTheEnglishRow_staysOnTheSymbolPageOnceReleased() throws {
        let context = controller.state.keyboardContext
        let handler = try XCTUnwrap(controller.actionHandler)
        // KeyboardKit resets the page on the main queue once the keyboard appears.
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        SharedSettings.shared.inputMode = .english
        context.keyboardType = .alphabetic
        handler.handle(.press, on: .keyboardType(.numeric))
        XCTAssertEqual(context.keyboardType, .numeric)
        for gesture in [Keyboard.Gesture.release, .end] {
            handler.handle(gesture, on: .goodTaigiEnglish)
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        XCTAssertEqual(context.keyboardType, .numeric)
    }

    func testFeedback_isThatOfTheOtherPageKeys() throws {
        let handler = try XCTUnwrap(controller.actionHandler)
        handler.feedbackContext.settings.isAudioFeedbackEnabled = true
        handler.feedbackContext.settings.isHapticFeedbackEnabled = true
        func events(_ action: KeyboardAction) throws -> [String] {
            let spy = FeedbackSpy()
            handler.feedbackService = spy
            try press(action)
            return spy.events
        }
        let expected = try events(.keyboardType(.alphabetic))
        XCTAssertFalse(expected.isEmpty)
        XCTAssertEqual(try events(.goodTaigi), expected)
        XCTAssertEqual(try events(.goodTaigiEnglish), expected)
    }
}
