// Launch-time removal of persisted state for settings retired from the macOS UI.

import Foundation

/// Clears what older builds persisted for settings this build no longer
/// exposes, so an upgraded install behaves like a fresh one. Idempotent, and
/// run every launch rather than behind a version flag: removing an absent key
/// is free, and re-clearing also catches a manual `defaults write` that would
/// otherwise resurrect hidden state.
///
/// Nothing reads a retired key any more, so every sweep here is hygiene: it
/// keeps the defaults domain honest and stops a later setting that reused a
/// name from inheriting a value nobody chose for it.
///
/// A tombstone belongs here only for a name a released macOS build (the first
/// was `macos-v3.6.5`) actually wrote. A setting retired before it ever
/// shipped left nothing on a user's Mac to clear.
@MainActor
enum RetiredSettingsCleanup {
    /// Retired raw defaults names, grouped by the round that retired them.
    ///
    /// Hygiene, not a behaviour fix: nothing reads any of them any more, so a
    /// stored value already changes nothing. They are cleared to keep the
    /// domain honest, and because a later setting reusing one of these names
    /// would inherit a value nobody chose for it. None are migrated — each
    /// described a choice this build no longer offers.
    private static let retiredDefaultsNames = [
        // Candidate Selection Keys, retired 2026-09-08: the slot key set is derived from
        // `toneInputScheme` now, and the ⇧ / ⌃ / ⌥ digit sets this key could
        // name no longer exist to migrate to.
        "candidateSlotModifier",
        // Association Records, retired 2026-09-25 when the engine dropped
        // `AppConfig.is_association_recording_enabled`: association recording
        // is always on, so a stored value (a `false` left by an older build or
        // a hand edit) is inert now.
        "associationRecordingEnabled",
        // Frequency Records, retired 2026-09-30: the toggle shipped in v3.6.5,
        // and the engine counts every pick.
        // (Annotate in Brackets, retired the same day, returned 2026-11-21 under
        // its old name `outputBothScripts`, so it is no longer swept.)
        "frequencyRecordingEnabled",
        // The light / dark choice, retired 2026-12-03: every window follows the
        // system's appearance, as HIG asks ("Avoid offering an app-specific
        // appearance setting", Dark Mode).
        "candidateAppearanceMode",
    ]

    /// The No Hyphens switch, retired 2026-10-06 when the Syllable Separator
    /// picker replaced it (`behavioral-invariants.md` §49). Unlike the names
    /// above it described a choice this build still offers, so a stored `true`
    /// carries over as `none` first — unless the picker already holds a choice.
    /// desktop-core twin: `SettingsDocument::from_json`.
    static let retiredHyphenlessRomanName = "hyphenlessRomanEnabled"

    /// The one size knob, retired 2026-11-30 when the Appearance pane took
    /// the Linux rows (two text sizes, padding, corners, highlight, colors).
    /// It described a window this build can still draw, so a stored step
    /// carries over first as the two sizes that draw it exactly — the
    /// padding, left unset, follows the primary size the way the step's did
    /// (`CandidateSizeChoice.appearance`) — unless either size already holds
    /// a choice. An unknown spelling carries nothing and is removed.
    static let retiredCandidateSizeName = "candidateTextSize"

    static func run(userDefaults: UserDefaults = .standard) {
        carryOverHyphenlessRoman(userDefaults: userDefaults)
        carryOverNasalMarkerUppercase(userDefaults: userDefaults)
        carryOverCandidateSize(userDefaults: userDefaults)
        for name in retiredDefaultsNames {
            userDefaults.removeObject(forKey: name)
        }
    }

    private static func carryOverNasalMarkerUppercase(userDefaults: UserDefaults) {
        let legacyName = SettingsStore.Keys.isNasalMarkerUppercaseEnabled.name
        guard let stored = userDefaults.object(forKey: legacyName) else { return }
        let modeName = SettingsStore.Keys.nasalMarkerCaseMode.name
        if stored as? Bool == false, userDefaults.object(forKey: modeName) == nil {
            userDefaults.set(NasalMarkerCaseMode.small.rawValue, forKey: modeName)
        }
        userDefaults.removeObject(forKey: legacyName)
    }

    private static func carryOverHyphenlessRoman(userDefaults: UserDefaults) {
        guard let stored = userDefaults.object(forKey: retiredHyphenlessRomanName) else { return }
        let separatorName = SettingsStore.Keys.syllableSeparator.name
        if stored as? Bool == true, userDefaults.object(forKey: separatorName) == nil {
            userDefaults.set(SyllableSeparator.noSeparator.rawValue, forKey: separatorName)
        }
        userDefaults.removeObject(forKey: retiredHyphenlessRomanName)
    }

    private static func carryOverCandidateSize(userDefaults: UserDefaults) {
        guard let stored = userDefaults.object(forKey: retiredCandidateSizeName) else { return }
        let primaryName = SettingsStore.Keys.primaryFontSize.name
        let secondaryName = SettingsStore.Keys.secondaryFontSize.name
        if let step = (stored as? String).flatMap(CandidateSizeChoice.init(rawValue:)),
           userDefaults.object(forKey: primaryName) == nil,
           userDefaults.object(forKey: secondaryName) == nil
        {
            let appearance = step.appearance
            userDefaults.set(Int(appearance.primaryFontSize), forKey: primaryName)
            userDefaults.set(Int(appearance.secondaryFontSize), forKey: secondaryName)
        }
        userDefaults.removeObject(forKey: retiredCandidateSizeName)
    }
}
