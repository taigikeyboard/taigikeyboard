import Foundation
import SwiftUI

/// A display-only `KeyboardEnvironment` for the appearance preview.
///
/// All appearance reads return the supplied `appearance` (a draft user theme, or
/// the default theme), so the preview renders exactly what is being edited
/// without writing the live settings. Non-appearance reads (layout type, the
/// notification store, translate/TPS flags, and the GLOBAL font — font is not
/// part of a theme) are read from `SharedSettings.shared` so the preview matches
/// the real keyboard's mode + font.
///
/// Writable setters are **local, no-op against persistence**: the preview hosts a
/// real `CandidateView` whose input-mode toggle would otherwise mutate the
/// user's global `inputMode`. Keeping `inputMode` / `isFullAccessEnabled` local
/// makes the preview inert.
final class ThemePreviewEnvironment: KeyboardEnvironment {
    private let appearance: ThemeAppearance
    private let appliesThemeShadow: Bool
    private let base: SharedSettings

    /// Local mode state — initialized from the real setting but never written back.
    var inputMode: InputMode
    /// Local only; the preview never changes full-access state.
    var isFullAccessEnabled: Bool = false

    /// - Parameters:
    ///   - appearance: the theme appearance to render (draft user theme / default theme).
    ///   - appliesThemeShadow: `true` for user-theme drafts (slider 0 = flat); `false` for
    ///     the default theme (keeps KeyboardKit's standard shadow, matching the real keyboard).
    init(appearance: ThemeAppearance, appliesThemeShadow: Bool, base: SharedSettings = .shared) {
        self.appearance = appearance
        self.appliesThemeShadow = appliesThemeShadow
        self.base = base
        inputMode = base.inputMode
    }

    func resolvedAppearance(for _: ColorScheme) -> ThemeAppearance {
        appearance
    }

    var fontType: FontType {
        base.fontType
    }

    /// The preview always shows the full-width keyboard.
    var oneHandedMode: OneHandedMode {
        .off
    }

    /// The preview never splits, whatever the setting.
    var splitKeyboardMode: SplitKeyboardMode {
        .never
    }

    /// Nor does it take a flick on its space bar.
    var isSpaceFlickEnabled: Bool {
        false
    }

    var lastTaigiInputMode: InputMode {
        base.lastTaigiInputMode
    }

    /// The preview takes no swipes.
    var isSwipeTypingEnabled: Bool {
        false
    }

    /// Nor does it build a strip.
    var isEnglishNextWordEnabled: Bool {
        false
    }

    var keyboardLayoutType: KeyboardLayoutType {
        base.keyboardLayoutType
    }

    var activeCustomLayout: CustomLayout? {
        base.activeCustomLayout
    }

    var settingsUserDefaults: UserDefaults {
        base.settingsUserDefaults
    }

    func snapshot(for _: ColorScheme) -> SettingsSnapshot {
        SettingsSnapshot(
            inputMode: inputMode,
            fontType: base.fontType,
            keyboardLayoutType: base.keyboardLayoutType,
            activeCustomLayout: base.activeCustomLayout,
            isHanjiFirst: base.isHanjiFirst,
            isTpsOrMappedToER: base.isTpsOrMappedToER,
            isNasalMarkerUppercaseEnabled: base.isNasalMarkerUppercaseEnabled,
            keyFontSizeScale: CGFloat(appearance.keyFontSizeScale),
            keyCornerRadius: CGFloat(appearance.keyCornerRadius),
            colorSettings: appearance.colors,
            candidateTextSizeScale: CGFloat(appearance.candidateTextSizeScale),
            keyBorderWidth: CGFloat(appearance.keyBorderWidth),
            keyShadowIntensity: appliesThemeShadow ? CGFloat(appearance.keyShadowIntensity) : nil,
        )
    }
}
