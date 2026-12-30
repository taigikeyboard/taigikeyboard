// The on-screen mini keyboard: every key of the main block with what it types under the input mode.

import AppKit

/// The panel the `showTpsKeyboard` chord asks for (desktop TPS roadmap D6):
/// up while the user wants it (`SettingsStore.isTpsKeyboardShown`), its caps
/// the input mode's, following whichever session is typing. A click on a cap
/// types its glyph through the session that shows the panel
/// (`TpsKeyboardTarget`): the Shift glyph with Shift held, or from the top
/// half of a TPS cap, the bare glyph otherwise. A drag from anywhere else
/// moves the panel, and one from the grip in its bottom right corner resizes
/// it. A key the engine took — a click included — flashes its cap (`flash`).
/// Non-activating, so the click leaves the app being typed in
/// active and its text view focused — the way vChewing's candidate window
/// takes clicks (`CtlCandidateTDK4AppKit.swift:23`, `VwrCandidateTDK4AppKit.swift:169`).
///
/// The rows come from desktop-core (`KeyRules.tpsKeyboardRows` and
/// `KeyRules.sokphahKeyboardRows`), built from the TPS layout table under TPS
/// and the locked D5 Sok-phah table while Sok-phah is active, so the panel
/// draws exactly what the keys type. The same HUD chrome as the Telex guide;
/// owned by the session that raised it, the way the guide is, so a session on
/// its way out cannot take down a panel the incoming one just put up.
///
/// Placed on the visible frame of the screen the mouse is on
/// (`HUDPanel.typingScreenFrame`): at its bottom centre until the user moves
/// it, then where they left it (`MiniKeyboardPlacement`).
/// Apple HIG, Windows
/// (https://developer.apple.com/design/human-interface-guidelines/windows):
/// "People can move a window by dragging the frame and can often resize the
/// window by dragging its edges."
/// Apple HIG, Panels
/// (https://developer.apple.com/design/human-interface-guidelines/panels):
/// "When your app is inactive, hide all of its panels."
@MainActor
final class TpsKeyboardPanel {
    static let shared = TpsKeyboardPanel()

    private enum LayoutKind: Equatable {
        case standard(InputMode)
        case sokphah
    }

    static let sokphahLegend =
        "∅=w · ∅m=wm · ∅ng=wx · d=-an p=-in t=-un s=-ang n=-ing c=-ong · i/u+d/s/c · iau=ig uai=uj ioo=iw · -nnh=l/lh · +r"

    private var panel: NSPanel?
    private var keys: MiniKeyboardView?

    /// The layout whose caps the panel currently draws.
    private var shownLayout: LayoutKind?

    /// The caps the panel draws, row by row, as the core lists them.
    private var capViews: [[any MiniKeyboardCapView]] {
        keys?.capViews ?? []
    }

    /// Where the cap flashing now sits, row then cap, and the task that
    /// ends its flash.
    private(set) var flashedCapIndex: (row: Int, cap: Int)?
    private(set) var flashTask: Task<Void, Never>?

    /// How long a typed key's cap stays lit. Mirrors the Windows panel's
    /// `FLASH_MILLISECONDS` (`ui/tps_keyboard.rs`).
    private let flashDuration: Duration = .milliseconds(150)

    /// Tests control completion of each sleep independently of runner speed.
    /// The task still owns cancellation and checks it before ending a flash.
    var flashSleep: (Duration) async throws -> Void = { try await Task.sleep(for: $0) }

    /// The session the panel is showing for, or nil when nothing is showing.
    private(set) var owner: ComposingSessionToken?

    /// Where a click goes: the owner's controller, and the tenure it showed
    /// the panel in (`TpsKeyboardTarget`). Weak, as the shortcut target is —
    /// IMK owns the controller.
    private weak var target: (any TpsKeyboardTarget)?
    private var generation = 0

    var isShowing: Bool {
        panel?.isVisible == true
    }

    /// The room under the panel before the user has moved it.
    private static let bottomMargin: CGFloat = 24

    /// Where the panel stands while it is up, for the Telex guide to clear.
    var shownFrame: NSRect? {
        isShowing ? panel?.frame : nil
    }

    /// The panel's size at scale 1: the widest row of the core's four.
    private static let baseSize = MiniKeyboardView.baseSize(of: rows(for: .tps))

    /// Each mode's rows, read once: the layout table is fixed for the life of
    /// the process. A failed read is not kept, so the next `show` asks again.
    private static var cachedRows: [InputMode: [Taigi_DesktopShell_TpsKeyboardRow]] = [:]
    private static func rows(for mode: InputMode) -> [Taigi_DesktopShell_TpsKeyboardRow] {
        if let rows = cachedRows[mode] {
            return rows
        }
        let rows = KeyRules.tpsKeyboardRows(for: mode) ?? []
        if !rows.isEmpty {
            cachedRows[mode] = rows
        }
        return rows
    }

    private static var cachedSokphahRows: [Taigi_DesktopShell_SokphahKeyboardRow] = []
    private static func sokphahRows() -> [Taigi_DesktopShell_SokphahKeyboardRow] {
        if !cachedSokphahRows.isEmpty {
            return cachedSokphahRows
        }
        let rows = KeyRules.sokphahKeyboardRows() ?? []
        if !rows.isEmpty {
            cachedSokphahRows = rows
        }
        return rows
    }

    /// What a click on `cap` types: the Shift glyph when the click asks for
    /// the Shift layer (Shift held, or the top half where the cap takes it)
    /// and the key has one, the bare glyph otherwise —
    /// `TpsKeyCap::pressed_glyph` in the core, which the Windows panel calls.
    static func pressedGlyph(of cap: Taigi_DesktopShell_TpsKeyCap, isTopHalf: Bool, isShiftHeld: Bool) -> String {
        let isShiftLayer = isShiftHeld || (isTopHalf && cap.isTopHalfShift)
        return isShiftLayer && cap.hasShiftGlyph ? cap.shiftGlyph : cap.glyph
    }

    /// The Sok-phah key a cap types when clicked: ASCII letters uppercase when
    /// Shift is held (D10 per-syllable recasing), while digits `1`–`9` and `-`
    /// stay unchanged.
    static func pressedSokphahKey(
        of cap: Taigi_DesktopShell_SokphahKeyCap,
        isShiftHeld: Bool,
    ) -> String {
        isShiftHeld ? cap.key.uppercased() : cap.key
    }

    /// The caps on the panel under TL / POJ / TPS, row by row (for the tests).
    var caps: [Taigi_DesktopShell_TpsKeyCap] {
        capViews.flatMap { $0.compactMap { ($0 as? TpsKeyCapView)?.cap } }
    }

    /// The caps on the panel under Sok-phah, row by row (for the tests).
    var sokphahCaps: [Taigi_DesktopShell_SokphahKeyCap] {
        capViews.flatMap { $0.compactMap { ($0 as? SokphahKeyCapView)?.cap } }
    }

    /// The legend shown under the Sok-phah caps, or nil for TL / POJ / TPS.
    var sokphahLegendText: String? {
        keys?.shownLegendText
    }

    /// The panel's window (for the tests, which click it through `sendEvent`).
    var window: NSWindow? {
        panel
    }

    /// Up for `owner`, or kept up and handed to it — placed again each time,
    /// so a session in an app on another screen takes it there (IMK activates
    /// the incoming session before the outgoing one goes, so the panel is
    /// still up at every handover). Built once and reused: only a change of
    /// layout changes its caps, and AppKit re-colours it for the appearance.
    func show(
        mode: InputMode,
        isSokphah: Bool = false,
        placement: MiniKeyboardPlacement,
        ownedBy owner: ComposingSessionToken,
        target: any TpsKeyboardTarget,
        generation: Int,
    ) {
        // A flash or a press belongs to the session it lit for; a handover
        // puts both out. A re-show for the same tenure keeps a held cap lit.
        if self.owner != owner || self.generation != generation {
            putOutLights()
        }
        self.owner = owner
        self.target = target
        self.generation = generation
        let layout: LayoutKind = (isSokphah && mode != .tps) ? .sokphah : .standard(mode)
        let activeBase: NSSize
        switch layout {
        case let .standard(standardMode):
            let rows = Self.rows(for: standardMode)
            guard !rows.isEmpty else { return }
            activeBase = Self.baseSize
            let panel = panel ?? makePanel(base: activeBase)
            if shownLayout != layout {
                endFlash()
                keys?.cancelDrag()
                keys?.setRows(rows, base: activeBase)
                shownLayout = layout
            }
            place(panel, activeBase: activeBase, placement: placement)
        case .sokphah:
            let rows = Self.sokphahRows()
            guard !rows.isEmpty else { return }
            activeBase = MiniKeyboardView.sokphahBaseSize(of: rows)
            let panel = panel ?? makePanel(base: activeBase)
            if shownLayout != layout {
                endFlash()
                keys?.cancelDrag()
                keys?.setSokphahRows(rows, legend: Self.sokphahLegend, base: activeBase)
                shownLayout = layout
            }
            place(panel, activeBase: activeBase, placement: placement)
        }
    }

    private func place(_ panel: NSPanel, activeBase: NSSize, placement: MiniKeyboardPlacement) {
        // A drag under way keeps the frame the mouse gave it.
        if keys?.isDragging != true, let area = HUDPanel.typingScreenFrame {
            panel.setFrame(
                placement.frame(in: area, base: activeBase, bottomMargin: Self.bottomMargin),
                display: true,
            )
        }
        if !isShowing {
            panel.orderFrontRegardless()
        }
    }

    /// Takes the panel down only if `owner` raised it. IMK activates the
    /// incoming session before it deactivates the outgoing one, so an old
    /// session's teardown must not close a panel the new one just put up.
    func hide(ownedBy owner: ComposingSessionToken) {
        guard self.owner == owner else { return }
        hideNow()
    }

    /// Takes the panel down whatever session raised it.
    func hideNow() {
        putOutLights()
        keys?.cancelDrag()
        owner = nil
        target = nil
        panel?.orderOut(nil)
    }

    /// Lights the cap at `row`, `cap` for `flashDuration` — the key `owner`
    /// just typed. One cap at a time: a new key moves the light. Nothing
    /// while the panel is down or shown for another session.
    func flash(row: Int, cap: Int, ownedBy owner: ComposingSessionToken) {
        guard isShowing, self.owner == owner,
              capViews.indices.contains(row), capViews[row].indices.contains(cap)
        else { return }
        endFlash()
        capViews[row][cap].isFlashed = true
        flashedCapIndex = (row, cap)
        let duration = flashDuration
        let sleep = flashSleep
        flashTask = Task { [weak self] in
            try? await sleep(duration)
            guard !Task.isCancelled else { return }
            self?.endFlash()
        }
    }

    /// Ends the flash and unlights a held press: the press's release may
    /// never come (the panel went down under it), and if it does it still
    /// types only for the session showing the panel.
    private func putOutLights() {
        endFlash()
        capViews.joined().forEach { $0.unlightPress() }
    }

    private func endFlash() {
        flashTask?.cancel()
        flashTask = nil
        if let (row, cap) = flashedCapIndex {
            capViews[row][cap].isFlashed = false
        }
        flashedCapIndex = nil
    }

    /// A click on a cap typing `glyph`: handed to the session showing the
    /// panel, which checks it is still the one typing before anything is
    /// written. Nothing showing, nothing typed.
    func press(_ glyph: String) {
        target?.cancelPendingShiftTap()
        target?.typeTpsKeyboardGlyph(glyph, generation: generation)
    }

    /// A click on a Sok-phah cap typing `key`: handed directly to the active
    /// session (`Input(key)`), even while the candidate list is focused.
    func pressSokphah(_ key: String) {
        target?.cancelPendingShiftTap()
        target?.typeSokphahKeyboardKey(key, generation: generation)
    }

    /// Builds the panel once.
    private func makePanel(base: NSSize) -> NSPanel {
        let background = HUDPanel.makeBackground(size: base)
        let keys = MiniKeyboardView(base: base)
        keys.frame = background.bounds
        keys.autoresizingMask = [.width, .height]
        keys.onPressDown = { [weak self] in self?.target?.cancelPendingShiftTap() }
        keys.onPress = { [weak self] in self?.press($0) }
        keys.onSokphahPress = { [weak self] in self?.pressSokphah($0) }
        keys.onPlaced = { [weak self] in self?.target?.miniKeyboardPlaced($0) }
        background.addSubview(keys)
        let panel = HUDPanel.makePanel(background: background, acceptsClicks: true)
        self.panel = panel
        self.keys = keys
        return panel
    }
}

/// Where a click on the panel goes: the controller of the session showing
/// it (`TaigiInputController.typeTpsKeyboardGlyph` / `typeSokphahKeyboardKey`).
@MainActor
protocol TpsKeyboardTarget: AnyObject {
    /// Types `glyph` if the session is still the one that showed the panel
    /// in tenure `generation`, still owns the engine and still has its client.
    func typeTpsKeyboardGlyph(_ glyph: String, generation: Int)

    /// Types Sok-phah `key` directly through `Input(key)` if the session is
    /// still the one that showed the panel in tenure `generation`.
    func typeSokphahKeyboardKey(_ key: String, generation: Int)

    /// Disarms any pending physical Shift-tap when a panel cap is clicked
    /// (e.g. Shift+click on a Shift glyph) so releasing Shift afterward does
    /// not also trigger TPS manual conversion.
    func cancelPendingShiftTap()

    /// The user moved or resized the panel: kept for every later session.
    func miniKeyboardPlaced(_ placement: MiniKeyboardPlacement)
}

@MainActor
private protocol MiniKeyboardCapView: NSView {
    var isFlashed: Bool { get set }
    func unlightPress()
    func layoutLabels(scale: CGFloat)
}

/// The panel's content: the caps, optional Sok-phah legend, and around them
/// the ground a drag moves the panel by.
@MainActor
private final class MiniKeyboardView: NSView {
    /// A key cap's side and the gap between caps, in points at scale 1.
    /// Mirrors the Windows panel's `CAP_SIZE` / `CAP_GAP`
    /// (`ui/tps_keyboard.rs`).
    private static let capSize: CGFloat = 48
    private static let sokphahCapWidth: CGFloat = 56
    private static let capGap: CGFloat = 6
    private static let padding: CGFloat = 12
    private static let legendGap: CGFloat = 8
    private static let legendHeight: CGFloat = 20
    private static let legendFontSize: CGFloat = 9.5
    private static let gripSize: CGFloat = 24

    static func baseSize(of rows: [Taigi_DesktopShell_TpsKeyboardRow]) -> NSSize {
        let pitch = capSize + capGap
        let width = rows
            .map { (CGFloat($0.indent) + CGFloat($0.caps.count)) * pitch - capGap }
            .max() ?? 0
        return NSSize(
            width: width + 2 * padding,
            height: CGFloat(rows.count) * pitch - capGap + 2 * padding,
        )
    }

    static func sokphahBaseSize(of rows: [Taigi_DesktopShell_SokphahKeyboardRow]) -> NSSize {
        let pitchX = sokphahCapWidth + capGap
        let pitchY = capSize + capGap
        let width = rows
            .map { (CGFloat($0.indent) + CGFloat($0.caps.count)) * pitchX - capGap }
            .max() ?? 0
        return NSSize(
            width: width + 2 * padding,
            height: CGFloat(rows.count) * pitchY - capGap + legendGap + legendHeight + 2 * padding,
        )
    }

    var onPressDown: @MainActor () -> Void = {}
    var onPress: @MainActor (String) -> Void = { _ in }
    var onSokphahPress: @MainActor (String) -> Void = { _ in }
    var onPlaced: @MainActor (MiniKeyboardPlacement) -> Void = { _ in }

    private(set) var capViews: [[any MiniKeyboardCapView]] = []
    private var base: NSSize
    private var capWidth: CGFloat = capSize
    private var hasLegend = false
    private let legendLabel = NSTextField(labelWithString: "")
    private let grip = MiniKeyboardGrip()
    private var indents: [CGFloat] = []

    var shownLegendText: String? {
        legendLabel.isHidden ? nil : legendLabel.stringValue
    }

    private enum Drag {
        case move, resize
    }

    /// The drag under way: what it does, and the pointer and the frame it
    /// began from, on screen.
    private var drag: (kind: Drag, pointer: NSPoint, frame: NSRect)?

    var isDragging: Bool {
        drag != nil
    }

    /// The panel went down under the mouse: its release may never come.
    func cancelDrag() {
        drag = nil
    }

    init(base: NSSize) {
        self.base = base
        super.init(frame: NSRect(origin: .zero, size: base))
        legendLabel.alignment = .center
        legendLabel.textColor = .secondaryLabelColor
        legendLabel.lineBreakMode = .byTruncatingTail
        legendLabel.isHidden = true
        addSubview(legendLabel)
        addSubview(grip)
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("not built from a nib")
    }

    func setRows(_ rows: [Taigi_DesktopShell_TpsKeyboardRow], base: NSSize) {
        capViews.joined().forEach { $0.removeFromSuperview() }
        self.base = base
        capWidth = Self.capSize
        hasLegend = false
        legendLabel.isHidden = true
        legendLabel.stringValue = ""
        indents = rows.map { CGFloat($0.indent) }
        capViews = rows.map { row in
            row.caps.map { cap in
                let view = TpsKeyCapView(
                    cap: cap,
                    onPressDown: { [weak self] in self?.onPressDown() },
                    onPress: { [weak self] in self?.onPress($0) },
                )
                addSubview(view)
                return view
            }
        }
        layoutKeys()
    }

    func setSokphahRows(_ rows: [Taigi_DesktopShell_SokphahKeyboardRow], legend: String, base: NSSize) {
        capViews.joined().forEach { $0.removeFromSuperview() }
        self.base = base
        capWidth = Self.sokphahCapWidth
        hasLegend = true
        legendLabel.stringValue = legend
        legendLabel.isHidden = false
        indents = rows.map { CGFloat($0.indent) }
        capViews = rows.map { row in
            row.caps.map { cap in
                let view = SokphahKeyCapView(
                    cap: cap,
                    onPressDown: { [weak self] in self?.onPressDown() },
                    onPress: { [weak self] in self?.onSokphahPress($0) },
                )
                addSubview(view)
                return view
            }
        }
        layoutKeys()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        layoutKeys()
    }

    /// Every cap at the scale the panel's width gives.
    private func layoutKeys() {
        let scale = bounds.width / base.width
        let pitchX = (capWidth + Self.capGap) * scale
        let pitchY = (Self.capSize + Self.capGap) * scale
        let width = capWidth * scale
        let height = Self.capSize * scale
        let padding = Self.padding * scale
        for (rowIndex, row) in capViews.enumerated() {
            for (capIndex, cap) in row.enumerated() {
                cap.frame = NSRect(
                    x: padding + (indents[rowIndex] + CGFloat(capIndex)) * pitchX,
                    // AppKit's y runs up: the first row is the top one.
                    y: bounds.height - padding - CGFloat(rowIndex) * pitchY - height,
                    width: width,
                    height: height,
                )
                cap.layoutLabels(scale: scale)
            }
        }
        if hasLegend {
            legendLabel.font = .systemFont(ofSize: Self.legendFontSize * scale)
            let legendH = Self.legendHeight * scale
            legendLabel.frame = NSRect(
                x: padding,
                y: padding,
                width: max(bounds.width - 2 * padding, 0),
                height: legendH,
            )
        }
        let gripSide = Self.gripSize * scale
        grip.frame = NSRect(x: bounds.width - gripSide, y: 0, width: gripSide, height: gripSide)
        grip.needsDisplay = true
    }

    // MARK: - Dragging

    /// The first click drags: the panel is never key.
    override func acceptsFirstMouse(for _: NSEvent?) -> Bool {
        true
    }

    override func mouseDown(with event: NSEvent) {
        guard let window else { return }
        let kind: Drag = grip.frame.contains(convert(event.locationInWindow, from: nil)) ? .resize : .move
        drag = (kind, window.convertPoint(toScreen: event.locationInWindow), window.frame)
    }

    override func mouseDragged(with event: NSEvent) {
        // Kept to the panel's own screen: the panel follows the screen being
        // typed on, so a place on another one would not hold.
        guard let drag, let window, let area = window.screen?.visibleFrame else { return }
        // Read off the event: the window moves under the pointer, and its
        // frame now is what the location is relative to.
        let pointer = window.convertPoint(toScreen: event.locationInWindow)
        let delta = CGVector(dx: pointer.x - drag.pointer.x, dy: pointer.y - drag.pointer.y)
        switch drag.kind {
        case .move:
            window.setFrame(MiniKeyboardPlacement.moved(drag.frame, by: delta, in: area), display: true)
        case .resize:
            window.setFrame(
                MiniKeyboardPlacement.resized(drag.frame, by: delta, in: area, base: base),
                display: true,
            )
        }
    }

    override func mouseUp(with _: NSEvent) {
        guard let drag, let window else { return }
        self.drag = nil
        // A click on the ground moved nothing, and leaves nothing stored.
        guard window.frame != drag.frame, let area = window.screen?.visibleFrame else { return }
        onPlaced(MiniKeyboardPlacement(frame: window.frame, in: area, base: base))
    }
}

/// The corner a drag resizes the panel by: three short diagonals, as a
/// window's size grip is drawn. The mouse is `MiniKeyboardView`'s.
private final class MiniKeyboardGrip: NSView {
    override func draw(_: NSRect) {
        let path = NSBezierPath()
        let inset = bounds.width / 4
        for step in 1 ... 3 {
            let length = (bounds.width - inset) * CGFloat(step) / 4
            path.move(to: NSPoint(x: bounds.maxX - inset - length, y: inset))
            path.line(to: NSPoint(x: bounds.maxX - inset, y: inset + length))
        }
        path.lineWidth = 1.5
        path.lineCapStyle = .round
        NSColor.secondaryLabelColor.setStroke()
        path.stroke()
    }

    override func hitTest(_: NSPoint) -> NSView? {
        nil
    }
}

/// One cap, clickable: the whole cap is one target, its labels included.
private final class TpsKeyCapView: NSView, MiniKeyboardCapView {
    private static let glyphFontSize: CGFloat = 22
    private static let shiftGlyphFontSize: CGFloat = 13
    private static let labelFontSize: CGFloat = 11
    private static let labelInset: CGFloat = 4
    private static let cornerRadius: CGFloat = 6

    let cap: Taigi_DesktopShell_TpsKeyCap
    private let onPressDown: @MainActor () -> Void
    private let onPress: @MainActor (String) -> Void

    /// The key's label top left, the Shift glyph top right, the glyph large in
    /// the middle — as the Windows and Linux panels draw them. Empty where
    /// the cap has none.
    private let label: NSTextField
    private let shiftGlyph: NSTextField
    private let glyph: NSTextField

    /// The cap's texts and the colour each rests in, restored when a flash
    /// ends.
    private var labels: [(field: NSTextField, restingColor: NSColor)] {
        [(label, .tertiaryLabelColor), (shiftGlyph, .secondaryLabelColor), (glyph, .labelColor)]
    }

    /// The key it types was just taken (`TpsKeyboardPanel.flash`).
    var isFlashed = false {
        didSet { updateLight() }
    }

    /// The mouse button is down on the cap, the pointer over it.
    private(set) var isPressed = false {
        didSet { updateLight() }
    }

    private var isLit = false

    /// Lit while flashed or pressed, in the system accent (not the
    /// candidate window's per-app highlight: the panel belongs to no app),
    /// the texts in the selected-text colour.
    private func updateLight() {
        let shouldLight = isFlashed || isPressed
        guard shouldLight != isLit else { return }
        isLit = shouldLight
        for label in labels {
            label.field.textColor = isLit ? .alternateSelectedControlTextColor : label.restingColor
        }
        guard isLit else {
            layer?.backgroundColor = nil
            return
        }
        // Resolved under the panel's own appearance, as
        // `CandidateItemView` does: `cgColor` snapshots a dynamic colour
        // against the current drawing appearance.
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.backgroundColor = NSColor.selectedContentBackgroundColor.cgColor
        }
    }

    /// Resolves the cap border under its own effective appearance so switching
    /// Light / Dark while the panel is open re-tints the `CGColor`.
    func applyBorderColor() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.borderColor = NSColor.separatorColor.cgColor
        }
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyBorderColor()
        if isLit {
            effectiveAppearance.performAsCurrentDrawingAppearance {
                layer?.backgroundColor = NSColor.selectedContentBackgroundColor.cgColor
            }
        }
    }

    init(
        cap: Taigi_DesktopShell_TpsKeyCap,
        onPressDown: @escaping @MainActor () -> Void,
        onPress: @escaping @MainActor (String) -> Void,
    ) {
        self.cap = cap
        self.onPressDown = onPressDown
        self.onPress = onPress
        label = NSTextField(labelWithString: cap.label)
        shiftGlyph = NSTextField(labelWithString: cap.shiftGlyph)
        glyph = NSTextField(labelWithString: cap.glyph)
        super.init(frame: .zero)
        wantsLayer = true
        layer?.borderWidth = 1
        layer?.masksToBounds = true
        applyBorderColor()
        glyph.alignment = .center
        for (field, restingColor) in labels {
            field.textColor = restingColor
            addSubview(field)
        }
    }

    /// The texts sized and placed for the cap's own frame, `scale` times the
    /// shipped size.
    func layoutLabels(scale: CGFloat) {
        let inset = Self.labelInset * scale
        layer?.cornerRadius = Self.cornerRadius * scale
        for (field, size) in [
            (label, Self.labelFontSize), (shiftGlyph, Self.shiftGlyphFontSize), (glyph, Self.glyphFontSize),
        ] {
            field.font = .systemFont(ofSize: size * scale)
            field.sizeToFit()
        }
        label.setFrameOrigin(NSPoint(x: inset, y: bounds.height - inset - label.frame.height))
        shiftGlyph.setFrameOrigin(NSPoint(
            x: bounds.width - inset - shiftGlyph.frame.width,
            y: bounds.height - inset - shiftGlyph.frame.height,
        ))
        glyph.frame = NSRect(x: 0, y: inset, width: bounds.width, height: glyph.frame.height)
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("not built from a nib")
    }

    /// The first click types: the panel is never key, so every click is a
    /// first one.
    override func acceptsFirstMouse(for _: NSEvent?) -> Bool {
        true
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        frame.contains(point) ? self : nil
    }

    /// Taken, so the drag and the release come back to this cap; the cap
    /// lights while the button is down over it, as a button does.
    override func mouseDown(with _: NSEvent) {
        onPressDown()
        isPressed = true
    }

    override func mouseDragged(with event: NSEvent) {
        isPressed = isOver(event)
    }

    /// Types on the release, over the cap the press began on — as the
    /// Windows panel does (`WM_LBUTTONUP`); a release dragged off the cap
    /// types nothing. The half is read where the button comes up.
    override func mouseUp(with event: NSEvent) {
        isPressed = false
        guard isOver(event) else { return }
        let point = convert(event.locationInWindow, from: nil)
        onPress(TpsKeyboardPanel.pressedGlyph(
            of: cap,
            isTopHalf: point.y >= bounds.midY,
            isShiftHeld: event.modifierFlags.contains(.shift),
        ))
    }

    /// Unlights the cap; a release still to come types as before.
    func unlightPress() {
        isPressed = false
    }

    private func isOver(_ event: NSEvent) -> Bool {
        bounds.contains(convert(event.locationInWindow, from: nil))
    }
}

/// One Sok-phah hint cap: 2×2 quadrant layout matching `web/src/sokphah_keyboard.js`
/// (label top-left, initial top-right, vowel bottom-left in accent color, coda
/// bottom-right).
private final class SokphahKeyCapView: NSView, MiniKeyboardCapView {
    private static let labelFontSize: CGFloat = 11
    private static let initialFontSize: CGFloat = 10
    private static let vowelFontSize: CGFloat = 11
    private static let codaFontSize: CGFloat = 10
    private static let labelInset: CGFloat = 4
    private static let cornerRadius: CGFloat = 6

    let cap: Taigi_DesktopShell_SokphahKeyCap
    private let onPressDown: @MainActor () -> Void
    private let onPress: @MainActor (String) -> Void

    private let label: NSTextField
    private let initial: NSTextField
    private let vowel: NSTextField
    private let coda: NSTextField

    private var labels: [(field: NSTextField, restingColor: NSColor)] {
        [
            (label, .labelColor),
            (initial, .secondaryLabelColor),
            (vowel, .controlAccentColor),
            (coda, .secondaryLabelColor),
        ]
    }

    var isFlashed = false {
        didSet { updateLight() }
    }

    private(set) var isPressed = false {
        didSet { updateLight() }
    }

    private var isLit = false

    private func updateLight() {
        let shouldLight = isFlashed || isPressed
        guard shouldLight != isLit else { return }
        isLit = shouldLight
        for entry in labels {
            entry.field.textColor = isLit ? .alternateSelectedControlTextColor : entry.restingColor
        }
        guard isLit else {
            layer?.backgroundColor = nil
            return
        }
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.backgroundColor = NSColor.selectedContentBackgroundColor.cgColor
        }
    }

    private func applyBorderColor() {
        effectiveAppearance.performAsCurrentDrawingAppearance {
            layer?.borderColor = NSColor.separatorColor.cgColor
        }
    }

    override func viewDidChangeEffectiveAppearance() {
        super.viewDidChangeEffectiveAppearance()
        applyBorderColor()
        if isLit {
            effectiveAppearance.performAsCurrentDrawingAppearance {
                layer?.backgroundColor = NSColor.selectedContentBackgroundColor.cgColor
            }
        }
    }

    init(
        cap: Taigi_DesktopShell_SokphahKeyCap,
        onPressDown: @escaping @MainActor () -> Void,
        onPress: @escaping @MainActor (String) -> Void,
    ) {
        self.cap = cap
        self.onPressDown = onPressDown
        self.onPress = onPress
        label = NSTextField(labelWithString: cap.label)
        initial = NSTextField(labelWithString: cap.hasInitial ? cap.initial : "")
        vowel = NSTextField(labelWithString: cap.hasVowel ? cap.vowel : "")
        coda = NSTextField(labelWithString: cap.hasCoda ? cap.coda : "")
        super.init(frame: .zero)
        wantsLayer = true
        layer?.borderWidth = 1
        layer?.masksToBounds = true
        applyBorderColor()
        for (field, restingColor) in labels {
            field.textColor = restingColor
            addSubview(field)
        }
    }

    func layoutLabels(scale: CGFloat) {
        let inset = Self.labelInset * scale
        layer?.cornerRadius = Self.cornerRadius * scale
        label.font = .systemFont(ofSize: Self.labelFontSize * scale, weight: .semibold)
        initial.font = .systemFont(ofSize: Self.initialFontSize * scale, weight: .regular)
        vowel.font = .systemFont(ofSize: Self.vowelFontSize * scale, weight: .medium)
        coda.font = .systemFont(ofSize: Self.codaFontSize * scale, weight: .regular)
        for (field, _) in labels {
            field.sizeToFit()
        }
        label.setFrameOrigin(NSPoint(x: inset, y: bounds.height - inset - label.frame.height))
        initial.setFrameOrigin(NSPoint(
            x: bounds.width - inset - initial.frame.width,
            y: bounds.height - inset - initial.frame.height,
        ))
        vowel.setFrameOrigin(NSPoint(x: inset, y: inset))
        coda.setFrameOrigin(NSPoint(
            x: bounds.width - inset - coda.frame.width,
            y: inset,
        ))
    }

    @available(*, unavailable)
    required init?(coder _: NSCoder) {
        fatalError("not built from a nib")
    }

    override func acceptsFirstMouse(for _: NSEvent?) -> Bool {
        true
    }

    override func hitTest(_ point: NSPoint) -> NSView? {
        frame.contains(point) ? self : nil
    }

    override func mouseDown(with _: NSEvent) {
        onPressDown()
        isPressed = true
    }

    override func mouseDragged(with event: NSEvent) {
        isPressed = isOver(event)
    }

    override func mouseUp(with event: NSEvent) {
        isPressed = false
        guard isOver(event) else { return }
        onPress(TpsKeyboardPanel.pressedSokphahKey(
            of: cap,
            isShiftHeld: event.modifierFlags.contains(.shift),
        ))
    }

    func unlightPress() {
        isPressed = false
    }

    private func isOver(_ event: NSEvent) -> Bool {
        bounds.contains(convert(event.locationInWindow, from: nil))
    }
}
