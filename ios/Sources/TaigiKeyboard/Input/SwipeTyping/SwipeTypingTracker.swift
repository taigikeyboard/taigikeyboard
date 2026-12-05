// Swipe typing, phase 0 (capture spike): decides whether one touch is a tap or a swipe across the
// letter keys, and which keys the swipe passed through. Pure value logic — no UIKit, no clock: the
// recogniser feeds it key names, points and timestamps (`SwipeTypingRecognizer`).

import CoreGraphics
import Foundation

/// Activation state machine of one touch.
///
/// A touch may become a swipe only when it starts on a letter key while swiping is allowed (a
/// Tâi-lô / Pe̍h-ōe-jī / English letter page, no panel open, no other finger down). It becomes one when the
/// finger enters a second letter key, far enough from where it went down, before the long-press
/// delay; after that delay the touch belongs to the long-press callout. A second finger cancels.
struct SwipeTypingTracker: Equatable {
    enum Phase: Equatable {
        /// No touch is tracked.
        case idle
        /// A touch went down on a letter key and may still turn out to be a tap or a long press.
        case pending
        /// The touch is a swipe: the start key must not be typed, callouts stay away.
        case swiping
        /// The touch is tracked no further (long press, second finger, cancelled by the system).
        case cancelled
    }

    /// What a move did to the phase.
    enum Transition: Equatable {
        case none
        case becameSwipe
        case cancelled
    }

    /// A touch still on its start key after this long is KeyboardKit's long press (callout); it
    /// can no longer become a swipe. Deliberately shorter than KeyboardKit's own long-press delay
    /// (0.5 s in the open-source 9.x `GestureButtonDefaults`; unverifiable in the binary 11.x), so
    /// a swipe never starts once a callout may already be on screen.
    static let longPressDelay: TimeInterval = 0.3

    /// Share of the start key's width the finger must travel before a second key counts, so a tap
    /// that rolls over a key edge stays a tap.
    static let activationTravelFraction: CGFloat = 0.5

    private(set) var phase: Phase = .idle
    /// The letter keys the swipe passed through, in order, consecutive repeats collapsed.
    private(set) var keys: [String] = []

    private var startPoint: CGPoint = .zero
    private var startTime: TimeInterval = 0
    private var activationTravel: CGFloat = 0

    /// A touch went down. `key` is the letter key under it (nil: any other key or no key),
    /// `isAllowed` whether swiping may start at all right now, `startKeyWidth` the width of `key`.
    /// Returns whether the touch is now tracked.
    @discardableResult
    mutating func begin(
        key: String?,
        isAllowed: Bool,
        at point: CGPoint,
        time: TimeInterval,
        startKeyWidth: CGFloat,
    ) -> Bool {
        keys = []
        guard isAllowed, let key else {
            phase = .idle
            return false
        }
        phase = .pending
        keys = [key]
        startPoint = point
        startTime = time
        activationTravel = startKeyWidth * Self.activationTravelFraction
        return true
    }

    /// The tracked touch moved; `key` is the letter key under it now (nil between or off keys).
    mutating func move(key: String?, at point: CGPoint, time: TimeInterval) -> Transition {
        switch phase {
        case .idle, .cancelled:
            return .none
        case .pending:
            if time - startTime >= Self.longPressDelay {
                phase = .cancelled
                keys = []
                return .cancelled
            }
            guard let key, key != keys.last else { return .none }
            let travel = hypot(point.x - startPoint.x, point.y - startPoint.y)
            guard travel >= activationTravel else { return .none }
            phase = .swiping
            keys.append(key)
            return .becameSwipe
        case .swiping:
            if let key, key != keys.last {
                keys.append(key)
            }
            return .none
        }
    }

    /// A second finger went down, or the system cancelled the touch. Returns whether a swipe was
    /// under way (its start key must still not be typed).
    @discardableResult
    mutating func cancel() -> Bool {
        let wasSwiping = phase == .swiping
        phase = phase == .idle ? .idle : .cancelled
        keys = []
        return wasSwiping
    }

    /// The tracked touch lifted. Returns the keys of the swipe, or nil when the touch was a tap,
    /// a long press or cancelled — then the keyboard handles it as always.
    mutating func end() -> [String]? {
        defer {
            phase = .idle
            keys = []
        }
        guard phase == .swiping else { return nil }
        return Self.collapsingConsecutiveDuplicates(keys)
    }

    /// `["a", "a", "s", "a"]` → `["a", "s", "a"]`: a key the path stays on, or re-enters without
    /// another key in between, counts once.
    static func collapsingConsecutiveDuplicates(_ keys: [String]) -> [String] {
        var result: [String] = []
        for key in keys where key != result.last {
            result.append(key)
        }
        return result
    }
}

/// Which keys a swipe can pass through, and where they are.
enum SwipeTypingKeys {
    /// The name of a swipeable key: one basic Latin letter, lower-cased; nil for every other key
    /// (digits, punctuation, `o͘`, TPS symbols, function keys, the split keyboard's gap).
    static func letter(forCharacter character: String) -> String? {
        guard character.unicodeScalars.count == 1, let scalar = character.unicodeScalars.first else { return nil }
        switch scalar.value {
        case 0x61 ... 0x7A: return character
        case 0x41 ... 0x5A: return character.lowercased()
        default: return nil
        }
    }

    /// The letter key containing `point`. Frames are the keys' touch areas, which tile a row, so
    /// at most one contains a point (an edge shared by two keys goes to the first in key order).
    static func key(at point: CGPoint, in frames: [String: CGRect]) -> String? {
        frames
            .filter { $0.value.contains(point) }
            .min { $0.key < $1.key }?
            .key
    }

    /// Whether swiping may start: on a letter page whose keys are Latin letters (Taigi
    /// romanization or English), not on Bopomofo keys.
    static func isAllowed(inputMode: InputMode, isAlphabeticPage: Bool, isPanelOpen: Bool) -> Bool {
        guard isAlphabeticPage, !isPanelOpen else { return false }
        switch inputMode {
        case .tl, .poj, .english: return true
        case .tps: return false
        }
    }
}
