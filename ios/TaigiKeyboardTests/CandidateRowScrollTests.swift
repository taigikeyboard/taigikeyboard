// Pins that the highlight moving along the candidate row scrolls it only as far as it takes to
// show the candidate: it used to center every candidate, so the whole row moved at each step.

import KeyboardKit
import SwiftUI
@testable import TaigiKeyboard
import XCTest

@MainActor
final class CandidateRowScrollTests: XCTestCase {
    @Observable
    final class Choice {
        var index = 0
    }

    private struct Row: View {
        let choice: Choice
        let suggestions: [AutocompleteSuggestion]

        var body: some View {
            CandidateSuggestionsRow(
                suggestions: suggestions,
                selectedCandidateIndex: choice.index,
                onSuggestionTap: { _ in },
                isHanjiFirst: false,
                candidateDisplayMode: .sideBySide,
                isTPSLayout: false,
                currentInputMode: .tl,
                englishAutocompleteView: nil,
            )
            .frame(height: 50)
            .environmentObject(CandidateExpandState())
            .environment(DisplayLanguageStore(language: .english))
        }
    }

    private func scrollView(in view: UIView) -> UIScrollView? {
        (view as? UIScrollView) ?? view.subviews.lazy.compactMap { self.scrollView(in: $0) }.first
    }

    /// The row's scroll offset after each of `indices` is chosen in turn.
    private func offsets(of words: [String], choosing indices: [Int]) throws -> [CGFloat] {
        let choice = Choice()
        let row = Row(choice: choice, suggestions: words.map { AutocompleteSuggestion(text: $0, title: $0) })
        // A window without a scene never lays the scroll view out.
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(rootView: row)
        window.makeKeyAndVisible()
        defer { window.isHidden = true }
        return try indices.map { index in
            choice.index = index
            RunLoop.main.run(until: Date().addingTimeInterval(0.6))
            return try XCTUnwrap(scrollView(in: window)).contentOffset.x
        }
    }

    func testHighlight_scrollsOnlyToShowACandidateOutOfView() throws {
        let words = (0 ..< 20).map { "tâi-gí\($0)" }
        let offsets = try offsets(of: words, choosing: Array(0 ..< 12) + [10, 0])
        let forward = Array(offsets[..<12])
        XCTAssertEqual(forward[1], forward[0], accuracy: 0.5, "the second candidate is in view")
        XCTAssertEqual(forward, forward.sorted())
        XCTAssertGreaterThan(forward[11], forward[0], "a candidate out of view scrolls the row")
        XCTAssertEqual(offsets[12], forward[11], accuracy: 0.5, "a step back to a candidate in view")
        XCTAssertEqual(offsets[13], forward[0], accuracy: 0.5, "the first candidate returns to the start")
    }

    func testFirstCandidateWiderThanTheRow_returnsToItsStart() throws {
        let wide = String(repeating: "tâi-gí ", count: 14)
        let offsets = try offsets(of: [wide, wide, "tâi-gí"], choosing: [0, 1, 0])
        XCTAssertGreaterThan(offsets[1], offsets[0])
        XCTAssertEqual(offsets[2], offsets[0], accuracy: 0.5, "the first candidate returns to the start")
    }
}
