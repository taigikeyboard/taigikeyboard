import AppKit
@testable import TaigiInputMethodCore
import XCTest

@MainActor
final class CandidateAccentColorTests: XCTestCase {
    /// `CandidateAccentColor.shared` observes `NSApp`, which exists only once
    /// something has asked for the shared application — in the full suite an
    /// earlier test has, run alone this class must.
    override func setUp() async throws {
        try await super.setUp()
        _ = NSApplication.shared
    }

    /// A pinned accent paints the highlight in that accent on both chrome
    /// generations and in both appearances, whatever the system accent is.
    func testPinnedAccent_paintsInThatAccent() throws {
        for style in [CandidateWindowStyle.sequoia, .tahoe] {
            for name in [NSAppearance.Name.aqua, .darkAqua] {
                let appearance = try XCTUnwrap(NSAppearance(named: name))
                let red = try XCTUnwrap(srgb(highlight(style, appearance, pinned: .red)))
                let blue = try XCTUnwrap(srgb(highlight(style, appearance, pinned: .blue)))
                let context = "\(style) \(name.rawValue)"
                XCTAssertGreaterThan(red.redComponent, red.blueComponent + 0.3, context)
                XCTAssertGreaterThan(blue.blueComponent, blue.redComponent + 0.3, context)
            }
        }
    }

    /// On Sequoia a pinned accent is the selection color AppKit resolves for
    /// that accent, as is: Pink's magenta, not `systemPink`'s red-pink.
    func testPinnedAccent_onSequoia_isTheSystemSelectionShade() throws {
        for (name, expected) in [(NSAppearance.Name.aqua, "D93B86"), (.darkAqua, "C93379")] {
            let appearance = try XCTUnwrap(NSAppearance(named: name))
            var hex = ""
            appearance.performAsCurrentDrawingAppearance {
                if let color = self.srgb(self.highlight(.sequoia, appearance, pinned: .pink)) {
                    hex = String(
                        format: "%02X%02X%02X",
                        Int((color.redComponent * 255).rounded()),
                        Int((color.greenComponent * 255).rounded()),
                        Int((color.blueComponent * 255).rounded()),
                    )
                }
            }
            XCTAssertEqual(hex, expected, name.rawValue)
        }
    }

    /// Graphite is the grey accent: no channel stands out.
    func testPinnedGraphite_isGrey() throws {
        let appearance = try XCTUnwrap(NSAppearance(named: .aqua))
        let grey = try XCTUnwrap(srgb(highlight(.tahoe, appearance, pinned: .graphite)))
        let channels = [grey.redComponent, grey.greenComponent, grey.blueComponent]
        XCTAssertLessThan((channels.max() ?? 0) - (channels.min() ?? 0), 0.1)
    }

    private func highlight(
        _ style: CandidateWindowStyle,
        _ appearance: NSAppearance,
        pinned: CandidateAccent,
    ) -> NSColor {
        CandidateAccentColor.shared.highlightColor(
            style: style,
            hostBundleIdentifier: nil,
            appearance: appearance,
            pinned: pinned,
        )
    }

    private func srgb(_ color: NSColor) -> NSColor? {
        color.usingColorSpace(.sRGB)
    }
}
