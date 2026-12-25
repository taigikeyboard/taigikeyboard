@testable import TaigiInputMethodCore
import XCTest

/// String resolution against the generated maps. macOS resolves all five production languages the
/// same way — there is no catalog half — so these cases are what proves English and Japanese really
/// are reachable without a resource bundle.
final class StringResolverTests: XCTestCase {
    func testResolve_everyProductionLanguageHasItsOwnText() {
        let expected: [DisplayLanguage: String] = [
            .hanji: "介面語言",
            .tailo: "Kài-bīn gí-giân",
            .poj: "Kài-bīn gí-giân",
            .japanese: "表示言語",
            .english: "Display Language",
        ]
        for (language, text) in expected {
            XCTAssertEqual(StringResolver(language).resolve(.settingsDisplayLanguage), text, "\(language.tag)")
        }
    }

    func testResolve_automaticLabelIsTranslatedNotAnEndonym() {
        // The one picker row that is a real i18n key: the rest are language-invariant endonyms.
        XCTAssertEqual(StringResolver(.english).resolve(.settingsDisplayLanguageAutomatic), "Automatic")
        XCTAssertEqual(StringResolver(.hanji).resolve(.settingsDisplayLanguageAutomatic), "自動")
    }

    /// The generated typed accessor, not a raw `format` call: this is what a call site uses, and the
    /// `Int64` cast it emits is the reason the placeholder spec is `%lld` rather than `%d`.
    func testGeneratedFormatAccessor_interpolatesArgumentsInAuthoredOrder() {
        XCTAssertEqual(
            StringResolver(.english).dictionaryImportResult(imported: 12, skipped: 3),
            "Imported 12, skipped 3",
        )
        XCTAssertEqual(
            StringResolver(.hanji).dictionaryImportResult(imported: 12, skipped: 3),
            "成功匯入 12 項，跳過 3 項",
        )
    }

    /// No key macOS displays carries plural arms, so there is no runtime arm-selection to pin here.
    /// That the emitter produces the macOS-shaped selector at all is covered hermetically, against a
    /// synthetic key, by `tools/i18n/test_i18n.py`
    /// (`test_plural_accessor_names_the_generated_map_as_the_fallback_source`) — where it belongs,
    /// since tying it to a shipping string would make product copy answerable to a codegen test.
    func testGeneratedFormatAccessor_interpolatesTextTheProductDidNotAuthor() {
        // A version string the product never authored: a placeholder rather than something the
        // call site concatenates, so each language punctuates around it.
        XCTAssertEqual(
            StringResolver(.hanji).desktopUpdateAvailableMessage(latest: "3.7.0"),
            "台語齒盤 3.7.0 會使 táng-lóo。",
        )
        XCTAssertEqual(
            StringResolver(.english).desktopUpdateAvailableMessage(latest: "3.7.0"),
            "TaigiKeyboard 3.7.0 is available for download.",
        )
        XCTAssertEqual(
            StringResolver(.japanese).desktopUpdateAvailableMessage(latest: "3.7.0"),
            "TaigiKeyboard 3.7.0 がダウンロードできます。",
        )
    }

    func testNormalizedLanguage_mapsSystemToHanjiAndPreservesConcreteLanguages() {
        XCTAssertEqual(StringResolver.normalizedLanguage(.system), .hanji)
        for language in DisplayLanguage.productionLanguages {
            XCTAssertEqual(StringResolver.normalizedLanguage(language), language)
        }
    }
}
