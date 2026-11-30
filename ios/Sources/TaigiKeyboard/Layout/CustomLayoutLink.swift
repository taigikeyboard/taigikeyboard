import Foundation

/// The share link of a custom layout: `https://taigikeyboard.tw/layout/#v1.<payload>`, where the
/// payload is the base64url (unpadded) record JSON the store keeps, without its `id`. The fragment
/// never reaches a server, so the link alone carries the layout. Android `CustomLayoutLink.kt`
/// reads and writes the same link (`docs/architecture/custom-layouts-roadmap.md` § Sharing).
enum CustomLayoutLink {
    static let base = "https://taigikeyboard.tw/layout/"
    /// Names the payload format; a link with another version is refused, not guessed at.
    static let versionMarker = "#v1."
    /// Longest text read for a link; a real layout's link is far shorter.
    static let maxLength = 16384

    /// The link that carries `layout`.
    static func url(for layout: CustomLayout) -> URL? {
        guard let data = try? JSONEncoder().encode(layout),
              var record = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return nil }
        record["id"] = nil
        guard let payload = try? JSONSerialization.data(withJSONObject: record, options: [.sortedKeys]) else { return nil }
        return URL(string: base + versionMarker + base64URL(payload))
    }

    /// The layout a pasted text's link carries, under a new id and cleaned (`CustomLayout.imported()`),
    /// or nil when the text holds no `v1` link to `base` or the record cannot be shown. The link may
    /// sit inside other text (a chat message); its payload runs to the first character outside the
    /// base64url alphabet, so a `-` or `_` right after the link spoils it.
    static func layout(from text: String) -> CustomLayout? {
        guard text.utf8.count <= maxLength, let marker = text.range(of: base + versionMarker) else { return nil }
        let payload = text[marker.upperBound...].unicodeScalars.prefix { scalar in
            scalar.isASCII && (CharacterSet.alphanumerics.contains(scalar) || scalar == "-" || scalar == "_")
        }
        guard let data = data(fromBase64URL: String(String.UnicodeScalarView(payload))) else { return nil }
        // Decoded straight from the payload bytes: re-serialising untrusted JSON can raise an
        // uncatchable exception (a `-1e999` field reads as -inf, which JSONSerialization refuses to write).
        let decoder = JSONDecoder()
        decoder.userInfo[CustomLayout.newIdUserInfoKey] = UUID()
        guard let layout = try? decoder.decode(CustomLayout.self, from: data).imported(), layout.isValid else { return nil }
        return layout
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
