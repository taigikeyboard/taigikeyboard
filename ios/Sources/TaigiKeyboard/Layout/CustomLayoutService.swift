import CoreGraphics
import KeyboardKit

private let layoutLogger = DebugLogger(category: "CustomLayoutService")

/// KeyboardKit 10-compatible layout service. Picks the `[[KeyDef]]` set from keyboard type,
/// settings and device, then converts it to a `KeyboardLayout` via `LayoutConverter`.
class CustomLayoutService {
    /// Builds the keyboard layout for `context`. A nil `appearance` resolves the globally selected
    /// theme's appearance (what the keyboard extension uses); the appearance editor's preview passes
    /// a draft `ThemeAppearance` so row height / corner follow it without writing to SharedSettings.
    /// A `splitGapFraction` breaks every row into two halves around a gap that share of the width
    /// (`SplitKeyboardLayout`) on the pages that split (`isSplittable(_:)`); the keyboard extension
    /// decides it (`SplitKeyboardTrigger`), previews leave it nil (whole rows).
    func keyboardLayout(
        for context: KeyboardContext,
        appearance: ThemeAppearance? = nil,
        splitGapFraction: CGFloat? = nil,
    ) -> KeyboardLayout {
        var config = KeyboardLayoutConfiguration.standard(for: context)
        // Layout geometry follows the active (or draft) theme (per-theme key height /
        // corner radius). Non-appearance reads (inputMode / layoutType / globe) stay on
        // the live settings below.
        let appearance = appearance ?? SharedSettings.shared.resolvedAppearance(for: context.colorScheme)
        config.rowHeight *= (0.87 * appearance.keyHeightScale)
        config.buttonCornerRadius = appearance.keyCornerRadius
        let gapFraction = Self.isSplittable(context.keyboardType) ? splitGapFraction : nil
        let isEnglishAlphabetic = context.keyboardType == .alphabetic && SharedSettings.shared.inputMode == .english
        // While the GoodTaigi grid is on, English and the symbol pages have a key back to it in the same place; on the
        // symbol pages it takes that of 文/A, which the grid has itself, and `ABC` there always
        // leads to English. A split keyboard shows the ordinary letters in place of the grid, so its rows stay as they are.
        // CROSS-PLATFORM INVARIANT — mirrors Android KeyboardLayoutData.withGoodTaigiKey, which also drops the
        // emoji key of the English row.
        let isSymbolPage = context.keyboardType == .numeric || context.keyboardType == .symbolic
        let hasGoodTaigiKey = (isEnglishAlphabetic || isSymbolPage) && gapFraction == nil && SharedSettings.shared.isGoodTaigiGridOn
        let converter = LayoutConverter(
            context: context,
            config: config,
            splitGapFraction: gapFraction,
            usesWideReturnKey: isEnglishAlphabetic && !hasGoodTaigiKey,
        )
        var keyDefs = selectLayout(for: context)
        if hasGoodTaigiKey {
            keyDefs = keyDefs.map { row in row.filter { $0 != .translate } }
        }

        layoutLogger.debug("[LAYOUT] keyboardType=\(String(describing: context.keyboardType)) rows=\(keyDefs.count) splitGap=\(gapFraction.map { "\($0)" } ?? "none")")

        var layout = converter.convert(keyDefs)
        if hasGoodTaigiKey {
            if isSymbolPage {
                replaceLettersKey(in: &layout)
            }
            insertGoodTaigiKey(in: &layout, config: config)
        }
        return layout
    }

    /// The pages that split: the letters and the two symbol pages (`123`, `#+=`), Android's
    /// CHARACTERS / SYMBOLS / SYMBOLS2. Any other page (the emoji keyboard and whatever
    /// KeyboardKit may add) stays whole; iOS shows its own number and phone pads, not this keyboard.
    static func isSplittable(_ keyboardType: Keyboard.KeyboardType) -> Bool {
        switch keyboardType {
        case .alphabetic, .numeric, .symbolic: true
        default: false
        }
    }

    // MARK: - Private

    /// Puts the key back to the GoodTaigi grid between Space and Return, beside the compact Return.
    private func insertGoodTaigiKey(in layout: inout KeyboardLayout, config: KeyboardLayoutConfiguration) {
        guard let row = layout.itemRows.indices.last,
              let column = layout.itemRows[row].firstIndex(where: { $0.action == .primary(.return) }) else { return }
        let key = KeyboardAction.goodTaigi.standardLayoutItem(for: config, width: .percentage(LayoutConstants.goodTaigiKey))
        var page = key
        if let index = layout.itemRows[row].firstIndex(where: { $0.action == .keyboardType(.numeric) || $0.action == .goodTaigiEnglish }) {
            page.action = layout.itemRows[row][index].action
            layout.itemRows[row][index].action = .goodTaigi
        }
        layout.itemRows[row].insert(page, at: column)
    }

    /// Makes `ABC` lead to English, at the same size.
    private func replaceLettersKey(in layout: inout KeyboardLayout) {
        for row in layout.itemRows.indices {
            for column in layout.itemRows[row].indices where layout.itemRows[row][column].action == .keyboardType(.alphabetic) {
                layout.itemRows[row][column].action = .goodTaigiEnglish
            }
        }
    }

    /// Returns the globe or iPhone variant based on device requirements
    private func resolveLayout(
        withGlobe: [[KeyDef]],
        iPhone: [[KeyDef]],
        needsGlobe: Bool,
    ) -> [[KeyDef]] {
        needsGlobe ? withGlobe : iPhone
    }

    private func selectLayout(for context: KeyboardContext) -> [[KeyDef]] {
        let settings = SharedSettings.shared
        let needsGlobe = needsGlobeKey(for: context)

        switch context.keyboardType {
        case .alphabetic:
            return selectAlphabeticLayout(settings: settings, needsGlobe: needsGlobe, inputType: context.textInputType)
        case .numeric:
            return resolveLayout(withGlobe: TaigiLayouts.Numeric.withGlobe, iPhone: TaigiLayouts.Numeric.iPhone, needsGlobe: needsGlobe)
        case .symbolic:
            return resolveLayout(withGlobe: TaigiLayouts.Symbolic.withGlobe, iPhone: TaigiLayouts.Symbolic.iPhone, needsGlobe: needsGlobe)
        default:
            return TaigiLayouts.Alphabetic.qwerty_TL_iPhone
        }
    }

    /// Determines whether the globe key should be shown.
    /// English mode: preserves device-dependent behavior (iPad/iPhone SE).
    /// Other modes: uses user toggle setting.
    private func needsGlobeKey(for context: KeyboardContext) -> Bool {
        let settings = SharedSettings.shared
        if context.keyboardType == .alphabetic, settings.inputMode == .english {
            let device = DeviceConfiguration()
            return device.isIPad || device.isSmallIPhone
        }
        // TPS layout has more keys — never show globe key
        if settings.inputMode == .tps {
            return false
        }
        return settings.isGlobeKeyEnabled
    }

    private func selectAlphabeticLayout(
        settings: SharedSettings,
        needsGlobe: Bool,
        inputType: Keyboard.TextInputType,
    ) -> [[KeyDef]] {
        let layouts = TaigiLayouts.Alphabetic.self
        let rows: [[KeyDef]]

        // English mode (Apple standard English keyboard)
        if settings.inputMode == .english {
            rows = resolveLayout(withGlobe: layouts.qwerty_English_withGlobe, iPhone: layouts.qwerty_English_iPhone, needsGlobe: needsGlobe)
            return Self.applyInputTypeKey(rows, inputType: inputType)
        }

        // TPS mode or layout — inputMode takes priority over keyboardLayoutType. TPS rows get no
        // input-type key (Android `tps_halfwidth.json` has none). A TPS custom layout replaces the
        // table; the guard keeps a romanization one (live only while the layout is not TPS) out.
        let layoutType = settings.keyboardLayoutType
        if settings.inputMode == .tps || layoutType == .tps {
            if let custom = settings.activeCustomLayout, custom.base == .tps {
                return custom.rows(withGlobe: needsGlobe)
            }
            return layouts.table(.tps, script: .tl, withGlobe: needsGlobe)
        }

        // A custom layout keeps the table it was made from (its frozen script) in TL and POJ alike.
        if let custom = settings.activeCustomLayout {
            rows = custom.rows(withGlobe: needsGlobe)
        } else {
            rows = layouts.table(layoutType, script: LayoutScript(inputMode: settings.inputMode), withGlobe: needsGlobe)
        }
        return Self.applyInputTypeKey(rows, inputType: inputType)
    }

    /// Puts `@` (email field) or `/` (URL field) on the bottom row: it replaces the
    /// `,` key where the row has one, else sits right before space (on every built-in
    /// romanization / English row that is right after the emoji key; a custom layout may move or
    /// drop emoji). Other input types
    /// return `rows` unchanged. The key is half-width in every mode.
    // CROSS-PLATFORM INVARIANT — mirrors the Android `mod/*.json` bottom-row
    // `email_address` / `uri` variants: default / english / moe2 swap `,`;
    // moe1 / phah_taigi add the key in those fields only.
    static func applyInputTypeKey(_ rows: [[KeyDef]], inputType: Keyboard.TextInputType) -> [[KeyDef]] {
        let key: String
        switch inputType {
        case .emailAddress: key = "@"
        case .url: key = "/"
        default: return rows
        }
        guard var bottomRow = rows.last else { return rows }
        if let commaIndex = bottomRow.firstIndex(where: { $0.characterLabel == "," }) {
            bottomRow[commaIndex] = .char(key)
        } else if let spaceIndex = bottomRow.firstIndex(of: .space) {
            bottomRow.insert(.char(key), at: spaceIndex)
        } else {
            return rows
        }
        return rows.dropLast() + [bottomRow]
    }
}
