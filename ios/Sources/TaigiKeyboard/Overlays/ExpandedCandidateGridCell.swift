import KeyboardKit
import SwiftUI

/// Grid cell displaying a single candidate in the expanded overlay.
struct ExpandedCandidateGridCell: View {
    let suggestion: AutocompleteSuggestion
    let isHanjiFirst: Bool
    let candidateDisplayMode: CandidateDisplayMode
    /// §42: whether ANY cell in the current content renders a subtitle — gates
    /// the invisible subtitle spacer below (computed once per list by the caller).
    let contentHasSubtitles: Bool
    let isTPSLayout: Bool
    let isSelected: Bool
    /// First candidate (engine ranker top, index 0) — fills the keycap background as a visual cue.
    let isFirstCandidate: Bool
    let onTap: (AutocompleteSuggestion) -> Void

    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.candidateViewStyle) private var style
    @Environment(\.candidateTheme) private var theme

    private var displayTitle: String {
        CandidateCellHelper.displayTitle(
            for: suggestion,
            isHanjiFirst: isHanjiFirst,
            isTPSLayout: isTPSLayout,
            candidateDisplayMode: candidateDisplayMode,
        )
    }

    private var displaySubtitle: String? {
        CandidateCellHelper.displaySubtitle(
            for: suggestion,
            isHanjiFirst: isHanjiFirst,
            isTPSLayout: isTPSLayout,
            candidateDisplayMode: candidateDisplayMode,
        )
    }

    /// The subtitle this cell actually renders — single-sourced in
    /// `CandidateCellHelper.renderedSubtitle` (same predicate
    /// `contentHasSubtitles` scans with).
    private var renderedSubtitle: String? {
        CandidateCellHelper.renderedSubtitle(
            for: suggestion,
            isHanjiFirst: isHanjiFirst,
            isTPSLayout: isTPSLayout,
            candidateDisplayMode: candidateDisplayMode,
        )
    }

    private func backgroundColor(isPressed: Bool) -> Color {
        style.itemStyle.resolvedBackgroundColor(
            for: colorScheme,
            isSelected: isSelected,
            isPressed: isPressed,
            isFirstCandidate: isFirstCandidate,
            isLiquidGlassEnabled: style.isLiquidGlassEnabled,
            firstCandidateThemeColor: theme.firstCandidateHighlightColor,
            pressedThemeColor: theme.pressedCandidateColor,
        )
    }

    var body: some View {
        BarButton(
            touchOutset: CGSize(
                width: CandidateViewModels.UI.expandedItemSpacing / 2,
                height: CandidateViewModels.UI.expandedRowSpacing / 2,
            ),
            action: {
                onTap(CandidateCellHelper.suggestionToHandle(
                    for: suggestion,
                    isHanjiFirst: isHanjiFirst,
                    isTPSLayout: isTPSLayout,
                ))
            },
        ) { isPressed in
            VStack(alignment: .center, spacing: 2) {
                Text(displayTitle)
                    .font(KeyboardFonts.globalFont(size: theme.primaryFontSize))
                    .fontWeight(.regular)
                    .foregroundColor(theme.primaryTextColor)
                    .lineLimit(1)
                    .truncationMode(.tail)

                if let subtitle = renderedSubtitle {
                    Text(subtitle)
                        .font(KeyboardFonts.globalFont(size: theme.secondaryFontSize))
                        .foregroundColor(theme.secondaryTextColor)
                        .lineLimit(1)
                        .truncationMode(.tail)
                } else if contentHasSubtitles {
                    SubtitleSpacer(fontSize: theme.secondaryFontSize)
                }
            }
            .padding(.horizontal, CandidateCellHelper.cellHorizontalPadding / 2)
            .padding(.vertical, CandidateViewModels.UI.expandedButtonVerticalPadding)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .center)
            .background(
                RoundedRectangle(cornerRadius: 10)
                    .fill(backgroundColor(isPressed: isPressed))
                    .padding(.horizontal, 4)
                    .padding(.vertical, 2),
            )
            .scaleEffect(isPressed ? 0.95 : 1.0)
        }
        .accessibilityLabel(Text(verbatim: "\(displayTitle)\(displaySubtitle.map { ", " + $0 } ?? "")"))
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}
