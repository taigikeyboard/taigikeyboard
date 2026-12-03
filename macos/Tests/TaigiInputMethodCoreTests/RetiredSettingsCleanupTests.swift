// The upgrade path for settings retired after a release: their stored state is removed.

@testable import TaigiInputMethodCore
import XCTest

/// An install upgraded across a retirement must behave like a fresh one: the
/// retired keys a released build wrote are cleared, and the live settings
/// beside them survive the sweep.
@MainActor
final class RetiredSettingsCleanupTests: XCTestCase {
    private var suiteName = ""
    private var userDefaults = UserDefaults.standard

    override func setUp() async throws {
        try await super.setUp()
        suiteName = "RetiredSettingsCleanupTests.\(UUID().uuidString)"
        userDefaults = try XCTUnwrap(UserDefaults(suiteName: suiteName))
    }

    override func tearDown() async throws {
        userDefaults.removePersistentDomain(forName: suiteName)
        try await super.tearDown()
    }

    func testStoredTrueValuesOfRetiredToggles_areRemoved() {
        userDefaults.set(true, forKey: "frequencyRecordingEnabled")

        RetiredSettingsCleanup.run(userDefaults: userDefaults)

        XCTAssertNil(userDefaults.object(forKey: "frequencyRecordingEnabled"))
    }

    /// Annotate in Brackets came back under its retired name, so the sweep must
    /// leave what the General pane row writes.
    func testAnnotateInBrackets_survivesTheSweep() {
        userDefaults.set(true, forKey: SettingsStore.Keys.isOutputBothScripts.name)

        RetiredSettingsCleanup.run(userDefaults: userDefaults)

        XCTAssertEqual(
            userDefaults.object(forKey: SettingsStore.Keys.isOutputBothScripts.name) as? Bool,
            true,
        )
    }

    /// No Hyphens left a stored `true` behind: it becomes Syllable Separator
    /// `none`, a picker choice already stored wins, and the switch goes either way.
    func testAStoredNoHyphensSwitch_carriesOverAsNone() {
        let separatorName = SettingsStore.Keys.syllableSeparator.name
        let retiredName = RetiredSettingsCleanup.retiredHyphenlessRomanName

        userDefaults.set(true, forKey: retiredName)
        RetiredSettingsCleanup.run(userDefaults: userDefaults)
        XCTAssertEqual(userDefaults.string(forKey: separatorName), "none")
        XCTAssertNil(userDefaults.object(forKey: retiredName))

        userDefaults.removeObject(forKey: separatorName)
        userDefaults.set(false, forKey: retiredName)
        RetiredSettingsCleanup.run(userDefaults: userDefaults)
        XCTAssertNil(userDefaults.object(forKey: separatorName), "off carries nothing over")
        XCTAssertNil(userDefaults.object(forKey: retiredName))

        userDefaults.set("space", forKey: separatorName)
        userDefaults.set(true, forKey: retiredName)
        RetiredSettingsCleanup.run(userDefaults: userDefaults)
        XCTAssertEqual(userDefaults.string(forKey: separatorName), "space", "a stored choice wins")
        XCTAssertNil(userDefaults.object(forKey: retiredName))
    }

    /// A tombstone for Show Typed Text First is what left its earlier pane row dead —
    /// the sweep cleared what the row wrote, every launch (`behavioral-invariants.md`
    /// §34 desktop notes). The row is back, so the sweep must leave the key alone.
    func testTheLiteralRomanCandidateSetting_survivesTheSweep() {
        userDefaults.set(true, forKey: SettingsStore.Keys.isLiteralRomanCandidateEnabled.name)

        RetiredSettingsCleanup.run(userDefaults: userDefaults)

        XCTAssertEqual(
            userDefaults.object(forKey: SettingsStore.Keys.isLiteralRomanCandidateEnabled.name) as? Bool,
            true,
            "the sweep must not take a setting the 一般 pane still writes",
        )
    }

    /// Candidate Selection Keys, retired 2026-09-08: the slot key set follows the tone scheme
    /// now, and none of the values this key could hold (`shift`, `control`,
    /// `option`) has a set left to migrate to.
    func testTheCandidateSlotModifier_isRemoved() {
        userDefaults.set("option", forKey: "candidateSlotModifier")

        RetiredSettingsCleanup.run(userDefaults: userDefaults)

        XCTAssertNil(userDefaults.object(forKey: "candidateSlotModifier"))
        XCTAssertEqual(
            SettingsStore(userDefaults: userDefaults).toneInputScheme.slotKeySet,
            .bareKeys,
        )
    }

    /// The light / dark choice, retired 2026-12-03: every window follows the
    /// system's appearance (HIG, Dark Mode), so a stored Light or Dark goes.
    func testTheAppearanceMode_isRemoved() {
        userDefaults.set("dark", forKey: "candidateAppearanceMode")

        RetiredSettingsCleanup.run(userDefaults: userDefaults)

        XCTAssertNil(userDefaults.object(forKey: "candidateAppearanceMode"))
    }

    /// The setting that replaced it must NOT be swept up with its neighbours.
    func testTheToneInputScheme_survivesTheSweep() {
        userDefaults.set(ToneInputScheme.telex.rawValue, forKey: SettingsStore.Keys.toneInputScheme.name)

        RetiredSettingsCleanup.run(userDefaults: userDefaults)

        XCTAssertEqual(
            SettingsStore(userDefaults: userDefaults).toneInputScheme,
            .telex,
        )
    }

    /// The learning toggles went with the Frequency Records / Association Records panes.
    /// Neither key is read any more (recording is unconditional), so a stored
    /// `false` is simply swept.
    func testStoredFalseOnTheRetiredRecordingToggles_isRemoved() {
        userDefaults.set(false, forKey: "frequencyRecordingEnabled")
        userDefaults.set(false, forKey: "associationRecordingEnabled")

        RetiredSettingsCleanup.run(userDefaults: userDefaults)

        XCTAssertNil(userDefaults.object(forKey: "frequencyRecordingEnabled"))
        XCTAssertNil(userDefaults.object(forKey: "associationRecordingEnabled"))
    }

    func testSelectionOnASurvivingPane_isKept() {
        userDefaults.set("appearance", forKey: SettingsStore.Keys.selectedSettingsPane.name)

        RetiredSettingsCleanup.run(userDefaults: userDefaults)

        XCTAssertEqual(
            userDefaults.string(forKey: SettingsStore.Keys.selectedSettingsPane.name),
            "appearance",
        )
    }

    // MARK: - Candidate Window Size → the Linux rows

    /// Every step an older build stored carries over to the two sizes that
    /// draw the same window — the metrics compare equal, so the panels, the
    /// cells and the packing are exactly what the step drew — and the retired
    /// key goes.
    func testAStoredCandidateSize_carriesOverToTheSameWindow() {
        let retiredName = RetiredSettingsCleanup.retiredCandidateSizeName
        for step in CandidateSizeChoice.allCases {
            userDefaults.removePersistentDomain(forName: suiteName)
            userDefaults.set(step.rawValue, forKey: retiredName)

            RetiredSettingsCleanup.run(userDefaults: userDefaults)

            let store = SettingsStore(userDefaults: userDefaults)
            XCTAssertEqual(store.candidateMetrics, CandidateMetrics(appearance: step.appearance), "\(step)")
            XCTAssertNil(userDefaults.object(forKey: retiredName), "\(step)")
            XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.candidatePadding.name), "the air keeps following the text")
        }
    }

    /// The stored sizes, pinned: the candidate at the step's size, the second
    /// script at 14/16 of it — the ladder's annotation scale.
    func testAStoredCandidateSize_writesTheStepsTwoSizes() {
        let expected: [(String, Int, Int)] = [
            ("13", 13, 11), ("15", 15, 13), ("17", 17, 15), ("20", 20, 18), ("23", 23, 20),
            // The two-knob ladder's spellings read as their nearest step.
            ("small", 15, 13), ("medium", 20, 18), ("large", 23, 20),
        ]
        for (stored, primary, secondary) in expected {
            userDefaults.removePersistentDomain(forName: suiteName)
            userDefaults.set(stored, forKey: RetiredSettingsCleanup.retiredCandidateSizeName)

            RetiredSettingsCleanup.run(userDefaults: userDefaults)

            XCTAssertEqual(userDefaults.integer(forKey: SettingsStore.Keys.primaryFontSize.name), primary, stored)
            XCTAssertEqual(userDefaults.integer(forKey: SettingsStore.Keys.secondaryFontSize.name), secondary, stored)
        }
    }

    /// A size already chosen in the new rows wins; an unknown spelling — which
    /// drew the default — carries nothing, and the default is the same window.
    func testACandidateSizeCarryOver_neverOverwritesAndDropsUnknownSpellings() {
        let retiredName = RetiredSettingsCleanup.retiredCandidateSizeName
        let primaryName = SettingsStore.Keys.primaryFontSize.name

        userDefaults.set("23", forKey: retiredName)
        userDefaults.set(30, forKey: primaryName)
        RetiredSettingsCleanup.run(userDefaults: userDefaults)
        XCTAssertEqual(userDefaults.integer(forKey: primaryName), 30)
        XCTAssertNil(userDefaults.object(forKey: SettingsStore.Keys.secondaryFontSize.name))
        XCTAssertNil(userDefaults.object(forKey: retiredName))

        userDefaults.removePersistentDomain(forName: suiteName)
        userDefaults.set("gigantic", forKey: retiredName)
        RetiredSettingsCleanup.run(userDefaults: userDefaults)
        XCTAssertNil(userDefaults.object(forKey: primaryName))
        XCTAssertNil(userDefaults.object(forKey: retiredName))
        XCTAssertEqual(
            SettingsStore(userDefaults: userDefaults).candidateMetrics,
            CandidateMetrics(appearance: CandidateSizeChoice.standard.appearance),
        )
    }
}
