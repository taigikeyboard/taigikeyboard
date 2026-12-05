// Swipe typing, phase 0: keeps the last few swipes as JSON so later phases can replay real paths
// as decoder test fixtures. Debug builds only — a recording is what the user swiped.

import Foundation

/// One swipe: where the letter keys were, where the finger went, what was typed.
struct SwipeTypingRecording: Codable, Equatable {
    struct Key: Codable, Equatable {
        let key: String
        let x: Double
        let y: Double
        let width: Double
        let height: Double
    }

    /// Letter keys in key order, in the coordinates of `points`.
    let keys: [Key]
    /// One `[x, y, t]` per touch sample; `t` is seconds since the finger went down.
    let points: [[Double]]
    /// The letters typed for the swipe.
    let result: String
}

enum SwipeTypingRecorder {
    static let fileName = "swipe-typing-recordings.json"
    /// Older recordings are dropped beyond this many.
    static let maxRecordings = 50
    /// Samples kept per swipe; a longer path keeps its first ones.
    static let maxPointsPerRecording = 2000

    /// Recording never runs in a release build: the file would hold what the user typed.
    static var isEnabled: Bool {
        #if DEBUG
            return true
        #else
            return false
        #endif
    }

    private static let queue = DispatchQueue(label: "SwipeTypingRecorder", qos: .utility)

    /// Appends `recording` to the file in `directory` (the App Group container; writable by the
    /// keyboard only with Full Access), off the main thread. A failed write only loses the recording.
    static func record(_ recording: SwipeTypingRecording, in directory: URL?) {
        guard isEnabled, let directory else { return }
        let url = directory.appendingPathComponent(fileName)
        queue.async {
            let existing = (try? Data(contentsOf: url))
                .flatMap { try? JSONDecoder().decode([SwipeTypingRecording].self, from: $0) } ?? []
            let updated = appending(recording, to: existing)
            guard let data = try? JSONEncoder().encode(updated) else { return }
            try? data.write(to: url, options: .atomic)
        }
    }

    /// `existing` plus `recording`, trimmed to the newest `limit`.
    static func appending(
        _ recording: SwipeTypingRecording,
        to existing: [SwipeTypingRecording],
        limit: Int = maxRecordings,
    ) -> [SwipeTypingRecording] {
        Array((existing + [recording]).suffix(max(limit, 0)))
    }
}
