import AppKit
import SwiftUI
@testable import TaigiInputMethodCore
import XCTest

/// The persistence layer the engine and the settings form share. Every case
/// runs against its own `UserDefaults` suite, so nothing here can see — or
/// disturb — the settings of the machine running the tests.
final class SettingsStoreTests: XCTestCase {
    private var suiteName = ""
    private var userDefaults = UserDefaults.standard

    override func setUpWithError() throws {
        try super.setUpWithError()
        suiteName = "SettingsStoreTests.\(UUID().uuidString)"
        userDefaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
    }

    override func tearDown() {
        userDefaults.removePersistentDomain(forName: suiteName)
        super.tearDown()
    }

    private func makeStore() -> SettingsStore {
        SettingsStore(userDefaults: userDefaults)
    }

    // INVARIANT_HANJI_FIRST_DEFAULT (behavioral-invariants.md §48)
    /// Hanji-first out of the box (USER 2026-09-18): with nothing stored the
    /// swap reads on, and the punctuation width derived from it under
    /// Hanji–Romanization Pairing follows it.
    ///
    /// Also the regression test for reading a `Bool` through
    /// `UserDefaults.bool(forKey:)`, which answers `false` for an absent key:
    /// a setting that ships ON would be off for every new user.
    func testStore_withNothingStored_isHanjiFirst() {
        let store = makeStore()
        XCTAssertTrue(store.storedIsHanjiFirst)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isHanjiFirst.name))
    }

    // INVARIANT_DESKTOP_GENERAL_PANE_OUTPUT_SCRIPT_AND_RESET (behavioral-invariants.md §48)
    /// The General pane's reset button: every row the pane draws goes back, and
    /// nothing the pane does not draw — Appearance's keys, the update bookkeeping —
    /// moves. Removed, not written, like the other resets.
    func testResetGeneralSettings_putsEveryRowBackAndLeavesTheRestAlone() {
        let store = makeStore()
        userDefaults.set(InputMode.poj.rawValue, forKey: SettingsStore.Keys.inputMode.name)
        userDefaults.set(KeyboardLayout.colemak.rawValue, forKey: SettingsStore.Keys.keyboardLayout.name)
        userDefaults.set(ToneInputScheme.telex.rawValue, forKey: SettingsStore.Keys.toneInputScheme.name)
        userDefaults.set(false, forKey: SettingsStore.Keys.isHanjiFirst.name)
        userDefaults.set("en", forKey: SettingsStore.Keys.displayLanguage.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isAutoSpaceEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isHanLoAutoSpaceEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isHanLoInWordHyphenEnabled.name)
        userDefaults.set(false, forKey: SettingsStore.Keys.isCandidateWindowEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isLiteralRomanCandidateEnabled.name)
        userDefaults.set(SyllableSeparator.space.rawValue, forKey: SettingsStore.Keys.syllableSeparator.name)
        userDefaults.set(false, forKey: SettingsStore.Keys.isNasalMarkerUppercaseEnabled.name)
        userDefaults.set(NasalMarkerCaseMode.firstN.rawValue, forKey: SettingsStore.Keys.nasalMarkerCaseMode.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isKhinsiannInHanjiEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isOutputBothScripts.name)
        userDefaults.set(false, forKey: SettingsStore.Keys.isTpsAutoCorrectEnabled.name)
        userDefaults.set(false, forKey: SettingsStore.Keys.isTpsManualConversionEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsManualConversionInnVariantEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsDirectCandidateWindowEnabled.name)
        userDefaults.set(CandidateLayout.horizontal.rawValue, forKey: SettingsStore.Keys.candidateLayout.name)
        userDefaults.set("1.0.0", forKey: SettingsStore.Keys.updateLastNotifiedVersion.name)

        store.resetGeneralSettings()

        XCTAssertEqual(store.inputMode, SettingsStore.Keys.inputMode.defaultValue)
        XCTAssertEqual(store.keyboardLayout, .qwerty)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.keyboardLayout.name))
        XCTAssertEqual(store.toneInputScheme, SettingsStore.Keys.toneInputScheme.defaultValue)
        XCTAssertTrue(store.storedIsHanjiFirst, "back to hanji-first")
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isHanjiFirst.name), "removed, not written")
        XCTAssertEqual(userDefaults.string(forKey: SettingsStore.Keys.displayLanguage.name), "en", "display language kept")
        XCTAssertEqual(store.isAutoSpaceEnabled, SettingsStore.Keys.isAutoSpaceEnabled.defaultValue)
        XCTAssertEqual(store.isHanLoAutoSpaceEnabled, SettingsStore.Keys.isHanLoAutoSpaceEnabled.defaultValue)
        XCTAssertEqual(store.isHanLoInWordHyphenEnabled, SettingsStore.Keys.isHanLoInWordHyphenEnabled.defaultValue)
        XCTAssertEqual(store.isCandidateWindowEnabled, SettingsStore.Keys.isCandidateWindowEnabled.defaultValue)
        for key in [
            SettingsStore.Keys.isLiteralRomanCandidateEnabled,
            SettingsStore.Keys.isNasalMarkerUppercaseEnabled,
            SettingsStore.Keys.isKhinsiannInHanjiEnabled,
            SettingsStore.Keys.isOutputBothScripts,
            SettingsStore.Keys.isTpsAutoCorrectEnabled,
            SettingsStore.Keys.isTpsManualConversionEnabled,
            SettingsStore.Keys.isTpsManualConversionInnVariantEnabled,
            SettingsStore.Keys.isTpsDirectCandidateWindowEnabled,
            SettingsStore.Keys.isHanLoAutoSpaceEnabled,
            SettingsStore.Keys.isHanLoInWordHyphenEnabled,
        ] {
            XCTAssertNil(userDefaults.object(forKey: key.name), "\(key.name) removed, not written")
        }
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.syllableSeparator.name), "removed, not written")
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.nasalMarkerCaseMode.name), "removed, not written")
        XCTAssertEqual(store.candidateLayout, .horizontal, "外觀's key")
        XCTAssertEqual(store.updateLastNotifiedVersion, "1.0.0", "bookkeeping")
    }

    func testTpsManualConversionSettings_defaultsAndLiveReads() {
        let store = makeStore()
        XCTAssertTrue(store.isTpsManualConversionEnabled)
        XCTAssertFalse(store.isTpsManualConversionInnVariantEnabled)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isTpsManualConversionEnabled.name))
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isTpsManualConversionInnVariantEnabled.name))

        userDefaults.set(false, forKey: SettingsStore.Keys.isTpsManualConversionEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsManualConversionInnVariantEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isTpsDirectCandidateWindowEnabled.name)
        XCTAssertFalse(store.isTpsManualConversionEnabled)
        XCTAssertTrue(store.isTpsManualConversionInnVariantEnabled)
    }

    func testTpsDirectCandidateWindowSetting_defaultsAndSlotKeySet() {
        let store = makeStore()
        XCTAssertFalse(store.isTpsDirectCandidateWindowEnabled)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isTpsDirectCandidateWindowEnabled.name))

        store.switchInputMode(.pick(.tps))
        XCTAssertEqual(store.candidateSlotKeySet, .tpsDigits)

        store.isTpsDirectCandidateWindowEnabled = true
        XCTAssertTrue(store.isTpsDirectCandidateWindowEnabled)
        XCTAssertEqual(store.candidateSlotKeySet, .tpsShiftedLetters)

        // Switching back to romanization preserves the stored setting without affecting romanization slot keys.
        store.switchInputMode(.toggleTps)
        XCTAssertTrue(store.isTpsDirectCandidateWindowEnabled)
        XCTAssertEqual(store.candidateSlotKeySet, .bareKeys)
    }

    // MARK: - Keyboard layout

    func testKeyboardLayout_readsTheStoredChoiceLive_andDefaultsToQwerty() {
        let store = makeStore()
        XCTAssertEqual(store.keyboardLayout, .qwerty)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.keyboardLayout.name))
        for layout in KeyboardLayout.allCases {
            userDefaults.set(layout.rawValue, forKey: SettingsStore.Keys.keyboardLayout.name)
            XCTAssertEqual(store.keyboardLayout, layout)
        }
        userDefaults.set("unknown", forKey: SettingsStore.Keys.keyboardLayout.name)
        XCTAssertEqual(store.keyboardLayout, .qwerty)
    }

    // MARK: - Candidate display mode

    func testCandidateDisplayMode_withNothingStored_isSideBySide() {
        XCTAssertEqual(makeStore().candidateDisplayMode, .sideBySide)
    }

    func testCandidateDisplayMode_readsWhatTheSettingsFormWrites() {
        // The form writes through `@AppStorage`, which stores the raw string.
        userDefaults.set(
            CandidateDisplayMode.romanOnly.rawValue,
            forKey: SettingsStore.Keys.candidateDisplayMode.name,
        )

        XCTAssertEqual(makeStore().candidateDisplayMode, .romanOnly)

        userDefaults.set(
            CandidateDisplayMode.combined.rawValue,
            forKey: SettingsStore.Keys.candidateDisplayMode.name,
        )

        XCTAssertEqual(makeStore().candidateDisplayMode, .combined)
    }

    /// A hand-edited `defaults write`, or a mode a later version adds and an
    /// older build reads, must not leave the window with cells it cannot draw.
    func testCandidateDisplayMode_withAnUnknownStoredValue_fallsBackToSideBySide() {
        userDefaults.set("stacked", forKey: SettingsStore.Keys.candidateDisplayMode.name)

        XCTAssertEqual(makeStore().candidateDisplayMode, .sideBySide)
    }

    /// Storage contract shared by all four platforms (research doc §12): the
    /// key and all three raw values are spelled the same everywhere, so a future
    /// settings transfer carries one vocabulary.
    func testCandidateDisplayMode_storageSpellings_matchTheOtherPlatforms() {
        XCTAssertEqual(SettingsStore.Keys.candidateDisplayMode.name, "candidateDisplayMode")
        XCTAssertEqual(CandidateDisplayMode.sideBySide.rawValue, "sideBySide")
        XCTAssertEqual(CandidateDisplayMode.combined.rawValue, "combined")
        XCTAssertEqual(CandidateDisplayMode.romanOnly.rawValue, "romanOnly")
    }

    /// What the cycle shortcut steps through: the picker's order, and back to
    /// the start after as many presses as there are modes.
    func testCandidateDisplayMode_next_walksThePickerOrderAndComesBackRound() {
        XCTAssertEqual(CandidateDisplayMode.sideBySide.next, .combined)
        XCTAssertEqual(CandidateDisplayMode.combined.next, .romanOnly)
        XCTAssertEqual(CandidateDisplayMode.romanOnly.next, .sideBySide)
        XCTAssertEqual(CandidateDisplayMode.sideBySide.next.next.next, .sideBySide)
    }

    /// The store is read on every operation rather than snapshotted, so a mode
    /// changed from the menu applies to the next keystroke. A cached read would
    /// pass every other case in this file and fail only here.
    ///
    /// The write goes through a SECOND store rather than through the one being
    /// read: the input-source menu and the composing engine each hold their own
    /// instance, so a store that cached a read and refreshed the cache in its
    /// own setter would still leave the engine composing under the old mode —
    /// and a single-instance write/read would not notice.
    func testStore_isReadLive_evenForAChangeMadeThroughAnotherStore() {
        let engineStore = makeStore()
        XCTAssertEqual(engineStore.inputMode, .tl)

        makeStore().switchInputMode(.pick(.poj))

        XCTAssertEqual(engineStore.inputMode, .poj)
    }

    /// The same property for a setting nothing else in the process writes: a
    /// value changed underneath the store — `defaults write`, or a settings
    /// window bound straight to `UserDefaults` through `@AppStorage` — has to
    /// reach the engine without the store being told.
    func testStore_isReadLive_forAValueWrittenBehindTheStore() {
        let store = makeStore()
        XCTAssertFalse(store.isAutoSpaceEnabled)

        userDefaults.set(true, forKey: SettingsStore.Keys.isAutoSpaceEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isHanLoAutoSpaceEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isHanLoInWordHyphenEnabled.name)

        XCTAssertTrue(store.isAutoSpaceEnabled)
    }

    /// A pick of TPS remembers the romanization it left; a reset forgets it
    /// with the mode.
    func testAPickOfTps_remembersTheRomanization_andAResetForgetsBoth() {
        let store = makeStore()
        store.switchInputMode(.pick(.poj))

        XCTAssertEqual(store.switchInputMode(.pick(.tps)), .tps)
        XCTAssertEqual(userDefaults.string(forKey: SettingsStore.Keys.lastRomanizationMode.name), "poj")

        store.resetGeneralSettings()

        XCTAssertEqual(store.inputMode, .tl)
        XCTAssertNil(userDefaults.string(forKey: SettingsStore.Keys.lastRomanizationMode.name))
    }

    func testProjectedInputMethodAndRomanization_preserveLastRomanizationAndReset() {
        let store = makeStore()
        XCTAssertEqual(store.inputMethod, .romanization)
        XCTAssertEqual(store.displayedRomanization, .tl)

        XCTAssertEqual(store.setRomanization(.poj), .poj)
        XCTAssertEqual(store.inputMode, .poj)
        XCTAssertEqual(store.displayedRomanization, .poj)

        // Switching to the already-active input method leaves POJ intact.
        XCTAssertEqual(store.setInputMethod(.romanization), .poj)
        XCTAssertEqual(store.inputMode, .poj)

        // Entering TPS remembers POJ and exposes it as displayedRomanization.
        XCTAssertEqual(store.setInputMethod(.tps), .tps)
        XCTAssertEqual(store.inputMethod, .tps)
        XCTAssertEqual(userDefaults.string(forKey: SettingsStore.Keys.lastRomanizationMode.name), "poj")
        XCTAssertEqual(store.displayedRomanization, .poj)

        // Editing romanization while in TPS updates only lastRomanizationMode.
        XCTAssertEqual(store.setRomanization(.tl), .tps)
        XCTAssertEqual(store.inputMode, .tps)
        XCTAssertEqual(store.displayedRomanization, .tl)
        XCTAssertEqual(store.setRomanization(.poj), .tps)
        XCTAssertEqual(store.setInputMethod(.romanization), .poj)
        XCTAssertEqual(store.inputMode, .poj)

        store.resetGeneralSettings()
        XCTAssertEqual(store.inputMethod, .romanization)
        XCTAssertEqual(store.displayedRomanization, .tl)
        XCTAssertNil(userDefaults.string(forKey: SettingsStore.Keys.lastRomanizationMode.name))
    }

    /// Under TPS the digits pick, and the stored swap is kept for the way
    /// back; both come back with the romanization.
    func testTps_picksWithTheKeypad_andKeepsTheStoredSwap() {
        let store = makeStore()
        store.storedIsHanjiFirst = false
        XCTAssertEqual(store.candidateSlotKeySet, .bareKeys)

        store.switchInputMode(.pick(.tps))

        XCTAssertEqual(store.candidateSlotKeySet, .tpsDigits)
        XCTAssertFalse(store.storedIsHanjiFirst)

        store.switchInputMode(.toggleTps)

        XCTAssertEqual(store.candidateSlotKeySet, .bareKeys)
    }

    func testSokphah_masksUnderTps_usesDigits_hidesTelexGuide_andResets() {
        let store = makeStore()
        store.userDefaults.set(true, forKey: SettingsStore.Keys.isFHyphenEnabled.name)
        store.isTelexGuideShown = true
        XCTAssertEqual(store.candidateSlotKeySet, .bareKeysWithoutF)
        XCTAssertTrue(store.isTelexGuideWanted)

        store.isSokphahEnabled = true
        XCTAssertTrue(store.isTypingSokphah)
        XCTAssertEqual(store.candidateSlotKeySet, .digits)
        XCTAssertFalse(store.isTelexGuideWanted)

        store.switchInputMode(.pick(.poj))
        XCTAssertTrue(store.isTypingSokphah)
        XCTAssertEqual(store.candidateSlotKeySet, .digits)

        // TPS masks Sok-phah off while preserving the stored toggle.
        store.switchInputMode(.pick(.tps))
        XCTAssertFalse(store.isTypingSokphah)
        XCTAssertTrue(store.isSokphahEnabled)
        XCTAssertEqual(store.candidateSlotKeySet, .tpsDigits)

        // Switching back restores Sok-phah.
        store.switchInputMode(.toggleTps)
        XCTAssertTrue(store.isTypingSokphah)
        XCTAssertEqual(store.inputMethod, .sokphah)
        XCTAssertEqual(store.displayedRomanization, .poj)

        // Projected Input Method transitions preserve POJ and lastRomanizationMode.
        XCTAssertEqual(store.setInputMethod(.tps), .tps)
        XCTAssertEqual(store.inputMethod, .tps)
        XCTAssertTrue(store.isSokphahEnabled)
        XCTAssertEqual(store.displayedRomanization, .poj)
        XCTAssertEqual(store.setInputMethod(.sokphah), .poj)
        XCTAssertEqual(store.inputMethod, .sokphah)
        XCTAssertTrue(store.isTypingSokphah)
        XCTAssertEqual(store.setInputMethod(.romanization), .poj)
        XCTAssertEqual(store.inputMethod, .romanization)
        XCTAssertFalse(store.isSokphahEnabled)
        XCTAssertEqual(store.setInputMethod(.sokphah), .poj)
        XCTAssertEqual(store.inputMethod, .sokphah)
        XCTAssertTrue(store.isTypingSokphah)

        store.resetGeneralSettings()
        XCTAssertFalse(store.isSokphahEnabled)
        XCTAssertFalse(store.isTypingSokphah)
        XCTAssertEqual(store.inputMethod, .romanization)
        XCTAssertEqual(store.displayedRomanization, .tl)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isSokphahEnabled.name))
    }

    func testInputMode_writesTheRawValueOthersCanRead() {
        makeStore().switchInputMode(.pick(.poj))

        XCTAssertEqual(
            userDefaults.string(forKey: SettingsStore.Keys.inputMode.name),
            InputMode.poj.rawValue,
        )
    }

    /// A hand-written `defaults write`, or a mode a later version drops, must
    /// not leave the engine with a romanization it cannot render.
    func testInputMode_withAnUnknownStoredValue_fallsBackToTheDefault() {
        userDefaults.set("bopomofo", forKey: SettingsStore.Keys.inputMode.name)

        XCTAssertEqual(makeStore().inputMode, .tl)
    }

    /// Key spellings are the iOS ones on purpose
    /// (`ios/Sources/TaigiKeyboard/Settings/SharedSettings.swift:36-50`), so
    /// both platforms name the same setting the same way. Pinned because the
    /// alignment is invisible from this file alone.
    func testKeys_matchTheIOSSpellings() {
        XCTAssertEqual(SettingsStore.Keys.inputMode.name, "inputMode")
        XCTAssertEqual(SettingsStore.Keys.isHanjiFirst.name, "isTranslateSwapped")
        XCTAssertEqual(SettingsStore.Keys.displayLanguage.name, "displayLanguage")
    }

    /// The app UI language is the one setting whose default comes from the
    /// display-language roster rather than `EngineSettings.defaults` — the
    /// engine never reads it. A fresh install is Automatic.
    func testDisplayLanguage_withNothingStored_isTheAutomaticTag() {
        XCTAssertEqual(makeStore().displayLanguage, "system")
    }

    func testDisplayLanguage_roundTripsThroughTheSuite() {
        let store = makeStore()
        store.displayLanguage = DisplayLanguage.poj.tag

        XCTAssertEqual(store.displayLanguage, "poj")
        XCTAssertEqual(userDefaults.string(forKey: SettingsStore.Keys.displayLanguage.name), "poj")
    }

    /// Presentation-only like `displayLanguage`: a fresh install shows the
    /// vertical window (USER 2026-10-04), and a stored value from a build that
    /// removed a case, or a hand-edited `defaults write`, reads as that
    /// default rather than as a layout the router cannot build.
    func testCandidateLayout_withNothingStored_isVertical() {
        XCTAssertEqual(makeStore().candidateLayout, .vertical)
    }

    func testCandidateLayout_readsWhatTheSettingsFormWrites() {
        // The form writes through `@AppStorage`, which stores the raw string.
        userDefaults.set(
            CandidateLayout.vertical.rawValue,
            forKey: SettingsStore.Keys.candidateLayout.name,
        )
        XCTAssertEqual(makeStore().candidateLayout, .vertical)
    }

    func testCandidateLayout_withAnUnknownStoredValue_fallsBackToTheDefault() {
        userDefaults.set("diagonal", forKey: SettingsStore.Keys.candidateLayout.name)
        XCTAssertEqual(makeStore().candidateLayout, .vertical)
    }

    /// The Appearance pane's reset button, which has to reach every key that pane
    /// owns — a button that restored some of them would leave rows it visibly
    /// did not touch.
    @MainActor
    func testResetAppearanceSettings_putsEveryRowBack() {
        let store = makeStore()
        userDefaults.set("dark", forKey: "candidateAppearanceMode")
        userDefaults.set(CandidateLayout.horizontal.rawValue, forKey: SettingsStore.Keys.candidateLayout.name)
        userDefaults.set(
            CandidateDisplayMode.romanOnly.rawValue,
            forKey: SettingsStore.Keys.candidateDisplayMode.name,
        )
        userDefaults.set(23, forKey: SettingsStore.Keys.primaryFontSize.name)
        userDefaults.set(11, forKey: SettingsStore.Keys.secondaryFontSize.name)
        userDefaults.set(6, forKey: SettingsStore.Keys.candidatePadding.name)
        userDefaults.set(0, forKey: SettingsStore.Keys.candidateCornerRadius.name)
        userDefaults.set(50, forKey: SettingsStore.Keys.candidateHighlightFill.name)
        userDefaults.set(CandidateColorTheme.custom.rawValue, forKey: SettingsStore.Keys.candidateColorTheme.name)

        store.resetAppearanceSettings()

        XCTAssertNil(userDefaults.object(forKey: "candidateAppearanceMode"))
        XCTAssertEqual(store.candidateLayout, SettingsStore.Keys.candidateLayout.defaultValue)
        XCTAssertEqual(store.candidateDisplayMode, SettingsStore.Keys.candidateDisplayMode.defaultValue)
        XCTAssertEqual(store.candidateAppearance, CandidateAppearance.native)
        for key in [
            SettingsStore.Keys.primaryFontSize.name, SettingsStore.Keys.secondaryFontSize.name,
            SettingsStore.Keys.candidatePadding.name, SettingsStore.Keys.candidateCornerRadius.name,
            SettingsStore.Keys.candidateHighlightFill.name, SettingsStore.Keys.candidateColorTheme.name,
            SettingsStore.Keys.candidateTextColor.name, SettingsStore.Keys.candidateSelectedTextColor.name,
            SettingsStore.Keys.candidateBackgroundColor.name, SettingsStore.Keys.candidateSelectedBackgroundColor.name,
        ] {
            XCTAssertNil(userDefaults.object(forKey: key), "\(key) removed, not written")
        }
    }

    /// The typeface is Manage Fonts', not Appearance's: a pane's reset restores the rows
    /// that pane shows, and Appearance no longer shows the typeface.
    @MainActor
    func testResetAppearanceSettings_leavesTheTypefaceAlone() {
        userDefaults.set(CandidateFontChoice.genYoMin.rawValue, forKey: SettingsStore.Keys.fontType.name)

        makeStore().resetAppearanceSettings()

        XCTAssertEqual(makeStore().candidateFontSelection, .builtIn(.genYoMin))
    }

    /// Removed, not written over — the rule `resetComposingShortcuts` states:
    /// a stored default is indistinguishable from a value the user chose, and
    /// would pin this version's default onto an install a later version means
    /// to move.
    func testResetAppearanceSettings_leavesNothingStored() {
        userDefaults.set(CandidateLayout.horizontal.rawValue, forKey: SettingsStore.Keys.candidateLayout.name)

        makeStore().resetAppearanceSettings()

        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.candidateLayout.name))
    }

    /// The Custom colors sheet's reset: back to the native window, Custom's
    /// colors cleared, the pane's other rows kept.
    func testResetCandidateColors_clearsTheThemeAndColorsOnly() {
        let colorKeys = [
            SettingsStore.Keys.candidateTextColor.name, SettingsStore.Keys.candidateSelectedTextColor.name,
            SettingsStore.Keys.candidateBackgroundColor.name, SettingsStore.Keys.candidateSelectedBackgroundColor.name,
        ]
        userDefaults.set(CandidateColorTheme.custom.rawValue, forKey: SettingsStore.Keys.candidateColorTheme.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isCandidateBackgroundTranslucent.name)
        for key in colorKeys {
            userDefaults.set("#112233", forKey: key)
        }
        userDefaults.set(0, forKey: SettingsStore.Keys.candidateCornerRadius.name)

        makeStore().resetCandidateColors()

        for key in colorKeys + [
            SettingsStore.Keys.candidateColorTheme.name, SettingsStore.Keys.isCandidateBackgroundTranslucent.name,
        ] {
            XCTAssertNil(userDefaults.object(forKey: key), "\(key) removed, not written")
        }
        XCTAssertEqual(userDefaults.integer(forKey: SettingsStore.Keys.candidateCornerRadius.name), 0)
        XCTAssertNil(makeStore().candidateAppearance.colors)
        XCTAssertFalse(makeStore().candidateAppearance.isTranslucent)
    }

    /// The Manage Dictionaries pane's reset button, which owns the master sources and the
    /// accent subcollections alike: an accent left switched off would be a source
    /// the user had visibly restored still missing candidates.
    func testResetDictionarySources_putsEverySourceAndAccentBack() {
        let store = makeStore()
        userDefaults.set(false, forKey: SettingsStore.Keys.isKautianEnabled.name)
        userDefaults.set(false, forKey: SettingsStore.Keys.isKautianAccentTainanEnabled.name)
        userDefaults.set(true, forKey: SettingsStore.Keys.isDevEnabled.name)

        store.resetDictionarySources()

        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isKautianEnabled.name))
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isKautianAccentTainanEnabled.name))
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isDevEnabled.name))
    }

    /// A fresh install is the native window at the former Standard step:
    /// nothing about it changed when the one size knob became the Linux rows.
    @MainActor
    func testCandidateAppearance_withNothingStored_isTheNativeStandardWindow() {
        let store = makeStore()

        XCTAssertEqual(store.candidateAppearance, CandidateSizeChoice.standard.appearance)
        XCTAssertNil(store.candidateAppearance.padding)
        XCTAssertNil(store.candidateAppearance.cornerRadius)
        XCTAssertNil(store.candidateAppearance.highlightFill)
        XCTAssertNil(store.candidateAppearance.colors)
        XCTAssertEqual(store.candidateMetrics, CandidateMetrics(appearance: CandidateSizeChoice.standard.appearance))
    }

    /// The retired window-size knob is read by nothing: a stored value neither
    /// sizes the window nor stands in for a missing size.
    @MainActor
    func testCandidateAppearance_ignoresTheRetiredWindowSizeKey() {
        userDefaults.set("large", forKey: "candidateWindowSize")

        XCTAssertEqual(makeStore().candidateMetrics, CandidateMetrics(appearance: CandidateSizeChoice.standard.appearance))
    }

    /// Every number row's stored value is read back, and a hand edit past a
    /// row's ends is held to it, as desktop-core clamps one.
    func testCandidateAppearance_readsAndClampsTheNumberRows() {
        userDefaults.set(20, forKey: SettingsStore.Keys.primaryFontSize.name)
        userDefaults.set(99, forKey: SettingsStore.Keys.secondaryFontSize.name)
        userDefaults.set(-4, forKey: SettingsStore.Keys.candidatePadding.name)
        userDefaults.set(12, forKey: SettingsStore.Keys.candidateCornerRadius.name)
        userDefaults.set(150, forKey: SettingsStore.Keys.candidateHighlightFill.name)

        let appearance = makeStore().candidateAppearance

        XCTAssertEqual(appearance.primaryFontSize, 20)
        XCTAssertEqual(appearance.secondaryFontSize, 48)
        XCTAssertEqual(appearance.padding, 0)
        XCTAssertEqual(appearance.cornerRadius, 12)
        XCTAssertEqual(appearance.highlightFill, 100)
    }

    /// Which script leads a paired cell follows the swap, so each line is set
    /// in its own script's typeface.
    func testCandidateAppearance_followsTheSwap() {
        userDefaults.set(false, forKey: SettingsStore.Keys.isHanjiFirst.name)

        XCTAssertFalse(makeStore().candidateAppearance.hanjiLeads)
    }

    /// Default is the native window, colors and accent the system's; Custom
    /// paints the four color keys. An accent an earlier build stored reads
    /// as Default: the highlight follows the accent picked in System
    /// Settings (HIG, Color › App accent colors).
    func testCandidateColors_followTheTheme() {
        let store = makeStore()
        XCTAssertEqual(store.candidateColorTheme, .default)
        XCTAssertNil(store.candidateColors)

        userDefaults.set("orange", forKey: SettingsStore.Keys.candidateColorTheme.name)
        XCTAssertEqual(store.candidateColorTheme, .default)
        XCTAssertNil(store.candidateColors)

        userDefaults.set(CandidateColorTheme.custom.rawValue, forKey: SettingsStore.Keys.candidateColorTheme.name)
        userDefaults.set("#102030", forKey: SettingsStore.Keys.candidateBackgroundColor.name)
        XCTAssertEqual(
            store.candidateColors,
            CandidateColors(text: 0x1A1A1A, selectedText: 0xFFFFFF, background: 0x102030, selectedBackground: 0x1A5FB4),
        )
    }

    /// The pop-up's two items, in desktop-core's spellings.
    func testColorThemes_areDefaultAndCustom() {
        XCTAssertEqual(CandidateColorTheme.allCases.map(\.rawValue), ["default", "custom"])
    }

    /// A hand-edited color that is not six hex digits reads as that key's
    /// default, and a theme macOS does not offer — a Linux theme name among
    /// them — as Default.
    func testCandidateColors_withBadStoredValues_fallBackToTheDefaults() {
        userDefaults.set(CandidateColorTheme.custom.rawValue, forKey: SettingsStore.Keys.candidateColorTheme.name)
        userDefaults.set("teal", forKey: SettingsStore.Keys.candidateTextColor.name)
        XCTAssertEqual(makeStore().customCandidateColors, CandidateColors.customDefaults)

        for stored in ["neon", "sakura", "catppuccin"] {
            userDefaults.set(stored, forKey: SettingsStore.Keys.candidateColorTheme.name)
            XCTAssertEqual(makeStore().candidateColorTheme, .default, stored)
            XCTAssertNil(makeStore().candidateColors, stored)
        }
    }

    /// A theme paints opaque until the user keeps the material behind it.
    func testTranslucentBackground_isOffUntilSet() {
        let store = makeStore()
        XCTAssertFalse(store.candidateAppearance.isTranslucent)

        userDefaults.set(true, forKey: SettingsStore.Keys.isCandidateBackgroundTranslucent.name)
        XCTAssertTrue(store.candidateAppearance.isTranslucent)

        store.resetAppearanceSettings()
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isCandidateBackgroundTranslucent.name))
    }

    /// The romanization typeface is the Hanji one until one is picked: every
    /// install drew both scripts in one face before the two were split.
    @MainActor
    func testRomanFontSelection_withNothingStored_isTheHanjiTypeface() {
        userDefaults.set(CandidateFontChoice.genYoMin.rawValue, forKey: SettingsStore.Keys.fontType.name)
        let store = makeStore()

        XCTAssertNil(store.romanFontSelection)
        XCTAssertEqual(store.candidateMetrics.romanFontSelection, .builtIn(.genYoMin))
    }

    @MainActor
    func testRomanFontSelection_readsItsOwnFourKeys_andClearsBackToHanji() {
        let store = makeStore()

        store.setStoredRomanFontSelection(.builtIn(.iansui))
        XCTAssertEqual(store.romanFontSelection, .builtIn(.iansui))
        XCTAssertEqual(store.candidateMetrics.romanFontSelection, .builtIn(.iansui))
        XCTAssertEqual(store.candidateMetrics.fontSelection, .builtIn(.system))

        store.setStoredRomanFontSelection(nil)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.romanFontType.name))
        XCTAssertNil(store.romanFontSelection)
    }

    /// A fresh Mac renders in the system font (USER 2026-08-23) — the key
    /// spelling is iOS's, the default is not.
    @MainActor
    func testCandidateFont_withNothingStored_isTheSystemFont() {
        let store = makeStore()

        XCTAssertEqual(store.candidateFontSelection, .builtIn(.system))
        XCTAssertEqual(store.candidateMetrics.fontSelection, .builtIn(.system))
    }

    @MainActor
    func testCandidateFont_readsWhatTheFontPickerWrites() {
        userDefaults.set(
            CandidateFontChoice.openHuninn.rawValue,
            forKey: SettingsStore.Keys.fontType.name,
        )
        let store = makeStore()

        XCTAssertEqual(store.candidateFontSelection, .builtIn(.openHuninn))
        XCTAssertEqual(store.candidateMetrics.fontSelection, .builtIn(.openHuninn))
    }

    /// A face a later version drops — or an iOS value this build does not name
    /// — reads back as the system font rather than leaving the window with a
    /// typeface nothing can resolve.
    @MainActor
    func testCandidateFont_withAnUnknownStoredValue_fallsBackToTheSystemFont() {
        userDefaults.set("comicSans", forKey: SettingsStore.Keys.fontType.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .builtIn(.system))
    }

    /// `custom` is deliberately not a `CandidateFontChoice` raw value, so the
    /// roster's own unknown-value fallback answers for it: an install whose
    /// typeface file is gone renders in the system font.
    @MainActor
    func testStoredCustom_withNoSuchFile_readsAsTheSystemFont() {
        userDefaults.set(CandidateFontSelection.customRawValue, forKey: SettingsStore.Keys.fontType.name)
        userDefaults.set("gone.ttf", forKey: SettingsStore.Keys.customFontFile.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .builtIn(.system))
    }

    /// Reading must not rewrite: the file may be back — an external volume, a
    /// restore — before the user next opens the pane, and a preference silently
    /// replaced by the system font is a choice they never made.
    @MainActor
    func testStoredCustom_withNoSuchFile_leavesThePreferenceAlone() {
        userDefaults.set(CandidateFontSelection.customRawValue, forKey: SettingsStore.Keys.fontType.name)
        userDefaults.set("gone.ttf", forKey: SettingsStore.Keys.customFontFile.name)

        _ = makeStore().candidateFontSelection

        XCTAssertEqual(
            userDefaults.string(forKey: SettingsStore.Keys.fontType.name),
            CandidateFontSelection.customRawValue,
        )
        XCTAssertEqual(userDefaults.string(forKey: SettingsStore.Keys.customFontFile.name), "gone.ttf")
    }

    /// Two keys are two writes, so every combination of them has to resolve to
    /// something drawable — including the half-written one.
    @MainActor
    func testStoredCustom_withNoFileNameBesideIt_readsAsTheSystemFont() {
        userDefaults.set(CandidateFontSelection.customRawValue, forKey: SettingsStore.Keys.fontType.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .builtIn(.system))
    }

    /// An installed family resolves while the OS has it. Taken from the live
    /// list rather than assumed: no family is guaranteed on every Mac.
    @MainActor
    func testStoredInstalled_withAFamilyTheOSHas_readsAsInstalled() throws {
        let family = try TestFixtures.anyInstalledFamily()
        userDefaults.set(CandidateFontSelection.installedRawValue, forKey: SettingsStore.Keys.fontType.name)
        userDefaults.set(family, forKey: SettingsStore.Keys.installedFontFamily.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .installed(family: family))
    }

    @MainActor
    func testStoredInstalled_withAWeightTheFamilyHas_readsAsThatWeight() throws {
        let (family, faces) = try TestFixtures.anyFamilyWithWeights()
        let style = try XCTUnwrap(faces.last).style
        userDefaults.set(CandidateFontSelection.installedRawValue, forKey: SettingsStore.Keys.fontType.name)
        userDefaults.set(family, forKey: SettingsStore.Keys.installedFontFamily.name)
        userDefaults.set(style, forKey: SettingsStore.Keys.installedFontFace.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .installed(family: family, face: style))
    }

    /// A weight the family no longer has draws the family's default face — the
    /// family is there, so it is not the system font — and the preference
    /// stays, since a reinstall may bring the weight back.
    @MainActor
    func testStoredInstalled_withAWeightTheFamilyLacks_readsAsItsDefaultFace_andLeavesThePreferenceAlone() throws {
        let family = try TestFixtures.anyInstalledFamily()
        userDefaults.set(CandidateFontSelection.installedRawValue, forKey: SettingsStore.Keys.fontType.name)
        userDefaults.set(family, forKey: SettingsStore.Keys.installedFontFamily.name)
        userDefaults.set("No Such Style 4f9a", forKey: SettingsStore.Keys.installedFontFace.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .installed(family: family))
        XCTAssertEqual(
            userDefaults.string(forKey: SettingsStore.Keys.installedFontFace.name),
            "No Such Style 4f9a",
        )
    }

    /// `installed` is outside the roster like `custom`, so a family the OS no
    /// longer has falls to the system font the same way — and the preference
    /// stays, since a reinstall may bring the family back.
    @MainActor
    func testStoredInstalled_withNoSuchFamily_readsAsTheSystemFont_andLeavesThePreferenceAlone() {
        userDefaults.set(CandidateFontSelection.installedRawValue, forKey: SettingsStore.Keys.fontType.name)
        userDefaults.set("No Such Family 4f9a", forKey: SettingsStore.Keys.installedFontFamily.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .builtIn(.system))
        XCTAssertEqual(
            userDefaults.string(forKey: SettingsStore.Keys.fontType.name),
            CandidateFontSelection.installedRawValue,
        )
        XCTAssertEqual(
            userDefaults.string(forKey: SettingsStore.Keys.installedFontFamily.name),
            "No Such Family 4f9a",
        )
    }

    /// The half-written pair for the installed kind.
    @MainActor
    func testStoredInstalled_withNoFamilyBesideIt_readsAsTheSystemFont() {
        userDefaults.set(CandidateFontSelection.installedRawValue, forKey: SettingsStore.Keys.fontType.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .builtIn(.system))
    }

    /// A family left over from an installed selection does not make a built-in
    /// one installed — the same rule as a stale file name.
    @MainActor
    func testStoredBuiltIn_withAStaleFamilyBesideIt_readsAsTheBuiltIn() throws {
        let family = try TestFixtures.anyInstalledFamily()
        userDefaults.set(CandidateFontChoice.genYoMin.rawValue, forKey: SettingsStore.Keys.fontType.name)
        userDefaults.set(family, forKey: SettingsStore.Keys.installedFontFamily.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .builtIn(.genYoMin))
    }

    /// A file name left over from a custom selection does not make a built-in
    /// one custom.
    @MainActor
    func testStoredBuiltIn_withAStaleFileNameBesideIt_readsAsTheBuiltIn() {
        userDefaults.set(CandidateFontChoice.genYoMin.rawValue, forKey: SettingsStore.Keys.fontType.name)
        userDefaults.set("left-over.ttf", forKey: SettingsStore.Keys.customFontFile.name)

        XCTAssertEqual(makeStore().candidateFontSelection, .builtIn(.genYoMin))
    }

    // MARK: - Composing key bindings

    /// The rows desktop-core resolves from this suite (`KeyRules`), read back
    /// through the seam — so these cases hold the stored form and the
    /// snapshot the core reads it from to each other.
    private func shortcuts() throws -> ComposingShortcuts {
        try TestFixtures.composingShortcuts(in: makeStore())
    }

    private func row(_ name: String) throws -> ComposingShortcuts.Row {
        try TestFixtures.row(name, in: shortcuts())
    }

    func testComposingShortcuts_withNothingStored_areTheShippedContract() throws {
        let rows = try shortcuts().rows
        XCTAssertEqual(rows.count, 7)
        for row in rows {
            for field in row.fields {
                XCTAssertEqual(field.chord, field.shippedChord, field.settingsKey)
            }
        }
    }

    /// The pane empties the fields a recording takes a chord from — never the
    /// field being recorded, which is not its own conflict.
    func testTheFieldsHoldingAChord_leaveOutTheFieldBeingRecorded() throws {
        let rows = try shortcuts()
        let nextCandidate = try row("nextCandidate").first
        let tab = try XCTUnwrap(nextCandidate.chord)

        XCTAssertEqual(rows.fields(holding: tab).map(\.settingsKey), [nextCandidate.settingsKey])
        XCTAssertEqual(rows.fields(holding: tab, excluding: nextCandidate), [])
        XCTAssertEqual(
            try rows.fields(holding: tab, excluding: row("pageForward").first).map(\.settingsKey),
            [nextCandidate.settingsKey],
        )
    }

    /// Space ships on Confirm Key's second field (USER 2026-10-15); the three
    /// commit rows have two (USER 2026-10-16). A chord recorded there is read back and
    /// takes the key from the default that held it.
    func testASecondFieldChord_isReadBackAndTakesTheKeyFromADefault() throws {
        let store = makeStore()
        let space = try TestFixtures.chord(" ")
        XCTAssertEqual(try row("confirmHighlighted").fields[1].chord, space, "shipped")
        XCTAssertEqual(try row("commitAlternateScript").fields.count, 2)
        XCTAssertEqual(try row("pageForward").fields.count, 1)
        let tab = try TestFixtures.chord("\t")

        try store.setComposingChord(tab, for: row("confirmHighlighted").fields[1])

        XCTAssertEqual(try row("confirmHighlighted").fields[1].chord, tab)
        XCTAssertNil(try row("nextCandidate").first.chord)
        XCTAssertEqual(
            userDefaults.string(forKey: "composingShortcut.confirmHighlighted.second"),
            tab.rawValue,
        )
    }

    /// A chord stored on two fields — by hand, or by a build that never read
    /// the second field — shows on one; the other is still a holder a
    /// recording has to clear, or it would come back on the next read.
    func testTheFieldsHoldingAChord_includeOneTheResolverHid() throws {
        let chord = try TestFixtures.chordNoDefaultHolds()
        userDefaults.set(chord.rawValue, forKey: "composingShortcut.nextCandidate")
        userDefaults.set(chord.rawValue, forKey: "composingShortcut.confirmHighlighted.second")

        XCTAssertEqual(
            try shortcuts().fields(holding: chord).map(\.settingsKey),
            ["composingShortcut.nextCandidate", "composingShortcut.confirmHighlighted.second"],
        )
        XCTAssertNil(try row("nextCandidate").first.chord, "hidden behind the later field")
    }

    func testComposingChords_roundTripThroughTheSuite() throws {
        let store = makeStore()
        // A chord no default holds, so the resolver has no duplicate to drop
        // and the round trip is the only thing under test.
        let chord = try TestFixtures.chordNoDefaultHolds()

        try store.setComposingChord(chord, for: row("pageForward").first)

        XCTAssertEqual(try row("pageForward").first.chord, chord)
        XCTAssertEqual(
            userDefaults.string(forKey: "composingShortcut.pageForward"),
            chord.rawValue,
            "the stored form is what a later build has to keep reading",
        )
    }

    /// An action on a bare key — the backtick Hanji/romanization swap once shipped on — must
    /// survive a relaunch, stored in the same raw form every modifier chord
    /// uses.
    func testABarePunctuationChord_roundTripsThroughTheSuite() throws {
        let store = makeStore()
        let bareBacktick = try TestFixtures.chord("`")

        try store.setComposingChord(bareBacktick, for: row("pageBackward").first)

        XCTAssertEqual(try row("pageBackward").first.chord, bareBacktick)
        XCTAssertEqual(
            userDefaults.string(forKey: "composingShortcut.pageBackward"),
            "|0060",
        )
    }

    /// Clearing a row is a stored empty string, not an absent key: an absent
    /// key means "never touched" and reads as the action's default, so the two
    /// cannot be collapsed without undoing the user's clearing on next launch.
    func testClearedComposingChord_staysClearedAcrossReads() throws {
        let store = makeStore()

        try store.setComposingChord(nil, for: row("pageForward").first)

        XCTAssertNil(try row("pageForward").first.chord)
        XCTAssertEqual(
            userDefaults.string(forKey: "composingShortcut.pageForward"),
            "",
        )
    }

    /// A stored chord the build cannot parse reads as an empty row rather than
    /// as the default: restoring the default would undo a deliberate clearing,
    /// and anything that must stay reachable is put back by the resolver.
    func testComposingChords_withAnUnparsableStoredValue_readAsCleared() throws {
        userDefaults.set("nonsense", forKey: "composingShortcut.pageForward")

        XCTAssertNil(try row("pageForward").first.chord)
    }

    /// The General pane writes the scheme's raw value; the store reads it, and
    /// the slot keys follow.
    func testToneInputScheme_readsWhatTheGeneralPaneWrites() {
        userDefaults.set("telex", forKey: SettingsStore.Keys.toneInputScheme.name)

        let store = makeStore()
        XCTAssertEqual(store.toneInputScheme, .telex)
        XCTAssertEqual(store.toneInputScheme.slotKeySet, .digits)
    }

    func testToneInputScheme_withAnUnknownStoredValue_fallsBackToStandard() {
        userDefaults.set("nonsense", forKey: SettingsStore.Keys.toneInputScheme.name)

        let store = makeStore()
        XCTAssertEqual(store.toneInputScheme, .standard)
        XCTAssertEqual(store.toneInputScheme.slotKeySet, .bareKeys)
    }

    /// S33: the window ships ON, and the General pane's toggle reaches the
    /// controller's fetch gate. The core's classifier reads the same key from
    /// the request's snapshot (`DesktopCoreRuntimeTests`).
    func testCandidateWindow_shipsOn_andReadsWhatTheGeneralPaneWrites() {
        XCTAssertTrue(makeStore().isCandidateWindowEnabled)

        userDefaults.set(false, forKey: SettingsStore.Keys.isCandidateWindowEnabled.name)

        XCTAssertFalse(makeStore().isCandidateWindowEnabled)
    }

    /// The rule the swap shortcut reads live on the enum — pinned once.
    func testCandidateDisplayMode_rules_perMode() {
        XCTAssertEqual(CandidateDisplayMode.allCases.filter(\.allowsSwapToggle), [.sideBySide, .combined])
        XCTAssertEqual(CandidateDisplayMode.allCases.filter { !$0.showsHanji }, [.romanOnly])
    }

    @MainActor
    func testLearningPause_modesBoundariesOverflowResetAndCaptions() {
        let store = makeStore()
        let start: Int64 = 1_700_000_000_000
        let until = start + SettingsStore.learningPauseDurationMs

        XCTAssertFalse(store.isLearningPaused(at: start))
        XCTAssertEqual(store.learningPauseMode(at: start), .off)
        XCTAssertNil(store.learningPauseRemainingMinutes(at: start))

        // Timed 30-minute mode.
        store.setLearningPauseMode(.thirtyMinutes, at: start)
        XCTAssertFalse(store.isLearningManuallyPaused)
        XCTAssertEqual(store.learningPausedUntilMs, until)
        XCTAssertTrue(store.isLearningPaused(at: start))
        XCTAssertEqual(store.learningPauseMode(at: start), .thirtyMinutes)
        XCTAssertEqual(store.learningPauseRemainingMinutes(at: start), 30)
        XCTAssertEqual(store.learningPauseRemainingMinutes(at: until - 60001), 2)
        XCTAssertEqual(store.learningPauseRemainingMinutes(at: until - 60000), 1)
        XCTAssertEqual(store.learningPauseRemainingMinutes(at: until - 1), 1)
        XCTAssertFalse(store.isLearningPaused(at: until))
        XCTAssertEqual(store.learningPauseMode(at: until), .off)
        XCTAssertNil(store.learningPauseRemainingMinutes(at: until))

        // Deadlines farther ahead than the pause duration (clock stepped backward) expire.
        XCTAssertFalse(store.isLearningPaused(at: start - 1))
        XCTAssertEqual(store.learningPauseMode(at: start - 1), .off)
        XCTAssertNil(store.learningPauseRemainingMinutes(at: start - 1))
        XCTAssertFalse(store.isLearningPaused(at: start - 86_400_000))
        XCTAssertNil(store.learningPauseRemainingMinutes(at: start - 86_400_000))

        // Resetting General settings leaves the timed deadline alone.
        store.resetGeneralSettings()
        XCTAssertEqual(store.learningPausedUntilMs, until)

        // Switching to manual indefinite pause clears the deadline and stays paused regardless of clock.
        store.setLearningPauseMode(.untilTurnedOff, at: start + 1000)
        XCTAssertTrue(store.isLearningManuallyPaused)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.learningPausedUntilMs.name))
        XCTAssertEqual(store.learningPauseMode(at: start + 1000), .untilTurnedOff)
        XCTAssertTrue(store.isLearningPaused(at: start + SettingsStore.learningPauseDurationMs * 100))
        XCTAssertTrue(store.isLearningPaused(at: Int64.max))
        XCTAssertNil(store.learningPauseRemainingMinutes(at: start + 1000))

        // Resetting General settings leaves manual pause alone too.
        store.resetGeneralSettings()
        XCTAssertTrue(store.isLearningManuallyPaused)

        // Switching from manual to timed clears the manual flag and starts a fresh 30-min timer.
        store.setLearningPauseMode(.thirtyMinutes, at: start + 5000)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isLearningPaused.name))
        XCTAssertEqual(store.learningPausedUntilMs, start + 5000 + SettingsStore.learningPauseDurationMs)
        XCTAssertEqual(store.learningPauseMode(at: start + 5000), .thirtyMinutes)

        // Switching back to Off clears both keys.
        store.setLearningPauseMode(.untilTurnedOff, at: start + 6000)
        store.setLearningPauseMode(.off, at: start + 7000)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.isLearningPaused.name))
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.learningPausedUntilMs.name))
        XCTAssertEqual(store.learningPauseMode(at: start + 7000), .off)
        XCTAssertFalse(store.isLearningPaused(at: start + 7000))

        // Extreme timestamps saturate without trapping and reject overflowed deltas.
        store.pauseLearning(at: Int64.max - 10)
        XCTAssertEqual(store.learningPausedUntilMs, Int64.max)
        XCTAssertEqual(store.learningPauseRemainingMinutes(at: Int64.max - 10), 1)
        XCTAssertFalse(store.isLearningPaused(at: Int64.min))
        XCTAssertNil(store.learningPauseRemainingMinutes(at: Int64.min))

        // Captions follow display language for all three states.
        let hanji = TestFixtures.makeDisplayLanguageStore(.hanji, userDefaults: userDefaults)
        XCTAssertEqual(
            DeveloperOptionsView.pauseCaption(mode: .off, remainingMinutes: nil, in: hanji),
            "詞頻、詞句佮詞關聯紀錄正常運作中。",
        )
        XCTAssertEqual(
            DeveloperOptionsView.pauseCaption(mode: .thirtyMinutes, remainingMinutes: 24, in: hanji),
            "暫停記錄學習資料，賰 24 分鐘自動恢復。",
        )
        XCTAssertEqual(
            DeveloperOptionsView.pauseCaption(mode: .untilTurnedOff, remainingMinutes: nil, in: hanji),
            "暫停記錄學習資料，直到手動改轉去關掉。",
        )

        let english = TestFixtures.makeDisplayLanguageStore(.english, userDefaults: userDefaults)
        XCTAssertEqual(
            DeveloperOptionsView.pauseCaption(mode: .off, remainingMinutes: nil, in: english),
            "Adaptive learning is active.",
        )
        XCTAssertEqual(
            DeveloperOptionsView.pauseCaption(mode: .thirtyMinutes, remainingMinutes: 24, in: english),
            "Paused — resumes automatically in 24 min.",
        )
        XCTAssertEqual(
            DeveloperOptionsView.pauseCaption(mode: .untilTurnedOff, remainingMinutes: nil, in: english),
            "Paused until you switch back to Off.",
        )
    }

    @MainActor
    func testDeveloperOptionsTimelineDates_hitEveryMinuteBoundaryAndStopAtExpiry() {
        let baseMs: Int64 = 1_700_000_000_000

        // Inactive, expired, and beyond-bound deadlines schedule no refresh dates.
        XCTAssertTrue(DeveloperOptionsView.timelineDates(pausedUntilMs: 0, nowMs: baseMs).isEmpty)
        XCTAssertTrue(DeveloperOptionsView.timelineDates(pausedUntilMs: baseMs, nowMs: baseMs).isEmpty)
        XCTAssertTrue(
            DeveloperOptionsView.timelineDates(
                pausedUntilMs: baseMs + SettingsStore.learningPauseDurationMs + 1,
                nowMs: baseMs,
            ).isEmpty,
        )

        // Fresh 30-minute pause (including odd-millisecond deadlines):
        // [now, 29...1, expiry (nil), .distantFuture].
        for offset: Int64 in [0, 1, 7] {
            let nowMs = baseMs + offset
            let untilMs = nowMs + SettingsStore.learningPauseDurationMs
            let dates = DeveloperOptionsView.timelineDates(pausedUntilMs: untilMs, nowMs: nowMs)
            XCTAssertEqual(dates.count, 32)
            XCTAssertEqual(dates.last, .distantFuture)
            XCTAssertTrue(zip(dates, dates.dropFirst()).allSatisfy { $0 < $1 })
            let tickMs = dates.dropLast().map(DeveloperOptionsView.unixMillis)
            XCTAssertEqual(tickMs.first, nowMs)
            let remaining = tickMs.map { SettingsStore.learningPauseRemainingMinutes(pausedUntilMs: untilMs, at: $0) }
            XCTAssertEqual(remaining, Array((1 ... 30).reversed()).map(Optional.some) + [nil])
        }

        // Mid-pause schedules initial render plus only the remaining transitions up to expiry + sentinel.
        let twoMinLeft = DeveloperOptionsView.timelineDates(
            pausedUntilMs: baseMs + 60001,
            nowMs: baseMs,
        )
        XCTAssertEqual(twoMinLeft.last, .distantFuture)
        XCTAssertEqual(
            twoMinLeft.dropLast().map {
                SettingsStore.learningPauseRemainingMinutes(pausedUntilMs: baseMs + 60001, at: DeveloperOptionsView.unixMillis($0))
            },
            [2, 1, nil],
        )

        let oneMsLeft = DeveloperOptionsView.timelineDates(
            pausedUntilMs: baseMs + 1,
            nowMs: baseMs,
        )
        XCTAssertEqual(oneMsLeft.last, .distantFuture)
        XCTAssertEqual(
            oneMsLeft.dropLast().map {
                SettingsStore.learningPauseRemainingMinutes(pausedUntilMs: baseMs + 1, at: DeveloperOptionsView.unixMillis($0))
            },
            [1, nil],
        )
    }

    @MainActor
    func testDeveloperOptionsTimelineView_rendersInitialMinutesAndFlipsToOffAtExpiry() {
        final class TransitionRecorder {
            var minutes: [Int?] = []
            func record(_ value: Int?) {
                if minutes.isEmpty || minutes.last != value {
                    minutes.append(value)
                }
            }
        }

        struct ProbeView: View {
            let dates: [Date]
            let untilMs: Int64
            let recorder: TransitionRecorder

            var body: some View {
                TimelineView(.explicit(dates)) { context in
                    let remaining = SettingsStore.learningPauseRemainingMinutes(
                        pausedUntilMs: untilMs,
                        at: DeveloperOptionsView.unixMillis(context.date),
                    )
                    let _ = recorder.record(remaining)
                    Text(remaining.map(String.init) ?? "off")
                }
            }
        }

        let nowMs = DeveloperOptionsView.unixMillis(Date())
        let untilMs = nowMs + 300
        let dates = DeveloperOptionsView.timelineDates(pausedUntilMs: untilMs, nowMs: nowMs)
        let recorder = TransitionRecorder()

        let window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 200, height: 100),
            styleMask: [.titled],
            backing: .buffered,
            defer: false,
        )
        window.contentView = NSHostingView(rootView: ProbeView(dates: dates, untilMs: untilMs, recorder: recorder))
        window.orderFrontRegardless()
        defer { window.orderOut(nil) }

        let deadline = Date().addingTimeInterval(2.0)
        while recorder.minutes != [1, nil], Date() < deadline {
            RunLoop.main.run(until: Date().addingTimeInterval(0.05))
        }
        RunLoop.main.run(until: Date().addingTimeInterval(0.2))
        XCTAssertEqual(recorder.minutes, [1, nil])
    }
}
