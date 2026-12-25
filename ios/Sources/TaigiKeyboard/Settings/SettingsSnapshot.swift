import CoreGraphics
import Foundation
import KeyboardKit

/// Immutable snapshot of settings needed during a single render cycle.
/// Avoids repeated UserDefaults reads when rendering ~50 keys.
struct SettingsSnapshot {
    let inputMode: InputMode
    let fontType: FontType
    let keyboardLayoutType: KeyboardLayoutType
    /// The custom layout on the letter page, for its long-press lists (`TaigiCallouts.customCalloutChars`).
    let activeCustomLayout: CustomLayout?
    let isHanjiFirst: Bool
    let isTpsOrMappedToER: Bool
    /// Nasal mark in POJ capitals (§53): the `nn` key label and the suggestion case transform read it.
    let isNasalMarkerUppercaseEnabled: Bool
    let keyFontSizeScale: CGFloat
    let keyCornerRadius: CGFloat
    let colorSettings: KeyboardColorSettings
    let candidateTextSizeScale: CGFloat
    let keyBorderWidth: CGFloat
    // Per-theme key shadow, tri-state: nil = keep KeyboardKit's standard shadow (default / built-in themes),
    // 0 = explicitly no shadow (custom theme slider at 0), >0 = explicit shadow point size.
    let keyShadowIntensity: CGFloat?
    let goodTaigiWheelStyle: GoodTaigiWheelStyle
}

extension SettingsSnapshot {
    /// The theme's own key shadow, three-state by `keyShadowIntensity`: nil (default and built-in
    /// themes) leaves KeyboardKit's standard button shadow, 0 draws none, above 0 is its point size.
    // KK API: Keyboard.ButtonStyle.shadow / Keyboard.ButtonShadowStyle.noShadow.
    var themeKeyShadow: Keyboard.ButtonShadowStyle? {
        keyShadowIntensity.map { $0 > 0 ? Keyboard.ButtonShadowStyle(color: .keyboardButtonShadow, size: $0) : .noShadow }
    }
}
