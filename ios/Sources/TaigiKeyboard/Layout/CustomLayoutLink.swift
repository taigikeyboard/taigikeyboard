import Foundation

/// The share text of a custom layout: `taigi-layout:v1.<payload>`, or `taigi-goodtaigi:v1.<payload>` for a
/// GoodTaigi one, where the payload is the base64url (unpadded) record JSON the store keeps, without its
/// `id`. Not a web address: the text alone carries the layout and is pasted into the app. Android
/// `CustomLayoutLink.kt` reads and writes the same text (`docs/architecture/custom-layouts-roadmap.md` § Sharing).
enum CustomLayoutLink {
    static let prefix = "taigi-layout:"
    /// Never one that contains `prefix`: the submission page and older apps would take the link for a regular layout's.
    static let goodTaigiPrefix = "taigi-goodtaigi:"
    /// Names the payload format; a text with another version is refused, not guessed at.
    static let versionMarker = "v1."
    /// Longest text read for a link; a real layout's link is far shorter.
    static let maxLength = 16384

    /// The share text that carries `layout`.
    static func text(for layout: CustomLayout) -> String? {
        text(for: layout, prefix: prefix)
    }

    static func text(for layout: GoodTaigiCustomLayout) -> String? {
        text(for: layout, prefix: goodTaigiPrefix)
    }

    private static func text(for layout: some StoredLayout, prefix: String) -> String? {
        guard let data = try? JSONEncoder().encode(layout),
              var record = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return nil }
        record["id"] = nil
        guard let payload = try? JSONSerialization.data(withJSONObject: record, options: [.sortedKeys]) else { return nil }
        return prefix + versionMarker + base64URL(payload)
    }

    /// The layout a pasted text's link carries, under a new id and cleaned (`CustomLayout.imported()`),
    /// or nil when the text holds no `prefix` + `v1.` link or the record cannot be shown.
    static func layout(from text: String) -> CustomLayout? {
        guard let layout = record(CustomLayout.self, from: text, prefix: prefix)?.imported(), layout.isValid else { return nil }
        return layout
    }

    /// `layout(from:)` for a `goodTaigiPrefix` link (`GoodTaigiCustomLayout.imported()`). Also nil while the
    /// engine names no default slots, since nothing can check the link's slots then.
    static func goodTaigiLayout(from text: String) -> GoodTaigiCustomLayout? {
        guard let layout = record(GoodTaigiCustomLayout.self, from: text, prefix: goodTaigiPrefix),
              layout.isValid, GoodTaigiSlotBank.hasDefaults
        else { return nil }
        return layout.imported()
    }

    /// The record behind `prefix` + `v1.` in `text`, unchecked. The link may sit inside other text (a chat
    /// message); its payload runs to the first character outside the base64url alphabet, so a `-` or `_`
    /// right after the link spoils it.
    private static func record<Layout: StoredLayout>(_: Layout.Type, from text: String, prefix: String) -> Layout? {
        guard text.utf8.count <= maxLength, let marker = text.range(of: prefix + versionMarker) else { return nil }
        let payload = text[marker.upperBound...].unicodeScalars.prefix { scalar in
            scalar.isASCII && (CharacterSet.alphanumerics.contains(scalar) || scalar == "-" || scalar == "_")
        }
        guard let data = data(fromBase64URL: String(String.UnicodeScalarView(payload))) else { return nil }
        // Decoded straight from the payload bytes: re-serialising untrusted JSON can raise an
        // uncatchable exception (a `-1e999` field reads as -inf, which JSONSerialization refuses to write).
        let decoder = JSONDecoder()
        decoder.userInfo[CustomLayout.newIdUserInfoKey] = UUID()
        return try? decoder.decode(Layout.self, from: data)
    }

    private static func base64URL(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    private static func data(fromBase64URL text: String) -> Data? {
        var base64 = text.replacingOccurrences(of: "-", with: "+").replacingOccurrences(of: "_", with: "/")
        base64 += String(repeating: "=", count: (4 - base64.count % 4) % 4)
        return Data(base64Encoded: base64)
    }
}
