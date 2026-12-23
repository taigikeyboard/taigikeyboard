import SwiftUI

/// The name sheet a user-made item (theme, layout) asks for on create, and on an edit's Save: one
/// text field, then any `options` the item adds (a layout's use and link field), with Cancel and
/// `confirmTitle`. The caller handles a blank name. A sheet, not an alert: in an alert,
/// tapping OK dropped the word still being typed.
/// Mirrors Android `NameDialog`.
struct NameSheet<Options: View>: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @Environment(\.dismiss) private var dismiss
    let title: String
    let placeholder: String
    @Binding var name: String
    let confirmTitle: String
    let onConfirm: () -> Void
    @ViewBuilder let options: Options

    var body: some View {
        NavigationStack {
            Form {
                TextField(placeholder, text: $name)
                options
            }
            .navigationTitle(title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button(lang.string(.commonCancel)) { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button(confirmTitle, action: onConfirm)
                }
            }
        }
        .presentationDetents([.medium])
    }
}

extension NameSheet where Options == EmptyView {
    /// A theme's name, which has no other option.
    init(themeName: Binding<String>, lang: DisplayLanguageStore, confirmTitle: String, onConfirm: @escaping () -> Void) {
        self.init(
            title: lang.string(.themeNameHeader),
            placeholder: lang.string(.themeNamePlaceholder),
            name: themeName,
            confirmTitle: confirmTitle,
            onConfirm: onConfirm,
        ) {}
    }
}
