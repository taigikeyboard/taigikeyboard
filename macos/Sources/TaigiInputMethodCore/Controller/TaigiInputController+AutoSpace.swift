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

/// Arithmetic caret position where a trailing auto-inserted space ended,
/// plus the UTF-16 index of an immediately preceding `\u{FEFF}` sentinel
/// (Slate `[data-slate-zero-width]`) if one was present before the write.
struct AutoSpaceCaretAnchor: Sendable, Equatable {
    let caret: Int
    let sentinelIndex: Int?

    init(caret: Int, sentinelIndex: Int? = nil) {
        self.caret = caret
        self.sentinelIndex = sentinelIndex
    }

    var sentinelShiftedCaret: Int? {
        guard sentinelIndex != nil, caret > 0 else { return nil }
        return caret - 1
    }

    var recoveryCandidateLocations: [Int] {
        if let shifted = sentinelShiftedCaret {
            return [shifted, caret]
        }
        return [caret]
    }

    /// Returns the matching document offset when `liveLocation` equals `caret`,
    /// or equals `caret - 1` after the recorded `\u{FEFF}` sentinel was removed.
    @MainActor
    func matchedLocation(for liveLocation: Int, in client: IMKTextInput) -> Int? {
        if liveLocation == caret {
            return caret
        }
        guard let shifted = sentinelShiftedCaret,
              liveLocation == shifted,
              let idx = sentinelIndex,
              let unit = client.attributedSubstring(from: NSRange(location: idx, length: 1))?.string,
              unit != "\u{FEFF}"
        else {
            return nil
        }
        return shifted
    }
}

/// Result of resolving the active marked range. `bufferContainsMarkedText`
/// is `false` when the candidate was probed (`!expectedMarkedText.isEmpty`
/// and `candidate.length == expectedLength`) and did not match the
/// composition text — either because `attributedSubstring` returned `nil`/empty
/// or because an anchor confirmed a stale-`_availableText` mismatch — so
/// callers avoid advancing past an absent marked span when reading `charAfter`.
/// It is `true` when matching text was read (including recovered ranges) or
/// when no text probe ran (`expectedMarkedText.isEmpty` or length mismatch).
struct ResolvedMarkedRange: Sendable, Equatable {
    let range: NSRange
    let bufferContainsMarkedText: Bool
}

/// Result of probing the host cursor, carrying both the engine-facing snapshot
/// and the resolved client coordinates needed by `replay(...)` without extra IPC.
struct HostCursorProbeResult: Sendable, Equatable {
    let snapshot: HostCursorContextSnapshot
    let anchorLocation: Int?
    let resolvedArmCaret: Int?
    let precededByZeroWidthSentinel: Bool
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

    /// Resolves the active marked range while guarding against two Chromium
    /// `RenderWidgetHostViewCocoa` quirks:
    /// 1. Stale `_markedRange.location` (`render_widget_host_view_cocoa.mm:3308-3316,
    ///    3324-3328, 3534`): `insertText:replacementRange:` clears `_hasMarkedText`
    ///    without resetting `_markedRange.location`, so subsequent `setMarkedText:`
    ///    calls update only `_markedRange.length`, leave `markedRange().location`
    ///    pinned at the previous composition's start, and overwrite
    ///    `_textSelectionRange` from that stale location.
    /// 2. Lagging `_availableText` (`WidgetBase::ImeSetComposition` omitting
    ///    `set_handling_input_event(true)`): `attributedSubstring(from:)` reads
    ///    pre-composition text after the caret during composition.
    ///
    /// Live-text recovery (`recoverMarkedRange`) runs first across `armedAnchor`,
    /// `compositionStartAnchor`, and older `fallbackAnchors`. When no hint
    /// recovers live matching text and `candidate` reads a mismatch, `armedAnchor`
    /// or `compositionStartAnchor` (never older `fallbackAnchors` alone) may
    /// confirm `candidate.location`, returning `bufferContainsMarkedText: false`;
    /// unconfirmed mismatches still return `nil`.
    @MainActor
    static func resolveMarkedRangeWithBufferState(
        in client: IMKTextInput,
        rawMarked: NSRange? = nil,
        armedAnchor: AutoSpaceCaretAnchor? = nil,
        compositionStartAnchor: AutoSpaceCaretAnchor? = nil,
        fallbackAnchors: [AutoSpaceCaretAnchor] = [],
        expectedMarkedText: String = "",
        expectedCaretUTF16: Int = 0,
        recentMarkedTexts: [String] = [],
    ) -> ResolvedMarkedRange? {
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
        guard expectedLength > 0 else {
            return ResolvedMarkedRange(range: candidate, bufferContainsMarkedText: true)
        }
        let probedCandidate = candidate.length == expectedLength
        let rawActual = probedCandidate
            ? client.attributedSubstring(from: candidate)?.string
            : nil
        let hasReadableActual = !(rawActual?.isEmpty ?? true)
        let candidateMatchesText = rawActual.map {
            !$0.isEmpty && matchesCompositionText(
                $0,
                expectedMarkedText: expectedMarkedText,
                recentMarkedTexts: recentMarkedTexts,
            )
        } ?? false
        let bufferContainsMarkedText = !probedCandidate || candidateMatchesText
        let armedMatchesCandidate = armedAnchor?.matchedLocation(for: candidate.location, in: client) != nil
        if let armedAnchor {
            if !armedMatchesCandidate {
                if let recovered = recoverMarkedRange(
                    from: armedAnchor,
                    skippingLocation: candidate.location,
                    expectedLength: expectedLength,
                    expectedMarkedText: expectedMarkedText,
                    recentMarkedTexts: recentMarkedTexts,
                    in: client,
                ) {
                    return ResolvedMarkedRange(range: recovered, bufferContainsMarkedText: true)
                }
            } else if candidateMatchesText || !hasReadableActual {
                return ResolvedMarkedRange(range: candidate, bufferContainsMarkedText: bufferContainsMarkedText)
            }
        }
        var hints: [AutoSpaceCaretAnchor] = []
        if let compositionStartAnchor, compositionStartAnchor != armedAnchor {
            hints.append(compositionStartAnchor)
        }
        for hint in fallbackAnchors where hint != armedAnchor && hint != compositionStartAnchor {
            hints.append(hint)
        }
        let startMatchesCandidate = compositionStartAnchor?.matchedLocation(for: candidate.location, in: client) != nil
        for hint in hints {
            if hint.matchedLocation(for: candidate.location, in: client) != nil {
                // The freshest hint confirms `candidate.location` is current;
                // stop so an older hint cannot jump to matching text elsewhere.
                if candidateMatchesText || !hasReadableActual {
                    break
                }
                continue
            }
            if let recovered = recoverMarkedRange(
                from: hint,
                skippingLocation: candidate.location,
                expectedLength: expectedLength,
                expectedMarkedText: expectedMarkedText,
                recentMarkedTexts: recentMarkedTexts,
                in: client,
            ) {
                return ResolvedMarkedRange(range: recovered, bufferContainsMarkedText: true)
            }
        }
        if hasReadableActual, !candidateMatchesText {
            if armedMatchesCandidate || startMatchesCandidate {
                return ResolvedMarkedRange(range: candidate, bufferContainsMarkedText: false)
            }
            return nil
        }
        return ResolvedMarkedRange(range: candidate, bufferContainsMarkedText: bufferContainsMarkedText)
    }

    @MainActor
    static func resolveMarkedRange(
        in client: IMKTextInput,
        rawMarked: NSRange? = nil,
        armedAnchor: AutoSpaceCaretAnchor? = nil,
        compositionStartAnchor: AutoSpaceCaretAnchor? = nil,
        fallbackAnchors: [AutoSpaceCaretAnchor] = [],
        expectedMarkedText: String = "",
        expectedCaretUTF16: Int = 0,
        recentMarkedTexts: [String] = [],
    ) -> NSRange? {
        resolveMarkedRangeWithBufferState(
            in: client,
            rawMarked: rawMarked,
            armedAnchor: armedAnchor,
            compositionStartAnchor: compositionStartAnchor,
            fallbackAnchors: fallbackAnchors,
            expectedMarkedText: expectedMarkedText,
            expectedCaretUTF16: expectedCaretUTF16,
            recentMarkedTexts: recentMarkedTexts,
        )?.range
    }

    @MainActor
    private static func recoverMarkedRange(
        from anchor: AutoSpaceCaretAnchor,
        skippingLocation: Int,
        expectedLength: Int,
        expectedMarkedText: String,
        recentMarkedTexts: [String],
        in client: IMKTextInput,
    ) -> NSRange? {
        for loc in anchor.recoveryCandidateLocations where loc != skippingLocation {
            guard anchor.matchedLocation(for: loc, in: client) != nil else { continue }
            let range = NSRange(location: loc, length: expectedLength)
            if let actual = client.attributedSubstring(from: range)?.string,
               !actual.isEmpty,
               matchesCompositionText(
                   actual,
                   expectedMarkedText: expectedMarkedText,
                   recentMarkedTexts: recentMarkedTexts,
               )
            {
                return range
            }
        }
        return nil
    }

    /// Probes the 1-character context immediately before and after the active
    /// caret (or marked text range when composing), decoding UTF-16 surrogate
    /// pairs so supplementary-plane Hanji such as `𣍐` stay intact, and also
    /// returning the resolved anchor location, matched arm caret (including
    /// Slate `\u{FEFF}` removal shift), and whether a `\u{FEFF}` sentinel
    /// preceded the write location. Never call inside `activateServer(_:)`
    /// (Chromium deadlock rule).
    @MainActor
    static func probeHostCursorWithAnchor(
        in client: IMKTextInput,
        armedAnchor: AutoSpaceCaretAnchor?,
        compositionStartAnchor: AutoSpaceCaretAnchor? = nil,
        fallbackAnchors: [AutoSpaceCaretAnchor] = [],
        isComposing: Bool,
        expectedMarkedText: String = "",
        expectedCaretUTF16: Int = 0,
        recentMarkedTexts: [String] = [],
    ) -> HostCursorProbeResult {
        let anchorLoc: Int
        let afterLoc: Int
        let resolvedArmCaret: Int?
        let caretMatchesArm: Bool
        if isComposing {
            guard let resolved = resolveMarkedRangeWithBufferState(
                in: client,
                armedAnchor: armedAnchor,
                compositionStartAnchor: compositionStartAnchor,
                fallbackAnchors: fallbackAnchors,
                expectedMarkedText: expectedMarkedText,
                expectedCaretUTF16: expectedCaretUTF16,
                recentMarkedTexts: recentMarkedTexts,
            ) else {
                return HostCursorProbeResult(
                    snapshot: .unavailable(),
                    anchorLocation: nil,
                    resolvedArmCaret: nil,
                    precededByZeroWidthSentinel: false,
                )
            }
            let marked = resolved.range
            anchorLoc = marked.location
            // When Blink's `_availableText` lags behind `setMarkedText:`
            // (WidgetBase::ImeSetComposition skips SyncSelectionIfRequired),
            // the buffer omits the marked text, so the character immediately
            // after the caret sits at `marked.location`.
            afterLoc = resolved.bufferContainsMarkedText
                ? marked.location + marked.length
                : marked.location
            resolvedArmCaret = marked.location > 0
                ? armedAnchor?.matchedLocation(for: marked.location, in: client)
                : nil
            caretMatchesArm = resolvedArmCaret != nil
        } else {
            let selection = client.selectedRange()
            guard selection.location != NSNotFound else {
                return HostCursorProbeResult(
                    snapshot: .unavailable(),
                    anchorLocation: nil,
                    resolvedArmCaret: nil,
                    precededByZeroWidthSentinel: false,
                )
            }
            guard selection.length == 0 else {
                return HostCursorProbeResult(
                    snapshot: .selection(),
                    anchorLocation: nil,
                    resolvedArmCaret: nil,
                    precededByZeroWidthSentinel: false,
                )
            }
            anchorLoc = selection.location
            afterLoc = selection.location
            resolvedArmCaret = selection.location > 0
                ? armedAnchor?.matchedLocation(for: selection.location, in: client)
                : nil
            caretMatchesArm = resolvedArmCaret != nil
        }

        let rawCharBefore: String
        let canDeleteSurrounding: Bool
        if anchorLoc == 0 {
            rawCharBefore = ""
            canDeleteSurrounding = false
        } else {
            var pos = anchorLoc
            var scalars: [String] = []
            for _ in 0 ..< 8 where pos > 0 {
                guard let unit = client.attributedSubstring(from: NSRange(location: pos - 1, length: 1)) else {
                    if scalars.isEmpty {
                        return HostCursorProbeResult(
                            snapshot: .unavailable(caretMatchesArm: caretMatchesArm),
                            anchorLocation: anchorLoc,
                            resolvedArmCaret: resolvedArmCaret,
                            precededByZeroWidthSentinel: false,
                        )
                    }
                    break
                }
                let unitNS = unit.string as NSString
                guard unitNS.length > 0 else {
                    if scalars.isEmpty {
                        return HostCursorProbeResult(
                            snapshot: .unavailable(caretMatchesArm: caretMatchesArm),
                            anchorLocation: anchorLoc,
                            resolvedArmCaret: resolvedArmCaret,
                            precededByZeroWidthSentinel: false,
                        )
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
            rawCharBefore = scalars.reversed().joined()
            canDeleteSurrounding = true
        }

        let precededByZeroWidthSentinel = (rawCharBefore == "\u{FEFF}")
        // Provenance-scoped own-NBSP normalization: rich `contenteditable` editors
        // (`white-space: normal`) store our trailing ASCII `" "` as `\u{00A0}`.
        // Promote only when the live caret matched our armed auto-space anchor.
        let charBefore = (caretMatchesArm && rawCharBefore == "\u{00A0}") ? " " : rawCharBefore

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

        return HostCursorProbeResult(
            snapshot: HostCursorContextSnapshot(
                availability: .available,
                caretMatchesArm: caretMatchesArm,
                charBefore: charBefore,
                charAfter: charAfter,
                canDeleteSurrounding: canDeleteSurrounding,
            ),
            anchorLocation: anchorLoc,
            resolvedArmCaret: resolvedArmCaret,
            precededByZeroWidthSentinel: precededByZeroWidthSentinel,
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
        armedAnchor: AutoSpaceCaretAnchor? = nil,
        compositionStartAnchor: AutoSpaceCaretAnchor? = nil,
        fallbackAnchors: [AutoSpaceCaretAnchor] = [],
        expectedMarkedText: String = "",
        expectedCaretUTF16: Int = 0,
        recentMarkedTexts: [String] = [],
    ) -> Int? {
        let marked = client.markedRange()
        if marked.location != NSNotFound {
            return resolveMarkedRange(
                in: client,
                rawMarked: marked,
                armedAnchor: armedAnchor,
                compositionStartAnchor: compositionStartAnchor,
                fallbackAnchors: fallbackAnchors,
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
