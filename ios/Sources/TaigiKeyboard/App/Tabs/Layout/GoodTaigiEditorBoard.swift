import SwiftUI

/// The GoodTaigi grid as `draft` makes it, on the board of `LayoutKeyGrid`: the keys that hold slots take
/// taps, the one whose `bank` is open drawn selected; the others are there to show where those sit.
struct GoodTaigiEditorBoard: View {
    @Environment(DisplayLanguageStore.self) private var lang
    let draft: GoodTaigiCustomLayout
    let bank: GoodTaigiSlotBank
    let onTap: (Int) -> Void
    private let switches = GoodTaigiSwitches()

    static let columns = 5
    private static let rows = 4
    private static let slots = GoodTaigiSlotBank.layerSlots

    var body: some View {
        let labels = labels
        GeometryReader { geometry in
            let cell = CGSize(width: geometry.size.width / CGFloat(Self.columns), height: geometry.size.height / CGFloat(Self.rows))
            VStack(spacing: 0) {
                ForEach(0 ..< Self.rows, id: \.self) { row in
                    HStack(spacing: 0) {
                        ForEach(row * Self.columns ..< (row + 1) * Self.columns, id: \.self) { key in
                            if labels.count == Self.rows * Self.columns * Self.slots {
                                self.key(key, Array(labels[key * Self.slots ..< (key + 1) * Self.slots]), cell: cell)
                                    .frame(width: cell.width, height: cell.height)
                            }
                        }
                    }
                }
            }
        }
        .padding(2)
        .background(LayoutKeyGrid.boardColor)
    }

    private var mode: InputMode {
        draft.use.cardMode(current: SharedSettings.shared.inputMode)
    }

    private var labels: [String] {
        var request = switches.request(mode: mode, isFullWidth: true, layout: draft)
        // The tone key shows the bank being edited.
        request.tones = draft[bank.isTone ? bank : .openTones]
        return RustEngineBridge.goodTaigi(request)?.labels ?? []
    }

    @ViewBuilder
    private func key(_ key: Int, _ labels: [String], cell: CGSize) -> some View {
        let title = (key == bank.key ? bank : GoodTaigiSlotBank.allCases.first { $0.key == key })?.titleKey
        let isSelected = key == bank.key
        let gap = min(cell.width, cell.height) * 0.1
        let isBlank = key == GoodTaigiKeys.script && !(mode != .tps && SharedSettings.shared.candidateDisplayMode.allowsSwapToggle)
        let face = GoodTaigiKey(
            labels: isBlank ? labels.map { _ in "" } : labels,
            tapImage: isBlank ? nil : Self.image(key),
            size: CGSize(width: max(1, cell.width - gap), height: max(1, cell.height - gap)),
            fontType: .system,
            textColor: isSelected ? .white : title == nil ? .primary.opacity(0.35) : .primary,
            fill: isSelected ? .accentColor : LayoutKeyGrid.keyColor,
            cornerRadius: gap * 1.5,
            borderWidth: 0,
        )
        .animation(nil, value: isSelected)

        if let title {
            face
                .contentShape(Rectangle())
                .onTapGesture { onTap(key) }
                // VoiceOver activates through the action, not the tap gesture.
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(lang.string(title))
                .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
                .accessibilityAction { onTap(key) }
        } else {
            face.accessibilityHidden(true)
        }
    }

    /// The symbols `LayoutKeyGrid` draws on the same keys.
    private static func image(_ key: Int) -> Image? {
        let symbol: String? = switch key {
        case 4: "delete.left"
        case GoodTaigiKeys.script: "character.square"
        case 10: "shift"
        case 15: "face.smiling"
        case 19: ButtonImageProvider.returnKeySymbolName(for: nil)
        default: nil
        }
        return symbol.map(Image.init(latinSystemName:))
    }
}
