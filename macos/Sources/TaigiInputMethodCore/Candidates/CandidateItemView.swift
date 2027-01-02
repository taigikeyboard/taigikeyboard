// One candidate cell: the candidate, and its other script beside it.

import AppKit

/// One cell of the candidate window, ported from MacishType's
/// `MacishCandidateItemView` (`references/MacishType/macos/MacishType/
/// MacishCandidateWindow/MacishCandidateItemView.swift`; MIT, © 2026 Luke
/// Chang), index column included.
///
/// The column was dropped in the original port (USER 2026-08-21): the only key
/// that picked a candidate was the `⌃1`…`⌃9` chord, and a modifier badge beside
/// every candidate is noise the reader has to look past. The column came back
/// once bare `1`…`9` could select wherever the digit cannot be a tone marker
/// (the key classifier, 2026-08-24), and since 2026-08-28 it draws the live
/// key set (`CandidateSlotKeySet` — bare `q w d f z x v y ;` under Standard,
/// `1`…`9` under Telex), so the label names a key the user can just press,
/// and the column earns its width.
///
/// The annotation column is upstream's, and carries the candidate's other
/// script — see `CandidateCellContent`. The metrics the cell renders at are
/// fixed at construction (`CandidateMetrics`), so a size change rebuilds cells
/// rather than mutating them.
final class CandidateItemView: NSView {
    let style: CandidateWindowStyle
    private let metrics: CandidateMetrics
    /// The inset highlight — Tahoe's pill, or either generation's under a
    /// stored highlight fill: a separate view under the labels, so the cell's
    /// own layer can stay untouched. Nil where the highlight paints the whole
    /// cell, Sequoia's native row bar (`CandidateMetrics.highlightInset(for:)`).
    private var highlightView: NSView?
    /// How strong a themed window draws its digit and second script against
    /// its text color — about the system secondary label's weight.
    private static let themedSecondaryTextAlpha: CGFloat = 0.7

    private let indexLabel = NSTextField(labelWithString: "")
    private let candidateLabel = NSTextField(labelWithString: "")
    private let annotationLabel = NSTextField(labelWithString: "")

    /// The digit currently drawn, or `""` for a position no digit names. The
    /// slot's width is charged to the cell either way, so blanking the text is
    /// the whole of "no digit here" — a cell that gave the width back would
    /// break the column its neighbours align on.
    var indexLabelText: String {
        indexLabel.stringValue
    }

    /// The candidate text currently drawn — what a test reads to check a row
    /// was built from the cells it should have been.
    var candidateLabelText: String {
        candidateLabel.stringValue
    }

    /// Which candidate this cell shows, in the absolute order of
    /// `CandidateWindowContent.cells`. The identity clicks and highlights
    /// speak in.
    var absoluteIndex: Int = 0

    /// Fires on mouse-up over the cell, unless the gesture was a window drag.
    /// A click SELECTS — committing stays on the keyboard until the mouse
    /// commit path earns its own owner/session validation.
    var onClick: (() -> Void)?

    var isHighlighted = false {
        didSet {
            guard isHighlighted != oldValue else { return }
            updateAppearance()
        }
    }

    /// Whether this is the §34 literal cell — what the user is currently
    /// typing, not a candidate the engine offered. It names no key, so its
    /// text centres across the whole cell rather than stepping around the key
    /// column the other cells align on (USER 2026-09-09). It draws NO fill of
    /// its own: a tint was tried on 2026-09-09 and taken back out the same day
    /// (USER: "the background-tint emphasis looks bad, restore the first slot's background").
    var isLiteralCell = false {
        didSet {
            guard isLiteralCell != oldValue else { return }
            needsLayout = true
        }
    }

    /// No equality guard on purpose: `NSColor` compares dynamic colours equal
    /// across light and dark even though they RESOLVE differently, and the
    /// highlight/backdrop snapshot a resolved `CGColor` — so every assignment
    /// repaints, which is what lets `syncTheme` refresh a cell after the
    /// panel's appearance changed under the same colour value.
    var highlightColor: NSColor = .selectedContentBackgroundColor {
        didSet {
            updateAppearance()
        }
    }

    /// Extra room the row leaves at its right edge — the vertical layout widens
    /// it so text stays clear of an overlay scroller. Starts at the metrics'
    /// horizontal padding. A stacked cell has no trailing edge to inset.
    var trailingInset: CGFloat {
        didSet {
            guard trailingInset != oldValue else { return }
            needsLayout = true
        }
    }

    /// The candidate column's floor. Raised by `setPrimaryColumnWidth` so the
    /// vertical layout's rows align their annotations on one x.
    private var primaryColumnWidth: CGFloat

    init(style: CandidateWindowStyle, metrics: CandidateMetrics) {
        self.style = style
        self.metrics = metrics
        trailingInset = metrics.horizontalPadding
        primaryColumnWidth = metrics.candidateFontSize
        super.init(frame: .zero)
        translatesAutoresizingMaskIntoConstraints = true
        wantsLayer = true

        if metrics.highlightInset(for: style) != nil {
            let highlight = NSView()
            highlight.wantsLayer = true
            highlight.isHidden = true
            addSubview(highlight)
            highlightView = highlight
        }

        indexLabel.font = metrics.indexFont
        indexLabel.alignment = .center

        // The Hanji-led pair until the first `configure` names the cell, which
        // sets each line's face by the script it carries.
        candidateLabel.font = metrics.fontSelection.font(ofSize: metrics.candidateFontSize)
        candidateLabel.lineBreakMode = .byTruncatingTail

        annotationLabel.font = metrics.romanFontSelection.font(ofSize: metrics.annotationFontSize)
        annotationLabel.lineBreakMode = .byTruncatingTail

        addSubview(indexLabel)
        addSubview(candidateLabel)
        addSubview(annotationLabel)
        updateAppearance()
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError()
    }

    func configure(_ cell: CandidateCellContent) {
        candidateLabel.stringValue = cell.text
        annotationLabel.stringValue = cell.annotation ?? ""
        // Per cell, because which script leads can change from one cell to
        // the next (a one-script cell is read by its text), and the two
        // scripts can be set in two typefaces. The font compares equal when
        // nothing changed, so the common case sets none.
        let candidateFont = metrics.candidateFont(for: cell)
        if candidateLabel.font != candidateFont {
            candidateLabel.font = candidateFont
        }
        let annotationFont = metrics.annotationFont(for: cell)
        if annotationLabel.font != annotationFont {
            annotationLabel.font = annotationFont
        }

        needsLayout = true
        updateAppearance()
    }

    /// Sets the digit that picks this cell, or `""` where none does. Every
    /// panel renumbers as its viewport moves — the vertical list as it
    /// scrolls, the expandable grid as the selection changes rows — so the
    /// no-op case is the common one, and writing `stringValue` dirties the
    /// text field's layout whether or not the string changed.
    func setIndexLabel(_ digit: String) {
        guard indexLabel.stringValue != digit else { return }
        indexLabel.stringValue = digit
    }

    /// Widens the candidate column to `width`, so rows sharing a column start
    /// their annotations at the same x — the vertical layout's alignment
    /// (`MacishVerticalPanel.swift:119-131`). Ignored when narrower than the
    /// one-glyph floor.
    func setPrimaryColumnWidth(_ width: CGFloat) {
        let target = max(metrics.candidateFontSize, width)
        guard primaryColumnWidth != target else { return }
        primaryColumnWidth = target
        needsLayout = true
    }

    override func mouseUp(with event: NSEvent) {
        // A drag that happened to end over a cell is the window being moved,
        // not a choice being made.
        guard (window as? CandidateWindowDragging)?.didDrag != true else { return }
        _ = event
        onClick?()
    }

    /// Label frames are rounded to the screen's pixels.
    override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        needsLayout = true
    }

    override func layout() {
        super.layout()
        layoutLabels()
        if let highlightView, isHighlighted {
            layoutHighlight(highlightView)
        }
    }

    // MARK: - Label positions

    /// Places the labels by hand. Auto Layout gave the same frames, but
    /// solving for every row was a sixth of a key's time in the vertical list.
    private func layoutLabels() {
        let indexHeight = indexLabel.intrinsicContentSize.height
        place(indexLabel, CGRect(
            x: metrics.horizontalPadding,
            y: (bounds.height - indexHeight) / 2,
            width: metrics.indexWidth,
            height: indexHeight,
        ))
        switch metrics.cellArrangement {
        case .inline: layoutInlineLabels()
        case .stacked: layoutStackedLabels()
        }
    }

    /// Where the text starts in a cell that names a key.
    private var textAfterKeyColumn: CGFloat {
        metrics.horizontalPadding + metrics.indexWidth + metrics.indexCandidateGap
    }

    private var hasAnnotation: Bool {
        !annotationLabel.stringValue.isEmpty
    }

    /// The two scripts side by side on one baseline: the candidate leads, the
    /// annotation follows it at the column's edge.
    private func layoutInlineLabels() {
        let candidateSize = candidateLabel.intrinsicContentSize
        let annotationSize = annotationLabel.intrinsicContentSize
        // A cell narrower than both scripts want truncates the annotation
        // first: the candidate is what the user is choosing between, and the
        // annotation is there to disambiguate it. An absent annotation takes
        // neither its own width nor the gap before it.
        let gap = hasAnnotation ? metrics.candidateAnnotationGap : 0
        let available = max(bounds.width - trailingInset - textAfterKeyColumn - gap, 0)
        let candidateWidth = min(max(candidateSize.width, primaryColumnWidth), available)
        let annotationWidth = hasAnnotation ? min(annotationSize.width, available - candidateWidth) : 0

        // The larger line is centred and the other sits on its baseline: the
        // larger one's box holds the smaller's, so the pair stays inside the
        // row `CandidateMetrics.itemHeight` sizes from the larger size.
        let annotationLeads = metrics.annotationFontSize > metrics.candidateFontSize
        let centredHeight = annotationLeads ? annotationSize.height : candidateSize.height
        let centredTop = (bounds.height + centredHeight) / 2
        let baselineGap = candidateLabel.firstBaselineOffsetFromTop - annotationLabel.firstBaselineOffsetFromTop
        let candidateTop = annotationLeads ? centredTop + baselineGap : centredTop
        let annotationTop = annotationLeads ? centredTop : centredTop - baselineGap
        place(candidateLabel, CGRect(
            x: textAfterKeyColumn,
            y: candidateTop - candidateSize.height,
            width: candidateWidth,
            height: candidateSize.height,
        ))
        place(annotationLabel, CGRect(
            x: textAfterKeyColumn + candidateWidth + gap,
            y: annotationTop - annotationSize.height,
            width: annotationWidth,
            height: annotationSize.height,
        ))
    }

    /// The two scripts on top of each other, each centred in what the cell
    /// leaves after the key column — the literal cell names no key, so its
    /// text centres across the whole cell. A cell with one script centres that
    /// line instead of leaving it on the upper line of a pair (USER
    /// 2026-09-09, for the §34 literal cell under Hanji–Romanization Pairing).
    private func layoutStackedLabels() {
        let leading = isLiteralCell ? metrics.horizontalPadding : textAfterKeyColumn
        let width = max(bounds.width - metrics.horizontalPadding - leading, 0)
        let candidateSize = candidateLabel.intrinsicContentSize
        let annotationSize = hasAnnotation ? annotationLabel.intrinsicContentSize : .zero
        let lineGap = hasAnnotation ? metrics.stackedLineGap : 0
        let bottom = (bounds.height - candidateSize.height - lineGap - annotationSize.height) / 2
        let lines = [
            (candidateLabel, candidateSize, bottom + annotationSize.height + lineGap),
            (annotationLabel, annotationSize, bottom),
        ]
        for (label, size, y) in lines {
            let lineWidth = min(size.width, width)
            place(label, CGRect(
                x: leading + (width - lineWidth) / 2, y: y, width: lineWidth, height: size.height,
            ))
        }
    }

    private func place(_ label: NSTextField, _ rect: CGRect) {
        label.frame = backingAlignedRect(label.frame(forAlignmentRect: rect), options: .alignAllEdgesNearest)
    }

    /// Places the inset highlight and rounds it concentrically with the window
    /// (`CandidateMetrics.highlightCornerRadius(for:)`). Native Sequoia never
    /// reaches here — it builds no highlight view and paints the whole cell
    /// instead.
    /// Held to the frame the cell was actually given rather than to the
    /// metrics' item height, which is what the layouts place cells at but not
    /// what a future one has to.
    private func layoutHighlight(_ highlight: NSView) {
        let amount = metrics.highlightInset(for: style) ?? 0
        let inset = bounds.insetBy(dx: amount, dy: amount)
        highlight.frame = inset
        highlight.layer?.cornerRadius = CandidateMetrics.cornerRadius(
            metrics.highlightCornerRadius(for: style), fitting: inset.size,
        )
    }

    private func updateAppearance() {
        if let colors = metrics.appearance.colors {
            // A theme names two text colors. Off the highlight, the digit and
            // the second script take the plain one at the secondary label's
            // weight, so they still read as quieter than the candidate; on it,
            // every label takes the highlighted color whole, as the native
            // window draws them all white.
            let text = CandidateColors.color(isHighlighted ? colors.selectedText : colors.text)
            let secondary = isHighlighted ? text : text.withAlphaComponent(Self.themedSecondaryTextAlpha)
            indexLabel.textColor = secondary
            candidateLabel.textColor = text
            annotationLabel.textColor = secondary
        } else {
            indexLabel.textColor = isHighlighted ? .white : .secondaryLabelColor
            candidateLabel.textColor = isHighlighted ? .white : .labelColor
            annotationLabel.textColor = isHighlighted ? .white : .secondaryLabelColor
        }

        guard isHighlighted else {
            if let highlightView {
                highlightView.isHidden = true
            } else {
                layer?.backgroundColor = nil
            }
            return
        }
        // Resolved under the panel's own appearance: `cgColor` snapshots a
        // dynamic colour against the CURRENT drawing appearance, which is not
        // this window's unless said so — a panel whose appearance differs
        // from the app's would otherwise pin its highlight at the wrong one.
        effectiveAppearance.performAsCurrentDrawingAppearance {
            if let highlightView {
                layer?.backgroundColor = nil
                layoutHighlight(highlightView)
                highlightView.layer?.backgroundColor = highlightColor.cgColor
                highlightView.isHidden = false
            } else {
                layer?.backgroundColor = highlightColor.cgColor
            }
        }
    }
}

/// How a cell asks its window whether the mouse gesture that ended on it was
/// really a drag. A protocol so the cell does not name the panel class.
@MainActor
protocol CandidateWindowDragging: AnyObject {
    var didDrag: Bool { get }
}
