// The expandable window's corners during an expand / collapse animation step.

import AppKit
@testable import TaigiInputMethodCore
import XCTest

/// A color theme's opaque backdrop is cut by a shape-layer mask that does not
/// follow the window frame, so every animation step must refit it — on Tahoe
/// as on Sequoia, or the growing window shows only a collapsed-height strip.
@MainActor
final class ExpandableCandidatePanelCornerTests: XCTestCase {
    private static let opaqueThemeMetrics = CandidateMetrics(
        appearance: CandidateAppearance(colors: .customDefaults),
        fontSelection: .builtIn(SettingsStore.Keys.fontType.defaultValue),
    )

    func testAnimationStep_refitsTheOpaqueMaskOnBothGenerations() throws {
        for style in [CandidateWindowStyle.sequoia, .tahoe] {
            for axis in [ExpandableCandidatePanel.Axis.row, .column] {
                let panel = ExpandableCandidatePanel(style: style, metrics: Self.opaqueThemeMetrics, axis: axis)
                panel.updateCorners()
                // An animation step: the frame has grown past the size the
                // mask was last fitted to.
                let grown = NSSize(width: 320, height: 200)
                panel.setContentSize(grown)
                panel.applyAnimationStepCorners(radius: 6)

                let mask = try XCTUnwrap(panel.backdrop.view.layer?.mask, "\(style) \(axis)")
                XCTAssertEqual(mask.frame.size, panel.frame.size, "\(style) \(axis)")
            }
        }
    }

    /// Tahoe rounds every edge to one radius, paged or not, so a step draws
    /// the shape the window rests at for that size — the transition's
    /// interpolated radius (a pill end on the row's paging edge) is Sequoia's.
    func testTahoeAnimationStep_keepsTheRestingRadius() throws {
        for arrangement in [CandidateCellArrangement.inline, .stacked] {
            let metrics = Self.opaqueThemeMetrics.arranged(arrangement)
            let panel = ExpandableCandidatePanel(style: .tahoe, metrics: metrics)
            panel.setContentSize(NSSize(width: 320, height: 200))
            panel.updateCorners()
            let mask = try XCTUnwrap(panel.backdrop.view.layer?.mask as? CAShapeLayer, "\(arrangement)")
            let resting = try XCTUnwrap(mask.path, "\(arrangement)")

            panel.applyAnimationStepCorners(radius: 40)

            XCTAssertEqual(mask.path, resting, "\(arrangement)")
        }
    }
}
