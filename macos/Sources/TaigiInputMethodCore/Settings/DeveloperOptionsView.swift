// The Developer Options pane: adaptive-learning pause controls (Off / 30 min / manual).

import SwiftUI

/// Developer-oriented controls placed at the bottom of the Settings sidebar (#1357).
///
/// Bound with `@AppStorage` so the form updates live if the defaults domain is
/// edited externally; while a timed pause is active, `TimelineView` refreshes
/// the remaining-minute caption and flips the picker back to Off on expiry.
struct DeveloperOptionsView: View {
    @Environment(DisplayLanguageStore.self) private var language

    @AppStorage(SettingsStore.Keys.isLearningPaused.name)
    private var isLearningManuallyPaused = SettingsStore.Keys.isLearningPaused.defaultValue

    // SwiftUI `@AppStorage` has no `Int64` overload, so keep an `Int` observer
    // to redraw on external `UserDefaults` changes while reading the validated
    // `Int64` value through `SettingsStore.learningPausedUntilMs`.
    @AppStorage(SettingsStore.Keys.learningPausedUntilMs.name)
    private var learningPausedUntilObserver = 0

    var body: some View {
        let _ = learningPausedUntilObserver
        let learningPausedUntilMs = SettingsStore().learningPausedUntilMs
        Form {
            Section {
                if learningPausedUntilMs > 0, !isLearningManuallyPaused {
                    TimelineView(.periodic(from: .now, by: 30)) { context in
                        pauseLearningRow(
                            pausedUntilMs: learningPausedUntilMs,
                            at: Self.unixMillis(context.date),
                        )
                    }
                } else {
                    pauseLearningRow(
                        pausedUntilMs: learningPausedUntilMs,
                        at: Self.unixMillis(Date()),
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
                SettingsStore().setLearningPauseMode(newMode, at: Self.unixMillis(Date()))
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

    private static func unixMillis(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded(.towardZero))
    }
}
