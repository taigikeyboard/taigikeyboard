import SwiftUI

/// The GoodTaigi grid as the draft makes it, on the board of `LayoutKeyGrid`. Every key takes taps; the
/// open one and the one marked to swap with it use a fill and an outline respectively.
struct GoodTaigiEditorBoard: View {
    @Environment(DisplayLanguageStore.self) private var lang
    let arrangement: GoodTaigiArrangement
    /// Every key's labels, `GoodTaigiSlotBank.layerSlots` for each engine key.
    let labels: [String]
    let mode: InputMode
    /// The open key's bank, which names it.
    let bank: GoodTaigiSlotBank?
    /// The open key, or nil while none is or one of its slots is selected.
    let selected: Int?
    let partner: Int?
    let onTap: (Int) -> Void

    private static let slots = GoodTaigiSlotBank.layerSlots

    var body: some View {
        GeometryReader { geometry in
            let cell = CGSize(
                width: geometry.size.width / CGFloat(GoodTaigiKeys.columns),
                height: geometry.size.height / CGFloat(GoodTaigiKeys.count / GoodTaigiKeys.columns),
            )
            if labels.count == GoodTaigiKeys.count * Self.slots {
                // By key, so a swap moves the keys.
                ForEach(0 ..< GoodTaigiKeys.count, id: \.self) { key in
                    let place = arrangement.place(of: key)
                    self.key(key, Array(labels[key * Self.slots ..< (key + 1) * Self.slots]), cell: cell)
                        .frame(width: cell.width, height: cell.height)
                        .position(
                            x: (CGFloat(place % GoodTaigiKeys.columns) + 0.5) * cell.width,
                            y: (CGFloat(GoodTaigiKeys.row(place)) + 0.5) * cell.height,
                        )
                        .accessibilitySortPriority(Double(-place))
                }
            }
        }
        .accessibilityElement(children: .contain)
        .padding(2)
        .background(LayoutKeyGrid.boardColor)
    }

    private func key(_ key: Int, _ labels: [String], cell: CGSize) -> some View {
        let isSelected = key == selected
        let gap = min(cell.width, cell.height) * 0.1
        let isRemoved = key == GoodTaigiKeys.emoji && !arrangement.hasEmojiKey
        let isBlank = isRemoved || key == GoodTaigiKeys.script && !(mode != .tps && SharedSettings.shared.candidateDisplayMode.allowsSwapToggle)
        let shape = RoundedRectangle(cornerRadius: gap * 1.5)
        return GoodTaigiKey(
            labels: isBlank ? labels.map { _ in "" } : labels,
            tapImage: isBlank ? nil : Self.image(key),
            size: CGSize(width: max(1, cell.width - gap), height: max(1, cell.height - gap)),
            fontType: .system,
            textColor: isSelected ? .white : .primary,
            fill: isSelected ? .accentColor : isRemoved ? .clear : LayoutKeyGrid.keyColor,
            cornerRadius: gap * 1.5,
            borderWidth: 0,
        )
        // A removed key's place, as `LayoutKeyGrid` draws it.
        .overlay(shape.strokeBorder(Color.secondary, style: StrokeStyle(lineWidth: 1, dash: [3])).opacity((isRemoved || key == partner) && !isSelected ? 1 : 0))
        .animation(nil, value: isSelected)
        .contentShape(Rectangle())
        .onTapGesture { onTap(key) }
        // VoiceOver activates through the action, not the tap gesture.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(isRemoved ? lang.string(.settingsSyllableSeparatorNone) : accessibilityName(of: key, tap: labels[0]))
        .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
        .accessibilityAction { onTap(key) }
    }

    /// The name of a key's slots, else what it does or types on a tap.
    private func accessibilityName(of key: Int, tap: String) -> String {
        if let bank = key == bank?.key ? bank : GoodTaigiSlotBank.allCases.first(where: { $0.key == key }) {
            return lang.string(bank.titleKey)
        }
        return switch key {
        case GoodTaigiKeys.script: LayoutKeyGrid.accessibilityName(of: .translate)
        case GoodTaigiKeys.emoji: LayoutKeyGrid.accessibilityName(of: .emoji)
        default: tap
        }
    }

    /// The symbols `LayoutKeyGrid` draws on the same keys.
    private static func image(_ key: Int) -> Image? {
        let symbol: String? = switch key {
        case 4: "delete.left"
        case GoodTaigiKeys.script: "character.square"
        case 10: "shift"
        case GoodTaigiKeys.emoji: "face.smiling"
        case 19: ButtonImageProvider.returnKeySymbolName(for: nil)
        default: nil
        }
        return symbol.map(Image.init(latinSystemName:))
    }
}
