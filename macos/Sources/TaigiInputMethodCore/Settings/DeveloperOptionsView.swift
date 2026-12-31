// The Developer Options pane: adaptive-learning pause controls (Off / 30 min / manual).

import SwiftUI

/// Developer-oriented controls placed at the bottom of the Settings sidebar (#1357).
///
/// Bound with `@AppStorage` so the form updates live if the defaults domain is
/// edited externally; while a timed pause is active, `TimelineView` refreshes
/// at each minute boundary and stops at exact expiry.
struct DeveloperOptionsView: View {
    @Environment(DisplayLanguageStore.self) private var language

    private let userDefaults: UserDefaults

    @AppStorage private var isLearningManuallyPaused: Bool

    // SwiftUI `@AppStorage` has no `Int64` overload, so keep an `Int` observer
    // to redraw on external `UserDefaults` changes while reading the validated
    // `Int64` value through `SettingsStore.learningPausedUntilMs`.
    @AppStorage private var learningPausedUntilObserver: Int

    init(userDefaults: UserDefaults = .standard) {
        self.userDefaults = userDefaults
        _isLearningManuallyPaused = AppStorage(
            wrappedValue: SettingsStore.Keys.isLearningPaused.defaultValue,
            SettingsStore.Keys.isLearningPaused.name,
            store: userDefaults,
        )
        _learningPausedUntilObserver = AppStorage(
            wrappedValue: 0,
            SettingsStore.Keys.learningPausedUntilMs.name,
            store: userDefaults,
        )
    }

    var body: some View {
        let _ = learningPausedUntilObserver
        let learningPausedUntilMs = SettingsStore(userDefaults: userDefaults).learningPausedUntilMs
        let nowMs = Self.unixMillis(Date())
        let scheduleDates = isLearningManuallyPaused
            ? []
            : Self.timelineDates(pausedUntilMs: learningPausedUntilMs, nowMs: nowMs)
        Form {
            Section {
                if !scheduleDates.isEmpty {
                    TimelineView(.explicit(scheduleDates)) { context in
                        pauseLearningRow(
                            pausedUntilMs: learningPausedUntilMs,
                            at: Self.unixMillis(context.date),
                        )
                    }
                } else {
                    pauseLearningRow(
                        pausedUntilMs: learningPausedUntilMs,
                        at: nowMs,
                    )
                }
            }
        }
        .formStyle(.grouped)
    }

    private func pauseLearningRow(pausedUntilMs: Int64, at nowMs: Int64) -> some View {
        let mode = SettingsStore.learningPauseMode(
            manuallyPaused: isLearningManuallyPaused,
            pausedUntilMs: pausedUntilMs,
            at: nowMs,
        )
        let remainingMinutes = SettingsStore.learningPauseRemainingMinutes(
            pausedUntilMs: pausedUntilMs,
            at: nowMs,
        )
        let selection = Binding<LearningPauseMode>(
            get: { mode },
            set: { newMode in
                SettingsStore(userDefaults: userDefaults).setLearningPauseMode(newMode, at: Self.unixMillis(Date()))
            },
        )
        // Apple HIG, Pop-up buttons
        // (https://developer.apple.com/design/human-interface-guidelines/pop-up-buttons):
        // "Use a pop-up button to present a flat list of mutually exclusive
        // options or states." · "Provide a useful default selection."
        return Picker(selection: selection) {
            Text(language.string(.desktopLearningPauseOff)).tag(LearningPauseMode.off)
            Text(
                language.resolver.desktopLearningPauseForMinutes(
                    minutes: SettingsStore.learningPauseDurationMinutes,
                ),
            ).tag(LearningPauseMode.thirtyMinutes)
            Text(language.string(.desktopLearningPauseUntilTurnedOff)).tag(LearningPauseMode.untilTurnedOff)
        } label: {
            Text(language.string(.desktopLearningPauseTitle))
            Text(Self.pauseCaption(mode: mode, remainingMinutes: remainingMinutes, in: language))
        }
    }

    /// Dates for an active timed pause: `[now, minute decrements..., expiry, .distantFuture]`.
    ///
    /// `TimelineView(.explicit(_:))` requires both bookends:
    /// - Including `nowMs` first prevents SwiftUI from rendering `dates.first`
    ///   (one minute early, or `Off` when `< 1 min` remains) on initial draw.
    /// - Appending `.distantFuture` ensures the final expiry entry fires before
    ///   updates stop, because SwiftUI treats the sequence as interval boundaries
    ///   and drops the last element.
    ///
    /// Each millisecond uses the `+0.5 ms` midpoint so IEEE-754 `Date`
    /// round-tripping through `unixMillis` returns the exact integer millisecond.
    /// Empty when inactive, expired, or past the 30-minute bound.
    static func timelineDates(pausedUntilMs: Int64, nowMs: Int64) -> [Date] {
        guard let currentMinutes = SettingsStore.learningPauseRemainingMinutes(
            pausedUntilMs: pausedUntilMs,
            at: nowMs,
        ) else {
            return []
        }
        let initial = date(forUnixMillis: nowMs)
        let transitions = (0 ..< currentMinutes).reversed().map { remainingAfterTick in
            date(forUnixMillis: pausedUntilMs - Int64(remainingAfterTick) * 60000)
        }
        return [initial] + transitions + [.distantFuture]
    }

    private static func date(forUnixMillis millis: Int64) -> Date {
        Date(timeIntervalSince1970: (Double(millis) + 0.5) / 1000)
    }

    /// Status caption beneath the Pause Learning picker title.
    @MainActor
    static func pauseCaption(
        mode: LearningPauseMode,
        remainingMinutes: Int?,
        in language: DisplayLanguageStore,
    ) -> String {
        switch mode {
        case .off:
            language.string(.desktopLearningPauseActiveInfo)
        case .thirtyMinutes:
            language.resolver.desktopLearningPauseTimedInfo(
                minutes: remainingMinutes ?? SettingsStore.learningPauseDurationMinutes,
            )
        case .untilTurnedOff:
            language.string(.desktopLearningPauseManualInfo)
        }
    }

    static func unixMillis(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded(.towardZero))
    }
}
