import SwiftUI

/// One layer of a flick-slot bank, drawn like the slots of `LayoutCalloutStrip` for the selected key's
/// bubble: a 3 × 3 block with the tap in the middle and each flick where the finger goes. An empty slot is
/// a dashed outline with a plus. Slots are edited like board keys, by tapping: the editor decides what a
/// tap does.
struct GoodTaigiSlotBoard: View {
    @Environment(DisplayLanguageStore.self) private var lang
    /// Nil for a key that only moves (`values` are its labels, there to read) or no key (`values` is empty).
    let bank: GoodTaigiSlotBank?
    let layer: Int
    let values: [String]
    let selected: Int?
    /// A second slot drawn selected, marked to swap with `selected`.
    let partner: Int?
    let onTap: (Int) -> Void

    /// A layer's slots as they lie around the key (0 = tap, then clockwise from east).
    private static let rows = [[6, 7, 8], [5, 0, 1], [4, 3, 2]]
    private static let arrows = ["•", "→", "↘", "↓", "↙", "←", "↖", "↑", "↗"]

    var body: some View {
        VStack(spacing: 4) {
            ForEach(Self.rows, id: \.self) { row in
                HStack(spacing: 4) {
                    ForEach(row, id: \.self) { slot(layer * GoodTaigiSlotBank.layerSlots + $0) }
                }
            }
        }
    }

    private func slot(_ index: Int) -> some View {
        let value = values.indices.contains(index) ? values[index] : ""
        let label = bank?.label(of: value) ?? value
        let isEditable = bank?.isEditable(index) ?? false
        let isSelected = index == selected
        let isEmpty = value.isEmpty && (isEditable || values.isEmpty)
        let shape = RoundedRectangle(cornerRadius: 6)
        return Text(verbatim: isEmpty ? (isEditable ? "＋" : "") : isEditable || bank == nil ? label : Self.arrows[0])
            .font(.system(size: 18))
            .lineLimit(1)
            .minimumScaleFactor(0.5)
            .foregroundStyle(isSelected ? Color.white : isEmpty ? Color.secondary : Color.primary)
            .padding(.horizontal, 2)
            .frame(maxWidth: .infinity, minHeight: 44, maxHeight: 44)
            .background(isSelected ? Color.accentColor : Color.clear, in: shape)
            .overlay(shape.strokeBorder(Color.secondary, style: StrokeStyle(lineWidth: 1, dash: [3])).opacity((isEmpty || index == partner) && !isSelected ? 1 : 0))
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

    /// Direction, then what the slot types.
    private func accessibilityName(of index: Int, label: String) -> String {
        let value = label.isEmpty ? lang.string(.settingsSyllableSeparatorNone) : label
        return "\(Self.arrows[index % GoodTaigiSlotBank.layerSlots]) \(value)"
    }
}
