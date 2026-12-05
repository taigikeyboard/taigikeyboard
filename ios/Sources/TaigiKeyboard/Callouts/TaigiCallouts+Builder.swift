// TaigiCallouts+Builder.swift
// Entry point for long-press callout actions.
// Lookup order: the active custom layout's own list (Taigi modes) → layout-specific (TPS/MOE1/MOE2)
// → symbol → tone variations (POJ/TL).
// Maps are defined in TaigiCallouts+Maps.swift.

import Foundation
import KeyboardKit

extension TaigiCallouts {
    /// Set while a touch is a swipe across the letter keys (`ActionHandler.beginSwipeTyping()`);
    /// main thread only. The builder below is a static closure with no handler to ask.
    static var isSwipeTypingActive = false
}

public extension TaigiCallouts {
    /// Long-press callout builder: custom layout list → layout-specific → symbol → tone variations
    static let taigiCalloutActions: KeyboardCalloutActions.Builder = { params in
        // A swipe across the letter keys is under way: its start key opens no callout.
        guard !TaigiCallouts.isSwipeTypingActive else { return [] }
        guard case let .character(char) = params.action else {
            return KeyboardCalloutActions.english.actions(for: params.action)
        }
        let settings = SharedSettings.shared
        let customLayout = settings.activeCustomLayout
        if let layout = customLayout, let entries = customCalloutChars(
            for: char,
            inputMode: settings.inputMode,
            keyboardType: params.context.keyboardType,
            customLayout: layout,
        ) {
            return layout.typedCallouts(entries, typesFullWidth: settings.isFullWidthPunctuation).map { .character($0) }
        }
        return calloutChars(
            for: char,
            inputMode: settings.inputMode,
            layoutType: settings.keyboardLayoutType,
            universalTones: customLayout?.isUniversal == true,
        )?.map { .character($0) }
    }

    /// The active custom layout's own long-press list for `char`, which replaces the whole built-in
    /// list; nil when the key keeps the built-in one. Letter page of a Taigi mode only: English and the
    /// symbol pages keep their own tables, as on Android (`LayoutManager.computeLayoutFor`).
    internal static func customCalloutChars(
        for char: String,
        inputMode: InputMode,
        keyboardType: Keyboard.KeyboardType,
        customLayout: CustomLayout?,
    ) -> [String]? {
        guard inputMode != .english, keyboardType == .alphabetic else { return nil }
        return customLayout?.calloutOverride(for: char)
    }

    /// Callout characters for `char`, or nil for none. `universalTones` (a universal custom layout)
    /// takes the tone marks of both scripts, both tone-9 marks, in TL and POJ alike.
    // CROSS-PLATFORM INVARIANT — English mode offers symbol callouts only, as
    // Android `LayoutManager.mergeLayouts` adds no tone marks there.
    internal static func calloutChars(
        for char: String,
        inputMode: InputMode,
        layoutType: KeyboardLayoutType,
        universalTones: Bool = false,
    ) -> [String]? {
        if inputMode == .english {
            // English is always half-width: its callouts drop the full-width marks
            // (`.` offers `‧ ·`, never `。`; `,` offers no `，`).
            let halfWidth = SymbolCallouts.actions[char]?.filter { !isFullWidthPunctuation($0) }
            return halfWidth?.isEmpty == false ? halfWidth : nil
        }

        // Layout-specific callouts take priority over symbol/tone callouts
        switch layoutType {
        case .tps:
            if let chars = TPSCallouts.calloutChars(for: char) {
                return chars
            }
        case .moe1:
            if let actions = MOE1Callouts.actions[char] {
                return actions
            }
        case .moe2:
            if let actions = MOE2Callouts.actions[char] {
                return actions
            }
        default:
            break
        }

        // Symbol callouts: checked after layout-specific so TPS/MOE punctuation takes priority,
        // while symbol-only characters always get callouts regardless of layout
        if let actions = SymbolCallouts.actions[char] {
            return actions
        }

        let toneMap = universalTones
            ? TaigiToneMaps.universal
            : inputMode == .poj ? TaigiToneMaps.poj : TaigiToneMaps.tl
        return toneMap[char]
    }

    /// Whether `char` is a full-width punctuation mark the width setting governs: the ideographic
    /// comma and full stop (`、` `。`) or a full-width form of an ASCII mark (`，` `！` `？` `：` `；`
    /// `（` `）` …, U+FF01–U+FF60).
    internal static func isFullWidthPunctuation(_ char: String) -> Bool {
        char.unicodeScalars.contains { scalar in
            scalar == "\u{3001}" || scalar == "\u{3002}" || (0xFF01 ... 0xFF60).contains(scalar.value)
        }
    }
}
