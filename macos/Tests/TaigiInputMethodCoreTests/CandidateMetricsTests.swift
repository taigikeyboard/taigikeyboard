// What the size choice resolves to, and the cell arithmetic built on it.

@testable import TaigiInputMethodCore
import XCTest

/// The candidate window's size metrics: the ladder, the scaling, and the
/// width arithmetic every layout packs and aligns by.
final class CandidateMetricsTests: XCTestCase {
    private let defaultMetrics = TestFixtures.defaultCandidateMetrics

    // MARK: - Ladder

    /// Every step, pinned literally. One knob scales the text AND the air:
    /// the paddings are upstream's times `chromeRatio` 0.7 times the text
    /// scale, so the window keeps one proportion at every size.
    ///
    /// Horizontal padding is 11 * scale (no chrome ratio) so text clears the
    /// highlight's rounded ends: 13→9, 15→10, 17→12, 20→14, 23→16.
    /// Vertical padding base is 14: v 13→8, 15→9, 17→10, 20→12, 23→14, so
    /// item heights are 21 / 24 / 27 / 32 / 37. The "h", "v" and "item"
    /// figures in the trace below predate these changes.
    /// trace, scale = size / 16, chrome = 0.7 * scale:
    /// 13 — ann 14*.8125=11.4→11, gap 7*.8125=5.7→6, h 9*.56875=5.1→5,
    ///      v 12*.56875=6.8→7, tahoe 8*.56875=4.55→5, item 13+7=20;
    /// 15 — ann 13.1→13, gap 6.6→7, h 5.9→6, v 7.9→8, tahoe 5.25→5, item 23;
    /// 17 — ann 14.9→15, gap 7.4→7, h 6.7→7, v 8.9→9, tahoe 5.95→6, item 26;
    /// 20 — ann 17.5→18, gap 8.75→9, h 7.9→8, v 10.5→11, tahoe 7, item 31;
    /// 23 — ann 20.1→20, gap 10.1→10, h 9.06→9, v 12.1→12, tahoe 8.05→8,
    ///      item 35.
    func testEveryStep_resolvesToItsTracedValues() {
        let resolved = CandidateSizeChoice.allCases.map { size in
            let metrics = CandidateMetrics(appearance: size.appearance)
            return [
                metrics.candidateFontSize, metrics.annotationFontSize, metrics.candidateAnnotationGap,
                metrics.horizontalPadding, metrics.verticalPadding, metrics.tahoeSeparatorInset,
                metrics.itemHeight,
            ]
        }

        XCTAssertEqual(resolved, [
            [13, 11, 6, 9, 8, 5, 21],
            [15, 13, 7, 10, 9, 5, 24],
            [17, 15, 7, 12, 10, 6, 27],
            [20, 18, 9, 14, 12, 7, 32],
            [23, 20, 10, 16, 14, 8, 37],
        ])
    }

    /// A fresh install renders at Standard — a step smaller than the two-knob
    /// ladder's default of 20pt text in a 30pt row (USER 2026-09-23: the
    /// standard size was still too big).
    func testDefault_isTheStandardStep() {
        XCTAssertEqual(defaultMetrics.appearance, CandidateSizeChoice.standard.appearance)
        XCTAssertEqual(defaultMetrics.candidateFontSize, 17)
        XCTAssertEqual(defaultMetrics.itemHeight, 27)
    }

    /// The ladder is declared smallest-first, which is the order the slider
    /// runs in.
    func testLadder_risesWithEveryStep() {
        XCTAssertEqual(CandidateSizeChoice.allCases.map(\.candidateFontSize), [13, 15, 17, 20, 23])
    }

    /// The symbol scaler is anchored at the 16pt reference, which no step
    /// sits on any more: the chevron and page arrows scale with the text.
    func testSymbolMetrics_scaleWithTheText() {
        XCTAssertEqual(CandidateMetrics(appearance: CandidateSizeChoice.large.appearance).scaledSymbolMetric(8), 10)
        XCTAssertEqual(CandidateMetrics(appearance: CandidateSizeChoice.extraSmall.appearance).scaledSymbolMetric(8), 7)
    }

    // MARK: - One knob

    /// Every step moves the text and the air together — no step may grow one
    /// while shrinking the other, and none may collide with its neighbour.
    func testEachStep_growsTheTextAndTheAirTogether() {
        for (smaller, larger) in zip(CandidateSizeChoice.allCases, CandidateSizeChoice.allCases.dropFirst()) {
            let small = CandidateMetrics(appearance: smaller.appearance)
            let large = CandidateMetrics(appearance: larger.appearance)
            let label = "\(smaller) → \(larger)"

            XCTAssertGreaterThan(large.candidateFontSize, small.candidateFontSize, label)
            XCTAssertGreaterThanOrEqual(large.annotationFontSize, small.annotationFontSize, label)
            XCTAssertGreaterThanOrEqual(large.horizontalPadding, small.horizontalPadding, label)
            XCTAssertGreaterThanOrEqual(large.verticalPadding, small.verticalPadding, label)
            XCTAssertGreaterThan(large.itemHeight, small.itemHeight, label)
        }
    }

    /// Scaled values land on whole points, the way upstream rounds them
    /// (`MacishCandidateItemView.updateFontSize`) — a fractional padding would
    /// put every cell edge on a half pixel.
    func testScaledValues_areWholePoints() {
        for size in CandidateSizeChoice.allCases {
            let metrics = CandidateMetrics(appearance: size.appearance)
            for value in [
                metrics.annotationFontSize, metrics.candidateAnnotationGap,
                metrics.horizontalPadding, metrics.verticalPadding, metrics.tahoeSeparatorInset,
                metrics.scaledSymbolMetric(11), metrics.scaledSymbolMetric(8),
            ] {
                XCTAssertEqual(value, value.rounded(), "\(size) is fractional")
            }
        }
    }

    // MARK: - Panel-cache invalidation

    /// `CandidatePanel` decides whether to rebuild every cached panel by
    /// comparing the metrics it built them at against the current ones, so
    /// each step must resolve to its own value: two steps that compared equal
    /// would leave a panel rendering at the size the user just moved away from.
    func testEveryStep_resolvesToDistinctMetrics() {
        let resolved = CandidateSizeChoice.allCases.map { CandidateMetrics(appearance: $0.appearance) }

        XCTAssertEqual(Set(resolved.map(\.itemHeight)).count, resolved.count)
        for (index, metrics) in resolved.enumerated() {
            XCTAssertFalse(resolved[..<index].contains(metrics), "\(metrics.appearance) collides")
        }
    }

    // MARK: - Content-resolved height

    /// A stacked layout showing a list with no annotated cell — Romanization Only, or
    /// Hanji with Romanization where every cell is one script — has nothing to stack, and
    /// renders one line tall: the inline metrics, capsule and inset included
    /// (USER 2026-09-02: no second-line air under Romanization Only).
    func testStackedMetrics_withNoAnnotatedCell_resolveToTheOneLineHeight() {
        let stacked = defaultMetrics.arranged(.stacked)

        XCTAssertEqual(stacked.forContent(hasAnnotations: false), defaultMetrics.arranged(.inline))
    }

    /// One annotated cell in the list keeps the two-line height for the whole
    /// list — Hanji–Romanization Pairing's mixed lists (a §34 literal beside Hanji rows) line up.
    func testStackedMetrics_withAnAnnotatedCell_keepTheTwoLineHeight() {
        let stacked = defaultMetrics.arranged(.stacked)

        XCTAssertEqual(stacked.forContent(hasAnnotations: true), stacked)
    }

    /// The inline arrangement is already one line either way.
    func testInlineMetrics_areUnchangedByTheContent() {
        for hasAnnotations in [false, true] {
            XCTAssertEqual(defaultMetrics.forContent(hasAnnotations: hasAnnotations), defaultMetrics)
        }
    }

    // MARK: - The Appearance rows

    /// An untouched row is the native window; a stored padding replaces the
    /// side air, and the vertical air and the separator inset keep the ratio
    /// the ladder drew them at.
    func testStoredPadding_setsTheSideAirAndKeepsTheRatios() {
        var appearance = CandidateSizeChoice.standard.appearance
        appearance.padding = 20
        let metrics = CandidateMetrics(appearance: appearance)

        XCTAssertEqual(metrics.horizontalPadding, 20)
        XCTAssertEqual(metrics.verticalPadding, 17)
        XCTAssertEqual(metrics.tahoeSeparatorInset, 10)
        XCTAssertEqual(metrics.itemHeight, 17 + 17)
    }

    /// The air follows the primary size while untouched, so a size moved in
    /// the new rows grows the window the way the ladder did.
    func testUntouchedPadding_followsThePrimarySize() {
        let small = CandidateMetrics(appearance: CandidateAppearance(primaryFontSize: 12, secondaryFontSize: 11))
        let large = CandidateMetrics(appearance: CandidateAppearance(primaryFontSize: 40, secondaryFontSize: 30))

        XCTAssertLessThan(small.horizontalPadding, large.horizontalPadding)
        XCTAssertEqual(large.horizontalPadding, CandidateMetrics.followingPadding(forPrimaryFontSize: 40))
    }

    /// The second script has its own size; the gaps and the digit stay with
    /// the primary one.
    func testSecondarySize_movesTheSecondScriptAlone() {
        let base = CandidateMetrics(appearance: CandidateSizeChoice.standard.appearance)
        var appearance = CandidateSizeChoice.standard.appearance
        appearance.secondaryFontSize = 30
        let larger = CandidateMetrics(appearance: appearance)

        XCTAssertEqual(larger.annotationFontSize, 30)
        XCTAssertEqual(larger.candidateFontSize, base.candidateFontSize)
        XCTAssertEqual(larger.candidateAnnotationGap, base.candidateAnnotationGap)
        XCTAssertEqual(larger.indexFontSize, base.indexFontSize)
    }

    /// Native corners per generation; a stored radius is the window's on both.
    func testCornerRadius_isNativeUntilStored() {
        XCTAssertEqual(defaultMetrics.containerCornerRadius(for: .sequoia), 6)
        XCTAssertEqual(defaultMetrics.containerCornerRadius(for: .tahoe), defaultMetrics.tahoeContainerCornerRadius)

        var appearance = CandidateSizeChoice.standard.appearance
        appearance.cornerRadius = 0
        let square = CandidateMetrics(appearance: appearance)
        XCTAssertEqual(square.containerCornerRadius(for: .sequoia), 0)
        XCTAssertEqual(square.containerCornerRadius(for: .tahoe), 0)
    }

    /// Native highlight: Sequoia's whole-cell bar, Tahoe's hairline-inset
    /// pill. A stored fill insets both from 0 (meets the edge) to the cell's
    /// vertical air (the text's own box), concentric with the window.
    func testHighlightFill_isNativeUntilStored() {
        XCTAssertNil(defaultMetrics.highlightInset(for: .sequoia))
        XCTAssertEqual(defaultMetrics.highlightCornerRadius(for: .sequoia), 0)
        XCTAssertEqual(defaultMetrics.highlightInset(for: .tahoe), 2)
        XCTAssertEqual(defaultMetrics.highlightCornerRadius(for: .tahoe), defaultMetrics.tahoeHighlightCornerRadius)

        // Standard's vertical air is 10: fill 50 is 2.5, rounded down.
        for (fill, inset) in [(100, 0.0), (50, 2.0), (0, 5.0)] as [(Int, CGFloat)] {
            var appearance = CandidateSizeChoice.standard.appearance
            appearance.highlightFill = fill
            let metrics = CandidateMetrics(appearance: appearance)
            for style in [CandidateWindowStyle.sequoia, .tahoe] {
                XCTAssertEqual(metrics.highlightInset(for: style), inset, "\(fill) \(style)")
                XCTAssertEqual(
                    metrics.highlightCornerRadius(for: style),
                    max(0, metrics.containerCornerRadius(for: style) - inset),
                    "\(fill) \(style)",
                )
            }
        }
    }

    /// The five steps the Linux row offers, both ways.
    func testHighlightFillSteps_matchTheLinuxRow() {
        XCTAssertEqual((1 ... 5).map(CandidateHighlightFillStep.storedValue(forStep:)), [0, 25, 50, 75, 100])
        XCTAssertEqual([0, 10, 13, 60, 100, 140].map(CandidateHighlightFillStep.step(forStored:)), [1, 1, 2, 3, 5, 5])
    }

    /// Each line takes its script's typeface: a paired cell by the swap, a
    /// one-script cell by its text.
    func testTwoTypefaces_setEachLineInItsScriptsFace() {
        let roman = CandidateFontSelection.builtIn(.iansui)
        let hanjiFirst = CandidateMetrics(appearance: CandidateSizeChoice.standard.appearance, romanFontSelection: roman)
        var swapped = CandidateSizeChoice.standard.appearance
        swapped.hanjiLeads = false
        let romanFirst = CandidateMetrics(appearance: swapped, romanFontSelection: roman)
        let romanFont = roman.font(ofSize: hanjiFirst.candidateFontSize).fontName
        let hanjiFont = CandidateFontSelection.default.font(ofSize: hanjiFirst.candidateFontSize).fontName

        let paired = CandidateCellContent(text: "台語", annotation: "tâi-gí")
        XCTAssertEqual(hanjiFirst.candidateFont(for: paired).fontName, hanjiFont)
        XCTAssertEqual(hanjiFirst.annotationFont(for: paired).fontName, roman.font(ofSize: 15).fontName)
        XCTAssertEqual(romanFirst.candidateFont(for: CandidateCellContent(text: "tâi-gí", annotation: "台語")).fontName, romanFont)

        XCTAssertEqual(hanjiFirst.candidateFont(for: CandidateCellContent(text: "tâi-gí", annotation: nil)).fontName, romanFont)
        XCTAssertEqual(hanjiFirst.candidateFont(for: CandidateCellContent(text: "ㄊㄞˊ", annotation: nil)).fontName, hanjiFont)
        XCTAssertNotEqual(hanjiFirst, CandidateMetrics(appearance: CandidateSizeChoice.standard.appearance))
    }

    /// With one typeface for both scripts the swap draws nothing differently,
    /// so it must not change the metrics — the panel cache would rebuild every
    /// panel on each swap shortcut for nothing.
    func testSwap_withOneTypeface_leavesTheMetricsEqual() {
        var swapped = CandidateSizeChoice.standard.appearance
        swapped.hanjiLeads = false

        XCTAssertEqual(
            CandidateMetrics(appearance: swapped),
            CandidateMetrics(appearance: CandidateSizeChoice.standard.appearance),
        )
        XCTAssertNotEqual(
            CandidateMetrics(appearance: swapped, romanFontSelection: .builtIn(.iansui)),
            CandidateMetrics(appearance: CandidateSizeChoice.standard.appearance, romanFontSelection: .builtIn(.iansui)),
        )
    }

    /// No romanization typeface is the Hanji one — the same metrics as before
    /// the two were split, so the panels are not rebuilt for nothing.
    func testNoRomanTypeface_isTheHanjiTypeface() {
        let metrics = CandidateMetrics(appearance: .native, fontSelection: .builtIn(.genYoMin))

        XCTAssertEqual(metrics.romanFontSelection, .builtIn(.genYoMin))
        XCTAssertEqual(
            metrics,
            CandidateMetrics(appearance: .native, fontSelection: .builtIn(.genYoMin), romanFontSelection: .builtIn(.genYoMin)),
        )
    }

    // MARK: - Tahoe shape policy

    /// A window of one-line cells keeps upstream's capsule: at 20-35pt those
    /// cells are the size range macOS itself capsules, and the selection sits
    /// a hairline inside it.
    ///
    /// trace: Standard inline → itemHeight 27, container 13.5, inset 2, highlight 11.5.
    func testInlineArrangement_keepsTheCapsuleAndItsHairlineInset() {
        let inline = defaultMetrics.arranged(.inline)

        XCTAssertEqual(inline.tahoeContainerCornerRadius, inline.itemHeight / 2)
        XCTAssertEqual(inline.tahoeHighlightInset, 2)
    }

    /// A window of two-line cells rounds to a fixed rectangle instead: the
    /// capsule formula reads as a stadium once a cell is twice a control tall
    /// (USER 2026-08-25). The shape is the arrangement's, not the size's: how
    /// big the window is drawn may not round it differently.
    ///
    /// trace: container 16, inset 2, highlight 14 at every step.
    func testStackedArrangement_roundsToAFixedRectangleAtEveryStep() {
        for size in CandidateSizeChoice.allCases {
            let metrics = CandidateMetrics(appearance: size.appearance, cellArrangement: .stacked)
            let label = "\(size)"

            XCTAssertEqual(metrics.tahoeContainerCornerRadius, 16, label)
            XCTAssertEqual(metrics.tahoeHighlightInset, 2, label)
            XCTAssertEqual(metrics.tahoeHighlightCornerRadius, 14, label)
            XCTAssertLessThan(
                metrics.tahoeContainerCornerRadius, metrics.itemHeight / 2,
                "\(label): a stacked cell that still resolved to a capsule would not have "
                    + "been fixed",
            )
        }
    }

    /// macOS 26 asks nested shapes to be concentric — the inner radius is the
    /// outer one less the padding between them.
    func testHighlightRadius_isTheContainersLessTheInsetEverywhere() {
        for size in CandidateSizeChoice.allCases {
            for arrangement in [CandidateCellArrangement.inline, .stacked] {
                let metrics = CandidateMetrics(appearance: size.appearance, cellArrangement: arrangement)

                XCTAssertEqual(
                    metrics.tahoeContainerCornerRadius - metrics.tahoeHighlightCornerRadius,
                    metrics.tahoeHighlightInset,
                    "\(size)/\(arrangement)",
                )
            }
        }
    }

    /// The one clamp both the window and the selection are drawn through: a
    /// radius past half the shorter side would round a shape wider than the box
    /// it is rounding, which a FIXED radius has no other guard against.
    func testCornerRadiusClamp_holdsARadiusToWhatTheBoxCanRound() {
        let radius = defaultMetrics.arranged(.stacked).tahoeContainerCornerRadius

        // Roomy in both axes: the radius is what the caller asked for.
        XCTAssertEqual(
            CandidateMetrics.cornerRadius(radius, fitting: CGSize(width: 200, height: 57)), radius,
        )
        // Either axis alone can be the binding one.
        XCTAssertEqual(
            CandidateMetrics.cornerRadius(radius, fitting: CGSize(width: 10, height: 57)), 5,
        )
        XCTAssertEqual(
            CandidateMetrics.cornerRadius(radius, fitting: CGSize(width: 200, height: 24)), 12,
        )
    }

    // MARK: - Measurement

    @MainActor
    func testAnnotation_widensTheCell() {
        let bare = defaultMetrics.measureWidth(CandidateCellContent(text: "tâi-gí", annotation: nil))
        let annotated = defaultMetrics.measureWidth(
            CandidateCellContent(text: "tâi-gí", annotation: "台語"),
        )

        XCTAssertGreaterThan(annotated, bare)
    }

    /// The gap is charged only when there is something to separate — an absent
    /// annotation must cost the cell nothing at all.
    @MainActor
    func testAbsentAnnotation_costsNoWidth() {
        XCTAssertEqual(defaultMetrics.annotationWidth(CandidateCellContent(text: "tâi", annotation: nil)), 0)
        XCTAssertEqual(defaultMetrics.annotationWidth(CandidateCellContent(text: "tâi", annotation: "")), 0)
    }

    /// The annotation is measured at ITS font, not the candidate's — measuring
    /// at the candidate font would over-reserve on every two-script cell.
    @MainActor
    func testAnnotation_isMeasuredAtTheAnnotationFont() {
        let text = "台語"
        let measured = defaultMetrics.annotationWidth(CandidateCellContent(text: "tâi-gí", annotation: text))
            - defaultMetrics.candidateAnnotationGap

        XCTAssertEqual(measured, ceil(TestFixtures.defaultFontWidth(of: text, size: defaultMetrics.annotationFontSize)))
        XCTAssertNotEqual(measured, ceil(TestFixtures.defaultFontWidth(of: text, size: defaultMetrics.candidateFontSize)))
    }

    /// The digit slot, the gap and each padding are charged once — a cell that
    /// double-counted any of them would push a column off every page.
    @MainActor
    func testMeasuredWidth_isThePaddingsPlusBothColumnsExactlyOnce() throws {
        let cell = CandidateCellContent(text: "tâi-gí khí-puânn", annotation: "台語齒盤")
        let annotation = try XCTUnwrap(cell.annotation)

        let expected = defaultMetrics.horizontalPadding
            + defaultMetrics.indexWidth
            + defaultMetrics.indexCandidateGap
            + defaultMetrics.measurePrimaryWidth(cell)
            + defaultMetrics.candidateAnnotationGap
            + ceil(TestFixtures.defaultFontWidth(of: annotation, size: defaultMetrics.annotationFontSize))
            + defaultMetrics.horizontalPadding

        XCTAssertEqual(defaultMetrics.measureWidth(cell), expected, accuracy: 0.01)
    }

    /// `baseWidth` is the packing budget's unit, so it must stay the width of
    /// the narrowest cell there is — one full-width glyph, no annotation.
    @MainActor
    func testBaseWidth_isTheNarrowestPrimaryOnlyCell() {
        for size in CandidateSizeChoice.allCases {
            let metrics = CandidateMetrics(appearance: size.appearance)

            XCTAssertEqual(
                metrics.baseWidth,
                metrics.measureWidth(CandidateCellContent(text: "永", annotation: nil)),
                accuracy: 0.01,
                "\(size)",
            )
        }
    }

    /// The one-glyph floor is measured at the candidate font, so it has to
    /// grow with the size — a floor cached across sizes would leave a large
    /// window packing columns sized for a small one.
    @MainActor
    func testBaseWidth_growsWithTheSize() {
        let widths = CandidateSizeChoice.allCases.map { CandidateMetrics(appearance: $0.appearance).baseWidth }

        XCTAssertEqual(widths, widths.sorted())
        XCTAssertEqual(Set(widths).count, widths.count)
    }

    /// The digit hint scales with the size, like the other text-anchored
    /// distances — a hint that stayed 10pt beside 23pt candidates would read
    /// as a speck. At the smallest step it is upstream's own 8pt.
    @MainActor
    func testIndexColumn_scalesWithTheSize() {
        let small = CandidateMetrics(appearance: CandidateSizeChoice.small.appearance)
        let large = CandidateMetrics(appearance: CandidateSizeChoice.extraLarge.appearance)

        XCTAssertGreaterThan(large.indexFontSize, small.indexFontSize)
        XCTAssertGreaterThan(large.indexWidth, small.indexWidth)
        XCTAssertEqual(CandidateMetrics(appearance: CandidateSizeChoice.extraSmall.appearance).indexFontSize, 8)
        // The slot holds the WIDEST form the key can take — `⌥9`, not `9` —
        // so the column keeps one width as the live key changes.
        let widest = CandidateIndexLabel.widestLabelForms(shifted: false)
            .map { ceil(($0 as NSString).size(withAttributes: [.font: small.indexFont]).width) }
            .max() ?? 0
        XCTAssertEqual(small.indexWidth, widest + 2)
        XCTAssertGreaterThan(
            small.indexWidth,
            ceil(("9" as NSString).size(withAttributes: [.font: small.indexFont]).width) + 2,
            "a bare digit alone would leave no room for the chord",
        )
        XCTAssertEqual(small.indexColumnWidth, small.indexWidth + small.indexCandidateGap)
    }

    /// Only TPS direct candidate window mode pays for the `⇧` labels' width:
    /// every other mode keeps the column its bare keys need, and the layout
    /// variants of one value keep its column.
    @MainActor
    func testIndexColumn_widensForShiftedLabelsOnlyInTpsDirectMode() throws {
        let store = try makeScratchSettingsStore()
        let shiftedLabelWidth = { (metrics: CandidateMetrics) in
            ceil(("⇧W" as NSString).size(withAttributes: [.font: metrics.indexFont]).width)
        }
        let romanization = store.candidateMetrics
        store.userDefaults.set(true, forKey: SettingsStore.Keys.isTpsDirectCandidateWindowEnabled.name)
        XCTAssertEqual(store.candidateMetrics, romanization, "the stored switch changes nothing outside TPS")
        XCTAssertLessThan(romanization.indexWidth, shiftedLabelWidth(romanization))

        store.userDefaults.set(InputMode.tps.rawValue, forKey: SettingsStore.Keys.inputMode.name)
        let direct = store.candidateMetrics
        XCTAssertNotEqual(direct, romanization, "the panel cache rebuilds on inequality")
        XCTAssertGreaterThanOrEqual(direct.indexWidth, shiftedLabelWidth(direct))
        for variant in [direct.arranged(.stacked), direct.arranged(.stacked).forContent(hasAnnotations: false),
                        direct.withHanjiLeads(false)]
        {
            XCTAssertEqual(variant.indexWidth, direct.indexWidth)
        }

        store.userDefaults.set(false, forKey: SettingsStore.Keys.isTpsDirectCandidateWindowEnabled.name)
        XCTAssertEqual(store.candidateMetrics.indexWidth, romanization.indexWidth)
    }

    /// The slot is charged to the narrowest cell there is, because every cell
    /// reserves it whether or not a digit is drawn in it — a packer that
    /// budgeted without it would fit a column the window cannot render.
    @MainActor
    func testBaseWidth_chargesTheDigitSlot() {
        for arrangement in [CandidateCellArrangement.inline, .stacked] {
            let metrics = defaultMetrics.arranged(arrangement)

            XCTAssertEqual(
                metrics.baseWidth,
                2 * metrics.horizontalPadding + metrics.indexColumnWidth + metrics.primaryColumnFloor,
                accuracy: 0.01,
                "\(arrangement)",
            )
        }
    }

    /// The aligned column can never ask for more than the cell holds — the
    /// vertical layout clamps to this before handing rows their column width.
    @MainActor
    func testMaximumPrimaryColumnWidth_leavesTheChromeAndTrailingTheirRoom() {
        let metrics = defaultMetrics
        let cellWidth = metrics.baseWidth * 3
        let trailing = metrics.horizontalPadding

        let cap = metrics.maximumPrimaryColumnWidth(inCellWidth: cellWidth, trailingInset: trailing)

        // trace: baseWidth = horizontalPadding + one-glyph floor +
        // horizontalPadding, so everything outside the candidate column is
        // `baseWidth - floor`, and the cap is what a cell has left after it.
        XCTAssertEqual(
            cap, cellWidth - (metrics.baseWidth - metrics.primaryColumnFloor), accuracy: 0.01,
        )
        // A cell too narrow for even one glyph still floors at one, rather than
        // answering with a negative column.
        XCTAssertEqual(
            metrics.maximumPrimaryColumnWidth(inCellWidth: 1, trailingInset: trailing),
            metrics.candidateFontSize,
        )
    }

    // MARK: - Review fixes (#1199)

    /// An inline row shares one baseline, so it holds the larger size — a
    /// secondary size above the primary is not clipped.
    func testInline_withALargerSecondarySize_holdsIt() {
        let appearance = CandidateAppearance(primaryFontSize: 14, secondaryFontSize: 36)
        let metrics = CandidateMetrics(appearance: appearance)
        XCTAssertEqual(metrics.itemHeight, 36 + metrics.verticalPadding)
    }

    /// A radius the user set is capped at half the cell's height, where the
    /// concentric highlight inside it becomes a pill: the two corners still
    /// share a center, and the highlight never outgrows half its own height.
    func testStoredCornerRadius_isCappedWhereTheHighlightIsAPill() {
        for fill in [nil, 0, 50, 100] as [Int?] {
            let metrics = CandidateMetrics(appearance: CandidateAppearance(cornerRadius: 32, highlightFill: fill))
            for style in [CandidateWindowStyle.sequoia, .tahoe] {
                let label = "fill \(fill.map(String.init) ?? "nil") \(style)"
                XCTAssertEqual(metrics.containerCornerRadius(for: style), metrics.itemHeight / 2, label)
                if let inset = metrics.highlightInset(for: style) {
                    XCTAssertEqual(
                        metrics.highlightCornerRadius(for: style),
                        (metrics.itemHeight - 2 * inset) / 2,
                        label,
                    )
                }
            }
        }
        // A radius that fits is left alone.
        let small = CandidateMetrics(appearance: CandidateAppearance(cornerRadius: 4, highlightFill: 50))
        XCTAssertEqual(small.containerCornerRadius(for: .sequoia), 4)
    }

    /// On Tahoe the Corner Radius row shows the native radius, rounded up, as
    /// its placeholder; storing that number draws the native window, at every
    /// former size step.
    func testTahoe_storingTheShownNativeRadius_drawsTheNativeRadius() {
        for step in CandidateSizeChoice.allCases {
            let native = CandidateMetrics(appearance: step.appearance, cellArrangement: .inline)
            var stored = step.appearance
            stored.cornerRadius = native.containerCornerRadius(for: .tahoe).rounded()
            let metrics = CandidateMetrics(appearance: stored, cellArrangement: .inline)
            XCTAssertEqual(
                metrics.containerCornerRadius(for: .tahoe), native.containerCornerRadius(for: .tahoe), step.rawValue,
            )
            XCTAssertEqual(
                metrics.highlightCornerRadius(for: .tahoe), native.highlightCornerRadius(for: .tahoe), step.rawValue,
            )
        }
    }

    /// At fill 0 the two insets never take more than the cell's air, odd
    /// vertical paddings included, so the highlight is never shorter than
    /// the primary size.
    func testFillZero_highlightNeverShorterThanTheText() {
        for padding in 0 ... 32 {
            let metrics = CandidateMetrics(appearance: CandidateAppearance(padding: CGFloat(padding), highlightFill: 0))
            let inset = metrics.highlightInset(for: .sequoia) ?? 0
            XCTAssertLessThanOrEqual(2 * inset, metrics.verticalPadding, "padding \(padding)")
        }
    }

    /// The swap shortcut flips `hanjiLeads` under an open window. With two
    /// typefaces the panel takes it in place; any other change waits for the
    /// rebuild at the next show.
    @MainActor
    func testAdoptSwap_takesOnlyTheSwap() {
        let roman = CandidateFontSelection.builtIn(.iansui)
        let built = CandidateMetrics(appearance: .native, romanFontSelection: roman)
        let panel = HorizontalCandidatePanel(style: .sequoia, metrics: built)
        var swapped = CandidateAppearance.native
        swapped.hanjiLeads = false
        let afterSwap = CandidateMetrics(appearance: swapped, romanFontSelection: roman)

        XCTAssertTrue(panel.adoptSwap(from: afterSwap))
        XCTAssertEqual(panel.configuredMetrics, afterSwap)

        var resized = swapped
        resized.primaryFontSize = 23
        XCTAssertFalse(panel.adoptSwap(from: CandidateMetrics(appearance: resized, romanFontSelection: roman)))
        XCTAssertEqual(panel.configuredMetrics, afterSwap)
    }

    /// The stored-color parser trims as desktop-core's `rgb_from_stored`
    /// does: all surrounding whitespace, newlines included, and every
    /// leading `#`.
    func testRgbFromStored_trimsAsDesktopCore() {
        XCTAssertEqual(CandidateColors.rgb(fromStored: "\n #1A5FB4\r\n"), 0x1A5FB4)
        XCTAssertEqual(CandidateColors.rgb(fromStored: "##1A5FB4"), 0x1A5FB4)
        XCTAssertNil(CandidateColors.rgb(fromStored: "#1A5FB"))
    }
}
