@testable import TaigiKeyboard
import XCTest

/// The grid's labels never touch each other or leave the key, whatever the script, options or key size.
final class GoodTaigiKeyLabelsTests: XCTestCase {
    /// iPhone portrait, narrow one-handed, landscape and iPad keys.
    private static let sizes = [CGSize(width: 68, height: 48), CGSize(width: 50, height: 48), CGSize(width: 120, height: 31), CGSize(width: 150, height: 70)]

    func testGoodTaigiKeyLabels_allScriptsAndOptions_labelsStayApartInsideTheKey() throws {
        for mode in GoodTaigiCard.modes {
            for hasOptions in [false, true] {
                var request = Taigi_Engine_GoodTaigiStroke()
                request.key = -1
                request.mode = mode.rawValue
                request.hanji = !hasOptions
                request.digits = hasOptions
                request.letters = hasOptions
                request.dialect = hasOptions
                request.directNg = hasOptions
                let labels = try XCTUnwrap(RustEngineBridge.goodTaigi(request)).labels
                XCTAssertEqual(labels.count, 180)
                for key in 0 ..< 20 {
                    for size in Self.sizes {
                        assertApart(GoodTaigiKeyLabels.stackingSides(Array(labels[key * 9 ..< key * 9 + 9])), size, "\(mode) options=\(hasOptions) key=\(key)")
                    }
                }
            }
        }
    }

    private func assertApart(_ labels: [String], _ size: CGSize, _ context: String) {
        let placed = GoodTaigiKeyLabels.place(labels, in: size) { slot, fontSize in
            (labels[slot] as NSString).size(withAttributes: [.font: UIFont.systemFont(ofSize: fontSize)]).width
        }
        XCTAssertEqual(placed.count, labels.count(where: { !$0.isEmpty }), context)
        let key = CGRect(origin: .zero, size: size)
        for (index, item) in placed.enumerated() {
            XCTAssertTrue(key.contains(item.frame), "\(context) \(size): \(labels[item.slot]) leaves the key")
            for other in placed.dropFirst(index + 1) {
                XCTAssertFalse(
                    item.frame.intersects(other.frame),
                    "\(context) \(size): \(labels[item.slot]) overlaps \(labels[other.slot])",
                )
            }
        }
    }
}
