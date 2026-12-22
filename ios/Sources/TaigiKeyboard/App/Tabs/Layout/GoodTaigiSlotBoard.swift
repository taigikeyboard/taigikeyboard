import SwiftUI

/// The slots of one flick-slot bank, drawn on the key board's tones: each layer is a 3 × 3 block with
/// the tap in the middle and each flick where the finger goes, first layer left, second right. An
/// empty slot is a dashed outline. Slots are edited like board keys, by tapping: the editor decides
/// what a tap does.
struct GoodTaigiSlotBoard: View {
    @Environment(DisplayLanguageStore.self) private var lang
    let bank: GoodTaigiSlotBank
    let values: [String]
    let selected: Int?
    /// A second slot drawn selected, marked to swap with `selected`.
    let partner: Int?
    let onTap: (Int) -> Void

    /// A layer's slots as they lie around the key (0 = tap, then clockwise from east).
    private static let rows = [[6, 7, 8], [5, 0, 1], [4, 3, 2]]
    private static let arrows = ["•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗"]

    var body: some View {
        HStack(spacing: 12) {
            ForEach(0 ..< bank.layers, id: \.self) { layer in
                VStack(spacing: 4) {
                    ForEach(Self.rows, id: \.self) { row in
                        HStack(spacing: 4) {
                            ForEach(row, id: \.self) { slot(layer * GoodTaigiSlotBank.layerSlots + $0) }
                        }
                    }
                }
                // One layer keeps the block size two have.
                .frame(maxWidth: 260)
            }
        }
        .padding(8)
        .frame(maxWidth: .infinity)
        .background(LayoutKeyGrid.boardColor, in: RoundedRectangle(cornerRadius: AppStyle.previewCornerRadius))
    }

    private func slot(_ index: Int) -> some View {
        let value = values.indices.contains(index) ? values[index] : ""
        let label = bank.label(of: value)
        let isEditable = bank.isEditable(index)
        let isSelected = index == selected || index == partner
        let isEmpty = value.isEmpty && isEditable
        let shape = RoundedRectangle(cornerRadius: 6)
        return Text(verbatim: isEditable ? label : Self.arrows[0])
            .font(.system(size: 18))
            .lineLimit(1)
            .minimumScaleFactor(0.5)
            .foregroundStyle(isSelected ? Color.white : Color.primary)
            .padding(.horizontal, 2)
            .frame(maxWidth: .infinity, minHeight: 44, maxHeight: 44)
            .background(isSelected ? Color.accentColor : isEmpty ? Color.clear : LayoutKeyGrid.keyColor, in: shape)
            .overlay(shape.strokeBorder(Color.secondary, style: StrokeStyle(lineWidth: 1, dash: [3])).opacity(isEmpty && !isSelected ? 1 : 0))
            .opacity(isEditable ? 1 : 0.5)
            .animation(nil, value: isSelected)
            .contentShape(shape)
            .onTapGesture {
                if isEditable {
                    onTap(index)
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(accessibilityName(of: index, label: label))
            .accessibilityAddTraits(isSelected ? [.isButton, .isSelected] : .isButton)
            .accessibilityAction { onTap(index) }
            .accessibilityHidden(!isEditable)
    }

    /// Layer, direction, then what the slot types.
    private func accessibilityName(of index: Int, label: String) -> String {
        let layer = index / GoodTaigiSlotBank.layerSlots + 1
        let value = label.isEmpty ? lang.string(.settingsSyllableSeparatorNone) : label
        return "\(layer) \(Self.arrows[index % GoodTaigiSlotBank.layerSlots]) \(value)"
    }
}
