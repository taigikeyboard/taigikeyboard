@testable import TaigiKeyboard
import XCTest

/// Tests for the share link of a GoodTaigi custom layout (`CustomLayoutLink`, `GoodTaigiCustomLayout.imported()`):
/// the text both platforms write, and what an untrusted link may not carry. `CustomLayoutLinkTests` covers
/// what the two kinds of link share.
final class GoodTaigiLayoutLinkTests: XCTestCase {
    /// The record GoodTaigiLayoutLinkTest.kt reads and writes too: two wheel slots and the first two middle
    /// keys swapped, the emoji key removed.
    private static let record = #"{"name":"Mine","use":"poj","slots":{"ring":["-á","--ah"," ê","--á"," kā","--ê"," m̄ sī"," teh"," sī"]},"#
        + #""arrangement":{"keys":[0,2,1,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19],"hasEmojiKey":false}}"#

    /// A link built here, not by `CustomLayoutLink`, so the reader is checked against the format.
    private static func link(_ json: String, prefix: String = "taigi-goodtaigi:v1.") -> String {
        prefix + Data(json.utf8).base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    private static var layout: GoodTaigiCustomLayout {
        var layout = GoodTaigiCustomLayout(name: "Mine", use: .poj)
        layout[.ring].swapAt(1, 2)
        layout.keyArrangement.swap(1, 2)
        layout.keyArrangement.hasEmojiKey = false
        return layout
    }

    private func assertSameButId(_ imported: GoodTaigiCustomLayout?, _ layout: GoodTaigiCustomLayout, line: UInt = #line) throws {
        let imported = try XCTUnwrap(imported, line: line)
        XCTAssertNotEqual(imported.id, layout.id, line: line)
        XCTAssertEqual(imported, layoutWithId(imported.id, of: layout), line: line)
    }

    private func layoutWithId(_ id: UUID, of layout: GoodTaigiCustomLayout) -> GoodTaigiCustomLayout {
        var copy = GoodTaigiCustomLayout(id: id, name: layout.name, use: layout.use)
        copy.keyArrangement = layout.keyArrangement
        for bank in GoodTaigiSlotBank.allCases {
            copy[bank] = layout[bank]
        }
        return copy
    }

    func testLink_writesTheRecordAndroidReads() throws {
        let text = try XCTUnwrap(CustomLayoutLink.text(for: Self.layout))
        XCTAssertTrue(text.hasPrefix("taigi-goodtaigi:v1."))
        var base64 = text.dropFirst("taigi-goodtaigi:v1.".count).replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        base64 += String(repeating: "=", count: (4 - base64.count % 4) % 4)
        let written = try JSONSerialization.jsonObject(with: XCTUnwrap(Data(base64Encoded: base64))) as? NSDictionary
        XCTAssertEqual(written, try JSONSerialization.jsonObject(with: Data(Self.record.utf8)) as? NSDictionary)
    }

    func testLink_readsTheRecordAndroidWrites() throws {
        try assertSameButId(CustomLayoutLink.goodTaigiLayout(from: "看這个 \(Self.link(Self.record))\n多謝"), Self.layout)
    }

    func testLink_roundTripsAnUnchangedLayoutAndEveryBank() throws {
        var full = GoodTaigiCustomLayout(name: "Full", use: .tps)
        for bank in GoodTaigiSlotBank.allCases {
            full[bank].swapAt(1, 3)
            full[bank][2] = ""
        }
        for layout in [GoodTaigiCustomLayout(name: "Plain"), full] {
            let text = try XCTUnwrap(CustomLayoutLink.text(for: layout))
            try assertSameButId(CustomLayoutLink.goodTaigiLayout(from: text), layout)
        }
    }

    func testLink_isReadOnlyAsItsOwnKind() throws {
        let goodTaigi = try XCTUnwrap(CustomLayoutLink.text(for: Self.layout))
        let regular = try XCTUnwrap(CustomLayoutLink.text(for: CustomLayout(base: .qwerty, script: .tl)))
        XCTAssertNil(CustomLayoutLink.layout(from: goodTaigi))
        XCTAssertNil(CustomLayoutLink.goodTaigiLayout(from: regular))
        // The submission page and tools/layouts/apply_submission.py look for the regular prefix.
        XCTAssertFalse(goodTaigi.contains(CustomLayoutLink.prefix))
    }

    func testImported_keepsOnlyWhatTheEditorCouldMake() throws {
        let json = Self.record
            .replacingOccurrences(of: #"["-á","--ah"," ê""#, with: #"["↻","https://x.example","↻""#)
            .replacingOccurrences(of: #""slots":{"#, with: #""slots":{"unknown":["x"],"#)
            .replacingOccurrences(of: #""name":"Mine""#, with: #""name":"A\u202Eb\nc \#(String(repeating: "名", count: 100))""#)
        let layout = try XCTUnwrap(CustomLayoutLink.goodTaigiLayout(from: Self.link(json)))
        // trace: the centre and the typed text go back to the engine's " ê"; ↻ is on the editor's tray.
        XCTAssertEqual(layout[.ring], ["-á", " ê", "↻", "--á", " kā", "--ê", " m̄ sī", " teh", " sī"])
        XCTAssertEqual(layout.name, "Abc " + String(repeating: "名", count: CustomLayout.maxImportedNameLength - 4))
        XCTAssertFalse(try XCTUnwrap(String(data: JSONEncoder().encode(layout), encoding: .utf8)).contains("unknown"))
    }

    func testLink_refusesWhatItCannotShow() {
        let refused = [
            Self.link(Self.record, prefix: "taigi-goodtaigi:v2."),
            Self.link(Self.record, prefix: "taigi-layout:v1."),
            Self.link("[]"),
            Self.link(Self.record.replacingOccurrences(of: #","--ah""#, with: "")), // an incomplete bank
            Self.link(Self.record.replacingOccurrences(of: "[0,2,1,", with: "[0,1,1,")), // a key twice
            Self.link(Self.record.replacingOccurrences(of: "[0,2,1,", with: "[1,2,0,")), // a function key in the middle
            Self.link(Self.record.replacingOccurrences(of: "[0,2,1,", with: "[0,2,1e99,")),
            Self.link(Self.record.replacingOccurrences(of: #""poj""#, with: #""english""#)),
            Self.link(Self.record.replacingOccurrences(of: #""slots":"#, with: #""old":"#)),
            String(repeating: "a", count: CustomLayoutLink.maxLength) + Self.link(Self.record),
        ]
        for text in refused {
            XCTAssertNil(CustomLayoutLink.goodTaigiLayout(from: text), text)
        }
    }
}
