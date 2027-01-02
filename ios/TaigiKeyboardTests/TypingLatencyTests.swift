// Times each key through the real keyboard view: until its candidates are published, and until they are drawn.
// Skipped unless TAIGI_LATENCY_OUT names the result file; run through `tools/typing_latency.py --platform ios-ui`.

import Combine
import KeyboardKit
@testable import TaigiKeyboard
import XCTest

@MainActor
final class TypingLatencyTests: XCTestCase {
    private struct Group: Decodable {
        let name: String
        let sentences: [String]
    }

    private struct Result: Encodable {
        /// Until the candidates are drawn, and until they are published.
        var groupsUs: [String: [Double]] = [:]
        var candidatesUs: [String: [Double]] = [:]
    }

    /// The glyph on the phone's TPS board for the key a physical keyboard types it with, as in
    /// `engine/dispatch/tests/typing_latency.rs`.
    private static let tpsGlyphs = Dictionary(uniqueKeysWithValues: zip(
        "1!qa2wsxeEdDcrRfvyYhn8*ikoOm.>,uUjJ9(lL0);-_pP/?tgbz4365#7^= ",
        "ㄅㆠㄆㄇㄉㄊㄋㄌㄍㆣㄎㄫㄏㄐㆢㄑㄒㄗㆡㄘㄙㄚㆩㄛㄜㆤㆥㆨㆦㆧㄝㄧㆪㄨㆫㄞㆮㄠㆯㄢㆰㄤㆲㆱㄣㆬㆭㄥㆴㆵㆻㆷˋ˪ˊ˫ˇ˙ˆ- ",
    ))

    func testTypingLatency() throws {
        let environment = ProcessInfo.processInfo.environment
        guard let out = environment["TAIGI_LATENCY_OUT"], let keys = environment["TAIGI_LATENCY_KEYS"] else {
            throw XCTSkip("set TAIGI_LATENCY_OUT and TAIGI_LATENCY_KEYS to time the keyboard")
        }
        // Slow: whether every key was drawn by the end of its time.
        let checksLayers = environment["TAIGI_LATENCY_CHECK"] == "1"

        // The factory settings, whatever this simulator has stored.
        let defaults = SharedSettings.sharedUserDefaults
        let stored = defaults.dictionaryRepresentation()
        SharedSettings.shared.resetToDefaults()
        defer {
            for key in defaults.dictionaryRepresentation().keys where stored[key] == nil {
                defaults.removeObject(forKey: key)
            }
            stored.forEach { defaults.set($1, forKey: $0) }
        }

        // Typing teaches the shipped keyboard, so it does here, from nothing.
        let learned = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: learned, withIntermediateDirectories: true)
        RustEngineBridge.install()
        UserDataOpening.open(in: learned)
        XCTAssertTrue(RustEngineBridge.userDataOpen(directory: learned, inBackground: false))

        var result = Result()
        for group in try JSONDecoder().decode([Group].self, from: Data(contentsOf: URL(fileURLWithPath: keys))) {
            try time(group, checksLayers: checksLayers, into: &result)
        }
        let encoder = JSONEncoder()
        encoder.keyEncodingStrategy = .convertToSnakeCase
        encoder.outputFormatting = .sortedKeys
        try encoder.encode(result).write(to: URL(fileURLWithPath: out))
    }

    private func time(_ group: Group, checksLayers: Bool, into result: inout Result) throws {
        let mode = try XCTUnwrap(InputMode(rawValue: group.name.replacingOccurrences(of: "-digits", with: "")))
        SharedSettings.shared.inputMode = mode

        let controller = KeyboardViewController()
        controller.loadViewIfNeeded()
        controller.state.keyboardContext.settings.isAutocapitalizationEnabled = false
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.first as? UIWindowScene)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = controller
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        let proxy = StatefulTextDocumentProxy()
        controller.state.controllerContext.originalTextDocumentProxy = proxy
        controller.state.controllerContext.textInputProxy = proxy
        controller.state.keyboardContext.keyboardCase = .lowercased
        settle(0.5)

        let handler = try XCTUnwrap(controller.actionHandler)
        let context = controller.state.autocompleteContext
        var publishedAt: ContinuousClock.Instant?
        let subscription = context.$suggestionsFromService.dropFirst().sink { _ in publishedAt = publishedAt ?? .now }
        defer { subscription.cancel() }

        func press(_ character: Character) throws -> (candidates: Double, screen: Double) {
            let text = mode == .tps ? try String(XCTUnwrap(Self.tpsGlyphs[character])) : String(character)
            let action: KeyboardAction = text == " " ? .space : .character(text)
            handler.handle(.press, on: action)
            publishedAt = nil
            let started = ContinuousClock.now
            handler.handle(.release, on: action)
            while publishedAt == nil, started.duration(to: .now) < .seconds(2) {
                RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.1))
            }
            // Twice: a strip that was not there yet appears empty and fills its row in the next pass.
            for _ in 0 ..< 2 {
                window.layoutIfNeeded()
                CATransaction.flush()
                RunLoop.main.run(mode: .default, before: Date())
            }
            window.layoutIfNeeded()
            CATransaction.flush()
            let drawnAt = ContinuousClock.now
            handler.handle(.end, on: action)
            XCTAssertTrue(handler.composingManager.isComposing, "\(group.name): \(character) not composed")
            let published = try XCTUnwrap(publishedAt, "\(group.name): \(character) published no candidates")
            return (started.duration(to: published) / .microseconds(1), started.duration(to: drawnAt) / .microseconds(1))
        }

        /// Taps the first candidate until the sentence is written.
        func commit() throws {
            while handler.composingManager.isComposing {
                try handler.handle(XCTUnwrap(context.suggestions.first, "\(group.name): no candidate to pick"))
                settle(0.05)
            }
        }

        // The first key builds the lookup tables: startup, not typing.
        _ = try press("a")
        try commit()

        var candidates: [Double] = [], screen: [Double] = []
        for character in group.sentences.joined() {
            if character == "\n" {
                try commit()
                continue
            }
            let times = try press(character)
            candidates.append(times.candidates)
            screen.append(times.screen)
            let drawn = checksLayers ? signature(of: window.layer) : []
            // What the key left for later, outside its time.
            settle(checksLayers ? 0.05 : 0.005)
            if checksLayers {
                XCTAssertEqual(drawn, signature(of: window.layer), "\(group.name): \(character) was still being drawn")
            }
        }
        result.groupsUs[group.name] = screen
        result.candidatesUs[group.name] = candidates
    }

    private func settle(_ seconds: TimeInterval) {
        let deadline = Date(timeIntervalSinceNow: seconds)
        repeat {
            RunLoop.main.run(mode: .default, before: deadline)
        } while Date() < deadline
    }

    /// What every layer shows, read without laying anything out.
    private func signature(of layer: CALayer) -> [String] {
        let contents = layer.contents.map { String(describing: Unmanaged.passUnretained($0 as AnyObject).toOpaque()) } ?? "-"
        return ["\(type(of: layer)) \(layer.frame) \(layer.isHidden) \(layer.opacity) \(contents)"]
            + (layer.sublayers ?? []).flatMap(signature)
    }
}
