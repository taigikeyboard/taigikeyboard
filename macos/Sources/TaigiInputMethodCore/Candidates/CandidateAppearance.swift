// What the Appearance pane sets on the candidate window beyond its layout: text sizes, chrome and colors.

import AppKit

/// Which colors the candidate window paints. `default` is the native window —
/// vibrancy on Sequoia, glass on Tahoe, the system accent and label colors —
/// and is what a fresh install keeps. The eight accents are System Settings'
/// accent colors: they keep the native window and change only the highlight,
/// as picking that accent in System Settings would. `custom` paints the four
/// color keys.
///
/// Named divergence from desktop-core `CandidateColorTheme`
/// (`settings/choices.rs`): `default` and `custom` share Linux's spellings and
/// meaning, but where Linux offers six built-in four-color themes, macOS
/// offers the system's accents (platform-adapted presentation,
/// `linux-roadmap.md` § L4). A value macOS does not know — a Linux theme name
/// written by hand — reads as `default`.
enum CandidateColorTheme: String, CaseIterable, Sendable {
    case `default`
    case blue
    case purple
    case pink
    case red
    case orange
    case yellow
    case green
    case graphite
    case custom

    /// The swatch's name. Default is the Multicolor swatch, the one that
    /// follows the system.
    var labelKey: StringKey {
        switch self {
        case .default: .desktopCandidateAccentMulticolor
        case .blue: .desktopCandidateAccentBlue
        case .purple: .desktopCandidateAccentPurple
        case .pink: .desktopCandidateAccentPink
        case .red: .desktopCandidateAccentRed
        case .orange: .desktopCandidateAccentOrange
        case .yellow: .desktopCandidateAccentYellow
        case .green: .desktopCandidateAccentGreen
        case .graphite: .desktopCandidateAccentGraphite
        case .custom: .themeCardMenuCustomize
        }
    }

    /// The accent this theme pins, or nil when it pins none: `default`
    /// follows the system's, `custom` paints its own colors.
    var accent: CandidateAccent? {
        switch self {
        case .default, .custom: nil
        case .blue: .blue
        case .purple: .purple
        case .pink: .pink
        case .red: .red
        case .orange: .orange
        case .yellow: .yellow
        case .green: .green
        case .graphite: .graphite
        }
    }
}

/// One of System Settings' eight fixed accent colors, in the two shades
/// AppKit resolves for it: `controlAccentColor` and
/// `selectedContentBackgroundColor`, each light and dark.
///
/// AppKit has no API that names an accent other than the one picked, so the
/// shades are AppKit's own answers, read on macOS 26.6 by launching a probe
/// with each accent in the argument domain (`-AppleAccentColor 0` … `6`;
/// Graphite is `-1` with `-AppleAquaColorVariant 6`) and printing both colors
/// in sRGB under Aqua and Dark Aqua. `NSColor.systemPink` and its siblings
/// are not these: Pink's accent is a magenta the system pink is not.
enum CandidateAccent: String, Sendable {
    case blue
    case purple
    case pink
    case red
    case orange
    case yellow
    case green
    case graphite

    /// `controlAccentColor` (light, dark), then
    /// `selectedContentBackgroundColor` (light, dark), as `0xRRGGBB`.
    private var shades: (accent: (UInt32, UInt32), selection: (UInt32, UInt32)) {
        switch self {
        case .blue: ((0x007AFF, 0x007AFF), (0x0064E1, 0x0059D1))
        case .purple: ((0x953D96, 0xA550A7), (0x7D2A7E, 0x803482))
        case .pink: ((0xF74F9E, 0xF74F9E), (0xD93B86, 0xC93379))
        case .red: ((0xE0383E, 0xFF5257), (0xC4262B, 0xD13539))
        case .orange: ((0xF7821B, 0xF7821B), (0xD96B0A, 0xC96003))
        case .yellow: ((0xFFC726, 0xFFC600), (0xE1AC15, 0xD19E00))
        case .green: ((0x62BA46, 0x62BA46), (0x4DA033, 0x43932A))
        case .graphite: ((0x989898, 0x8C8C8C), (0x808080, 0x696969))
        }
    }

    /// What `controlAccentColor` is with this accent picked.
    var controlAccentColor: NSColor {
        Self.dynamic(shades.accent)
    }

    /// What `selectedContentBackgroundColor` is with this accent picked.
    var selectedContentBackgroundColor: NSColor {
        Self.dynamic(shades.selection)
    }

    private static func dynamic(_ shades: (light: UInt32, dark: UInt32)) -> NSColor {
        NSColor(name: nil) { appearance in
            let isDark = appearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
            return CandidateColors.color(isDark ? shades.dark : shades.light)
        }
    }
}

/// The four colors the custom theme paints, as `0xRRGGBB`.
/// CROSS-PLATFORM INVARIANT — desktop-core `CandidateColors`.
struct CandidateColors: Equatable, Hashable, Sendable {
    var text: UInt32
    var selectedText: UInt32
    var background: UInt32
    var selectedBackground: UInt32

    /// What a custom theme starts from before any color key is stored:
    /// desktop-core's `candidate*Color` defaults.
    static let customDefaults = CandidateColors(
        text: 0x1A1A1A, selectedText: 0xFFFFFF, background: 0xF6F5F4, selectedBackground: 0x1A5FB4,
    )

    /// The appearance a window painted in these colors is forced to: dark
    /// over a dark background, so the system-drawn parts of it — separators,
    /// the chevron and the page arrows — stay legible against the fill.
    var appearance: NSAppearance? {
        NSAppearance(named: Self.luminance(background) < 0.5 ? .darkAqua : .aqua)
    }

    /// Relative luminance of `rgb` (sRGB, Rec. 709 weights over gamma-encoded
    /// channels — enough to tell a dark fill from a light one).
    static func luminance(_ rgb: UInt32) -> CGFloat {
        let red = CGFloat((rgb >> 16) & 0xFF) / 255
        let green = CGFloat((rgb >> 8) & 0xFF) / 255
        let blue = CGFloat(rgb & 0xFF) / 255
        return 0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    static func color(_ rgb: UInt32, alpha: CGFloat = 1) -> NSColor {
        NSColor(
            srgbRed: CGFloat((rgb >> 16) & 0xFF) / 255,
            green: CGFloat((rgb >> 8) & 0xFF) / 255,
            blue: CGFloat(rgb & 0xFF) / 255,
            alpha: alpha,
        )
    }

    /// `#RRGGBB` (or `RRGGBB`) as `0xRRGGBB`, nil for anything else.
    /// CROSS-PLATFORM INVARIANT — desktop-core `keys::rgb_from_stored`.
    /// Trimmed of all surrounding whitespace, newlines included, and of
    /// every leading `#`, as Rust's `trim().trim_start_matches('#')` is.
    static func rgb(fromStored text: String) -> UInt32? {
        let hex = String(text.trimmingCharacters(in: .whitespacesAndNewlines).drop { $0 == "#" })
        guard hex.count == 6, hex.allSatisfy(\.isHexDigit) else { return nil }
        return UInt32(hex, radix: 16)
    }

    /// `0xRRGGBB` as `#RRGGBB` — desktop-core `keys::rgb_to_stored`.
    static func stored(_ rgb: UInt32) -> String {
        String(format: "#%06X", rgb & 0xFFFFFF)
    }
}

/// Everything the Appearance pane sets on the candidate window's geometry and
/// paint, as one value: the panels bake it into their cells, so it is part of
/// what `CandidatePanel.panel(for:)` compares to decide on a rebuild.
///
/// Every chrome field is optional, and nil is the native window: the padding
/// follows the text size, Sequoia rounds to 6pt and Tahoe to its capsule, the
/// highlight is Sequoia's row bar or Tahoe's inset pill, the colors are the
/// system's. `accent` replaces only the highlight's color; `colors` replaces
/// every color. A stored value replaces exactly the one thing it names, so an
/// install that never touched a row renders the way it did before the row
/// existed.
struct CandidateAppearance: Equatable, Sendable {
    /// The leading line's size — a paired cell's first script, and a
    /// one-script cell's only one — in points. `hanjiFontSize`.
    var primaryFontSize: CGFloat
    /// The other line's size. `romanFontSize`.
    var secondaryFontSize: CGFloat
    /// Whether a paired cell leads with Hanji, which decides which typeface
    /// each of its lines is set in. A one-script cell is read by its text.
    var hanjiLeads: Bool
    /// The air around the text: a cell's side padding, in points. The vertical
    /// air and the gaps keep their ratio to it (`CandidateMetrics`).
    var padding: CGFloat?
    /// The window's corner radius, in points, on both chrome generations.
    var cornerRadius: CGFloat?
    /// How full the highlight is, 0–100: 0 is the text's own box, 100 meets
    /// the window's edge. desktop-core `candidateHighlightFill`.
    var highlightFill: Int?
    /// The accent the highlight paints with in place of the system's, or nil
    /// to follow the system. Read only without `colors`.
    var accent: CandidateAccent?
    /// The custom theme's four colors, or nil for the native window.
    var colors: CandidateColors?
    /// Whether a custom-colored window keeps the native material — vibrancy on
    /// Sequoia, glass on Tahoe — behind its background color, tinted with it,
    /// rather than painting the color opaque. Read only with `colors`.
    var isTranslucent: Bool

    init(
        primaryFontSize: CGFloat = Self.defaultPrimaryFontSize,
        secondaryFontSize: CGFloat = Self.defaultSecondaryFontSize,
        hanjiLeads: Bool = true,
        padding: CGFloat? = nil,
        cornerRadius: CGFloat? = nil,
        highlightFill: Int? = nil,
        accent: CandidateAccent? = nil,
        colors: CandidateColors? = nil,
        isTranslucent: Bool = false,
    ) {
        self.primaryFontSize = primaryFontSize
        self.secondaryFontSize = secondaryFontSize
        self.hanjiLeads = hanjiLeads
        self.padding = padding
        self.cornerRadius = cornerRadius
        self.highlightFill = highlightFill
        self.accent = accent
        self.colors = colors
        self.isTranslucent = isTranslucent
    }

    /// What a fresh install renders at: the former size ladder's Standard
    /// step (`CandidateSizeChoice.standard`), so a never-touched install looks
    /// the way it did before the two sizes were split.
    static let defaultPrimaryFontSize: CGFloat = 17
    static let defaultSecondaryFontSize: CGFloat = 15

    /// The native window at the default sizes.
    static let native = CandidateAppearance()

    /// What a text size row allows, in points. Wider at the bottom than
    /// desktop-core's `CANDIDATE_FONT_PX_RANGE` (12–48 px): the former
    /// Extra Small step set the second script at 11pt, and an upgraded install
    /// must keep it (named divergence — macOS sizes are points, not pixels).
    static let fontSizeRange: ClosedRange<Int> = 10 ... 48
    /// What the padding and the corner radius allow — desktop-core's
    /// `CANDIDATE_CHROME_PX_RANGE`.
    static let chromeRange: ClosedRange<Int> = 0 ... 32
    /// What the highlight fill allows — desktop-core's
    /// `CANDIDATE_HIGHLIGHT_FILL_RANGE`.
    static let highlightFillRange: ClosedRange<Int> = 0 ... 100

    /// Whether the text in a one-script cell is Hanji: any scalar from CJK
    /// Radicals Supplement up, which takes in Bopomofo as well.
    /// CROSS-PLATFORM INVARIANT — mirrors Linux's `is_cjk`
    /// (`taigikeyboard-popup` `layout.rs`).
    static func isCJK(_ text: String) -> Bool {
        text.unicodeScalars.contains { $0.value >= 0x2E80 }
    }

    /// Whether `cell`'s leading line is Hanji — paired: the swap setting;
    /// alone: its text (desktop-core `hanji_script`).
    func leadingLineIsHanji(_ cell: CandidateCellContent) -> Bool {
        cell.annotation != nil ? hanjiLeads : Self.isCJK(cell.text)
    }
}

/// The highlight fill's five steps, as the Linux row offers them: step 1–5
/// stores 0 / 25 / 50 / 75 / 100. CROSS-PLATFORM INVARIANT — mirrors
/// `taigikeyboard-settings` `pages/mod.rs` `fill_step` / `fill_stored`.
enum CandidateHighlightFillStep {
    static let stored: [Int] = [0, 25, 50, 75, 100]
    static let range: ClosedRange<Int> = 1 ... 5

    /// The step nearest `stored`.
    static func step(forStored value: Int) -> Int {
        let clamped = min(max(value, 0), 100)
        let index = stored.indices.min { abs(stored[$0] - clamped) < abs(stored[$1] - clamped) } ?? 0
        return index + 1
    }

    static func storedValue(forStep step: Int) -> Int {
        stored[min(max(step, range.lowerBound), range.upperBound) - 1]
    }
}
