@testable import TaigiKeyboard
import XCTest

/// Checks the iOS custom-layout tables against tools/layouts/geometry/base-geometry.json and
/// tools/layouts/geometry/preview-fixture.json, the geometry the website draws previews from
/// (custom-layouts-roadmap.md § Layout store). Android `LayoutGeometryTest` generates both files.
///
/// The files carry Android's order. Letter-page bottom rows put `,` after the emoji key on iOS and
/// before it on Android (cross-platform-alignment.md § 3): a base table's iOS row has that pair swapped
/// back and is then compared whole. A record can move or hide the emoji key, so a preview row is
/// compared as its character labels and its function keys, each in order; the base tables already pin
/// where each slot sits.
final class LayoutGeometryTests: XCTestCase {
    /// One key of a row: a character label or a function-key name.
    private enum Cell: Equatable {
        case character(String)
        case function(String)

        var isCharacter: Bool {
            if case .character = self {
                return true
            }
            return false
        }
    }

    private static let layoutsDirectory = URL(fileURLWithPath: #filePath)
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .deletingLastPathComponent()
        .appendingPathComponent("tools/layouts/geometry")

    private static func json(_ name: String) throws -> Any {
        try JSONSerialization.jsonObject(with: Data(contentsOf: layoutsDirectory.appendingPathComponent(name)))
    }

    /// A JSON row: a string is a character label, `{"function": name}` a function key.
    private static func cells(ofJSONRow row: Any) throws -> [Cell] {
        try XCTUnwrap(row as? [Any]).map { cell in
            if let label = cell as? String {
                return .character(label)
            }
            return try .function(XCTUnwrap((cell as? [String: String])?["function"], "\(cell)"))
        }
    }

    private static func cells(of row: [KeyDef]) -> [Cell] {
        row.compactMap { key in
            if let label = key.characterLabel {
                return .character(label)
            }
            return CustomLayout.FunctionKey(key).map { .function($0.rawValue) }
        }
    }

    /// A base table's iOS row in Android's order: the emoji key swaps with a character key right after
    /// it (no Android row has a character key right after the emoji key).
    private static func androidOrder(_ cells: [Cell]) -> [Cell] {
        var cells = cells
        if let emoji = cells.firstIndex(of: .function("emoji")), emoji + 1 < cells.count, cells[emoji + 1].isCharacter {
            cells.swapAt(emoji, emoji + 1)
        }
        return cells
    }

    /// A row's character labels and function keys, each in reading order.
    private static func kinds(_ cells: [Cell]) -> [[Cell]] {
        [cells.filter(\.isCharacter), cells.filter { !$0.isCharacter }]
    }

    func testLayoutGeometry_baseTablesMatchTheCommittedGeometry() throws {
        let geometry = try XCTUnwrap(Self.json("base-geometry.json") as? [String: [String: Any]])
        var expectedKeys: Set<String> = ["tps"]
        for base in KeyboardLayoutType.romanizationLayouts {
            expectedKeys.formUnion(["\(base.rawValue)/tl", "\(base.rawValue)/poj"])
        }
        XCTAssertEqual(Set(geometry.keys), expectedKeys)

        for (key, table) in geometry {
            let parts = key.split(separator: "/").map(String.init)
            let base = try XCTUnwrap(KeyboardLayoutType(rawValue: parts[0]), key)
            let script = try XCTUnwrap(LayoutScript(rawValue: parts.count > 1 ? parts[1] : "tl"), key)
            var rows = CustomLayout(base: base, script: script).editorRows
            let digits = try XCTUnwrap(table["digits"] as? [String], key)
            if !digits.isEmpty {
                XCTAssertEqual(rows.removeFirst().compactMap(\.characterLabel), digits, key)
            }
            let expected = try XCTUnwrap(table["rows"] as? [Any], key).map(Self.cells(ofJSONRow:))
            XCTAssertEqual(rows.map { Self.androidOrder(Self.cells(of: $0)) }, expected, key)
        }
    }

    func testLayoutGeometry_previewRowsMatchTheFixture() throws {
        let cases = try XCTUnwrap(Self.json("preview-fixture.json") as? [[String: Any]])
        XCTAssertFalse(cases.isEmpty)
        let decoder = JSONDecoder()
        decoder.userInfo[CustomLayout.newIdUserInfoKey] = UUID()
        for fixture in cases {
            let name = try XCTUnwrap(fixture["case"] as? String)
            let record = try JSONSerialization.data(withJSONObject: XCTUnwrap(fixture["record"]))
            // The share-code reader's steps (`CustomLayoutLink.layout(from:)`): decode, then clean.
            let layout = try decoder.decode(CustomLayout.self, from: record).imported()
            XCTAssertTrue(layout.isValid, name)
            let expected = try XCTUnwrap(fixture["rows"] as? [Any], name).map { try Self.kinds(Self.cells(ofJSONRow: $0)) }
            XCTAssertEqual(layout.rows(withGlobe: false).map { Self.kinds(Self.cells(of: $0)) }, expected, name)
        }
    }
}
