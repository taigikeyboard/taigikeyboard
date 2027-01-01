import SwiftUI

/// Sub-page for GoodTaigi switches (`GoodTaigiSwitches.rows`), reached from the Settings tab.
/// Progressive disclosure per Apple HIG Layout: keeps the 12 grid switches off the root Settings screen.
/// The flick slots are edited in a custom layout (`GoodTaigiEditorView`, Layout tab).
struct GoodTaigiSettingsView: View {
    @Environment(DisplayLanguageStore.self) private var lang
    private let switches = GoodTaigiSwitches()

    var body: some View {
        Form {
            Section {
                ForEach(switches.rows(lang)) { row in
                    Toggle(row.label, isOn: row.isOn)
                }
            }
        }
        .navigationTitle(lang.string(.layoutGoodTaigi))
        .navigationBarTitleDisplayMode(.inline)
    }
}
