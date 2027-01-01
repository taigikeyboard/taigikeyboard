// One timed pass of the desktop benchmark's keystrokes through the real controller and candidate window.

import AppKit
@testable import TaigiInputMethodCore
import XCTest

/// A measurement, not a test of behaviour. A key's time runs from the key
/// event reaching the controller to its candidate window being drawn, engine
/// included; what the window server and the display do after that is not.
///
/// Skipped unless `TAIGI_LATENCY_OUT` names the result file.
/// `tools/typing_latency.py` runs it, in a release build, and holds the budget.
@MainActor
final class TypingLatencyTests: XCTestCase {
    private struct Group: Decodable {
        let name: String
        let sentences: [String]
    }

    private struct Result: Encodable {
        let groupsUs: [String: [Double]]

        private enum CodingKeys: String, CodingKey {
            case groupsUs = "groups_us"
        }
    }

    func testTypingLatency() throws {
        guard let out = ProcessInfo.processInfo.environment["TAIGI_LATENCY_OUT"], !out.isEmpty else {
            throw XCTSkip("set TAIGI_LATENCY_OUT to the result file to time the candidate window")
        }
        // The factory settings, whatever this Mac's test runner has stored.
        let domain = try XCTUnwrap(Bundle.main.bundleIdentifier ?? ProcessInfo.processInfo.processName)
        let saved = UserDefaults.standard.persistentDomain(forName: domain)
        UserDefaults.standard.removePersistentDomain(forName: domain)
        defer {
            UserDefaults.standard.removePersistentDomain(forName: domain)
            if let saved {
                UserDefaults.standard.setPersistentDomain(saved, forName: domain)
            }
        }
        // Typing teaches the shipped app, so it does here, from nothing.
        let learned = try TestFixtures.scratchDirectory()
        defer { try? FileManager.default.removeItem(at: learned) }
        TestDesktopCore.dataDirectory = learned

        let groups = try JSONDecoder().decode([Group].self, from: Data(contentsOf: TestFixtures.typingLatencyKeysURL))
        var groupsUs: [String: [Double]] = [:]
        for group in groups {
            groupsUs[group.name] = try time(group)
        }
        XCTAssertFalse(try FileManager.default.contentsOfDirectory(atPath: learned.path).isEmpty, "nothing was learned")
        try JSONEncoder().encode(Result(groupsUs: groupsUs)).write(to: URL(fileURLWithPath: out))
    }

    /// Microseconds per key.
    private func time(_ group: Group) throws -> [Double] {
        let inputMode = group.name.replacingOccurrences(of: "-digits", with: "")
        UserDefaults.standard.set(inputMode, forKey: SettingsStore.Keys.inputMode.name)

        let screen = try XCTUnwrap(NSScreen.screens.first, "a candidate window needs a display").visibleFrame
        let client = RecordingTextInputClient()
        let caret = CGRect(x: screen.midX, y: screen.midY, width: 1, height: 18)
        client.caretRects = Dictionary(uniqueKeysWithValues: (0 ... 64).map { ($0, caret) })
        let controller = try TestFixtures.makeInputController()
        controller.activateServer(client)
        defer {
            controller.candidatePresenter.hideForHandover()
            controller.deactivateServer(client)
        }

        // The first key builds the lookup tables and the window: startup, not typing.
        _ = try press("a", controller, client)
        _ = try press("\n", controller, client)

        let keys = group.sentences.joined()
        var listed = 0
        let times = try keys.map { character in
            let time = try press(character, controller, client)
            listed += NSApplication.shared.windows.contains { $0 is CandidateBasePanel && $0.isVisible } ? 1 : 0
            return time
        }
        // Bopomofo types without a list until the user opens one with Down.
        XCTAssertTrue(group.name == "tps" || listed > keys.count / 2, "\(group.name): no candidate window")
        return times
    }

    private func press(
        _ character: Character, _ controller: TaigiInputController, _ client: RecordingTextInputClient,
    ) throws -> Double {
        let isShifted = character.isUppercase || "!@#$%^&*()_+{}|:\"<>?~".contains(character)
        let event = try TestFixtures.keyDownEvent(
            characters: character == "\n" ? "\r" : String(character), modifiers: isShifted ? [.shift] : [],
        )
        let started = ContinuousClock.now
        let handled = controller.handle(event, client: client)
        // Lays out and draws every window this key changed, as the run loop
        // does once the key event returns.
        CATransaction.flush()
        let elapsed = started.duration(to: .now)
        // A group that stops composing would time keys nothing handles.
        XCTAssertTrue(handled, "\(character) not handled")
        // What the key left for later, outside its time.
        RunLoop.main.run(until: Date())
        return elapsed / .microseconds(1)
    }
}
