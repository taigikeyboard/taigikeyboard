import AppKit
import SwiftUI
@testable import TaigiInputMethodCore
import XCTest

@MainActor
final class SettingsRowLabelTests: XCTestCase {
    private var suiteName = ""
    private var userDefaults = UserDefaults.standard

    override func setUp() async throws {
        try await super.setUp()
        suiteName = "SettingsRowLabelTests.\(UUID().uuidString)"
        userDefaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
    }

    override func tearDown() async throws {
        userDefaults.removePersistentDomain(forName: suiteName)
        try await super.tearDown()
    }

    private func makeStore(_ language: DisplayLanguage = .hanji) -> DisplayLanguageStore {
        TestFixtures.makeDisplayLanguageStore(language, userDefaults: userDefaults)
    }

    func testCaptionResolution_prefersSelectedOptionAndFallsBackToRowKey() {
        let store = makeStore()
        for lang in DisplayLanguage.productionLanguages {
            store.setLanguage(lang)

            let numeric = SettingsRowLabel.caption(
                titleKey: .settingsToneInputScheme,
                selectedOptionKey: ToneInputScheme.standard.labelKey,
                in: store,
            )
            let telex = SettingsRowLabel.caption(
                titleKey: .settingsToneInputScheme,
                selectedOptionKey: ToneInputScheme.telex.labelKey,
                in: store,
            )
            XCTAssertEqual(numeric, store.caption(for: .settingsToneSchemeStandard), "\(lang.tag)")
            XCTAssertEqual(telex, store.caption(for: .settingsToneSchemeTelex), "\(lang.tag)")
            XCTAssertNotEqual(numeric, telex, "\(lang.tag)")

            let separator = SettingsRowLabel.caption(
                titleKey: .settingsSyllableSeparator,
                selectedOptionKey: SyllableSeparator.hyphen.displayNameKey,
                in: store,
            )
            XCTAssertEqual(separator, store.caption(for: .settingsSyllableSeparator), "\(lang.tag)")

            XCTAssertNil(
                SettingsRowLabel.caption(titleKey: .dictionaryCustomDictEnabled, in: store),
                "\(lang.tag)",
            )
        }
    }

    func testSettingsPanes_fitDetailWidthAcrossAllProductionLanguages() {
        // The color theme varies with the state; Custom's colors are a sheet
        // laid out at its own width.
        // Manage Fonts is laid out on both sides of its switch: Romanization
        // adds Same as Hanji.
        let states: [(inputMode: InputMode, isSokphah: Bool, toneScheme: ToneInputScheme, theme: CandidateColorTheme)] = [
            (.tl, false, .telex, .default),
            (.tl, true, .telex, .default),
            (.tps, false, .standard, .custom),
        ]
        for lang in DisplayLanguage.productionLanguages {
            let store = makeStore(lang)
            for state in states {
                userDefaults.set(state.inputMode.rawValue, forKey: SettingsStore.Keys.inputMode.name)
                userDefaults.set(
                    state.inputMode == .tps ? InputMode.poj.rawValue : InputMode.tl.rawValue,
                    forKey: SettingsStore.Keys.lastRomanizationMode.name,
                )
                userDefaults.set(state.isSokphah, forKey: SettingsStore.Keys.isSokphahEnabled.name)
                userDefaults.set(state.toneScheme.rawValue, forKey: SettingsStore.Keys.toneInputScheme.name)
                userDefaults.set(state.theme.rawValue, forKey: SettingsStore.Keys.candidateColorTheme.name)
                let context = "\(lang.tag)-\(state.inputMode.rawValue)-\(state.isSokphah ? "sh" : "plain")"

                assertFitsDetailWidth(GeneralSettingsView(), store: store, context: "general-\(context)")
                assertFitsDetailWidth(AppearanceSettingsView(), store: store, context: "appearance-\(context)")
                assertFitsDetailWidth(
                    CandidateColorsSheet(),
                    store: store,
                    width: CandidateColorsSheet.width,
                    context: "colorsSheet-\(context)",
                )
                assertFitsDetailWidth(
                    CustomDictionaryPage(client: FakeUserDataClient()),
                    store: store,
                    context: "customDict-\(context)",
                )
                for target in FontTarget.allCases {
                    assertFitsDetailWidth(
                        FontManagementPage(target: target),
                        store: store,
                        context: "fonts-\(target)-\(context)",
                    )
                }
            }
            let settingsStore = SettingsStore(userDefaults: userDefaults)
            let nowMs = DeveloperOptionsView.unixMillis(Date())
            for mode in LearningPauseMode.allCases {
                settingsStore.setLearningPauseMode(mode, at: nowMs)
                assertFitsDetailWidth(
                    DeveloperOptionsView(userDefaults: userDefaults),
                    store: store,
                    context: "developerOptions-\(mode.rawValue)-\(lang.tag)",
                )
            }
            settingsStore.setLearningPauseMode(.off, at: nowMs)
        }
    }

    func testSettingsRowLabel_rendersAndWrapsMultiLineCaptionsInGroupedForm() {
        for lang in DisplayLanguage.productionLanguages {
            let store = makeStore(lang)
            let uncaptionedHeight = assertFitsDetailWidth(
                Form {
                    Section {
                        Toggle(isOn: .constant(true)) {
                            SettingsRowLabel(titleKey: .settingsCAffricate)
                        }
                    }
                }
                .formStyle(.grouped),
                store: store,
                context: "uncaptioned-\(lang.tag)",
            ).height

            let singleLineHeight = assertFitsDetailWidth(
                Form {
                    Section {
                        Toggle(isOn: .constant(true)) {
                            SettingsRowLabel(titleKey: .settingsAutoSpace)
                        }
                    }
                }
                .formStyle(.grouped),
                store: store,
                context: "singleLine-\(lang.tag)",
            ).height

            let multiLineHeight = assertFitsDetailWidth(
                Form {
                    Section {
                        Picker(selection: .constant(SyllableSeparator.hyphen)) {
                            Text(store.string(.desktopTelexGuideHyphen)).tag(SyllableSeparator.hyphen)
                        } label: {
                            SettingsRowLabel(
                                titleKey: .settingsSyllableSeparator,
                                selectedOptionKey: SyllableSeparator.hyphen.displayNameKey,
                            )
                        }
                    }
                }
                .formStyle(.grouped),
                store: store,
                context: "multiLine-\(lang.tag)",
            ).height

            XCTAssertGreaterThan(singleLineHeight, uncaptionedHeight, "\(lang.tag) caption did not add row height")
            XCTAssertGreaterThan(multiLineHeight, singleLineHeight, "\(lang.tag) multi-line caption did not wrap")
        }
    }

    @discardableResult
    private func assertFitsDetailWidth(
        _ view: some View,
        store: DisplayLanguageStore,
        width: CGFloat = SettingsPaneLayout.detailWidth,
        context: String,
    ) -> NSSize {
        let root = view
            .environment(store)
            .defaultAppStorage(userDefaults)
        let hosting = NSHostingView(rootView: root)
        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: width, height: 1000),
            styleMask: [.titled],
            backing: .buffered,
            defer: false,
        )
        window.contentView = hosting
        hosting.layoutSubtreeIfNeeded()
        window.layoutIfNeeded()
        let size = hosting.fittingSize
        XCTAssertLessThanOrEqual(
            size.width,
            width + 1,
            "\(context) overflowed \(width)",
        )
        XCTAssertGreaterThan(size.height, 0, "\(context) collapsed")
        for scrollView in TestFixtures.descendants(of: hosting, as: NSScrollView.self) {
            if let documentView = scrollView.documentView {
                XCTAssertLessThanOrEqual(
                    documentView.frame.width,
                    width + 1,
                    "\(context) scroll document overflowed \(width)",
                )
            }
        }
        return size
    }
}
