import SwiftUI

/// The GoodTaigi section of the Settings tab: hints, extra flicks on the page keys, how finals are flicked,
/// which finals come out, then tones. The flick slots are edited in a custom layout (`GoodTaigiEditorView`,
/// Layout tab).
struct GoodTaigiSettingsSection: View {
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
        Section {
            Toggle(lang.string(.layoutGridHints), isOn: $hints)
            Toggle(lang.string(.layoutGridWheel), isOn: $wheel)
            Toggle(lang.string(.layoutGridLetters), isOn: $letters)
            Toggle(lang.string(.layoutGridDigits), isOn: $digits)
            Toggle(isOn: $triples) { Text(verbatim: "iau · uai / oai  \(lang.string(.layoutGridTriples))") }
            Toggle(lang.string(.layoutGridTriangle), isOn: $triangle)
            Toggle(lang.string(.layoutGridNg), isOn: $directNg)
            Toggle(isOn: $convert) { Text(verbatim: "en → ian") }
            Toggle(lang.string(.layoutGridDialect), isOn: $dialect)
            Toggle(lang.string(.layoutGridToneRing), isOn: $toneRing)
            // Shown in every mode, like the POJ section's rows.
            Toggle(lang.string(.layoutGridDot), isOn: $dot)
        } header: {
            Text(lang.string(.layoutGoodTaigi)).font(AppStyle.sectionHeaderFont)
        }
    }
}
