// The vertical window reuses its row views from one list to the next, and looks as if it had not.

import AppKit
@testable import TaigiInputMethodCore
import XCTest

/// What these pin: a window that has already shown other lists — longer,
/// shorter, one-script, led by the §34 literal, scrolled, hidden — draws the
/// next list exactly as a window that has never shown anything does.
@MainActor
final class VerticalCandidateRowReuseTests: XCTestCase {
    private struct List {
        let name: String
        var cells: [CandidateCellContent]
        var slotKeySet: CandidateSlotKeySet = .bareKeys
        var leadCellIsUnkeyed = false
        var selecting: Int?
    }

    private static let paired = (0 ..< 40).map { CandidateCellContent(text: "候\($0)", annotation: "hāu-\($0)") }

    /// Each differs from the one before it in something a row carries: how
    /// many rows, the second script, the keys, the literal, the widths.
    private static let lists: [List] = [
        List(name: "long", cells: paired),
        List(name: "three rows", cells: Array(paired[20 ..< 23])),
        List(name: "long after short", cells: Array(paired[5...])),
        List(name: "one script", cells: (0 ..< 15).map { CandidateCellContent(text: "tshiūnn \($0)", annotation: nil) }),
        List(
            name: "led by the literal",
            cells: [CandidateCellContent(text: "tai", annotation: nil)] + paired[3 ..< 30],
            leadCellIsUnkeyed: true,
        ),
        List(name: "eight keys", cells: paired.reversed(), slotKeySet: .bareKeysWithoutF),
        List(name: "nine digits", cells: paired, slotKeySet: .digits),
        List(name: "wide", cells: [CandidateCellContent(text: String(repeating: "候", count: 9), annotation: "hāu")] + paired),
        List(name: "one row", cells: [paired[7]]),
    ]

    private static let themed = CandidateAppearance(
        highlightFill: 50,
        colors: CandidateColors(text: 0xEEEEEE, selectedText: 0x101010, background: 0x202020, selectedBackground: 0xFFCC00),
    )

    private let screen = NSScreen.screens.first?.visibleFrame ?? .zero
    private var caret: CGRect {
        CGRect(x: screen.midX, y: screen.midY, width: 1, height: 18)
    }

    func testAList_looksTheSameInAUsedWindowAsInANewOne() throws {
        try forEachChrome { style, metrics, label in
            let used = VerticalCandidatePanel(style: style, metrics: metrics)
            defer { used.orderOut(nil) }
            for list in Self.lists + [Self.lists[0]] {
                show(list, in: used)
                try assertDrawnAsNew(used, list, style, metrics, "\(label), \(list.name)")
                // The highlight is not on the next list's first row.
                used.navigate(.down)
            }
        }
    }

    /// Scrolling leaves rows behind that an opening never builds. Only lists
    /// longer than the window, and only what they look like: AppKit prepares
    /// the rows while a scrolled window is being rebuilt, which lays them out
    /// at the previous list's column and trailing inset, reuse or not.
    func testAList_looksTheSameAfterTheLastOneWasScrolled() throws {
        try forEachChrome { style, metrics, label in
            let used = VerticalCandidatePanel(style: style, metrics: metrics)
            defer { used.orderOut(nil) }
            for list in Self.lists where list.cells.count > list.slotKeySet.pageSize {
                show(list, in: used)
                let new = newPanel(showing: list, style, metrics)
                defer { new.orderOut(nil) }
                XCTAssertEqual(try picture(of: used), try picture(of: new), "\(label), \(list.name)")
                for _ in 0 ..< 3 {
                    used.navigate(.pageDown)
                }
                used.navigate(.previousCandidate)
            }
        }
    }

    func testAList_looksTheSameAfterTheWindowWasHidden() throws {
        try forEachChrome { style, metrics, label in
            let used = VerticalCandidatePanel(style: style, metrics: metrics)
            defer { used.orderOut(nil) }
            for list in Self.lists {
                show(list, in: used)
                used.navigate(.pageDown)
                used.clear()
                XCTAssertTrue(used.isEmpty, label)
                XCTAssertNil(used.candidateIndex(forSlot: 0), label)
                let opening = list.slotKeySet.pageSize + 3
                XCTAssertLessThanOrEqual(TestFixtures.candidateCells(in: used).count, opening, "\(label): kept rows")
                show(list, in: used)
                try assertDrawnAsNew(used, list, style, metrics, "\(label), \(list.name) again")
            }
        }
    }

    /// The in-place update: same window, other cells, the selection kept.
    func testARerenderedList_looksTheSameAsInANewWindow() throws {
        try forEachChrome { style, metrics, label in
            let used = VerticalCandidatePanel(style: style, metrics: metrics)
            defer { used.orderOut(nil) }
            show(Self.lists[0], in: used)
            for var list in Self.lists {
                used.slotKeySet = list.slotKeySet
                used.leadCellIsUnkeyed = list.leadCellIsUnkeyed
                list.selecting = min(2, list.cells.count - 1)
                used.rerender(list.cells, selecting: list.selecting)
                try assertDrawnAsNew(used, list, style, metrics, "\(label), \(list.name) rerendered")
            }
        }
    }

    /// The swap changes which typeface each line is set in under an open
    /// window; a row set in the old one must not carry it into the new list.
    func testARerenderAfterTheSwap_setsEachLineInItsNewTypeface() throws {
        let hanjiFirst = CandidateMetrics(fontSelection: .builtIn(.openHuninn), romanFontSelection: .builtIn(.system))
        let romanFirst = hanjiFirst.withHanjiLeads(false)
        let used = VerticalCandidatePanel(style: .tahoe, metrics: hanjiFirst)
        defer { used.orderOut(nil) }
        show(Self.lists[0], in: used)

        var swapped = List(name: "swapped", cells: Self.paired.map { CandidateCellContent(text: $0.annotation ?? "", annotation: $0.text) })
        swapped.selecting = 0
        XCTAssertTrue(used.adoptSwap(from: romanFirst))
        used.rerender(swapped.cells, selecting: 0)

        try assertDrawnAsNew(used, swapped, .tahoe, romanFirst, "swapped")
    }

    func testAnEmptyList_leavesNoRowsInTheWindow() {
        let used = VerticalCandidatePanel(style: .tahoe, metrics: TestFixtures.defaultCandidateMetrics)
        defer { used.orderOut(nil) }
        show(Self.lists[0], in: used)

        XCTAssertEqual(used.updateCandidates([]), .zero)

        XCTAssertTrue(TestFixtures.candidateCells(in: used).isEmpty)
        XCTAssertTrue(TestFixtures.descendants(of: used, as: CandidateSeparatorView.self).isEmpty)
    }

    /// A list read to its end builds a view per row; the next one keeps only
    /// what an opening needs.
    func testAListScrolledToItsEnd_doesNotLeaveItsViewsBehind() {
        let used = VerticalCandidatePanel(style: .tahoe, metrics: TestFixtures.defaultCandidateMetrics)
        defer { used.orderOut(nil) }
        let cells = WeakCells()
        autoreleasepool {
            show(List(name: "two hundred", cells: (0 ..< 5).flatMap { _ in Self.paired }), in: used)
            for _ in 0 ..< 200 {
                used.navigate(.down)
            }
            cells.add(from: used)
            XCTAssertEqual(cells.alive, 200)
            show(Self.lists[0], in: used)
        }
        XCTAssertLessThan(cells.alive, 50, "a few openings' worth, not the list's")
    }

    /// A typeface is unregistered only once nothing is set in it, and a hidden
    /// window the cache has already forgotten is not one removing it can find.
    func testForgettingTheCachedPanels_letsGoOfAHiddenWindowsCells() {
        clearSettingRestoredAtTeardown(SettingsStore.Keys.candidateLayout.name)
        let panel = CandidatePanel.symbolPicker
        let cells = WeakCells()
        autoreleasepool {
            panel.show(
                CandidateWindowContent(cells: Self.paired, slotKeySet: .bareKeys, leadCellIsUnkeyed: false),
                anchoredTo: caret, hostWindowLevel: 0, hostBundleIdentifier: nil, ownedBy: ComposingSessionToken(),
            )
            for window in NSApplication.shared.windows where window.isVisible {
                (window as? VerticalCandidatePanel).map(cells.add(from:))
            }
            panel.hideForHandover()
        }
        XCTAssertGreaterThan(cells.alive, 0, "a hidden window keeps its cells for the next list")

        autoreleasepool { panel.forgetCachedPanels() }

        XCTAssertEqual(cells.alive, 0)
    }

    /// The list on screen stays up when the typefaces move, and an in-place
    /// update sets its cells anew rather than in the faces they resolved.
    /// Hidden after that, it holds none of them either.
    func testARerenderAfterTheTypefacesMoved_fillsNoOldCell() {
        let used = VerticalCandidatePanel(style: .tahoe, metrics: TestFixtures.defaultCandidateMetrics)
        defer { used.orderOut(nil) }
        let cells = WeakCells()
        autoreleasepool {
            show(Self.lists[0], in: used)
            let old = TestFixtures.candidateCells(in: used)

            used.stopReusingCells()
            XCTAssertEqual(TestFixtures.candidateCells(in: used), old, "the list on screen is left alone")
            used.rerender(Self.paired)

            let new = TestFixtures.candidateCells(in: used)
            XCTAssertEqual(new.count, old.count)
            XCTAssertTrue(Set(new).isDisjoint(with: old))
            cells.add(from: used)
            used.clear()
        }
        XCTAssertEqual(cells.alive, 0)
    }

    // MARK: - Helpers

    private final class WeakCells {
        private let cells = NSHashTable<CandidateItemView>.weakObjects()

        @MainActor
        func add(from panel: VerticalCandidatePanel) {
            TestFixtures.candidateCells(in: panel).forEach(cells.add)
        }

        var alive: Int {
            autoreleasepool { cells.allObjects.count }
        }
    }

    private func forEachChrome(_ body: (CandidateWindowStyle, CandidateMetrics, String) throws -> Void) rethrows {
        for style in [CandidateWindowStyle.sequoia, .tahoe] {
            try body(style, TestFixtures.defaultCandidateMetrics, "\(style) native")
            try body(style, CandidateMetrics(appearance: Self.themed), "\(style) themed")
        }
    }

    private func show(_ list: List, in panel: CandidateBasePanel) {
        panel.slotKeySet = list.slotKeySet
        panel.leadCellIsUnkeyed = list.leadCellIsUnkeyed
        let size = panel.layout(list.cells, within: screen)
        panel.present(
            panelSize: size, anchoredTo: caret, within: screen, hostWindowLevel: 0, hostBundleIdentifier: nil,
        )
    }

    private func newPanel(
        showing list: List, _ style: CandidateWindowStyle, _ metrics: CandidateMetrics,
    ) -> VerticalCandidatePanel {
        let new = VerticalCandidatePanel(style: style, metrics: metrics)
        show(list, in: new)
        if let selecting = list.selecting {
            new.rerender(list.cells, selecting: selecting)
        }
        return new
    }

    private func assertDrawnAsNew(
        _ used: VerticalCandidatePanel, _ list: List, _ style: CandidateWindowStyle, _ metrics: CandidateMetrics, _ label: String,
        line: UInt = #line,
    ) throws {
        let new = newPanel(showing: list, style, metrics)
        defer { new.orderOut(nil) }
        XCTAssertEqual(used.frame, new.frame, "\(label): the window", line: line)
        XCTAssertEqual(used.selectedIndex, new.selectedIndex, label, line: line)
        used.contentView?.layoutSubtreeIfNeeded()
        new.contentView?.layoutSubtreeIfNeeded()
        let (drawn, expected) = try (rows(of: used), rows(of: new))
        XCTAssertFalse(expected.isEmpty, label, line: line)
        XCTAssertEqual(drawn.count, expected.count, "\(label): how many views", line: line)
        for (drawn, expected) in zip(drawn, expected) where drawn != expected {
            XCTFail("\(label): \(drawn) is not \(expected)", line: line)
        }
        XCTAssertEqual(try picture(of: used), try picture(of: new), "\(label): the picture", line: line)
    }

    /// Every view shown of the rows in the viewport, in tree order — which is also
    /// the order VoiceOver walks — with what it says and where it is.
    private func rows(of panel: CandidateBasePanel) throws -> [String] {
        func views(under view: NSView) -> [NSView] {
            // A label's own subviews are AppKit's, made when it draws.
            view is NSTextField ? [] : view.subviews.flatMap { [$0] + views(under: $0) }
        }
        let document = try document(of: panel)
        let visible = document.subviews.filter { $0.frame.intersects(document.visibleRect) }
        return visible.flatMap { [$0] + views(under: $0) }.filter { !$0.isHidden }.map { view in
            var line = "\(type(of: view)) \(view.frame) alpha \(view.alphaValue)"
            if let item = view as? CandidateItemView {
                line += " #\(item.absoluteIndex) highlighted \(item.isHighlighted) literal \(item.isLiteralCell)"
            }
            if let text = view as? NSTextField {
                line += " \(text.stringValue) \(text.font?.fontName ?? "") \(text.font?.pointSize ?? 0)"
            }
            return line
        }
    }

    private func picture(of panel: CandidateBasePanel) throws -> Data {
        let document = try document(of: panel)
        let visible = document.visibleRect
        let image = try XCTUnwrap(document.bitmapImageRepForCachingDisplay(in: visible))
        document.cacheDisplay(in: visible, to: image)
        return try XCTUnwrap(image.representation(using: .png, properties: [:]))
    }

    /// The rows without the scroller, which fades on its own clock.
    private func document(of panel: CandidateBasePanel) throws -> NSView {
        try XCTUnwrap(TestFixtures.descendants(of: panel, as: NSScrollView.self).first?.documentView)
    }
}
