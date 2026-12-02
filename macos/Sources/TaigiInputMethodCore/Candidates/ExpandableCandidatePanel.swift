// The expandable layouts: a row or a column that unfolds into a column-aligned grid.

import AppKit

/// The expandable candidate window — MacishType's signature layout
/// (`references/MacishType/macos/MacishType/MacishCandidateWindow/
/// MacishHorizontalExpandablePanel.swift`; MIT, © 2026 Luke Chang): a single
/// packed row with a chevron, which unfolds in place into a column-quantized
/// grid when the user asks for more. The vertical expandable layout
/// (USER 2026-10-31) is the same window collapsed into the vertical list's
/// first page instead (`Axis.column`).
///
/// Ported with upstream's defaults baked in — wider expanded columns
/// (`pageSize - pageSize/3` = six), five visible grid rows, no move-on-expand
/// — and with the suspended-selection paths dropped like the other layouts.
/// The grid geometry lives in `ExpandedGridLayout`; the collapsed row is the
/// first page of the same packing the horizontal layout uses. The animated
/// unfold is kept: it is what tells the user the grid IS the list they were
/// looking at, grown — not a different window. The column unfolds to the
/// right at its own height (USER 2026-10-31) into paged nine-row columns,
/// up to three a page — Microsoft Bopomofo's shape (USER 2026-11-08), twin
/// of `taigi-desktop-core` `ExpandableListModel`'s column axis.
final class ExpandableCandidatePanel: CandidateBasePanel {
    /// Under a row, how many grid rows show before the expanded window
    /// scrolls; a column pages at its own height instead.
    private static let maxVisibleRows = 5
    /// How many columns an unfolded row's grid divides into: two thirds of a page.
    private static let rowGridColumnCount = HorizontalPageLayout.pageSize - HorizontalPageLayout.pageSize / 3
    /// How many columns an unfolded column shows at once at most — a third of
    /// a page, Microsoft Bopomofo's three.
    private static let columnsPerPage = HorizontalPageLayout.pageSize / 3
    /// The unfold's duration: quicker than upstream's measured 0.183 s, so the
    /// grid never reads as a wait (USER 2026-11-08). Twin of
    /// `ExpandableListModel::ANIMATION_DURATION_SECONDS`.
    private static let animationDuration: TimeInterval = 0.13
    private static let separatorHeight: CGFloat = 1

    enum DisplayMode {
        case collapsed
        case expanded
    }

    /// Which way the collapsed list runs — twin of `taigi-desktop-core`
    /// `ExpandableAxis`. Both unfold into the same grid; the axis decides the
    /// collapsed shape and which arrow unfolds it.
    enum Axis {
        /// One packed row, the chevron at its right (Expandable).
        case row
        /// The first page stacked as a column, the chevron column at its right
        /// (Vertical Expandable).
        case column

        /// The arrows along the collapsed list, which walk it, and the one
        /// across it — `↓` under a row, `→` beside a column — which unfolds it.
        var arrows: (forward: CandidateNavigation, backward: CandidateNavigation, unfold: CandidateNavigation) {
            switch self {
            case .row: (.right, .left, .down)
            case .column: (.down, .up, .right)
            }
        }

        /// Points the chevron the way the list unfolds.
        var chevronSymbolName: String {
            switch self {
            case .row: "chevron.down"
            case .column: "chevron.right"
            }
        }

        /// Whether the grid's first row reuses the collapsed cells. A row's
        /// cells glide into it; a column's are aligned to its own page's
        /// candidate column, while the grid's is measured over the whole
        /// list, so the grid builds every row.
        var reusesCollapsedCellsInGrid: Bool {
            self == .row
        }
    }

    let axis: Axis

    private var cells: [CandidateCellContent] = []
    private var measuredWidths: [CGFloat] = []
    /// Readable from outside because it is the observable half of what a
    /// navigation key did: one keystroke can both move the selection and open
    /// the grid.
    private(set) var displayMode: DisplayMode = .collapsed
    /// The collapsed cells: the row's first page of the horizontal packing,
    /// or the column's first page, every slot the column's one width.
    private var collapsedSlots: [HorizontalPageLayout.Slot] = []
    /// The width a collapsed row that overflows is packed to. The row pads up
    /// to it, so the window keeps one width from page to page and list to list
    /// instead of tracking each first page's text — the horizontal layout's
    /// rule (`HorizontalCandidatePanel.rebuildVisiblePage`). Zero for a column.
    private var collapsedPageBudget: CGFloat = 0
    /// Row: the whole list, row-major. Column: the selected page only,
    /// transposed into visual rows (`ExpandedGridLayout.columnMajorPage`).
    private var grid = ExpandedGridLayout(rows: [], columnCount: 1)
    private var isGridBuilt = false
    private var expandedColumnWidth: CGFloat = 0
    /// Six under a row; beside a column, the columns a page shows — the same
    /// on every page, so paging never resizes the window.
    private var expandedColumnCount = rowGridColumnCount
    /// The candidate column width every unfolded column's annotations start
    /// after; nil for a row, whose grid cells keep their scripts inline.
    private var expandedPrimaryColumnWidth: CGFloat?

    private let scrollView = NSScrollView()
    private let rowsContainer = FlippedContainerView()
    /// Cells of the collapsed list. Under a row, in the expanded mode the ones
    /// that also live on the grid's first row stay (animated into their
    /// column frames); the rest — the "overflow" — fade out, and duplicates of
    /// them exist in `expandedItemViews` on later rows. A column's all hide.
    private var row0ItemViews: [CandidateItemView] = []
    /// Cells of the grid's rows from `gridRowsBuiltFrom` on, built on the
    /// first expand of each list.
    private var expandedItemViews: [CandidateItemView] = []

    /// Both lists: expanded, the grid's later rows are numbered too.
    override var allItemViews: [CandidateItemView] {
        row0ItemViews + expandedItemViews
    }

    private var separatorViews: [CandidateSeparatorView] = []
    private var chevronView: CandidateChevronView!
    /// Sequoia's expanded selection: a translucent bar under the selected
    /// row. Tahoe highlights per cell instead, like the other layouts.
    private var rowHighlightView: CandidateRowHighlightView?

    private var isAnimating = false
    private var scrollerStyleObserver: (any NSObjectProtocol)?

    override var isEmpty: Bool {
        cells.isEmpty
    }

    init(style: CandidateWindowStyle, metrics: CandidateMetrics, axis: Axis = .row) {
        self.axis = axis
        super.init(style: style, metrics: metrics)

        scrollView.translatesAutoresizingMaskIntoConstraints = false
        scrollView.drawsBackground = false
        scrollView.hasVerticalScroller = false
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

        if style == .sequoia {
            let highlight = CandidateRowHighlightView(colors: metrics.appearance.colors)
            rowsContainer.addSubview(highlight)
            rowHighlightView = highlight
        }

        chevronView = CandidateChevronView(
            style: style,
            metrics: metrics,
            symbolName: axis.chevronSymbolName,
        )
        chevronView.onClick = { [weak self] in
            guard let self, !isAnimating else { return }
            switch displayMode {
            case .collapsed where hasOverflow:
                expand(animated: true)
            // An unfolded column's chevron turns to its next page.
            case .expanded where isPaged:
                navigate(.pageDown)
            default:
                break
            }
        }
        rowsContainer.addSubview(chevronView)

        // The expanded window's width reserves room for the current scroller
        // style; an overlay↔legacy flip (plugging in a mouse) changes that
        // cost, so the frame is recomputed like the vertical layout's.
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
        if let scrollerStyleObserver {
            NotificationCenter.default.removeObserver(scrollerStyleObserver)
        }
    }

    private func handleScrollerStyleChange() {
        scrollView.scrollerStyle = NSScroller.preferredScrollerStyle
        // A column pages instead of scrolling, so its width owes the scroller nothing.
        guard axis == .row, isVisible, displayMode == .expanded, !cells.isEmpty, !isAnimating else { return }
        // The new style's scroller costs the grid a different share of the
        // screen budget, so the grid is computed again BEFORE the relayout:
        // laying the old columns out against a narrower window would push the
        // right-hand one past the frame the positioning clamps to.
        rebuildGrid()
        replace(panelSize: layoutForMode())
        ensureSelectedRowVisible()
    }

    // MARK: - Content

    private var itemHeight: CGFloat {
        metrics.itemHeight
    }

    private var rowHeight: CGFloat {
        itemHeight + Self.separatorHeight
    }

    /// Whether the list holds more than the collapsed list shows — what the
    /// chevron, the paging-edge corner and the expand paths all key on.
    private var hasOverflow: Bool {
        cells.count > collapsedSlots.count
    }

    private var gridWidth: CGFloat {
        expandedColumnWidth * CGFloat(expandedColumnCount)
    }

    /// The candidates one page of an unfolded column holds; nil for a row, or
    /// before the grid has resolved how many columns a page shows.
    private var pageSpan: Int? {
        axis == .column && isGridBuilt ? columnPageSpan : nil
    }

    private var columnPageSpan: Int {
        expandedColumnCount * rowsPerColumn
    }

    /// An unfolded column's height in candidates: one page of the list, one
    /// per slot key.
    private var rowsPerColumn: Int {
        slotKeySet.pageSize
    }

    /// Whether an unfolded column pages at all — what reserves its chevron
    /// column, on every page alike.
    private var isPaged: Bool {
        pageSpan.map { cells.count > $0 } ?? false
    }

    /// Whether an unfolded column has a page after the selection's — while
    /// it does, the reserved chevron column draws its `›`.
    private var hasNextPage: Bool {
        pageSpan.map { (selectedIndex / $0 + 1) * $0 < cells.count } ?? false
    }

    /// The grid's total width, for the tests that pin what a long candidate
    /// does to it — the panel itself renders the grid rather than reporting it.
    var expandedGridWidthForTesting: CGFloat {
        gridWidth
    }

    /// The chevron's reserved width — what the collapsed list is sized around
    /// and lays the chevron out at.
    private var chevronWidth: CGFloat {
        chevronView.intrinsicContentSize.width
    }

    /// The grid's column width: the full-page row the collapsed mode packs to,
    /// widened until the longest candidate fits a full row of columns, and
    /// capped by what the screen leaves once the scroller has its share.
    ///
    /// Widening the columns rather than letting a cell span more of them is
    /// what keeps the grid a grid: every row still divides into
    /// `rowGridColumnCount` columns, so the rows line up under each other.
    /// The scroller's width is reserved whether or not the grid ends up
    /// scrolling, since the row count follows from the column width and a
    /// budget that changed with it would not settle.
    private func resolvedExpandedColumnWidth() -> CGFloat {
        let baseline = HorizontalPageLayout.rowBudget(slotWidth: metrics.baseWidth, pageSize: slotKeySet.pageSize)
        let budget = maximumWindowWidth - currentScrollerWidth
        let widest = measuredWidths.max() ?? 0
        let narrowest = metrics.baseWidth * CGFloat(Self.rowGridColumnCount)
        let width = min(max(baseline, widest), max(narrowest, budget))
        return width / CGFloat(Self.rowGridColumnCount)
    }

    /// The unfolded column's shared width — measured over the whole list so
    /// it holds still while paging, never narrower than the collapsed column
    /// so column 0 does not shrink as it unfolds — the candidate column its
    /// annotations start after, and how many columns a page shows: up to
    /// `columnsPerPage`, as many as the screen fits beside the chevron,
    /// never more than the list fills. Twin of `ExpandableListModel::
    /// expanded_columns`.
    private func resolvedExpandedColumns() -> (columnWidth: CGFloat, columnCount: Int, primaryColumnWidth: CGFloat) {
        let (alignedWidth, primaryColumnWidth) = alignedColumn(over: cells[...], chrome: chevronWidth)
        let width = max(alignedWidth, collapsedSlots.first?.width ?? 0)
        let columns = (cells.count + rowsPerColumn - 1) / rowsPerColumn
        func fit(chrome: CGFloat) -> Int {
            let fit = max(Int(((maximumWindowWidth - chrome) / width).rounded(.down)), 1)
            return max(min(Self.columnsPerPage, fit, columns), 1)
        }
        // A list that fits one page needs no chevron column to make room for.
        let unpaged = fit(chrome: 0)
        let columnCount = unpaged >= columns ? unpaged : fit(chrome: chevronWidth)
        return (width, columnCount, primaryColumnWidth)
    }

    override func updateCandidates(_ newCells: [CandidateCellContent]) -> CGSize {
        cells = Array(newCells.prefix(Self.maxDisplayCandidates))
        measuredWidths = cells.map(metrics.measureWidth)
        selectedIndex = 0
        return rebuildCollapsed()
    }

    /// Same list, new rendering (the Hanji/romanization swap). The window lays out for
    /// the new widths and comes back in the mode it was already in.
    ///
    /// The mode is remembered rather than re-derived from the selection: a
    /// grid that folded to its row and unfolded again would spend a visible
    /// frame one row tall and then play the unfold, which reads as the
    /// window blinking rather than its text changing (USER 2026-08-23). The
    /// relayout runs through `rebuildCollapsed`, which resets the mode as a
    /// side effect of tearing the cells down, so the answer is taken before it
    /// and restored after — with `animated: false`, so the swap commits
    /// exactly one frame. A selection the rebuilt collapsed list cannot show
    /// opens the grid the same way, and the genuine `↓` / chevron expansion
    /// keeps its animation.
    override func rerenderCandidates(_ newCells: [CandidateCellContent]) {
        guard !cells.isEmpty, !newCells.isEmpty else { return }
        let kept = selectedIndex
        let wasExpanded = displayMode == .expanded
        cells = Array(newCells.prefix(Self.maxDisplayCandidates))
        measuredWidths = cells.map(metrics.measureWidth)
        let collapsedSize = rebuildCollapsed()
        selectedIndex = min(kept, cells.count - 1)

        guard wasExpanded || selectedIndex >= collapsedSlots.count else {
            replace(panelSize: collapsedSize)
            updateHighlights()
            return
        }
        expand(animated: false)
    }

    override func clear() {
        stopFrameAnimation()
        transition = nil
        isAnimating = false
        cells = []
        measuredWidths = []
        selectedIndex = 0
        displayMode = .collapsed
        collapsedSlots = []
        isGridBuilt = false
        removeAllItemViews()
        hide()
    }

    /// Tears everything down and lays the collapsed list out fresh — the shape
    /// every new list starts in, whatever mode the previous list ended in.
    private func rebuildCollapsed() -> CGSize {
        stopFrameAnimation()
        // Dropped with the animation: a retained transition would keep strong
        // references to the removed cells until the next mode change.
        transition = nil
        isAnimating = false
        displayMode = .collapsed
        isGridBuilt = false
        removeAllItemViews()
        rowHighlightView?.alphaValue = 0
        guard !cells.isEmpty else { return .zero }

        // The column's rows share one candidate column, which every
        // annotation starts after — the vertical list's alignment.
        let primaryColumnWidth: CGFloat?
        switch axis {
        case .row:
            collapsedSlots = packedCollapsedRow()
            primaryColumnWidth = nil
        case .column:
            (collapsedSlots, primaryColumnWidth) = stackedCollapsedColumn()
        }
        for slot in collapsedSlots {
            let item = makeItem(candidateIndex: slot.candidateIndex)
            if let primaryColumnWidth {
                item.setPrimaryColumnWidth(primaryColumnWidth)
            }
            row0ItemViews.append(item)
        }
        chevronView.setContentAlpha(1)
        chevronView.alphaValue = 1
        let windowSize = rebuildCollapsedFrames()
        updateHighlights()

        scrollView.hasVerticalScroller = false
        scrollView.contentView.scroll(to: .zero)
        scrollView.reflectScrolledClipView(scrollView.contentView)
        return windowSize
    }

    /// The collapsed row: the first page of the horizontal packing. The
    /// chevron only shows when the row cannot hold the whole list, so the
    /// packing reserves its width only when it will really be there.
    private func packedCollapsedRow() -> [HorizontalPageLayout.Slot] {
        let layout = HorizontalPageLayout.pack(
            widths: measuredWidths,
            slotWidth: metrics.baseWidth,
            windowBudget: maximumWindowWidth,
            chromeWidth: chevronWidth,
            pageSize: slotKeySet.pageSize,
        )
        collapsedPageBudget = layout.pageBudget
        return layout.pages.first ?? []
    }

    /// The collapsed column: the first page stacked, sized as the vertical
    /// list sizes itself (`CandidateMetrics.inlineColumnWidth`), its budget
    /// less the chevron column when there is one, with the candidate column
    /// its rows align on. Twin of `ExpandableListModel::collapsed_column`.
    private func stackedCollapsedColumn() -> (slots: [HorizontalPageLayout.Slot], primaryColumnWidth: CGFloat) {
        let page = cells.prefix(rowsPerColumn)
        let chrome = cells.count > page.count ? chevronWidth : 0
        let (width, primaryColumnWidth) = alignedColumn(over: page, chrome: chrome)
        let slots = page.indices.map { HorizontalPageLayout.Slot(candidateIndex: $0, width: width) }
        return (slots, primaryColumnWidth)
    }

    /// One column sized as the vertical list sizes itself: the widest
    /// candidate column plus the widest annotation, floored at one slot and
    /// capped by the screen less `chrome`. Answers the cell width and the
    /// candidate column width every annotation starts after. Twin of
    /// `ExpandableListModel::aligned_column`.
    private func alignedColumn(
        over column: ArraySlice<CandidateCellContent>,
        chrome: CGFloat,
    ) -> (width: CGFloat, primaryColumnWidth: CGFloat) {
        let widestPrimary = column.map { metrics.measurePrimaryWidth($0) }.max() ?? 0
        let width = metrics.inlineColumnWidth(
            widestPrimary: widestPrimary,
            widestAnnotation: column.map { metrics.annotationWidth($0) }.max() ?? 0,
            budget: maximumWindowWidth - chrome,
        )
        // Clamped to what the capped cell can hold, as the vertical list
        // clamps it: a column wider than the cell pushes text past its edge.
        let primaryColumnWidth = min(
            widestPrimary,
            metrics.maximumPrimaryColumnWidth(inCellWidth: width, trailingInset: metrics.horizontalPadding),
        )
        return (width, primaryColumnWidth)
    }

    private func makeItem(candidateIndex: Int) -> CandidateItemView {
        let item = CandidateItemView(style: style, metrics: metrics)
        item.absoluteIndex = candidateIndex
        item.highlightColor = highlightColor
        item.configure(cells[candidateIndex])
        item.onClick = { [weak self, weak item] in
            guard let self, let item, !isAnimating else { return }
            select(item.absoluteIndex)
        }
        rowsContainer.addSubview(item, positioned: .above, relativeTo: rowHighlightView)
        return item
    }

    // MARK: - Selection

    /// The `⌃(slot+1)` chords address the row the selection is on — the
    /// collapsed row, or the selected grid row. One row at a time, so a chord
    /// always names exactly one candidate. Beside a column they address the
    /// selected column, never past its ninth cell into the next one.
    override func candidateIndex(forSlot slot: Int) -> Int? {
        switch displayMode {
        case .collapsed:
            guard collapsedSlots.indices.contains(slot) else { return nil }
            return collapsedSlots[slot].candidateIndex
        // The grid holds one page, so its rows end at the column's foot.
        case .expanded where axis == .column:
            guard let (_, keyed) = grid.position(of: selectedIndex),
                  grid.rows.indices.contains(slot) else { return nil }
            return grid.rows[slot].first { $0.columnStart == keyed.columnStart }?.candidateIndex
        case .expanded:
            guard let (rowIndex, _) = grid.position(of: selectedIndex),
                  grid.rows[rowIndex].indices.contains(slot) else { return nil }
            return grid.rows[rowIndex][slot].candidateIndex
        }
    }

    override func navigate(_ direction: CandidateNavigation) {
        guard !cells.isEmpty, !isAnimating else { return }
        switch displayMode {
        case .collapsed:
            navigateCollapsed(direction)
        case .expanded:
            navigateExpanded(direction)
        }
    }

    private func navigateCollapsed(_ direction: CandidateNavigation) {
        let arrows = axis.arrows
        switch direction {
        case .nextCandidate, arrows.forward:
            let target = selectedIndex + 1
            guard target < cells.count else { return }
            // Walking off the list's end both expands AND lands on the next
            // candidate — upstream's `shouldMoveOnExpand` is always true for
            // `→` (`MacishHorizontalExpandablePanel.swift:627-692`); an expand
            // that kept the old selection would eat one keypress.
            select(target)
        case .previousCandidate, arrows.backward:
            select(max(selectedIndex - 1, 0))
        case .pageDown:
            if hasOverflow {
                expand(animated: true)
            }
        case arrows.unfold:
            guard hasOverflow else { return }
            // `→` beside a column steps into the next column as it unfolds
            // it, the way walking off the foot lands past it.
            if axis == .column {
                selectedIndex = min(selectedIndex + rowsPerColumn, cells.count - 1)
            }
            expand(animated: true)
        default:
            break
        }
    }

    /// An unfolded column's keys, by index arithmetic: `↑` / `↓` walk the
    /// list down each column and on into the next, `←` / `→` step a column
    /// keeping the row, PageUp / PageDown a page keeping the cell's place.
    /// `←` in the first column, `↑` on the first candidate and PageUp on the
    /// first page fold the window. Twin of `ExpandableListModel::
    /// navigate_expanded_columns`.
    private func navigateExpandedColumns(_ direction: CandidateNavigation, pageSpan: Int) {
        let index = selectedIndex
        let last = cells.count - 1
        let rows = rowsPerColumn
        switch direction {
        case .down, .nextCandidate:
            if index < last {
                select(index + 1)
            }
        case .up:
            if index > 0 {
                select(index - 1)
            } else {
                collapse(animated: true)
            }
        // Never folds, like the row's: the key's label says "previous candidate".
        case .previousCandidate:
            if index > 0 {
                select(index - 1)
            }
        case .right:
            if (index / rows + 1) * rows <= last {
                select(min(index + rows, last))
            }
        case .left:
            if index >= rows {
                select(index - rows)
            } else {
                collapse(animated: true)
            }
        case .pageDown:
            if (index / pageSpan + 1) * pageSpan <= last {
                select(min(index + pageSpan, last))
            }
        case .pageUp:
            if index >= pageSpan {
                select(index - pageSpan)
            } else {
                collapse(animated: true)
            }
        }
    }

    private func navigateExpanded(_ direction: CandidateNavigation) {
        if let pageSpan {
            navigateExpandedColumns(direction, pageSpan: pageSpan)
            return
        }
        // A row's keys from here on: the grid's own geometry and its scroll.
        switch direction {
        case .right, .nextCandidate:
            if selectedIndex + 1 < cells.count {
                select(selectedIndex + 1)
            }
        // `←` walks the row and folds only at the first cell.
        case .left:
            if selectedIndex > 0 {
                select(selectedIndex - 1)
            } else {
                collapse(animated: true)
            }
        // Unlike `←`, this one never folds the window: it is bound to a key
        // whose label says "previous candidate", and a key that collapses the
        // grid at index 0 would be doing something its label does not say.
        case .previousCandidate:
            if selectedIndex > 0 {
                select(selectedIndex - 1)
            }
        case .down:
            if let target = grid.verticalTarget(from: selectedIndex, rowStep: 1) {
                select(target)
            }
        case .up:
            if let target = grid.verticalTarget(from: selectedIndex, rowStep: -1) {
                select(target)
            } else if grid.position(of: selectedIndex)?.rowIndex == 0 {
                collapse(animated: true)
            }
        case .pageDown:
            pageViewport(forward: true)
        case .pageUp:
            pageViewport(forward: false)
        }
    }

    /// Pages the expanded viewport a whole `visibleRows`, keeping the
    /// highlight at its visual row (`MacishHorizontalExpandablePanel.swift:
    /// 748-780`). Paging up from the very top folds the window back into the
    /// row it came from.
    private func pageViewport(forward: Bool) {
        guard let (highlightRow, cell) = grid.position(of: selectedIndex) else { return }
        let topRow = Int(floor((max(scrollView.contentView.bounds.origin.y, 0) + rowHeight / 2) / rowHeight))
        if !forward, topRow == 0, highlightRow == 0 {
            collapse(animated: true)
            return
        }
        let offset = max(highlightRow - topRow, 0)
        let step = forward ? visibleRows : -visibleRows
        let newHighlightRow = min(max(highlightRow + step, 0), grid.rows.count - 1)
        let target = grid.overlappingCandidate(
            inRow: newHighlightRow,
            columnStart: cell.columnStart,
            columnEnd: cell.columnStart + cell.columnSpan,
            forward: forward,
        ) ?? grid.rows[newHighlightRow].last?.candidateIndex
        guard let target else { return }
        scrollRowToTop(max(newHighlightRow - offset, 0))
        select(target)
    }

    private func select(_ index: Int) {
        guard cells.indices.contains(index) else { return }
        selectedIndex = index
        if displayMode == .collapsed, index >= collapsedSlots.count {
            // A click or walk reached a candidate the collapsed list does not show.
            expand(animated: true)
            return
        }
        if displayMode == .expanded {
            showSelectedPage()
            ensureSelectedRowVisible()
        }
        updateHighlights()
    }

    // MARK: - Expand / collapse

    /// Throws the grid's cells away and computes it again — for a column width
    /// that changed under a grid already on screen. A row's grid row 0 views
    /// are the collapsed row's and are laid out from the grid rather than
    /// built by it, so they stay.
    private func rebuildGrid() {
        removeExpandedItemViews()
        isGridBuilt = false
        buildGridIfNeeded()
    }

    /// The first grid row `buildGridIfNeeded` builds views for.
    private var gridRowsBuiltFrom: Int {
        axis.reusesCollapsedCellsInGrid ? 1 : 0
    }

    private func buildGridIfNeeded() {
        guard !isGridBuilt else { return }
        // Resolved here rather than with the collapsed list: the column width
        // is the grid's, and the collapsed list is what every list starts as.
        switch axis {
        case .row:
            (expandedColumnWidth, expandedColumnCount, expandedPrimaryColumnWidth) =
                (resolvedExpandedColumnWidth(), Self.rowGridColumnCount, nil)
            grid = ExpandedGridLayout.compute(
                widths: measuredWidths,
                columnWidth: expandedColumnWidth,
                columnCount: expandedColumnCount,
            )
        case .column:
            (expandedColumnWidth, expandedColumnCount, expandedPrimaryColumnWidth) = resolvedExpandedColumns()
            grid = selectedPageGrid()
        }
        buildGridItemViews()
        isGridBuilt = true
        // The fresh cells carry no selection state of their own.
        updateHighlights()
    }

    /// Rows past the reused one get their own cells (under a row that
    /// includes duplicates of collapsed cells that do not fit the grid's
    /// first row: the original slides out right while its duplicate slides
    /// in from the left).
    private func buildGridItemViews() {
        for row in grid.rows.dropFirst(gridRowsBuiltFrom) {
            for cell in row {
                let item = makeItem(candidateIndex: cell.candidateIndex)
                if let expandedPrimaryColumnWidth {
                    item.setPrimaryColumnWidth(expandedPrimaryColumnWidth)
                }
                item.isHidden = true
                expandedItemViews.append(item)
            }
        }
    }

    /// The page of columns the selection is on.
    private func selectedPageGrid() -> ExpandedGridLayout {
        ExpandedGridLayout.columnMajorPage(
            count: cells.count,
            rowsPerColumn: rowsPerColumn,
            firstColumn: selectedIndex / columnPageSpan * expandedColumnCount,
            columns: expandedColumnCount,
        )
    }

    /// Keeps an unfolded column's grid on the selection: the grid holds one
    /// page, read off the selection, so a selection that left it rebuilds the
    /// grid as its page. Every path that moves the selection while the grid
    /// is built ends here. The window keeps its size — every page is the same
    /// width and the collapsed height. Twin of `ExpandableListModel::
    /// follow_selection`.
    private func showSelectedPage() {
        guard axis == .column, isGridBuilt, grid.position(of: selectedIndex) == nil else { return }
        removeExpandedItemViews()
        grid = selectedPageGrid()
        buildGridItemViews()
        if displayMode == .expanded {
            _ = layoutExpanded()
        }
    }

    /// Lays every cell out for the current mode and answers the content size.
    /// The expanded window scrolls past `visibleRows` (under a row, with the
    /// same half-row peek the vertical layout uses).
    private func layoutForMode() -> CGSize {
        switch displayMode {
        case .collapsed:
            rebuildCollapsedFrames()
        case .expanded:
            layoutExpanded()
        }
    }

    private func rebuildCollapsedFrames() -> CGSize {
        // A row runs its cells end to end; a column stacks them at the grid's
        // row pitch, with the vertical list's hairlines between them.
        var rowX: CGFloat = 0
        for (position, slot) in collapsedSlots.enumerated() {
            let item = row0ItemViews[position]
            item.isHidden = false
            item.alphaValue = 1
            item.frame = switch axis {
            case .row: NSRect(x: rowX, y: 0, width: slot.width, height: itemHeight)
            case .column: NSRect(x: 0, y: yForRow(position), width: slot.width, height: itemHeight)
            }
            rowX += slot.width
        }
        for item in expandedItemViews {
            item.isHidden = true
        }
        let rowCount = axis == .row ? 1 : collapsedSlots.count
        // Every column slot is the column's one width.
        // A row that overflows pads to the packing budget (a single candidate
        // wider than it keeps its own width); a row that fits stays short.
        let contentWidth = axis == .row
            ? (hasOverflow ? max(rowX, collapsedPageBudget) : rowX)
            : collapsedSlots.first?.width ?? 0
        let height = rowsHeight(rowCount)
        layoutSeparators(count: rowCount - 1, width: contentWidth)
        chevronView.isHidden = !hasOverflow
        if hasOverflow {
            chevronView.frame = NSRect(x: contentWidth, y: 0, width: chevronWidth, height: height)
        }
        let windowWidth = contentWidth + (hasOverflow ? chevronWidth : 0)
        rowsContainer.frame.size = NSSize(width: windowWidth, height: height)
        return CGSize(width: windowWidth, height: height)
    }

    /// `count` items with a separator between each two.
    private func rowsHeight(_ count: Int) -> CGFloat {
        CGFloat(count) * itemHeight + CGFloat(max(count - 1, 0)) * Self.separatorHeight
    }

    private func layoutExpanded() -> CGSize {
        let viewByIndex = Dictionary(
            uniqueKeysWithValues: expandedItemViews.map { ($0.absoluteIndex, $0) },
        )
        let gridRow0Cells = grid.rows.first ?? []
        let gridRow0Indices = Set(gridRow0Cells.map(\.candidateIndex))

        // Row 0: collapsed cells that survive take their column frames; the
        // overflow beyond the grid's first row hides (its duplicates on later
        // rows stand in for it). A column's collapsed cells all hide — the
        // grid built its own for every row.
        for item in row0ItemViews {
            guard axis.reusesCollapsedCellsInGrid, gridRow0Indices.contains(item.absoluteIndex),
                  let cell = gridRow0Cells.first(where: { $0.candidateIndex == item.absoluteIndex })
            else {
                item.isHidden = true
                continue
            }
            item.isHidden = false
            item.alphaValue = 1
            item.frame = NSRect(
                x: CGFloat(cell.columnStart) * expandedColumnWidth,
                y: 0,
                width: CGFloat(cell.columnSpan) * expandedColumnWidth,
                height: itemHeight,
            )
        }
        for (rowIndex, row) in grid.rows.enumerated().dropFirst(gridRowsBuiltFrom) {
            for cell in row {
                guard let item = viewByIndex[cell.candidateIndex] else { continue }
                item.isHidden = false
                item.alphaValue = 1
                item.frame = NSRect(
                    x: CGFloat(cell.columnStart) * expandedColumnWidth,
                    y: yForRow(rowIndex),
                    width: CGFloat(cell.columnSpan) * expandedColumnWidth,
                    height: itemHeight,
                )
            }
        }
        layoutSeparators(count: grid.rows.count - 1, width: gridWidth)

        // Under a row the window grows with the grid up to `visibleRows` plus
        // a half-row peek; beside a column it keeps exactly the collapsed
        // height, padding below a shorter page, and pages instead of
        // scrolling — its chevron column added on every page of a list that
        // pages. Twin of `ExpandableListModel::expanded_geometry`.
        let contentHeight = rowsHeight(grid.rows.count)
        let viewportHeight = rowsHeight(visibleRows) + peek
        let needsScrolling = contentHeight > viewportHeight
        let windowHeight = needsScrolling || axis == .column ? viewportHeight : contentHeight
        layoutExpandedChevron(height: windowHeight)
        let pagedWidth = gridWidth + (isPaged ? chevronWidth : 0)
        var windowWidth = pagedWidth
        if needsScrolling {
            windowWidth += NSScroller.scrollerWidth(
                for: .regular, scrollerStyle: NSScroller.preferredScrollerStyle,
            )
        }
        rowsContainer.frame.size = NSSize(
            width: pagedWidth,
            // A short grid beside a column fills the padded window, so the
            // clip view never has a document shorter than itself to place.
            height: needsScrolling ? contentHeight + peek : max(contentHeight, windowHeight),
        )
        return CGSize(width: windowWidth, height: windowHeight)
    }

    /// The unfolded column's chevron frame: right of the grid at the window's
    /// full height, on every page of a list that pages (nil otherwise).
    private func expandedChevronFrame(height: CGFloat) -> NSRect? {
        isPaged ? NSRect(x: gridWidth, y: 0, width: chevronWidth, height: height) : nil
    }

    /// Reserves the unfolded column's chevron column on every page of a list
    /// that pages, drawing `›` in it only while a next page follows; every
    /// other grid has none.
    private func layoutExpandedChevron(height: CGFloat) {
        guard let chevronFrame = expandedChevronFrame(height: height) else {
            chevronView.isHidden = true
            return
        }
        chevronView.isHidden = false
        chevronView.alphaValue = 1
        chevronView.setContentAlpha(hasNextPage ? 1 : 0)
        chevronView.frame = chevronFrame
    }

    /// The half row a scrolling viewport shows under its last full one, as a
    /// hint there is more. Under a row only: a column keeps its exact height.
    private var peek: CGFloat {
        axis == .row ? itemHeight / 2 : 0
    }

    /// How many grid rows the expanded viewport shows: `maxVisibleRows` under
    /// a row; beside a column, the column's own rows — the window keeps its
    /// height as it unfolds to the right (USER 2026-10-31).
    private var visibleRows: Int {
        axis == .row ? Self.maxVisibleRows : collapsedSlots.count
    }

    /// Shows `count` hairlines, one under each row from the top, and hides the
    /// rest. `width` is passed in rather than read off `rowsContainer`, whose
    /// frame is only widened to the grid AFTER layout — reading it here would
    /// size the first expand's hairlines to the collapsed row.
    private func layoutSeparators(count: Int, width: CGFloat) {
        let needed = max(count, 0)
        while separatorViews.count < needed {
            let separator = CandidateSeparatorView()
            separator.horizontalInset = style == .tahoe ? metrics.tahoeSeparatorInset : 0
            rowsContainer.addSubview(separator, positioned: .above, relativeTo: rowHighlightView)
            separatorViews.append(separator)
        }
        for (index, separator) in separatorViews.enumerated() {
            separator.isHidden = index >= needed
            guard index < needed else { continue }
            separator.frame = NSRect(
                x: 0, y: yForRow(index) + itemHeight,
                width: width, height: Self.separatorHeight,
            )
        }
    }

    private func expand(animated: Bool) {
        let collapsedFrames = row0ItemViews.map { ($0, $0.frame) }
        let chevronFrame = chevronView.frame
        let collapsedWindowWidth = frame.size.width
        let collapsedCornerRadius = drawsPillCorners ? frame.size.height / 2 : clampedCornerRadius(for: frame.size)

        buildGridIfNeeded()
        // A column may unfold onto a later page (`→`, or walking off the foot
        // of a column a narrow screen pages one at a time).
        showSelectedPage()
        displayMode = .expanded
        // The grid renumbers row 0: its columns rarely match the collapsed
        // row's slots, so the surviving cells take their grid positions.

        let contentSize = layoutForMode()
        scrollView.contentView.scroll(to: .zero)
        scrollView.reflectScrolledClipView(scrollView.contentView)
        ensureSelectedRowVisible()
        updateHighlights()

        guard let targetFrame = anchoredFrame(for: contentSize) else {
            setContentSize(contentSize)
            finishModeChange()
            return
        }

        guard animated, isVisible, targetFrame != frame else {
            rowHighlightView?.alphaValue = 1
            setFrame(targetFrame, display: true)
            finishModeChange()
            return
        }

        // --- The unfold: the cells move to the grid (`rowUnfoldAnimations` /
        // `columnUnfoldAnimations`) while the chevron is pushed to the grid's
        // edge — fading there, unless a paged column keeps it as its `›`. ---
        let animations = switch axis {
        case .row:
            rowUnfoldAnimations(from: collapsedFrames, collapsedWindowWidth: collapsedWindowWidth)
        case .column:
            columnUnfoldAnimations(from: collapsedFrames)
        }

        chevronView.isHidden = false
        chevronView.alphaValue = 1
        chevronView.setContentAlpha(1)
        chevronView.frame = chevronFrame
        let chevronTarget = expandedChevronFrame(height: contentSize.height) ?? NSRect(
            x: max(gridWidth - chevronFrame.width, chevronFrame.origin.x),
            y: chevronFrame.origin.y,
            width: chevronFrame.width,
            height: chevronFrame.height,
        )
        transition = Transition(
            items: animations,
            chevronFrom: chevronFrame,
            chevronTo: chevronTarget,
            chevronAlphaFrom: 1,
            chevronAlphaTo: hasNextPage ? 1 : 0,
            highlightAlphaFrom: 0,
            highlightAlphaTo: 1,
            cornerFrom: collapsedCornerRadius,
            // Each end held to the frame it is drawn on, as `updateCorners`
            // holds it: a radius the user set can exceed what the collapsed
            // bar rounds, and the animation must not jump to it.
            cornerTo: clampedCornerRadius(for: targetFrame.size),
            isExpanding: true,
        )
        rowHighlightView?.alphaValue = 0
        isAnimating = true
        animateFrame(to: targetFrame)
    }

    /// The row's unfold: survivors glide to their columns, the overflow
    /// slides out right, and its duplicates slide in from the left.
    private func rowUnfoldAnimations(
        from collapsedFrames: [(CandidateItemView, NSRect)],
        collapsedWindowWidth: CGFloat,
    ) -> [ItemAnimation] {
        let gridRow0Indices = Set(grid.rows.first?.map(\.candidateIndex) ?? [])
        let overflow = Set(collapsedSlots.map(\.candidateIndex)).subtracting(gridRow0Indices)

        var animations: [ItemAnimation] = []
        for (item, oldFrame) in collapsedFrames {
            if overflow.contains(item.absoluteIndex) {
                item.isHidden = false
                item.alphaValue = 1
                var exitFrame = oldFrame
                exitFrame.origin.x = collapsedWindowWidth
                animations.append(ItemAnimation(
                    item: item, from: oldFrame, to: exitFrame, fromAlpha: 1, toAlpha: 0,
                ))
                item.frame = oldFrame
            } else {
                let target = item.frame
                item.frame = oldFrame
                animations.append(ItemAnimation(
                    item: item, from: oldFrame, to: target, fromAlpha: 1, toAlpha: 1,
                ))
            }
        }
        for item in expandedItemViews where !item.isHidden {
            if overflow.contains(item.absoluteIndex) {
                let target = item.frame
                var enterFrame = target
                enterFrame.origin.x = -(target.origin.x + target.width)
                item.alphaValue = 0
                item.frame = enterFrame
                animations.append(ItemAnimation(
                    item: item, from: enterFrame, to: target, fromAlpha: 0, toAlpha: 1,
                ))
            }
        }
        return animations
    }

    /// The column's unfold, as the window widens to the right at its height:
    /// each column cell glides to its grid frame, cross-fading into the grid's
    /// own cell for it (the two align their annotations differently), and the
    /// candidates past the column fade in where they land.
    private func columnUnfoldAnimations(from collapsedFrames: [(CandidateItemView, NSRect)]) -> [ItemAnimation] {
        let columnFrames = Dictionary(
            uniqueKeysWithValues: collapsedFrames.map { ($0.0.absoluteIndex, $0.1) },
        )
        let gridFrames = Dictionary(
            uniqueKeysWithValues: expandedItemViews.map { ($0.absoluteIndex, $0.frame) },
        )
        var animations: [ItemAnimation] = []
        for (item, columnFrame) in collapsedFrames {
            let target = gridFrames[item.absoluteIndex] ?? columnFrame
            item.isHidden = false
            item.alphaValue = 1
            item.frame = columnFrame
            animations.append(ItemAnimation(
                item: item, from: columnFrame, to: target, fromAlpha: 1, toAlpha: 0,
            ))
        }
        for item in expandedItemViews where !item.isHidden {
            let target = item.frame
            let start = columnFrames[item.absoluteIndex] ?? target
            item.alphaValue = 0
            item.frame = start
            animations.append(ItemAnimation(
                item: item, from: start, to: target, fromAlpha: 0, toAlpha: 1,
            ))
        }
        return animations
    }

    private func collapse(animated: Bool) {
        let expandedFrames = (row0ItemViews + expandedItemViews)
            .filter { !$0.isHidden }
            .map { ($0, $0.frame) }
        let expandedChevronShowed = hasNextPage

        displayMode = .collapsed
        // A selection beyond the collapsed cells clamps to the last of them;
        // beside a column it keeps its row first, as `←` and PageUp fold from
        // any column.
        if axis == .column {
            selectedIndex %= rowsPerColumn
        }
        if selectedIndex >= collapsedSlots.count {
            selectedIndex = max(collapsedSlots.count - 1, 0)
        }

        scrollView.hasVerticalScroller = false
        scrollView.contentView.scroll(to: .zero)
        scrollView.reflectScrolledClipView(scrollView.contentView)

        let contentSize = layoutForMode()
        updateHighlights()
        guard let targetFrame = anchoredFrame(for: contentSize) else {
            setContentSize(contentSize)
            finishModeChange()
            return
        }

        guard animated, isVisible, targetFrame != frame else {
            rowHighlightView?.alphaValue = 0
            setFrame(targetFrame, display: true)
            finishModeChange()
            return
        }

        // --- The fold: the inverse choreography of the unfold. ---
        let animations = switch axis {
        case .row: rowFoldAnimations(from: expandedFrames, collapsedWindowWidth: contentSize.width)
        case .column: columnFoldAnimations(from: expandedFrames)
        }

        // The chevron returns to the collapsed list's edge, its full height.
        let chevronWidth = chevronView.intrinsicContentSize.width
        let contentEnd = contentSize.width - (hasOverflow ? chevronWidth : 0)
        let chevronSize = NSSize(width: chevronWidth, height: contentSize.height)
        // A paged column's chevron returns from its own column right of the grid.
        let chevronFrom = expandedChevronFrame(height: contentSize.height) ?? NSRect(
            origin: NSPoint(x: max(contentEnd, gridWidth - chevronWidth), y: 0), size: chevronSize,
        )
        let chevronTo = NSRect(origin: NSPoint(x: contentEnd, y: 0), size: chevronSize)
        let chevronAlphaFrom: CGFloat = expandedChevronShowed ? 1 : 0
        if hasOverflow {
            chevronView.isHidden = false
            chevronView.alphaValue = 1
            chevronView.setContentAlpha(chevronAlphaFrom)
            chevronView.frame = chevronFrom
        }

        transition = Transition(
            items: animations,
            chevronFrom: chevronFrom,
            chevronTo: chevronTo,
            chevronAlphaFrom: chevronAlphaFrom,
            chevronAlphaTo: hasOverflow ? 1 : 0,
            highlightAlphaFrom: 1,
            highlightAlphaTo: 0,
            cornerFrom: clampedCornerRadius(for: frame.size),
            cornerTo: drawsPillCorners ? contentSize.height / 2 : clampedCornerRadius(for: contentSize),
            isExpanding: false,
        )
        isAnimating = true
        animateFrame(to: targetFrame)
    }

    /// The row's fold: survivors glide back into the row, the overflow slides
    /// in from the right as its grid duplicates slide out left.
    private func rowFoldAnimations(
        from expandedFrames: [(CandidateItemView, NSRect)],
        collapsedWindowWidth: CGFloat,
    ) -> [ItemAnimation] {
        let gridRow0Indices = Set(grid.rows.first?.map(\.candidateIndex) ?? [])
        let overflow = Set(collapsedSlots.map(\.candidateIndex)).subtracting(gridRow0Indices)
        var animations: [ItemAnimation] = []
        for item in row0ItemViews {
            let target = item.frame
            if overflow.contains(item.absoluteIndex) {
                var enterFrame = target
                enterFrame.origin.x = collapsedWindowWidth
                item.isHidden = false
                item.alphaValue = 0
                item.frame = enterFrame
                animations.append(ItemAnimation(
                    item: item, from: enterFrame, to: target, fromAlpha: 0, toAlpha: 1,
                ))
            } else if let (viewedItem, oldFrame) = expandedFrames.first(where: { $0.0 === item }) {
                viewedItem.frame = oldFrame
                animations.append(ItemAnimation(
                    item: item, from: oldFrame, to: target, fromAlpha: 1, toAlpha: 1,
                ))
            }
        }
        for (item, oldFrame) in expandedFrames where expandedItemViews.contains(item) {
            item.isHidden = false
            item.alphaValue = 1
            item.frame = oldFrame
            if overflow.contains(item.absoluteIndex) {
                var exitFrame = oldFrame
                exitFrame.origin.x = -(oldFrame.origin.x + oldFrame.width)
                animations.append(ItemAnimation(
                    item: item, from: oldFrame, to: exitFrame, fromAlpha: 1, toAlpha: 0,
                ))
            }
        }
        return animations
    }

    /// The column's fold, the unfold reversed: each grid cell the column
    /// shows glides back to its row there, cross-fading into the column's own
    /// cell, and the rest fade out where they are.
    private func columnFoldAnimations(from expandedFrames: [(CandidateItemView, NSRect)]) -> [ItemAnimation] {
        let gridFrames = Dictionary(
            uniqueKeysWithValues: expandedFrames
                .filter { expandedItemViews.contains($0.0) }
                .map { ($0.0.absoluteIndex, $0.1) },
        )
        let columnFrames = Dictionary(
            uniqueKeysWithValues: row0ItemViews.map { ($0.absoluteIndex, $0.frame) },
        )
        var animations: [ItemAnimation] = []
        for item in row0ItemViews {
            let target = item.frame
            let start = gridFrames[item.absoluteIndex] ?? target
            item.alphaValue = 0
            item.frame = start
            animations.append(ItemAnimation(
                item: item, from: start, to: target, fromAlpha: 0, toAlpha: 1,
            ))
        }
        for (item, gridFrame) in expandedFrames where expandedItemViews.contains(item) {
            item.isHidden = false
            item.alphaValue = 1
            item.frame = gridFrame
            animations.append(ItemAnimation(
                item: item,
                from: gridFrame,
                to: columnFrames[item.absoluteIndex] ?? gridFrame,
                fromAlpha: 1,
                toAlpha: 0,
            ))
        }
        return animations
    }

    /// What both mode changes do once their frames are final.
    private func finishModeChange() {
        updateCorners()
        if displayMode == .expanded {
            let needsScrolling = rowsContainer.frame.height > scrollView.contentView.bounds.height
            scrollView.hasVerticalScroller = needsScrolling
            if needsScrolling, NSScroller.preferredScrollerStyle != .legacy {
                scrollView.flashScrollers()
            }
        }
    }

    // MARK: - Rows, numbering, highlights

    private func yForRow(_ row: Int) -> CGFloat {
        CGFloat(row) * rowHeight
    }

    private func scrollRowToTop(_ row: Int) {
        let targetY = yForRow(max(row, 0))
        let maxScrollY = max(rowsContainer.frame.height - scrollView.contentView.bounds.height, 0)
        scrollView.contentView.scroll(to: NSPoint(x: 0, y: min(targetY, maxScrollY)))
        scrollView.reflectScrolledClipView(scrollView.contentView)
    }

    private func ensureSelectedRowVisible() {
        guard displayMode == .expanded,
              let (rowIndex, _) = grid.position(of: selectedIndex) else { return }
        let rowTop = yForRow(rowIndex)
        let rowBottom = rowTop + itemHeight
        let viewport = scrollView.contentView.bounds
        if rowTop < viewport.minY {
            scrollView.contentView.scroll(to: NSPoint(x: 0, y: rowTop))
            scrollView.reflectScrolledClipView(scrollView.contentView)
        } else if rowBottom > viewport.maxY {
            let maxScrollY = rowsContainer.frame.height - viewport.height
            let targetY = min(rowBottom + peek - viewport.height, maxScrollY)
            scrollView.contentView.scroll(to: NSPoint(x: 0, y: max(targetY, 0)))
            scrollView.reflectScrolledClipView(scrollView.contentView)
        }
    }

    private func updateHighlights() {
        for item in allItemViews {
            item.isHighlighted = item.absoluteIndex == selectedIndex && !item.isHidden
        }
        // Renumbered with the highlight: expanded, the digits address the row
        // (beside a column, the column) the selection is in, so they move
        // when it changes rows (columns).
        refreshCellDecorations()
        if displayMode == .expanded, style == .sequoia, let band = keyedBandFrame() {
            rowHighlightView?.frame = band
            if !isAnimating {
                rowHighlightView?.alphaValue = 1
            }
        }
    }

    /// The frame of the cells the slot keys number — the selected grid row
    /// at full width, or beside a column the selected column down its filled
    /// cells. Twin of `ExpandableListModel::keyed_band_rect`.
    private func keyedBandFrame() -> NSRect? {
        guard let (rowIndex, cell) = grid.position(of: selectedIndex) else { return nil }
        switch axis {
        case .row:
            return NSRect(x: 0, y: yForRow(rowIndex), width: rowsContainer.frame.width, height: itemHeight)
        case .column:
            let filled = grid.rows.prefix { row in row.contains { $0.columnStart == cell.columnStart } }.count
            return NSRect(
                x: CGFloat(cell.columnStart) * expandedColumnWidth, y: 0,
                width: expandedColumnWidth, height: rowsHeight(filled),
            )
        }
    }

    // MARK: - Chrome

    /// A collapsed row with more to show ends in a pill; a column is far too
    /// tall for one and keeps the plain corners.
    override var wantsPillCorners: Bool {
        axis == .row && displayMode == .collapsed && hasOverflow
    }

    private func removeExpandedItemViews() {
        expandedItemViews.forEach { $0.removeFromSuperview() }
        expandedItemViews = []
    }

    private func removeAllItemViews() {
        row0ItemViews.forEach { $0.removeFromSuperview() }
        row0ItemViews = []
        removeExpandedItemViews()
        separatorViews.forEach { $0.removeFromSuperview() }
        separatorViews = []
    }

    // MARK: - Frame animation

    /// One cell's journey through a mode change.
    private struct ItemAnimation {
        let item: CandidateItemView
        let from: NSRect
        let to: NSRect
        let fromAlpha: CGFloat
        let toAlpha: CGFloat
    }

    private struct Transition {
        let items: [ItemAnimation]
        let chevronFrom: NSRect
        let chevronTo: NSRect
        let chevronAlphaFrom: CGFloat
        let chevronAlphaTo: CGFloat
        let highlightAlphaFrom: CGFloat
        let highlightAlphaTo: CGFloat
        let cornerFrom: CGFloat
        let cornerTo: CGFloat
        let isExpanding: Bool
    }

    private var transition: Transition?
    private var frameDisplayLink: CADisplayLink?
    private var frameAnimationStart: CFTimeInterval = 0
    private var frameAnimationFrom: NSRect = .zero
    private var frameAnimationTo: NSRect = .zero

    /// Window frames cannot ride Core Animation, so the mode change drives its
    /// own display link and interpolates everything — frame, cells, chevron,
    /// corner radius — with the same eased clock, exactly as upstream does
    /// (`MacishBasePanel.swift:311-390`).
    private func animateFrame(to targetFrame: NSRect) {
        stopFrameAnimation()
        guard targetFrame != frame else {
            frameAnimationDidFinish()
            return
        }
        frameAnimationFrom = frame
        frameAnimationTo = targetFrame
        frameAnimationStart = CACurrentMediaTime()
        let link = displayLink(target: self, selector: #selector(frameAnimationTick))
        link.add(to: .main, forMode: .common)
        frameDisplayLink = link
    }

    private func stopFrameAnimation() {
        frameDisplayLink?.invalidate()
        frameDisplayLink = nil
    }

    /// The ease-in-out cubic bezier (0.42, 0, 0.58, 1), solved by Newton
    /// iteration to match `CAMediaTimingFunction(.easeInEaseOut)`.
    private static func easeInOut(_ x: CGFloat) -> CGFloat {
        let x1: CGFloat = 0.42
        let x2: CGFloat = 0.58
        var t = x
        for _ in 0 ..< 8 {
            let mt = 1 - t
            let xError = 3 * mt * mt * t * x1 + 3 * mt * t * t * x2 + t * t * t - x
            if abs(xError) < 1e-7 {
                break
            }
            let derivative = 3 * mt * mt * x1 + 6 * mt * t * (x2 - x1) + 3 * t * t * (1 - x2)
            if abs(derivative) < 1e-7 {
                break
            }
            t -= xError / derivative
        }
        return 3 * t * t - 2 * t * t * t
    }

    private static func interpolate(_ from: NSRect, _ to: NSRect, _ t: CGFloat) -> NSRect {
        NSRect(
            x: from.origin.x + (to.origin.x - from.origin.x) * t,
            y: from.origin.y + (to.origin.y - from.origin.y) * t,
            width: from.width + (to.width - from.width) * t,
            height: from.height + (to.height - from.height) * t,
        )
    }

    @objc private func frameAnimationTick() {
        let progress = min((CACurrentMediaTime() - frameAnimationStart) / Self.animationDuration, 1)
        let t = Self.easeInOut(progress)
        setFrame(Self.interpolate(frameAnimationFrom, frameAnimationTo, t), display: true)

        if let transition {
            applyAnimationStepCorners(
                radius: transition.cornerFrom + (transition.cornerTo - transition.cornerFrom) * t,
            )
            for animation in transition.items {
                animation.item.frame = Self.interpolate(animation.from, animation.to, t)
                animation.item.alphaValue = animation.fromAlpha
                    + (animation.toAlpha - animation.fromAlpha) * t
            }
            chevronView.frame = Self.interpolate(transition.chevronFrom, transition.chevronTo, t)
            chevronView.setContentAlpha(
                transition.chevronAlphaFrom
                    + (transition.chevronAlphaTo - transition.chevronAlphaFrom) * t,
            )
            rowHighlightView?.alphaValue = transition.highlightAlphaFrom
                + (transition.highlightAlphaTo - transition.highlightAlphaFrom) * t
        }

        if progress >= 1 {
            stopFrameAnimation()
            frameAnimationDidFinish()
        }
    }

    /// Fits the corners to one animation step's frame. On both generations: a
    /// custom theme's opaque backdrop is masked by a shape layer that does not
    /// follow the frame, so on Tahoe too the mask would stay at the collapsed
    /// size while the window grows, drawing only a strip of it until the
    /// animation ends. Sequoia morphs its paging edge through the transition's
    /// interpolated `radius`; Tahoe keeps the one radius it rests at
    /// (`applyPillCorners`), so only the mask's size moves.
    func applyAnimationStepCorners(radius: CGFloat) {
        let size = frame.size
        guard size.width > 0, size.height > 0 else { return }
        switch style {
        case .sequoia:
            backdrop.applyAsymmetricCorners(
                size: size, leftRadius: clampedCornerRadius(for: size), rightRadius: radius,
            )
        case .tahoe:
            backdrop.applyUniformCorners(size: size, radius: clampedCornerRadius(for: size))
        }
    }

    private func frameAnimationDidFinish() {
        if let transition {
            if transition.isExpanding {
                for animation in transition.items where animation.toAlpha == 0 {
                    animation.item.isHidden = true
                }
                // A paged column keeps its chevron column where the unfold put it.
                chevronView.isHidden = !isPaged
            } else {
                // The hairlines were already laid out for the collapsed list
                // (none under a row, the column's own beside one).
                for item in expandedItemViews {
                    item.isHidden = true
                }
            }
        }
        transition = nil
        isAnimating = false
        finishModeChange()
        updateHighlights()
    }
}

/// The translucent bar Sequoia lays under the expanded grid's selected row,
/// from MacishType's `MacishHighlightView` (`MacishHighlightView.swift`; MIT,
/// © 2026 Luke Chang). Tahoe has no equivalent — its cells carry their own
/// highlight.
///
/// The native bar is a white wash, which only reads against the material. The
/// custom theme draws it in its own highlighted background instead, faint, so
/// the keyed row stands out from an opaque fill of any lightness.
final class CandidateRowHighlightView: NSView {
    /// How strong a themed bar is: present, and well short of the selected
    /// cell's own highlight inside it. A visual constant, dogfood-tuned.
    private static let themedAlpha: CGFloat = 0.2

    private let themedColor: NSColor?

    init(colors: CandidateColors?) {
        themedColor = colors.map { CandidateColors.color($0.selectedBackground, alpha: Self.themedAlpha) }
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = true
        alphaValue = 0
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError()
    }

    override func draw(_: NSRect) {
        if let themedColor {
            themedColor.setFill()
        } else {
            let isDark = effectiveAppearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua
            NSColor.white.withAlphaComponent(isDark ? 0.1 : 0.6).setFill()
        }
        bounds.fill()
    }
}
