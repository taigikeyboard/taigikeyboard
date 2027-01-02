// How big the candidate window renders: the Appearance pane's sizes and chrome, resolved to points.

import AppKit

/// The size ladder the Appearance pane offered before the two text sizes were
/// split (RETIRED 2026-11-30, USER: "follow the Linux appearance rows"). Kept
/// for one job: reading a `candidateTextSize` an older build stored, so an
/// upgraded install carries over to the primary and secondary sizes that draw
/// the window exactly as that step did (`RetiredSettingsCleanup`).
///
/// The raw value is the point size; the three spellings of the two-knob ladder
/// before it read as the step nearest the size they rendered
/// (`init(rawValue:)`).
enum CandidateSizeChoice: String, CaseIterable, Sendable {
    case extraSmall = "13"
    case small = "15"
    case standard = "17"
    case large = "20"
    case extraLarge = "23"

    /// The current spellings, plus the text-size ladder's before the merge:
    /// 16pt → 15, 20 → 20, 23 → 23 (USER 2026-09-23).
    init?(rawValue: String) {
        switch rawValue {
        case "small": self = .small
        case "medium": self = .large
        case "large": self = .extraLarge
        default:
            guard let step = Self.allCases.first(where: { $0.rawValue == rawValue }) else { return nil }
            self = step
        }
    }

    /// The step's candidate font size.
    var candidateFontSize: CGFloat {
        switch self {
        case .extraSmall: 13
        case .small: 15
        case .standard: 17
        case .large: 20
        case .extraLarge: 23
        }
    }

    /// What the step drew, as the sizes that replace it: the candidate at the
    /// step's size, the second script at 14/16 of it rounded — the ladder's
    /// annotation scale — and the air left to follow the text, which is
    /// exactly how the ladder sized it (`CandidateMetrics.init`).
    var appearance: CandidateAppearance {
        CandidateAppearance(
            primaryFontSize: candidateFontSize,
            secondaryFontSize: (14 * candidateFontSize / 16).rounded(),
        )
    }
}

/// Every point value the candidate window's geometry is built from, resolved
/// once from the Appearance settings — plus the typefaces it is measured in.
///
/// Upstream MacishType scales one mutable set of static metrics off a single
/// font size (`MacishCandidateItemView.updateFontSize`,
/// `references/MacishType/macos/MacishType/MacishCandidateWindow/
/// MacishCandidateItemView.swift:31-45`; MIT, © 2026 Luke Chang). This port
/// resolves an immutable value instead, threaded through the panels at
/// construction: cells capture metrics when they are made, so a change
/// rebuilds the panels (`CandidatePanel.panel(for:)`) rather than mutating
/// metrics under views that would not follow.
///
/// Base values are upstream's at 16pt. The primary text size scales the
/// text-anchored gaps and the digit hint; the second script has its own size.
/// The air is one number — the cell's side padding — which follows the primary
/// size unless the user set it, and the vertical air and the Tahoe separator
/// inset keep a fixed ratio to it. Scaled values round to whole points the way
/// upstream rounds, so cell arithmetic stays crisp.
struct CandidateMetrics: Equatable, Sendable {
    /// What this value was resolved from, kept so a layout can ask for the
    /// same sizes under a different cell arrangement, and so the panels read
    /// the chrome (corners, highlight, colors) from the same value they were
    /// built at.
    let appearance: CandidateAppearance
    /// The typeface Hanji renders in — one of the bundled roster, one the user
    /// added, or one the Mac has (`CandidateFontSelection`). Not a point value
    /// like the rest of this type, but it belongs here for the two reasons the
    /// sizes do: every measurement below is taken in it, and a cell bakes it
    /// into the labels it builds — so a change to it has to reach the panel
    /// cache's equality check (`CandidatePanel.panel(for:)`) and rebuild the
    /// panels.
    ///
    /// The whole SELECTION rather than the shared roster's case: two custom
    /// fonts are two typefaces, and a value that could not tell them apart
    /// would draw the second in the first's widths and keep its panels.
    let fontSelection: CandidateFontSelection
    /// The typeface romanization renders in. The Hanji typeface unless the
    /// user picked one of its own (`SettingsStore.romanFontSelection`).
    let romanFontSelection: CandidateFontSelection
    let candidateFontSize: CGFloat
    let annotationFontSize: CGFloat
    let candidateAnnotationGap: CGFloat
    /// The digit hint's own size. Text-anchored like the annotation, and half
    /// again upstream's 8pt at the reference size: the digits are what a bare
    /// `1`…`9` keypress now aims at (desktop-core's `keys/intent.rs`), so they have to be
    /// legible at a glance rather than merely present.
    let indexFontSize: CGFloat
    /// Air between the digit's slot and the candidate beside it.
    let indexCandidateGap: CGFloat
    let horizontalPadding: CGFloat
    let verticalPadding: CGFloat
    /// Air between the two scripts of a stacked cell. Text-anchored like the
    /// inline gap it is the vertical counterpart of, and much tighter: two
    /// lines of one candidate read as one thing only while they sit close.
    let stackedLineGap: CGFloat
    /// Where this cell puts its second script. Carried in the metrics because
    /// the metrics are what a cell keeps from when it is made — the cell reads
    /// one value rather than two that could disagree.
    let cellArrangement: CandidateCellArrangement
    /// Whether the key column holds the `⇧` labels of TPS direct candidate
    /// window mode (`CandidateSlotKeySet.hasShiftedLabels`). Here because a
    /// cell keeps the column's width from when it is made, so turning the mode
    /// on or off has to rebuild the panels.
    let drawsShiftedSlotKeys: Bool

    /// How tall one cell renders. An inline cell is one line of candidate; a
    /// stacked one is two line boxes plus the air between them — and keeps
    /// that height for a cell with no annotation, so a page's rows line up.
    /// A whole LIST with no annotation is a different case: it has nothing to
    /// stack, and the panel renders it at the one-line height instead
    /// (`forContent(hasAnnotations:)`).
    ///
    /// Resolved at construction rather than per read: the fonts it measures
    /// are fixed here, and the layouts read this once per cell they place.
    let itemHeight: CGFloat
    /// How far Tahoe pulls a hairline in from the window's rounded edge, so
    /// the separator does not touch the curve. A padding-scaled visual constant,
    /// not a function of the radius it clears — the same value also shortens
    /// the chevron's and the page arrow's separators, split across both ends
    /// (`CandidateChevronView`, `CandidatePageArrowView`), which no radius
    /// would give the right answer for.
    let tahoeSeparatorInset: CGFloat

    /// The face `cell`'s leading line is set in: Hanji's or romanization's,
    /// by which script that line carries (`CandidateAppearance
    /// .leadingLineIsHanji`). The cells' labels and the width arithmetic below
    /// both go through this, so a measurement is always taken in the font the
    /// text is actually drawn in.
    func candidateFont(for cell: CandidateCellContent) -> NSFont {
        candidateFontSelection(for: cell).font(ofSize: candidateFontSize)
    }

    /// The face `cell`'s second line is set in — the other script's.
    func annotationFont(for cell: CandidateCellContent) -> NSFont {
        annotationFontSelection(for: cell).font(ofSize: annotationFontSize)
    }

    private func candidateFontSelection(for cell: CandidateCellContent) -> CandidateFontSelection {
        appearance.leadingLineIsHanji(cell) ? fontSelection : romanFontSelection
    }

    private func annotationFontSelection(for cell: CandidateCellContent) -> CandidateFontSelection {
        appearance.leadingLineIsHanji(cell) ? romanFontSelection : fontSelection
    }

    /// The face the digit hint is set in — the system font, never the user's
    /// candidate typeface: the digit names a key on their keyboard rather than
    /// belonging to the Taigi text, and a CJK face can set ASCII digits at a
    /// width the fixed slot was not measured for.
    var indexFont: NSFont {
        .systemFont(ofSize: indexFontSize)
    }

    /// The radius Tahoe natively rounds the WINDOW to — a capsule for a window
    /// of inline cells, a fixed rounded rectangle for one of stacked cells.
    ///
    /// Upstream takes `itemHeight / 2` unconditionally
    /// (`MacishBasePanel.swift`), which reads as macOS 26's capsule because
    /// every upstream cell is one line ~30pt tall — the size range the system
    /// itself capsules (large controls). A stacked cell is two lines tall at
    /// every text size, where the same formula draws a stadium that dwarfs the
    /// text inside it (USER 2026-08-25, real device).
    ///
    /// Fixed rather than scaled by the text size: how big the window is drawn
    /// is no licence to change the container's shape language, and a radius
    /// that moved with it would round the window differently at every size.
    var tahoeContainerCornerRadius: CGFloat {
        switch cellArrangement {
        case .inline: itemHeight / 2
        case .stacked: Self.stackedContainerCornerRadius
        }
    }

    /// How far Tahoe natively insets the selection from the cell's edge, so
    /// the highlight nests inside the window's own curve rather than touching
    /// it. One inset for both arrangements, so the selection sits the same
    /// distance from the window's edge in a row as in a column; a stacked
    /// cell's wider 4pt took room from its second line.
    var tahoeHighlightInset: CGFloat {
        Self.highlightInset
    }

    /// The radius Tahoe natively draws the selection at: concentric with the
    /// window, which macOS 26 asks for of nested shapes — the inner radius is
    /// the outer one less the padding between them. Stated unclamped; the box
    /// it is drawn in clamps it through `cornerRadius(_:fitting:)`.
    var tahoeHighlightCornerRadius: CGFloat {
        tahoeContainerCornerRadius - tahoeHighlightInset
    }

    /// The radius the window is rounded to under `style`: the user's, or the
    /// generation's native one. Unclamped, like `tahoeContainerCornerRadius`.
    func containerCornerRadius(for style: CandidateWindowStyle) -> CGFloat {
        if let radius = appearance.cornerRadius {
            // Capped at half the cell's height: past it the highlight's
            // concentric radius (this less the inset, `highlightCornerRadius`)
            // would outgrow half its own height, and the two corners could no
            // longer share a center. At the cap the highlight is a pill, as
            // Tahoe's native capsule draws it, so a stored radius reaches the
            // native look. NAMED DIVERGENCE from Linux's stricter
            // `capped_radius` (half the highlight): a Linux cell away from the
            // window edge rounds to the window radius itself, a macOS cell
            // always to it less the inset. Only a radius the user set.
            return min(radius, itemHeight / 2)
        }
        return switch style {
        case .sequoia: Self.sequoiaCornerRadius
        case .tahoe: tahoeContainerCornerRadius
        }
    }

    /// How far the selection is inset from its cell under `style`, or nil
    /// where it paints the whole cell — Sequoia's native row bar.
    ///
    /// A stored fill sets it on both generations: 100 meets the window's edge
    /// (inset 0), 0 insets it by the air above the text — half the cell's
    /// vertical air — on every side, the steps between linearly.
    /// desktop-core's `candidateHighlightFill`, with the cell's air in the
    /// place of Linux's window pad because a macOS cell runs to the window's
    /// edge. One inset on all four sides, so the highlight stays concentric
    /// with the window; it does not shrink to the glyphs sideways, where the
    /// side air is wider.
    func highlightInset(for style: CandidateWindowStyle) -> CGFloat? {
        if let fill = appearance.highlightFill {
            let clamped = CGFloat(min(max(fill, 0), 100))
            // Rounded down: at fill 0 the two insets must not take more than
            // the cell's air, or the highlight would be shorter than the text
            // it sits behind on an odd vertical padding.
            return ((100 - clamped) / 100 * verticalPadding / 2).rounded(.down)
        }
        return switch style {
        case .sequoia: nil
        case .tahoe: tahoeHighlightInset
        }
    }

    /// The radius the selection is drawn at under `style`: concentric with
    /// the window (its radius less the inset between them). Sequoia's native
    /// row bar is square. Unclamped — `cornerRadius(_:fitting:)` holds it to
    /// the box.
    func highlightCornerRadius(for style: CandidateWindowStyle) -> CGFloat {
        guard let inset = highlightInset(for: style) else { return 0 }
        return max(0, containerCornerRadius(for: style) - inset)
    }

    /// `radius`, held to what a box of `size` can round: a radius past half
    /// the shorter side would draw a shape wider than the box it rounds. The
    /// one clamp both the window and the selection go through, so a fixed
    /// radius (`tahoeContainerCornerRadius`) has a single guard rather than one
    /// per drawing site.
    static func cornerRadius(_ radius: CGFloat, fitting size: CGSize) -> CGFloat {
        min(radius, min(size.width, size.height) / 2)
    }

    /// `base`, stated at the reference 16pt, scaled to this metrics' text size
    /// and rounded to a whole point. What the chevron and page-arrow views
    /// size their symbols and reserved widths by, so the rounding policy lives
    /// here rather than in each of them — and the scale is the TEXT one, as
    /// upstream ties them (`MacishChevronView.swift:58-67`).
    func scaledSymbolMetric(_ base: CGFloat) -> CGFloat {
        (base * candidateFontSize / Self.baseCandidateFontSize).rounded()
    }

    /// Upstream's reference values at 16pt (`Base16Metrics`) — except the
    /// annotation gap, retuned from upstream's 11: the second script is a
    /// reading aid, not a footnote, so it sits closer to the candidate it
    /// annotates (USER 2026-08-21).
    private static let baseCandidateFontSize: CGFloat = 16
    private static let baseCandidateAnnotationGap: CGFloat = 7
    private static let baseIndexFontSize: CGFloat = 10
    private static let baseIndexCandidateGap: CGFloat = 2
    /// What the slot adds to the digit's own size — upstream's `indexFontSize
    /// + 2` (`MacishCandidateItemView.swift:22-24`), enough for a digit's
    /// bearing on either side.
    private static let indexSlotPadding: CGFloat = 2
    /// The side air at the reference size, when it follows the text.
    private static let baseHorizontalPadding: CGFloat = 11
    private static let baseStackedLineGap: CGFloat = 2
    /// What a window of two-line cells rounds to — see
    /// `tahoeContainerCornerRadius` for why it is a constant and not a scale.
    private static let stackedContainerCornerRadius: CGFloat = 16
    /// Sequoia's native window radius.
    static let sequoiaCornerRadius: CGFloat = 6
    /// Upstream's inset, which a capsule needs no more of than a hairline's
    /// worth (`MacishCandidateItemView.swift`).
    private static let highlightInset: CGFloat = 2

    /// The vertical air (both sides together) for a side padding of
    /// `padding`: 17/20 of it, rounded half up, in whole points.
    ///
    /// The ratio is the one the size ladder's two paddings kept — upstream's
    /// 14pt vertical base at the 0.7 chrome ratio against its 11pt side base
    /// (USER 2026-09-23) — chosen so that every former step resolves to the
    /// vertical air it drew (`CandidateMetricsTests`). Integer arithmetic, so
    /// no step sits on a binary-fraction rounding edge.
    static func verticalPadding(forSidePadding padding: Int) -> CGFloat {
        CGFloat((padding * 17 + 10) / 20)
    }

    /// The Tahoe separator inset for a side padding of `padding`: 56/110 of
    /// it rounded half up — the ladder's 8pt base at the 0.7 chrome ratio
    /// against the 11pt side base, so every former step keeps its inset.
    static func tahoeSeparatorInset(forSidePadding padding: Int) -> CGFloat {
        CGFloat((padding * 56 + 55) / 110)
    }

    /// The side padding that follows a primary size of `primaryFontSize`.
    static func followingPadding(forPrimaryFontSize primaryFontSize: CGFloat) -> CGFloat {
        (baseHorizontalPadding * primaryFontSize / baseCandidateFontSize).rounded()
    }

    init(
        appearance: CandidateAppearance = .native,
        fontSelection: CandidateFontSelection = .default,
        romanFontSelection: CandidateFontSelection? = nil,
        cellArrangement: CandidateCellArrangement = .inline,
        drawsShiftedSlotKeys: Bool = false,
    ) {
        let textScale = appearance.primaryFontSize / Self.baseCandidateFontSize
        let romanFontSelection = romanFontSelection ?? fontSelection
        // Which script leads decides only which face a line is set in, so
        // with one face for both it changes nothing drawn — normalized, so a
        // swap does not make the panel cache rebuild every panel for nothing.
        var appearance = appearance
        if romanFontSelection == fontSelection {
            appearance.hanjiLeads = true
        }
        self.appearance = appearance
        self.fontSelection = fontSelection
        self.romanFontSelection = romanFontSelection
        candidateFontSize = appearance.primaryFontSize
        annotationFontSize = appearance.secondaryFontSize
        candidateAnnotationGap = (Self.baseCandidateAnnotationGap * textScale).rounded()
        indexFontSize = (Self.baseIndexFontSize * textScale).rounded()
        indexCandidateGap = (Self.baseIndexCandidateGap * textScale).rounded()
        stackedLineGap = (Self.baseStackedLineGap * textScale).rounded()
        // Side air keeps upstream's full ratio: the capsule highlight's end
        // curves eat into the cell's edge, so a tighter ratio left the text
        // touching or crossing the rounded corners at the smaller sizes. The
        // vertical air keeps the tighter ladder ratio to it.
        let sidePadding = appearance.padding ?? Self.followingPadding(forPrimaryFontSize: candidateFontSize)
        horizontalPadding = sidePadding
        verticalPadding = Self.verticalPadding(forSidePadding: Int(sidePadding))
        tahoeSeparatorInset = Self.tahoeSeparatorInset(forSidePadding: Int(sidePadding))
        self.cellArrangement = cellArrangement
        self.drawsShiftedSlotKeys = drawsShiftedSlotKeys
        let faces = fontSelection == romanFontSelection ? [fontSelection] : [fontSelection, romanFontSelection]
        let primarySize = appearance.primaryFontSize
        let secondarySize = appearance.secondaryFontSize
        let padding = verticalPadding
        switch cellArrangement {
        case .inline:
            // The point size is what the four bundled faces need: their line
            // boxes fit the row it gives. A face the user brought, or one the
            // OS supplies, has no such guarantee — tall ascenders, stacked
            // diacritics and a fallback glyph all draw outside it — so those
            // are given their own measured line box instead. Bundled
            // selections keep the arithmetic they shipped with, exactly. With
            // two typefaces, either can lead a row, so the row holds both.
            // The two lines share a baseline, so the row is sized from the
            // larger of the two sizes (Linux: the shared-baseline box,
            // `taigikeyboard-popup` `layout.rs`); a secondary size at or below
            // the primary leaves every former step's row as it was.
            let lineSize = max(primarySize, secondarySize)
            if faces.contains(where: \.requiresLineBoxMeasurement) {
                let lineBox = Self.maxLineHeight(of: faces, ofSize: lineSize)
                itemHeight = (max(lineSize, lineBox) + padding).rounded(.up)
            } else {
                itemHeight = lineSize + padding
            }
        case .stacked:
            // Either typeface can be on either line, so each line holds the
            // taller of the two at its size.
            let leading = Self.maxLineHeight(of: faces, ofSize: primarySize)
            let second = Self.maxLineHeight(of: faces, ofSize: secondarySize)
            itemHeight = (leading + second + stackedLineGap + padding).rounded(.up)
        }
    }

    /// The same metrics with `hanjiLeads` as the swap now stands — which
    /// typeface each line of a paired cell is set in, and nothing else: no
    /// size, padding or height reads it, so an open window can take it
    /// without being rebuilt (`CandidateBasePanel.adoptSwap(from:)`).
    func withHanjiLeads(_ hanjiLeads: Bool) -> CandidateMetrics {
        var appearance = appearance
        appearance.hanjiLeads = hanjiLeads
        return CandidateMetrics(
            appearance: appearance,
            fontSelection: fontSelection,
            romanFontSelection: romanFontSelection,
            cellArrangement: cellArrangement,
            drawsShiftedSlotKeys: drawsShiftedSlotKeys,
        )
    }

    /// The same sizes, resolved for a layout that arranges its cells
    /// differently.
    func arranged(_ arrangement: CandidateCellArrangement) -> CandidateMetrics {
        CandidateMetrics(
            appearance: appearance,
            fontSelection: fontSelection,
            romanFontSelection: romanFontSelection,
            cellArrangement: arrangement,
            drawsShiftedSlotKeys: drawsShiftedSlotKeys,
        )
    }

    /// The same sizes, resolved for the content a panel is about to show: a
    /// stacked list in which NO cell carries an annotation — Romanization Only, or
    /// Hanji with Romanization's one-script cells — has nothing to put on a second line, and
    /// renders as inline cells (USER 2026-09-02: no second-line air). One
    /// annotated cell keeps the stacked height for the whole list. Re-resolved
    /// per show and per in-place update — `CandidateBasePanel.metrics` has when.
    func forContent(hasAnnotations: Bool) -> CandidateMetrics {
        guard cellArrangement == .stacked, !hasAnnotations else { return self }
        return arranged(.inline)
    }

    /// The tallest line box any of `faces` draws in at `size`.
    private static func maxLineHeight(of faces: [CandidateFontSelection], ofSize size: CGFloat) -> CGFloat {
        faces.map { lineHeight(of: $0.font(ofSize: size)) }.max() ?? 0
    }

    /// The line box `font` draws in — AppKit's own answer rather than
    /// font-metric arithmetic, because what a stacked cell has to hold is
    /// exactly what the text system lays a `NSTextField` line out in.
    ///
    /// Answered for the chosen face itself: a stacked cell's height is fixed at
    /// construction, so it has to be the height of the font the labels are
    /// actually set in, not of the system font.
    /// Not memoized, unlike `primaryColumnFloor`: this runs in the
    /// initializer, which is not main-actor isolated, so a shared cache would
    /// need a lock of its own — and the measurement is two per stacked metrics
    /// value against a lock on every candidate window.
    private static func lineHeight(of font: NSFont) -> CGFloat {
        NSLayoutManager().defaultLineHeight(for: font)
    }
}

@MainActor
extension CandidateMetrics {
    /// The narrowest a cell renders: enough for one full-width glyph and no
    /// annotation. Measured rather than assumed equal to the font size, because
    /// a full-width advance can round up past it on some macOS versions — and
    /// the packing budget (`HorizontalPageLayout`) must agree with
    /// `measureWidth` about minimums or a page drops a column.
    var baseWidth: CGFloat {
        2 * horizontalPadding + indexColumnWidth + primaryColumnFloor
    }

    /// The slot the key is centred in: wide enough for every form of its kind,
    /// bare or `⇧`, so the column keeps one width across tone schemes and
    /// widens only in TPS direct candidate window mode
    /// (`CandidateIndexLabel.widestLabelForms(shifted:)`). Measured at the index font,
    /// which is the system's — the slot has to hold `⌥9`, not just `9`.
    ///
    /// Cached per size and label kind for the reason `primaryColumnFloor` is: every cell of
    /// every keystroke's list reads it, and the answer cannot change.
    var indexWidth: CGFloat {
        let key = IndexWidthKey(fontSize: indexFontSize, shifted: drawsShiftedSlotKeys)
        if let cached = Self.indexWidths[key] {
            return cached
        }
        let font = indexFont
        let widest = CandidateIndexLabel.widestLabelForms(shifted: drawsShiftedSlotKeys)
            .map { ceil(($0 as NSString).size(withAttributes: [.font: font]).width) }
            .max() ?? indexFontSize
        let width = widest + Self.indexSlotPadding
        Self.indexWidths[key] = width
        return width
    }

    private struct IndexWidthKey: Hashable {
        let fontSize: CGFloat
        let shifted: Bool
    }

    private static var indexWidths: [IndexWidthKey: CGFloat] = [:]

    /// What the key column costs a cell: its slot plus the gap after it.
    /// Charged to every cell, including the ones whose position carries no
    /// key, because the slot is what keeps the candidates on one x.
    var indexColumnWidth: CGFloat {
        indexWidth + indexCandidateGap
    }

    /// The candidate column never renders narrower than one full-width glyph,
    /// which is what keeps single-character cells from collapsing.
    ///
    /// Cached per typeface and size, because `measureWidth` reads it once per
    /// candidate and a list runs to `maxDisplayCandidates` on every keystroke:
    /// measuring the same glyph two hundred times a keypress is work whose
    /// answer cannot change. The key is that pair rather than the whole metrics,
    /// since nothing else here moves the measurement — and it is the pair rather
    /// than the size because the measurement is taken in the FACE: the four
    /// bundled ones all render 「永」 at one em today, which is a fact about
    /// full-width CJK advances, not a licence to key on the size alone.
    var primaryColumnFloor: CGFloat {
        let key = PrimaryColumnFloorKey(fontSelection: fontSelection, fontSize: candidateFontSize)
        if let cached = Self.primaryColumnFloors[key] {
            return cached
        }
        let width = Self.textWidth("永", in: fontSelection, ofSize: candidateFontSize)
        let floor = max(candidateFontSize, width)
        Self.primaryColumnFloors[key] = floor
        return floor
    }

    /// What a cached floor was measured for.
    private struct PrimaryColumnFloorKey: Hashable {
        let fontSelection: CandidateFontSelection
        let fontSize: CGFloat
    }

    private static var primaryColumnFloors: [PrimaryColumnFloorKey: CGFloat] = [:]

    /// `text` set in the typeface, in whole points. Kept, because consecutive keys
    /// list many of the same candidates and measuring is most of sizing a list.
    private static func textWidth(
        _ text: String, in fontSelection: CandidateFontSelection, ofSize fontSize: CGFloat,
    ) -> CGFloat {
        let key = TextWidthKey(
            text: text, encodedLength: text.utf8.count, fontSelection: fontSelection, fontSize: fontSize,
        )
        if let kept = textWidths[key] {
            return kept
        }
        let width = ceil((text as NSString).size(withAttributes: [.font: fontSelection.font(ofSize: fontSize)]).width)
        if textWidths.count >= maximumTextWidths {
            textWidths.removeAll(keepingCapacity: true)
        }
        textWidths[key] = width
        return width
    }

    private struct TextWidthKey: Hashable {
        let text: String
        /// Tells a composed tone mark from a combining one: the two strings
        /// compare equal, and a font can set them at different widths.
        let encodedLength: Int
        /// The selection, not its font: a kept font can stop Core Text from
        /// unregistering a typeface the user removes.
        let fontSelection: CandidateFontSelection
        let fontSize: CGFloat
    }

    private static let maximumTextWidths = 4096
    private static var textWidths: [TextWidthKey: CGFloat] = [:]

    /// Drops every kept measurement because the registration list moved
    /// (`FontRegistryObserver`): the same font can now set a text in other
    /// glyphs.
    static func forgetMeasurements() {
        primaryColumnFloors.removeAll()
        textWidths.removeAll()
    }

    /// The width a cell wants for `cell`. Font-based rather than going through
    /// a template view: with fixed chrome widths, the sum is what the cell
    /// fills (`CandidateItemView.layoutLabels`).
    func measureWidth(_ cell: CandidateCellContent) -> CGFloat {
        let primaryWidth = measurePrimaryWidth(cell)
        switch cellArrangement {
        case .inline:
            return inlineRowWidth(primaryColumnWidth: primaryWidth, annotationWidth: annotationWidth(cell))
        case .stacked:
            // The two scripts are on top of each other, so the cell is as wide
            // as the WIDER of them — not as wide as both plus a gap.
            return horizontalPadding + indexColumnWidth
                + max(primaryColumnFloor, primaryWidth, annotationTextWidth(cell))
                + horizontalPadding
        }
    }

    /// The width an inline row needs for a candidate column `primaryColumnWidth`
    /// wide (floored at one glyph) with `annotationWidth` — gap included,
    /// `annotationWidth(_:)` — beside it. Takes the two columns apart because a
    /// list whose rows share one candidate column is as wide as the widest
    /// column PLUS the widest annotation, which can come from different rows.
    func inlineRowWidth(primaryColumnWidth: CGFloat, annotationWidth: CGFloat) -> CGFloat {
        horizontalPadding + indexColumnWidth + max(primaryColumnFloor, primaryColumnWidth)
            + annotationWidth + horizontalPadding
    }

    /// The width a column of inline rows sharing one candidate column takes:
    /// the widest column plus the widest annotation (`inlineRowWidth`),
    /// floored at one slot and capped at `budget` — itself never below one
    /// slot. What the vertical list and the collapsed vertical expandable
    /// column both size to.
    func inlineColumnWidth(widestPrimary: CGFloat, widestAnnotation: CGFloat, budget: CGFloat) -> CGFloat {
        let widest = inlineRowWidth(primaryColumnWidth: widestPrimary, annotationWidth: widestAnnotation)
        return min(max(widest, baseWidth), max(baseWidth, budget))
    }

    /// The candidate column's width for `cell`'s leading line alone — what
    /// the vertical layout aligns its rows on, so every annotation in the
    /// column starts at the same x. Measured in the face and size that line
    /// is drawn in, never the annotation's.
    func measurePrimaryWidth(_ cell: CandidateCellContent) -> CGFloat {
        Self.textWidth(cell.text, in: candidateFontSelection(for: cell), ofSize: candidateFontSize)
    }

    /// The widest the candidate column can be in a cell `cellWidth` points
    /// across, leaving the leading padding and `trailingInset` their room. A layout that
    /// aligns a column across rows clamps to this: a column wider than the cell
    /// cannot be honoured, and asking for it anyway would push the text past
    /// the cell's edge.
    func maximumPrimaryColumnWidth(inCellWidth cellWidth: CGFloat, trailingInset: CGFloat) -> CGFloat {
        max(candidateFontSize, cellWidth - horizontalPadding - indexColumnWidth - trailingInset)
    }

    /// The gap plus the annotation itself, or nothing at all when there is no
    /// annotation — an absent second script must cost the cell no width. An
    /// empty string counts as absent, the way `CandidateCellContent` reads it:
    /// charging the gap for it would reserve room beside nothing. The cell
    /// normalizes it (`CandidateCellContent.init`), so nil is the one check.
    func annotationWidth(_ cell: CandidateCellContent) -> CGFloat {
        guard cell.annotation != nil else { return 0 }
        return candidateAnnotationGap + annotationTextWidth(cell)
    }

    /// The annotation's own width, without the gap that separates it from an
    /// inline candidate — what a stacked cell measures, its second line having
    /// no candidate beside it to be separated from.
    func annotationTextWidth(_ cell: CandidateCellContent) -> CGFloat {
        guard let annotation = cell.annotation else { return 0 }
        return Self.textWidth(annotation, in: annotationFontSelection(for: cell), ofSize: annotationFontSize)
    }
}
