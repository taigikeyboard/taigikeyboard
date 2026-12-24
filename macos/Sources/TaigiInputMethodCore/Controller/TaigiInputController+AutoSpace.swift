// Auto-space swap client checks of TaigiInputController: where a reply writes, whether the space is still there.

import InputMethodKit

/// 1-character host cursor snapshot sent to the Rust engine auto-space FSM.
struct HostCursorContextSnapshot: Sendable, Equatable {
    enum Availability: Sendable, Equatable {
        case available
        case unavailable
        case selection
    }

    let availability: Availability
    let caretMatchesArm: Bool
    let charBefore: String
    let charAfter: String
    let canDeleteSurrounding: Bool

    static func unavailable(caretMatchesArm: Bool = false) -> Self {
        Self(
            availability: .unavailable,
            caretMatchesArm: caretMatchesArm,
            charBefore: "",
            charAfter: "",
            canDeleteSurrounding: false,
        )
    }

    static func selection() -> Self {
        Self(
            availability: .selection,
            caretMatchesArm: false,
            charBefore: "",
            charAfter: "",
            canDeleteSurrounding: false,
        )
    }
}

extension TaigiInputController {
    /// Combining marks and variation selectors that stay attached to the
    /// preceding base scalar in `charBefore` (matching `desktop-core`
    /// `is_combining_mark` plus Unicode Mn/Mc/Me categories).
    private static func isCombiningOrVariationSelector(_ scalar: Unicode.Scalar) -> Bool {
        switch scalar.properties.generalCategory {
        case .nonspacingMark, .spacingMark, .enclosingMark:
            return true
        default:
            break
        }
        let value = scalar.value
        return (0x0300 ... 0x036F).contains(value)
            || (0x1AB0 ... 0x1AFF).contains(value)
            || (0x1DC0 ... 0x1DFF).contains(value)
            || (0x20D0 ... 0x20FF).contains(value)
            || (0xFE00 ... 0xFE0F).contains(value)
            || (0xFE20 ... 0xFE2F).contains(value)
            || (0xE0100 ... 0xE01EF).contains(value)
    }

    /// Returns true when `actual` matches the active composition text, any
    /// earlier marked text written during the same composition (Chromium's
    /// `setMarkedText:` does not update `_availableText`, so fast Telex edits
    /// such as `"e"` → `"ê"` still read `"e"`), or one of those followed only
    /// by trailing line breaks from a Blink `contenteditable` editor.
    private static func matchesCompositionText(
        _ actual: String,
        expectedMarkedText: String,
        recentMarkedTexts: [String],
    ) -> Bool {
        if actual == expectedMarkedText || recentMarkedTexts.contains(actual) {
            return true
        }
        return recentMarkedTexts.contains { text in
            !text.isEmpty
                && actual.hasPrefix(text)
                && actual.dropFirst(text.count).allSatisfy { $0 == "\n" || $0 == "\r" }
        }
    }

    /// Resolves the active marked range while guarding against Chromium's stale
    /// `_markedRange.location` bug (`render_widget_host_view_cocoa.mm:3308-3316,
    /// 3324-3328, 3534`): `insertText:replacementRange:` clears `_hasMarkedText`
    /// without resetting `_markedRange.location`, so subsequent `setMarkedText:`
    /// calls update only `_markedRange.length`, leave `markedRange().location`
    /// pinned at the previous composition's start, and overwrite
    /// `_textSelectionRange` from that stale location.
    @MainActor
    static func resolveMarkedRange(
        in client: IMKTextInput,
        rawMarked: NSRange? = nil,
        armedAt armedCaret: Int? = nil,
        expectedMarkedText: String = "",
        expectedCaretUTF16: Int = 0,
        recentMarkedTexts: [String] = [],
    ) -> NSRange? {
        let marked = rawMarked ?? client.markedRange()
        guard marked.location != NSNotFound else { return nil }
        let selection = client.selectedRange()
        let expectedLength = (expectedMarkedText as NSString).length
        let candidate: NSRange
        if selection.location != NSNotFound,
           selection.length == 0,
           selection.location < marked.location || selection.location > marked.location + marked.length
        {
            let length = expectedLength > 0 ? expectedLength : marked.length
            let caretOffset = expectedLength > 0 ? max(0, min(expectedCaretUTF16, expectedLength)) : length
            guard selection.location >= caretOffset else { return nil }
            candidate = NSRange(location: selection.location - caretOffset, length: length)
        } else {
            candidate = marked
        }
        if expectedLength > 0 {
            if let armedCaret, armedCaret != candidate.location {
                let armedRange = NSRange(location: armedCaret, length: expectedLength)
                if let actualAtArm = client.attributedSubstring(from: armedRange)?.string,
                   !actualAtArm.isEmpty,
                   matchesCompositionText(
                       actualAtArm,
                       expectedMarkedText: expectedMarkedText,
                       recentMarkedTexts: recentMarkedTexts,
                   )
                {
                    return armedRange
                }
            }
            if candidate.length == expectedLength,
               let actual = client.attributedSubstring(from: candidate)?.string,
               !actual.isEmpty,
               !matchesCompositionText(
                   actual,
                   expectedMarkedText: expectedMarkedText,
                   recentMarkedTexts: recentMarkedTexts,
               )
            {
                return nil
            }
        }
        return candidate
    }

    /// Probes the 1-character context immediately before and after the active
    /// caret (or marked text range when composing), decoding UTF-16 surrogate
    /// pairs so supplementary-plane Hanji such as `𣍐` stay intact. Never call
    /// inside `activateServer(_:)` (Chromium deadlock rule).
    @MainActor
    static func probeHostCursor(
        in client: IMKTextInput,
        armedAt armedCaret: Int?,
        isComposing: Bool,
        expectedMarkedText: String = "",
        expectedCaretUTF16: Int = 0,
        recentMarkedTexts: [String] = [],
    ) -> HostCursorContextSnapshot {
        let anchorLoc: Int
        let afterLoc: Int
        let caretMatchesArm: Bool
        if isComposing {
            guard let marked = resolveMarkedRange(
                in: client,
                armedAt: armedCaret,
                expectedMarkedText: expectedMarkedText,
                expectedCaretUTF16: expectedCaretUTF16,
                recentMarkedTexts: recentMarkedTexts,
            ) else {
                return .unavailable()
            }
            anchorLoc = marked.location
            afterLoc = marked.location + marked.length
            caretMatchesArm = armedCaret.map { $0 > 0 && marked.location == $0 } ?? false
        } else {
            let selection = client.selectedRange()
            guard selection.location != NSNotFound else {
                return .unavailable()
            }
            guard selection.length == 0 else {
                return .selection()
            }
            anchorLoc = selection.location
            afterLoc = selection.location
            caretMatchesArm = armedCaret.map { $0 > 0 && selection.location == $0 } ?? false
        }

        let charBefore: String
        let canDeleteSurrounding: Bool
        if anchorLoc == 0 {
            charBefore = ""
            canDeleteSurrounding = false
        } else {
            var pos = anchorLoc
            var scalars: [String] = []
            for _ in 0 ..< 8 where pos > 0 {
                guard let unit = client.attributedSubstring(from: NSRange(location: pos - 1, length: 1)) else {
                    if scalars.isEmpty {
                        return .unavailable(caretMatchesArm: caretMatchesArm)
                    }
                    break
                }
                let unitNS = unit.string as NSString
                guard unitNS.length > 0 else {
                    if scalars.isEmpty {
                        return .unavailable(caretMatchesArm: caretMatchesArm)
                    }
                    break
                }
                let piece: String
                let step: Int
                if (0xDC00 ... 0xDFFF).contains(unitNS.character(at: 0)),
                   pos >= 2,
                   let pair = client.attributedSubstring(from: NSRange(location: pos - 2, length: 2))
                {
                    piece = pair.string
                    step = 2
                } else {
                    piece = unit.string
                    step = 1
                }
                scalars.append(piece)
                pos -= step
                if let scalar = piece.unicodeScalars.first, !Self.isCombiningOrVariationSelector(scalar) {
                    break
                }
            }
            charBefore = scalars.reversed().joined()
            canDeleteSurrounding = true
        }

        // Best-effort 1-character look-ahead: EOF `nil` stays `.available` with "".
        var charAfter = ""
        if let afterUnit = client.attributedSubstring(from: NSRange(location: afterLoc, length: 1)) {
            let afterNS = afterUnit.string as NSString
            if afterNS.length > 0, (0xD800 ... 0xDBFF).contains(afterNS.character(at: 0)) {
                charAfter = client.attributedSubstring(from: NSRange(location: afterLoc, length: 2))?.string ?? ""
            } else {
                charAfter = afterUnit.string
            }
        }

        return HostCursorContextSnapshot(
            availability: .available,
            caretMatchesArm: caretMatchesArm,
            charBefore: charBefore,
            charAfter: charAfter,
            canDeleteSurrounding: canDeleteSurrounding,
        )
    }

    /// Where the writes of a reply that arms the swap land: the start of the
    /// marked region they commit over, or with nothing marked the selection
    /// they replace. Asked BEFORE the reply writes anything, so the arm is
    /// this plus what the reply inserted — never a `selectedRange()` read
    /// after the writes. Chromium hosts answer that read from a copy the
    /// renderer has not updated yet (the caret before the commit), which
    /// left every swap there declined.
    ///
    /// A client that cannot answer, or answers mid-selection, never arms:
    /// the swap degrades to pass-through (`guá ?`). A wrong start cannot
    /// rewrite the wrong text either — the swap still needs the client's
    /// caret to equal the arm and a space before it (`canSwapAutoSpace`).
    /// Asking here is safe: this runs inside a key event, like every client
    /// query (see `caretRect`'s activation-only deadlock rule).
    @MainActor
    static func writeStart(
        in client: IMKTextInput,
        armedAt armedCaret: Int? = nil,
        expectedMarkedText: String = "",
        expectedCaretUTF16: Int = 0,
        recentMarkedTexts: [String] = [],
    ) -> Int? {
        let marked = client.markedRange()
        if marked.location != NSNotFound {
            return resolveMarkedRange(
                in: client,
                rawMarked: marked,
                armedAt: armedCaret,
                expectedMarkedText: expectedMarkedText,
                expectedCaretUTF16: expectedCaretUTF16,
                recentMarkedTexts: recentMarkedTexts,
            )?.location
        }
        let selection = client.selectedRange()
        guard selection.location != NSNotFound, selection.length == 0 else { return nil }
        return selection.location
    }

    /// The client half of the smart-punctuation swap (`guá ` + `?` → `guá? `):
    /// two verifications before the back end may answer a rewrite, because
    /// `replacementRange` is a real edit of committed text — the caret must
    /// still be a collapsed selection exactly where the space left it, and
    /// the character under the range must still be a space. Any client that
    /// fails one — including one that cannot answer a substring query at
    /// all — gets the key passed through untouched.
    @MainActor
    static func canSwapAutoSpace(armedAt armedCaret: Int, in client: IMKTextInput) -> Bool {
        let caret = client.selectedRange()
        guard caret.length == 0, caret.location == armedCaret else { return false }
        guard let preceding = client.attributedSubstring(from: autoSpaceRange(armedAt: armedCaret)) else { return false }
        return preceding.string == " "
    }

    /// The client half of swallowing a preceding auto-inserted space when a
    /// leading-hyphen composition commits (`tsia̍h ` + `--ah` → `tsia̍h--ah `):
    /// `markedRange()` must still open right where the armed space ended, and
    /// the character immediately before it must still be `" "`.
    @MainActor
    static func canSwallowAutoSpaceBeforeMarkedText(armedAt armedCaret: Int, in client: IMKTextInput) -> Bool {
        guard armedCaret > 0 else { return false }
        let marked = client.markedRange()
        guard marked.location == armedCaret else { return false }
        guard let preceding = client.attributedSubstring(from: autoSpaceRange(armedAt: armedCaret)) else { return false }
        return preceding.string == " "
    }

    /// The auto space in front of an arm: what the swap checks and what it
    /// replaces.
    static func autoSpaceRange(armedAt armedCaret: Int) -> NSRange {
        NSRange(location: armedCaret - 1, length: 1)
    }
}
