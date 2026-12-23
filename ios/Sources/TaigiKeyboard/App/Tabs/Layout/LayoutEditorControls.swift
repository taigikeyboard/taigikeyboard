import SwiftUI

// The controls both layout editors share (`LayoutEditorView`, `GoodTaigiEditorView`): the chips,
// the button row below the board, and the tray.

/// A row of capsule chips, one of them lit.
struct LayoutEditorChips<Item: Hashable>: View {
    @Environment(DisplayLanguageStore.self) private var lang
    let items: [Item]
    let selected: Item
    let titleKey: (Item) -> StringKey
    var unselectedFill = Color(.secondarySystemGroupedBackground)
    var edgePadding = AppStyle.horizontalPadding
    let onSelect: (Item) -> Void

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(items, id: \.self) { item in
                    let isSelected = item == selected
                    Button {
                        onSelect(item)
                    } label: {
                        Text(lang.string(titleKey(item)))
                            .font(AppStyle.captionFont)
                            .foregroundStyle(isSelected ? Color.white : Color.primary)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 8)
                            .background(isSelected ? AppStyle.accentBlue : unselectedFill, in: Capsule())
                    }
                    .buttonStyle(.plain)
                    .accessibilityAddTraits(isSelected ? .isSelected : [])
                }
            }
            .padding(.horizontal, edgePadding)
        }
    }
}

/// Swap, undo and trash; each nil action is a disabled button.
struct LayoutEditorActions: View {
    @Environment(DisplayLanguageStore.self) private var lang
    let onSwap: (() -> Void)?
    let onUndo: (() -> Void)?
    let onRemove: (() -> Void)?

    var body: some View {
        HStack(spacing: 12) {
            button("arrow.left.arrow.right", lang.string(.themePhotoHintMove), onSwap)
                .buttonStyle(.borderedProminent)

            button("arrow.uturn.backward", lang.string(.desktopMenuUndo), onUndo)
                .buttonStyle(.bordered)

            button("trash", lang.string(.commonDelete), onRemove)
                .buttonStyle(.bordered)
                .tint(.red)
        }
        .buttonBorderShape(.capsule)
        .controlSize(.large)
    }

    private func button(_ symbol: String, _ label: String, _ action: (() -> Void)?) -> some View {
        Button(action: action ?? {}) {
            Image(latinSystemName: symbol)
                .font(AppStyle.bodyFont)
                .frame(maxWidth: .infinity)
        }
        .disabled(action == nil)
        .accessibilityLabel(label)
    }
}

/// A titled group of the tray.
struct LayoutTraySection<Content: View>: View {
    let title: String
    @ViewBuilder let content: Content

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(title)
                .font(AppStyle.sectionHeaderFont)
                .foregroundStyle(.secondary)
            content
        }
    }
}

/// As many equal columns of tray keys as fit.
struct LayoutTrayGrid<Content: View>: View {
    var minimumWidth: CGFloat = 44
    @ViewBuilder let content: Content

    var body: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: minimumWidth), spacing: 8)], spacing: 8) { content }
    }
}

/// One key of the tray.
struct LayoutTrayButton<Label: View>: View {
    var isSelected = false
    let action: () -> Void
    @ViewBuilder let label: Label

    var body: some View {
        Button(action: action) {
            label
                .font(AppStyle.bodyFont)
                .foregroundStyle(isSelected ? Color.white : Color.primary)
                .frame(maxWidth: .infinity, minHeight: 44)
                .background(isSelected ? AppStyle.accentBlue : Color(.secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 8))
                .animation(nil, value: isSelected)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(isSelected ? .isSelected : [])
    }
}
