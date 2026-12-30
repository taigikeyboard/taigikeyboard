// The floating Telex key table a global chord keeps up while the user types.

import AppKit

/// One row of the guide: the key and what it does.
///
/// Two columns, no examples and no dismiss hint (USER 2026-09-09: "no extra
/// explanatory text… no examples, no explaining how to exit"). The same under
/// TL and POJ, and only the tones: `c` → `ts` / `ch` and `f` → `-` are their
/// own settings, not Telex keys.
private struct TelexGuideRow {
    let key: String
    /// The tone the key writes, as the meaning column names it.
    let tone: String

    /// Never raised under TPS (`ShortcutAction.isInert(under:)`); a TPS mode
    /// would read as TL here.
    @MainActor
    func meaningText(_ language: DisplayLanguageStore) -> String {
        language.resolver.desktopTelexGuideTone(tone: tone)
    }
}

/// The Telex key table as a card the user can read while typing (USER
/// 2026-09-09): the same legend used to sit under the Tone Keys picker, in a
/// settings pane the user is not looking at when they forget which letter is
/// tone 7. Up while a romanization is typed and the user wants it
/// (`SettingsStore.isTelexGuideWanted`), following whichever session is
/// typing, as the TPS key panel does (#684): the `showTelexGuide` chord is the
/// only thing that turns it on or off, and every key goes on to do its job.
///
/// The same HUD chrome as `ModeFlashPanel`, with no timer: a table is read at
/// the user's pace, not the flash's. Display-only: it takes no clicks. Owned
/// by the session that raised it, the way the candidate window is
/// (`CandidatePanel`), so a session on its way out cannot take down a guide
/// the incoming one just put up.
///
/// Always available, not gated on the Telex scheme: a user deciding whether
/// to switch schemes is exactly the user who wants to see the table.
@MainActor
final class TelexGuidePanel {
    static let shared = TelexGuidePanel()

    private var panel: NSPanel?

    /// The session the guide is showing for, or nil when nothing is showing.
    private(set) var owner: ComposingSessionToken?

    /// The input mode `show` was last called with, or nil when nothing is
    /// showing — kept for tests rather than rebuilding the identical Telex card.
    private(set) var shownInputMode: InputMode?

    var isShowing: Bool {
        panel?.isVisible == true
    }

    /// The display language the card on screen is written in, or nil when
    /// nothing is showing.
    private var shownLanguage: DisplayLanguage?

    /// How many times `makePanel` built a card (for tests pinning that TL↔POJ
    /// switches reuse the existing card).
    private(set) var panelBuildCount = 0

    /// Small: the card stays up beside the text being typed, about the
    /// height of the mini keyboard (#684).
    private static let titleFontSize: CGFloat = NSFont.systemFontSize + 1
    private static let rowFontSize: CGFloat = NSFont.systemFontSize

    /// The widest the card may grow; past this the meaning column wraps.
    private static let maxWidth: CGFloat = 360

    /// Between the outline and the text. Held around the stack, not in its
    /// `edgeInsets`: with the title and the table both arranged, the stack's
    /// fitting size leaves out the left and right insets, and the table
    /// runs into the outline.
    private static let padding = NSEdgeInsets(top: 12, left: 16, bottom: 12, right: 16)

    /// The gap between the card and a mini keyboard it clears.
    private static let keyboardGap: CGFloat = 8

    /// The gap under the card, the mini keyboard's.
    private static let bottomMargin: CGFloat = 24

    /// Row order is reading order: the tones by number. `x` and `v` each carry a pair split
    /// by the coda (`engine/composing/src/telex.rs`): 1 / 4 and 2 / 8, the
    /// open tone on any other syllable, the checked one after `p t k h`.
    private static let rows: [TelexGuideRow] = [
        TelexGuideRow(key: "x", tone: "1 / 4"),
        TelexGuideRow(key: "v", tone: "2 / 8"),
        TelexGuideRow(key: "y", tone: "3"),
        TelexGuideRow(key: "d", tone: "5"),
        TelexGuideRow(key: "z", tone: "6"),
        TelexGuideRow(key: "w", tone: "7"),
        TelexGuideRow(key: "q", tone: "9"),
    ]

    /// The keys and meanings the guide shows, in row order — what a test
    /// reads without walking the view tree.
    @MainActor
    static func table(language: DisplayLanguageStore) -> [(key: String, meaning: String)] {
        rows.map { ($0.key, $0.meaningText(language)) }
    }

    /// Up for `owner`, or kept up and handed to it — placed again each time,
    /// so a session in an app on another screen takes it there (IMK activates
    /// the incoming session before the outgoing one goes, so the guide is
    /// still up at every handover). Rebuilt only when no card is showing or
    /// the display language changed (the table is identical for TL and POJ),
    /// so neither a handover nor a TL↔POJ switch flickers.
    func show(
        inputMode: InputMode,
        isSokphah: Bool = false,
        language: DisplayLanguageStore,
        ownedBy owner: ComposingSessionToken,
    ) {
        // TPS and Sok-phah type no Telex keys; the chord is inert there too.
        // A guide still up goes all the same.
        guard inputMode != .tps, !isSokphah else {
            hideNow()
            return
        }
        if !isShowing || shownLanguage != language.language {
            panel?.orderOut(nil)
            panel = Self.makePanel(language: language)
            panelBuildCount += 1
        }
        guard let panel else { return }
        if let frame = HUDPanel.typingScreenFrame {
            panel.setFrameOrigin(Self.origin(
                of: panel.frame.size,
                in: frame,
                clearing: TpsKeyboardPanel.shared.shownFrame,
            ))
        }
        if !isShowing {
            panel.orderFrontRegardless()
        }
        self.owner = owner
        shownInputMode = inputMode
        shownLanguage = language.language
    }

    /// The guide's place on a screen whose visible frame is `area`: its bottom
    /// centre, raised above the mini keyboard where that stands in the way, or
    /// dropped below it where there is no room above.
    static func origin(of size: NSSize, in area: NSRect, clearing keyboard: NSRect?) -> NSPoint {
        let shipped = NSPoint(x: area.midX - size.width / 2, y: area.minY + bottomMargin)
        guard let keyboard, NSRect(origin: shipped, size: size).intersects(keyboard) else { return shipped }
        let above = keyboard.maxY + keyboardGap
        if above + size.height <= area.maxY {
            return NSPoint(x: shipped.x, y: above)
        }
        return NSPoint(x: shipped.x, y: max(keyboard.minY - keyboardGap - size.height, area.minY))
    }

    /// Takes the guide down only if `owner` raised it. IMK activates the
    /// incoming session before it deactivates the outgoing one
    /// (`ComposingSessionCoordinator.claim`), so an old session's teardown
    /// must not close a guide the new one just put up.
    func hide(ownedBy owner: ComposingSessionToken) {
        guard self.owner == owner else { return }
        hideNow()
    }

    /// Takes the guide down whatever session raised it — what the chord wants,
    /// which runs on the session the user is in.
    func hideNow() {
        owner = nil
        shownInputMode = nil
        shownLanguage = nil
        panel?.orderOut(nil)
        panel = nil
    }

    /// The card: the scheme's name and the two-column table, on the same HUD
    /// chrome as the mode flash.
    static func makePanel(language: DisplayLanguageStore) -> NSPanel {
        let title = NSTextField(labelWithString: language.string(.settingsToneSchemeTelex))
        title.font = .systemFont(ofSize: titleFontSize, weight: .semibold)

        let grid = makeGrid(language: language)

        let stack = NSStackView(views: [title, grid])
        stack.orientation = .vertical
        // Title and table each centred, so the margins read symmetric on
        // every edge (USER 2026-09-20).
        stack.alignment = .centerX
        stack.spacing = 8
        stack.translatesAutoresizingMaskIntoConstraints = false
        stack.widthAnchor.constraint(
            lessThanOrEqualToConstant: maxWidth - padding.left - padding.right,
        ).isActive = true
        stack.layoutSubtreeIfNeeded()
        let stackSize = stack.fittingSize
        let contentSize = NSSize(
            width: stackSize.width + padding.left + padding.right,
            height: stackSize.height + padding.top + padding.bottom,
        )

        let background = HUDPanel.makeBackground(size: contentSize)
        background.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.leadingAnchor.constraint(equalTo: background.leadingAnchor, constant: padding.left),
            stack.trailingAnchor.constraint(equalTo: background.trailingAnchor, constant: -padding.right),
            stack.topAnchor.constraint(equalTo: background.topAnchor, constant: padding.top),
            stack.bottomAnchor.constraint(equalTo: background.bottomAnchor, constant: -padding.bottom),
        ])

        return HUDPanel.makePanel(background: background)
    }

    /// Key | meaning. The key is monospaced semibold because it is a thing
    /// the user types and the one the eye lands on.
    private static func makeGrid(language: DisplayLanguageStore) -> NSGridView {
        let keyFont = NSFont.monospacedSystemFont(ofSize: rowFontSize, weight: .semibold)

        let cells = rows.map { row -> [NSView] in
            let key = NSTextField(labelWithString: row.key)
            key.font = keyFont
            let meaning = NSTextField(labelWithString: row.meaningText(language))
            meaning.font = .systemFont(ofSize: rowFontSize)
            return [key, meaning]
        }
        let grid = NSGridView(views: cells)
        grid.rowSpacing = 3
        grid.columnSpacing = 16
        grid.translatesAutoresizingMaskIntoConstraints = false
        return grid
    }
}
