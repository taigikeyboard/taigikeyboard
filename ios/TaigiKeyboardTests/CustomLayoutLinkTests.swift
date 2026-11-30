@testable import TaigiKeyboard
import XCTest

/// Tests for `CustomLayoutLink` (the share link of a custom layout) and `CustomLayout.imported()`:
/// round trip, records written by Android, and what an untrusted link may not carry.
final class CustomLayoutLinkTests: XCTestCase {
    /// Records Android writes (`CustomLayout.toJson`, id dropped as the link does), one per base and
    /// script: the first two keys swapped, the emoji key removed, a long-press list on the first key.
    /// Captured from Android `CustomLayoutTables.fresh` on 2026-12-01.
    private static let androidRecords = [
        #"{"hasEmojiKey":false,"callouts":{"?":["1","2"]},"isUniversal":true,"keys":["?","!","e","r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","-",",",".","c","v","b","n","m"],"name":"Android phahTaigi TL","functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"script":"tl","base":"phahTaigi"}"#,
        #"{"hasEmojiKey":false,"callouts":{"w":["1","2"]},"isUniversal":false,"keys":["w","q","e","r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","z","x","c","v","b","n","m",",","-"],"name":"Android qwerty TL","functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"script":"tl","base":"qwerty"}"#,
        #"{"hasEmojiKey":false,"callouts":{"w":["1","2"]},"isUniversal":false,"keys":["w","q","e","r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","o͘","z","x","c","v","b","n","m",",","-"],"name":"Android qwerty POJ","functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"script":"poj","base":"qwerty"}"#,
        #"{"hasEmojiKey":false,"callouts":{"?":["1","2"]},"isUniversal":false,"keys":["?","*","e","r","t","y","u","i","o","p","a","s","d","f","g","h","j","k","l","-",",",".","(",")","b","n","m"],"name":"Android moe1 TL","functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"script":"tl","base":"moe1"}"#,
        #"{"hasEmojiKey":false,"callouts":{"ph":["1","2"]},"isUniversal":false,"keys":["ph","p","m","b","ts","tsh","a","i","o","oo","t","th","n","l","s","j","u","e","r","-","k","kh","ng","g","h","nn","?",",","."],"name":"Android moe2 TL","functionKeys":["shift","backspace","numeric","emoji","space","translate","return"],"script":"tl","base":"moe2"}"#,
        #"{"hasEmojiKey":false,"callouts":{"ˋ":["1","2"]},"isUniversal":false,"keys":["ˋ","ㆠ","˪","ㆣ","ˊ","ˇ","˫","˙","ㆪ","ㆩ","ㄅ","ㄉ","ㄍ","ㄏ","ㄧ","ㄚ","ㄞ","ㄤ","ㆫ","ㆧ","ㄆ","ㄊ","ㄎ","ㄗ","ㄨ","ㄛ","ㄠ","ㆲ","ㆥ","ㆮ","ㄇ","ㄋ","ㄫ","ㄘ","ㄜ","ㆦ","ㄢ","ㆰ",",","ㄌ","ㆡ","ㄙ","ㆨ","ㆤ"],"name":"Android tps TL","functionKeys":["backspace","numeric","space","emoji","return"],"script":"tl","base":"tps"}"#,
    ]

    /// A link built here, not by `CustomLayoutLink`: an independent base64url encoder, so the decoder
    /// is checked against the format rather than against its own encoder.
    private static func link(_ json: String) -> String {
        let base64 = Data(json.utf8).base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
        return CustomLayoutLink.base + CustomLayoutLink.versionMarker + base64
    }

    private static func edited(_ base: KeyboardLayoutType, _ script: LayoutScript) -> CustomLayout {
        var layout = CustomLayout(name: "Mine", base: base, script: script)
        layout.swap(.key(0), .key(1))
        layout.remove(.key(2))
        if let label = layout.keys[0] {
            layout.setCallouts(["1", "2"], for: label)
        }
        return layout
    }

    func testCustomLayoutLink_roundTripKeepsEverythingButTheId() throws {
        for (base, script) in [(KeyboardLayoutType.phahTaigi, LayoutScript.tl), (.qwerty, .poj), (.moe2, .tl), (.tps, .tl)] {
            let layout = Self.edited(base, script)
            let url = try XCTUnwrap(CustomLayoutLink.url(for: layout))
            XCTAssertTrue(url.absoluteString.hasPrefix("https://taigikeyboard.tw/layout/#v1."))
            XCTAssertFalse(url.absoluteString.contains(layout.id.uuidString))
            let imported = try XCTUnwrap(CustomLayoutLink.layout(from: url.absoluteString), "\(base)")
            XCTAssertNotEqual(imported.id, layout.id)
            XCTAssertEqual(imported.name, layout.name)
            XCTAssertEqual(imported.base, layout.base)
            XCTAssertEqual(imported.script, layout.script)
            XCTAssertEqual(imported.keys, layout.keys)
            XCTAssertEqual(imported.functionKeys, layout.functionKeys)
            XCTAssertEqual(imported.hasEmojiKey, layout.hasEmojiKey)
            XCTAssertEqual(imported.callouts, layout.callouts)
            XCTAssertEqual(imported.isUniversal, layout.isUniversal)
        }
    }

    func testCustomLayoutLink_readsEveryAndroidRecord() throws {
        for json in Self.androidRecords {
            let layout = try XCTUnwrap(CustomLayoutLink.layout(from: Self.link(json)), json)
            let record = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(json.utf8)) as? [String: Any])
            XCTAssertEqual(layout.base.rawValue, record["base"] as? String)
            XCTAssertEqual(layout.keys, (record["keys"] as? [String])?.map(Optional.some))
            XCTAssertFalse(layout.hasEmojiKey)
            XCTAssertEqual(layout.callouts, record["callouts"] as? [String: [String]])
        }
    }

    func testCustomLayoutLink_findsTheLinkInsideOtherText() {
        let link = Self.link(Self.androidRecords[0])
        XCTAssertNotNil(CustomLayoutLink.layout(from: "看這个 \(link)\n多謝"))
        // trace: only `base + #v1.` marks a link; an earlier bare `#v1.` is text.
        XCTAssertNotNil(CustomLayoutLink.layout(from: "issue #v1.2 → \(link)"))
    }

    func testCustomLayoutLink_readsARemovedKeyAsNull() throws {
        // trace: Android writes a removed key as JSON null (`CustomLayout.kt` toJson).
        let json = Self.androidRecords[0].replacingOccurrences(of: #""n","m"]"#, with: #""n",null]"#)
        let layout = try XCTUnwrap(CustomLayoutLink.layout(from: Self.link(json)))
        XCTAssertEqual(layout.keys.last, .some(nil))
    }

    func testCustomLayoutImported_cleansNameAndTpsScript() throws {
        let longName = String(repeating: "名", count: 100)
        let json = Self.androidRecords[5]
            .replacingOccurrences(of: #""name":"Android tps TL""#, with: #""name":"A‮b\nc \#(longName)""#)
            .replacingOccurrences(of: #""script":"tl""#, with: #""script":"poj""#)
        let layout = try XCTUnwrap(CustomLayoutLink.layout(from: Self.link(json)))
        // trace: U+202E and \n dropped, the space kept, then the first 40 characters.
        XCTAssertEqual(layout.name, String(("Abc " + longName).prefix(CustomLayout.maxImportedNameLength)))
        XCTAssertEqual(layout.script, .tl)
    }

    func testCustomLayoutLink_refusesWhatItCannotShow() {
        let valid = Self.androidRecords[0]
        let refused = [
            "",
            "https://taigikeyboard.tw/layout/",
            Self.link(valid).replacingOccurrences(of: "#v1.", with: "#v2."),
            CustomLayoutLink.base + "#v1.not*base64",
            Self.link("[]"),
            // A key no table offers.
            Self.link(valid.replacingOccurrences(of: #""m"]"#, with: #""☃"]"#)),
            // A key twice.
            Self.link(valid.replacingOccurrences(of: #""n","m"]"#, with: #""m","m"]"#)),
            Self.link(valid.replacingOccurrences(of: #""base":"phahTaigi""#, with: #""base":"dvorak""#)),
            // A number JSONSerialization reads as -inf, in a field the record reads: refused, no crash.
            Self.link(valid.replacingOccurrences(of: #""hasEmojiKey":false"#, with: #""hasEmojiKey":-1e999"#)),
            // Another host.
            "https://example.com/layout/#v1." + Self.link(valid).components(separatedBy: "#v1.")[1],
            String(repeating: "a", count: CustomLayoutLink.maxLength) + Self.link(valid),
        ]
        for text in refused {
            XCTAssertNil(CustomLayoutLink.layout(from: text), text)
        }
    }

    func testCustomLayoutLink_ignoresAnUnknownFieldThatWouldCrashARewrite() {
        // trace: `-1e999` reads as -inf; JSONSerialization.data(withJSONObject:) raises on it, so the
        // payload is never re-serialised. JSONDecoder skips the unknown field.
        let json = Self.androidRecords[0].replacingOccurrences(of: #""hasEmojiKey":false"#, with: #""hasEmojiKey":false,"zz":-1e999"#)
        XCTAssertNotNil(CustomLayoutLink.layout(from: Self.link(json)))
    }

    func testCustomLayoutImported_keepsOnlyListsTheEditorCouldMake() throws {
        let json = Self.androidRecords[0].replacingOccurrences(
            of: #""callouts":{"?":["1","2"]}"#,
            with: #""callouts":{"?":["1","https://x.example","a b","\u0007","‮","​","á́́","","2"],"☃":["1"]}"#,
        )
        let layout = try XCTUnwrap(CustomLayoutLink.layout(from: Self.link(json)))
        // trace: `☃` is not on the board → dropped; `?` keeps the short plain entries (too long,
        // whitespace, control, bidi override, zero-width, combining pile of 4 scalars, private use go).
        XCTAssertEqual(layout.callouts, ["?": ["1", "2"]])
    }

    func testCustomLayoutImported_acceptsEveryCharacterTheEditorOffers() {
        let bases: [(KeyboardLayoutType, LayoutScript)] = KeyboardLayoutType.romanizationLayouts.flatMap { [($0, .tl), ($0, .poj)] } + [(.tps, .tl)]
        for (base, script) in bases {
            let layout = CustomLayout(base: base, script: script)
            let boardKeys = layout.keys.compactMap(\.self)
            let offered = boardKeys + layout.spareLetters + layout.traySymbols
                + layout.trayTpsCallouts + CustomLayout.toneRows.joined()
                + boardKeys.flatMap(layout.defaultCallouts(for:))
            for entry in offered {
                XCTAssertTrue(CustomLayout.isImportableCallout(entry), "\(base) \(script): \(entry)")
            }
        }
    }
}
