// Swipe typing, phase 2: turns the path of one swipe into words. Geometric template matching
// (SHARK2, Kristensson & Zhai 2004), no model: every candidate word is the polyline through the
// centres of its keys, and the words whose polyline lies closest to the finger's path win.
// Pure value logic — no UIKit, no clock.

import CoreGraphics
import Foundation

/// What a finished swipe asks the keyboard to write.
enum SwipeTypingResult: Equatable {
    /// Nothing: the touch was no swipe, was cancelled, or matched no word.
    case nothing
    /// No word list to match against: the letter keys the path passed, typed as taps (phase 1).
    case letters([String])
    /// The words that fit the path, best first, at least one.
    case words([String])
}

/// Ranks the words of a lexicon against the path of one swipe.
///
/// A word is dropped early when its first key is not where the finger went down, its last key
/// not where it lifted, or its polyline much longer or shorter than the path. The rest are
/// scored on two channels, both over `sampleCount` evenly spaced points: *location* (how far the
/// path runs from the polyline, in key widths) and *shape* (the same after both are centred and
/// scaled, so a path drawn a little off or a little small still matches). The word's prior
/// breaks the ties geometry cannot: `pit`, `put` and `pot` are one straight line.
///
/// Only key centres are read, and they are the centres of the keys as measured on screen: a key
/// the path merely grazes costs nothing beyond its distance, a doubled letter is one stop, and
/// the gap of a split keyboard is just more distance on both path and template.
///
/// Words swiped through the same keys (`its` and `it's`, `well` and `we'll`) are one template:
/// only the prior tells them apart, so whenever one of them is the best word the others follow
/// it directly and are always among the alternatives.
enum SwipeDecoder {
    struct Match: Equatable {
        let word: SwipeWord
        /// Lower is better.
        let cost: Double
    }

    static let sampleCount = 64
    /// The best word and up to four alternatives.
    static let maxMatches = 5

    /// The finger goes down on the first key (its far corner is 0.8 key widths from its centre)
    /// and may lift a little past the last one. In key widths.
    static let startTolerance: CGFloat = 1.2
    static let endTolerance: CGFloat = 1.4
    /// A path that cuts corners is shorter than the polyline, one that overshoots is longer.
    static let lengthToleranceShare: CGFloat = 0.35
    static let lengthToleranceKeys: CGFloat = 1.0

    /// Spread of each channel: a location error of half a key width costs as much as a shape
    /// error of 0.12 of the path's box.
    static let locationSigma: Double = 0.5
    static let shapeSigma: Double = 0.12
    /// Weight of the prior: a thousandfold more frequent word makes up for about 0.6 key widths.
    static let priorWeight: Double = 0.12
    /// The two ends count for more than a point in between: they are where the finger aimed.
    static let middleWeight: CGFloat = 0.6
    static let endpointWeight: CGFloat = 0.2

    /// The best `limit` words of `lexicon` for `path` (the touch's points in the coordinates of
    /// `frames`, the letter keys by name), best first, each text once; the words on the best
    /// word's own keys come right after it, likeliest first. Empty when nothing fits.
    static func decode(
        path: [CGPoint],
        frames: [String: CGRect],
        lexicon: SwipeLexicon,
        limit: Int = maxMatches,
    ) -> [Match] {
        guard path.count >= 2, let first = path.first, let last = path.last, limit > 0 else { return [] }
        let keyWidth = keyWidth(of: frames)
        let pathLength = length(of: path)
        guard keyWidth > 0, pathLength > 0 else { return [] }

        let centres = keyCentres(of: frames)
        let user = resampled(path, count: sampleCount)
        let userShape = shape(of: user, minimumSide: keyWidth)
        let startReach = startTolerance * keyWidth
        let endReach = endTolerance * keyWidth

        var matches: [Match] = []
        var stops: [CGPoint] = []
        for (firstKey, words) in lexicon.wordsByFirstKey.enumerated() {
            // The ends first: they rule out most words before a template is built.
            guard !words.isEmpty, let firstCentre = centres[firstKey],
                  distance(firstCentre, first) <= startReach
            else { continue }
            for word in words {
                guard let lastKey = word.keys.last, let lastCentre = centres[Int(lastKey)],
                      distance(lastCentre, last) <= endReach
                else { continue }

                stops.removeAll(keepingCapacity: true)
                for key in word.keys {
                    guard let centre = centres[Int(key)] else { break }
                    stops.append(centre)
                }
                // A letter of the word has no key on this layout.
                guard stops.count == word.keys.count else { continue }

                let templateLength = length(of: stops)
                let lengthTolerance = lengthToleranceShare * max(templateLength, pathLength)
                    + lengthToleranceKeys * keyWidth
                guard abs(templateLength - pathLength) <= lengthTolerance else { continue }

                let template = resampled(stops, count: sampleCount)
                let location = (middleWeight * meanDistance(user, template)
                    + endpointWeight * distance(template[0], user[0])
                    + endpointWeight * distance(template[sampleCount - 1], user[sampleCount - 1])) / keyWidth
                let shapeDistance = meanDistance(userShape, shape(of: template, minimumSide: keyWidth))

                let locationTerm = Double(location) / locationSigma
                let shapeTerm = Double(shapeDistance) / shapeSigma
                let cost = 0.5 * locationTerm * locationTerm + 0.5 * shapeTerm * shapeTerm
                    - priorWeight * word.logPrior
                matches.append(Match(word: word, cost: cost))
            }
        }

        matches.sort { $0.cost != $1.cost ? $0.cost < $1.cost : $0.word.text < $1.word.text }
        var seen: Set<String> = []
        var best: [Match] = []
        var others: [Match] = []
        for match in matches where seen.insert(match.word.text).inserted {
            if let top = best.first, match.word.keys != top.word.keys {
                // Kept only to fill the places the top word's twins leave.
                if others.count < limit - 1 {
                    others.append(match)
                }
            } else {
                best.append(match)
            }
        }
        return Array((best + others).prefix(limit))
    }

    /// What a swipe writes: the decoded words, the passed keys when there is no word list to
    /// decode with, nothing when the list holds no word for the path or the touch was no swipe.
    static func result(
        passedKeys: [String],
        path: [CGPoint],
        frames: [String: CGRect],
        lexicon: SwipeLexicon?,
    ) -> SwipeTypingResult {
        guard !passedKeys.isEmpty else { return .nothing }
        guard let lexicon, !lexicon.isEmpty else { return .letters(passedKeys) }
        let words = decode(path: path, frames: frames, lexicon: lexicon).map(\.word.text)
        return words.isEmpty ? .nothing : .words(words)
    }

    // MARK: - Geometry

    /// The centre of each letter key by `SwipeWord` key index; nil where the layout has no such key.
    static func keyCentres(of frames: [String: CGRect]) -> [CGPoint?] {
        var centres = [CGPoint?](repeating: nil, count: SwipeWord.keyCount)
        for (name, frame) in frames {
            guard let index = SwipeWord.keyIndex(forName: name) else { continue }
            centres[index] = CGPoint(x: frame.midX, y: frame.midY)
        }
        return centres
    }

    /// The median key width: the unit every distance is measured in.
    static func keyWidth(of frames: [String: CGRect]) -> CGFloat {
        let widths = frames.values.map(\.width).sorted()
        return widths.isEmpty ? 0 : widths[widths.count / 2]
    }

    static func distance(_ a: CGPoint, _ b: CGPoint) -> CGFloat {
        hypot(a.x - b.x, a.y - b.y)
    }

    static func length(of points: [CGPoint]) -> CGFloat {
        var total: CGFloat = 0
        for index in points.indices.dropFirst() {
            total += distance(points[index - 1], points[index])
        }
        return total
    }

    /// `count` points evenly spaced along the polyline through `points`, ends included. A
    /// polyline of no length gives its first point `count` times.
    static func resampled(_ points: [CGPoint], count: Int) -> [CGPoint] {
        guard let first = points.first, let last = points.last, count >= 2 else { return points }
        let total = length(of: points)
        guard total > 0 else { return Array(repeating: first, count: count) }
        let step = total / CGFloat(count - 1)
        var result: [CGPoint] = [first]
        result.reserveCapacity(count)
        var from = first
        var needed = step
        var index = 1
        while result.count < count - 1, index < points.count {
            let to = points[index]
            let segment = distance(from, to)
            if segment >= needed, segment > 0 {
                let share = needed / segment
                let point = CGPoint(x: from.x + (to.x - from.x) * share, y: from.y + (to.y - from.y) * share)
                result.append(point)
                from = point
                needed = step
            } else {
                needed -= segment
                from = to
                index += 1
            }
        }
        // Rounding may leave the last sample or two unplaced: they are the end of the path.
        while result.count < count {
            result.append(last)
        }
        return result
    }

    /// `points` moved to their centroid and scaled by the longer side of their bounding box,
    /// which counts as `minimumSide` at least: a very short path is not blown up to full size.
    static func shape(of points: [CGPoint], minimumSide: CGFloat) -> [CGPoint] {
        guard let first = points.first else { return [] }
        var sumX: CGFloat = 0
        var sumY: CGFloat = 0
        var minX = first.x
        var maxX = first.x
        var minY = first.y
        var maxY = first.y
        for point in points {
            sumX += point.x
            sumY += point.y
            minX = min(minX, point.x)
            maxX = max(maxX, point.x)
            minY = min(minY, point.y)
            maxY = max(maxY, point.y)
        }
        let centreX = sumX / CGFloat(points.count)
        let centreY = sumY / CGFloat(points.count)
        let side = max(maxX - minX, maxY - minY, minimumSide)
        guard side > 0 else { return points.map { _ in .zero } }
        return points.map { CGPoint(x: ($0.x - centreX) / side, y: ($0.y - centreY) / side) }
    }

    /// Mean distance between the points of two equally long lists.
    private static func meanDistance(_ a: [CGPoint], _ b: [CGPoint]) -> CGFloat {
        let count = min(a.count, b.count)
        guard count > 0 else { return 0 }
        var total: CGFloat = 0
        for index in 0 ..< count {
            total += distance(a[index], b[index])
        }
        return total / CGFloat(count)
    }
}
