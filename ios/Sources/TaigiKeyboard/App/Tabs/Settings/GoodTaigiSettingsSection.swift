import SwiftUI

/// The GoodTaigi section of the Settings tab (`GoodTaigiSwitches.rows`). The flick slots are edited in a
/// custom layout (`GoodTaigiEditorView`, Layout tab).
struct GoodTaigiSettingsSection: View {
    @Environment(DisplayLanguageStore.self) private var lang
    private let switches = GoodTaigiSwitches()

    var body: some View {
        Section {
            ForEach(switches.rows(lang)) { row in
                Toggle(row.label, isOn: row.isOn)
            }
        } header: {
            Text(lang.string(.layoutGoodTaigi)).font(AppStyle.sectionHeaderFont)
        }
    }
}
