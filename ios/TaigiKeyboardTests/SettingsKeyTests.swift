import SwiftUI
@testable import TaigiKeyboard
import XCTest

/// Tests for the `SettingsKey<T>` typed descriptor introduced by B8a iOS
/// PR-2 and its `UserDefaults` typed-read/write/remove extensions. Coverage
/// pillars:
/// - Bool / Double / CGFloat / RawRepresentable / Codable codec round-trips.
/// - "absent or malformed → defaultValue" fallback per codec.
/// - `UserDefaults.remove(_:)` returns the slot to "absent → defaultValue".
/// - `SharedSettings` public properties still preserve their default value
///   when the backing key is absent (descriptor-wired defaults are
///   observable through the facade exactly as before).
/// - `isGlobeKeyEnabled` device-aware default survives the wrapper: absent
///   key → `DeviceCapabilities.prefersGlobeKeyByDefault`; `resetToDefaults()`
///   removes any stored value so the device default re-takes effect.
/// - `isFullAccessEnabled` semantics (Fork 5(s)): switched from
///   `bool(forKey:)` to descriptor-backed `object as? Bool ?? false`;
///   absent → false; stored `true` → true.
///
/// Each test builds a fresh `UserDefaults` suite to isolate from the App
/// Group store and from sibling tests.
final class SettingsKeyTests: XCTestCase {
    private var suiteName: String!
    private var defaults: UserDefaults!

    override func setUp() {
        super.setUp()
        suiteName = "SettingsKeyTests.\(UUID().uuidString)"
        defaults = UserDefaults(suiteName: suiteName)!
    }

    override func tearDown() {
        defaults.removePersistentDomain(forName: suiteName)
        defaults = nil
        suiteName = nil
        super.tearDown()
    }

    // MARK: - Bool codec

    func test_boolKey_absent_returnsDefault() {
        let key = SettingsKey<Bool>.bool("absentBool", default: true)
        XCTAssertTrue(defaults.value(for: key))
    }

    func test_boolKey_stored_returnsStoredValue() {
        let key = SettingsKey<Bool>.bool("storedBool", default: true)
        defaults.set(false, for: key)
        XCTAssertFalse(defaults.value(for: key))
    }

    func test_boolKey_remove_restoresDefault() {
        let key = SettingsKey<Bool>.bool("removableBool", default: true)
        defaults.set(false, for: key)
        defaults.remove(key)
        XCTAssertTrue(defaults.value(for: key), "After remove, descriptor default should re-apply")
    }

    func test_boolKey_storedNonBool_fallsBackToDefault() {
        let key = SettingsKey<Bool>.bool("boolMalformed", default: true)
        defaults.set("not-a-bool", forKey: "boolMalformed")
        XCTAssertTrue(defaults.value(for: key), "Non-Bool stored value falls back to descriptor default")
    }

    // MARK: - CGFloat codec

    func test_cgFloatKey_roundTripThroughDoubleStorage() {
        let key = SettingsKey<CGFloat>.cgFloat("cgFloatKey", default: 1.0)
        XCTAssertEqual(defaults.value(for: key), CGFloat(1.0))
        defaults.set(CGFloat(2.5), for: key)
        // On-disk representation is Double; descriptor reads it back as CGFloat.
        XCTAssertEqual(defaults.object(forKey: "cgFloatKey") as? Double, 2.5)
        XCTAssertEqual(defaults.value(for: key), CGFloat(2.5))
    }

    // MARK: - RawRepresentable<String> codec

    func test_rawRepKey_roundTripAndUnknownRawFallsBackToDefault() {
        let key: SettingsKey<InputMode> = .rawRep("rawRepKey", default: .tl)
        XCTAssertEqual(defaults.value(for: key), .tl)
        defaults.set(InputMode.poj, for: key)
        XCTAssertEqual(defaults.value(for: key), .poj)
        // Garbage stored raw → default.
        defaults.set("not-a-mode", forKey: "rawRepKey")
        XCTAssertEqual(defaults.value(for: key), .tl, "Unknown raw string falls back to descriptor default")
    }

    // MARK: - Codable codec

    func test_codableKey_roundTripAndCorruptedDataFallsBackToDefault() {
        let key: SettingsKey<KeyboardColorSettings> = .codable("codableKey", default: .default)
        XCTAssertEqual(defaults.value(for: key), .default)

        // Writing a non-default value round-trips through JSON.
        var custom = KeyboardColorSettings.default
        custom.background = .solid(CodableColor(.red))
        defaults.set(custom, for: key)
        XCTAssertEqual(defaults.value(for: key).background, custom.background)

        // Corrupted blob (random bytes) → default.
        defaults.set(Data([0xDE, 0xAD, 0xBE, 0xEF]), forKey: "codableKey")
        XCTAssertEqual(defaults.value(for: key), .default, "Undecodable data falls back to descriptor default")
    }

    // MARK: - SharedSettings facade integration

    // INVARIANT_space_flick_opt_in_default_off (docs/architecture/behavioral-invariants.md §65)
    func test_sharedSettings_absentKeys_returnDescriptorDefaults() {
        let settings = SharedSettings(userDefaults: defaults)

        XCTAssertEqual(settings.inputMode, .tl)
        XCTAssertEqual(settings.keyboardLayoutType, .phahTaigi)
        XCTAssertEqual(settings.fontType, .system)
        XCTAssertFalse(settings.isSpaceFlickEnabled, "the space-bar flick is off until the user turns it on")
        XCTAssertEqual(settings.lastTaigiInputMode, .tl)
        XCTAssertFalse(settings.isSplitKeyboardEnabled, "the keys stay whole until the user turns the split on")
        XCTAssertTrue(settings.isDoubleTapOOEnabled)
        XCTAssertTrue(settings.isDoubleTapNNEnabled)
        // Hanji-first out of the box (USER 2026-09-18), on every platform.
        XCTAssertTrue(settings.isHanjiFirst)
        XCTAssertFalse(settings.isOutputBothScripts)
        XCTAssertTrue(settings.isMoeDictEnabled)
        XCTAssertFalse(settings.isITaigiDictEnabled)
        XCTAssertFalse(settings.isLiteralRomanCandidateEnabled, "§34/S22 Show Typed Text First ships OFF")
        XCTAssertEqual(settings.syllableSeparator, .hyphen, "音節分隔 ships as the hyphen")
        XCTAssertTrue(settings.isNasalMarkerUppercaseEnabled, "ⁿ大本字 ships ON")
        XCTAssertFalse(settings.isKhinsiannInHanjiEnabled)
        XCTAssertFalse(settings.isHanLoMixedEnabled, "Hàn-Lô lām ships OFF")
        XCTAssertFalse(settings.isAutoSpaceEnabled)
        XCTAssertFalse(settings.isHanLoAutoSpaceEnabled)
        XCTAssertFalse(settings.isHanLoInWordHyphenEnabled)
    }

    /// The retired No Hyphens switch: a stored `true` becomes `.noSeparator`, a stored separator
    /// wins, `false` carries nothing over, and the switch goes either way.
    func test_storedNoHyphensSwitch_carriesOverAsNoSeparator() {
        let retiredName = "hyphenlessRomanEnabled"
        let settings = SharedSettings(userDefaults: defaults)
        defaults.set(true, forKey: retiredName)
        settings.carryOverHyphenlessRoman()
        XCTAssertEqual(settings.syllableSeparator, .noSeparator)
        XCTAssertNil(defaults.object(forKey: retiredName))

        defaults.set("space", forKey: "syllableSeparator")
        defaults.set(true, forKey: retiredName)
        settings.carryOverHyphenlessRoman()
        XCTAssertEqual(settings.syllableSeparator, .space, "a stored choice wins")
        XCTAssertNil(defaults.object(forKey: retiredName))

        defaults.removeObject(forKey: "syllableSeparator")
        defaults.set(false, forKey: retiredName)
        settings.carryOverHyphenlessRoman()
        XCTAssertEqual(settings.syllableSeparator, .hyphen)
        XCTAssertNil(defaults.object(forKey: "syllableSeparator"), "off carries nothing over")
        XCTAssertNil(defaults.object(forKey: retiredName))
    }

    func test_isFullAccessEnabled_absentReturnsFalse_andStoredTrueReturnsTrue() {
        let settings = SharedSettings(userDefaults: defaults)

        XCTAssertFalse(settings.isFullAccessEnabled, "Descriptor default (false) applies to absent key")
        settings.isFullAccessEnabled = true
        XCTAssertTrue(settings.isFullAccessEnabled)
    }

    func test_isSplitKeyboardEnabled_defaultsToOffAndRoundTrips() {
        let settings = SharedSettings(userDefaults: defaults)

        // Off by default, unlike Android; the key string is Android's `PreferenceKeys.SPLIT_KEYBOARD_ENABLED`.
        XCTAssertFalse(settings.isSplitKeyboardEnabled)
        settings.isSplitKeyboardEnabled = true
        XCTAssertTrue(settings.isSplitKeyboardEnabled)
        XCTAssertEqual(defaults.object(forKey: "keyboard__split_keyboard_enabled") as? Bool, true)
        settings.isSplitKeyboardEnabled = false
        XCTAssertFalse(settings.isSplitKeyboardEnabled)
    }

    func test_oneHandedMode_doesNotClearTheSplitKeyboardSetting() {
        let settings = SharedSettings(userDefaults: defaults)

        // One-handed mode takes precedence while on (`SplitKeyboardTrigger.resolve`) but leaves the
        // split setting alone, so the keys split again once one-handed mode is off.
        settings.isSplitKeyboardEnabled = true
        settings.oneHandedMode = .left
        XCTAssertTrue(settings.isSplitKeyboardEnabled)
        settings.oneHandedMode = .off
        XCTAssertTrue(settings.isSplitKeyboardEnabled)
    }

    // MARK: - Globe key (device-aware default)

    func test_isGlobeKeyEnabled_absent_returnsDeviceDefault() {
        let settings = SharedSettings(userDefaults: defaults)
        XCTAssertEqual(
            settings.isGlobeKeyEnabled,
            DeviceCapabilities.prefersGlobeKeyByDefault,
            "Absent globe key falls back to device-aware default, not descriptor default",
        )
    }

    func test_isGlobeKeyEnabled_storedValueOverridesDeviceDefault() {
        let settings = SharedSettings(userDefaults: defaults)
        let opposite = !DeviceCapabilities.prefersGlobeKeyByDefault
        settings.isGlobeKeyEnabled = opposite
        XCTAssertEqual(settings.isGlobeKeyEnabled, opposite)
    }

    func test_resetToDefaults_removesGlobeKey_soDeviceDefaultReturns() {
        let settings = SharedSettings(userDefaults: defaults)
        let opposite = !DeviceCapabilities.prefersGlobeKeyByDefault
        settings.isGlobeKeyEnabled = opposite
        XCTAssertEqual(settings.isGlobeKeyEnabled, opposite)

        settings.resetToDefaults()

        XCTAssertNil(defaults.object(forKey: "isGlobeKeyEnabled"), "Reset must remove the stored globe key")
        XCTAssertEqual(
            settings.isGlobeKeyEnabled,
            DeviceCapabilities.prefersGlobeKeyByDefault,
            "After reset, device-aware default re-applies",
        )
    }

    func test_isGlobeKeyEnabled_writeProducesOnDiskBoolFormat() {
        // The descriptor's on-disk Bool must match the pre-wrapper format exactly,
        // or an app upgrade would read a garbled value for this key.
        let settings = SharedSettings(userDefaults: defaults)
        settings.isGlobeKeyEnabled = true
        XCTAssertEqual(defaults.object(forKey: "isGlobeKeyEnabled") as? Bool, true)
        settings.isGlobeKeyEnabled = false
        XCTAssertEqual(defaults.object(forKey: "isGlobeKeyEnabled") as? Bool, false)
    }

    // MARK: - resetToDefaults covers every descriptor

    /// Catches the foot-gun where a new persisted property gets added to
    /// `SharedSettings` but the maintainer forgets to wire it into
    /// `resetToDefaults()`. Every descriptor-backed field is touched with
    /// a non-default value, then `resetToDefaults()` must restore the
    /// descriptor default for every one (except `displayLanguage`, which
    /// is preserved across reset).
    func test_resetToDefaults_restoresEveryDescriptorBackedProperty() {
        let settings = SharedSettings(userDefaults: defaults)

        // Flip every Bool to the opposite of its descriptor default.
        settings.isDoubleTapOOEnabled = false
        settings.isDoubleTapNNEnabled = false
        settings.isNasalMarkerUppercaseEnabled = false
        settings.storedIsHanjiFirst = true
        settings.storedIsOutputBothScripts = true
        settings.isAutoSpaceEnabled = true
        settings.isHanLoAutoSpaceEnabled = true
        settings.isHanLoInWordHyphenEnabled = true
        settings.isMoeDictEnabled = false
        settings.isNewwordDictEnabled = false
        settings.isKunggeDictEnabled = false
        settings.isITaigiDictEnabled = true
        settings.isTaiwanJapanDictEnabled = true
        settings.isTaiHuaDictEnabled = true
        settings.isTaiwanPlantDictEnabled = true
        settings.isSttiDictEnabled = false
        settings.isKhpooDictEnabled = false
        settings.isVariantEnabled = true
        settings.isKhiinEnabled = true
        settings.isLkkDictEnabled = false
        settings.isToolbarAutoCollapse = false
        settings.isTpsOrMappedToER = false
        settings.isLiteralRomanCandidateEnabled = true
        settings.isKhinsiannInHanjiEnabled = true
        settings.isHanLoMixedEnabled = true
        settings.syllableSeparator = .space
        settings.isGlobeKeyEnabled = !DeviceCapabilities.prefersGlobeKeyByDefault
        settings.isCustomDictEnabled = false

        // RawRep enums + font.
        settings.inputMode = .poj
        settings.keyboardLayoutType = .qwerty
        settings.fontType = .system
        settings.isSpaceFlickEnabled = true
        settings.isSplitKeyboardEnabled = true

        // App UI display language (String descriptor).
        settings.displayLanguage = DisplayLanguage.tailo.tag

        settings.resetToDefaults()

        XCTAssertEqual(settings.inputMode, .tl)
        XCTAssertEqual(settings.keyboardLayoutType, .phahTaigi)
        XCTAssertEqual(settings.fontType, .system)
        XCTAssertFalse(settings.isSpaceFlickEnabled)
        XCTAssertFalse(settings.isSplitKeyboardEnabled)
        XCTAssertEqual(settings.displayLanguage, DisplayLanguage.tailo.tag, "reset preserves display language")
        XCTAssertTrue(settings.isDoubleTapOOEnabled)
        XCTAssertTrue(settings.isDoubleTapNNEnabled)
        XCTAssertTrue(settings.isNasalMarkerUppercaseEnabled)
        XCTAssertTrue(settings.isHanjiFirst, "reset lands on the hanji-first default")
        XCTAssertFalse(settings.isOutputBothScripts)
        XCTAssertFalse(settings.isAutoSpaceEnabled)
        XCTAssertFalse(settings.isHanLoAutoSpaceEnabled)
        XCTAssertFalse(settings.isHanLoInWordHyphenEnabled)
        XCTAssertFalse(settings.isLiteralRomanCandidateEnabled)
        XCTAssertFalse(settings.isKhinsiannInHanjiEnabled)
        XCTAssertFalse(settings.isHanLoMixedEnabled)
        XCTAssertEqual(settings.syllableSeparator, .hyphen)
        XCTAssertTrue(settings.isMoeDictEnabled)
        XCTAssertTrue(settings.isNewwordDictEnabled)
        XCTAssertTrue(settings.isCustomDictEnabled)
        XCTAssertTrue(settings.isKunggeDictEnabled)
        XCTAssertFalse(settings.isITaigiDictEnabled)
        XCTAssertFalse(settings.isTaiwanJapanDictEnabled)
        XCTAssertFalse(settings.isTaiHuaDictEnabled)
        XCTAssertFalse(settings.isTaiwanPlantDictEnabled)
        XCTAssertTrue(settings.isSttiDictEnabled)
        XCTAssertTrue(settings.isKhpooDictEnabled)
        XCTAssertFalse(settings.isVariantEnabled)
        XCTAssertFalse(settings.isKhiinEnabled)
        XCTAssertTrue(settings.isLkkDictEnabled)
        XCTAssertTrue(settings.isToolbarAutoCollapse)
        XCTAssertTrue(settings.isTpsOrMappedToER)
        XCTAssertEqual(settings.isGlobeKeyEnabled, DeviceCapabilities.prefersGlobeKeyByDefault)
    }

    func test_autoSpaceCascade_preservesStoredChildValuesWhenParentTogglesOff() {
        let settings = SharedSettings(userDefaults: defaults)
        settings.isAutoSpaceEnabled = true
        settings.isHanLoAutoSpaceEnabled = true
        settings.isHanLoInWordHyphenEnabled = true

        settings.isAutoSpaceEnabled = false
        XCTAssertTrue(settings.isHanLoAutoSpaceEnabled)
        XCTAssertTrue(settings.isHanLoInWordHyphenEnabled)

        settings.isAutoSpaceEnabled = true
        settings.isHanLoAutoSpaceEnabled = false
        XCTAssertTrue(settings.isHanLoInWordHyphenEnabled)
    }

    // MARK: - DisplayLanguage roster + clamp

    func test_INVARIANT_DISPLAY_LANGUAGE_PRODUCTION_ROSTER_pinsHanjiEnglishJapaneseTailoAndPoj() {
        // CROSS-PLATFORM INVARIANT — must equal the Android productionLanguages roster + tools/i18n
        // PRODUCTION_LANGUAGES, same order (behavioral-invariants.md §37).
        XCTAssertEqual(DisplayLanguage.productionLanguages.map(\.tag), ["hanji", "en", "ja", "tailo", "poj"])
    }

    func test_INVARIANT_DISPLAY_LANGUAGE_PRODUCTION_ROSTER_fromTagMapsKnownAndUnknownTags() {
        // Production languages resolve to themselves in every build (tailo/poj joined the roster in R5-2/R6-2).
        XCTAssertEqual(DisplayLanguage.fromTag("hanji"), .hanji)
        XCTAssertEqual(DisplayLanguage.fromTag("en"), .english)
        XCTAssertEqual(DisplayLanguage.fromTag("ja"), .japanese)
        XCTAssertEqual(DisplayLanguage.fromTag("tailo"), .tailo)
        XCTAssertEqual(DisplayLanguage.fromTag("poj"), .poj)
        // Unknown tags map to Hanji so the picker selection matches the rendered language.
        XCTAssertEqual(DisplayLanguage.fromTag("xx"), .hanji)
    }

    func test_INVARIANT_DISPLAY_LANGUAGE_AUTOMATIC_RESOLUTION_defaultTagIsSystemAutomatic() {
        // Default before any user pick = system (Automatic), so a fresh install follows the device OS locale.
        // CROSS-PLATFORM INVARIANT — mirrors Android DisplayLanguageTest.defaultTag_resolvesToSystemAutomatic.
        XCTAssertEqual(DisplayLanguage.defaultTag, "system")
        XCTAssertEqual(DisplayLanguage.fromTag(DisplayLanguage.defaultTag), .system)
    }

    func test_INVARIANT_DISPLAY_LANGUAGE_PRODUCTION_ROSTER_selectableRoster() {
        XCTAssertEqual(DisplayLanguage.selectableLanguages.map(\.tag), ["system", "hanji", "en", "ja", "tailo", "poj"])
    }

    func test_INVARIANT_DISPLAY_LANGUAGE_PRODUCTION_ROSTER_systemLeadsSelectableButNotRoster() {
        // System (Automatic) is a selection policy, not an authored language: it leads the picker but
        // never joins the production (authored-catalog) roster.
        XCTAssertEqual(DisplayLanguage.productionLanguages.map(\.tag), ["hanji", "en", "ja", "tailo", "poj"])
        XCTAssertEqual(DisplayLanguage.selectableLanguages.first, .system)
        XCTAssertFalse(DisplayLanguage.productionLanguages.contains(.system))
        // "system" is selectable, so it round-trips.
        XCTAssertEqual(DisplayLanguage.fromTag("system"), .system)
    }

    // MARK: - Automatic (system) resolution

    func test_INVARIANT_DISPLAY_LANGUAGE_AUTOMATIC_RESOLUTION_mapsDeviceSubtagToConcreteLanguage() {
        // resolveAutomatic maps the device OS language subtag to a concrete authored language:
        // ja* → Japanese, en* → English, anything else (incl. zh* / empty) → Hanji.
        XCTAssertEqual(DisplayLanguage.resolveAutomatic("ja"), .japanese)
        XCTAssertEqual(DisplayLanguage.resolveAutomatic("en"), .english)
        XCTAssertEqual(DisplayLanguage.resolveAutomatic("zh"), .hanji)
        XCTAssertEqual(DisplayLanguage.resolveAutomatic("fr"), .hanji)
        XCTAssertEqual(DisplayLanguage.resolveAutomatic(""), .hanji)
    }

    func test_INVARIANT_DISPLAY_LANGUAGE_AUTOMATIC_RESOLUTION_effectiveLanguageDefersOnlyForSystem() {
        // An explicit language resolves to itself regardless of the device subtag.
        XCTAssertEqual(DisplayLanguage.hanji.effectiveLanguage("ja"), .hanji)
        // .system defers to the device subtag via resolveAutomatic.
        XCTAssertEqual(DisplayLanguage.system.effectiveLanguage("ja"), .japanese)
        XCTAssertEqual(DisplayLanguage.system.effectiveLanguage("en"), .english)
        XCTAssertEqual(DisplayLanguage.system.effectiveLanguage("zh"), .hanji)
        XCTAssertEqual(DisplayLanguage.system.effectiveLanguage("de"), .hanji)
    }

    // MARK: - Raw-key migration parity

    /// Locks in the exact persisted `UserDefaults` key strings per
    /// property. If a future refactor renames a descriptor key, existing
    /// users' stored values would be silently abandoned — this test
    /// catches that by writing through the legacy raw key and reading
    /// back through the facade.
    func test_legacyRawKeys_roundTripThroughFacade() {
        let settings = SharedSettings(userDefaults: defaults)

        // Bool fields — write opposite of descriptor default via raw key.
        defaults.set(false, forKey: "enableDoubleTapOO")
        defaults.set(false, forKey: "enableDoubleTapNN")
        defaults.set(false, forKey: "nasalMarkerUppercaseEnabled")
        defaults.set(true, forKey: "isTranslateSwapped")
        defaults.set(true, forKey: "outputBothScripts")
        defaults.set(true, forKey: "autoSpaceEnabled")
        defaults.set(false, forKey: "customDictEnabled")
        defaults.set(false, forKey: "moeDictEnabled")
        defaults.set(false, forKey: "newwordDictEnabled")
        defaults.set(false, forKey: "kunggeDictEnabled")
        defaults.set(true, forKey: "iTaigiDictEnabled")
        defaults.set(true, forKey: "taiwanJapanDictEnabled")
        defaults.set(true, forKey: "taiHuaDictEnabled")
        defaults.set(true, forKey: "taiwanPlantDictEnabled")
        defaults.set(false, forKey: "sttiDictEnabled")
        defaults.set(false, forKey: "khpooDictEnabled")
        defaults.set(true, forKey: "variantEnabled")
        defaults.set(true, forKey: "khiin")
        defaults.set(false, forKey: "lkkDictEnabled")
        defaults.set(false, forKey: "toolbarAutoCollapse")
        defaults.set(false, forKey: "tpsOrMapsToER")
        defaults.set(true, forKey: "khinsiannInHanjiEnabled")
        defaults.set(true, forKey: "fullAccessEnabled")
        defaults.set(true, forKey: "isGlobeKeyEnabled")

        // RawRep enums.
        defaults.set(InputMode.poj.rawValue, forKey: "inputMode")
        defaults.set(KeyboardLayoutType.qwerty.rawValue, forKey: "keyboardLayoutType")
        defaults.set(FontType.system.rawValue, forKey: "fontType")

        // App UI display language (frozen key "displayLanguage").
        defaults.set(DisplayLanguage.tailo.tag, forKey: "displayLanguage")

        // Facade reads through the descriptors.
        XCTAssertFalse(settings.isDoubleTapOOEnabled)
        XCTAssertFalse(settings.isDoubleTapNNEnabled)
        XCTAssertFalse(settings.isNasalMarkerUppercaseEnabled)
        XCTAssertTrue(settings.isHanjiFirst)
        XCTAssertTrue(settings.isOutputBothScripts)
        XCTAssertTrue(settings.isAutoSpaceEnabled)
        XCTAssertFalse(settings.isCustomDictEnabled)
        XCTAssertFalse(settings.isMoeDictEnabled)
        XCTAssertFalse(settings.isNewwordDictEnabled)
        XCTAssertFalse(settings.isKunggeDictEnabled)
        XCTAssertTrue(settings.isITaigiDictEnabled)
        XCTAssertTrue(settings.isTaiwanJapanDictEnabled)
        XCTAssertTrue(settings.isTaiHuaDictEnabled)
        XCTAssertTrue(settings.isTaiwanPlantDictEnabled)
        XCTAssertFalse(settings.isSttiDictEnabled)
        XCTAssertFalse(settings.isKhpooDictEnabled)
        XCTAssertTrue(settings.isVariantEnabled)
        XCTAssertTrue(settings.isKhiinEnabled)
        XCTAssertFalse(settings.isLkkDictEnabled)
        XCTAssertFalse(settings.isToolbarAutoCollapse)
        XCTAssertFalse(settings.isTpsOrMappedToER)
        XCTAssertTrue(settings.isKhinsiannInHanjiEnabled)
        XCTAssertTrue(settings.isFullAccessEnabled)
        XCTAssertTrue(settings.isGlobeKeyEnabled)
        XCTAssertEqual(settings.inputMode, .poj)
        XCTAssertEqual(settings.keyboardLayoutType, .qwerty)
        XCTAssertEqual(settings.fontType, .system)
        XCTAssertEqual(settings.displayLanguage, DisplayLanguage.tailo.tag)
    }
}
