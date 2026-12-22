import SwiftUI

/// GoodTaigi settings: display and typing switches. The flick slots are edited in a custom layout
/// (`GoodTaigiEditorView`, Layout tab).
struct GoodTaigiOptions: View {
    @Environment(DisplayLanguageStore.self) private var lang
    @AppStorage("gridDigits", store: SharedSettings.sharedUserDefaults) private var digits = false
    @AppStorage("gridWheel", store: SharedSettings.sharedUserDefaults) private var wheel = true
    @AppStorage("gridToneRing", store: SharedSettings.sharedUserDefaults) private var toneRing = false
    @AppStorage("gridPojDot", store: SharedSettings.sharedUserDefaults) private var dot = false
    @AppStorage("gridHints", store: SharedSettings.sharedUserDefaults) private var hints = true
    @AppStorage("gridDialect", store: SharedSettings.sharedUserDefaults) private var dialect = false
    @AppStorage("gridLetters", store: SharedSettings.sharedUserDefaults) private var letters = false
    @AppStorage("gridConvert", store: SharedSettings.sharedUserDefaults) private var convert = true
    @AppStorage("gridTriples", store: SharedSettings.sharedUserDefaults) private var triples = true
    @AppStorage("gridTriangle", store: SharedSettings.sharedUserDefaults) private var triangle = false
    @AppStorage("gridNg", store: SharedSettings.sharedUserDefaults) private var directNg = false

    var body: some View {
        Form {
            Section {
                Toggle(lang.string(.layoutGridHints), isOn: $hints)
                Toggle(lang.string(.layoutGridWheel), isOn: $wheel)
                Toggle(lang.string(.layoutGridDigits), isOn: $digits)
                Toggle(lang.string(.layoutGridLetters), isOn: $letters)
                Toggle(lang.string(.layoutGridToneRing), isOn: $toneRing)
            } header: {
                Text(lang.string(.settingsKeyboardSectionTitle)).font(AppStyle.sectionHeaderFont)
            }

            Section {
                Toggle(lang.string(.layoutGridDialect), isOn: $dialect)
                Toggle(isOn: $convert) { Text(verbatim: "en → ian") }
                Toggle(isOn: $triples) { Text(verbatim: "iau · uai / oai  \(lang.string(.layoutGridTriples))") }
                Toggle(lang.string(.layoutGridTriangle), isOn: $triangle)
                Toggle(lang.string(.layoutGridNg), isOn: $directNg)
                if SharedSettings.shared.inputMode == .poj {
                    Toggle(lang.string(.layoutGridDot), isOn: $dot)
                }
            } header: {
                Text(lang.string(.settingsTypingSectionTitle)).font(AppStyle.sectionHeaderFont)
            }
        }
        .navigationTitle(lang.string(.layoutGoodTaigi))
        .navigationBarTitleDisplayMode(.inline)
    }
}
