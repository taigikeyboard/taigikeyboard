// Expanded candidate overlay — wrapping candidate grid, paging, and the Hanji / romanization toggle (hidden under TPS and single-script display modes).

import KeyboardKit
import SwiftUI

/// Overlay that displays expanded candidate grid with navigation controls
struct ExpandedCandidateOverlay: View {
    let suggestions: [AutocompleteSuggestion]
    let selectedCandidateIndex: Int
    let onSuggestionTap: (AutocompleteSuggestion) -> Void
    let isHanjiFirst: Bool
    let candidateDisplayMode: CandidateDisplayMode
    let onTranslateToggle: () -> Void
    let onCollapse: () -> Void
    let isTPSLayout: Bool
    /// The one-handed side the overlay is docked to (`OneHandedDockLayout`); `.off` = full width.
    var dockMode: OneHandedMode = .off

    @Environment(\.candidateViewStyle) private var style
    @Environment(\.candidateTheme) private var theme
    // Resolves the overlay control-button a11y labels under the display-language picker (live-switch
    // on read). Injected by TaigiKeyboardView via .environment(displayLanguageStore).
    @Environment(DisplayLanguageStore.self) private var lang
    @State private var currentPage: Int = 0
    @State private var isUpButtonPressed: Bool = false
    @State private var isDownButtonPressed: Bool = false
    @State private var isTranslateButtonPressed: Bool = false

    var body: some View {
        GeometryReader { geometry in
            candidateGridContent(containerSize: geometry.size)
                .frame(
                    maxWidth: .infinity,
                    minHeight: geometry.size.height,
                    maxHeight: .infinity,
                )
                .padding(.top, -4)
        }
    }

    // MARK: - Row Layout

    /// Rows packed into the overlay's own width — the keyboard view's (its docked key area in
    /// one-handed mode), which a landscape iPhone insets by the safe area and a floating iPad
    /// keyboard narrows, so never the screen's.
    private func arrangedRows(containerWidth: CGFloat) -> [[ExpandedCandidateRowLayout.RowItem]] {
        let controlPanelWidth: CGFloat = 60
        let horizontalPadding: CGFloat = 16 // 8 left + 8 right
        let availableWidth = max(0, containerWidth - controlPanelWidth - horizontalPadding)

        return ExpandedCandidateRowLayout.arrangeRows(
            suggestions: suggestions,
            availableWidth: availableWidth,
            itemSpacing: CandidateViewModels.UI.expandedItemSpacing,
            measureCellWidth: { suggestion in
                CandidateCellHelper.measuredCellWidth(
                    for: suggestion,
                    isTPSLayout: isTPSLayout,
                    candidateDisplayMode: candidateDisplayMode,
                    titleFontSize: theme.primaryFontSize,
                    subtitleFontSize: theme.secondaryFontSize,
                )
            },
        )
    }

    // MARK: - Main Content

    private func candidateGridContent(containerSize: CGSize) -> some View {
        ScrollViewReader { proxy in
            ZStack {
                candidateScrollContent(containerWidth: containerSize.width)
                controlButtonPanel(proxy: proxy)
            }
        }
        .onAppear { currentPage = 0 }
        .background(backgroundView(containerSize: containerSize))
        .overlay(
            FixedColumnDivider()
                .padding(.top, 6)
                .padding(.trailing, 8)
                .padding(.bottom, 8),
            alignment: .topTrailing,
        )
    }

    // MARK: - Scroll Content

    private func candidateScrollContent(containerWidth: CGFloat) -> some View {
        let rows = arrangedRows(containerWidth: containerWidth)
        // §42: whether any cell in the grid renders a subtitle — computed ONCE
        // per render here (not per cell) and passed down so single-line cells
        // only reserve the second line when the content actually has one
        // (mixed Hanji–Romanization Pairing lists keep rows aligned; Romanization Only / Hanji with Romanization / TPS content
        // is one line tall).
        let contentHasSubtitles = CandidateCellHelper.contentHasSubtitles(
            suggestions,
            isHanjiFirst: isHanjiFirst,
            isTPSLayout: isTPSLayout,
            candidateDisplayMode: candidateDisplayMode,
        )
        return ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(rows.enumerated()), id: \.offset) { rowIndex, rowItems in
                    VStack(spacing: 0) {
                        candidateRow(rowItems: rowItems, contentHasSubtitles: contentHasSubtitles)

                        if rowIndex < rows.count - 1 {
                            rowDivider
                                .padding(.leading, 8)
                                .padding(.trailing, 68)
                        }
                    }
                    .padding(.vertical, CandidateViewModels.UI.expandedRowSpacing / 2)
                }
            }
            .padding(.top, 6)
            .padding(.bottom, 8)
        }
    }

    /// Line between grid rows: the theme's candidate text color when set (matches
    /// `FixedColumnDivider`), else the system divider.
    @ViewBuilder
    private var rowDivider: some View {
        if let lineColor = theme.gridLineColor {
            Divider().overlay(lineColor)
        } else {
            Divider()
                .background(CandidateViewModels.Colors.separatorColor.opacity(0.3))
        }
    }

    private func candidateRow(
        rowItems: [ExpandedCandidateRowLayout.RowItem],
        contentHasSubtitles: Bool,
    ) -> some View {
        HStack(spacing: CandidateViewModels.UI.expandedItemSpacing) {
            ForEach(rowItems, id: \.originalIndex) { item in
                ExpandedCandidateGridCell(
                    suggestion: item.suggestion,
                    isHanjiFirst: isHanjiFirst,
                    candidateDisplayMode: candidateDisplayMode,
                    contentHasSubtitles: contentHasSubtitles,
                    isTPSLayout: isTPSLayout,
                    isSelected: selectedCandidateIndex == item.originalIndex,
                    isFirstCandidate: item.originalIndex == 0,
                    onTap: { suggestion in
                        onSuggestionTap(suggestion)
                        onCollapse()
                    },
                )
                .id("candidate_\(item.originalIndex)")
                .frame(minWidth: item.measuredWidth, maxWidth: .infinity)
            }
            Spacer()
        }
        .frame(maxWidth: .infinity)
        .frame(minHeight: CandidateViewModels.UI.expandedMinRowHeight)
        .padding(.horizontal, 8)
        .padding(.trailing, 60)
    }

    // MARK: - Control Button Panel

    private func controlButtonPanel(proxy: ScrollViewProxy) -> some View {
        VStack(spacing: 0) {
            Button(action: { onCollapse() }) {
                Image(latinSystemName: "chevron.up")
                    .font(KeyboardFonts.globalFont(size: 20))
                    .foregroundColor(theme.primaryTextColor)
                    .frame(width: 60, height: 56, alignment: .center)
                    .background(Color.clear)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(lang.string(.keyboardExpandCandidates))

            VStack(spacing: 3) {
                ExpandedCandidateControlButton(
                    iconName: "arrowtriangle.up.fill",
                    yOffset: 2,
                    isPressed: $isUpButtonPressed,
                    accessibilityLabel: lang.string(.commonPagePrevious),
                    action: {
                        scrollToPreviousPage { id in proxy.scrollTo(id, anchor: .top) }
                    },
                )

                ExpandedCandidateControlButton(
                    iconName: "arrowtriangle.down.fill",
                    yOffset: 16,
                    isPressed: $isDownButtonPressed,
                    accessibilityLabel: lang.string(.commonPageNext),
                    action: {
                        scrollToNextPage { id in proxy.scrollTo(id, anchor: .top) }
                    },
                )

                // No 文/A under TPS (always hanji, always full-width) or Romanization Only
                // (always half-width); under Hanji with Romanization it flips punctuation width.
                if !isTPSLayout, candidateDisplayMode.allowsSwapToggle {
                    ExpandedCandidateControlButton(
                        iconName: "translate",
                        yOffset: 25,
                        isPressed: $isTranslateButtonPressed,
                        accessibilityLabel: lang.string(.commonToggleTranslateSwapped),
                        action: { onTranslateToggle() },
                    )
                }
            }
            .padding(.top, 3)
        }
        .padding(.top, 6)
        .padding(.trailing, 8)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
    }

    // MARK: - Background

    private func backgroundView(containerSize: CGSize) -> some View {
        Group {
            if let surface = theme.surface {
                // Custom theme: repaint the surface as an opaque backdrop so the overlay
                // stays continuous with the keyboard root. The overlay is as tall as the
                // keyboard; full width it is the whole surface (no slice), docked to a
                // one-handed key area it paints only those columns of it, so a photo or a
                // sideways gradient meets the exposed side column without a seam. Without
                // this it would inherit the candidate strip's `.clear` style (see
                // TaigiKeyboardView.candidateStyle) and render see-through.
                ThemeBackgroundSurface(
                    surface: surface,
                    slice: KeyboardSurfaceSlice.docked(dockMode, surfaceSize: containerSize),
                )
                .equatable()
                    .shadow(color: .black.opacity(0.15), radius: 6, x: 0, y: -2)
            } else if style.isLiquidGlassEnabled {
                Color.keyboardBackground
            } else {
                (style.backgroundColor ?? Color.keyboardBackground)
                    .shadow(color: .black.opacity(0.15), radius: 6, x: 0, y: -2)
            }
        }
    }

    // MARK: - Pagination

    private func scrollToPreviousPage(_ scrollToAction: @escaping (String) -> Void) {
        let itemsPerPage = 20
        let newStartIndex = max(0, currentPage * itemsPerPage - itemsPerPage)

        if newStartIndex >= 0, newStartIndex < suggestions.count {
            currentPage = newStartIndex / itemsPerPage
            withAnimation(.easeInOut(duration: 0.3)) {
                scrollToAction("candidate_\(newStartIndex)")
            }
        }
    }

    private func scrollToNextPage(_ scrollToAction: @escaping (String) -> Void) {
        let itemsPerPage = 20
        let newStartIndex = min(suggestions.count - 1, (currentPage + 1) * itemsPerPage)

        if newStartIndex < suggestions.count {
            currentPage = newStartIndex / itemsPerPage
            withAnimation(.easeInOut(duration: 0.3)) {
                scrollToAction("candidate_\(newStartIndex)")
            }
        }
    }
}
