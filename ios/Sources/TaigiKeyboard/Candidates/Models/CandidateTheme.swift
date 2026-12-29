import SwiftUI

/// Settings-dependent candidate UI theme.
///
/// Encapsulates the derived sizes and colors that candidate views render with,
/// resolved once from `candidateTextSizeScale` + `KeyboardColorSettings` at the
/// composition root. Passed down through the SwiftUI environment so
/// `CandidateViewModels` no longer reaches out to `SharedSettings.shared`.
struct CandidateTheme: Equatable {
    // MARK: - Baseline constants

    static let baseHeight: CGFloat = 50
    static let bottomPadding: CGFloat = 6
    /// Space above the row. On iOS 27 it matches the gap KeyboardKit leaves between the row and the first keys.
    static let topInset: CGFloat = 4
    static let basePrimaryFontSize: CGFloat = 20
    static let baseSecondaryFontSize: CGFloat = 15

    // MARK: - Resolved values

    /// The whole candidate bar, `topInset` included: the panels below the bar start here.
    let height: CGFloat
    let primaryFontSize: CGFloat
    let secondaryFontSize: CGFloat
    let primaryTextColor: Color
    let secondaryTextColor: Color

    /// The active theme's custom surface (solid / gradient / photo + photo tone), or nil
    /// for the adaptive default. Consumed by the expanded candidate overlay and the panel
    /// backdrops so they repaint the surface as an opaque backdrop (continuous with the
    /// keyboard root) instead of inheriting the candidate strip's transparent style.
    let surface: ThemeSurface?

    /// Candidate-strip first-candidate highlight + pressed tints from
    /// `KeyboardColorSettings.candidateTints` (gradient first stop, else the fixed key
    /// fill), so a themed keyboard never picks up the system dark-mode colors.
    /// nil for an adaptive theme — the candidate view then keeps its neutral
    /// KeyboardKit fallback (white keycap / dark pressed).
    let firstCandidateHighlightColor: Color?
    let pressedCandidateColor: Color?

    /// Expanded candidate grid divider lines and the strip's expand-chevron separator. A theme's `candidateTextColor` paints them at
    /// full opacity (white text → white grid); nil for an adaptive theme — the grid keeps
    /// the system separator.
    // CROSS-PLATFORM INVARIANT — mirrors android .../overlays/CandidateOverlayContent.kt CandidateOverlayColors.divider.
    let gridLineColor: Color?

    /// Emoji keyboard chrome colors of a fixed-palette theme; nil (adaptive) keeps ISEmojiView's
    /// defaults. Carried here so the emoji view reads the theme from the same environment value
    /// as its surface.
    let emojiChrome: EmojiChromeColors?

    /// The candidates and tool buttons, below `topInset`.
    var rowHeight: CGFloat {
        height - Self.topInset
    }

    // MARK: - Factory

    /// Derive a theme from user-adjustable settings.
    static func resolved(
        candidateTextSizeScale: CGFloat,
        colorSettings: KeyboardColorSettings,
        screenSizeClass: ScreenSizeClass = .current,
    ) -> CandidateTheme {
        let primaryBase: CGFloat = switch screenSizeClass {
        case .phoneCompact: basePrimaryFontSize
        case .phoneRegular: 21
        case .phoneLarge: basePrimaryFontSize
        case .pad: 23
        }

        let secondaryBase: CGFloat = switch screenSizeClass {
        case .phoneCompact: baseSecondaryFontSize
        case .phoneRegular: 16
        case .phoneLarge: baseSecondaryFontSize
        case .pad: 17
        }

        let customTextColor = colorSettings.candidateTextColor?.color
        let tints = colorSettings.candidateTints
        return CandidateTheme(
            height: baseHeight * candidateTextSizeScale + bottomPadding + topInset,
            primaryFontSize: primaryBase * candidateTextSizeScale,
            secondaryFontSize: secondaryBase * candidateTextSizeScale,
            primaryTextColor: customTextColor ?? Color(.label),
            secondaryTextColor: customTextColor?.opacity(0.7) ?? Color(.secondaryLabel),
            surface: colorSettings.surface,
            firstCandidateHighlightColor: tints?.highlight.color,
            pressedCandidateColor: tints?.pressed.color,
            gridLineColor: customTextColor,
            emojiChrome: EmojiChromeColors.resolved(from: colorSettings),
        )
    }

    /// Baseline theme (scale = 1.0, default system colors). Used as the
    /// SwiftUI environment fallback when no composition root is in scope.
    static let standard: CandidateTheme = .init(
        height: baseHeight + bottomPadding + topInset,
        primaryFontSize: basePrimaryFontSize,
        secondaryFontSize: baseSecondaryFontSize,
        primaryTextColor: Color(.label),
        secondaryTextColor: Color(.secondaryLabel),
        surface: nil,
        firstCandidateHighlightColor: nil,
        pressedCandidateColor: nil,
        gridLineColor: nil,
        emojiChrome: nil,
    )
}
