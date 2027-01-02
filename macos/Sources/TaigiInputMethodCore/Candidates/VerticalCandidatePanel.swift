// The vertical layout: a scrolling column of rows, chords follow the viewport.

import AppKit

/// The scrolling vertical candidate window — MacishType's `MacishVerticalPanel`
/// (`references/MacishType/macos/MacishType/MacishCandidateWindow/
/// MacishVerticalPanel.swift`; MIT, © 2026 Luke Chang) with two departures:
///
/// - Width follows what the viewport has revealed, not the whole list.
///   Upstream estimates from the first page plus the three longest texts and
///   corrects to the full-list width on the first scroll; here the window is
///   as wide as the widest row the user has actually scrolled to, and grows
///   as wider rows come into view. The engine sorts low-frequency prefix
///   extensions to the tail, so a long one at row 30 must not widen the nine
///   rows the user sees. Within one list the window never shrinks back, so
///   scrolling up does not make it jitter (`widenForRevealedRows`).
/// - Rows are built for the viewport plus a small buffer as it moves
///   (`materialiseRows`), and their views are filled again for the next list
///   rather than made again. Building every row up front — up to two hundred
///   layer-backed views with three labels each, before the window is
///   presented — was a visible pause on every keystroke on a slower Mac, and
///   making a dozen new ones per key was still most of the key's time.
///
/// Upstream's column alignment IS kept — every row's annotation starts at the
/// same x — because this window shows two scripts per row.
///
/// What is kept, because it is the layout's behaviour: the scroll-anchored
/// slot numbering (the slot keys address the nine rows around the viewport
/// and move with it — undrawn here, see `CandidateItemView`), the half-row
/// bottom peek that shows there is more to scroll to, the scroller-style-aware
/// geometry, and Tahoe's separator treatment.
final class VerticalCandidatePanel: CandidateBasePanel {
    /// How many rows the window shows and the slot keys address — one per
    /// key, as many as the horizontal page holds.
    private var visibleRows: Int {
        slotKeySet.pageSize
    }

    /// Air between an overlay scroller and the text it would otherwise touch.
    private static let overlayScrollerGap: CGFloat = 2

    /// Rows built beyond each edge of the viewport, so a one-row step or a
    /// slow scroll never lands on a row that does not exist yet.
    private static let materialiseBuffer = 2

    private static let separatorHeight: CGFloat = 1

    private var cells: [CandidateCellContent] = []
    /// The widest `metrics.measurePrimaryWidth` / `metrics.annotationWidth`
    /// over the revealed rows (`revealRows`). Kept apart rather than summed per
    /// cell: the window is sized to the widest column plus the widest
    /// annotation, which need not be the same row (`resolveWidth`).
    private var widestPrimary: CGFloat = 0
    private var widestAnnotation: CGFloat = 0
    /// How many rows from the top the viewport has shown so far — the rows
    /// the width is measured over. Only ever grows within a list.
    private var revealedRows = 0
    /// The first row of the nine the slot keys currently address, derived
    /// from the scroll position — the slots renumber as the user scrolls.
    private var anchorRow = 0
    /// The content height all rows want; scrolling shrinks back toward it
    /// after a page jump temporarily grows the container.
    private var naturalContentHeight: CGFloat = 0
    /// Guards the scroll observer during rebuilds: a bounds-change fired by
    /// resizing the container mid-build would renumber a half-built row set.
    private var isBuildingLayout = false

    private let scrollView = NSScrollView()
    private let rowsContainer = PreparingRowsContainerView()
    /// The rows built so far, by absolute index — sparse, since rows are
    /// materialised as the viewport reaches them.
    private var itemViewsByRow: [Int: CandidateItemView] = [:]
    /// The separator under each built row, keyed by the row ABOVE it. Keyed
    /// rather than positional because the set is sparse: the Tahoe rule that
    /// hides the hairlines touching the selection asks by row.
    private var separatorViewsByRow: [Int: CandidateSeparatorView] = [:]
    /// The previous list's rows, still in the window: all of them during a
    /// rebuild, the opening ones while the window is hidden. Row r of the new
    /// list takes row r's views where they are; what no row took is detached
    /// when the rebuild ends (`detachRetiredRows`).
    private var retiredItemViews: [Int: CandidateItemView] = [:]
    private var retiredSeparatorViews: [Int: CandidateSeparatorView] = [:]
    /// Detached views the next new row is made from, at most one opening's
    /// worth: a list scrolled to its end must not leave hundreds behind.
    private var spareItemViews: [CandidateItemView] = []
    private var spareSeparatorViews: [CandidateSeparatorView] = []
    /// The metrics every view above was built at, which a cell bakes in: a
    /// list at other metrics takes none of them.
    private var builtMetrics: CandidateMetrics?
    /// False for good once `stopReusingCells` was called.
    private var reusesCells = true
    /// What every row of the current list renders at — resolved once per
    /// list by `rebuildRows`, read by every later materialisation. The row
    /// width is the rows container's.
    private var rowTrailingInset: CGFloat = 0
    private var rowPrimaryColumnWidth: CGFloat = 0

    override var allItemViews: [CandidateItemView] {
        Array(itemViewsByRow.values)
    }

    private var boundsObserver: (any NSObjectProtocol)?
    private var scrollerStyleObserver: (any NSObjectProtocol)?

    override var isEmpty: Bool {
        cells.isEmpty
    }

    override init(style: CandidateWindowStyle, metrics: CandidateMetrics) {
        super.init(style: style, metrics: metrics)

        scrollView.translatesAutoresizingMaskIntoConstraints = false
        scrollView.drawsBackground = false
        scrollView.hasVerticalScroller = true
        scrollView.hasHorizontalScroller = false
        scrollView.autohidesScrollers = true
        scrollView.scrollerStyle = NSScroller.preferredScrollerStyle
        scrollView.documentView = rowsContainer
        contentContainer.addSubview(scrollView)
        NSLayoutConstraint.activate([
            scrollView.topAnchor.constraint(equalTo: contentContainer.topAnchor),
            scrollView.leadingAnchor.constraint(equalTo: contentContainer.leadingAnchor),
            scrollView.trailingAnchor.constraint(equalTo: contentContainer.trailingAnchor),
            scrollView.bottomAnchor.constraint(equalTo: contentContainer.bottomAnchor),
        ])

        // Two hooks for a scroll, both synchronous, because a row the viewport
        // reaches must exist before the frame that shows it: responsive
        // scrolling pre-renders the overdraw region and asks the document view
        // to prepare it first (`prepareContent(in:)`), and the bounds
        // notification covers every scroll, programmatic ones included. A nil
        // queue delivers on the posting thread, which for a scroll is the main
        // thread — a hop through a `Task`, the pattern the accent observer
        // uses, would let a fast wheel paint a blank row first.
        rowsContainer.onPrepareContent = { [weak self] rect in
            self?.materialiseRows(coveringMinY: rect.minY, maxY: rect.maxY)
        }
        scrollView.contentView.postsBoundsChangedNotifications = true
        boundsObserver = NotificationCenter.default.addObserver(
            forName: NSView.boundsDidChangeNotification,
            object: scrollView.contentView,
            queue: nil,
        ) { [weak self] _ in
            MainActor.assumeIsolated {
                self?.scrollViewDidScroll()
            }
        }
        // Plugging in a mouse can flip the whole system from overlay to legacy
        // scrollers, which changes how much width the scroller costs.
        scrollerStyleObserver = NotificationCenter.default.addObserver(
            forName: NSScroller.preferredScrollerStyleDidChangeNotification,
            object: nil,
            queue: .main,
        ) { [weak self] _ in
            Task { @MainActor [weak self] in
                self?.handleScrollerStyleChange()
            }
        }
    }

    @MainActor deinit {
        if let boundsObserver {
            NotificationCenter.default.removeObserver(boundsObserver)
        }
        if let scrollerStyleObserver {
            NotificationCenter.default.removeObserver(scrollerStyleObserver)
        }
    }

    // MARK: - Content

    private var rowHeight: CGFloat {
        metrics.itemHeight + Self.separatorHeight
    }

    override func updateCandidates(_ newCells: [CandidateCellContent]) -> CGSize {
        cells = Array(newCells.prefix(Self.maxDisplayCandidates))
        selectedIndex = 0
        return rebuildRows()
    }

    /// Same list, new rendering: the rows are rebuilt for the new widths, and
    /// the selection stays on its absolute index, scrolled back into view.
    override func rerenderCandidates(_ newCells: [CandidateCellContent]) {
        guard !cells.isEmpty, !newCells.isEmpty else { return }
        let kept = selectedIndex
        cells = Array(newCells.prefix(Self.maxDisplayCandidates))
        replace(panelSize: rebuildRows())
        select(min(kept, cells.count - 1))
    }

    override func clear() {
        cells = []
        revealedRows = 0
        selectedIndex = 0
        anchorRow = 0
        // The opening rows stay in the window: the next list, a sentence's
        // first key, fills them where they are.
        retireRows()
        detachRetiredRows(from: openingRows)
        // Back to the top with no rows to build: the window can be shown again
        // before it is ordered out, and AppKit would prepare the next list's
        // rows where this one was scrolled to.
        scrollView.contentView.scroll(to: .zero)
        hide()
    }

    override func stopReusingCells() {
        reusesCells = false
        // A hidden window's opening rows; with a list up there are none.
        detachRetiredRows()
        dropSpareRows()
    }

    private func dropSpareRows() {
        spareItemViews = []
        spareSeparatorViews = []
    }

    // MARK: - Selection

    /// The `slot`-th key addresses the `visibleRows` rows starting at the
    /// viewport's anchor, so the chords follow what the user can see even
    /// though the slot numbers themselves are not drawn.
    override func candidateIndex(forSlot slot: Int) -> Int? {
        guard (0 ..< visibleRows).contains(slot) else { return nil }
        let index = anchorRow + slot
        return cells.indices.contains(index) ? index : nil
    }

    override func navigate(_ direction: CandidateNavigation) {
        guard !cells.isEmpty else { return }
        switch direction {
        case .up, .previousCandidate:
            select(max(selectedIndex - 1, 0))
        case .down, .nextCandidate:
            select(min(selectedIndex + 1, cells.count - 1))
        // A column has no candidate to the left or right, so the horizontal
        // keys page — backward and forward respectively, as upstream binds
        // them (`MacishVerticalPanel.swift:333-372`).
        case .right, .pageDown:
            jumpPage(by: 1)
        case .left, .pageUp:
            jumpPage(by: -1)
        }
    }

    /// Moves the selection a whole viewport, keeping it at the same visual
    /// row within it — the highlight stays put on screen while the list moves
    /// underneath, which is what a page key reads as. Clamps into the ends.
    private func jumpPage(by pages: Int) {
        let visualOffset = max(selectedIndex - anchorRow, 0)
        let targetAnchor = anchorRow + pages * visibleRows
        if targetAnchor >= 0, targetAnchor < cells.count {
            let target = min(targetAnchor + visualOffset, cells.count - 1)
            scrollRowToTop(targetAnchor)
            select(target)
        } else if pages < 0, anchorRow > 0 {
            // Less than a whole page above: anchor to the top but keep the
            // visual row, as upstream does (`MacishVerticalPanel.swift:355-359`)
            // — jumping the highlight to 0 would move it on screen.
            scrollRowToTop(0)
            select(min(visualOffset, cells.count - 1))
        } else {
            // No page left in that direction at all: land on that end.
            select(pages > 0 ? cells.count - 1 : 0)
        }
    }

    private func select(_ index: Int) {
        guard cells.indices.contains(index) else { return }
        selectedIndex = index
        ensureSelectionVisible()
        updateHighlights()
    }

    // MARK: - Layout

    private func rebuildRows() -> CGSize {
        isBuildingLayout = true
        defer { isBuildingLayout = false }

        anchorRow = 0
        retireRows()
        defer { detachRetiredRows() }
        builtMetrics = metrics
        guard !cells.isEmpty else { return .zero }

        let itemHeight = metrics.itemHeight
        let hasOverflow = cells.count > visibleRows

        // Height: `visibleRows` rows, plus half a row peeking when there is more — the
        // cut-off row is what says "scroll me".
        let visibleCount = min(cells.count, visibleRows)
        let bottomPeek: CGFloat = hasOverflow ? itemHeight / 2 : 0
        let windowHeight = CGFloat(visibleCount) * itemHeight
            + CGFloat(max(visibleCount - 1, 0)) * Self.separatorHeight
            + bottomPeek
        naturalContentHeight = CGFloat(cells.count) * itemHeight
            + CGFloat(max(cells.count - 1, 0)) * Self.separatorHeight
            + bottomPeek

        // Width: the rows the opening viewport shows set it; the rest join
        // as the viewport reaches them.
        revealedRows = 0
        widestPrimary = 0
        widestAnnotation = 0
        revealRows(upTo: rowsIntersectingViewport(minY: 0, height: windowHeight))
        let geometry = resolveWidth()
        rowsContainer.frame.size = NSSize(width: geometry.itemWidth, height: naturalContentHeight)
        rowTrailingInset = geometry.itemTrailing
        rowPrimaryColumnWidth = geometry.primaryColumnWidth

        scrollView.contentView.scroll(to: .zero)
        scrollView.reflectScrolledClipView(scrollView.contentView)
        // The viewport is back at the top, so the anchor is 0 and the digits
        // are drawn straight rather than through `updateRowNumbering`, whose
        // job is noticing that it MOVED. Decorated by the materialisation,
        // which is what builds the rows there are to decorate — called here
        // because the bounds observer is gated off during a rebuild.
        materialiseRowsAroundViewport()

        if hasOverflow, NSScroller.preferredScrollerStyle != .legacy {
            scrollView.flashScrollers()
        }
        return CGSize(width: geometry.windowWidth, height: windowHeight)
    }

    /// How many rows from the top a viewport of `height` at `minY`
    /// intersects — the peeking half row included, since its text is painted.
    private func rowsIntersectingViewport(minY: CGFloat, height: CGFloat) -> Int {
        min(Int(ceil((minY + height) / rowHeight)), cells.count)
    }

    /// Extends the revealed rows to the first `count`, measuring the new ones.
    private func revealRows(upTo count: Int) {
        for cell in cells[revealedRows ..< count] {
            widestPrimary = max(widestPrimary, metrics.measurePrimaryWidth(cell))
            widestAnnotation = max(widestAnnotation, metrics.annotationWidth(cell))
        }
        revealedRows = count
    }

    /// The widths every row of the current list renders at, from the revealed
    /// rows: the widest revealed candidate column plus the widest revealed
    /// annotation — which can come from different rows, since every row's
    /// annotation starts at the column's edge — floored at one slot and
    /// capped at what the screen leaves once the scroller has its share. A
    /// long phrase widens the window rather than truncating inside a fixed
    /// one; sizing to the widest single row truncated kuānn beside 汗 once
    /// 舅仔 / kǔ-á had widened the column.
    private func resolveWidth() -> (windowWidth: CGFloat, itemWidth: CGFloat, itemTrailing: CGFloat, primaryColumnWidth: CGFloat) {
        let scroller = scrollerLayout(hasOverflow: cells.count > visibleRows)
        let contentWidth = metrics.inlineColumnWidth(
            widestPrimary: widestPrimary,
            widestAnnotation: widestAnnotation,
            budget: maximumWindowWidth - scroller.allowance,
        )
        let geometry = scroller.geometry(contentWidth: contentWidth, naturalPadding: metrics.horizontalPadding)

        // Every row's annotation starts at the same x, which is what makes a
        // column of two-script rows readable rather than a ragged edge
        // (`MacishVerticalPanel.swift:119-131`). The widest revealed candidate
        // sets the column — clamped to what the capped window can actually
        // hold, since a column wider than the cell would push text past its
        // edge.
        let primaryColumnWidth = min(
            widestPrimary,
            metrics.maximumPrimaryColumnWidth(
                inCellWidth: geometry.itemWidth,
                trailingInset: geometry.itemTrailing,
            ),
        )
        return (geometry.windowWidth, geometry.itemWidth, geometry.itemTrailing, primaryColumnWidth)
    }

    /// The rows the viewport now shows join the revealed set; when that
    /// brought a wider row in, the built rows are re-laid at the new widths
    /// and the window grows in place. Runs before the materialisation so the
    /// rows built for the new viewport are built at the final widths.
    private func widenForRevealedRows() {
        let viewport = effectiveViewport
        let revealed = rowsIntersectingViewport(minY: viewport.minY, height: viewport.height)
        guard revealed > revealedRows else { return }
        revealRows(upTo: revealed)
        let geometry = resolveWidth()
        guard geometry.itemWidth != rowsContainer.frame.width
            || geometry.primaryColumnWidth != rowPrimaryColumnWidth
        else { return }
        rowsContainer.frame.size.width = geometry.itemWidth
        rowTrailingInset = geometry.itemTrailing
        rowPrimaryColumnWidth = geometry.primaryColumnWidth
        for item in itemViewsByRow.values {
            item.trailingInset = geometry.itemTrailing
            item.setPrimaryColumnWidth(geometry.primaryColumnWidth)
            item.frame.size.width = geometry.itemWidth
        }
        for separator in separatorViewsByRow.values {
            separator.frame.size.width = geometry.itemWidth
        }
        replace(panelSize: CGSize(width: geometry.windowWidth, height: frame.height))
    }

    /// What the scroller costs the window, and how the rows share it — from
    /// upstream (`MacishVerticalPanel.swift:283-300`): legacy scrollers get
    /// their own column outside the rows so rounded corners are not clipped;
    /// overlay scrollers float over a widened trailing inset so text stays
    /// clear. Either way the window is `contentWidth + allowance` wide.
    private struct ScrollerLayout {
        /// What the scroller costs the window on top of its content.
        let allowance: CGFloat
        /// Whether the rows run under the scroller (overlay) or stop short of
        /// its column (legacy).
        let rowsSpanAllowance: Bool

        func geometry(
            contentWidth: CGFloat,
            naturalPadding: CGFloat,
        ) -> (windowWidth: CGFloat, itemWidth: CGFloat, itemTrailing: CGFloat) {
            let windowWidth = contentWidth + allowance
            guard rowsSpanAllowance else { return (windowWidth, contentWidth, naturalPadding) }
            return (windowWidth, windowWidth, naturalPadding + allowance)
        }
    }

    /// The scroller's share of the window, resolved from ONE read of the
    /// preferred style — the allowance and the geometry that spends it cannot
    /// disagree about which style is on. Resolved before the content width is
    /// chosen, so the two together stay inside the screen's budget.
    private func scrollerLayout(hasOverflow: Bool) -> ScrollerLayout {
        guard hasOverflow else { return ScrollerLayout(allowance: 0, rowsSpanAllowance: false) }
        guard NSScroller.preferredScrollerStyle != .legacy else {
            return ScrollerLayout(allowance: currentScrollerWidth, rowsSpanAllowance: false)
        }
        return ScrollerLayout(
            allowance: max(0, currentScrollerWidth + Self.overlayScrollerGap - metrics.horizontalPadding),
            rowsSpanAllowance: true,
        )
    }

    private func yForRow(_ row: Int) -> CGFloat {
        CGFloat(row) * rowHeight
    }

    // MARK: - Materialisation

    /// Builds whichever rows the viewport now reaches that do not exist yet.
    private func materialiseRowsAroundViewport() {
        let viewport = effectiveViewport
        materialiseRows(coveringMinY: viewport.minY, maxY: viewport.maxY)
    }

    /// The clip view's bounds — or, before the window is presented and the
    /// clip view has no size, the `visibleRows` rows the window opens on.
    private var effectiveViewport: NSRect {
        var viewport = scrollView.contentView.bounds
        viewport.size.height = max(viewport.height, CGFloat(visibleRows) * rowHeight)
        return viewport
    }

    /// Builds the rows under `minY ... maxY` of the rows container — plus
    /// `materialiseBuffer` beyond each edge — that do not exist yet, and
    /// decorates the list if it built any. Decorations and highlights are
    /// re-applied here because `updateRowNumbering` returns early when the
    /// anchor has not moved, which is exactly the case for a row that scrolled
    /// into an already-numbered viewport.
    private func materialiseRows(coveringMinY minY: CGFloat, maxY: CGFloat) {
        guard !cells.isEmpty else { return }
        let firstRow = max(Int(floor(minY / rowHeight)) - Self.materialiseBuffer, 0)
        let lastRow = min(
            Int(floor(maxY / rowHeight)) + Self.materialiseBuffer,
            cells.count - 1,
        )
        guard firstRow <= lastRow else { return }
        let missingRows = (firstRow ... lastRow).filter { itemViewsByRow[$0] == nil }
        guard !missingRows.isEmpty else { return }
        missingRows.forEach(materialiseRow)
        refreshCellDecorations()
        updateHighlights()
    }

    private func materialiseRow(_ row: Int) {
        let itemHeight = metrics.itemHeight
        let itemWidth = rowsContainer.bounds.width
        let item = itemView(forRow: row)
        item.absoluteIndex = row
        item.highlightColor = highlightColor
        item.trailingInset = rowTrailingInset
        item.setPrimaryColumnWidth(rowPrimaryColumnWidth)
        item.configure(cells[row])
        item.frame = NSRect(x: 0, y: yForRow(row), width: itemWidth, height: itemHeight)
        itemViewsByRow[row] = item

        guard row + 1 < cells.count else { return }
        let separator = separatorView(forRow: row)
        separator.horizontalInset = style == .tahoe ? metrics.tahoeSeparatorInset : 0
        separator.frame = NSRect(
            x: 0, y: yForRow(row) + itemHeight,
            width: itemWidth, height: Self.separatorHeight,
        )
        separatorViewsByRow[row] = separator
    }

    /// A cell in the window for `row` to fill, not highlighted: the one
    /// already there, a spare, or a new one.
    private func itemView(forRow row: Int) -> CandidateItemView {
        let item = retiredItemViews.removeValue(forKey: row) ?? spareItemViews.popLast() ?? makeItemView()
        item.isHighlighted = false
        if item.superview == nil {
            rowsContainer.addSubview(item)
        }
        return item
    }

    private func makeItemView() -> CandidateItemView {
        let item = CandidateItemView(style: style, metrics: metrics)
        item.onClick = { [weak self, weak item] in
            guard let self, let item else { return }
            select(item.absoluteIndex)
        }
        return item
    }

    private func separatorView(forRow row: Int) -> CandidateSeparatorView {
        let separator = retiredSeparatorViews.removeValue(forKey: row)
            ?? spareSeparatorViews.popLast() ?? CandidateSeparatorView()
        if separator.superview == nil {
            rowsContainer.addSubview(separator)
        }
        return separator
    }

    /// Takes the rows out of the list, leaving their views in the window for
    /// the next one to fill.
    private func retireRows() {
        retiredItemViews.merge(itemViewsByRow) { _, current in current }
        itemViewsByRow = [:]
        retiredSeparatorViews.merge(separatorViewsByRow) { _, current in current }
        separatorViewsByRow = [:]
        guard !reusesCells || builtMetrics != metrics else { return }
        detachRetiredRows()
        dropSpareRows()
    }

    /// The most rows a list opens with.
    private var openingRows: Int {
        visibleRows + 1 + Self.materialiseBuffer
    }

    /// Takes the views no row filled, from `firstRow` down, out of the window,
    /// keeping as spares what the next list can use.
    private func detachRetiredRows(from firstRow: Int = 0) {
        let items = retiredItemViews.filter { $0.key >= firstRow }
        let separators = retiredSeparatorViews.filter { $0.key >= firstRow }
        items.values.forEach { $0.removeFromSuperview() }
        separators.values.forEach { $0.removeFromSuperview() }
        if reusesCells {
            spareItemViews = Array((spareItemViews + items.values).prefix(openingRows))
            spareSeparatorViews = Array((spareSeparatorViews + separators.values).prefix(openingRows))
        }
        retiredItemViews = retiredItemViews.filter { $0.key < firstRow }
        retiredSeparatorViews = retiredSeparatorViews.filter { $0.key < firstRow }
    }

    // MARK: - Scrolling

    private func scrollViewDidScroll() {
        guard !isBuildingLayout else { return }
        // Shrink the container back toward its natural height after a page
        // jump grew it — growing is `scrollRowToTop`'s alone.
        let viewport = scrollView.contentView.bounds
        let neededHeight = viewport.origin.y + viewport.height
        let targetHeight = max(naturalContentHeight, neededHeight)
        if targetHeight < rowsContainer.frame.height {
            rowsContainer.frame.size.height = targetHeight
        }
        widenForRevealedRows()
        materialiseRowsAroundViewport()
        updateRowNumbering()
    }

    private func scrollRowToTop(_ row: Int) {
        let targetY = yForRow(max(row, 0))
        // A jump near the end may need more container than the rows fill, so
        // the anchor row can still reach the top.
        let neededHeight = targetY + scrollView.contentView.bounds.height
        if neededHeight > rowsContainer.frame.height {
            rowsContainer.frame.size.height = neededHeight
        }
        scrollView.contentView.scroll(to: NSPoint(x: 0, y: targetY))
        scrollView.reflectScrolledClipView(scrollView.contentView)
    }

    private func ensureSelectionVisible() {
        let itemHeight = metrics.itemHeight
        let rowTop = yForRow(selectedIndex)
        let rowBottom = rowTop + itemHeight
        let viewport = scrollView.contentView.bounds

        if rowTop < viewport.minY {
            scrollView.contentView.scroll(to: NSPoint(x: 0, y: rowTop))
            scrollView.reflectScrolledClipView(scrollView.contentView)
        } else if rowBottom > viewport.maxY {
            let maxScrollY = rowsContainer.frame.height - viewport.height
            // Half a row deeper than strictly needed, so the next row peeks
            // and the list does not look like it ends at the selection.
            let targetY = min(rowBottom + itemHeight / 2 - viewport.height, maxScrollY)
            scrollView.contentView.scroll(to: NSPoint(x: 0, y: max(targetY, 0)))
            scrollView.reflectScrolledClipView(scrollView.contentView)
        }
        updateRowNumbering()
    }

    // MARK: - Numbering & highlights

    private func updateRowNumbering() {
        let scrollOffset = max(scrollView.contentView.bounds.origin.y, 0)
        // Half-row bias: the row MOSTLY on screen is the one the chord names.
        let newAnchor = max(Int(floor((scrollOffset + rowHeight / 2) / rowHeight)), 0)
        guard newAnchor != anchorRow else { return }
        anchorRow = newAnchor
        // The digits are the anchor made visible: the nine rows a chord can
        // reach are the nine the viewport shows (`MacishVerticalPanel.swift:
        // 335-357`). Rows outside it keep their slot — the column the
        // candidates align on is one width all the way down — and draw
        // nothing in it.
        refreshCellDecorations()
    }

    private func updateHighlights() {
        for item in itemViewsByRow.values {
            item.isHighlighted = item.absoluteIndex == selectedIndex
        }
        guard style == .tahoe else { return }
        // Tahoe suppresses the hairlines touching the selection pill — the
        // pill supplies the row's edges (`MacishVerticalPanel.swift:430-437`).
        for (rowAbove, separator) in separatorViewsByRow {
            let touchesSelection = rowAbove == selectedIndex - 1 || rowAbove == selectedIndex
            separator.alphaValue = touchesSelection ? 0 : 1
        }
    }

    // MARK: - Chrome

    private func handleScrollerStyleChange() {
        scrollView.scrollerStyle = NSScroller.preferredScrollerStyle
        guard isVisible, !cells.isEmpty else { return }
        replace(panelSize: rebuildRows())
        // The rebuild scrolled back to the top; the selection survives it, so
        // bring its row back on screen — a Space against an off-screen
        // highlight would commit a candidate the user cannot see.
        ensureSelectionVisible()
    }
}

/// The rows' document view: flipped like every row container, and the seam
/// responsive scrolling prepares ahead through — AppKit asks it for the
/// overdraw region before the scroll that reveals it, which is where the rows
/// under that region get built.
private final class PreparingRowsContainerView: FlippedContainerView {
    var onPrepareContent: ((NSRect) -> Void)?

    override func prepareContent(in rect: NSRect) {
        onPrepareContent?(rect)
        super.prepareContent(in: rect)
    }
}
